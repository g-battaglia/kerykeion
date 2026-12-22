//! Raw lunar crossings retain UT direction and refuse unserved angular shapes.

use kerykeion_backend_libephemeris::LibEphemerisBackend;

mod support;
pub use support::native_context;

#[test]
fn raw_ut_directions_bracket_seed_and_repeat_as_native_events() {
    let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
    let seed = 2_460_310.5;
    let next = backend.mooncross_ut_raw(90.0, seed, 2, false).unwrap();
    let previous = backend.mooncross_ut_raw(90.0, seed, 2, true).unwrap();
    assert!(previous.is_finite() && previous < seed);
    assert!(next.is_finite() && next > seed);
    assert!(next - previous > 20.0 && next - previous < 35.0);
    let repeated = backend
        .mooncross_ut_raw(90.0, previous + 1.0, 2, false)
        .unwrap();
    assert!((next - repeated).abs() <= 1e-9);
}

#[test]
fn raw_shape_sidereal_and_nonfinite_admission_matches_native() {
    let backend = LibEphemerisBackend::with_leb_file(native_context::core_file()).unwrap();
    assert!(
        backend
            .mooncross_ut_raw(90.0, 2_460_310.5, 4098, false)
            .is_err()
    );
    assert!(backend.mooncross_ut_raw(90.0, f64::NAN, 2, false).is_err());
    let native = libephemeris_core::native::Session::from_context(native_context::bound_context([
        native_context::core_file(),
    ]));
    // Sidereal support belongs to the current native search, with identical
    // operands and context on both sides of this transport check.
    let expected = native
        .mooncross_ut_direction(
            90.0,
            2_460_310.5,
            65538,
            libephemeris_core::events::SearchDirection::Forward,
        )
        .unwrap();
    let actual = backend
        .mooncross_ut_raw(90.0, 2_460_310.5, 65538, false)
        .unwrap();
    assert!(
        actual.to_bits() == expected.time.to_bits(),
        "sidereal lunar crossing differs from the same native request"
    );
}
