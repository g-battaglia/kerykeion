//! Transport typed clock requests to the captured native time service.
//!
//! Dates are UT Julian Days; offsets remain days, sidereal readings hours and
//! obliquity degrees. No settings are reread and no clock model is synthesized.

#[cfg(doc)]
use crate::errors::NativeCalculationError;
use crate::errors::native_error;
use kerykeion_core::backend::TimeAngleService;
use kerykeion_core::foundation::error::KerykeionError;
use pyo3::prelude::*;

use super::LebSession;

/// Read one selected native clock service with no Python dispatch or retained borrow.
pub(crate) fn facade_clock(
    owner: &Bound<'_, PyAny>,
    day: f64,
    clock: crate::convert::ephe::Clock,
) -> PyResult<f64> {
    use crate::convert::ephe::Clock;
    let py = owner.py();
    let owner = owner.cast::<LebSession>()?;
    let result = {
        let owner = owner.try_borrow()?;
        match clock {
            Clock::DeltaT => owner.backend.delta_t_days(day),
            Clock::Sidereal => owner.backend.greenwich_sidereal_time_hours(day),
            Clock::ApparentSidereal(longitude, eps, nutation) => owner
                .backend
                .apparent_sidereal_time_hours(day, longitude, eps, nutation),
            Clock::CustomSidereal(eps, nutation) => owner
                .backend
                .greenwich_sidereal_time_custom(day, eps, nutation),
            Clock::Obliquity => owner.backend.true_obliquity(day),
            Clock::Equation => {
                let result = owner.backend.time_equ_observed(day);
                // Public exceptions may execute Python; release the owner first.
                drop(owner);
                return result.map_err(|error| super::positions_facade::position_error(py, error));
            }
        }
    };
    result.map_err(|error| native_error(error, &[]))
}

/// Read apparent Greenwich sidereal hours through one neutral service call.
///
/// Reject nonfinite UT Julian Days as [`NativeCalculationError`] before the
/// backend call. Native failures propagate unchanged; no configuration or
/// geographic longitude is applied and no engine fallback is selected.
pub(crate) fn sidereal_time_hours(
    backend: &(impl TimeAngleService + ?Sized),
    julian_day: f64,
) -> PyResult<f64> {
    if !julian_day.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration("julian_day must be a finite number".into()),
            &[],
        ));
    }
    backend
        .greenwich_sidereal_time_hours(julian_day)
        .map_err(|e| native_error(e, &[]))
}

/// Resolve the selected native model's TT-minus-UT offset in days.
///
/// Pass a UT Julian Day through the neutral time service once. Invalid dates,
/// unavailable models and backend errors propagate without a fitted offset.
pub(crate) fn delta_t_days(
    backend: &(impl TimeAngleService + ?Sized),
    julian_day: f64,
) -> PyResult<f64> {
    backend
        .delta_t_days(julian_day)
        .map_err(|error| native_error(error, &[]))
}

/// Resolve apparent sidereal hours with optional degree obliquity/nutation.
///
/// The adapter supplies missing words from its own model. Invalid UT dates,
/// angles and unsupported models fail without an inferred nutation array.
pub(crate) fn custom_sidereal_time_hours(
    backend: &(impl TimeAngleService + ?Sized),
    julian_day: f64,
    obliquity: Option<f64>,
    nutation: Option<f64>,
) -> PyResult<f64> {
    backend
        .greenwich_sidereal_time_custom(julian_day, obliquity, nutation)
        .map_err(|error| native_error(error, &[]))
}

/// Read true obliquity in degrees through one neutral service call.
///
/// Reject nonfinite UT Julian Days as [`NativeCalculationError`] before the
/// backend call. No configuration, synthesized ECL_NUT array or retry is used;
/// backend failures propagate unchanged.
pub(crate) fn true_obliquity_degrees(
    backend: &(impl TimeAngleService + ?Sized),
    julian_day: f64,
) -> PyResult<f64> {
    if !julian_day.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration("julian_day must be a finite number".into()),
            &[],
        ));
    }
    backend
        .true_obliquity(julian_day)
        .map_err(|e| native_error(e, &[]))
}
