//! Typed solar-arc result construction and the shared captured ephemeris seam.
use crate::convert::core_error;
use crate::convert::ephe::CapturedEphe;
use crate::secondary_progressions::{self as shared, Calendar};
use kerykeion_core::{
    foundation::models::Subject,
    techniques::progressions::{self, SolarArcOptions},
};
use pyo3::{
    prelude::*,
    types::{PyBool, PyDict, PyFloat, PyInt, PyList, PySet, PyString, PyTuple, PyType},
};

use std::{collections::HashMap, rc::Rc};

/// Immutable boundary data and public construction metadata for one subject.
/// Shared nested inputs have one node, so projecting the result keeps their
/// aliases while giving every mutable value an independent output allocation.
struct PublicField<'py> {
    value: PublicFieldValue<'py>,
}
enum PublicFieldValue<'py> {
    Scalar(Bound<'py, PyAny>, serde_json::Value),
    List(Vec<Rc<PublicField<'py>>>),
    Tuple(Vec<Rc<PublicField<'py>>>),
    Set(Vec<Rc<PublicField<'py>>>),
    Map(Vec<(String, Rc<PublicField<'py>>)>),
    Model {
        class: Bound<'py, PyType>,
        fields: Vec<(String, Rc<PublicField<'py>>)>,
        fields_set: Vec<String>,
    },
}
impl<'py> PublicField<'py> {
    fn data(&self) -> serde_json::Value {
        match &self.value {
            PublicFieldValue::Scalar(_, value) => value.clone(),
            PublicFieldValue::List(values)
            | PublicFieldValue::Tuple(values)
            | PublicFieldValue::Set(values) => {
                serde_json::Value::Array(values.iter().map(|value| value.data()).collect())
            }
            PublicFieldValue::Map(fields) => serde_json::Value::Object(
                fields
                    .iter()
                    .map(|(name, value)| (name.clone(), value.data()))
                    .collect(),
            ),
            PublicFieldValue::Model { fields, .. } => serde_json::Value::Object(
                fields
                    .iter()
                    .map(|(name, value)| (name.clone(), value.data()))
                    .collect(),
            ),
        }
    }
    /// Construct from captured typed data; no caller field is read here.
    fn construct(
        &self,
        py: Python<'py>,
        projected: &mut HashMap<usize, Py<PyAny>>,
        changes: &HashMap<usize, HashMap<String, Rc<PublicField<'py>>>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        if let PublicFieldValue::Scalar(value, _) = &self.value {
            return Ok(value.clone());
        }
        let identity = self as *const Self as usize;
        if let Some(value) = projected.get(&identity) {
            return Ok(value.bind(py).clone());
        }
        let result = match &self.value {
            PublicFieldValue::Scalar(value, _) => value.clone(),
            PublicFieldValue::List(values) => {
                let result = PyList::empty(py);
                for value in values {
                    result.append(value.construct(py, projected, changes)?)?;
                }
                result.into_any()
            }
            PublicFieldValue::Tuple(values) => PyTuple::new(
                py,
                values
                    .iter()
                    .map(|value| value.construct(py, projected, changes))
                    .collect::<PyResult<Vec<_>>>()?,
            )?
            .into_any(),
            PublicFieldValue::Set(values) => {
                let result = PySet::empty(py)?;
                for value in values {
                    result.add(value.construct(py, projected, changes)?)?;
                }
                result.into_any()
            }
            PublicFieldValue::Map(fields) => {
                let result = PyDict::new(py);
                for (name, value) in fields {
                    result.set_item(name, value.construct(py, projected, changes)?)?;
                }
                result.into_any()
            }
            PublicFieldValue::Model {
                class,
                fields,
                fields_set,
            } => {
                let arguments = PyDict::new(py);
                let replacements = changes.get(&identity);
                let mut fields_set = fields_set.clone();
                for (name, value) in fields {
                    let value = replacements
                        .and_then(|values| values.get(name))
                        .unwrap_or(value);
                    arguments.set_item(name, value.construct(py, projected, changes)?)?;
                }
                if let Some(replacements) = replacements {
                    for name in replacements.keys() {
                        if !fields_set.contains(name) {
                            fields_set.push(name.clone());
                        }
                    }
                }
                arguments.set_item("_fields_set", PySet::new(py, &fields_set)?)?;
                class.call_method("model_construct", (), Some(&arguments))?
            }
        };
        projected.insert(identity, result.clone().unbind());
        Ok(result)
    }
}

/// Convert a typed result field without creating a public model or serializer.
fn result_field<'py>(py: Python<'py>, value: serde_json::Value) -> PyResult<Rc<PublicField<'py>>> {
    use serde_json::Value;
    let value = match value {
        Value::Array(values) => PublicFieldValue::List(
            values
                .into_iter()
                .map(|value| result_field(py, value))
                .collect::<PyResult<_>>()?,
        ),
        Value::Object(values) => PublicFieldValue::Map(
            values
                .into_iter()
                .map(|(name, value)| Ok((name, result_field(py, value)?)))
                .collect::<PyResult<_>>()?,
        ),
        value => PublicFieldValue::Scalar(pythonize::pythonize(py, &value)?, value),
    };
    Ok(Rc::new(PublicField { value }))
}
fn captured_model_field<'a, 'py>(
    value: &'a PublicField<'py>,
    name: &str,
) -> PyResult<&'a Rc<PublicField<'py>>> {
    let PublicFieldValue::Model { fields, .. } = &value.value else {
        return Err(pyo3::exceptions::PyTypeError::new_err(
            "expected a canonical subject model",
        ));
    };
    fields
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
        .ok_or_else(|| {
            pyo3::exceptions::PyTypeError::new_err(format!("missing declared subject field {name}"))
        })
}

/// Capture declared subject fields once, before any calculation or callback.
/// Scalars are immutable, containers are owned Rust vectors, and canonical
/// model metadata comes from the shared declaration registry. This converter
/// accepts the public subject schema rather than arbitrary Python objects.
fn capture_public_field<'py>(
    value: &Bound<'py, PyAny>,
    captured: &mut HashMap<usize, Rc<PublicField<'py>>>,
) -> PyResult<Rc<PublicField<'py>>> {
    use serde_json::Value;
    let scalar = if value.is_none() {
        Some(Value::Null)
    } else if value.is_instance_of::<PyBool>() {
        Some(Value::Bool(value.extract()?))
    } else if value.is_instance_of::<PyString>() {
        Some(Value::String(value.extract()?))
    } else if value.is_instance_of::<PyInt>() {
        Some(match value.extract::<i64>() {
            Ok(number) => Value::from(number),
            Err(_) => Value::from(value.extract::<u64>()?),
        })
    } else if value.is_instance_of::<PyFloat>() {
        Some(
            serde_json::Number::from_f64(value.extract()?)
                .map(Value::Number)
                .ok_or_else(|| {
                    pyo3::exceptions::PyTypeError::new_err("model numbers must be finite")
                })?,
        )
    } else {
        None
    };
    if let Some(data) = scalar {
        return Ok(Rc::new(PublicField {
            value: PublicFieldValue::Scalar(value.clone(), data),
        }));
    }
    let identity = value.as_ptr() as usize;
    if let Some(value) = captured.get(&identity) {
        return Ok(value.clone());
    }
    let fields = if let Ok(values) = value.cast::<PyList>() {
        PublicFieldValue::List(
            values
                .iter()
                .map(|value| capture_public_field(&value, captured))
                .collect::<PyResult<_>>()?,
        )
    } else if let Ok(values) = value.cast::<PyTuple>() {
        PublicFieldValue::Tuple(
            values
                .iter()
                .map(|value| capture_public_field(&value, captured))
                .collect::<PyResult<_>>()?,
        )
    } else if let Ok(values) = value.cast::<PySet>() {
        PublicFieldValue::Set(
            values
                .iter()
                .map(|value| capture_public_field(&value, captured))
                .collect::<PyResult<_>>()?,
        )
    } else if let Ok(values) = value.cast::<PyDict>() {
        PublicFieldValue::Map(
            values
                .iter()
                .map(|(key, value)| Ok((key.extract()?, capture_public_field(&value, captured)?)))
                .collect::<PyResult<_>>()?,
        )
    } else {
        let declarations = crate::convert::models::declared_fields(value)?.ok_or_else(|| {
            pyo3::exceptions::PyTypeError::new_err("expected a canonical public subject field")
        })?;
        PublicFieldValue::Model {
            class: value.get_type(),
            fields: declarations
                .iter()
                .map(|name| {
                    Ok((
                        (*name).to_owned(),
                        capture_public_field(&value.getattr(*name)?, captured)?,
                    ))
                })
                .collect::<PyResult<_>>()?,
            fields_set: value
                .getattr("model_fields_set")?
                .cast::<PySet>()?
                .iter()
                .map(|name| name.extract())
                .collect::<PyResult<_>>()?,
        }
    };
    let result = Rc::new(PublicField { value: fields });
    captured.insert(identity, result.clone());
    Ok(result)
}

/// Any replaced `ephe` function keeps the complete original call sequence: an
/// omitted star, angle or trace call could have failed or been observed.
fn sun_request(
    natal: &Subject,
    prepared: progressions::PreparedProgression,
    captured: &CapturedEphe<'_>,
) -> progressions::PreparedProgression {
    let is_unobservable = captured.is_original()
        && captured
            .with_native(|backend| prepared.may_read_only_the_sun(backend))
            .unwrap_or(false);
    if is_unobservable {
        prepared.reading_only_the_sun(natal)
    } else {
        prepared
    }
}

/// The same Solar/Secondary admission stages over the captured public fields.
/// Calendar callbacks and Core calculation never reread the caller's model.
fn directed_arc<'py>(
    py: Python<'py>,
    fields: serde_json::Value,
    iso: Option<&str>,
    year: Option<i32>,
    settings: &progressions::ProgressionSettings,
    captured: &CapturedEphe<'py>,
) -> PyResult<(Subject, f64, Option<f64>)> {
    use kerykeion_core::KerykeionError;
    let fail = |message: &str| core_error(py, KerykeionError::InvalidConfiguration(message.into()));
    if fields["sun"].is_null() {
        return Err(fail(
            "Natal subject is missing the Sun — cannot compute solar arc.",
        ));
    }
    if iso.is_none() == year.is_none() {
        return Err(fail(
            "Pass exactly one of `target_iso_utc_datetime` or `target_year`.",
        ));
    }
    let calendar = Calendar { ephe: captured };
    progressions::progression_target_with_calendar(&calendar, iso, year)
        .map_err(|error| core_error(py, error))?;
    if fields["julian_day"].is_null() {
        return Err(fail(
            "Natal subject is missing Julian Day - cannot progress.",
        ));
    }
    let target = progressions::progression_target_with_calendar(&calendar, iso, year)
        .map_err(|error| core_error(py, error))?;
    let name = progressions::progression_name(
        fields["name"].as_str().ok_or_else(|| {
            pyo3::exceptions::PyTypeError::new_err("subject name must be a string")
        })?,
        target,
        None,
        &calendar,
    )
    .map_err(|error| core_error(py, error))?;
    if fields["lng"].is_null() || fields["lat"].is_null() {
        return Err(fail(
            "Natal subject is missing longitude/latitude — cannot progress.",
        ));
    }
    let natal: Subject = serde_json::from_value(fields)
        .map_err(|error| pyo3::exceptions::PyTypeError::new_err(error.to_string()))?;
    let prepared =
        progressions::prepare_at_target(&natal, target, name, settings, &calendar, &|day| {
            shared::warning(py, day)
        })
        .map_err(|error| core_error(py, error))?;
    let (progressed, _) = shared::recast(py, captured, sun_request(&natal, prepared, captured))?;
    let (arc, speed) = progressions::arc_from_subjects(&natal, &progressed)
        .map_err(|error| core_error(py, error))?;
    Ok((natal, arc, speed))
}

fn arc<'py>(
    py: Python<'py>,
    natal: &Bound<'py, PyAny>,
    iso: Option<&str>,
    year: Option<i32>,
    settings: &progressions::ProgressionSettings,
    captured: &CapturedEphe<'py>,
) -> PyResult<(Subject, f64, f64, Option<f64>)> {
    if natal.getattr("sun")?.is_none() {
        return Err(core_error(
            py,
            kerykeion_core::KerykeionError::InvalidConfiguration(
                "Natal subject is missing the Sun — cannot compute solar arc.".into(),
            ),
        ));
    }
    if iso.is_none() == year.is_none() {
        return Err(core_error(
            py,
            kerykeion_core::KerykeionError::InvalidConfiguration(
                "Pass exactly one of `target_iso_utc_datetime` or `target_year`.".into(),
            ),
        ));
    }
    let calendar = Calendar { ephe: captured };
    let target = progressions::progression_target_with_calendar(&calendar, iso, year)
        .map_err(|error| core_error(py, error))?;
    let (natal, prepared) = shared::prepare(py, natal, iso, year, None, settings, &calendar)?;
    let (progressed, _) = shared::recast(py, captured, sun_request(&natal, prepared, captured))?;
    let (arc, speed) = progressions::arc_from_subjects(&natal, &progressed)
        .map_err(|error| core_error(py, error))?;
    Ok((natal, arc, target, speed))
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct SolarArcComputeRequest<'py> {
    natal: Bound<'py, PyAny>,
    iso: Option<String>,
    year: Option<i32>,
    active: Bound<'py, PyAny>,
    enabled: bool,
    orb: f64,
    aspects: Bound<'py, PyAny>,
    adjustments: Bound<'py, PyAny>,
    strategy: String,
    days: f64,
    default_points: Vec<String>,
    ptolemaic: Vec<String>,
    aspect_table: Bound<'py, PyAny>,
    result_type: Bound<'py, PyType>,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn solar_arc_compute<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let SolarArcComputeRequest {
        natal: bound_natal,
        iso,
        year,
        active: bound_active,
        enabled,
        orb,
        aspects: bound_aspects,
        adjustments: bound_adjustments,
        strategy,
        days,
        default_points,
        ptolemaic,
        aspect_table: bound_aspect_table,
        result_type: bound_result_type,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "natal",
            "iso",
            "year",
            "active",
            "enabled",
            "orb",
            "aspects",
            "adjustments",
            "strategy",
            "days",
            "default_points",
            "ptolemaic",
            "aspect_table",
            "result_type",
        ],
        &[
            "natal",
            "iso",
            "year",
            "active",
            "enabled",
            "orb",
            "aspects",
            "adjustments",
            "strategy",
            "days",
            "default_points",
            "ptolemaic",
            "aspect_table",
            "result_type",
        ],
    )?;
    let natal = &bound_natal;
    let active = &bound_active;
    let aspects = &bound_aspects;
    let adjustments = &bound_adjustments;
    let aspect_table = &bound_aspect_table;
    let result_type = &bound_result_type;
    let common = shared::options(py, active, enabled, orb, aspects, adjustments, true)?;
    let options = SolarArcOptions {
        active_points: common.active_points,
        compute_aspects: common.compute_aspects,
        aspect_orb: common.aspect_orb,
        aspects: common.aspects,
        point_orb_adjustments: common.point_orb_adjustments,
        point_orb_adjustment_strategy: if common.compute_aspects {
            crate::orb_adjustments::strategy(&strategy)?
        } else {
            common.point_orb_adjustment_strategy
        },
    };
    let settings = shared::settings(days, default_points, ptolemaic, aspect_table)?;
    let captured = CapturedEphe::capture(py)?;
    let calendar = Calendar { ephe: &captured };
    let (natal, arc, target, _) = arc(py, natal, iso.as_deref(), year, &settings, &captured)?;
    let result = progressions::solar_result_with_services(
        &natal,
        arc,
        target,
        &options,
        &settings,
        &calendar,
        &|one, two| shared::geometry(&captured, one, two),
    )
    .map_err(|error| core_error(py, error))?;
    crate::convert::models::validate_registered_model(
        result_type.as_any(),
        &pythonize::pythonize(py, &result)?,
    )
}
#[pyfunction]
#[pyo3(signature=(*, natal, iso, year, mapping_days, speed_days))]
fn solar_arc_directed<'py>(
    py: Python<'py>,
    natal: &Bound<'py, PyAny>,
    iso: Option<String>,
    year: Option<i32>,
    mapping_days: f64,
    speed_days: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let snapshot = capture_public_field(natal, &mut HashMap::new())?;
    let captured = CapturedEphe::capture(py)?;
    let settings = progressions::ProgressionSettings {
        days_per_year: mapping_days,
        ..Default::default()
    };
    let (typed, arc, speed) = directed_arc(
        py,
        snapshot.data(),
        iso.as_deref(),
        year,
        &settings,
        &captured,
    )?;
    let speed = speed.ok_or_else(|| {
        core_error(
            py,
            kerykeion_core::KerykeionError::InvalidConfiguration(
                "Progressed Sun is missing speed — cannot compute directed motion.".into(),
            ),
        )
    })?;
    let result =
        progressions::directed_subject_projection_from_arc(&typed, arc, speed / speed_days)
            .map_err(|error| core_error(py, error))?;
    let mut changes: HashMap<usize, HashMap<String, Rc<PublicField<'py>>>> = HashMap::new();
    let root = Rc::as_ptr(&snapshot) as usize;
    changes.entry(root).or_default().insert(
        "name".into(),
        result_field(py, result.subject.name.clone().into())?,
    );
    for change in result.points {
        let original = captured_model_field(&snapshot, &change.point.as_str().to_lowercase())?;
        let fields = serde_json::to_value(&change.value)
            .map_err(|error| pyo3::exceptions::PyTypeError::new_err(error.to_string()))?;
        let replacements = changes.entry(Rc::as_ptr(original) as usize).or_default();
        for name in [
            "abs_pos",
            "sign",
            "sign_num",
            "position",
            "speed",
            "retrograde",
            "motion_state",
            "quality",
            "element",
            "emoji",
            "essential_dignity",
            "dignity_score",
            "decan_number",
            "decan_ruler",
            "term_ruler",
            "nakshatra",
            "nakshatra_number",
            "nakshatra_pada",
            "nakshatra_lord",
            "azimuth",
            "altitude_above_horizon",
            "gauquelin_sector",
        ] {
            replacements.insert(name.into(), result_field(py, fields[name].clone())?);
        }
        if change.house_written {
            replacements.insert("house".into(), result_field(py, fields["house"].clone())?);
        }
    }
    if result.midpoints_written {
        let class = py
            .import("kerykeion.schemas.models")?
            .getattr("KerykeionPointModel")?
            .cast_into::<PyType>()?;
        let mut points = Vec::new();
        for point in &result.subject.active_midpoints {
            let data = serde_json::to_value(point)
                .map_err(|error| pyo3::exceptions::PyTypeError::new_err(error.to_string()))?;
            let mut fields = Vec::new();
            for name in [
                "name",
                "quality",
                "element",
                "sign",
                "sign_num",
                "position",
                "abs_pos",
                "emoji",
                "point_type",
                "house",
                "retrograde",
            ] {
                fields.push((name.to_owned(), result_field(py, data[name].clone())?));
            }
            let fields_set = fields.iter().map(|(name, _)| name.clone()).collect();
            points.push(Rc::new(PublicField {
                value: PublicFieldValue::Model {
                    class: class.clone(),
                    fields,
                    fields_set,
                },
            }));
        }
        changes.entry(root).or_default().insert(
            "active_midpoints".into(),
            Rc::new(PublicField {
                value: PublicFieldValue::List(points),
            }),
        );
    }
    snapshot.construct(py, &mut HashMap::new(), &changes)
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(solar_arc_compute, module)?)?;
    module.add_function(wrap_pyfunction!(solar_arc_directed, module)?)?;
    Ok(())
}
