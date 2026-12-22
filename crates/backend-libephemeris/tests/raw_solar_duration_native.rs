//! Solar duration forwards the original request to the public native Session.

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::EclipseSearchService;
use kerykeion_core::foundation::error::KerykeionError;
use libephemeris_core::constants::{FLG_SIDEREAL, FLG_SPEED, FLG_SWIEPH};
use libephemeris_core::native::Session;
use libephemeris_core::time::{Calendar, julday};

mod support;
pub use support::native_context;

#[test]
fn raw_and_typed_duration_match_the_same_public_native_operation() {
    let image = native_context::core_file();
    let backend = LibEphemerisBackend::with_leb_file(image.clone())
        .unwrap_or_else(|_| panic!("the admitted test image must bind"));
    let native = Session::from_context(native_context::bound_context([image]));
    let mut saw_positive = false;
    let mut saw_zero = false;

    // Native searches supply actual central and partial maxima. No event word
    // or duration is a fixture: every expected value stays in this process.
    for year in [2024, 2025, 2026] {
        let start = julday(year, 1, 1, 0.0, Calendar::Gregorian)
            .unwrap_or_else(|_| panic!("the declared Gregorian seed must be valid"));
        let (_, contacts) = native
            .sol_eclipse_when_glob(start, FLG_SWIEPH, 0, false)
            .unwrap_or_else(|_| panic!("the native test search must find its first eclipse"));
        let maximum = contacts[0];
        for flags in [FLG_SWIEPH, FLG_SWIEPH | FLG_SPEED] {
            let expected = native
                .solar_eclipse_duration_at_ut(maximum, flags)
                .unwrap_or_else(|_| panic!("the native duration request must be served"));
            let actual = backend
                .calc_solar_eclipse_duration_raw(maximum, flags)
                .unwrap_or_else(|_| panic!("the raw duration request must be served"));
            assert!(
                actual.to_bits() == expected.to_bits(),
                "raw duration differs from the public native Session"
            );
            if flags == FLG_SWIEPH {
                assert!(
                    expected.is_finite() && expected >= 0.0,
                    "native duration domain"
                );
                saw_positive |= expected > 0.0;
                saw_zero |= expected == 0.0;
                let expected = (expected > 0.0).then_some(expected);
                let actual = backend
                    .solar_eclipse_duration_minutes(maximum)
                    .unwrap_or_else(|_| panic!("the typed duration request must be served"));
                assert!(
                    actual.map(f64::to_bits) == expected.map(f64::to_bits),
                    "typed duration changed native bits or optional-field presence"
                );
            }
        }
    }
    assert!(
        saw_positive && saw_zero,
        "central and non-central branches must execute"
    );
}

#[test]
fn raw_duration_preserves_the_native_frame_flag_refusal() {
    let image = native_context::core_file();
    let backend = LibEphemerisBackend::with_leb_file(image.clone())
        .unwrap_or_else(|_| panic!("the admitted test image must bind"));
    let native = Session::from_context(native_context::bound_context([image]));
    let day = julday(2026, 1, 1, 0.0, Calendar::Gregorian)
        .unwrap_or_else(|_| panic!("the declared Gregorian seed must be valid"));
    let flags = FLG_SWIEPH | FLG_SIDEREAL;
    let expected = native
        .solar_eclipse_duration_at_ut(day, flags)
        .err()
        .unwrap_or_else(|| panic!("the native operation must refuse the declared frame"));
    let expected = match expected {
        libephemeris_core::native::SolarDurationError::Where(error)
        | libephemeris_core::native::SolarDurationError::Native(error)
        | libephemeris_core::native::SolarDurationError::Reader { error, .. } => error,
    };
    assert!(
        matches!(
            &expected,
            libephemeris_core::errors::Error::UnsupportedFlagCombination { .. }
        ),
        "the native refusal must retain its typed flag category"
    );
    let actual = backend
        .calc_solar_eclipse_duration_raw(day, flags)
        .err()
        .unwrap_or_else(|| panic!("the adapter must not mask a native frame refusal"));
    let KerykeionError::UnsupportedCapability { reason, .. } = actual else {
        panic!("the adapter must retain its native unsupported-capability projection");
    };
    assert!(
        reason.contains(&format!("{expected:?}")),
        "the adapter must preserve the complete native flag refusal"
    );
}
