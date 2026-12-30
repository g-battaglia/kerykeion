//! Canonical public subject construction from a completed typed Core result.

use kerykeion_core::foundation::models::{BaseSubject, Subject};
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDict, PyList, PyString};

/// Read shared geometry and the optional sect without requiring birth metadata.
///
/// Composite charts have no single birth time. Their `is_diurnal` field is
/// declared separately from the common geometry and may legitimately be `None`.
pub(crate) fn base_subject_with_sect(value: &Bound<'_, PyAny>) -> PyResult<BaseSubject> {
    let mut subject: BaseSubject = super::models::extract_model_as(value, "AstrologicalBaseModel")?;
    subject.is_diurnal = super::extract_model(&value.getattr("is_diurnal")?)?;
    Ok(subject)
}

/// Construct the public natal model, including explicit producer field sets.
///
/// All numeric values and chart decisions are already computed by Core. The
/// extra absent entries below are declarations the public producer explicitly
/// passes, rather than calculated defaults. Pydantic constructs all nested
/// models once; its validation errors propagate without alternate projection.
pub(crate) fn subject_model<'py>(
    py: Python<'py>,
    subject: &Subject,
    calculate_nutation: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let fields = super::models::project(py, subject)?.cast_into::<PyDict>()?;
    for name in [
        "altitude",
        "sidereal_mode",
        "ayanamsa_value",
        "lunar_phase",
        "nakshatra_ayanamsa",
        "nakshatra_ayanamsa_value",
    ] {
        if !fields.contains(name)? {
            fields.set_item(name, py.None())?;
        }
    }
    if calculate_nutation && !fields.contains("nutation")? {
        fields.set_item("nutation", py.None())?;
    }
    // This factory does not calculate midpoint products. The public declaration
    // supplies that independent empty default rather than marking it as set.
    fields.del_item("active_midpoints")?;
    if subject.polar_house_fallbacks.is_empty() {
        fields.del_item("polar_house_fallbacks")?;
    }
    if let Some(warnings) = fields.get_item("ephemeris_warnings")? {
        for warning in warnings.cast::<PyList>()?.iter() {
            warning_fields(warning.cast::<PyDict>()?)?;
        }
    }
    for (_, field) in fields.iter() {
        if let Ok(point) = field.cast::<PyDict>() {
            if point.contains("point_type")? {
                point_fields(point)?;
            }
        } else if let Ok(points) = field.cast::<PyList>() {
            for point in points.iter() {
                if let Ok(point) = point.cast::<PyDict>()
                    && point.contains("point_type")?
                {
                    point_fields(point)?;
                }
            }
        }
    }
    super::models::validate_fields(py, "AstrologicalSubjectModel", fields.as_any())
}

/// Preserve absent coverage operands explicitly passed by the warning producer.
///
/// Core's compact serde representation omits absent bounds, while the public
/// factory supplies both keys, including null. Restore only declaration presence
/// on newly produced records; existing values and caller-loaded models are not
/// changed, and no coverage lookup or calculation occurs here.
fn warning_fields(warning: &Bound<'_, PyDict>) -> PyResult<()> {
    for name in ["coverage_start_jd", "coverage_end_jd"] {
        if !warning.contains(name)? {
            warning.set_item(name, warning.py().None())?;
        }
    }
    Ok(())
}

/// Preserve the four optional operands explicitly passed by the point producer.
pub(crate) fn point_fields(point: &Bound<'_, PyDict>) -> PyResult<()> {
    // The same four declaration keys serve every produced point. Retain only
    // immutable keys; values and explicit presence are inspected on each call.
    static OPERANDS: PyOnceLock<[Py<PyString>; 4]> = PyOnceLock::new();
    let py = point.py();
    let names = OPERANDS.get_or_init(py, || {
        ["speed", "declination", "magnitude", "ecliptic_latitude"]
            .map(|name| PyString::intern(py, name).unbind())
    });
    for name in names {
        let name = name.bind(py);
        if !point.contains(name)? {
            point.set_item(name, py.None())?;
        }
    }
    // Antipodes explicitly copy every provenance field, including nulls. Lots
    // assign only metadata reported by their primaries. Both say "Derived",
    // so identify the declaration through Core's canonical antipode table;
    // the shared source label alone cannot recover the public field set.
    let source = point.get_item("source")?;
    let provenance = source
        .as_ref()
        .map(|value| value.extract::<Option<&str>>())
        .transpose()?
        .flatten();
    let name = point.get_item("name")?;
    let name = name
        .as_ref()
        .map(|value| value.extract::<&str>())
        .transpose()?;
    if provenance == Some("Derived")
        && name.is_some_and(|name| {
            kerykeion_core::configuration::settings::OPPOSITE_PAIRS_ORDERED
                .iter()
                .any(|(point, _)| point.as_str() == name)
        })
    {
        for name in [
            "precision_class",
            "ephemeris_coverage_start_jd",
            "ephemeris_coverage_end_jd",
            "source_reviewed",
        ] {
            if !point.contains(name)? {
                point.set_item(name, py.None())?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omission_coverage_declarations_keep_explicit_nulls_and_existing_words() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let warning = PyDict::new(py);
            warning
                .set_item("code", "ephemeris_calculation_failed")
                .unwrap();
            warning_fields(&warning).unwrap();
            assert_eq!(warning.len(), 3);
            for name in ["coverage_start_jd", "coverage_end_jd"] {
                assert!(warning.get_item(name).unwrap().unwrap().is_none());
            }
            warning.set_item("coverage_start_jd", -0.0_f64).unwrap();
            warning_fields(&warning).unwrap();
            let start = warning
                .get_item("coverage_start_jd")
                .unwrap()
                .unwrap()
                .extract::<f64>()
                .unwrap();
            assert_eq!(start.to_bits(), (-0.0_f64).to_bits());
            assert!(
                warning
                    .get_item("coverage_end_jd")
                    .unwrap()
                    .unwrap()
                    .is_none()
            );
            assert_eq!(warning.len(), 3);
        });
    }

    #[test]
    fn point_operands_keep_current_values_and_explicit_presence() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let point = PyDict::new(py);
            point.set_item("speed", 2.5).unwrap();
            point_fields(&point).unwrap();
            assert_eq!(point.len(), 4);
            assert_eq!(
                point
                    .get_item("speed")
                    .unwrap()
                    .unwrap()
                    .extract::<f64>()
                    .unwrap(),
                2.5
            );
            assert!(point.get_item("magnitude").unwrap().unwrap().is_none());
            point.set_item("magnitude", 1.0).unwrap();
            point.del_item("declination").unwrap();
            point_fields(&point).unwrap();
            assert_eq!(
                point
                    .get_item("magnitude")
                    .unwrap()
                    .unwrap()
                    .extract::<f64>()
                    .unwrap(),
                1.0
            );
            assert!(point.get_item("declination").unwrap().unwrap().is_none());
        });
    }

    #[test]
    fn derived_points_retain_explicit_null_provenance_fields() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let point = PyDict::new(py);
            point.set_item("name", "Descendant").unwrap();
            point.set_item("source", "Derived").unwrap();
            point.set_item("precision_class", "ephemeris").unwrap();
            point_fields(&point).unwrap();
            assert_eq!(point.len(), 10);
            assert_eq!(
                point
                    .get_item("precision_class")
                    .unwrap()
                    .unwrap()
                    .extract::<String>()
                    .unwrap(),
                "ephemeris"
            );
            for name in [
                "ephemeris_coverage_start_jd",
                "ephemeris_coverage_end_jd",
                "source_reviewed",
            ] {
                assert!(point.get_item(name).unwrap().unwrap().is_none());
            }
        });
    }

    #[test]
    fn lots_keep_absent_provenance_fields_absent() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let point = PyDict::new(py);
            point.set_item("name", "Pars_Fortunae").unwrap();
            point.set_item("source", "Derived").unwrap();
            point_fields(&point).unwrap();
            assert_eq!(point.len(), 6);
            for name in [
                "precision_class",
                "ephemeris_coverage_start_jd",
                "ephemeris_coverage_end_jd",
                "source_reviewed",
            ] {
                assert!(!point.contains(name).unwrap());
            }
        });
    }
}
