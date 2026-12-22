//! Convert canonical subjects once and dispatch chart calculations to Core.

mod projection;
mod request;

use kerykeion_core::foundation::models::{BaseSubject, Subject};
use kerykeion_core::subjects::chart_data::{
    self, AnySubject, ChartSubjectRef, ChartType, SingleChartInput, SingleChartSubjectKind,
};
use kerykeion_core::subjects::composite::CompositeSubject;
use kerykeion_core::techniques::returns::{ReturnSubject, ReturnType};
use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDict, PyType};

use crate::convert::ephe::CapturedEphe;
use crate::convert::subject::base_subject_with_sect;
use crate::convert::{callback_error, core_error, extract_model};
use request::{ChartRequest, KEYS, Prepared};

/// Nominal model class, without reading any subject fields.
#[derive(Clone, Copy)]
enum SubjectKind {
    /// Dated astrological subject.
    Dated,
    /// Composite with its own geometry and two original parents.
    Composite,
    /// Planetary return with a declared return type.
    Return,
}

/// Store only immutable class declarations, never caller instances or calculations.
static SUBJECT_TYPES: PyOnceLock<Vec<(SubjectKind, Py<PyType>)>> = PyOnceLock::new();

/// Classify a subject by its actual class, including subclasses, in declaration order.
fn subject_kind(value: &Bound<'_, PyAny>) -> PyResult<SubjectKind> {
    let py = value.py();
    let classes = SUBJECT_TYPES.get_or_try_init(py, || {
        let models = py.import("kerykeion.schemas.models")?;
        [
            (SubjectKind::Dated, "AstrologicalSubjectModel"),
            (SubjectKind::Composite, "CompositeSubjectModel"),
            (SubjectKind::Return, "PlanetReturnModel"),
        ]
        .into_iter()
        .map(|(kind, name)| Ok((kind, models.getattr(name)?.cast_into::<PyType>()?.unbind())))
        .collect::<PyResult<Vec<_>>>()
    })?;
    let actual = value.get_type();
    for (kind, class) in classes {
        // SAFETY: actual and every declaration are live Python type objects.
        if unsafe {
            pyo3::ffi::PyType_IsSubtype(actual.as_type_ptr(), class.bind(py).as_type_ptr())
        } != 0
        {
            return Ok(*kind);
        }
    }
    Err(PyTypeError::new_err(
        "expected an astrological, composite or planetary return subject model",
    ))
}

/// Convert a complete canonical subject without calling its serialization methods.
pub(crate) fn subject(value: &Bound<'_, PyAny>) -> PyResult<AnySubject> {
    match subject_kind(value)? {
        SubjectKind::Dated => {
            extract_model::<Subject>(value).map(|model| AnySubject::Dated(Box::new(model)))
        }
        SubjectKind::Composite => Ok(AnySubject::Composite(Box::new(CompositeSubject {
            subject: Box::new(base_subject_with_sect(value)?),
            first_subject: Box::new(extract_model(&value.getattr("first_subject")?)?),
            second_subject: Box::new(extract_model(&value.getattr("second_subject")?)?),
            composite_chart_type: extract_model(&value.getattr("composite_chart_type")?)?,
            house_anchor: extract_model(&value.getattr("house_anchor")?)?,
            house_frame: extract_model(&value.getattr("house_frame")?)?,
        }))),
        SubjectKind::Return => Ok(AnySubject::Return(Box::new(ReturnSubject {
            subject: Box::new(base_subject_with_sect(value)?),
            return_type: extract_model(&value.getattr("return_type")?)?,
        }))),
    }
}

/// Read only the geometry a single wheel uses, leaving composite parents in Python.
fn single_subject(value: &Bound<'_, PyAny>) -> PyResult<(BaseSubject, SingleChartSubjectKind)> {
    let kind = match subject_kind(value)? {
        SubjectKind::Dated => SingleChartSubjectKind::Dated,
        SubjectKind::Composite => SingleChartSubjectKind::Composite,
        SubjectKind::Return => SingleChartSubjectKind::Return(extract_model::<ReturnType>(
            &value.getattr("return_type")?,
        )?),
    };
    let fields = crate::convert::models::extract_model_as(value, "AstrologicalBaseModel")?;
    Ok((fields, kind))
}

/// Borrow one of the two supported primary input shapes without boxing the common geometry.
enum Primary<'a> {
    /// Common fields and nominal role for a single wheel.
    Single(SingleChartInput<'a>),
    /// Full subject for comparisons and relationship scores.
    Dual(ChartSubjectRef<'a>),
}

/// Capture the documented geometry seam once, then project the selected wheel.
fn calculate<'py>(
    py: Python<'py>,
    kind: ChartType,
    primary: Primary<'_>,
    second: Option<ChartSubjectRef<'_>>,
    input: Prepared<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let ephe = CapturedEphe::capture_operations(py, &["difdeg2n"])?;
    let operation = if ephe.original("difdeg2n") {
        None
    } else {
        Some(ephe.operation("difdeg2n")?)
    };
    let geometry = |one, two| match operation {
        None => Ok(kerykeion_core::analysis::aspects::difdeg2n(one, two)),
        Some(operation) => operation
            .call1((one, two))
            .and_then(|value| value.extract())
            .map_err(callback_error),
    };
    let diagnostics = |event| crate::orb_adjustments::diagnostic(py, event).map_err(callback_error);
    let (score_active, score_settings) = input.scoring()?;
    let services = chart_data::ChartDataServices {
        aspects: &input.runtime,
        geometry: &geometry,
        diagnostics: &diagnostics,
        score_aspects: &score_active,
        score_settings: &score_settings,
    };
    match primary {
        Primary::Single(first) => {
            let chart = chart_data::calculate_single_chart_data_with_distribution_weights(
                kind,
                first,
                second.map(ChartSubjectRef::fields),
                &input.options,
                &services,
                &input.weights,
            )
            .map_err(|error| core_error(py, error))?;
            projection::single(py, &chart, &input.first)
        }
        Primary::Dual(first) => {
            // Let Core reject a missing partner in the usual role-validation order.
            let partner = || {
                input
                    .second
                    .as_ref()
                    .ok_or_else(|| PyTypeError::new_err("dual chart has no second subject"))
            };
            let chart = chart_data::calculate_dual_chart_data_for_binding(
                kind,
                first,
                second,
                &input.options,
                &services,
                &input.weights,
                &|score| {
                    partner()
                        .and_then(|original| {
                            crate::relationship_score::validate_v1_score(
                                py,
                                score,
                                &input.first,
                                original,
                            )
                        })
                        .map(drop)
                        .map_err(callback_error)
                },
            )
            .map_err(|error| core_error(py, error))?;
            projection::dual(py, chart, &input.first, partner()?)
        }
    }
}

/// Admit the shared keyword record, then read the chart type, subjects and options in order.
#[pyfunction]
#[pyo3(signature = (**request))]
fn chart_factory_create<'py>(
    py: Python<'py>,
    request: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    // Only the trailing score version has a native default. A nullable argument
    // such as second_subject must still be forwarded by each convenience method.
    let input = crate::convert::request::extract::<ChartRequest>(
        py,
        request,
        KEYS,
        &KEYS[..KEYS.len() - 1],
    )?;
    let kind = input.kind(py)?;
    let single;
    let dual;
    let primary = if kind.is_dual() {
        dual = subject(&input.first_subject)?;
        Primary::Dual(dual.as_ref())
    } else {
        let role;
        (single, role) = single_subject(&input.first_subject)?;
        Primary::Single(SingleChartInput {
            fields: (&single).into(),
            kind: role,
        })
    };
    let second = input.second_subject.as_ref().map(subject).transpose()?;
    calculate(
        py,
        kind,
        primary,
        second.as_ref().map(AnySubject::as_ref),
        input.prepare(py)?,
    )
}

/// Register the shared entry point used by all public chart factory methods.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(chart_factory_create, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Check the typed conversion independently of ephemeris calculations.

    use super::*;
    use crate::convert::construct_model;
    use kerykeion_core::foundation::enums::HouseName;
    use pythonize::pythonize;
    use serde_json::json;

    /// A return can have diurnal, nocturnal or absent sect without changing its role.
    #[test]
    fn typed_return_projection_preserves_all_sect_states() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let fields = pythonize(
                py,
                &json!({
                    "name":"Manual return", "zodiac_type":"Tropical",
                    "houses_system_identifier":"P", "houses_system_name":"Placidus",
                    "perspective_type":"Apparent Geocentric", "return_type":"Solar",
                    "houses_names_list":HouseName::ORDERED, "active_points":[]
                }),
            )
            .unwrap()
            .cast_into::<PyDict>()
            .unwrap();
            // Independent model inputs: identical zero-degree houses suffice
            // to exercise transport; this test performs no astronomy.
            for house in HouseName::ORDERED {
                let point = pythonize(
                    py,
                    &json!({
                        "name":house.as_str(), "quality":"Cardinal", "element":"Fire",
                        "sign":"Ari", "sign_num":0, "position":0.0, "abs_pos":0.0,
                        "emoji":"♈", "point_type":"House"
                    }),
                )
                .unwrap()
                .cast_into::<PyDict>()
                .unwrap();
                fields
                    .set_item(
                        house.as_str().to_ascii_lowercase(),
                        construct_model(py, "KerykeionPointModel", &point, None).unwrap(),
                    )
                    .unwrap();
            }
            for expected in [Some(true), Some(false), None] {
                fields.set_item("is_diurnal", expected).unwrap();
                let model = construct_model(py, "PlanetReturnModel", &fields, None).unwrap();
                let AnySubject::Return(projected) = subject(&model).unwrap() else {
                    panic!("canonical return changed its nominal kind");
                };
                assert_eq!(projected.subject.is_diurnal, expected);
                assert_eq!(projected.return_type, ReturnType::Solar);
            }
        });
    }
}
