//! Typed public midpoint requests and canonical result construction.
use crate::convert::ephe::CapturedEphe;
use crate::convert::{callback_error, core_error, extract_model};
use kerykeion_core::{
    Result,
    analysis::midpoints::{self, Midpoint, MidpointDiagnostic, MidpointSettings},
    foundation::models::BaseSubject,
};
use pyo3::{
    prelude::*,
    types::{PyDict, PyList, PyType},
};

fn settings(
    points: Vec<String>,
    table: &Bound<'_, PyAny>,
    signs: Vec<String>,
) -> PyResult<MidpointSettings> {
    let predictive = crate::secondary_progressions::settings(1.0, points, Vec::new(), table)?;
    Ok(MidpointSettings {
        predictive_points: predictive.predictive_points,
        aspects: predictive.aspect_settings,
        signs,
        ..Default::default()
    })
}
fn construct<'py>(
    class: &Bound<'py, PyType>,
    fields: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    crate::convert::models::construct_registered_model(class.as_any(), fields, None)
}
fn midpoint<'py>(
    py: Python<'py>,
    value: &Midpoint,
    class: &Bound<'py, PyType>,
    aspect_class: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    let fields = pythonize::pythonize(py, value)?.cast_into::<PyDict>()?;
    // The parent projection already serialized every aspect. Replace those
    // dictionaries in place with the canonical models, preserving list order.
    let aspects = fields
        .get_item("aspects_to_midpoint")?
        .expect("Midpoint always serializes its aspect list")
        .cast_into::<PyList>()?;
    for index in 0..aspects.len() {
        let aspect = aspects.get_item(index)?.cast_into::<PyDict>()?;
        aspects.set_item(index, construct(aspect_class, &aspect)?)?;
    }
    construct(class, &fields)
}
fn diagnostic(py: Python<'_>, event: MidpointDiagnostic<'_>) -> Result<()> {
    crate::diagnostics::python_logger(py, "kerykeion.midpoints.factory")
        .and_then(|logger|match event {
            MidpointDiagnostic::UnknownPair{pair,available}=>logger.call_method1("warning",("Skipping midpoint pair %r: could not split it into two point names that both resolve in subject.active_points (%s available)",pair,available)),
            MidpointDiagnostic::DuplicatePair{pair}=>logger.call_method1("debug",("Skipping duplicate midpoint pair %r: already emitted",pair)),
        }).map(|_|()).map_err(callback_error)
}
#[pyfunction]
#[pyo3(signature = (*, subject, active, defaults))]
fn predictive_gather<'py>(
    py: Python<'py>,
    subject: &Bound<'py, PyAny>,
    active: &Bound<'py, PyAny>,
    defaults: Vec<String>,
) -> PyResult<Bound<'py, PyAny>> {
    let active = crate::secondary_progressions::sequence(active, "active_points")?;
    let subject: BaseSubject = extract_model(subject)?;
    let result = kerykeion_core::techniques::predictive::gather_active_points_with_settings(
        &subject,
        active.as_deref(),
        &defaults,
    );
    Ok(PyList::new(py, result)?.into_any())
}
#[pyfunction]
#[pyo3(signature = (*, orb, filter, table))]
fn predictive_aspect_settings<'py>(
    py: Python<'py>,
    orb: f64,
    filter: &Bound<'py, PyAny>,
    table: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let filter = crate::secondary_progressions::sequence(filter, "aspects")?;
    let settings = settings(Vec::new(), table, Vec::new())?;
    let rows = kerykeion_core::techniques::predictive::build_aspect_settings_with_settings(
        orb,
        filter.as_deref(),
        &settings.aspects,
    )
    .map_err(|error| core_error(py, error))?;
    Ok(pythonize::pythonize(py, &rows)?)
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct MidpointComputeRequest<'py> {
    subject: Bound<'py, PyAny>,
    active: Bound<'py, PyAny>,
    enabled: bool,
    orb: f64,
    filter: Bound<'py, PyAny>,
    defaults: Vec<String>,
    table: Bound<'py, PyAny>,
    signs: Vec<String>,
    class_: Bound<'py, PyType>,
    aspect_class: Bound<'py, PyType>,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn midpoint_compute<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let MidpointComputeRequest {
        subject: bound_subject,
        active: bound_active,
        enabled,
        orb,
        filter: bound_filter,
        defaults,
        table: bound_table,
        signs,
        class_: bound_class,
        aspect_class: bound_aspect_class,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "subject",
            "active",
            "enabled",
            "orb",
            "filter",
            "defaults",
            "table",
            "signs",
            "class_",
            "aspect_class",
        ],
        &[
            "subject",
            "active",
            "enabled",
            "orb",
            "filter",
            "defaults",
            "table",
            "signs",
            "class_",
            "aspect_class",
        ],
    )?;
    let subject = &bound_subject;
    let active = &bound_active;
    let filter = &bound_filter;
    let table = &bound_table;
    let class = &bound_class;
    let aspect_class = &bound_aspect_class;
    let active = crate::secondary_progressions::sequence(active, "active_points")?;
    let subject: BaseSubject = extract_model(subject)?;
    let points = kerykeion_core::techniques::predictive::gather_active_points_with_settings(
        &subject,
        active.as_deref(),
        &defaults,
    );
    let filter = if enabled && points.len() >= 2 {
        crate::secondary_progressions::sequence(filter, "aspects")?
    } else {
        None
    };
    let settings = settings(defaults, table, signs)?;
    let captured = CapturedEphe::capture(py)?;
    let rows = midpoints::compute_points(
        &points,
        enabled,
        orb,
        filter.as_deref(),
        &settings,
        &|one, two| crate::secondary_progressions::geometry(&captured, one, two),
    )
    .map_err(|error| core_error(py, error))?;
    let result = PyList::empty(py);
    for row in &rows {
        result.append(midpoint(py, row, class, aspect_class)?)?;
    }
    Ok(result.into_any())
}
#[pyfunction]
#[pyo3(signature = (*, subject, pairs, house_fields, class_))]
fn midpoint_active<'py>(
    py: Python<'py>,
    subject: &Bound<'py, PyAny>,
    pairs: Vec<String>,
    house_fields: Vec<String>,
    class_: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    let class = class_;
    let result = PyList::empty(py);
    if pairs.is_empty() {
        return Ok(result.into_any());
    }
    let subject: BaseSubject = extract_model(subject)?;
    let settings = MidpointSettings {
        house_fields,
        ..Default::default()
    };
    let rows = midpoints::active_with_settings(&subject, &pairs, &settings, &|event| {
        diagnostic(py, event)
    })
    .map_err(|error| core_error(py, error))?;
    for point in rows {
        let fields = PyDict::new(py);
        fields.set_item("name", point.name)?;
        fields.set_item("quality", pythonize::pythonize(py, &point.quality)?)?;
        fields.set_item("element", pythonize::pythonize(py, &point.element)?)?;
        fields.set_item("sign", point.sign.to_string())?;
        fields.set_item("sign_num", point.sign_num)?;
        fields.set_item("position", point.position)?;
        fields.set_item("abs_pos", point.abs_pos)?;
        fields.set_item("emoji", point.emoji)?;
        fields.set_item("point_type", "Midpoint")?;
        fields.set_item("house", point.house.map(|value| value.to_string()))?;
        fields.set_item("retrograde", false)?;
        result.append(construct(class, &fields)?)?;
    }
    Ok(result.into_any())
}
/// Register the four typed public midpoint/predictive entry points.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(midpoint_compute, module)?)?;
    module.add_function(wrap_pyfunction!(midpoint_active, module)?)?;
    module.add_function(wrap_pyfunction!(predictive_gather, module)?)?;
    module.add_function(wrap_pyfunction!(predictive_aspect_settings, module)?)?;
    Ok(())
}
