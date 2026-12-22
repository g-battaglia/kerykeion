//! Native equatorial and observer geometry shared by the Python sessions.

use super::errors::native_error;
use kerykeion_core::backend::{EquatorialService, ObserverService, TwilightService};
use kerykeion_core::foundation::error::KerykeionError;
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// Check finite date/observer scalars without imposing physical angle ranges.
/// Dates are UT Julian days and angles are degrees. This shared boundary keeps
/// existing native non-finite diagnostics before either pure projection or
/// backend observer acquisition; it reads no data and performs no calculation.
fn validate_finite_observer(julian_day: f64, latitude: f64, longitude: f64) -> PyResult<()> {
    kerykeion_core::backend::events::horizon::finite_observer(julian_day, latitude, longitude)
        .map_err(|error| native_error(error, &[]))
}

/// Translate a configuration refusal into a typed native Python exception.
///
/// The supplied detail is preserved; no backend acquisition or warning is added.
fn invalid(detail: &str) -> PyErr {
    native_error(KerykeionError::InvalidConfiguration(detail.into()), &[])
}

/// Read physical equatorial coordinates through the selected native backend.
///
/// Maps the body number, parses the perspective and validates
/// the required topocentric observer before one equatorial acquisition. RA and
/// declination are degrees, the date is UT and observer height is meters.
/// Planetocentric requests carry their explicit center; the zodiac never
/// rotates the equator. Unknown identifiers/configuration and backend failures
/// raise typed native errors, with no ecliptic reprojection or engine retry.
/// Only directly mapped bodies are supported; stars use their separate service.
pub(super) fn equatorial_dict<'py>(
    py: Python<'py>,
    backend: &(impl EquatorialService + ?Sized),
    julian_day: f64,
    body: i32,
    perspective_type: &str,
    topo: Option<(f64, f64, f64)>,
) -> PyResult<Bound<'py, PyDict>> {
    let request = kerykeion_core::backend::events::horizon::equatorial_request(
        julian_day,
        body,
        perspective_type,
        topo,
    )
    .map_err(|error| native_error(error, &[]))?;
    let result = backend
        .equatorial(&request)
        .map_err(|e| native_error(e, &[]))?;
    let out = PyDict::new(py);
    out.set_item("right_ascension", result.right_ascension)?;
    out.set_item("declination", result.declination)?;
    Ok(out)
}

/// Read the full equatorial state through the selected native backend.
///
/// Purpose: serve the source equatorial-flag (`FLG_EQUATORIAL`)
/// six-component answer — right ascension, declination, distance and
/// their daily rates — from the same single engine acquisition as
/// [`equatorial_dict`], without an ecliptic-speed substitution or a
/// finite-difference synthesis. This backs the public `calc_ut` equatorial
/// route; the existing two-word [`equatorial_dict`] keeps serving the
/// chart-geometry callers unchanged.
///
/// Method and order: map the body number (the same
/// directly-calculable table as [`equatorial_dict`]), parse the
/// perspective, validate the required topocentric observer, derive the
/// planetocentric routing center like the subject pipeline does, then run
/// exactly one backend `equatorial_full` call. No retry, no engine
/// fallback. The zodiac never rotates the equator, so no sidereal
/// arguments are accepted: sidereal-equatorial combinations are refused
/// by the caller before reaching this helper.
///
/// Units and domain: `julian_day` is UT days; right ascension/declination
/// are degrees, distance AU, speeds per day; observer height is meters.
///
/// Errors: unknown body ids, unknown perspectives and missing/out-of-range
/// `topo` raise typed native errors; backend failures surface unchanged,
/// never zeroed.
///
/// Limitations: fixed stars use their separate service; sidereal
/// equatorial projections stay open (the neutral request carries no
/// sidereal mode); file selections served analytically report
/// `source_is_requested=false` like subject construction does.
pub(super) fn equatorial_full_dict<'py>(
    py: Python<'py>,
    backend: &(impl EquatorialService + ?Sized),
    julian_day: f64,
    body: i32,
    perspective_type: &str,
    topo: Option<(f64, f64, f64)>,
) -> PyResult<Bound<'py, PyDict>> {
    let request = kerykeion_core::backend::events::horizon::equatorial_request(
        julian_day,
        body,
        perspective_type,
        topo,
    )
    .map_err(|error| native_error(error, &[]))?;
    let point = request.point;
    let result = backend
        .equatorial_full(&request)
        .map_err(|e| native_error(e, &[]))?;
    let out = PyDict::new(py);
    out.set_item("body", body)?;
    out.set_item("point", point.as_str())?;
    out.set_item("right_ascension", result.right_ascension)?;
    out.set_item("declination", result.declination)?;
    out.set_item("distance", result.distance)?;
    out.set_item("right_ascension_speed", result.ra_speed)?;
    out.set_item("declination_speed", result.dec_speed)?;
    out.set_item("distance_speed", result.distance_speed)?;
    out.set_item("source", super::session::source_label(result.source))?;
    out.set_item("source_is_requested", result.source_is_requested)?;
    Ok(out)
}
/// Find one Sun twilight crossing with no refraction or solar-disc correction.
///
/// Validates the UT seed and observer, maps civil/nautical/astronomical to the
/// geometric center's −6/−12/−18 degree depression, then delegates exactly one
/// search. `rising` selects dawn rather than dusk; returned UT days can lie
/// outside the caller's civil day. Polar absence is `None`; invalid kinds,
/// coordinates and backend failures raise typed errors. No alternate engine or
/// consumer-side astronomical solver is used; observer height is fixed at 0 m.
pub(super) fn twilight_crossing_jd(
    backend: &(impl TwilightService + ?Sized),
    julian_day: f64,
    kind: &str,
    rising: bool,
    latitude: f64,
    longitude: f64,
) -> PyResult<Option<f64>> {
    kerykeion_core::backend::events::horizon::twilight(
        backend, julian_day, kind, rising, latitude, longitude,
    )
    .map_err(|error| native_error(error, &[]))
}

/// Read the tropical geocentric Sun's true altitude for sect classification.
///
/// Validates UT days, degrees north/east and finite height in meters, then
/// delegates to the existing observer service independently of chart settings.
/// The result is unrefracted degrees above the horizon (≥0 is diurnal). Invalid
/// input and missing backend data remain typed errors, never house-based guesses.
pub(super) fn sun_altitude_degrees(
    backend: &(impl ObserverService + ?Sized),
    julian_day: f64,
    latitude: f64,
    longitude: f64,
    altitude_m: f64,
) -> PyResult<f64> {
    kerykeion_core::backend::events::horizon::sun_altitude(
        backend, julian_day, latitude, longitude, altitude_m,
    )
    .map_err(|error| native_error(error, &[]))
}

/// Project physical RA/declination onto the observer's horizon in native Rust.
///
/// Uses the existing mean-sidereal-time polynomial and spherical projection in
/// the moon-phase core, preserving its hour-angle wrap and zenith/nadir zero
/// azimuth convention. All angles are degrees; the date is UT. Azimuth is north
/// through east in [0,360), altitude is geometric, not refracted. Non-finite
/// dates, angles or projection results raise a native configuration error. Finite
/// angles retain the Source helper's unrestricted degree domain, including
/// longitudes outside a signed turn and latitude/declination outside ±90.
/// Physical observer validation remains with backend acquisition; this pure
/// operation requires no session and does not replace or revalidate acquisition.
/// The shared GMST's native power error propagates with its original nominal
/// class/arguments before the separate nonfinite-result configuration check.
#[pyfunction]
#[pyo3(signature = (*, ra_deg, dec_deg, julian_day, latitude, longitude))]
pub(super) fn equatorial_to_horizontal(
    ra_deg: f64,
    dec_deg: f64,
    julian_day: f64,
    latitude: f64,
    longitude: f64,
) -> PyResult<(f64, f64)> {
    validate_finite_observer(julian_day, latitude, longitude)?;
    if !ra_deg.is_finite() || !dec_deg.is_finite() {
        return Err(invalid(
            "right ascension and declination must be finite numbers",
        ));
    }
    let result = kerykeion_core::sky::moon_phase::equatorial_to_horizontal(
        ra_deg, dec_deg, julian_day, latitude, longitude,
    )
    .map_err(|error| native_error(error, &[]))?;
    if !result.0.is_finite() || !result.1.is_finite() {
        return Err(invalid(
            "horizontal projection arithmetic produced non-finite coordinates",
        ));
    }
    Ok(result)
}
