//! Native Lib calendar spellings over the shared typed ephemeris owner.
//!
//! The selected public SDK uses its own keyword names. Only the
//! argument boundary differs: every method calls the existing base operation,
//! retaining its state, units, errors and computation without Python callbacks.

use super::{EphemerisHandle, time::Civil};
use crate::ephe_calendar::{arguments::lib_operand, rotation::operands};
use kerykeion_core::backend::session::RawCivilLabel;
use pyo3::prelude::*;
use pyo3::types::{PyCFunction, PyDict, PyTuple};
use pyo3::wrap_pyfunction;

/// Lib's import-created keyword dialect; all ownership remains in the base.
#[pyclass(extends = EphemerisHandle, frozen, module = "kerykeion._native")]
pub(super) struct LibTimeHandle;

#[pymethods]
impl LibTimeHandle {
    /// Publish the typed function on both the class and its instances.
    /// The free function declaration also preserves the SDK's unqualified
    /// argument diagnostics when PyO3 admits positional and keyword operands.
    #[classattr]
    #[pyo3(name = "julday")]
    fn julday_binding(py: Python<'_>) -> PyResult<Bound<'_, PyCFunction>> {
        let operation = wrap_pyfunction!(julday, py)?;
        super::native_identity::register_lib_julday(&operation)?;
        Ok(operation)
    }

    /// Convert a UTC civil label to TT/UT1 Julian days using the shared facade.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, year, month, day, hour, minute, second, calendar=1)")]
    fn utc_to_jd(
        slf: &Bound<'_, Self>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<(f64, f64)> {
        let [year, month, day, hour, minute, second, calendar] = operands(
            args,
            kwargs,
            [
                "year", "month", "day", "hour", "minute", "second", "calendar",
            ],
            "utc_to_jd",
            true,
            6,
        )?;
        slf.as_super().get().facade_utc_to_jd(
            slf.py(),
            RawCivilLabel {
                year: lib_operand(&year.expect("required year"), "year")?,
                month: lib_operand(&month.expect("required month"), "month")?,
                day: lib_operand(&day.expect("required day"), "day")?,
                hour: lib_operand(&hour.expect("required hour"), "hour")?,
                minute: lib_operand(&minute.expect("required minute"), "minute")?,
                second: lib_operand(&second.expect("required second"), "second")?,
            },
            calendar
                .as_ref()
                .map(|value| lib_operand(value, "calendar"))
                .transpose()?
                .unwrap_or(1),
        )
    }

    /// Convert TT Julian days to complete UTC fields, including fractional seconds.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, jd_et, calendar=1)")]
    fn jdet_to_utc(
        slf: &Bound<'_, Self>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Civil> {
        lib_inverse_utc(slf.as_super().get(), args, kwargs, true)
    }

    /// Convert UT1 Julian days to complete UTC fields without changing the clock.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, jd_ut1, calendar=1)")]
    fn jdut1_to_utc(
        slf: &Bound<'_, Self>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Civil> {
        lib_inverse_utc(slf.as_super().get(), args, kwargs, false)
    }

    /// Subtract the east-positive timezone offset in hours from local civil fields.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, year, month, day, hour, minute, second, timezone_offset)")]
    fn utc_time_zone(
        slf: &Bound<'_, Self>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Civil> {
        let [year, month, day, hour, minute, second, offset] = operands(
            args,
            kwargs,
            [
                "year",
                "month",
                "day",
                "hour",
                "minute",
                "second",
                "timezone_offset",
            ],
            "utc_time_zone",
            true,
            7,
        )?;
        slf.as_super().get().facade_utc_zone(
            RawCivilLabel {
                year: lib_operand(&year.expect("required year"), "year")?,
                month: lib_operand(&month.expect("required month"), "month")?,
                day: lib_operand(&day.expect("required day"), "day")?,
                hour: lib_operand(&hour.expect("required hour"), "hour")?,
                minute: lib_operand(&minute.expect("required minute"), "minute")?,
                second: lib_operand(&second.expect("required second"), "second")?,
            },
            lib_operand(
                &offset.expect("required timezone_offset"),
                "timezone_offset",
            )?,
        )
    }

    /// Return apparent sidereal hours at UT1, with optional degree-valued overrides.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, jd, longitude=0.0, obliquity=None, nutation=None)")]
    fn sidtime(
        slf: &Bound<'_, Self>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<f64> {
        super::time::sidtime_with(slf.as_super().get(), args, kwargs, "jd")
    }

    /// Return sidereal hours using explicit true obliquity and nutation in degrees.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, jd, obliquity, nutation)")]
    fn sidtime0(
        slf: &Bound<'_, Self>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<f64> {
        let [day, obliquity, nutation] = operands(
            args,
            kwargs,
            ["jd", "obliquity", "nutation"],
            "sidtime0",
            true,
            3,
        )?;
        slf.as_super().get().facade_sidtime0(
            args.py(),
            lib_operand(&day.expect("required jd"), "jd")?,
            lib_operand(&obliquity.expect("required obliquity"), "obliquity")?,
            lib_operand(&nutation.expect("required nutation"), "nutation")?,
        )
    }

    /// Return apparent-minus-mean solar time in days at a UT1 Julian day.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, jd)")]
    fn time_equ(
        slf: &Bound<'_, Self>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<f64> {
        let day =
            crate::ephe_calendar::arguments::single_operand(args, kwargs, true, "time_equ", "jd")?;
        slf.as_super().get().facade_clock(
            args.py(),
            lib_operand(&day, "jd")?,
            super::time::Clock::Equation,
        )
    }
}

/// Convert signed civil fields and decimal hours to a Julian day.
/// The LibEphemeris import uses the proleptic Julian (0) or Gregorian (1)
/// calendar. Defaults are noon and Gregorian. Out-of-range labels normalize.
/// This conversion needs no open session. Invalid flags and nonfinite hours
/// raise ValueError.
#[pyfunction(signature = (year, month, day, hour = 12.0, cal = 1))]
fn julday(year: i32, month: i32, day: i32, hour: f64, cal: i32) -> PyResult<f64> {
    kerykeion_core::backend::libephemeris::LibEphemerisBackend::julday_raw(
        year, month, day, hour, cal,
    )
    .map_err(crate::errors::native_utc_leb_error)
}

fn lib_inverse_utc(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    tt: bool,
) -> PyResult<Civil> {
    let (operation, day_name) = if tt {
        ("jdet_to_utc", "jd_et")
    } else {
        ("jdut1_to_utc", "jd_ut1")
    };
    let [day, calendar] = operands(args, kwargs, [day_name, "calendar"], operation, true, 1)?;
    handle.facade_inverse_utc(
        lib_operand(&day.expect("required day"), day_name)?,
        calendar
            .as_ref()
            .map(|value| lib_operand(value, "calendar"))
            .transpose()?
            .unwrap_or(1),
        tt,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::ephe::{
        DEFAULT, capture::create_test_handle as create_handle, original_native_operation,
        published_handle,
    };
    use kerykeion_core::backend::session::selection::Selection;
    use std::path::PathBuf;
    use std::sync::Mutex;

    fn signature(py: Python<'_>, handle: &Bound<'_, EphemerisHandle>, name: &str) -> String {
        py.import("inspect")
            .unwrap()
            .getattr("signature")
            .unwrap()
            .call1((handle.getattr(name).unwrap(),))
            .unwrap()
            .str()
            .unwrap()
            .extract()
            .unwrap()
    }

    #[test]
    fn calendar_dialect_retains_native_identity_base_cast_and_publication() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let previous = DEFAULT
                .get_or_init(py, || Mutex::new(None))
                .lock()
                .unwrap()
                .take();
            let imported = || Selection::Import {
                path: PathBuf::new(),
                cache: None,
                mode: Some("leb".into()),
            };
            let handle = create_handle(py, imported(), Some("leb".into()), true).unwrap();
            assert!(handle.is_instance_of::<LibTimeHandle>());
            assert!(handle.as_any().cast::<EphemerisHandle>().is_ok());
            assert_eq!(published_handle(py).unwrap().as_ptr(), handle.as_ptr());
            for name in ["julday", "sidtime", "utc_to_jd"] {
                assert!(original_native_operation(
                    handle.as_any(),
                    &handle.getattr(name).unwrap(),
                    name
                ));
            }
            for (name, expected) in [
                (
                    "utc_to_jd",
                    "(year, month, day, hour, minute, second, calendar=1)",
                ),
                ("jdet_to_utc", "(jd_et, calendar=1)"),
                ("jdut1_to_utc", "(jd_ut1, calendar=1)"),
                (
                    "utc_time_zone",
                    "(year, month, day, hour, minute, second, timezone_offset)",
                ),
                (
                    "sidtime",
                    "(jd, longitude=0.0, obliquity=None, nutation=None)",
                ),
                ("sidtime0", "(jd, obliquity, nutation)"),
                ("time_equ", "(jd)"),
            ] {
                assert_eq!(signature(py, &handle, name), expected);
            }

            // Allocation follows the validated import argument, not an Import
            // selection variant or ambient backend environment. No engine is
            // acquired by this signature-only base construction.
            let swiss = create_handle(py, imported(), None, false).unwrap();
            assert!(!swiss.is_instance_of::<LibTimeHandle>());
            assert_eq!(published_handle(py).unwrap().as_ptr(), swiss.as_ptr());
            for (name, expected) in [
                (
                    "utc_to_jd",
                    "(year, month, day, hour, minutes, seconds, cal=1)",
                ),
                ("jdet_to_utc", "(tjdet, cal=1)"),
                ("jdut1_to_utc", "(tjdut, cal=1)"),
                (
                    "utc_time_zone",
                    "(year, month, day, hour, minutes, seconds, offset)",
                ),
                (
                    "sidtime",
                    "(tjdut, longitude=0.0, obliquity=None, nutation=None)",
                ),
                ("sidtime0", "(tjdut, eps, nutation)"),
                ("time_equ", "(tjdut)"),
            ] {
                assert_eq!(signature(py, &swiss, name), expected);
            }
            let inherited = swiss.getattr("sidtime").unwrap();
            assert!(original_native_operation(
                swiss.as_any(),
                &inherited,
                "sidtime"
            ));
            assert!(!original_native_operation(
                handle.as_any(),
                &inherited,
                "sidtime"
            ));
            let selected_swiss = create_handle(py, Selection::Swiss, None, false).unwrap();
            assert!(!selected_swiss.is_instance_of::<LibTimeHandle>());
            assert_eq!(
                signature(py, &selected_swiss, "utc_to_jd"),
                signature(py, &swiss, "utc_to_jd")
            );
            *DEFAULT.get(py).unwrap().lock().unwrap() = previous;
        });
    }
}
