//! Rise/set, meridian transits and twilight crossings over the bound image.
//!
//! Like the first-group suite, every test runs against the bound LEB
//! image through [`LibEphemerisBackend`] — no synthetic provider, no
//! analytical fallback. Assertions are structural (finiteness, ranges,
//! source session shape, explicit error taxonomy) plus self-consistency
//! invariants (solar noon between sunrise and sunset, polar absence as
//! `None` for polar absence).
//!
//! Data identity: the image resolved by
//! [`LibEphemerisBackend::with_default_leb_file`] (the suite fails
//! loudly when no image is configured — a skipped suite would hide a
//! broken data path).

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::{RiseSetService, TwilightKind, TwilightService};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::error::KerykeionError;

/// Fixed UT Julian Day for the suites (2023-02-25 00:00 UT, inside the
/// sealed LEB coverage; an out-of-coverage refusal fails the suite loudly
/// instead of testing another date silently).
const JD: f64 = 2460000.5;

/// Rome, the mid-latitude site: the Sun rises, culminates and sets.
const ROME_LAT: f64 = 41.9;
/// Rome longitude east, degrees.
const ROME_LON: f64 = 12.5;

/// Near-pole site in polar night at this JD: the Sun never crosses the
/// horizon, so rise/set degrade to absent events while the meridian
/// transit still exists.
const POLAR_LAT: f64 = 89.0;

fn backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_default_leb_file().expect(
        "This ephemeris test needs a bound LEB image (KERYKEION_LEB_FILE or ~/.libephemeris/leb/base_core.leb2)",
    )
}

fn assert_event(label: &str, value: f64) {
    assert!(
        value.is_finite(),
        "{label}: non-finite event instant {value}"
    );
    assert!(
        value > JD,
        "{label}: event {value} is not after the search start {JD}"
    );
    assert!(
        value - JD < 2.0,
        "{label}: event {value} outside the 2-day sealed search window from {JD}"
    );
}

#[test]
fn leb_sun_rise_set_and_transit_serve_at_rome() {
    let backend = backend();
    let events = backend
        .rise_set(JD, BodyId(0), ROME_LAT, ROME_LON)
        .expect("Sun rise/set serves");
    let (Some(rise), Some(set)) = (events.rise_jd, events.set_jd) else {
        panic!("Rome in February has both sunrise and sunset: {events:?}");
    };
    assert_event("sunrise", rise);
    assert_event("sunset", set);
    let transit = backend
        .meridian_transit(JD, BodyId(0), ROME_LAT, ROME_LON)
        .expect("solar transit serves")
        .expect("the Sun culminates even on days it rises");
    assert_event("solar noon", transit);
    // Self-consistency: the culmination falls between the horizon
    // crossings on an ordinary mid-latitude day.
    assert!(
        rise < transit && transit < set,
        "expected rise {rise} < transit {transit} < set {set}"
    );
}

#[test]
fn leb_moon_rise_set_call_succeeds() {
    let backend = backend();
    let events = backend
        .rise_set(JD, BodyId(1), ROME_LAT, ROME_LON)
        .expect("Moon rise/set serves");
    for (label, instant) in [("moonrise", events.rise_jd), ("moonset", events.set_jd)] {
        if let Some(jd) = instant {
            assert_event(label, jd);
        }
    }
    let transit = backend
        .meridian_transit(JD, BodyId(1), ROME_LAT, ROME_LON)
        .expect("lunar transit serves");
    if let Some(jd) = transit {
        assert_event("lunar transit", jd);
    }
}

#[test]
fn leb_polar_night_degrades_to_absent_events() {
    let backend = backend();
    let events = backend
        .rise_set(JD, BodyId(0), POLAR_LAT, ROME_LON)
        .expect("polar search succeeds");
    assert!(
        events.rise_jd.is_none() && events.set_jd.is_none(),
        "polar night has no sunrise or sunset, never an error: {events:?}"
    );
    // A meridian crossing is not a horizon crossing, so the Sun still
    // culminates on a day it never rises.
    let transit = backend
        .meridian_transit(JD, BodyId(0), POLAR_LAT, ROME_LON)
        .expect("polar transit serves")
        .expect("the Sun culminates during polar night");
    assert_event("polar solar noon", transit);
}

#[test]
fn leb_twilight_crossings_serve_at_rome() {
    let backend = backend();
    for kind in [
        TwilightKind::Civil,
        TwilightKind::Nautical,
        TwilightKind::Astronomical,
    ] {
        for rising in [true, false] {
            let label = format!("{kind:?} {}", if rising { "dawn" } else { "dusk" });
            let found = backend
                .twilight_crossing(JD, kind, rising, ROME_LAT, ROME_LON)
                .unwrap_or_else(|e| panic!("{label} serves: {e}"));
            if let Some(jd) = found {
                assert_event(&label, jd);
            }
        }
    }
    // Civil twilight definitely occurs at Rome in February, both ends.
    assert!(
        backend
            .twilight_crossing(JD, TwilightKind::Civil, true, ROME_LAT, ROME_LON)
            .expect("civil dawn serves")
            .is_some(),
        "civil dawn occurs at Rome in February"
    );
    assert!(
        backend
            .twilight_crossing(JD, TwilightKind::Civil, false, ROME_LAT, ROME_LON)
            .expect("civil dusk serves")
            .is_some(),
        "civil dusk occurs at Rome in February"
    );
}

#[test]
fn leb_polar_twilight_call_succeeds() {
    let backend = backend();
    // No absence is asserted here (high-latitude twilight geometry at
    // this JD is engine-measured, not stipulated): the contract under
    // test is that a missing twilight is `None`, never an error.
    for kind in [
        TwilightKind::Civil,
        TwilightKind::Nautical,
        TwilightKind::Astronomical,
    ] {
        for rising in [true, false] {
            let found = backend
                .twilight_crossing(JD, kind, rising, POLAR_LAT, ROME_LON)
                .unwrap_or_else(|e| panic!("polar {kind:?} rising={rising} serves: {e}"));
            if let Some(jd) = found {
                assert_event(&format!("polar {kind:?} rising={rising}"), jd);
            }
        }
    }
}

#[test]
fn leb_unknown_body_refuses_before_any_engine_call() {
    let backend = backend();
    assert!(
        matches!(
            backend.rise_set(JD, BodyId(999), ROME_LAT, ROME_LON),
            Err(KerykeionError::UnsupportedCapability { .. })
        ),
        "unknown rise/set body refuses first"
    );
    assert!(
        matches!(
            backend.meridian_transit(JD, BodyId(999), ROME_LAT, ROME_LON),
            Err(KerykeionError::UnsupportedCapability { .. })
        ),
        "unknown transit body refuses first"
    );
}

#[test]
fn leb_invalid_observer_is_an_explicit_error() {
    let backend = backend();
    // The sealed path validates finiteness (out-of-range finite
    // latitudes are trigonometric input, range-checked by the factory
    // per the source contract — see `SunTimesFactory::from_date`);
    // a non-finite observer is an explicit coordinate error.
    assert!(
        matches!(
            backend.rise_set(JD, BodyId(0), f64::INFINITY, ROME_LON),
            Err(KerykeionError::InvalidCoordinates(_))
        ),
        "non-finite latitude is an explicit coordinate error, never a silent event"
    );
}
