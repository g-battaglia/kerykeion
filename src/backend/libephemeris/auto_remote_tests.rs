//! Verify the offline Auto route with and without the embedded planetary series.

use super::*;
use crate::backend::diagnostics::TraceService;
use crate::configuration::settings::BodyId;
use libephemeris_core::constants::{FLG_BARYCTR, FLG_TRUEPOS, FLG_XYZ, SUN};
use libephemeris_core::context::EffectiveNetworkPolicy;
use libephemeris_core::native::Session;
use libephemeris_core::positions::{BackendLeg, LegAvailability, plan_route};
use libephemeris_core::trace;

/// The Sun at J2000 is absent from the asteroid group, not outside the tier's dates.
const DAY: f64 = 2_451_545.0;

/// Check the actual feature graph even on hosts without external coefficient files.
#[test]
fn auto_offers_only_local_legs_in_this_build() {
    for (leb, jpl, expected) in [
        (true, true, &[BackendLeg::Leb, BackendLeg::NativeJpl][..]),
        (true, false, &[BackendLeg::Leb]),
        (false, true, &[BackendLeg::NativeJpl]),
        (false, false, &[]),
    ] {
        let plan = plan_route(
            ProviderMode::Auto,
            LegAvailability::new(leb, jpl),
            EffectiveNetworkPolicy::Sealed,
        );
        let mut legs = expected.to_vec();
        if cfg!(feature = "analytical") {
            legs.push(BackendLeg::Analytical);
        }
        assert_eq!(plan.legs(), legs);
    }
}

/// Bind a real group without Sun data and an empty, isolated local JPL directory.
fn with_local_miss(check: impl FnOnce(&mut LibEphemerisBackend)) {
    let Some(file) = external_test_data::file("leb/medium_asteroids.leb2") else {
        return;
    };
    let home = std::env::temp_dir().join(format!(
        "kerykeion-auto-{:?}-{}",
        std::thread::current().id(),
        std::process::id()
    ));
    std::fs::create_dir(&home).unwrap();
    let mut backend = LibEphemerisBackend::with_default_leb_file_in(
        Some(file.to_str().unwrap()),
        Some("auto"),
        home.clone(),
    )
    .unwrap();
    assert!(!backend.image.as_ref().unwrap().has_body(SUN).unwrap());
    let context = backend.raw_position_context().unwrap();
    assert_eq!(context.mode(), ProviderMode::Auto);
    assert_eq!(
        context.effective_network_policy(),
        EffectiveNetworkPolicy::Sealed
    );
    assert!(context.horizons_client().is_none());
    let token = backend.start_tracing();
    trace::try_record(900, "parent marker").unwrap();
    check(&mut backend);
    let records = backend.trace_results().unwrap();
    assert_eq!(records.get(&900).map(String::as_str), Some("parent marker"));
    let expected = cfg!(feature = "analytical").then_some("DE441-H1");
    assert_eq!(records.get(&SUN).map(String::as_str), expected);
    assert!(backend.reset_tracing(token));
    assert!(!trace::is_active());
    assert!(backend.horizons_context.is_none());
    // Any implicit download or directory creation must fail the test.
    std::fs::remove_dir(home).unwrap();
}

/// Compare each refusal to the SDK entry for the same clock, body and flags.
fn assert_native_error(
    backend: &LibEphemerisBackend,
    flags: i32,
    ut: bool,
    operation: &'static str,
    actual: KerykeionError,
) {
    let session = Session::from_context(backend.raw_position_context().unwrap());
    let error = if ut {
        session.calc_ut(DAY, SUN, flags)
    } else {
        session.calc(DAY, SUN, flags)
    }
    .unwrap_err();
    assert!(matches!(
        error,
        LebError::ConfigurationMissing {
            missing_config: "analytical",
            ..
        }
    ));
    let expected = map_leb_error(operation, DAY, error);
    assert_eq!(actual.kind(), expected.kind());
    assert_eq!(actual.to_string(), expected.to_string());
}

/// Both raw clocks keep the SDK's binary64 values, flags or missing-provider error.
#[test]
fn auto_raw_ut_and_tt_preserve_the_native_result() {
    with_local_miss(|backend| {
        let flags = FLG_SWIEPH | FLG_SPEED | FLG_TRUEPOS | FLG_BARYCTR | FLG_XYZ;
        if cfg!(feature = "analytical") {
            let session = Session::from_context(backend.raw_position_context().unwrap());
            let ut = session.calc_ut(DAY, SUN, flags).unwrap();
            let tt = session.calc(DAY, SUN, flags).unwrap();
            for (actual, expected) in [
                (backend.calc_ut_raw(DAY, SUN, flags).unwrap(), ut),
                (backend.calc_tt_raw(DAY, SUN, flags).unwrap(), tt),
            ] {
                assert_eq!(
                    actual.0.map(f64::to_bits),
                    expected.values.map(f64::to_bits)
                );
                assert_eq!(actual.1, expected.returned_flags);
            }
            return;
        }
        let ut = backend.calc_ut_raw(DAY, SUN, flags).unwrap_err();
        assert_native_error(backend, flags, true, "raw retained sidereal position", ut);
        let RawPositionError::Calculation(tt) = backend.calc_tt_raw(DAY, SUN, flags).unwrap_err()
        else {
            panic!("a missing provider is a TT calculation failure");
        };
        assert_native_error(backend, flags, false, "raw TT position", tt);
        backend.reset_session().unwrap();
        let ut = backend.calc_ut_raw(DAY, SUN, flags).unwrap_err();
        assert_native_error(backend, flags, true, "raw retained sidereal position", ut);
    });
}

/// A sidereal read reports the answering provider, never a fictitious LEB hit.
#[test]
fn auto_typed_position_preserves_the_native_source_or_error() {
    with_local_miss(|backend| {
        backend.set_sid_mode(SIDM_LAHIRI, 0.0, 0.0);
        let request = PositionRequest {
            julian_day: DAY,
            body: BodyId(SUN),
            point: AstrologicalPoint::Sun,
            zodiac: ZodiacType::Sidereal,
            sidereal: Some(SiderealMode::Lahiri),
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::TrueGeocentric,
            observer: None,
            planetocentric_center: None,
        };
        let flags = FLG_SWIEPH | FLG_SPEED | FLG_TRUEPOS | FLG_SIDEREAL;
        if cfg!(feature = "analytical") {
            let result = backend.position(&request).unwrap();
            assert_eq!(result.source, crate::backend::EphemerisSource::Analytical);
            assert_eq!(result.precision_class, PrecisionClass::Analytical);
            assert!(!result.source_is_requested);
            return;
        }
        let error = backend.position(&request).unwrap_err();
        assert_native_error(backend, flags, true, "position", error);
    });
}

/// Both equatorial projections refuse to substitute a remote vector.
#[test]
fn auto_equatorial_preserves_the_native_result_or_error() {
    with_local_miss(|backend| {
        let request = EquatorialRequest {
            julian_day: DAY,
            body: BodyId(SUN),
            point: AstrologicalPoint::Sun,
            perspective: Perspective::TrueGeocentric,
            observer: None,
            planetocentric_center: None,
        };
        let flags = FLG_SWIEPH | FLG_SPEED | FLG_TRUEPOS | FLG_EQUATORIAL;
        if cfg!(feature = "analytical") {
            let full = backend.equatorial_full(&request).unwrap();
            let simple = backend.equatorial(&request).unwrap();
            assert_eq!(full.source, crate::backend::EphemerisSource::Analytical);
            assert!(!full.source_is_requested);
            assert_eq!(
                simple.right_ascension.to_bits(),
                full.right_ascension.to_bits()
            );
            assert_eq!(simple.declination.to_bits(), full.declination.to_bits());
            return;
        }
        let full = backend.equatorial_full(&request).unwrap_err();
        let simple = backend.equatorial(&request).unwrap_err();
        for error in [full, simple] {
            assert_native_error(backend, flags, true, "equatorial", error);
        }
    });
}
