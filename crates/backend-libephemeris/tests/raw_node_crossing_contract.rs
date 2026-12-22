//! Complete native node tuples retain UT direction and actual lunar coordinates.

use kerykeion_backend_libephemeris::{LibEphemerisBackend, RawNodeCrossingError};

mod support;
pub use support::native_context;

#[test]
fn raw_node_ut_directions_and_coordinates_are_retained() {
    let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
    let seed = 2_460_310.5;
    let next = backend.mooncross_node_ut_raw(seed, 2, false).unwrap();
    let previous = backend.mooncross_node_ut_raw(seed, 2, true).unwrap();
    assert!(previous.0 < seed && next.0 > seed);
    for hit in [next, previous] {
        assert!(hit.0.is_finite() && hit.1.is_finite() && hit.2.is_finite());
        assert!((0.0..360.0).contains(&hit.1));
        assert!(hit.2.abs() < 1e-6);
    }
    assert!(next.0 - previous.0 > 10.0 && next.0 - previous.0 < 18.0);
}

#[test]
fn raw_node_shape_frame_and_nonfinite_admission_matches_native() {
    let backend = LibEphemerisBackend::with_leb_file(native_context::core_file()).unwrap();
    let native = libephemeris_core::native::Session::from_context(native_context::bound_context([
        native_context::core_file(),
    ]));
    for flags in [8194, 4098, 2050, 65538] {
        let expected = native.mooncross_node_ut_direction(
            2_460_310.5,
            flags,
            libephemeris_core::events::SearchDirection::Forward,
        );
        let actual = backend.mooncross_node_ut_raw(2_460_310.5, flags, false);
        // Retain every original flag and all three native result words, or
        // the complete public error when the native search refuses the shape.
        match (expected, actual) {
            (Ok(expected), Ok(actual)) => assert!(
                actual.0.to_bits() == expected.time.to_bits()
                    && actual.1.to_bits() == expected.longitude.to_bits()
                    && actual.2.to_bits() == expected.latitude.to_bits(),
                "node crossing differs from the same native request"
            ),
            (Err(expected), Err(RawNodeCrossingError::Public(actual))) => {
                assert_eq!(actual, expected.to_string());
            }
            _ => panic!("node crossing changed native admission or its public error carrier"),
        }
    }
    assert!(backend.mooncross_node_ut_raw(f64::NAN, 2, false).is_err());
}
