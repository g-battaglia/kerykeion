//! Typed secondary progressions and shared captured predictive services.
use crate::convert::ephe::CapturedEphe;
use crate::convert::subject::subject_model;
use crate::convert::{callback_error, core_error, extract_model};
use kerykeion_core::{
    KerykeionError, Result,
    foundation::models::Subject,
    techniques::progressions::{
        self, PreparedProgression, ProgressionCalendar, ProgressionOptions, ProgressionSettings,
    },
};
use pyo3::{
    prelude::*,
    types::{PyBytes, PyDict, PyString, PyType},
};

pub(crate) struct Calendar<'a, 'py> {
    pub(crate) ephe: &'a CapturedEphe<'py>,
}
impl ProgressionCalendar for Calendar<'_, '_> {
    fn julday(&self, y: i32, m: u8, d: u8, h: f64, g: bool) -> Result<f64> {
        self.ephe.julday(y, m, d, h, g).map_err(callback_error)
    }
    fn revjul(&self, jd: f64, g: bool) -> Result<(i32, u8, u8, f64)> {
        self.ephe.revjul(jd, g).map_err(callback_error)
    }
}
pub(crate) fn geometry(captured: &CapturedEphe<'_>, one: f64, two: f64) -> Result<f64> {
    if captured.original("difdeg2n") {
        Ok(kerykeion_core::analysis::aspects::difdeg2n(one, two))
    } else {
        captured
            .operation("difdeg2n")
            .and_then(|function| function.call1((one, two)))
            .and_then(|result| result.extract())
            .map_err(callback_error)
    }
}
pub(crate) fn settings(
    days: f64,
    points: Vec<String>,
    ptolemaic: Vec<String>,
    table: &Bound<'_, PyAny>,
) -> PyResult<ProgressionSettings> {
    let aspects = table
        .try_iter()?
        .map(|item| {
            let item = item?;
            Ok(kerykeion_core::analysis::aspects::AspectSetting {
                degree: item.get_item("degree")?.extract()?,
                name: item.get_item("name")?.extract()?,
                orb: 0.0,
            })
        })
        .collect::<PyResult<_>>()?;
    Ok(ProgressionSettings {
        days_per_year: days,
        predictive_points: points,
        ptolemaic_aspects: ptolemaic,
        aspect_settings: aspects,
    })
}
pub(crate) fn sequence(value: &Bound<'_, PyAny>, label: &str) -> PyResult<Option<Vec<String>>> {
    if value.is_none() {
        return Ok(None);
    }
    let py = value.py();
    if value.is_instance_of::<PyString>() || value.is_instance_of::<PyBytes>() {
        return Err(core_error(
            py,
            KerykeionError::InvalidConfiguration(format!(
                "`{label}` must be a sequence of {} names, not a single string.",
                if label == "aspects" {
                    "aspect"
                } else {
                    "point"
                }
            )),
        ));
    }
    value
        .try_iter()?
        .map(|value| {
            let value = value?;
            if !value.is_instance_of::<PyString>() {
                let typ = value.get_type().name()?.to_string();
                return Err(core_error(
                    py,
                    KerykeionError::InvalidConfiguration(format!(
                        "`active_points` entries must be strings; got {typ}."
                    )),
                ));
            }
            value.extract()
        })
        .collect::<PyResult<Vec<_>>>()
        .map(Some)
}
pub(crate) fn options(
    py: Python<'_>,
    active: &Bound<'_, PyAny>,
    enabled: bool,
    orb: f64,
    aspects: &Bound<'_, PyAny>,
    adjustments: &Bound<'_, PyAny>,
    always_active: bool,
) -> PyResult<ProgressionOptions> {
    let (table, order) = crate::orb_adjustments::table(adjustments)?;
    let diagnostic =
        |record| crate::orb_adjustments::diagnostic(py, record).map_err(callback_error);
    kerykeion_core::analysis::aspects::orb_adjustments::validate(
        table.as_ref(),
        Some(&order),
        Some(&diagnostic),
    )
    .map_err(|error| core_error(py, error))?;
    Ok(ProgressionOptions {
        active_points: if enabled || always_active {
            sequence(active, "active_points")?
        } else {
            None
        },
        compute_aspects: enabled,
        aspect_orb: orb,
        aspects: if enabled {
            sequence(aspects, "aspects")?
        } else {
            None
        },
        point_orb_adjustments: table,
        point_orb_adjustment_strategy: Default::default(),
    })
}
pub(crate) fn warning(py: Python<'_>, day: f64) -> Result<()> {
    py.import("logging").and_then(|logging|logging.call_method1("warning",("Progressed JD %.6f falls in the ~2-day gap before 1 CE Jan 1 (proleptic Gregorian) that birth-data components cannot represent; clamping to 1 BCE Dec 31 23:59:59 Julian (error < ~2.5 days).",day))).map(|_|()).map_err(callback_error)
}
/// Admit scalar prerequisite guards before the complete public model conversion.
pub(crate) fn prepare<'py>(
    py: Python<'py>,
    natal: &Bound<'py, PyAny>,
    iso: Option<&str>,
    year: Option<i32>,
    name: Option<&str>,
    settings: &ProgressionSettings,
    calendar: &dyn ProgressionCalendar,
) -> PyResult<(Subject, PreparedProgression)> {
    let julian_day: Option<f64> = natal.getattr("julian_day")?.extract()?;
    if julian_day.is_none() {
        return Err(core_error(
            py,
            KerykeionError::InvalidConfiguration(
                "Natal subject is missing Julian Day - cannot progress.".into(),
            ),
        ));
    }
    let target = progressions::progression_target_with_calendar(calendar, iso, year)
        .map_err(|error| core_error(py, error))?;
    let natal_name: String = natal.getattr("name")?.extract()?;
    let name = progressions::progression_name(&natal_name, target, name, calendar)
        .map_err(|error| core_error(py, error))?;
    let (lng, lat): (Option<f64>, Option<f64>) = (
        natal.getattr("lng")?.extract()?,
        natal.getattr("lat")?.extract()?,
    );
    if lng.is_none() || lat.is_none() {
        return Err(core_error(
            py,
            KerykeionError::InvalidConfiguration(
                "Natal subject is missing longitude/latitude — cannot progress.".into(),
            ),
        ));
    }
    let natal = extract_model(natal)?;
    let prepared =
        progressions::prepare_at_target(&natal, target, name, settings, calendar, &|day| {
            warning(py, day)
        })
        .map_err(|error| core_error(py, error))?;
    Ok((natal, prepared))
}
/// Execute the prepared request through Subject's single captured native adapter.
pub(crate) fn recast<'py>(
    py: Python<'py>,
    captured: &CapturedEphe<'py>,
    prepared: PreparedProgression,
) -> PyResult<(Subject, bool)> {
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    recast_with_paths(py, captured, prepared, &paths)
}
/// Reuse one admitted timezone configuration across a public return's attempts.
pub(crate) fn recast_with_paths<'py>(
    py: Python<'py>,
    captured: &CapturedEphe<'py>,
    prepared: PreparedProgression,
    paths: &kerykeion_core::foundation::host_timezone::HostTimezonePaths,
) -> PyResult<(Subject, bool)> {
    let calculate_nutation = prepared.birth.calculate_nutation;
    if let Some(iso) = prepared.iso_utc {
        let request = kerykeion_core::subjects::subject::IsoUtcData {
            birth: prepared.birth,
            iso_utc_time: iso,
        };
        // Progressions and returns recast coordinates that Core has already
        // resolved. Recasting never needs a GeoNames HTTP client.
        let civil = kerykeion_core::subjects::subject::prepare_complete_iso_host_with_transport(
            &request,
            &kerykeion_core::subjects::location::SealedTransport,
            paths,
        )
        .map_err(|error| core_error(py, error.into_kerykeion_error()))?;
        let result = crate::subject_typed::calculate_result(py, captured, &civil.birth, paths)?;
        kerykeion_core::foundation::time::check_iso_round_trip(
            result.julian_day,
            &civil.expected_utc,
            &request.iso_utc_time,
            &civil.timezone,
        )
        .map_err(|error| core_error(py, error))?;
        Ok((result, calculate_nutation))
    } else {
        crate::subject_typed::calculate_result(py, captured, &prepared.birth, paths)
            .map(|result| (result, calculate_nutation))
    }
}
#[pyfunction]
#[pyo3(signature=(*, natal, iso, year, name, days))]
fn secondary_progression_compute<'py>(
    py: Python<'py>,
    natal: &Bound<'py, PyAny>,
    iso: Option<String>,
    year: Option<i32>,
    name: Option<String>,
    days: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let captured = CapturedEphe::capture(py)?;
    let calendar = Calendar { ephe: &captured };
    let settings = ProgressionSettings {
        days_per_year: days,
        ..Default::default()
    };
    let (_, prepared) = prepare(
        py,
        natal,
        iso.as_deref(),
        year,
        name.as_deref(),
        &settings,
        &calendar,
    )?;
    let (result, nutation) = recast(py, &captured, prepared)?;
    subject_model(py, &result, nutation)
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct SecondaryProgressionFullRequest<'py> {
    natal: Bound<'py, PyAny>,
    iso: Option<String>,
    year: Option<i32>,
    name: Option<String>,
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
fn secondary_progression_full<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let SecondaryProgressionFullRequest {
        natal: bound_natal,
        iso,
        year,
        name,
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
            "name",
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
            "name",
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
    let mut options = options(py, active, enabled, orb, aspects, adjustments, false)?;
    if options.compute_aspects {
        options.point_orb_adjustment_strategy = crate::orb_adjustments::strategy(&strategy)?;
    }
    let settings = settings(days, default_points, ptolemaic, aspect_table)?;
    let captured = CapturedEphe::capture(py)?;
    let calendar = Calendar { ephe: &captured };
    let (natal, prepared) = prepare(
        py,
        natal,
        iso.as_deref(),
        year,
        name.as_deref(),
        &settings,
        &calendar,
    )?;
    let (progressed, nutation) = recast(py, &captured, prepared)?;
    let target = progressions::progression_target_with_calendar(&calendar, iso.as_deref(), year)
        .map_err(|error| core_error(py, error))?;
    let ephemeris = natal.julian_day + (target - natal.julian_day) / settings.days_per_year;
    let result = progressions::assemble_with_services(
        &natal,
        progressed,
        kerykeion_core::techniques::progressions::ProgressionJulianDays { target, ephemeris },
        &options,
        &settings,
        &calendar,
        &|one, two| geometry(&captured, one, two),
    )
    .map_err(|error| core_error(py, error))?;
    let subject = subject_model(py, &result.progressed_subject, nutation)?;
    let fields = PyDict::new(py);
    fields.set_item("natal_name", &result.natal_name)?;
    fields.set_item("target_iso_utc_datetime", &result.target_iso_utc_datetime)?;
    fields.set_item(
        "ephemeris_iso_utc_datetime",
        &result.ephemeris_iso_utc_datetime,
    )?;
    fields.set_item("progressed_subject", subject)?;
    fields.set_item(
        "progressed_points",
        pythonize::pythonize(py, &result.progressed_points)?,
    )?;
    fields.set_item(
        "progressed_to_natal_aspects",
        pythonize::pythonize(py, &result.progressed_to_natal_aspects)?,
    )?;
    crate::convert::models::validate_registered_model(result_type.as_any(), fields.as_any())
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(secondary_progression_compute, module)?)?;
    module.add_function(wrap_pyfunction!(secondary_progression_full, module)?)?;
    Ok(())
}
