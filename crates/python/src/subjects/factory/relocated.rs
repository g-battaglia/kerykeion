//! Typed relocation over the existing subject and captured ephemeris services.

use kerykeion_core::foundation::models::Subject;
use kerykeion_core::subjects::composite::{RelocationDiagnostic, RelocationOutcome};
use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyString};

use crate::convert::models::canonical_fields;
use crate::convert::{core_error, ephe::CapturedEphe, extract_model, validate_fields};
use crate::subject_typed_backend::SubjectBackend;

/// Make serde-omitted optional values explicit in a copied public record.
/// All required values and collection values come from the typed result; only
/// absent `Option::None` fields are restored. Source copies these records with
/// `model_dump`, which supplies every declared field to the final constructor.
fn copied_fields(fields: &Bound<'_, PyDict>, model: &str) -> PyResult<()> {
    let names = canonical_fields(model)
        .ok_or_else(|| PyTypeError::new_err("missing canonical relocation result declaration"))?;
    for name in names {
        if !fields.contains(*name)? {
            fields.set_item(*name, fields.py().None())?;
        }
    }
    Ok(())
}

/// Project the typed result once, retaining the producer fields of new points.
/// Copied points are independent records, including repeated references in the
/// input: Source serializes each occurrence before final model validation.
fn relocated_fields<'py>(
    py: Python<'py>,
    outcome: &RelocationOutcome,
) -> PyResult<Bound<'py, PyDict>> {
    let fields = pythonize::pythonize(py, &outcome.subject)?.cast_into::<PyDict>()?;
    copied_fields(&fields, "AstrologicalSubjectModel")?;
    for (name, value) in fields.iter() {
        let name = name.cast::<PyString>()?.to_str()?;
        if let Ok(point) = value.cast::<PyDict>() {
            if let Some(rebuilt) = outcome
                .rebuilt_points
                .iter()
                .find(|point| point.field == name)
            {
                for name in ["speed", "declination", "magnitude", "ecliptic_latitude"] {
                    if !point.contains(name)? {
                        point.set_item(name, py.None())?;
                    }
                }
                if rebuilt.retains_provenance {
                    for name in [
                        "source",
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
            } else {
                copied_fields(
                    point,
                    match name {
                        "lunar_phase" => "LunarPhaseModel",
                        "nutation" => "NutationObliquityModel",
                        _ => "KerykeionPointModel",
                    },
                )?;
            }
        } else if let Ok(records) = value.cast::<PyList>() {
            let model = match name {
                "fixed_stars" | "active_midpoints" => "KerykeionPointModel",
                "ephemeris_warnings" => "EphemerisWarningModel",
                _ => continue,
            };
            for record in records.iter() {
                copied_fields(record.cast::<PyDict>()?, model)?;
            }
        }
    }
    Ok(fields)
}

/// Read the declared public model once and execute the shared relocation kernel.
/// The same captured provider serves houses, sect and optional BCE calendar
/// inversion. Named-timezone configuration is read only when it is consumed.
#[pyfunction]
#[pyo3(signature = (*, subject, new_lat, new_lng, new_city, new_nation, new_tz_str))]
fn subject_relocate_typed<'py>(
    py: Python<'py>,
    subject: &Bound<'py, PyAny>,
    new_lat: f64,
    new_lng: f64,
    new_city: String,
    new_nation: String,
    new_tz_str: Option<String>,
) -> PyResult<Bound<'py, PyAny>> {
    let captured = CapturedEphe::capture(py)?;
    let data: Subject = extract_model(subject)?;
    let paths = if data.year >= 1 && new_tz_str.as_ref().is_some_and(|zone| !zone.is_empty()) {
        Some(crate::host_timezone_bridge::python_paths(py)?)
    } else {
        None
    };
    let backend = SubjectBackend {
        captured: &captured,
        gauquelin: false,
        nutation: false,
        presents_provenance: false,
    };
    let outcome = kerykeion_core::subjects::composite::relocate_subject_with_formulas(
        &backend,
        &data,
        kerykeion_core::subjects::composite::RelocationDestination {
            latitude: new_lat,
            longitude: new_lng,
            city: &new_city,
            nation: Some(&new_nation),
            timezone: new_tz_str.as_deref(),
        },
        paths.as_ref(),
        Some(&backend),
        &mut |diagnostic| {
            let (logger, message) = match diagnostic {
                RelocationDiagnostic::PolarFallback(fallback) => {
                    ("kerykeion.ephemeris_backend.backend", fallback.message)
                }
                RelocationDiagnostic::AssumedDiurnal(cause) => {
                    use kerykeion_core::subjects::subject::preparation::effect_warnings::{
                        SECT_PREFIX, SECT_SUFFIX,
                    };
                    (
                        "kerykeion.astrological_subject.factory",
                        format!("{SECT_PREFIX}{cause}{SECT_SUFFIX}"),
                    )
                }
            };
            crate::diagnostics::python_logger(py, logger)
                .and_then(|logger| logger.call_method1("warning", (message,)))
                .map(|_| ())
                .map_err(crate::convert::callback_error)
        },
        None,
    )
    .map_err(|error| core_error(py, error))?;
    let fields = relocated_fields(py, &outcome)?;
    validate_fields(py, "AstrologicalSubjectModel", fields.as_any())
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(subject_relocate_typed, module)?)
}
