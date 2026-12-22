//! Direct TT native node reads preserve both directions and all actual coordinates.
use kerykeion_backend_libephemeris::LibEphemerisBackend;

#[test]
fn native_tt_reads_and_directions_preserve_node_roots() {
    let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
    let seed = 2_460_310.5;
    let forward = backend.mooncross_node_tt_raw(seed, 2, false).unwrap();
    let backward = backend.mooncross_node_tt_raw(seed, 2, true).unwrap();
    assert!(backward.0 < seed && forward.0 > seed);
    for hit in [forward, backward] {
        let (position, _) = backend.calc_tt_raw(hit.0, 1, 258).unwrap();
        assert!(position[1].abs() < 1e-6);
        assert_eq!(hit.1, position[0]);
        assert_eq!(hit.2, position[1]);
    }
    let ut = backend.mooncross_node_ut_raw(seed, 2, false).unwrap();
    assert!((forward.0 - ut.0).abs() > 1e-5);
}

#[test]
fn nonfinite_tt_refuses() {
    let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
    for day in [f64::NAN, f64::INFINITY] {
        assert!(backend.mooncross_node_tt_raw(day, 2, false).is_err());
    }
}
