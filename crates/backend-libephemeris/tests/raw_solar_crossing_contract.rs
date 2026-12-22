//! Raw solar crossings retain UT direction and refuse unserved angular shapes.

use kerykeion_backend_libephemeris::{LibEphemerisBackend, RawSolarCrossingError};
use libephemeris_core::events::SearchDirection;

mod support;
pub use support::native_context;

#[test]
fn raw_ut_directions_bracket_seed_and_repeat_as_native_events() {
    let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
    let seed = 2_460_310.5;
    let next = backend.solcross_ut_raw(90.0, seed, 2, false).unwrap();
    let previous = backend.solcross_ut_raw(90.0, seed, 2, true).unwrap();
    assert!(previous.is_finite() && previous < seed);
    assert!(next.is_finite() && next > seed);
    assert!(next - previous > 360.0 && next - previous < 370.0);
    let repeated = backend
        .solcross_ut_raw(90.0, previous + 1.0, 2, false)
        .unwrap();
    assert!((next - repeated).abs() <= 1e-9);
}

#[test]
fn raw_shape_and_nonfinite_inputs_are_explicit_failures() {
    let backend = LibEphemerisBackend::with_leb_file(native_context::core_file()).unwrap();
    assert!(
        backend
            .solcross_ut_raw(90.0, 2_460_310.5, 4098, false)
            .is_err()
    );
    assert!(backend.solcross_ut_raw(90.0, f64::NAN, 2, false).is_err());
    let native = libephemeris_core::native::Session::from_context(native_context::bound_context([
        native_context::core_file(),
    ]));
    // Sidereal admission belongs to the configured public Session. Keep the
    // original seed, target and flag word, without the retired adapter refusal.
    let expected = native
        .solcross_ut_direction(90.0, 2_460_310.5, 65538, SearchDirection::Forward)
        .unwrap();
    let actual = backend
        .solcross_ut_raw(90.0, 2_460_310.5, 65538, false)
        .unwrap();
    assert!(
        actual.to_bits() == expected.time.to_bits(),
        "the sidereal crossing differs from the same configured native request"
    );
    // Stored angular-shape refusal is a typed SDK public Error. Keep its
    // exact native message rather than the adapter's diagnostic Debug prefix.
    let expected = native
        .solcross_ut_direction(90.0, 2_460_310.5, 8194, SearchDirection::Forward)
        .unwrap_err();
    assert!(matches!(
        expected,
        libephemeris_core::errors::Error::UnsupportedFlagCombination { .. }
    ));
    let Err(RawSolarCrossingError::Public(message)) =
        backend.solcross_ut_raw(90.0, 2_460_310.5, 8194, false)
    else {
        panic!("the adapter must retain the typed native shape refusal");
    };
    assert_eq!(message, expected.to_string());

    // The current SDK owns the heliocentric-Sun failure. Its public crossing
    // error is not the retired bare CrossingDiverged carrier.
    let expected = native
        .solcross_ut_direction(90.0, 2_460_310.5, 10, SearchDirection::Forward)
        .unwrap_err();
    assert!(matches!(
        expected,
        libephemeris_core::errors::Error::PublicCrossing { .. }
    ));
    let Err(RawSolarCrossingError::Public(detail)) =
        backend.solcross_ut_raw(90.0, 2_460_310.5, 10, false)
    else {
        panic!("the adapter must retain the native public crossing failure");
    };
    assert_eq!(detail, expected.to_string());
}
