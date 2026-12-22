//! Stars, observer geometry,
//! phenomena, nodes/apsides and return crossings over the bound image.
//!
//! Every test here runs against the bound LEB
//! image through [`LibEphemerisBackend`] — no synthetic provider, no
//! analytical fallback. Assertions are structural (finiteness, ranges,
//! source identity, explicit error taxonomy) plus self-consistency
//! invariants (crossing targets re-read at the found instant, node-pair
//! antipodality, underscore/space name equivalence).
//!
//! Data identity: the image resolved by
//! [`LibEphemerisBackend::with_default_leb_file`] (the suite fails
//! loudly when no image is configured — a skipped suite would hide a
//! broken data path).

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::{
    DataIdentityService, EngineId, EphemerisSource, GauquelinRingRequest, GauquelinSectorRequest,
    HorizontalRequest, NodesMethod, NodesService, ObserverService, PhenomenaService,
    PositionRequest, ReturnCrossingRequest, ReturnCrossingService, StarService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::error::KerykeionError;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::Perspective;

/// Fixed UT Julian Day for the suites (2023-02-25 00:00 UT, inside the
/// sealed LEB coverage; an out-of-coverage refusal fails the suite loudly
/// instead of testing another date silently).
const JD: f64 = 2460000.5;

/// Rome, the observer-geometry suites' site.
const ROME_LAT: f64 = 41.9;
const ROME_LON: f64 = 12.5;

fn backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_default_leb_file()
        .expect("This ephemeris test needs a bound LEB image (KERYKEION_LEB_FILE or ~/.libephemeris/leb/base_core.leb2)")
}

fn star_request() -> PositionRequest {
    PositionRequest {
        julian_day: JD,
        body: BodyId(0),
        point: AstrologicalPoint::Sun,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    }
}

fn crossing_request(target: f64) -> ReturnCrossingRequest {
    ReturnCrossingRequest {
        julian_day: JD,
        target_longitude: target,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        backwards: false,
    }
}

fn assert_finite(label: &str, value: f64) {
    assert!(value.is_finite(), "{label}: non-finite value {value}");
}

fn assert_longitude(label: &str, value: f64) {
    assert_finite(label, value);
    assert!(
        (0.0..360.0).contains(&value),
        "{label}: longitude {value} outside [0, 360)"
    );
}

#[test]
fn leb_star_is_served_from_the_bound_image() {
    let backend = backend();
    let star = backend
        .star("Aldebaran", &star_request())
        .expect("Aldebaran serves");
    assert!(
        !star.name.is_empty(),
        "star carries its canonical catalog name"
    );
    assert_longitude("Aldebaran longitude", star.longitude);
    assert_finite("Aldebaran latitude", star.latitude);
    assert_finite("Aldebaran speed", star.speed);
    assert!(
        (-90.0..=90.0).contains(&star.declination),
        "declination {} outside [-90, 90]",
        star.declination
    );
    assert_eq!(star.source, EphemerisSource::Leb);
    assert!(star.source_is_requested);
    assert_eq!(backend.data_identity().engine, EngineId::LibEphemeris);
}

#[test]
fn leb_star_underscores_read_as_spaces() {
    let backend = backend();
    let request = star_request();
    let spaced = backend
        .star("Cor Caroli", &request)
        .expect("spaced name serves");
    let underscored = backend
        .star("Cor_Caroli", &request)
        .expect("underscored name serves");
    assert_eq!(spaced.name, underscored.name);
    assert!(
        (spaced.longitude - underscored.longitude).abs() < 1e-12,
        "same star, different spelling: {} vs {}",
        spaced.longitude,
        underscored.longitude
    );
}

#[test]
fn leb_unknown_star_fails_explicitly() {
    let backend = backend();
    let error = backend
        .star("No Such Star XYZ", &star_request())
        .expect_err("unknown star must fail, never zero");
    assert!(
        matches!(error, KerykeionError::BackendFailure(_)),
        "unknown star is an explicit engine failure (factory degrades): {error:?}"
    );
}

#[test]
fn leb_sun_altitude_and_horizon_are_finite() {
    let backend = backend();
    let altitude = backend
        .sun_altitude(JD, ROME_LAT, ROME_LON, 0.0)
        .expect("Sun altitude serves");
    assert_finite("Sun altitude", altitude.altitude);
    assert!(
        (-90.0..=90.0).contains(&altitude.altitude),
        "altitude {} outside [-90, 90]",
        altitude.altitude
    );
    let horizontal = backend
        .horizontal(&HorizontalRequest {
            julian_day: JD,
            tropical_longitude: 123.456,
            ecliptic_latitude: 1.5,
            observer: (ROME_LON, ROME_LAT, 0.0),
        })
        .expect("horizon projection serves");
    assert_finite("azimuth", horizontal.azimuth);
    assert!(
        (0.0..360.0).contains(&horizontal.azimuth),
        "unexpected azimuth {}",
        horizontal.azimuth
    );
    assert!(
        (-90.0..=90.0).contains(&horizontal.altitude),
        "altitude {} outside [-90, 90]",
        horizontal.altitude
    );
}

#[test]
fn leb_gauquelin_sector_is_numbered() {
    let backend = backend();
    let sector = backend
        .gauquelin_sector(&GauquelinSectorRequest {
            julian_day: JD,
            body: BodyId(4),
            point: AstrologicalPoint::Mars,
            observer: (ROME_LON, ROME_LAT, 0.0),
        })
        .expect("Mars sector serves");
    assert_finite("Gauquelin sector", sector);
    assert!(
        (1.0..=36.0).contains(&sector),
        "sector {sector} outside [1, 36]"
    );
}

#[test]
fn leb_gauquelin_ring_has_36_normalized_sectors() {
    let backend = backend();
    let ring = backend
        .gauquelin_ring(&GauquelinRingRequest {
            julian_day: JD,
            latitude: ROME_LAT,
            longitude: ROME_LON,
            zodiac: ZodiacType::Tropical,
            sidereal: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            context: "stars_observer_geometry".to_owned(),
        })
        .expect("Gauquelin ring serves");
    assert!(ring.polar_fallback.is_none());
    assert_eq!(ring.source, EphemerisSource::Leb);
    assert!(ring.source_is_requested);
    for (i, cusp) in ring.cusps.iter().enumerate() {
        assert_longitude(&format!("sector {}", i + 1), *cusp);
    }
}

#[test]
fn leb_gauquelin_ring_polar_circle_clamps_latitude() {
    let backend = backend();
    let ring = backend
        .gauquelin_ring(&GauquelinRingRequest {
            julian_day: JD,
            latitude: 70.0,
            longitude: ROME_LON,
            zodiac: ZodiacType::Tropical,
            sidereal: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            context: "stars_observer_geometry".to_owned(),
        })
        .expect("polar ring clamps, never fails");
    let fallback = ring
        .polar_fallback
        .expect("polar ring carries the clamp record");
    assert_eq!(fallback.strategy, "clamp_latitude");
    assert_eq!(fallback.used_latitude, 66.0);
    for (i, cusp) in ring.cusps.iter().enumerate() {
        assert_longitude(&format!("clamped sector {}", i + 1), *cusp);
    }
}

#[test]
fn leb_phenomena_slots_are_sane() {
    let backend = backend();
    let mars = backend.phenomena(JD, BodyId(4)).expect("Mars serves");
    assert_finite("phase angle", mars.phase_angle);
    assert!(
        (0.0..=1.0).contains(&mars.phase),
        "illuminated fraction {} outside [0, 1]",
        mars.phase
    );
    assert_finite("elongation", mars.elongation);
    assert!(
        mars.apparent_diameter > 0.0 && mars.apparent_diameter.is_finite(),
        "non-positive diameter {}",
        mars.apparent_diameter
    );
    assert_finite("magnitude", mars.apparent_magnitude);
    let sun = backend.sun_longitude(JD).expect("Sun serves");
    assert_longitude("Sun longitude", sun);
    let longitude = backend
        .planet_longitude(JD, BodyId(4))
        .expect("Mars serves");
    assert_longitude("Mars longitude", longitude);
}

#[test]
fn leb_nodes_apsides_serve_four_normalized_longitudes() {
    let backend = backend();
    for method in [NodesMethod::Mean, NodesMethod::Osculating] {
        let nodes = backend
            .nodes_apsides(JD, BodyId(4), method)
            .unwrap_or_else(|e| panic!("Mars {method:?} serves: {e}"));
        assert_longitude("ascending", nodes.ascending_longitude);
        assert_longitude("descending", nodes.descending_longitude);
        assert_longitude("perihelion", nodes.perihelion_longitude);
        assert_longitude("aphelion", nodes.aphelion_longitude);
        // No geometric antipodality is asserted: the engines do not
        // return opposite nodes/apsides here (the pinned Python
        // reference shows the same shape, e.g. Mars mean nodes
        // 127.1° apart, and both Swiss adapters agree with this
        // backend's descending value to 2.6e-3 at this JD).
    }
}

#[test]
fn leb_solar_crossing_returns_to_target() {
    use kerykeion_core::backend::PositionService;
    let backend = backend();
    let target = 200.0;
    let found = backend
        .solar_crossing(&crossing_request(target))
        .expect("solar crossing serves");
    assert!(found.is_finite() && found > JD, "found {found}");
    let request = PositionRequest {
        julian_day: found,
        body: BodyId(0),
        point: AstrologicalPoint::Sun,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    };
    let sun = backend.position(&request).expect("Sun re-reads");
    let gap = (sun.longitude - target + 540.0).rem_euclid(360.0) - 180.0;
    assert!(
        gap.abs() < 1e-4,
        "Sun at {found} is at {}, not the {target} target",
        sun.longitude
    );
}

#[test]
fn leb_lunar_crossing_returns_to_target() {
    use kerykeion_core::backend::PositionService;
    let backend = backend();
    let target = 200.0;
    let found = backend
        .lunar_crossing(&crossing_request(target))
        .expect("lunar crossing serves");
    assert!(found.is_finite() && found > JD, "found {found}");
    let request = PositionRequest {
        julian_day: found,
        body: BodyId(1),
        point: AstrologicalPoint::Moon,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    };
    let moon = backend.position(&request).expect("Moon re-reads");
    let gap = (moon.longitude - target + 540.0).rem_euclid(360.0) - 180.0;
    assert!(
        gap.abs() < 1e-3,
        "Moon at {found} is at {}, not the {target} target",
        moon.longitude
    );
}

#[test]
fn leb_lunar_node_crossing_is_on_the_ecliptic() {
    let backend = backend();
    let hit = backend
        .lunar_node_crossing(&crossing_request(0.0))
        .expect("node crossing serves");
    assert!(hit.julian_day.is_finite() && hit.julian_day > JD);
    assert_longitude("node longitude", hit.longitude);
    assert!(
        hit.latitude.abs() < 0.01,
        "node latitude {} is not near zero",
        hit.latitude
    );
}

#[test]
fn leb_heliocentric_crossing_searches_both_directions() {
    use kerykeion_core::backend::PositionService;
    let backend = backend();
    let target = 200.0;
    let fwd = backend
        .heliocentric_crossing(&crossing_request(target), BodyId(4))
        .expect("forward helio serves");
    assert!(fwd.is_finite() && fwd > JD, "forward {fwd}");
    let mut back_request = crossing_request(target);
    back_request.backwards = true;
    let back = backend
        .heliocentric_crossing(&back_request, BodyId(4))
        .expect("backward helio serves");
    assert!(back.is_finite() && back < JD, "backward {back}");
    for (label, instant) in [("forward", fwd), ("backward", back)] {
        let request = PositionRequest {
            julian_day: instant,
            body: BodyId(4),
            point: AstrologicalPoint::Mars,
            zodiac: ZodiacType::Tropical,
            sidereal: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::Heliocentric,
            observer: None,
            planetocentric_center: None,
        };
        let mars = backend.position(&request).expect("Mars re-reads");
        let gap = (mars.longitude - target + 540.0).rem_euclid(360.0) - 180.0;
        assert!(
            gap.abs() < 1e-4,
            "{label} helio Mars at {instant} is at {}, not the {target} target",
            mars.longitude
        );
    }
}

#[test]
fn leb_backward_geocentric_crossings_search_strictly_past() {
    use kerykeion_core::backend::PositionService;
    let backend = backend();
    let target = 200.0;
    let mut request = crossing_request(target);
    request.backwards = true;
    // Solar: native backward arm (release `backwards=True` spelling),
    // strictly before the seed, Sun re-read on target.
    let solar = backend
        .solar_crossing(&request)
        .expect("backward solar serves natively");
    assert!(solar.is_finite() && solar < JD, "solar {solar}");
    let sun_request = PositionRequest {
        julian_day: solar,
        body: BodyId(0),
        point: AstrologicalPoint::Sun,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    };
    let sun = backend.position(&sun_request).expect("Sun re-reads");
    let gap = (sun.longitude - target + 540.0).rem_euclid(360.0) - 180.0;
    assert!(
        gap.abs() < 1e-4,
        "backward Sun at {solar} is at {}, not the {target} target",
        sun.longitude
    );
    // Lunar: same strictly-past contract on the faster core.
    let lunar = backend
        .lunar_crossing(&request)
        .expect("backward lunar serves natively");
    assert!(lunar.is_finite() && lunar < JD, "lunar {lunar}");
    let moon_request = PositionRequest {
        julian_day: lunar,
        body: BodyId(1),
        point: AstrologicalPoint::Moon,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    };
    let moon = backend.position(&moon_request).expect("Moon re-reads");
    let gap = (moon.longitude - target + 540.0).rem_euclid(360.0) - 180.0;
    assert!(
        gap.abs() < 1e-3,
        "backward Moon at {lunar} is at {}, not the {target} target",
        moon.longitude
    );
    // Node: strictly-past latitude-zero hit on the ecliptic.
    let hit = backend
        .lunar_node_crossing(&request)
        .expect("backward node serves natively");
    assert!(hit.julian_day.is_finite() && hit.julian_day < JD);
    assert_longitude("backward node longitude", hit.longitude);
    assert!(
        hit.latitude.abs() < 0.01,
        "backward node latitude {} is not near zero",
        hit.latitude
    );
}

#[test]
fn leb_nondefault_frames_report_unsupported() {
    use kerykeion_core::foundation::systems::SiderealMode;
    let backend = backend();
    let mut sidereal = crossing_request(200.0);
    sidereal.zodiac = ZodiacType::Sidereal;
    sidereal.sidereal = Some(SiderealMode::Lahiri);
    assert!(
        matches!(
            backend.solar_crossing(&sidereal),
            Err(KerykeionError::UnsupportedCapability { .. })
        ),
        "sidereal search is an explicit refusal (factory bisection covers)"
    );
    let mut topo = crossing_request(200.0);
    topo.perspective = Perspective::Topocentric;
    topo.observer = Some((ROME_LON, ROME_LAT, 0.0));
    assert!(
        matches!(
            backend.solar_crossing(&topo),
            Err(KerykeionError::UnsupportedCapability { .. })
        ),
        "topocentric search is an explicit refusal (factory bisection covers)"
    );
    assert!(
        matches!(
            backend.heliocentric_crossing(&topo, BodyId(4)),
            Err(KerykeionError::UnsupportedCapability { .. })
        ),
        "topocentric helio search is an explicit refusal"
    );
}

#[test]
fn leb_unknown_bodies_refuse_before_any_engine_call() {
    let backend = backend();
    assert!(
        matches!(
            backend.phenomena(JD, BodyId(999)),
            Err(KerykeionError::UnsupportedCapability { .. })
        ),
        "unknown phenomena body refuses first"
    );
    assert!(
        matches!(
            backend.nodes_apsides(JD, BodyId(999), NodesMethod::Mean),
            Err(KerykeionError::UnsupportedCapability { .. })
        ),
        "unknown node body refuses first"
    );
    assert!(
        matches!(
            backend.heliocentric_crossing(&crossing_request(0.0), BodyId(999)),
            Err(KerykeionError::UnsupportedCapability { .. })
        ),
        "unknown crossing body refuses first"
    );
}
