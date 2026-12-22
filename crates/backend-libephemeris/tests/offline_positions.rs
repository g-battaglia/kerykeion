//! Offline positions and civil-time calculations from a bound image.
//!
//! Every test here runs against the bound LEB image through
//! [`LibEphemerisBackend`] — no synthetic provider, no analytical
//! fallback. Assertions are structural (finiteness, ranges, source
//! identity, explicit error taxonomy) plus one self-consistency
//! invariant (sidereal = tropical − ayanamsa).
//!
//! Data identity: an explicitly selected physical core image (the suite fails
//! loudly when no image is configured — a skipped suite would hide a
//! broken data path).

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::{
    DataIdentityService, EngineId, EphemerisSource, HouseRequest, HouseService, PolarStrategy,
    PositionRequest, PositionService, SiderealModeWithParams, SiderealService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::subjects::subject::{BirthData, create_subject};

/// Fixed UT Julian Day for the position/house suites (2023-02-25 00:00
/// UT, inside the sealed LEB coverage; an out-of-coverage refusal fails
/// the suite loudly instead of testing another date silently).
const JD: f64 = 2460000.5;

/// Rome, the house-suite observer.
const ROME_LAT: f64 = 41.9;
const ROME_LON: f64 = 12.5;

mod support;
pub use support::native_context;

fn backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_leb_file(native_context::core_file())
        .expect("This ephemeris test needs a bound LEB image (KERYKEION_LEB_FILE or ~/.libephemeris/leb/base_core.leb2)")
}

fn position_request(body: i32, point: AstrologicalPoint) -> PositionRequest {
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

fn house_request() -> HouseRequest {
    HouseRequest {
        julian_day: JD,
        latitude: ROME_LAT,
        longitude: ROME_LON,
        system: HouseSystem::Placidus,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        context: "offline_positions".to_owned(),
        polar_strategy: PolarStrategy::SubstituteSystem,
    }
}

fn assert_finite(label: &str, value: f64) {
    assert!(value.is_finite(), "{label}: non-finite value {value}");
}

#[test]
fn leb_identity_is_sealed_image() {
    let backend = backend();
    let identity = backend.data_identity();
    assert_eq!(identity.engine, EngineId::LibEphemeris);
    assert_eq!(identity.source, EphemerisSource::Leb);
    assert!(identity.source_is_requested);
    assert_eq!(identity.requested_source, EphemerisSource::Leb);
    let path = identity
        .data_path
        .expect("LEB identity carries its image label");
    assert!(
        path.ends_with(".leb") || path.ends_with(".leb2"),
        "unexpected LEB label {path}"
    );
}

#[test]
fn leb_tropical_positions_are_finite() {
    let backend = backend();
    // (body id, point): the served core of the default subject.
    let bodies = [
        (0, AstrologicalPoint::Sun),
        (1, AstrologicalPoint::Moon),
        (2, AstrologicalPoint::Mercury),
        (5, AstrologicalPoint::Jupiter),
        (8, AstrologicalPoint::Neptune),
    ];
    for (id, point) in bodies {
        let pos = backend
            .position(&position_request(id, point))
            .unwrap_or_else(|e| panic!("body {id} ({point}): {e}"));
        assert_finite(&format!("{point} longitude"), pos.longitude);
        assert_finite(&format!("{point} latitude"), pos.latitude);
        assert_finite(&format!("{point} declination"), pos.declination);
        assert!(
            (0.0..360.0).contains(&pos.longitude),
            "{point}: longitude {} outside [0, 360)",
            pos.longitude
        );
        assert!(
            pos.distance.is_finite() && pos.distance > 0.0,
            "{point}: non-positive distance {}",
            pos.distance
        );
        assert_eq!(pos.source, EphemerisSource::Leb);
        assert!(pos.source_is_requested);
    }
}

#[test]
fn leb_sidereal_positions_shift_by_ayanamsa() {
    let backend = backend();
    let ayanamsa = backend
        .ayanamsa(
            JD,
            SiderealModeWithParams {
                mode: SiderealMode::Lahiri,
                custom_t0: None,
                custom_ayan_t0: None,
            },
        )
        .expect("Lahiri ayanamsa");
    assert_finite("Lahiri ayanamsa", ayanamsa);
    assert!(
        (20.0..30.0).contains(&ayanamsa),
        "Lahiri ayanamsa {ayanamsa} outside the smoke band (structure check only)"
    );
    let mut tropical = position_request(0, AstrologicalPoint::Sun);
    let sun_trop = backend.position(&tropical).expect("tropical Sun").longitude;
    tropical.zodiac = ZodiacType::Sidereal;
    tropical.sidereal = Some(SiderealMode::Lahiri);
    let sun_sid = backend.position(&tropical).expect("sidereal Sun").longitude;
    // Self-consistency invariant (no external reference): sidereal =
    // tropical − ayanamsa, wrap-safe.
    let shift = (sun_trop - sun_sid).rem_euclid(360.0);
    let mut diff = (shift - ayanamsa).abs();
    if diff > 180.0 {
        diff = 360.0 - diff;
    }
    assert!(
        diff < 1e-9,
        "sidereal shift {shift} != ayanamsa {ayanamsa} (diff {diff})"
    );
}

#[test]
fn leb_fixed_epoch_positions_are_served() {
    let backend = backend();
    let tropical = backend
        .position(&position_request(0, AstrologicalPoint::Sun))
        .expect("tropical Sun")
        .longitude;
    for mode in [
        SiderealMode::J2000,
        SiderealMode::J1900,
        SiderealMode::B1950,
        SiderealMode::GalalignMardyks,
    ] {
        let mut request = position_request(0, AstrologicalPoint::Sun);
        request.zodiac = ZodiacType::Sidereal;
        request.sidereal = Some(mode);
        let pos = backend
            .position(&request)
            .unwrap_or_else(|e| panic!("fixed-epoch {mode:?} Sun: {e}"));
        assert_finite(&format!("{mode:?} Sun longitude"), pos.longitude);
        assert!(
            (0.0..360.0).contains(&pos.longitude),
            "{mode:?}: longitude {} outside [0, 360)",
            pos.longitude
        );
        assert!(
            pos.distance.is_finite() && pos.distance > 0.0,
            "{mode:?}: non-positive distance {}",
            pos.distance
        );
        assert_finite(&format!("{mode:?} Sun speed"), pos.longitude_speed);
        // A fixed-epoch frame is a real rotation of the tropical place,
        // never the tropical longitude echoed unchanged.
        let gap = (pos.longitude - tropical).rem_euclid(360.0);
        assert!(
            gap > 1e-6 && (360.0 - gap) > 1e-6,
            "{mode:?}: fixed-epoch Sun coincides with the tropical place"
        );
        assert_eq!(pos.source, EphemerisSource::Leb);
        assert!(pos.source_is_requested);
    }
}

#[test]
fn leb_heliocentric_and_topocentric_positions() {
    let backend = backend();
    let mut helio = position_request(4, AstrologicalPoint::Mars);
    helio.perspective = Perspective::Heliocentric;
    let pos = backend.position(&helio).expect("heliocentric Mars");
    assert_finite("helio Mars longitude", pos.longitude);

    let mut topo = position_request(0, AstrologicalPoint::Sun);
    topo.perspective = Perspective::Topocentric;
    topo.observer = Some((ROME_LON, ROME_LAT, 50.0));
    let pos = backend.position(&topo).expect("topocentric Sun");
    assert_finite("topo Sun longitude", pos.longitude);
}

#[test]
fn leb_unknown_body_is_unsupported() {
    let backend = backend();
    let err = backend
        .position(&position_request(999, AstrologicalPoint::Sun))
        .expect_err("body 999 must be refused");
    assert!(
        matches!(
            err,
            kerykeion_core::foundation::error::KerykeionError::UnsupportedCapability { .. }
        ),
        "body 999: wrong taxonomy {err:?}"
    );
}

#[test]
fn leb_out_of_range_is_explicit() {
    let backend = backend();
    let mut request = position_request(0, AstrologicalPoint::Sun);
    request.julian_day = 1_000_000.5;
    let err = backend
        .position(&request)
        .expect_err("far-past epoch must be refused, never zeros");
    assert!(
        matches!(
            err,
            kerykeion_core::foundation::error::KerykeionError::BackendFailure(_)
                | kerykeion_core::foundation::error::KerykeionError::UnsupportedCapability { .. }
        ),
        "out-of-range: wrong taxonomy {err:?}"
    );
}

#[test]
fn leb_planetocentric_is_served_not_substituted() {
    // Slice 381: tropical planetocentric places run through the sealed
    // `calc_pctr` entry over the bound image (Mars as seen from the
    // Sun serves finite here; the blocked-battery data drift decides
    // the bind leg). A substituted geocentric value would silently mix
    // frames, so only the requested center serves.
    let backend = backend();
    let mut request = position_request(4, AstrologicalPoint::Mars);
    request.planetocentric_center = Some(BodyId(0));
    let pos = backend
        .position(&request)
        .expect("tropical planetocentric Mars serves");
    assert_finite("pctr Mars longitude", pos.longitude);
    assert_finite("pctr Mars latitude", pos.latitude);
    assert_finite("pctr Mars declination", pos.declination);
    assert!(
        (0.0..360.0).contains(&pos.longitude),
        "pctr Mars longitude {} outside [0, 360)",
        pos.longitude
    );
    assert!(
        pos.distance.is_finite() && pos.distance > 0.0,
        "pctr Mars non-positive distance {}",
        pos.distance
    );
    assert_eq!(pos.source, EphemerisSource::Leb);
    assert!(pos.source_is_requested);
}

#[test]
fn leb_houses_placidus_ring() {
    let backend = backend();
    let ring = backend.houses(&house_request()).expect("Placidus ring");
    assert_eq!(ring.effective_system, HouseSystem::Placidus);
    assert!(ring.polar_fallback.is_none());
    for (i, cusp) in ring.cusps.iter().enumerate() {
        assert_finite(&format!("cusp {i}"), *cusp);
        assert!((0.0..360.0).contains(cusp), "cusp {i} = {cusp}");
    }
    assert_finite("ascendant", ring.ascendant);
    assert_finite("MC", ring.medium_coeli);
    assert_eq!(ring.source, EphemerisSource::Leb);
    assert!(ring.source_is_requested);
}

#[test]
fn leb_topocentric_houses_are_served() {
    // The pin serves topocentric houses without
    // error, so the adapter serves them too (served-source identity,
    // finite ring). Cusp-level topo-vs-geocentric adjudication against
    // the numerical comparison uses the producer cusp path, which carries
    // no observer-altitude correction (only the Sunshine Sun-declination
    // fetch follows the observer), locked data-free in the lib suite.
    let backend = backend();
    let mut request = house_request();
    request.perspective = Perspective::Topocentric;
    request.observer = Some((ROME_LON, ROME_LAT, 50.0));
    let ring = backend.houses(&request).expect("topocentric Placidus ring");
    assert_eq!(ring.effective_system, HouseSystem::Placidus);
    assert!(ring.polar_fallback.is_none());
    for (i, cusp) in ring.cusps.iter().enumerate() {
        assert_finite(&format!("topo cusp {i}"), *cusp);
        assert!((0.0..360.0).contains(cusp), "topo cusp {i} = {cusp}");
    }
    assert_finite("topo ascendant", ring.ascendant);
    assert_finite("topo MC", ring.medium_coeli);
    assert_eq!(ring.source, EphemerisSource::Leb);
    assert!(ring.source_is_requested);
}

#[test]
fn leb_obliquity_and_sidereal_time() {
    use kerykeion_core::backend::TimeAngleService;
    let backend = backend();
    let eps = backend.true_obliquity(JD).expect("obliquity");
    assert!(
        (22.0..25.0).contains(&eps),
        "obliquity {eps} outside the smoke band (structure check only)"
    );
    let gast = backend
        .greenwich_sidereal_time_hours(JD)
        .expect("sidereal time");
    assert!((0.0..24.0).contains(&gast), "GAST {gast} outside [0, 24)");
}

#[test]
fn leb_natal_subject_path() {
    let backend = backend();
    let data = BirthData {
        name: "LebNatal".to_owned(),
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
        perspective_type: Perspective::ApparentGeocentric,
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
    };
    let subject = create_subject(&backend, &data).expect("LEB natal subject");
    assert!(
        !subject.active_points.is_empty(),
        "LEB subject carries no active points"
    );
    for (label, present) in [
        ("Sun", subject.sun.is_some()),
        ("Moon", subject.moon.is_some()),
        ("Ascendant", subject.ascendant.is_some()),
        ("Medium_Coeli", subject.medium_coeli.is_some()),
    ] {
        assert!(
            present,
            "LEB subject misses {label} (actives {:?}); warnings: {:?}",
            subject.active_points, subject.ephemeris_warnings
        );
    }
    assert!(
        subject.first_house.abs_pos.is_finite(),
        "LEB subject first-house cusp non-finite"
    );
}

#[test]
fn leb_deferred_services_refuse_loudly() {
    // Event services now have real-data suites. The still-deferred
    // planetocentric path must refuse rather than change the requested centre.
    let backend = backend();
    let mut request = position_request(0, AstrologicalPoint::Sun);
    request.perspective = Perspective::Jupitercentric;
    assert!(matches!(
        backend.position(&request),
        Err(kerykeion_core::foundation::error::KerykeionError::UnsupportedCapability { .. })
    ));
}

#[test]
fn leb_sidereal_subject_path() {
    let backend = backend();
    let data = BirthData {
        name: "LebSidereal".to_owned(),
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
        zodiac_type: ZodiacType::Sidereal,
        sidereal_mode: Some(SiderealMode::Lahiri),
        houses_system: HouseSystem::Placidus,
        perspective_type: Perspective::ApparentGeocentric,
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
    };
    let subject = create_subject(&backend, &data).expect("LEB sidereal subject");
    let ayanamsa = subject
        .ayanamsa_value
        .expect("sidereal subject carries its ayanamsa");
    assert!((20.0..30.0).contains(&ayanamsa), "ayanamsa {ayanamsa}");
    assert!(subject.sun.is_some(), "sidereal Sun");
    assert!(
        subject.first_house.abs_pos.is_finite(),
        "sidereal first-house cusp"
    );
}

#[test]
fn leb_polar_fallback_is_error_driven() {
    let backend = backend();
    let mut request = house_request();
    request.latitude = 78.22;
    request.longitude = 15.63;
    let ring = backend.houses(&request).expect("polar ring");
    assert_eq!(ring.effective_system, HouseSystem::Porphyry);
    let fallback = ring.polar_fallback.expect("fallback record");
    assert_eq!(fallback.used_house_system_identifier, "O");
    assert_eq!(fallback.used_latitude, 78.22);
}
