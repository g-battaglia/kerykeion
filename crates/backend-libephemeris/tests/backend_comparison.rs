//! LibEphemeris serving checks over the shared backend comparison inputs.
use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::diagnostics::DiagnosticsService;
use kerykeion_core::backend::{
    DataIdentityService, EclipseSearchService, EngineId, EphemerisSource, EquatorialRequest,
    EquatorialService, HeliacalAtmosphere, HeliacalEventKind, HeliacalObserver, HeliacalService,
    HeliacalViewer, HouseRequest, HouseService, LocalEclipseService, OccultationService,
    PolarStrategy, PositionRequest, PositionService, RiseSetService, SiderealModeWithParams,
    SiderealService, TimeAngleService, TwilightKind, TwilightService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};

const MANIFEST: &str =
    include_str!("../../../validation/references/backend-comparison-inputs.json");

mod support;
pub use support::native_context;
const SIDEREAL_IDENTITY_DEG: f64 = 1e-9;
fn manifest() -> serde_json::Value {
    serde_json::from_str(MANIFEST).expect("mig03 manifest parses")
}

fn instants(root: &serde_json::Value) -> Vec<f64> {
    root["instants_jd"]
        .as_array()
        .expect("instants_jd array")
        .iter()
        .map(|v| v.as_f64().expect("jd number"))
        .collect()
}

fn bodies(root: &serde_json::Value) -> Vec<i32> {
    root["bodies"]
        .as_array()
        .expect("bodies array")
        .iter()
        .map(|v| v.as_i64().expect("body id") as i32)
        .collect()
}

fn point_for(raw: i32) -> AstrologicalPoint {
    match raw {
        0 => AstrologicalPoint::Sun,
        1 => AstrologicalPoint::Moon,
        2 => AstrologicalPoint::Mercury,
        3 => AstrologicalPoint::Venus,
        4 => AstrologicalPoint::Mars,
        5 => AstrologicalPoint::Jupiter,
        6 => AstrologicalPoint::Saturn,
        7 => AstrologicalPoint::Uranus,
        8 => AstrologicalPoint::Neptune,
        9 => AstrologicalPoint::Pluto,
        10 => AstrologicalPoint::MeanNorthLunarNode,
        11 => AstrologicalPoint::TrueNorthLunarNode,
        12 => AstrologicalPoint::MeanLilith,
        13 => AstrologicalPoint::TrueLilith,
        14 => AstrologicalPoint::Earth,
        40 => AstrologicalPoint::Cupido,
        47 => AstrologicalPoint::Poseidon,
        _ => panic!("manifest body {raw} has no point mapping"),
    }
}

fn house_system(name: &str) -> HouseSystem {
    match name {
        "Placidus" => HouseSystem::Placidus,
        "Koch" => HouseSystem::Koch,
        "WholeSign" => HouseSystem::WholeSign,
        _ => panic!("manifest house system {name} has no mapping"),
    }
}

fn leb() -> LibEphemerisBackend {
    LibEphemerisBackend::with_leb_file(native_context::core_file())
        .expect("This ephemeris test needs a bound LEB image")
}

fn position_request(jd: f64, raw: i32) -> PositionRequest {
    PositionRequest {
        julian_day: jd,
        body: BodyId(raw),
        point: point_for(raw),
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    }
}

/// Shortest signed longitude difference, degrees in (−180, 180].
fn ang_diff(a: f64, b: f64) -> f64 {
    (a - b + 540.0).rem_euclid(360.0) - 180.0
}

#[test]
fn manifest_provenance_names_the_pin() {
    let root = manifest();
    let prov = &root["provenance"];
    assert_eq!(
        prov["commit"].as_str().expect("commit string"),
        "f7608a1dee404afc16a440e4bf565eeeec46bcbd"
    );
    assert!(
        prov["note"]
            .as_str()
            .expect("note string")
            .contains("No reference vectors")
    );
    assert!(!root["instants_jd"].as_array().expect("instants").is_empty());
    assert!(!root["bodies"].as_array().expect("bodies").is_empty());
    assert!(!root["house_cases"].as_array().expect("houses").is_empty());
}

#[test]
fn leb_identity_is_the_bound_image() {
    let backend = leb();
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
    let diag = backend.diagnostics();
    assert_eq!(diag.engine, EngineId::LibEphemeris);
    assert_eq!(diag.identity.source, EphemerisSource::Leb);
    assert_eq!(diag.identity.requested_source, EphemerisSource::Leb);
}

#[test]
fn manifest_positions_close_r1_universe() {
    let root = manifest();
    let leb = leb();
    // Nodes, apsides, Earth and Uranian bodies must serve or explicitly refuse.
    for jd in instants(&root) {
        for raw in bodies(&root) {
            let tag = format!("body {raw} jd {jd}");
            let outcome = leb.position(&position_request(jd, raw));
            // Uranian hypotheticals (40/47) are not in the default bound
            // image: the sealed stack reports the producer `UnknownBody`
            // refusal, mapped to an explicit `UnsupportedCapability`
            // (producer-side affected-case gap — the exotics/Uranians
            // tier files exist on disk but are not part of the default
            // production binding; no silent zeros, no substitution).
            // Every other manifest body must serve.
            let pos = match (raw, outcome) {
                (
                    40 | 47,
                    Err(kerykeion_core::KerykeionError::UnsupportedCapability {
                        operation,
                        reason,
                    }),
                ) => {
                    assert_eq!(operation, "position", "{tag} refusal operation");
                    assert!(
                        reason.contains(&format!("UnknownBody {{ body_id: {raw} }}")),
                        "{tag} producer UnknownBody refusal, got {reason}"
                    );
                    continue;
                }
                (_, Ok(pos)) => pos,
                (_, Err(err)) => panic!("{tag}: unexpected LEB refusal {err:?}"),
            };
            assert!(pos.longitude.is_finite(), "{tag} finite longitude");
            assert!(pos.latitude.is_finite(), "{tag} finite latitude");
            assert!(pos.declination.is_finite(), "{tag} finite declination");
            assert!(
                (-90.0..=90.0).contains(&pos.latitude),
                "{tag} latitude range"
            );
            assert!(
                (-90.0..=90.0).contains(&pos.declination),
                "{tag} declination range"
            );
            assert!(
                (0.0..360.0).contains(&pos.longitude),
                "{tag} longitude {} outside [0, 360)",
                pos.longitude
            );
            assert_eq!(pos.source, EphemerisSource::Leb, "{tag} Leb source");
            assert!(pos.source_is_requested, "{tag} requested source served");
        }
    }
    // Station sampler over Mercury at J2000, LEB-side serving closure.
    let speed = leb
        .speed_at(&position_request(2451545.0, 2), 3.0)
        .expect("LEB station sampler serves Mercury at J2000");
    assert!(speed.is_finite(), "station speed finite");
}

#[test]
fn manifest_sidereal_and_time_close_r1_universe() {
    let root = manifest();
    let leb = leb();
    let lahiri = SiderealModeWithParams {
        mode: SiderealMode::Lahiri,
        custom_t0: None,
        custom_ayan_t0: None,
    };
    for jd in instants(&root) {
        let a = leb
            .ayanamsa(jd, lahiri)
            .expect("LEB Lahiri ayanamsa serves");
        assert!(a.is_finite(), "jd {jd} finite ayanamsa");
        assert!((20.0..30.0).contains(&a), "jd {jd} Lahiri physical range");
        // Sidereal self-consistency: tropical − ayanamsa ≡ sidereal Sun.
        let tropical = leb
            .position(&position_request(jd, 0))
            .expect("LEB tropical Sun serves");
        let mut sid_req = position_request(jd, 0);
        sid_req.zodiac = ZodiacType::Sidereal;
        sid_req.sidereal = Some(SiderealMode::Lahiri);
        let sidereal = leb.position(&sid_req).expect("LEB sidereal Sun serves");
        let implied = (tropical.longitude - a).rem_euclid(360.0);
        assert!(
            ang_diff(implied, sidereal.longitude).abs() <= SIDEREAL_IDENTITY_DEG,
            "jd {jd} sidereal identity"
        );
    }
    // Obliquity, sidereal time and equatorial Moon must meet physical range checks.
    let jd = 2451545.0;
    let obl = leb.true_obliquity(jd).expect("LEB obliquity serves");
    assert!((22.0..25.0).contains(&obl), "obliquity physical range");
    let gmst = leb
        .greenwich_sidereal_time_hours(jd)
        .expect("LEB sidereal time serves");
    assert!((0.0..24.0).contains(&gmst), "sidereal time range");
    let eq = leb
        .equatorial(&EquatorialRequest {
            julian_day: jd,
            body: BodyId(1),
            point: AstrologicalPoint::Moon,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        })
        .expect("LEB equatorial Moon serves");
    assert!((0.0..360.0).contains(&eq.right_ascension), "RA range");
    assert!((-90.0..=90.0).contains(&eq.declination), "dec range");
}

#[test]
fn manifest_houses_close_r1_universe() {
    let root = manifest();
    let leb = leb();
    for case in root["house_cases"].as_array().expect("house cases") {
        let lat = case["lat"].as_f64().expect("lat");
        let lon = case["lon"].as_f64().expect("lon");
        let system = house_system(case["system"].as_str().expect("system"));
        let tag = format!("{system:?} {lat}/{lon}");
        let req = HouseRequest {
            julian_day: 2451545.0,
            latitude: lat,
            longitude: lon,
            system,
            zodiac: ZodiacType::Tropical,
            sidereal: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            context: "mig03a_leb".to_owned(),
            polar_strategy: PolarStrategy::SubstituteSystem,
        };
        let ring = match leb.houses(&req) {
            Ok(ring) => ring,
            Err(err) => panic!(
                "{tag}: LEB houses refuse with {err:?} — pin the exact taxonomy before closing R1"
            ),
        };
        for (i, cusp) in ring.cusps.iter().enumerate() {
            assert!(cusp.is_finite(), "{tag} cusp {i} finite");
        }
        assert!(ring.ascendant.is_finite(), "{tag} ascendant finite");
        assert!(ring.medium_coeli.is_finite(), "{tag} MC finite");
        if lat >= 66.0 {
            // LibEphemeris polar cases must produce a finite ring.
            continue;
        }
        assert!(ring.polar_fallback.is_none(), "{tag} no polar fallback");
        assert_eq!(ring.effective_system, system, "{tag} effective system");
    }
}

#[test]
fn manifest_rise_transit_twilight_close_r1_universe() {
    let root = manifest();
    let leb = leb();
    let ev = &root["events"];
    let jd = ev["rise_jd"].as_f64().expect("rise jd");
    let lat = ev["rise_lat"].as_f64().expect("rise lat");
    let lon = ev["rise_lon"].as_f64().expect("rise lon");
    for raw in ev["rise_bodies"].as_array().expect("rise bodies") {
        let raw = raw.as_i64().expect("body id") as i32;
        let body = BodyId(raw);
        let l = leb
            .rise_set(jd, body, lat, lon)
            .expect("LEB rise/set serves");
        assert!(l.rise_jd.is_some_and(f64::is_finite) && l.set_jd.is_some_and(f64::is_finite));
        let l = leb
            .meridian_transit(jd, body, lat, lon)
            .expect("LEB transit serves");
        assert!(l.is_some_and(f64::is_finite));
    }
    for kind in [
        TwilightKind::Civil,
        TwilightKind::Nautical,
        TwilightKind::Astronomical,
    ] {
        for rising in [true, false] {
            let l = leb
                .twilight_crossing(jd, kind, rising, lat, lon)
                .expect("LEB twilight serves");
            assert!(l.is_some_and(f64::is_finite));
        }
    }
}

#[test]
fn manifest_eclipses_close_r1_universe() {
    let root = manifest();
    let leb = leb();
    let ev = &root["events"];
    let from = ev["eclipse_from_jd"].as_f64().expect("eclipse from jd");
    let lat = ev["local_lat"].as_f64().expect("local lat");
    let lon = ev["local_lon"].as_f64().expect("local lon");
    let solar = leb
        .next_solar_eclipse(from)
        .expect("LEB solar search serves")
        .expect("solar eclipse found");
    assert!(solar.time_maximum_jd > from);
    let lunar = leb
        .next_lunar_eclipse(from)
        .expect("LEB lunar search serves")
        .expect("lunar eclipse found");
    assert!(lunar.time_maximum_jd > from);
    // Local eclipses and lunar magnitudes must produce finite values.
    let local_solar = leb
        .next_solar_eclipse_local(from, lat, lon)
        .expect("LEB local solar serves")
        .expect("local solar eclipse found");
    assert!(
        local_solar.time_maximum_jd.is_finite(),
        "local solar maximum finite"
    );
    assert!(
        local_solar.magnitude.is_finite(),
        "local solar magnitude finite"
    );
    assert!(
        local_solar.obscuration.is_finite(),
        "local solar obscuration finite"
    );
    assert!(
        local_solar.sun_altitude.is_finite(),
        "local solar altitude finite"
    );
    let (umbral, penumbral) = leb
        .lunar_eclipse_magnitudes(lunar.time_maximum_jd)
        .expect("LEB lunar magnitudes serve");
    assert!(
        umbral.is_finite() && penumbral.is_finite(),
        "lunar magnitudes finite"
    );
    let local_lunar = leb
        .next_lunar_eclipse_local(from, lat, lon)
        .expect("LEB local lunar serves")
        .expect("local lunar eclipse found");
    assert!(
        local_lunar.time_maximum_jd.is_finite(),
        "local lunar maximum finite"
    );
    assert!(
        local_lunar.magnitude_umbral.is_finite(),
        "local lunar umbral finite"
    );
    assert!(
        local_lunar.magnitude_penumbral.is_finite(),
        "local lunar penumbral finite"
    );
}

#[test]
fn manifest_occultation_heliacal_close_r1_universe() {
    let root = manifest();
    let leb = leb();
    let ev = &root["events"];
    let from = ev["eclipse_from_jd"].as_f64().expect("eclipse from jd");
    for raw in ev["occult_bodies"].as_array().expect("occult bodies") {
        let raw = raw.as_i64().expect("body id") as i32;
        let body = BodyId(raw);
        let l = leb
            .next_occultation_global(from, body)
            .expect("LEB global occultation serves")
            .expect("global occultation found");
        assert!(l.time_maximum_jd > from);
    }
    let local_body = BodyId(ev["occult_local_body"].as_i64().expect("local body") as i32);
    let local = leb
        .next_occultation_local(
            from,
            local_body,
            ev["occult_local_lat"].as_f64().expect("lat"),
            ev["occult_local_lon"].as_f64().expect("lon"),
        )
        .expect("LEB local occultation serves")
        .expect("local occultation found");
    assert!(
        local.time_maximum_jd.is_finite(),
        "local occultation finite"
    );
    let observer = HeliacalObserver {
        longitude: ev["heliacal_lon"].as_f64().expect("lon"),
        latitude: ev["heliacal_lat"].as_f64().expect("lat"),
        altitude_m: 0.0,
    };
    let atmosphere = HeliacalAtmosphere {
        pressure_mbar: kerykeion_core::sky::heliacal::DEFAULT_PRESSURE,
        temperature_c: kerykeion_core::sky::heliacal::DEFAULT_TEMPERATURE,
        humidity_pct: kerykeion_core::sky::heliacal::DEFAULT_HUMIDITY,
        extinction: kerykeion_core::sky::heliacal::DEFAULT_EXTINCTION,
    };
    let viewer = HeliacalViewer {
        age_years: 36.0,
        snellen_ratio: 1.0,
        binocular: 0.0,
        magnification: 0.0,
        aperture_mm: 0.0,
        transmission: 0.0,
    };
    let l = leb
        .next_heliacal_event(
            from,
            ev["heliacal_body"].as_str().expect("body"),
            HeliacalEventKind::Rising,
            observer,
            atmosphere,
            viewer,
        )
        .expect("LEB heliacal serves");
    assert!(l.is_some_and(|day| day > from));
}
