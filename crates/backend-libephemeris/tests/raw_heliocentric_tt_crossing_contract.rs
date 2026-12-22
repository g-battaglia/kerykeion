//! Direct TT native heliocentric reads preserve both directions and the actual root.
use kerykeion_backend_libephemeris::LibEphemerisBackend;

#[test]
fn native_tt_reads_and_directions_preserve_heliocentric_roots() {
    let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
    let seed = 2_460_310.5;
    let forward = backend.helio_cross_tt_raw(2, 90.0, seed, 2, false).unwrap();
    let backward = backend.helio_cross_tt_raw(2, 90.0, seed, 2, true).unwrap();
    assert!(backward < seed && forward > seed);
    for time in [forward, backward] {
        let (position, _) = backend.calc_tt_raw(time, 2, 266).unwrap();
        let residual = (position[0] - 90.0 + 180.0).rem_euclid(360.0) - 180.0;
        assert!(residual.abs() < 1e-6);
    }
    let ut = backend.helio_cross_ut_raw(2, 90.0, seed, 2, false).unwrap();
    assert!((forward - ut).abs() > 1e-5);
}

#[test]
fn nonfinite_tt_and_target_refuse() {
    let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
    assert!(
        backend
            .helio_cross_tt_raw(2, 90.0, f64::NAN, 2, false)
            .is_err()
    );
    assert!(
        backend
            .helio_cross_tt_raw(2, f64::NAN, 2_460_310.5, 2, false)
            .is_err()
    );
}
