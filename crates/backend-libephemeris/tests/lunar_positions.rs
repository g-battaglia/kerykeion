//! Mean, interpolated and true lunar positions from a bound image.
//!
//! Every test here runs against the bound LEB image through
//! [`LibEphemerisBackend`] — no synthetic provider, no analytical
//! fallback. Assertions are structural (finiteness, ranges, source
//! identity, frame/refusal taxonomy).
//!
//! The fixture explicitly selects the configured core image, so independent
//! SDK Sessions and the adapter share the same sealed data and tier. Missing
//! images fail loudly. The mean kernels and interpolated residual grids are
//! linked; the stored-nutation feed still requires the selected image.

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::{
    EngineId, EphemerisSource, EquatorialRequest, EquatorialService, NodesMethod, NodesService,
    PositionRequest, PositionService, SiderealModeWithParams, SiderealService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::error::KerykeionError;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{Perspective, SiderealMode};
use kerykeion_core::subjects::subject::{BirthData, create_subject};
use libephemeris_core::constants::{FLG_SPEED, FLG_SWIEPH, MOON, NODBIT_MEAN, NODBIT_OSCU};

mod support;
pub use support::native_context;

/// Fixed UT Julian Day for the suites (2023-02-25 00:00 UT, inside the
/// sealed LEB coverage when the pinned data is installed).
const JD: f64 = 2460000.5;

fn backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_leb_file(native_context::core_file())
        .expect("lunar tests require the explicitly selected core LEB image")
}

fn lunar_request(body: i32, point: AstrologicalPoint) -> PositionRequest {
    PositionRequest {
        julian_day: JD,
        body: BodyId(body),
        point,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    }
}

fn lunar_equatorial_request(body: i32, point: AstrologicalPoint) -> EquatorialRequest {
    EquatorialRequest {
        julian_day: JD,
        body: BodyId(body),
        point,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    }
}

#[test]
fn mean_node_and_lilith_serve_tropical_places() {
    let backend = backend();
    for (body, point) in [
        (10, AstrologicalPoint::MeanNorthLunarNode),
        (12, AstrologicalPoint::MeanLilith),
    ] {
        let pos = backend
            .position(&lunar_request(body, point))
            .expect("mean lunar point must serve");
        assert_eq!(PositionService::engine(&backend), EngineId::LibEphemeris);
        assert_eq!(pos.source, EphemerisSource::Leb);
        assert!(pos.source_is_requested);
        assert!((0.0..360.0).contains(&pos.longitude), "lon {pos:?}");
        assert!(pos.latitude.abs() < 6.0, "lat {pos:?}");
        assert!(pos.distance > 0.0, "dist {pos:?}");
        assert!(pos.longitude_speed.is_finite());
        assert!(pos.declination.abs() < 30.0, "dec {pos:?}");
    }
    // The node sits exactly on the ecliptic.
    let node = backend
        .position(&lunar_request(10, AstrologicalPoint::MeanNorthLunarNode))
        .expect("mean node must serve");
    assert_eq!(node.latitude, 0.0);
}

#[test]
fn sidereal_lahiri_corrects_through_the_shared_feed() {
    let backend = backend();
    let mut sidereal = lunar_request(12, AstrologicalPoint::MeanLilith);
    sidereal.zodiac = ZodiacType::Sidereal;
    sidereal.sidereal = Some(SiderealMode::Lahiri);
    let sid = backend.position(&sidereal).expect("sidereal must serve");
    let trop = backend
        .position(&lunar_request(12, AstrologicalPoint::MeanLilith))
        .expect("tropical must serve");
    let ayanamsa = backend
        .ayanamsa(
            JD,
            SiderealModeWithParams {
                mode: SiderealMode::Lahiri,
                custom_t0: None,
                custom_ayan_t0: None,
            },
        )
        .expect("ayanamsa must serve");
    let expected = (trop.longitude - ayanamsa).rem_euclid(360.0);
    assert!(
        (sid.longitude - expected).abs() < 1e-9,
        "sid lon {} vs {expected} (ayanamsa {ayanamsa})",
        sid.longitude
    );
    // Declination stays tropical on the sidereal path, like the pin.
    assert_eq!(sid.declination, trop.declination);
}

#[test]
fn helio_barycentric_refuse_explicitly() {
    let backend = backend();
    for perspective in [Perspective::Heliocentric, Perspective::Barycentric] {
        let mut request = lunar_request(10, AstrologicalPoint::MeanNorthLunarNode);
        request.perspective = perspective;
        let error = backend
            .position(&request)
            .expect_err("non-geocentric lunar must refuse");
        assert!(
            matches!(error, KerykeionError::UnsupportedCapability { .. }),
            "wrong refusal: {error:?}"
        );
    }
}

#[test]
fn fixed_epoch_j2000_serves_all_six_lunar_points() {
    // Sealed fixed-epoch lunar serving: the release `calc_ut`
    // fixed-epoch interception applies before any family tail, so all
    // six lunar ids serve through the shared fixed-epoch serving with
    // the family lunar calc as the tropical core. Structural legs
    // only.
    let backend = backend();
    for (body, point) in [
        (10, AstrologicalPoint::MeanNorthLunarNode),
        (12, AstrologicalPoint::MeanLilith),
        (11, AstrologicalPoint::TrueNorthLunarNode),
        (13, AstrologicalPoint::TrueLilith),
        (21, AstrologicalPoint::InterpolatedLilith),
        (22, AstrologicalPoint::InterpolatedPerigee),
    ] {
        let mut fixed = lunar_request(body, point);
        fixed.zodiac = ZodiacType::Sidereal;
        fixed.sidereal = Some(SiderealMode::J2000);
        let pos = backend
            .position(&fixed)
            .expect("fixed-epoch lunar must serve");
        assert_eq!(pos.source, EphemerisSource::Leb);
        assert!(pos.source_is_requested);
        assert!((0.0..360.0).contains(&pos.longitude), "lon {pos:?}");
        assert!(pos.latitude.abs() < 6.0, "lat {pos:?}");
        assert!(pos.distance > 0.0, "dist {pos:?}");
        assert!(pos.longitude_speed.is_finite());
        assert!(pos.latitude_speed.is_finite());
        assert!(pos.distance_speed.is_finite());
        // The frame is actually applied: J2000 longitudes differ from
        // the tropical place at the same instant.
        let trop = backend
            .position(&lunar_request(body, point))
            .expect("tropical must serve");
        assert!(
            (pos.longitude - trop.longitude).abs() > 1e-6,
            "J2000 frame must move the longitude for body {body}"
        );
        // Declination stays tropical on the sidereal path, like the pin.
        assert_eq!(pos.declination, trop.declination);
    }
}

#[test]
fn true_points_serve_tropical_places() {
    // Sealed JPL-state serving: the true-point dispatch
    // runs over the bound-image Moon-state acquisition (public
    // producer primitives, no kernel reimplemented). Structural legs
    // only.
    let backend = backend();
    for (body, point) in [
        (11, AstrologicalPoint::TrueNorthLunarNode),
        (13, AstrologicalPoint::TrueLilith),
    ] {
        let pos = backend
            .position(&lunar_request(body, point))
            .expect("true lunar point must serve");
        assert_eq!(pos.source, EphemerisSource::Leb);
        assert!(pos.source_is_requested);
        assert!((0.0..360.0).contains(&pos.longitude), "lon {pos:?}");
        assert!(pos.latitude.abs() < 6.0, "lat {pos:?}");
        assert!(pos.distance > 0.0, "dist {pos:?}");
        assert!(pos.longitude_speed.is_finite());
        assert!(pos.latitude_speed.is_finite());
        assert!(pos.distance_speed.is_finite());
        assert!(pos.declination.abs() < 30.0, "dec {pos:?}");
    }
    // The true node sits exactly on the ecliptic.
    let node = backend
        .position(&lunar_request(11, AstrologicalPoint::TrueNorthLunarNode))
        .expect("true node must serve");
    assert_eq!(node.latitude, 0.0);
}

#[test]
fn true_sidereal_lahiri_corrects_and_refusals_mirror_mean() {
    // Base-correction sidereal and heliocentric/barycentric legs
    // behave exactly like the mean path (fixed-epoch frames serve
    // through the shared fixed-epoch serving, covered separately).
    let backend = backend();
    let mut sidereal = lunar_request(13, AstrologicalPoint::TrueLilith);
    sidereal.zodiac = ZodiacType::Sidereal;
    sidereal.sidereal = Some(SiderealMode::Lahiri);
    let sid = backend.position(&sidereal).expect("sidereal must serve");
    let trop = backend
        .position(&lunar_request(13, AstrologicalPoint::TrueLilith))
        .expect("tropical must serve");
    let ayanamsa = backend
        .ayanamsa(
            JD,
            SiderealModeWithParams {
                mode: SiderealMode::Lahiri,
                custom_t0: None,
                custom_ayan_t0: None,
            },
        )
        .expect("ayanamsa must serve");
    let expected = (trop.longitude - ayanamsa).rem_euclid(360.0);
    assert!(
        (sid.longitude - expected).abs() < 1e-9,
        "sid lon {} vs {expected} (ayanamsa {ayanamsa})",
        sid.longitude
    );
    // Declination stays tropical on the sidereal path, like the pin.
    assert_eq!(sid.declination, trop.declination);
    for perspective in [Perspective::Heliocentric, Perspective::Barycentric] {
        let mut request = lunar_request(11, AstrologicalPoint::TrueNorthLunarNode);
        request.perspective = perspective;
        let error = backend
            .position(&request)
            .expect_err("non-geocentric lunar must refuse");
        assert!(
            matches!(error, KerykeionError::UnsupportedCapability { .. }),
            "wrong refusal: {error:?}"
        );
    }
}

#[test]
fn interp_apsides_serve_tropical_places() {
    let backend = backend();
    for (body, point) in [
        (21, AstrologicalPoint::InterpolatedLilith),
        (22, AstrologicalPoint::InterpolatedPerigee),
    ] {
        let pos = backend
            .position(&lunar_request(body, point))
            .expect("interpolated lunar point must serve");
        assert_eq!(pos.source, EphemerisSource::Leb);
        assert!(pos.source_is_requested);
        assert!((0.0..360.0).contains(&pos.longitude), "lon {pos:?}");
        assert!(pos.latitude.abs() < 6.0, "lat {pos:?}");
        assert!(pos.distance > 0.0, "dist {pos:?}");
        assert!(pos.longitude_speed.is_finite());
        assert!(pos.declination.abs() < 30.0, "dec {pos:?}");
    }
}

#[test]
fn interp_sidereal_lahiri_corrects_and_refusals_mirror_mean() {
    let backend = backend();
    let mut sidereal = lunar_request(21, AstrologicalPoint::InterpolatedLilith);
    sidereal.zodiac = ZodiacType::Sidereal;
    sidereal.sidereal = Some(SiderealMode::Lahiri);
    let sid = backend.position(&sidereal).expect("sidereal must serve");
    let trop = backend
        .position(&lunar_request(21, AstrologicalPoint::InterpolatedLilith))
        .expect("tropical must serve");
    let ayanamsa = backend
        .ayanamsa(
            JD,
            SiderealModeWithParams {
                mode: SiderealMode::Lahiri,
                custom_t0: None,
                custom_ayan_t0: None,
            },
        )
        .expect("ayanamsa must serve");
    let expected = (trop.longitude - ayanamsa).rem_euclid(360.0);
    assert!(
        (sid.longitude - expected).abs() < 1e-9,
        "sid lon {} vs {expected} (ayanamsa {ayanamsa})",
        sid.longitude
    );
    // Declination stays tropical on the sidereal path, like the pin.
    assert_eq!(sid.declination, trop.declination);
    // Helio/barycentric legs refuse, like the mean path (fixed-epoch
    // frames serve through the shared fixed-epoch serving, covered
    // separately).
    for perspective in [Perspective::Heliocentric, Perspective::Barycentric] {
        let mut request = lunar_request(22, AstrologicalPoint::InterpolatedPerigee);
        request.perspective = perspective;
        let error = backend
            .position(&request)
            .expect_err("non-geocentric lunar must refuse");
        assert!(
            matches!(error, KerykeionError::UnsupportedCapability { .. }),
            "wrong refusal: {error:?}"
        );
    }
}

#[test]
fn lunar_equatorial_serves_both_families_coherent_with_positions() {
    // The neutral equatorial arm reads the same sealed dispatch through
    // the shared true-obliquity tail: its declination slot must equal
    // the position declination at the same instant, and the right
    // ascension lands in [0, 360).
    let backend = backend();
    for (body, point) in [
        (10, AstrologicalPoint::MeanNorthLunarNode),
        (12, AstrologicalPoint::MeanLilith),
        (21, AstrologicalPoint::InterpolatedLilith),
        (22, AstrologicalPoint::InterpolatedPerigee),
    ] {
        let equ = backend
            .equatorial(&lunar_equatorial_request(body, point))
            .expect("lunar equatorial must serve");
        assert!(
            (0.0..360.0).contains(&equ.right_ascension) || equ.right_ascension == 0.0,
            "ra {:?}",
            equ
        );
        assert!(equ.declination.abs() < 30.0, "dec {equ:?}");
        let pos = backend
            .position(&lunar_request(body, point))
            .expect("lunar position must serve");
        assert_eq!(
            equ.declination, pos.declination,
            "equatorial/position declination coherence for body {body}"
        );
    }
    // Non-geocentric equatorial legs refuse like the position arms.
    for perspective in [Perspective::Heliocentric, Perspective::Barycentric] {
        let mut request = lunar_equatorial_request(10, AstrologicalPoint::MeanNorthLunarNode);
        request.perspective = perspective;
        let error = backend
            .equatorial(&request)
            .expect_err("non-geocentric lunar equatorial must refuse");
        assert!(
            matches!(error, KerykeionError::UnsupportedCapability { .. }),
            "wrong refusal: {error:?}"
        );
    }
    // The true family reads the same sealed dispatch through the same
    // tail: equatorial declinations equal the position declinations.
    for (body, point) in [
        (11, AstrologicalPoint::TrueNorthLunarNode),
        (13, AstrologicalPoint::TrueLilith),
    ] {
        let equ = backend
            .equatorial(&lunar_equatorial_request(body, point))
            .expect("true lunar equatorial must serve");
        assert!(
            (0.0..360.0).contains(&equ.right_ascension) || equ.right_ascension == 0.0,
            "ra {:?}",
            equ
        );
        let pos = backend
            .position(&lunar_request(body, point))
            .expect("true lunar position must serve");
        assert_eq!(
            equ.declination, pos.declination,
            "equatorial/position declination coherence for body {body}"
        );
    }
}
/// Compare each typed lunar method with the same public SDK UT operation.
/// The SDK owns observation-clock conversion and all four-point geometry;
/// separate position entries are not an independent node/apse identity.
fn assert_native_lunar_nodes(method: NodesMethod, native_method: i32) {
    let backend = backend();
    let nodes = backend.nodes_apsides(JD, BodyId(1), method).unwrap();
    let native = libephemeris_core::native::Session::from_context(native_context::bound_context([
        std::path::PathBuf::from(backend.label()),
    ]));
    let expected = native
        .nod_aps_ut(JD, MOON, native_method, FLG_SWIEPH | FLG_SPEED)
        .unwrap();
    for (index, actual) in [
        nodes.ascending_longitude,
        nodes.descending_longitude,
        nodes.perihelion_longitude,
        nodes.aphelion_longitude,
    ]
    .into_iter()
    .enumerate()
    {
        assert!((0.0..360.0).contains(&actual), "tropical node/apse range");
        assert!(
            (actual
                - [
                    expected.ascending,
                    expected.descending,
                    expected.perihelion,
                    expected.aphelion
                ][index][0])
                .abs()
                < 1e-9,
            "native UT node/apse longitude at point {index}"
        );
    }
    let opposition = (nodes.descending_longitude - nodes.ascending_longitude).rem_euclid(360.0);
    assert!(
        (opposition - 180.0).abs() < 1e-9,
        "descending/ascending opposition"
    );
}

#[test]
fn moon_mean_nodes_apsides_match_the_native_ut_operation() {
    assert_native_lunar_nodes(NodesMethod::Mean, NODBIT_MEAN);
}

#[test]
fn moon_osculating_nodes_apsides_match_the_native_ut_operation() {
    assert_native_lunar_nodes(NodesMethod::Osculating, NODBIT_OSCU);
}

#[test]
fn offline_subject_carries_all_served_lunar_points() {
    let backend = backend();
    let data = BirthData {
        name: "LebMeanLunar".to_owned(),
        year: Some(1990),
        month: Some(6),
        day: Some(15),
        hour: Some(12),
        minute: Some(0),
        seconds: 0,
        city: Some("London".to_owned()),
        nation: Some("GB".to_owned()),
        lng: Some(-0.12),
        lat: Some(51.5),
        tz_str: Some("Europe/London".to_owned()),
        online: false,
        // The default 14-point selection carries only the true north
        // node of the lunar family: request the rest explicitly (the
        // pin's explicit-filter behavior).
        active_points: Some(vec![
            AstrologicalPoint::MeanNorthLunarNode,
            AstrologicalPoint::MeanLilith,
            AstrologicalPoint::TrueNorthLunarNode,
            AstrologicalPoint::TrueLilith,
            AstrologicalPoint::InterpolatedLilith,
        ]),
        ..BirthData::default()
    };
    let subject = create_subject(&backend, &data).expect("subject must build");
    // Subject points carry `abs_pos` (the discovery-only `longitude` mirror
    // stays unset on ordinary subject points, like every other backend).
    let node = subject
        .mean_north_lunar_node
        .expect("mean node must be served, not skipped");
    let lilith = subject
        .mean_lilith
        .expect("mean lilith must be served, not skipped");
    let node_lon = node.abs_pos;
    let lilith_lon = lilith.abs_pos;
    assert!((0.0..360.0).contains(&node_lon));
    assert!((0.0..360.0).contains(&lilith_lon));
    // Interpolated apsides are served too, so the subject carries them
    // instead of skipping.
    let interp = subject
        .interpolated_lilith
        .expect("interpolated lilith must be served, not skipped");
    let interp_lon = interp.abs_pos;
    assert!((0.0..360.0).contains(&interp_lon));
    // True points are served too, so the subject carries them instead
    // of skipping.
    let true_node = subject
        .true_north_lunar_node
        .expect("true node must be served, not skipped");
    let true_node_lon = true_node.abs_pos;
    assert!((0.0..360.0).contains(&true_node_lon));
    let true_lilith = subject
        .true_lilith
        .expect("true lilith must be served, not skipped");
    let true_lilith_lon = true_lilith.abs_pos;
    assert!((0.0..360.0).contains(&true_lilith_lon));
}
