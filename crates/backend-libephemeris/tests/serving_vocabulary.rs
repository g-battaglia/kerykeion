//! Serving vocabulary and explicit refusals for a bound LibEphemeris image.
//!
//! These checks exercise every declared house system and sidereal mode,
//! supported and refused bodies, data identity and typed errors. Serving
//! assertions require finite output and the requested LibEphemeris identity.

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::diagnostics::{
    CoverageService, DiagnosticsService, LebInventoryService, TraceService,
};
use kerykeion_core::backend::{
    DataIdentityService, EngineId, EphemerisSource, HouseRequest, HouseService, PolarStrategy,
    PositionRequest, PositionService, SiderealModeWithParams, SiderealService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};

/// Fixed UT Julian Day (2023-02-25 00:00 UT, inside the sealed LEB
/// coverage; an out-of-coverage refusal fails the suite loudly instead
/// of testing another date silently).
const JD: f64 = 2460000.5;

const ROME_LAT: f64 = 41.9;
const ROME_LON: f64 = 12.5;

mod support;
pub use support::native_context;

fn backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_leb_file(native_context::core_file())
        .expect("This ephemeris test needs a bound LEB image")
}

/// All 23 declared house-system letters at the pin (`A`–`Y` minus
/// `E/G/J/O` gaps, plus lowercase `i`), in code order.
fn all_house_systems() -> [HouseSystem; 23] {
    [
        HouseSystem::Equal,
        HouseSystem::Alcabitius,
        HouseSystem::Campanus,
        HouseSystem::EqualMc,
        HouseSystem::Carter,
        HouseSystem::Horizon,
        HouseSystem::Sunshine,
        HouseSystem::SunshineAlt,
        HouseSystem::Koch,
        HouseSystem::PullenSd,
        HouseSystem::Morinus,
        HouseSystem::EqualAries,
        HouseSystem::Porphyry,
        HouseSystem::Placidus,
        HouseSystem::PullenSr,
        HouseSystem::Regiomontanus,
        HouseSystem::Sripati,
        HouseSystem::PolichPage,
        HouseSystem::KrusinskiPisaGoelzer,
        HouseSystem::Vehlow,
        HouseSystem::WholeSign,
        HouseSystem::Meridian,
        HouseSystem::Apc,
    ]
}

fn tropical_houses(system: HouseSystem) -> HouseRequest {
    HouseRequest {
        julian_day: JD,
        latitude: ROME_LAT,
        longitude: ROME_LON,
        system,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        context: "serving_vocabulary".to_owned(),
        polar_strategy: PolarStrategy::SubstituteSystem,
    }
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

#[test]
fn leb_houses_all_declared_systems_serve_with_leb_identity() {
    let backend = backend();
    assert_eq!(all_house_systems().len(), 23);
    for system in all_house_systems() {
        let ring = backend
            .houses(&tropical_houses(system))
            .unwrap_or_else(|e| panic!("LEB houses {system:?}: must serve, refused {e:?}"));
        let tag = format!("{system:?}");
        for i in 0..12 {
            assert!(ring.cusps[i].is_finite(), "{tag} cusp {i} not finite",);
            assert!(
                ring.cusp_speeds[i].is_finite(),
                "{tag} cusp-speed {i} not finite",
            );
        }
        assert!(ring.ascendant.is_finite(), "{tag} asc not finite");
        assert!(ring.medium_coeli.is_finite(), "{tag} mc not finite");
        assert!(ring.vertex.is_finite(), "{tag} vertex not finite");
        assert_eq!(ring.effective_system, system, "{tag} effective");
        assert!(
            ring.polar_fallback.is_none(),
            "{tag}: Rome must not fall back"
        );
        assert_eq!(ring.source, EphemerisSource::Leb, "{tag} source");
        assert!(ring.source_is_requested, "{tag} requested");
    }
    // Sidereal rings and the topocentric ring also serve from the bound image.
    for mode in [SiderealMode::Lahiri, SiderealMode::FaganBradley] {
        let mut req = tropical_houses(HouseSystem::Placidus);
        req.zodiac = ZodiacType::Sidereal;
        req.sidereal = Some(mode);
        let ring = backend
            .houses(&req)
            .unwrap_or_else(|e| panic!("LEB sidereal houses {mode:?}: refused {e:?}"));
        assert!(ring.ascendant.is_finite(), "sidereal {mode:?} asc");
    }
    let mut req = tropical_houses(HouseSystem::Placidus);
    req.perspective = Perspective::Topocentric;
    req.observer = Some((ROME_LON, ROME_LAT, 50.0));
    let ring = backend.houses(&req).expect("LEB topocentric houses serve");
    assert!(ring.ascendant.is_finite(), "topo asc finite");
}

#[test]
fn leb_ayanamsa_all_declared_modes_serve() {
    let backend = backend();
    assert_eq!(SiderealMode::ALL.len(), 48);
    // The primary public getter now owns all declared anchors. The previous
    // narrow helper's 13 refusals were not an astronomical unavailability.
    let mut served = 0;
    for mode in SiderealMode::ALL {
        let params = SiderealModeWithParams {
            mode,
            custom_t0: (mode == SiderealMode::User).then_some(2451545.0),
            custom_ayan_t0: (mode == SiderealMode::User).then_some(23.0),
        };
        let value = backend
            .ayanamsa(JD, params)
            .unwrap_or_else(|e| panic!("LEB ayanamsa {mode:?}: must serve, refused {e:?}"));
        assert!(value.is_finite(), "{mode:?} not finite");
        served += 1;
    }
    assert_eq!(served, 48, "every declared primary mode must serve");
    // USER sidereal mode requires an explicit epoch and ayanamsa.
    let err = backend
        .ayanamsa(
            JD,
            SiderealModeWithParams {
                mode: SiderealMode::User,
                custom_t0: None,
                custom_ayan_t0: None,
            },
        )
        .expect_err("USER without epochs must refuse");
    assert!(
        matches!(
            err,
            kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(_)
        ),
        "USER without epochs: wrong taxonomy {err:?}"
    );
}

#[test]
fn leb_body_vocabulary_serves_or_refuses_explicitly() {
    let backend = backend();
    // Served core vocabulary: finite places with Leb identity.
    for (id, point) in [
        (0, AstrologicalPoint::Sun),
        (1, AstrologicalPoint::Moon),
        (4, AstrologicalPoint::Mars),
        (10, AstrologicalPoint::MeanNorthLunarNode),
        (11, AstrologicalPoint::TrueNorthLunarNode),
        (12, AstrologicalPoint::MeanLilith),
    ] {
        let pos = backend
            .position(&position_request(id, point))
            .unwrap_or_else(|e| panic!("LEB body {id}: must serve, refused {e:?}"));
        assert!(pos.longitude.is_finite(), "body {id} longitude");
        assert!(pos.declination.is_finite(), "body {id} declination");
        assert_eq!(pos.source, EphemerisSource::Leb, "body {id} source");
        assert!(pos.source_is_requested, "body {id} requested");
    }
    // Unknown ids refuse before any engine call (factory warn-and-skip).
    let err = backend
        .position(&position_request(999, AstrologicalPoint::Sun))
        .expect_err("body 999 must refuse");
    assert!(
        matches!(
            err,
            kerykeion_core::foundation::error::KerykeionError::UnsupportedCapability { .. }
        ),
        "body 999: wrong taxonomy {err:?}"
    );
    // Planetocentric perspectives without a routing center refuse
    // explicitly (served only through `calc_pctr` with a center).
    let mut request = position_request(4, AstrologicalPoint::Mars);
    request.perspective = Perspective::Venuscentric;
    let err = backend
        .position(&request)
        .expect_err("center-less planetocentric must refuse");
    assert!(
        matches!(
            err,
            kerykeion_core::foundation::error::KerykeionError::UnsupportedCapability { .. }
        ),
        "planetocentric: wrong taxonomy {err:?}"
    );
}

#[test]
fn leb_identity_metadata_and_error_taxonomy_close() {
    let backend = backend();
    let identity = backend.data_identity();
    assert_eq!(identity.engine, EngineId::LibEphemeris);
    assert_eq!(identity.source, EphemerisSource::Leb);
    assert_eq!(identity.requested_source, EphemerisSource::Leb);
    assert!(identity.source_is_requested);
    assert!(identity.data_path.is_some(), "bound image must be named");
    let diagnostics = backend.diagnostics();
    assert_eq!(diagnostics.engine, EngineId::LibEphemeris);
    assert_eq!(diagnostics.identity.source, EphemerisSource::Leb);
    let inventory = backend.leb_inventory().expect("LEB inventory serves");
    assert!(
        inventory.ready,
        "bound inventory must be ready: {:?}",
        inventory.error
    );
    assert!(
        inventory.body_count.unwrap_or(0) > 0,
        "bound inventory must index bodies"
    );
    // Stored coefficient bounds for a served body; fictitious ids stay
    // absent (never fabricated windows).
    let coverage = backend.body_coverage(0, JD).expect("Sun coverage serves");
    assert!(
        coverage.jd_start.is_finite() && coverage.jd_end.is_finite(),
        "Sun coverage bounds finite"
    );
    assert!(coverage.jd_start <= JD && JD <= coverage.jd_end);
    assert_eq!(backend.body_coverage(999, JD), None);
    // Trace reports the actual producer snapshot (present channel, never
    // the unsupported-channel absence).
    assert!(backend.trace_results().is_some());
}
