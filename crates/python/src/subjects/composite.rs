//! Typed composite boundaries sharing the native frame and subject kernels.

use std::collections::HashMap;

use crate::convert::models::PublicFieldReader;
use crate::convert::{
    callback_error, core_error, ephe::CapturedEphe, extract_model, validate_fields,
};
use kerykeion_core::{
    foundation::{enums::HouseName, models::BaseSubject, points::AstrologicalPoint},
    subjects::composite::{
        self, CompositeConfiguration, CompositeDiagnostic, CompositeDiagnosticLevel,
        CompositeHouseAnchor, CompositeRequest, DavisonLocation,
    },
};
use pyo3::{
    exceptions::PyTypeError,
    prelude::*,
    sync::PyOnceLock,
    types::{PyDict, PyString},
};

const CONFIG_FIELDS: &[&str] = &[
    "zodiac_type",
    "sidereal_mode",
    "custom_ayanamsa_t0",
    "custom_ayanamsa_ayan_t0",
    "houses_system_identifier",
    "houses_system_name",
    "perspective_type",
    "houses_names_list",
];

/// Convert an explicit set of declared public input fields once.
fn fields<'py>(value: &Bound<'py, PyAny>, names: &[&str]) -> PyResult<Bound<'py, PyDict>> {
    let fields = PyDict::new(value.py());
    for name in names {
        fields.set_item(*name, value.getattr(*name)?)?;
    }
    Ok(fields)
}
fn configuration(value: &Bound<'_, PyAny>) -> PyResult<CompositeConfiguration> {
    // These are already declared public fields. Convert them directly instead
    // of allocating a dictionary only to deserialize the same eight entries.
    Ok(CompositeConfiguration {
        zodiac_type: extract_model(&value.getattr("zodiac_type")?)?,
        sidereal_mode: extract_model(&value.getattr("sidereal_mode")?)?,
        custom_ayanamsa_t0: extract_model(&value.getattr("custom_ayanamsa_t0")?)?,
        custom_ayanamsa_ayan_t0: extract_model(&value.getattr("custom_ayanamsa_ayan_t0")?)?,
        houses_system_identifier: extract_model(&value.getattr("houses_system_identifier")?)?,
        houses_system_name: value.getattr("houses_system_name")?.extract()?,
        perspective_type: extract_model(&value.getattr("perspective_type")?)?,
        houses_names_list: extract_model(&value.getattr("houses_names_list")?)?,
    })
}
fn points(value: &Bound<'_, PyAny>) -> PyResult<Vec<AstrologicalPoint>> {
    extract_model(&value.getattr("active_points")?)
}
fn diagnostic(py: Python<'_>, record: CompositeDiagnostic) -> kerykeion_core::Result<()> {
    let level = match record.level {
        CompositeDiagnosticLevel::Info => "info",
        CompositeDiagnosticLevel::Warning => "warning",
    };
    crate::diagnostics::python_logger(py, record.logger)
        .and_then(|logger| logger.call_method1(level, (record.message,)))
        .map(|_| ())
        .map_err(callback_error)
}
fn anchor(py: Python<'_>, value: &str) -> PyResult<CompositeHouseAnchor> {
    composite::composite_factory_anchor(value).map_err(|error| core_error(py, error))
}
fn helper_anchor(value: &str) -> CompositeHouseAnchor {
    match value {
        "ascendant" => CompositeHouseAnchor::Ascendant,
        "midheaven" => CompositeHouseAnchor::Midheaven,
        _ => CompositeHouseAnchor::Auto,
    }
}

#[pyfunction]
#[pyo3(signature = (*, first, second, first_angles, second_angles, anchor))]
fn composite_frame_typed(
    first: [f64; 12],
    second: [f64; 12],
    first_angles: (f64, f64),
    second_angles: (f64, f64),
    anchor: &str,
) -> ((f64, f64, f64, f64), Vec<f64>, bool) {
    let (frame, cusps, coherent) = composite::composite_frame(
        &first,
        &second,
        first_angles,
        second_angles,
        helper_anchor(anchor),
    );
    (
        (
            frame.first_origin,
            frame.second_origin,
            frame.origin_midpoint,
            1.0,
        ),
        cusps.to_vec(),
        coherent,
    )
}
#[pyfunction]
#[pyo3(signature = (*, first, second, frame))]
fn composite_place_typed(first: f64, second: f64, frame: (f64, f64, f64, f64)) -> f64 {
    composite::place_on_composite_frame(
        first,
        second,
        &composite::CompositeFrame {
            first_origin: frame.0,
            second_origin: frame.1,
            origin_midpoint: frame.2,
        },
    )
}
#[pyfunction]
#[pyo3(signature = (*, first, second, anchor, first_angles, second_angles))]
fn composite_cusps_typed(
    first: [f64; 12],
    second: [f64; 12],
    anchor: &str,
    first_angles: Option<(f64, f64)>,
    second_angles: Option<(f64, f64)>,
) -> Vec<f64> {
    composite::composite_house_cusps(
        &first,
        &second,
        helper_anchor(anchor),
        first_angles,
        second_angles,
    )
    .to_vec()
}

/// Publish the fields admitted by a composite operation before exposing a failure.
#[pyclass(module = "kerykeion._native")]
struct CompositeProjection {
    #[pyo3(get)]
    fields: Py<PyDict>,
    model: Py<PyAny>,
    error: Option<PyErr>,
}

#[pymethods]
impl CompositeProjection {
    fn finish(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        match &self.error {
            Some(error) => Err(error.clone_ref(py)),
            None => Ok(self.model.clone_ref(py)),
        }
    }
}

impl CompositeProjection {
    fn new(fields: Bound<'_, PyDict>, result: PyResult<Py<PyAny>>) -> Self {
        let py = fields.py();
        let (model, error) = match result {
            Ok(model) => (model, None),
            Err(error) => (py.None(), Some(error)),
        };
        Self {
            fields: fields.unbind(),
            model,
            error,
        }
    }
}

/// Validate the parents and project the initial public chart configuration.
#[pyfunction]
#[pyo3(signature = (*, first, second, name, house_anchor))]
fn composite_init_typed(
    py: Python<'_>,
    first: &Bound<'_, PyAny>,
    second: &Bound<'_, PyAny>,
    name: Option<String>,
    house_anchor: Option<&str>,
) -> PyResult<CompositeProjection> {
    let attributes = PyDict::new(py);
    attributes.set_item("model", py.None())?;
    attributes.set_item("composite_chart_type", "Midpoint")?;
    let result = (|| {
        // The facade supplies "auto" for omission. Explicit None is not a default.
        let house_anchor = house_anchor.ok_or_else(|| {
            crate::canonical::application_error(py, "Invalid composite house anchor: None", None)
        })?;
        anchor(py, house_anchor)?;
        attributes.set_item("house_anchor", house_anchor)?;
        for (label, subject) in [("first_subject", first), ("second_subject", second)] {
            let active = crate::canonical::optional_attr(subject, "active_points")?;
            if active.is_none() {
                let class = subject.get_type().name()?.to_string();
                return Err(crate::canonical::application_error(
                    py,
                    &format!(
                        "CompositeSubjectFactory {label} is not an astrological subject model (got '{}').",
                        class
                    ),
                    None,
                ));
            }
        }
        let first_config = configuration(first)?;
        let second_config = configuration(second)?;
        let (name, active) = composite::composite_settings(
            &first.getattr("name")?.extract::<String>()?,
            &points(first)?,
            &first_config,
            &second.getattr("name")?.extract::<String>()?,
            &points(second)?,
            &second_config,
            name.as_deref(),
        )
        .map_err(|error| core_error(py, error))?;
        attributes.set_item("first_subject", first)?;
        attributes.set_item("second_subject", second)?;
        attributes.set_item("name", name)?;
        attributes.set_item("active_points", pythonize::pythonize(py, &active)?)?;
        let config = pythonize::pythonize(py, &first_config)?.cast_into::<PyDict>()?;
        for (name, value) in config.iter() {
            attributes.set_item(name, value)?;
        }
        // This public list is an assigned model field, not a second mutable setting owner.
        attributes.set_item("houses_names_list", first.getattr("houses_names_list")?)?;
        Ok(py.None())
    })();
    Ok(CompositeProjection::new(attributes, result))
}

/// Read actual base fields used by the selected operation. Natal civil fields
/// and unrelated collections are not required or synthesized for midpoint work.
fn parent(
    value: &Bound<'_, PyAny>,
    active: &[AstrologicalPoint],
    davison: bool,
) -> PyResult<BaseSubject> {
    let data = fields(value, CONFIG_FIELDS)?;
    data.set_item("name", value.getattr("name")?)?;
    data.set_item("active_points", value.getattr("active_points")?)?;
    data.set_item(
        "polar_house_fallbacks",
        value.getattr("polar_house_fallbacks")?,
    )?;
    for house in HouseName::ORDERED {
        let key = house.as_str().to_ascii_lowercase();
        data.set_item(&key, value.getattr(key.as_str())?)?;
    }
    let inputs = composite::composite_point_inputs(active, davison);
    for point in inputs {
        let key = point.key();
        data.set_item(&key, value.getattr(key.as_str())?)?;
    }
    if davison {
        for name in [
            "julian_day",
            "lng",
            "lat",
            "city",
            "nation",
            "fixed_stars",
            "nakshatra_ayanamsa",
            "gauquelin_sector_cusps",
            "nutation",
        ] {
            data.set_item(name, value.getattr(name)?)?;
        }
    }
    extract_model(data.as_any())
}

/// Immutable declaration keys for the bounded public point vocabulary.
/// No model instance, longitude or other caller value is retained.
struct MidpointFieldKeys {
    name: Py<PyString>,
    house_system: Py<PyString>,
    house_system_name: Py<PyString>,
    fallbacks: Py<PyString>,
    longitude: Py<PyString>,
    houses: [Py<PyString>; 12],
    points: HashMap<AstrologicalPoint, Py<PyString>>,
}

fn midpoint_field_keys(py: Python<'_>) -> &MidpointFieldKeys {
    static KEYS: PyOnceLock<MidpointFieldKeys> = PyOnceLock::new();
    KEYS.get_or_init(py, || MidpointFieldKeys {
        name: PyString::intern(py, "name").unbind(),
        house_system: PyString::intern(py, "houses_system_identifier").unbind(),
        house_system_name: PyString::intern(py, "houses_system_name").unbind(),
        fallbacks: PyString::intern(py, "polar_house_fallbacks").unbind(),
        longitude: PyString::intern(py, "abs_pos").unbind(),
        houses: HouseName::ORDERED
            .map(|house| PyString::intern(py, &house.as_str().to_ascii_lowercase()).unbind()),
        // The enum's own spelling table supplies the association. There is no
        // dependency on discriminants or an independently maintained ordering.
        points: AstrologicalPoint::ALL_NAMES
            .iter()
            .map(|name| {
                let point: AstrologicalPoint = name.parse().expect("declared point name");
                (point, PyString::intern(py, &point.key()).unbind())
            })
            .collect(),
    })
}

fn midpoint_longitude(value: Bound<'_, PyAny>, keys: &MidpointFieldKeys) -> PyResult<f64> {
    PublicFieldReader::new(value)?
        .read(&keys.longitude)?
        .extract()
}

/// Read only actual midpoint geometry, preserving the original public parents.
/// Nested point labels, motion/enrichment/provenance and civil fields are never
/// deserialized for this longitude-only operation. Davison keeps its full path.
fn midpoint_parent(
    value: &Bound<'_, PyAny>,
    active: &[AstrologicalPoint],
) -> PyResult<composite::CompositeMidpointParent> {
    let keys = midpoint_field_keys(value.py());
    let reader = PublicFieldReader::new(value.clone())?;
    let name = reader.read(&keys.name)?.extract()?;
    let house_system = extract_model(&reader.read(&keys.house_system)?)?;
    let house_system_name = reader.read(&keys.house_system_name)?.extract()?;
    let fallbacks = extract_model(&reader.read(&keys.fallbacks)?)?;
    let mut cusps = [0.0; 12];
    for (longitude, key) in cusps.iter_mut().zip(&keys.houses) {
        *longitude = midpoint_longitude(reader.read(key)?, keys)?;
    }
    let mut longitudes = Vec::new();
    for point in composite::composite_point_inputs(active, false) {
        let key = keys.points.get(&point).expect("declared midpoint point");
        let value = reader.read(key)?;
        if !value.is_none() {
            longitudes.push((point, midpoint_longitude(value, keys)?));
        }
    }
    Ok(composite::CompositeMidpointParent::from_declared(
        name,
        house_system,
        house_system_name,
        cusps,
        longitudes,
        fallbacks,
    ))
}

/// Project computed point values once; callers retain the original public parents.
fn midpoint_fields<'py>(
    py: Python<'py>,
    result: &composite::CompositeMidpoint,
    inputs: &CompositeInputs<'_>,
) -> PyResult<(Bound<'py, PyDict>, Vec<String>)> {
    let projected = pythonize::pythonize(py, &result.subject)?.cast_into::<PyDict>()?;
    let output = PyDict::new(py);
    let mut point_names = Vec::new();
    for name in CONFIG_FIELDS.iter().copied().chain([
        "name",
        "active_points",
        "coincident_house_cusps",
        "lunar_phase",
        "polar_house_fallbacks",
    ]) {
        output.set_item(
            name,
            projected
                .get_item(name)?
                .unwrap_or_else(|| py.None().into_bound(py)),
        )?;
    }
    for (key, field) in projected.iter() {
        if let Ok(point) = field.cast::<PyDict>()
            && point.contains("point_type")?
        {
            crate::convert::subject::point_fields(point)?;
            output.set_item(&key, point)?;
            point_names.push(key.extract()?);
        }
    }
    output.set_item("first_subject", &inputs.first)?;
    output.set_item("second_subject", &inputs.second)?;
    output.set_item("composite_chart_type", &inputs.chart_type)?;
    output.set_item("house_anchor", &inputs.house_anchor)?;
    output.set_item("house_frame", result.house_frame.as_str())?;
    Ok((output, point_names))
}

/// Preserve child-first validation errors and public state after a rejection,
/// reusing the computed fields without repeating any Core or backend operation.
fn validate_midpoint_children(
    py: Python<'_>,
    fields: &Bound<'_, PyDict>,
    point_names: &[String],
    attributes: &Bound<'_, PyDict>,
) -> PyResult<()> {
    for name in point_names {
        let point = fields
            .get_item(name)?
            .expect("computed midpoint point is present");
        let point = validate_fields(py, "KerykeionPointModel", &point)?;
        fields.set_item(name, &point)?;
        attributes.set_item(name.as_str(), point)?;
    }
    for name in ["coincident_house_cusps", "lunar_phase"] {
        let value = fields
            .get_item(name)?
            .expect("computed midpoint field is present");
        if name == "lunar_phase" && !value.is_none() {
            let model = validate_fields(py, "LunarPhaseModel", &value)?;
            fields.set_item(name, &model)?;
            attributes.set_item(name, model)?;
        } else {
            attributes.set_item(name, value)?;
        }
    }
    attributes.set_item(
        "house_frame",
        fields
            .get_item("house_frame")?
            .expect("computed frame is present"),
    )
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct CompositeInputs<'py> {
    first: Bound<'py, PyAny>,
    second: Bound<'py, PyAny>,
    name: Bound<'py, PyAny>,
    active_points: Bound<'py, PyAny>,
    configuration: Bound<'py, PyDict>,
    chart_type: Bound<'py, PyAny>,
    house_anchor: Bound<'py, PyAny>,
}

#[pyfunction]
#[pyo3(signature = (*, inputs))]
fn composite_midpoint_typed(
    py: Python<'_>,
    inputs: CompositeInputs<'_>,
) -> PyResult<CompositeProjection> {
    let name: String = inputs.name.extract()?;
    let active: Vec<AstrologicalPoint> = extract_model(&inputs.active_points)?;
    let config = pythonize::depythonize(inputs.configuration.as_any())?;
    let anchor = anchor(py, &inputs.house_anchor.extract::<String>()?)?;
    let a = midpoint_parent(&inputs.first, &active)?;
    let b = midpoint_parent(&inputs.second, &active)?;
    let result = composite::composite_midpoint_from_inputs(
        &a,
        &b,
        CompositeRequest {
            name: &name,
            house_anchor: anchor,
            active_points: &active,
            configuration: &config,
        },
        &mut |record| diagnostic(py, record),
    )
    .map_err(|error| core_error(py, error))?;
    // Configuration and inherited fallback records still require the public
    // root validators: the factory's public fields may have been mutated.
    let (fields, point_names) = midpoint_fields(py, &result, &inputs)?;
    let attributes = PyDict::new(py);
    let result = (|| -> PyResult<Py<PyAny>> {
        match validate_fields(py, "CompositeSubjectModel", fields.as_any()) {
            Ok(model) => {
                // The canonical root constructs every nested child once. Publish
                // those same objects so the factory and returned model share them.
                for name in point_names.iter().map(String::as_str).chain([
                    "coincident_house_cusps",
                    "lunar_phase",
                    "house_frame",
                ]) {
                    attributes.set_item(name, model.getattr(name)?)?;
                }
                Ok(model.unbind())
            }
            Err(_) => {
                validate_midpoint_children(py, &fields, &point_names, &attributes)?;
                validate_fields(py, "CompositeSubjectModel", fields.as_any()).map(Bound::unbind)
            }
        }
    })();
    Ok(CompositeProjection::new(attributes, result))
}

fn location(subject: &BaseSubject) -> PyResult<DavisonLocation<'_>> {
    let missing =
        || PyTypeError::new_err("Davison parents require their actual Julian day and location");
    Ok(DavisonLocation {
        julian_day: subject.julian_day.ok_or_else(missing)?,
        lat: subject.lat.ok_or_else(missing)?,
        lng: subject.lng.ok_or_else(missing)?,
        city: subject.city.as_deref().ok_or_else(missing)?,
        nation: subject.nation.as_deref().ok_or_else(missing)?,
    })
}
#[pyfunction]
#[pyo3(signature = (*, inputs, custom_t0, custom_ayan))]
fn composite_davison_typed<'py>(
    py: Python<'py>,
    inputs: CompositeInputs<'py>,
    custom_t0: Option<f64>,
    custom_ayan: Option<f64>,
) -> PyResult<Bound<'py, PyAny>> {
    let captured = CapturedEphe::capture(py)?;
    let name: String = inputs.name.extract()?;
    let active: Vec<AstrologicalPoint> = extract_model(&inputs.active_points)?;
    let config = pythonize::depythonize(inputs.configuration.as_any())?;
    let a = parent(&inputs.first, &active, true)?;
    let b = parent(&inputs.second, &active, true)?;
    let data = composite::composite_davison_request(
        (&a, location(&a)?),
        (&b, location(&b)?),
        CompositeRequest {
            name: &name,
            house_anchor: CompositeHouseAnchor::Auto,
            active_points: &active,
            configuration: &config,
        },
        custom_t0.zip(custom_ayan),
        &captured,
        &mut |record| diagnostic(py, record),
    )
    .map_err(|error| core_error(py, error))?;
    let mut data = data;
    // Explicit optional arguments retain their independent presence outside USER.
    if custom_t0.is_some() {
        data.custom_ayanamsa_t0 = custom_t0;
    }
    if custom_ayan.is_some() {
        data.custom_ayanamsa_ayan_t0 = custom_ayan;
    }
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    let subject = crate::subject_typed::calculate_result(py, &captured, &data, &paths)?;
    let subject = crate::convert::subject::subject_model(py, &subject, data.calculate_nutation)?;
    // The public recast passes complete declared data into the composite,
    // including nested defaults. Read those result fields directly rather
    // than running a Python serializer or retaining sparse producer field sets.
    let document: serde_json::Value = extract_model(&subject)?;
    let declared = pythonize::pythonize(py, &document)?.cast_into::<PyDict>()?;
    let fields = PyDict::new(py);
    for name in crate::convert::models::canonical_fields("AstrologicalBaseModel")
        .expect("canonical base declaration is registered")
        .iter()
        .copied()
        .chain(["is_diurnal"])
    {
        fields.set_item(
            name,
            declared
                .get_item(name)?
                .expect("validated result contains each declared field"),
        )?;
    }
    fields.set_item("first_subject", &inputs.first)?;
    fields.set_item("second_subject", &inputs.second)?;
    fields.set_item("composite_chart_type", "Davison")?;
    validate_fields(py, "CompositeSubjectModel", fields.as_any())
}

type CompositeIdentity<'py> = (Bound<'py, PyAny>, Bound<'py, PyAny>, String, String);

#[pyfunction]
#[pyo3(signature = (*, left, right))]
fn composite_eq_typed(left: CompositeIdentity<'_>, right: CompositeIdentity<'_>) -> PyResult<bool> {
    let identity =
        |fields: CompositeIdentity<'_>| -> PyResult<composite::CompositeFactoryIdentity> {
            Ok(composite::CompositeFactoryIdentity {
                first: extract_model(&fields.0)?,
                second: extract_model(&fields.1)?,
                name: fields.2,
                anchor: fields.3,
            })
        };
    Ok(identity(left)? == identity(right)?)
}

#[pyfunction]
#[pyo3(signature = (*, jd, cal))]
fn predictive_components(
    py: Python<'_>,
    jd: f64,
    cal: Option<i32>,
) -> PyResult<(i32, u8, u8, i64, i64, i64)> {
    let captured = CapturedEphe::capture(py)?;
    kerykeion_core::techniques::predictive::calendar_components_with(
        &captured,
        jd,
        cal.unwrap_or(1) != 0,
    )
    .map_err(|error| core_error(py, error))
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<CompositeProjection>()?;
    module.add_function(wrap_pyfunction!(composite_frame_typed, module)?)?;
    module.add_function(wrap_pyfunction!(composite_place_typed, module)?)?;
    module.add_function(wrap_pyfunction!(composite_cusps_typed, module)?)?;
    module.add_function(wrap_pyfunction!(composite_init_typed, module)?)?;
    module.add_function(wrap_pyfunction!(composite_midpoint_typed, module)?)?;
    module.add_function(wrap_pyfunction!(composite_davison_typed, module)?)?;
    module.add_function(wrap_pyfunction!(composite_eq_typed, module)?)?;
    module.add_function(wrap_pyfunction!(predictive_components, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::construct_model;
    use pyo3::types::{PyCFunction, PyList, PyTuple};
    use std::sync::{
        Arc,
        atomic::{AtomicI64, AtomicUsize, Ordering},
    };

    fn point<'py>(py: Python<'py>, longitude: f64) -> Bound<'py, PyAny> {
        let fields = PyDict::new(py);
        fields.set_item("abs_pos", longitude).unwrap();
        construct_model(py, "KerykeionPointModel", &fields, None).unwrap()
    }

    fn parent<'py>(py: Python<'py>) -> Bound<'py, PyAny> {
        // Declared boundary operands only; this fixture does no astronomy and
        // does not require the natal civil fields unused by midpoint work.
        let fields = PyDict::new(py);
        fields.set_item("name", "Manual parent").unwrap();
        fields.set_item("houses_system_identifier", "P").unwrap();
        fields.set_item("houses_system_name", "Placidus").unwrap();
        fields
            .set_item("polar_house_fallbacks", PyList::empty(py))
            .unwrap();
        for house in HouseName::ORDERED {
            fields
                .set_item(house.as_str().to_ascii_lowercase(), point(py, 1.0))
                .unwrap();
        }
        for kind in composite::composite_point_inputs(&[AstrologicalPoint::Sun], false) {
            fields.set_item(kind.key(), py.None()).unwrap();
        }
        fields.set_item("sun", point(py, 2.0)).unwrap();
        construct_model(py, "AstrologicalSubjectModel", &fields, None).unwrap()
    }

    #[test]
    fn midpoint_keys_cover_each_declared_point_and_ordered_house() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let keys = midpoint_field_keys(py);
            assert_eq!(keys.points.len(), AstrologicalPoint::ALL_NAMES.len());
            for name in AstrologicalPoint::ALL_NAMES {
                let point: AstrologicalPoint = name.parse().unwrap();
                assert_eq!(keys.points[&point].bind(py).to_str().unwrap(), point.key());
            }
            for (house, key) in HouseName::ORDERED.iter().zip(&keys.houses) {
                assert_eq!(
                    key.bind(py).to_str().unwrap(),
                    house.as_str().to_ascii_lowercase()
                );
            }
        });
    }

    #[test]
    fn midpoint_parent_reads_live_models_and_preserves_field_errors() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let parent = parent(py);
            let first = midpoint_parent(&parent, &[AstrologicalPoint::Sun]).unwrap();
            parent.setattr("name", "Changed parent").unwrap();
            let house = parent.getattr("first_house").unwrap();
            house.setattr("abs_pos", 3.0).unwrap();
            parent.setattr("sun", py.None()).unwrap();
            let changed = midpoint_parent(&parent, &[AstrologicalPoint::Sun]).unwrap();
            assert_eq!(first.name, "Manual parent");
            assert_eq!(first.cusp_longitudes[0], 1.0);
            assert_eq!(first.point_longitudes, [(AstrologicalPoint::Sun, 2.0)]);
            assert_eq!(changed.name, "Changed parent");
            assert_eq!(changed.cusp_longitudes[0], 3.0);
            assert!(changed.point_longitudes.is_empty());
            parent.setattr("sun", point(py, 4.0)).unwrap();
            assert_eq!(
                midpoint_parent(&parent, &[AstrologicalPoint::Sun])
                    .unwrap()
                    .point_longitudes,
                [(AstrologicalPoint::Sun, 4.0)]
            );

            house.delattr("abs_pos").unwrap();
            let expected = house.getattr("abs_pos").unwrap_err();
            let actual = midpoint_parent(&parent, &[AstrologicalPoint::Sun])
                .err()
                .unwrap();
            assert!(actual.get_type(py).is(expected.get_type(py)));
            assert_eq!(
                actual.value(py).str().unwrap().to_str().unwrap(),
                expected.value(py).str().unwrap().to_str().unwrap()
            );
            house.setattr("abs_pos", "invalid longitude").unwrap();
            let expected = house
                .getattr("abs_pos")
                .unwrap()
                .extract::<f64>()
                .unwrap_err();
            let actual = midpoint_parent(&parent, &[AstrologicalPoint::Sun])
                .err()
                .unwrap();
            assert!(actual.get_type(py).is(expected.get_type(py)));
            assert_eq!(
                actual.value(py).str().unwrap().to_str().unwrap(),
                expected.value(py).str().unwrap().to_str().unwrap()
            );
        });
    }

    #[test]
    fn midpoint_parent_keeps_current_subclass_attribute_hooks() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let options = PyDict::new(py);
            options.set_item("__module__", "boundary_tests").unwrap();
            options
                .set_item(
                    "__base__",
                    py.import("kerykeion.schemas.models")
                        .unwrap()
                        .getattr("KerykeionPointModel")
                        .unwrap(),
                )
                .unwrap();
            let subclass = py
                .import("pydantic")
                .unwrap()
                .getattr("create_model")
                .unwrap()
                .call(("MidpointPointSubclass",), Some(&options))
                .unwrap();
            let fields = PyDict::new(py);
            fields.set_item("abs_pos", 2.0).unwrap();
            let model = subclass
                .call_method("model_construct", (), Some(&fields))
                .unwrap();
            let current = Arc::new(AtomicI64::new(5));
            let calls = Arc::new(AtomicUsize::new(0));
            let (observed, counted, original) = (
                Arc::clone(&current),
                Arc::clone(&calls),
                model.clone().unbind(),
            );
            let getter = PyCFunction::new_closure(
                py,
                None,
                None,
                move |args: &Bound<'_, PyTuple>,
                      _: Option<&Bound<'_, PyDict>>|
                      -> PyResult<Py<PyAny>> {
                    let py = args.py();
                    let name = args.get_item(args.len() - 1)?.cast_into::<PyString>()?;
                    if name.to_str()? == "abs_pos" {
                        counted.fetch_add(1, Ordering::Relaxed);
                        return Ok((observed.load(Ordering::Relaxed) as f64)
                            .into_pyobject(py)?
                            .into_any()
                            .unbind());
                    }
                    // Keep ordinary lookup for the other fields of this fixture.
                    unsafe {
                        Bound::from_owned_ptr_or_err(
                            py,
                            pyo3::ffi::PyObject_GenericGetAttr(
                                original.bind(py).as_ptr(),
                                name.as_ptr(),
                            ),
                        )
                    }
                    .map(Bound::unbind)
                },
            )
            .unwrap();
            let staticmethod = py
                .import("builtins")
                .unwrap()
                .getattr("staticmethod")
                .unwrap()
                .call1((getter,))
                .unwrap();
            subclass.setattr("__getattribute__", staticmethod).unwrap();
            let parent = parent(py);
            parent.setattr("sun", model).unwrap();
            let first = midpoint_parent(&parent, &[AstrologicalPoint::Sun]).unwrap();
            current.store(6, Ordering::Relaxed);
            let second = midpoint_parent(&parent, &[AstrologicalPoint::Sun]).unwrap();
            assert_eq!(first.point_longitudes, [(AstrologicalPoint::Sun, 5.0)]);
            assert_eq!(second.point_longitudes, [(AstrologicalPoint::Sun, 6.0)]);
            assert_eq!(calls.load(Ordering::Relaxed), 2);
            // Release the captured fixture instance/class cycle explicitly.
            subclass.delattr("__getattribute__").unwrap();
        });
    }
}
