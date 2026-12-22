//! Native EoT honors actual served Sun/GAST and explicit normalization domains.
use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::{EquatorialRequest, EquatorialService, TimeAngleService};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::Perspective;

mod support;
pub use support::native_context;

#[test]
fn bound_equation_matches_the_complete_sdk_operation() {
    let image = native_context::core_file();
    let backend = LibEphemerisBackend::with_leb_file(image.clone()).unwrap();
    let sdk = native_context::bound_context([image])
        .primary_session_builder()
        .build()
        .unwrap();
    for day in [
        2415020.5,
        2441317.5,
        2451545.0,
        2451575.0,
        2451855.0,
        2457754.499996,
        2460111.0208333335,
        2464328.5,
    ] {
        assert_eq!(
            backend.time_equ_raw(day).unwrap().to_bits(),
            sdk.time_equ(day).unwrap().days.to_bits(),
            "UT1 input {day}"
        );
    }
}

#[test]
fn native_normalization_refuses_nonfinite_provider_words() {
    for values in [
        (f64::NAN, 0.0, 0.0),
        (2451545.0, f64::INFINITY, 0.0),
        (2451545.0, 0.0, f64::NAN),
    ] {
        assert!(
            LibEphemerisBackend::time_equ_components_raw(values.0, values.1, values.2).is_err()
        );
    }
}

#[test]
fn actual_shared_native_providers_preserve_seasonal_sign() {
    let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
    for (day, positive) in [(2451575.0, false), (2451855.0, true)] {
        let request = EquatorialRequest {
            julian_day: day,
            point: AstrologicalPoint::Sun,
            body: BodyId(0),
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        };
        let sun = backend.equatorial(&request).unwrap();
        let gast = backend.greenwich_sidereal_time_hours(day).unwrap();
        let days =
            LibEphemerisBackend::time_equ_components_raw(day, sun.right_ascension, gast).unwrap();
        assert!(days.is_finite() && days.abs() < 0.02 && (days > 0.0) == positive);
    }
}
