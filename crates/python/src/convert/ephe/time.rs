//! Typed calendar and clock projection through the actual selected backend.
//!
//! Lib UTC conversion uses the selected owner's native numeric Session, without
//! consumer clock arithmetic. Native acquisition keeps its resource errors.
//! Clock queries retain the same open owner and its data path.

use super::{EphemerisHandle, facade};
use kerykeion_core::backend::session::RawCivilLabel;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyModule, PyTuple};

/// Admit one double using the CPython argument format.
pub(super) fn swiss_clock_day(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<f64> {
    let mut names = [c"tjdut".as_ptr().cast_mut(), std::ptr::null_mut()];
    let mut day = 0.0f64;
    // SAFETY: the live tuple and optional dictionary remain owned by the
    // caller. The null-terminated names and single double match the format.
    let parsed = unsafe {
        pyo3::ffi::PyArg_ParseTupleAndKeywords(
            args.as_ptr(),
            kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
            c"d".as_ptr(),
            names.as_mut_ptr().cast(),
            &raw mut day,
        )
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    Ok(day)
}

/// Admit the three doubles before invoking the selected custom clock.
pub(super) fn swiss_sidtime0(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<f64> {
    let mut names = [
        c"tjdut".as_ptr().cast_mut(),
        c"eps".as_ptr().cast_mut(),
        c"nutation".as_ptr().cast_mut(),
        std::ptr::null_mut(),
    ];
    let (mut day, mut eps, mut nutation) = (0.0f64, 0.0f64, 0.0f64);
    // SAFETY: the input objects remain live. The null-terminated names
    // and three double outputs match the Swiss C format.
    let parsed = unsafe {
        pyo3::ffi::PyArg_ParseTupleAndKeywords(
            args.as_ptr(),
            kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
            c"ddd".as_ptr(),
            names.as_mut_ptr().cast(),
            &raw mut day,
            &raw mut eps,
            &raw mut nutation,
        )
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    handle.facade_sidtime0(args.py(), day, eps, nutation)
}

/// Admit the full public sidereal extension in its declared operand order.
pub(super) fn sidtime_with(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    day_name: &str,
) -> PyResult<f64> {
    use crate::ephe_calendar::{arguments::lib_operand, rotation::operands};
    let [day, longitude, eps, nutation] = operands(
        args,
        kwargs,
        [day_name, "longitude", "obliquity", "nutation"],
        "sidtime",
        true,
        1,
    )?;
    let day = lib_operand(&day.expect("required day"), day_name)?;
    let longitude = longitude
        .as_ref()
        .map(|v| lib_operand(v, "longitude"))
        .transpose()?
        .unwrap_or(0.0);
    let eps = eps
        .as_ref()
        .map(|v| lib_operand(v, "obliquity"))
        .transpose()?
        .flatten();
    let nutation = nutation
        .as_ref()
        .map(|v| lib_operand(v, "nutation"))
        .transpose()?
        .flatten();
    handle.facade_clock(
        args.py(),
        day,
        Clock::ApparentSidereal(longitude, eps, nutation),
    )
}

/// Apply the wrapper's signed civil fields and keyword diagnostics.
pub(super) fn swiss_julday(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<f64> {
    let mut names = [
        c"year".as_ptr().cast_mut(),
        c"month".as_ptr().cast_mut(),
        c"day".as_ptr().cast_mut(),
        c"hour".as_ptr().cast_mut(),
        c"cal".as_ptr().cast_mut(),
        std::ptr::null_mut(),
    ];
    let (mut year, mut month, mut day, mut cal) = (0i32, 0i32, 0i32, 1i32);
    let mut hour = 12.0f64;
    // SAFETY: args and kwargs keep live Python objects. The keyword array is
    // null-terminated and iii|di writes to three C ints, a double and one C int.
    let parsed = unsafe {
        pyo3::ffi::PyArg_ParseTupleAndKeywords(
            args.as_ptr(),
            kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
            c"iii|di".as_ptr(),
            names.as_mut_ptr().cast(),
            &raw mut year,
            &raw mut month,
            &raw mut day,
            &raw mut hour,
            &raw mut cal,
        )
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    if !matches!(cal, 0 | 1) {
        return Err(PyValueError::new_err(format!(
            "swisseph.julday: invalid calendar ({cal})"
        )));
    }

    {
        // The base type remains usable for neutral calendar reads in builds
        // where no Swiss import can be published.
        let calendar = if cal == 0 { "julian" } else { "gregorian" };
        kerykeion_core::backend::calendar::julday_real(
            f64::from(year),
            f64::from(month),
            f64::from(day),
            hour,
            calendar,
        )
        .map_err(|error| PyValueError::new_err(error.to_string()))
    }
}

/// Admit the original Python operands and call the selected SDK's pure inverse.
pub(super) fn facade_revjul(
    leb: bool,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<(i32, i32, i32, f64)> {
    let (jd, cal) = if leb {
        use crate::ephe_calendar::{arguments::lib_operand, rotation::operands};
        let [jd, cal] = operands(args, kwargs, ["jd", "cal"], "revjul", true, 1)?;
        (
            lib_operand(&jd.expect("required jd"), "jd")?,
            cal.as_ref()
                .map(|value| lib_operand(value, "cal"))
                .transpose()?
                .unwrap_or(1),
        )
    } else {
        swiss_day_calendar_operands(args, kwargs, c"jd")?
    };
    match cal {
        0 | 1 => {}
        _ if leb => {
            return Err(PyValueError::new_err(format!(
                "invalid calendar flag: {cal}"
            )));
        }
        _ => {
            return Err(PyValueError::new_err(format!(
                "swisseph.revjul: invalid calendar ({cal})"
            )));
        }
    }
    // Keep the public facade's invalid-day diagnostic and flag precedence.
    if !jd.is_finite() {
        return Err(PyValueError::new_err(
            "revjul julian day must be a finite number",
        ));
    }
    if leb {
        return kerykeion_core::backend::libephemeris::LibEphemerisBackend::revjul_raw(jd, cal)
            .map_err(crate::errors::native_utc_leb_error);
    }

    Err(swiss_unavailable())
}

/// Match the compatibility wrapper's required double and optional C calendar flag.
fn swiss_day_calendar_operands(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    day_name: &std::ffi::CStr,
) -> PyResult<(f64, i32)> {
    let mut names = [
        day_name.as_ptr().cast_mut(),
        c"cal".as_ptr().cast_mut(),
        std::ptr::null_mut(),
    ];
    let mut jd: std::ffi::c_double = 0.0;
    let mut cal: std::ffi::c_int = 1;
    // SAFETY: args and kwargs keep live Python objects. The keyword array is
    // null-terminated and d|i writes to a C double and a C int respectively.
    let parsed = unsafe {
        pyo3::ffi::PyArg_ParseTupleAndKeywords(
            args.as_ptr(),
            kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
            c"d|i".as_ptr(),
            names.as_mut_ptr().cast(),
            &raw mut jd,
            &raw mut cal,
        )
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    Ok((jd, cal))
}

/// Parse the civil-label ABI, retaining its scalar and keyword errors.
fn swiss_utc_fields(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    zone: bool,
) -> PyResult<(RawCivilLabel, i32, f64)> {
    let tail = if zone { c"offset" } else { c"cal" };
    let mut names = [
        c"year".as_ptr().cast_mut(),
        c"month".as_ptr().cast_mut(),
        c"day".as_ptr().cast_mut(),
        c"hour".as_ptr().cast_mut(),
        c"minutes".as_ptr().cast_mut(),
        c"seconds".as_ptr().cast_mut(),
        tail.as_ptr().cast_mut(),
        std::ptr::null_mut(),
    ];
    let (mut year, mut month, mut day, mut hour, mut minute) = (0i32, 0i32, 0i32, 0i32, 0i32);
    let (mut second, mut offset, mut cal) = (0.0f64, 0.0f64, 1i32);
    // SAFETY: args and kwargs are live Python objects, and names ends with
    // null. Both formats write five C ints and a C double, followed by either
    // the required C double offset or the optional C int calendar.
    let parsed = unsafe {
        if zone {
            pyo3::ffi::PyArg_ParseTupleAndKeywords(
                args.as_ptr(),
                kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
                c"iiiiidd".as_ptr(),
                names.as_mut_ptr().cast(),
                &raw mut year,
                &raw mut month,
                &raw mut day,
                &raw mut hour,
                &raw mut minute,
                &raw mut second,
                &raw mut offset,
            )
        } else {
            pyo3::ffi::PyArg_ParseTupleAndKeywords(
                args.as_ptr(),
                kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
                c"iiiiid|i".as_ptr(),
                names.as_mut_ptr().cast(),
                &raw mut year,
                &raw mut month,
                &raw mut day,
                &raw mut hour,
                &raw mut minute,
                &raw mut second,
                &raw mut cal,
            )
        }
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    Ok((
        RawCivilLabel {
            year,
            month,
            day,
            hour,
            minute,
            second,
        },
        cal,
        offset,
    ))
}

pub(super) fn swiss_utc_to_jd(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<(f64, f64)> {
    let (civil, cal, _) = swiss_utc_fields(args, kwargs, false)?;
    if !handle.facade_is_leb() && !matches!(cal, 0 | 1) {
        return Err(PyValueError::new_err(format!(
            "swisseph.utc_to_jd: invalid calendar ({cal})"
        )));
    }
    handle.facade_utc_to_jd(args.py(), civil, cal)
}

pub(super) fn swiss_utc_zone(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<Civil> {
    let (civil, _, offset) = swiss_utc_fields(args, kwargs, true)?;
    handle.facade_utc_zone(civil, offset)
}

pub(super) fn swiss_inverse_utc(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    tt: bool,
) -> PyResult<Civil> {
    let (day_name, operation) = if tt {
        (c"tjdet", "jdet_to_utc")
    } else {
        (c"tjdut", "jdut1_to_utc")
    };
    let (day, cal) = swiss_day_calendar_operands(args, kwargs, day_name)?;
    if !handle.facade_is_leb() && !matches!(cal, 0 | 1) {
        return Err(PyValueError::new_err(format!(
            "swisseph.{operation}: invalid calendar ({cal})"
        )));
    }
    handle.facade_inverse_utc(day, cal, tt)
}

/// Complete astronomical UTC date and fractional-second clock tuple.
pub(super) type Civil = (i32, i32, i32, i32, i32, f64);

/// Typed selection of an existing native time service, without host policy.
#[derive(Clone, Copy)]
pub(crate) enum Clock {
    /// TT minus UT, in days.
    DeltaT,
    /// Greenwich apparent sidereal hours.
    Sidereal,
    /// Apparent sidereal hours with east longitude and optional angle overrides.
    ApparentSidereal(f64, Option<f64>, Option<f64>),
    /// Greenwich hours with explicit or native-supplied angles in degrees.
    CustomSidereal(Option<f64>, Option<f64>),
    /// Apparent ecliptic obliquity in degrees.
    Obliquity,
    /// Apparent minus mean solar time in days.
    Equation,
}

impl EphemerisHandle {
    /// Release the selected owner's borrow before projecting native calendar
    /// results or constructing public exceptions. No Python callback runs.
    fn with_lib_calendar<T>(
        &self,
        calendar: i32,
        call: impl FnOnce(
            &kerykeion_core::backend::libephemeris::LibEphemerisBackend,
        ) -> Result<T, kerykeion_core::backend::libephemeris::RawUtcError>,
    ) -> PyResult<T> {
        kerykeion_core::backend::libephemeris::LibEphemerisBackend::validate_utc_calendar(calendar)
            .map_err(crate::errors::native_utc_leb_error)?;
        Python::attach(|py| {
            let owner = self.calendar_owner(py)?;
            let result = crate::session::with_captured_backend(&owner, |backend| call(backend))
                .expect("selected LibEphemeris calendar owner")?;
            result.map_err(crate::errors::native_utc_leb_error)
        })
    }

    /// Read the custom clock with both input angles supplied in degrees.
    pub(super) fn facade_sidtime0(
        &self,
        py: Python<'_>,
        day: f64,
        obliquity: f64,
        nutation: f64,
    ) -> PyResult<f64> {
        self.facade_clock(
            py,
            day,
            Clock::CustomSidereal(Some(obliquity), Some(nutation)),
        )
    }

    /// Read one typed time service after releasing the configuration borrow.
    pub(super) fn facade_clock(&self, py: Python<'_>, day: f64, clock: Clock) -> PyResult<f64> {
        let owner = self.facade_owner(py)?;

        crate::session::facade_clock(&owner, day, clock)
    }

    /// Convert UTC to TT/UT1 through the selected native Session.
    pub(super) fn facade_utc_to_jd(
        &self,
        py: Python<'_>,
        civil: RawCivilLabel,
        calendar: i32,
    ) -> PyResult<(f64, f64)> {
        if self.facade_is_leb() {
            return self.with_lib_calendar(calendar, |backend| {
                backend.facade_utc_to_jd(civil, calendar)
            });
        }

        {
            let _ = py;
            Err(swiss_unavailable())
        }
    }

    /// Return all six native UTC fields from UT1 or TT Julian days.
    pub(super) fn facade_inverse_utc(&self, day: f64, calendar: i32, tt: bool) -> PyResult<Civil> {
        if self.facade_is_leb() {
            return self.with_lib_calendar(calendar, |backend| {
                if tt {
                    backend.facade_jdet_to_utc(day, calendar)
                } else {
                    backend.facade_jdut1_to_utc(day, calendar)
                }
            });
        }

        Err(swiss_unavailable())
    }

    /// Shift a Gregorian local label by east-positive offset hours.
    pub(super) fn facade_utc_zone(&self, civil: RawCivilLabel, offset: f64) -> PyResult<Civil> {
        if self.facade_is_leb() {
            return kerykeion_core::backend::libephemeris::LibEphemerisBackend::facade_utc_time_zone(civil, offset)
            .map_err(crate::errors::native_utc_leb_error);
        }

        Err(swiss_unavailable())
    }
}

fn swiss_unavailable() -> PyErr {
    pyo3::exceptions::PyRuntimeError::new_err("native Swiss backend is unavailable in this build")
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct EpheUtcToJdTypedRequest<'py> {
    provider: Bound<'py, PyAny>,
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: f64,
    calendar: i32,
}

/// Declaration delegates for the transitional facade publisher. Public handle
/// methods call the same typed paths directly, without any Python re-entry.
#[pyfunction]
#[pyo3(signature = (**request))]
fn ephe_utc_to_jd_typed<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<(f64, f64)> {
    let EpheUtcToJdTypedRequest {
        provider,
        year,
        month,
        day,
        hour,
        minute,
        second,
        calendar,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "provider", "year", "month", "day", "hour", "minute", "second", "calendar",
        ],
        &[
            "provider", "year", "month", "day", "hour", "minute", "second", "calendar",
        ],
    )?;
    facade::handle_for(&provider)?.get().facade_utc_to_jd(
        provider.py(),
        RawCivilLabel {
            year,
            month,
            day,
            hour,
            minute,
            second,
        },
        calendar,
    )
}

#[pyfunction]
#[pyo3(signature = (*, provider, day, calendar, tt))]
fn ephe_inverse_utc_typed(
    provider: Bound<'_, PyAny>,
    day: f64,
    calendar: i32,
    tt: bool,
) -> PyResult<Civil> {
    facade::handle_for(&provider)?
        .get()
        .facade_inverse_utc(day, calendar, tt)
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct EpheUtcZoneTypedRequest<'py> {
    provider: Bound<'py, PyAny>,
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: f64,
    offset: f64,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn ephe_utc_zone_typed<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Civil> {
    let EpheUtcZoneTypedRequest {
        provider,
        year,
        month,
        day,
        hour,
        minute,
        second,
        offset,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "provider", "year", "month", "day", "hour", "minute", "second", "offset",
        ],
        &[
            "provider", "year", "month", "day", "hour", "minute", "second", "offset",
        ],
    )?;
    facade::handle_for(&provider)?.get().facade_utc_zone(
        RawCivilLabel {
            year,
            month,
            day,
            hour,
            minute,
            second,
        },
        offset,
    )
}

#[pyfunction]
#[pyo3(signature=(*, provider, operation, day, longitude = 0.0, obliquity = None, nutation = None))]
fn ephe_clock_typed(
    provider: Bound<'_, PyAny>,
    operation: &str,
    day: f64,
    longitude: f64,
    obliquity: Option<f64>,
    nutation: Option<f64>,
) -> PyResult<f64> {
    let handle = facade::handle_for(&provider)?;
    let handle = handle.get();
    let clock = match operation {
        "deltat" => Clock::DeltaT,
        "sidtime" => Clock::ApparentSidereal(longitude, obliquity, nutation),
        "sidtime0" => Clock::CustomSidereal(obliquity, nutation),
        "obliquity" => Clock::Obliquity,
        "equation" => Clock::Equation,
        _ => {
            return Err(pyo3::exceptions::PyValueError::new_err(
                "unknown typed clock operation",
            ));
        }
    };
    handle.facade_clock(provider.py(), day, clock)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(ephe_utc_to_jd_typed, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_inverse_utc_typed, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_utc_zone_typed, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_clock_typed, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::ephe::{DEFAULT, capture::create_test_handle as create_handle};
    use kerykeion_core::backend::session::selection::Selection;
    use std::sync::Mutex;

    #[test]
    fn calendar_flag_precedes_missing_image_but_timezone_needs_no_owner() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let previous = DEFAULT
                .get_or_init(py, || Mutex::new(None))
                .lock()
                .unwrap()
                .take();
            let handle = create_handle(
                py,
                Selection::Import {
                    path: std::env::temp_dir()
                        .join("kerykeion-calendar-missing-image")
                        .join("missing.leb2"),
                    cache: None,
                    mode: Some("leb".into()),
                },
                Some("leb".into()),
                true,
            )
            .unwrap();
            let noon = RawCivilLabel {
                year: 2000,
                month: 1,
                day: 1,
                hour: 12,
                minute: 0,
                second: 0.0,
            };
            let error = handle.get().facade_utc_to_jd(py, noon, 9).unwrap_err();
            assert!(error.is_instance_of::<pyo3::exceptions::PyValueError>(py));
            let error = handle
                .get()
                .facade_inverse_utc(2_451_545.0, 9, false)
                .unwrap_err();
            assert!(error.is_instance_of::<pyo3::exceptions::PyValueError>(py));
            // The pure native timezone utility is independent of an image,
            // even when the selected image would fail Session acquisition.
            let fields = handle
                .get()
                .facade_utc_zone(
                    RawCivilLabel {
                        minute: 34,
                        second: 17.25,
                        ..noon
                    },
                    0.0,
                )
                .unwrap();
            assert!(fields == (2000, 1, 1, 12, 34, 17.25));
            assert!(
                handle.get().facade_utc_to_jd(py, noon, 1).is_err(),
                "a valid public UTC request must not ignore its selected missing image"
            );
            *DEFAULT.get(py).unwrap().lock().unwrap() = previous;
        });
    }
}
