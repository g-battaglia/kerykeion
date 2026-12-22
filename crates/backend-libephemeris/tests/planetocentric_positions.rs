//! Planetocentric positions from an offline LibEphemeris image.
//!
//! Every test here runs against the bound LEB image through
//! [`LibEphemerisBackend`] — no synthetic provider, no analytical
//! fallback. Assertions are structural (finiteness, ranges, source
//! identity, explicit error taxonomy).
//!
//! Data identity: the image resolved by
//! [`LibEphemerisBackend::with_default_leb_file`] (the suite fails
//! loudly when no image is configured — a skipped suite would hide a
//! broken data path).

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::{
    DataIdentityService, EngineId, EphemerisSource, EquatorialRequest, EquatorialService,
    PositionRequest, PositionService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::subjects::subject::{BirthData, create_subject};

/// Fixed UT Julian Day for the suites (2023-02-25 00:00 UT, inside the
/// sealed LEB coverage when the pinned data is installed).
const JD: f64 = 2460000.5;

fn backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_default_leb_file()
        .expect("This ephemeris test needs a bound LEB image (KERYKEION_LEB_FILE or ~/.libephemeris/leb/base_core.leb2)")
}

fn pctr_request(body: i32, point: AstrologicalPoint, center: i32) -> PositionRequest {
    PositionRequest {
        julian_day: JD,
        body: BodyId(body),
        point,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::Selenocentric,
        observer: None,
        planetocentric_center: Some(BodyId(center)),
    }
}

fn pctr_sidereal_request(body: i32, point: AstrologicalPoint, center: i32) -> PositionRequest {
    PositionRequest {
        julian_day: JD,
        body: BodyId(body),
        point,
        zodiac: ZodiacType::Sidereal,
        sidereal: Some(SiderealMode::Lahiri),
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::Selenocentric,
        observer: None,
        planetocentric_center: Some(BodyId(center)),
    }
}

fn natal_data(perspective: Perspective) -> BirthData {
    BirthData {
        name: "LebPctr".to_owned(),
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
        geonames_username: None,
        cache_expire_after_days: None,
        suppress_geonames_warning: false,
        zodiac_type: ZodiacType::Tropical,
        sidereal_mode: None,
        houses_system: HouseSystem::Placidus,
        perspective_type: perspective,
        is_dst: None,
        lmt_offset_seconds: None,
        altitude: None,
        active_points: None,
        calculate_lunar_phase: true,
        calculate_dignities: false,
        calculate_nakshatra: false,
        calculate_gauquelin: false,
        calculate_local_space: false,
        calculate_nutation: false,
        nakshatra_ayanamsa: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        active_fixed_stars: None,
    }
}

#[test]
fn leb_selenocentric_subject_serves_without_substitution() {
    let backend = backend();
    // Earth is outside the 14-point default selection (like the pin), so
    // request it explicitly; the Moon stays skipped as the center body and
    // the geocentric-only node is dropped with a warning, like the pin.
    let mut data = natal_data(Perspective::Selenocentric);
    data.active_points = Some(vec![
        AstrologicalPoint::Sun,
        AstrologicalPoint::Moon,
        AstrologicalPoint::Earth,
        AstrologicalPoint::Mars,
        AstrologicalPoint::MeanNorthLunarNode,
        AstrologicalPoint::MeanLilith,
    ]);
    let subject = create_subject(&backend, &data).expect("LEB selenocentric subject");
    // The center body has no position as seen from itself (pin guard).
    assert!(
        subject.moon.is_none(),
        "selenocentric subject must skip the Moon"
    );
    // Luminaries/planets serve through the sealed entry, never zeros.
    let sun = subject.sun.as_ref().expect("selenocentric Sun");
    assert!(
        sun.abs_pos.is_finite() && (0.0..360.0).contains(&sun.abs_pos),
        "selenocentric Sun longitude {}",
        sun.abs_pos
    );
    let earth = subject.earth.as_ref().expect("selenocentric Earth");
    assert!(earth.abs_pos.is_finite(), "selenocentric Earth non-finite");
    // Geocentric-only bodies are dropped at filter time, never phantoms.
    assert!(
        subject.mean_north_lunar_node.is_none(),
        "nodes must not serve planetocentrically"
    );
    assert!(
        subject.mean_lilith.is_none(),
        "apogees must not serve planetocentrically"
    );
    // Houses still read the geocentric ring, like the pinned session.
    assert!(
        subject.first_house.abs_pos.is_finite(),
        "selenocentric first-house cusp non-finite"
    );
    assert_eq!(backend.data_identity().engine, EngineId::LibEphemeris);
}

#[test]
fn leb_marscentric_subject_skips_its_center() {
    let backend = backend();
    let subject = create_subject(&backend, &natal_data(Perspective::Marscentric))
        .expect("LEB marscentric subject");
    assert!(subject.mars.is_none(), "marscentric subject must skip Mars");
    assert!(
        subject.sun.is_some(),
        "marscentric subject misses the Sun: {:?}",
        subject.ephemeris_warnings
    );
    assert!(
        subject.moon.is_some(),
        "marscentric subject misses the Moon: {:?}",
        subject.ephemeris_warnings
    );
}

#[test]
fn leb_planetocentric_equatorial_read_is_finite() {
    let backend = backend();
    let request = EquatorialRequest {
        julian_day: JD,
        body: BodyId(4),
        point: AstrologicalPoint::Mars,
        perspective: Perspective::Selenocentric,
        observer: None,
        planetocentric_center: Some(BodyId(1)),
    };
    let equ = backend
        .equatorial(&request)
        .expect("planetocentric equatorial Mars serves");
    assert!(
        equ.right_ascension.is_finite(),
        "non-finite right ascension"
    );
    assert!(equ.declination.is_finite(), "non-finite declination");
    assert!(
        (0.0..360.0).contains(&equ.right_ascension),
        "right ascension {} outside [0, 360)",
        equ.right_ascension
    );
}

#[test]
fn leb_non_planet_endpoints_warn_and_skip() {
    let backend = backend();
    // Lunar nodes, apogees and asteroids are not `calc_pctr` endpoints:
    // the entry refuses with UnknownBody (warn-and-skip), never zeros.
    for (body, point) in [
        (10, AstrologicalPoint::MeanNorthLunarNode),
        (13, AstrologicalPoint::TrueLilith),
        (10433, AstrologicalPoint::Chiron),
    ] {
        let err = backend
            .position(&pctr_request(body, point, 0))
            .expect_err("non-planet endpoint must refuse");
        assert!(
            matches!(
                err,
                kerykeion_core::foundation::error::KerykeionError::UnsupportedCapability { .. }
            ),
            "body {body}: wrong taxonomy {err:?}"
        );
    }
}

#[test]
fn leb_sidereal_planetocentric_serves_lahiri() {
    let backend = backend();
    // Base-correction sidereal goes through the sealed ayanamsha feed,
    // like the pin (which passes its sidereal iflag into `calc_pctr`):
    // the Lahiri longitude trails the tropical one by the ayanamsha,
    // while the declination stays the tropical read, like the pin.
    let tropical = backend
        .position(&pctr_request(4, AstrologicalPoint::Mars, 0))
        .expect("tropical planetocentric Mars serves");
    let sidereal = backend
        .position(&pctr_sidereal_request(4, AstrologicalPoint::Mars, 0))
        .expect("sidereal planetocentric Mars serves");
    assert_eq!(sidereal.source, EphemerisSource::Leb);
    assert!(sidereal.source_is_requested);
    let offset = (tropical.longitude - sidereal.longitude).rem_euclid(360.0);
    assert!(
        (20.0..30.0).contains(&offset),
        "Lahiri offset {offset} outside the ayanamsha band"
    );
    assert_eq!(
        sidereal.declination, tropical.declination,
        "declination must stay the tropical read"
    );
}

#[test]
fn leb_fixed_epoch_planetocentric_serves_feed_offset() {
    let backend = backend();
    // Fixed-epoch planetocentric output is the sealed feed-offset
    // subtraction (the release `calc_pctr` entry carries no fixed-epoch
    // rotation branch, unlike `calc`/`calc_ut`): at this JD the J2000
    // feed sits near +0.32° (precession since t0, probed data-free
    // against the pin), so the offset band is tight and far below the
    // ~24° Lahiri band, while the declination stays the tropical read,
    // like the pin.
    let tropical = backend
        .position(&pctr_request(4, AstrologicalPoint::Mars, 0))
        .expect("tropical planetocentric Mars serves");
    let mut request = pctr_sidereal_request(4, AstrologicalPoint::Mars, 0);
    request.sidereal = Some(SiderealMode::J2000);
    let sidereal = backend
        .position(&request)
        .expect("fixed-epoch planetocentric Mars serves");
    assert_eq!(sidereal.source, EphemerisSource::Leb);
    assert!(sidereal.source_is_requested);
    let offset = (tropical.longitude - sidereal.longitude).rem_euclid(360.0);
    assert!(
        (0.0..2.0).contains(&offset),
        "J2000 offset {offset} outside the fixed-epoch band"
    );
    assert_eq!(
        sidereal.declination, tropical.declination,
        "declination must stay the tropical read"
    );
}

#[test]
fn leb_sidereal_selenocentric_subject_serves() {
    let backend = backend();
    // Consumer path: a sidereal planetocentric subject builds through
    // the sealed feed, skipping only its center like the tropical one.
    let mut data = natal_data(Perspective::Selenocentric);
    data.zodiac_type = ZodiacType::Sidereal;
    data.sidereal_mode = Some(SiderealMode::Lahiri);
    let subject = create_subject(&backend, &data).expect("LEB sidereal selenocentric subject");
    assert!(
        subject.moon.is_none(),
        "selenocentric subject must skip the Moon"
    );
    let sun = subject.sun.as_ref().expect("selenocentric Sun");
    assert!(
        sun.abs_pos.is_finite() && (0.0..360.0).contains(&sun.abs_pos),
        "sidereal selenocentric Sun longitude {}",
        sun.abs_pos
    );
}

#[test]
fn leb_fixed_epoch_selenocentric_subject_serves() {
    let backend = backend();
    // Consumer path: a fixed-epoch planetocentric subject builds through
    // the sealed feed-offset leg, skipping only its center like the
    // tropical and base-correction ones (fixed-epoch houses run through
    // the producer's fixed-epoch cusp arm, needing no catalog).
    let mut data = natal_data(Perspective::Selenocentric);
    data.zodiac_type = ZodiacType::Sidereal;
    data.sidereal_mode = Some(SiderealMode::J2000);
    let subject = create_subject(&backend, &data).expect("LEB fixed-epoch selenocentric subject");
    assert!(
        subject.moon.is_none(),
        "selenocentric subject must skip the Moon"
    );
    let sun = subject.sun.as_ref().expect("selenocentric Sun");
    assert!(
        sun.abs_pos.is_finite() && (0.0..360.0).contains(&sun.abs_pos),
        "fixed-epoch selenocentric Sun longitude {}",
        sun.abs_pos
    );
}

/// Only a target miss after calculation starts changes category for subject consumers.
#[test]
fn attempted_targets_do_not_change_the_direct_position_contract() {
    use kerykeion_core::foundation::error::KerykeionError;

    let backend = backend();
    let target = pctr_request(10433, AstrologicalPoint::Chiron, 1);
    assert!(matches!(
        backend.position(&target),
        Err(KerykeionError::UnsupportedCapability { .. })
    ));
    assert!(matches!(
        backend.subject_position(&target),
        Err(KerykeionError::BackendFailure(_))
    ));
    let mut missing_center = pctr_request(0, AstrologicalPoint::Sun, 1);
    missing_center.planetocentric_center = None;
    for request in [
        missing_center,
        pctr_request(0, AstrologicalPoint::Sun, 10433),
        pctr_request(10, AstrologicalPoint::MeanNorthLunarNode, 1),
        pctr_request(13, AstrologicalPoint::TrueLilith, 1),
    ] {
        assert!(matches!(
            backend.subject_position(&request),
            Err(KerykeionError::UnsupportedCapability { .. })
        ));
    }
}

/// Sect must neither label the planetocentric Sun nor erase an enclosing trace.
#[test]
fn planetary_subjects_isolate_sect_and_preserve_warning_reasons() {
    let backend = backend();
    let outer = backend.start_tracing();
    let mut position = pctr_request(0, AstrologicalPoint::Sun, 1);
    position.perspective = Perspective::ApparentGeocentric;
    position.planetocentric_center = None;
    backend.position(&position).unwrap();
    let prior = backend.trace_snapshot();
    assert_eq!(prior.get(&0).map(String::as_str), Some("LEB"));
    for perspective in [
        Perspective::Selenocentric,
        Perspective::Mercurycentric,
        Perspective::Venuscentric,
        Perspective::Marscentric,
        Perspective::Jupitercentric,
        Perspective::Saturncentric,
    ] {
        let mut birth = natal_data(perspective);
        birth.active_points = Some(vec![
            AstrologicalPoint::Sun,
            AstrologicalPoint::Chiron,
            AstrologicalPoint::Ceres,
            AstrologicalPoint::Eris,
            AstrologicalPoint::WhiteMoon,
        ]);
        let chart = create_subject(&backend, &birth).unwrap();
        let sun = chart.sun.as_ref().unwrap();
        assert!(sun.source.is_none() && sun.precision_class.is_none());
        assert_eq!(backend.trace_snapshot(), prior);
        for name in ["Chiron", "Ceres", "Eris", "White_Moon"] {
            let reasons: Vec<_> = chart
                .ephemeris_warnings
                .iter()
                .filter(|warning| warning.point_name == name)
                .map(|warning| warning.code.as_str())
                .collect();
            let mut expected = vec!["ephemeris_calculation_failed"];
            if name == "White_Moon" {
                expected.push("unsupported_by_backend");
            }
            assert_eq!(reasons, expected, "{perspective:?} {name}");
        }
        birth.active_points = Some(Vec::new());
        assert!(create_subject(&backend, &birth).is_err());
        assert_eq!(backend.trace_snapshot(), prior);
    }
    assert!(backend.reset_tracing(outer));
    assert!(backend.trace_snapshot().is_empty());
}

#[test]
fn leb_planetocentric_source_is_the_bound_image() {
    let backend = backend();
    let pos = backend
        .position(&pctr_request(5, AstrologicalPoint::Jupiter, 0))
        .expect("planetocentric Jupiter serves");
    assert_eq!(pos.source, EphemerisSource::Leb);
    assert!(pos.source_is_requested);
}
