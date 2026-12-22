//! Raw heliocentric searches retain actual native directions and explicit limits.
use kerykeion_backend_libephemeris::LibEphemerisBackend;

mod support;
pub use support::native_context;

#[test]
fn raw_helio_ut_native_directions_bracket_the_seed() {
    let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
    let seed = 2_460_310.5;
    let future = backend.helio_cross_ut_raw(2, 90.0, seed, 2, false).unwrap();
    let past = backend.helio_cross_ut_raw(2, 90.0, seed, 2, true).unwrap();
    assert!(past < seed && future > seed);
    assert!(past.is_finite() && future.is_finite());
    assert!(future - past < 100.0);
}

#[test]
fn raw_helio_sidereal_admission_and_invalid_dates_match_native() {
    let backend = LibEphemerisBackend::with_leb_file(native_context::core_file()).unwrap();
    let native = libephemeris_core::native::Session::from_context(native_context::bound_context([
        native_context::core_file(),
    ]));
    // SDK4 admits this original sidereal request. Compare its actual result
    // rather than preserving the retired adapter's unsupported-frame refusal.
    let expected = native
        .helio_cross_ut(2, 90.0, 2_460_310.5, 65538, 1)
        .unwrap();
    let actual = backend
        .helio_cross_ut_raw(2, 90.0, 2_460_310.5, 65538, false)
        .unwrap();
    assert!(
        actual.to_bits() == expected.time.to_bits(),
        "sidereal heliocentric crossing differs from the same native request"
    );
    assert!(
        backend
            .helio_cross_ut_raw(2, 90.0, f64::NAN, 2, false)
            .is_err()
    );
}
