//! Local eclipse transport against the same pinned primary Session.

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use libephemeris_core::api::{FLG_SWIEPH, LocalSolarTimes};

mod support;
pub use support::native_context;

#[test]
fn raw_local_eclipses_retain_all_native_contact_and_attribute_words() {
    let image = native_context::core_file();
    let backend = LibEphemerisBackend::with_leb_file(image.clone()).unwrap();
    let native = native_context::bound_context([image])
        .primary_session_builder()
        .build()
        .unwrap();
    let day = 2_460_310.5;
    for altitude in [0.0, 1_250.0] {
        let site = (12.5, 41.9, altitude);
        let site_words = [site.0, site.1, site.2];
        for backwards in [false, true] {
            let expected = native
                .sol_eclipse_when_loc(day, site_words, FLG_SWIEPH, backwards)
                .unwrap();
            let LocalSolarTimes::Ten(times) = expected.times else {
                panic!("LibEphemeris must supply ten local solar contact slots");
            };
            let actual = backend
                .sol_eclipse_when_loc_raw(day, site, FLG_SWIEPH, backwards)
                .unwrap();
            assert_eq!(actual.0, expected.status);
            assert!(
                actual.1.map(f64::to_bits) == times.map(f64::to_bits)
                    && actual.2.map(f64::to_bits) == expected.attributes.map(f64::to_bits),
                "solar word differs at altitude={altitude}, backwards={backwards}"
            );

            let expected = native
                .lun_eclipse_when_loc(day, site_words, FLG_SWIEPH, backwards)
                .unwrap();
            let actual = backend
                .lun_eclipse_when_loc_raw(day, site, FLG_SWIEPH, backwards)
                .unwrap();
            assert_eq!(actual.0, expected.status);
            assert!(
                actual.1.map(f64::to_bits) == expected.times.map(f64::to_bits)
                    && actual.2.map(f64::to_bits) == expected.attributes.map(f64::to_bits),
                "lunar word differs at altitude={altitude}, backwards={backwards}"
            );
        }
    }
}
