//! Typed Firdaria model conversion and captured ephemeris-calendar adapter.

use std::cell::RefCell;

use kerykeion_core::foundation::error::KerykeionError;
use kerykeion_core::techniques::firdaria::{FirdariaCalendar, FirdariaFactory, FirdariaInput};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyList};

use crate::canonical::optional_attr;
use crate::convert::ephe::CapturedEphe;
use crate::convert::{callback_error, civil_fields, core_error, validate_fields};

/// One captured documented ephemeris provider; native calls stay in Rust.
struct Calendar<'a, 'py> {
    ephe: &'a CapturedEphe<'py>,
}

impl FirdariaCalendar for Calendar<'_, '_> {
    fn julian_day(&self, year: i32, month: u8, day: u8, hour: f64) -> kerykeion_core::Result<f64> {
        self.ephe
            .julday(year, month, day, hour, year >= 1)
            .map_err(callback_error)
    }

    fn iso_datetime(&self, julian_day: f64) -> kerykeion_core::Result<String> {
        kerykeion_core::foundation::time::julian_day_to_iso_datetime_with_calendar(
            julian_day,
            |day, gregorian| self.ephe.revjul(day, gregorian).map_err(callback_error),
        )
    }
}

/// Extract only public civil fields; astronomical model data is irrelevant here.
fn input(subject: &Bound<'_, PyAny>) -> PyResult<FirdariaInput> {
    let sect = optional_attr(subject, "is_diurnal")?;
    let (birth, timezone) = civil_fields(subject)?;
    Ok(FirdariaInput {
        is_diurnal: if sect.is_instance_of::<PyBool>() {
            Some(sect.extract()?)
        } else {
            None
        },
        birth,
        timezone,
    })
}

/// Construct canonical model nodes and retain the selected nodes as aliases.
fn project<'py>(
    py: Python<'py>,
    result: kerykeion_core::techniques::firdaria::Firdaria,
) -> PyResult<Bound<'py, PyAny>> {
    let periods = PyList::empty(py);
    let mut current = py.None().into_bound(py);
    let mut current_sub = py.None().into_bound(py);
    for period in result.periods {
        let selected = result.current.as_ref() == Some(&period);
        let fields = PyDict::new(py);
        let subs = PyList::empty(py);
        for sub in &period.sub_periods {
            let sub_fields = PyDict::new(py);
            sub_fields.set_item("lord", &sub.lord)?;
            sub_fields.set_item("start", &sub.start)?;
            sub_fields.set_item("end", &sub.end)?;
            let node = validate_fields(py, "FirdariaSubPeriodModel", sub_fields.as_any())?;
            if selected && result.current_sub.as_ref() == Some(sub) {
                current_sub = node.clone();
            }
            subs.append(node)?;
        }
        fields.set_item("lord", &period.lord)?;
        fields.set_item("years", period.years)?;
        fields.set_item("age_start", period.age_start)?;
        fields.set_item("age_end", period.age_end)?;
        fields.set_item("start", &period.start)?;
        fields.set_item("end", &period.end)?;
        fields.set_item("sub_periods", subs)?;
        let node = validate_fields(py, "FirdariaPeriodModel", fields.as_any())?;
        if selected {
            current = node.clone();
        }
        periods.append(node)?;
    }
    let fields = PyDict::new(py);
    fields.set_item("is_diurnal", result.is_diurnal)?;
    fields.set_item("periods", periods)?;
    fields.set_item("current", current)?;
    fields.set_item("current_sub", current_sub)?;
    validate_fields(py, "FirdariaModel", fields.as_any())
}

/// Convert civil model fields once and call the shared typed Firdaria timeline.
#[pyfunction]
#[pyo3(signature=(*, subject, target_date, life_cap_years))]
pub(crate) fn firdaria_from_subject<'py>(
    py: Python<'py>,
    subject: &Bound<'py, PyAny>,
    target_date: Option<&str>,
    life_cap_years: i64,
) -> PyResult<Bound<'py, PyAny>> {
    let subject = input(subject)?;
    let ephe = CapturedEphe::capture(py)?;
    let calendar = Calendar { ephe: &ephe };
    let paths = if target_date.is_none() {
        Some(crate::host_timezone_bridge::python_paths(py)?)
    } else {
        None
    };
    let warnings = RefCell::new(Vec::new());
    let result = FirdariaFactory::from_input(
        &subject,
        target_date,
        life_cap_years,
        &calendar,
        |timezone| {
            let paths = paths.as_ref().ok_or_else(|| {
                KerykeionError::InvalidConfiguration(
                    "current Firdaria target requires captured timezone paths".into(),
                )
            })?;
            let (now, records) =
                kerykeion_core::foundation::time::clock::native_local_now_for_timezone(
                    timezone, paths,
                )?;
            *warnings.borrow_mut() = records;
            Ok(now)
        },
    );
    for message in warnings.into_inner() {
        crate::diagnostics::python_logger(py, "kerykeion.utilities")?
            .call_method1("warning", (message,))?;
    }
    let result = result.map_err(|error| core_error(py, error))?;
    project(py, result)
}
