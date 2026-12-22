//! Real cumulative-tier dispatch: source priority, per-evaluation dates and
//! coverage/consumer coherence. Structural/same-engine checks, not independent
//! numerical or default-product acceptance. Requires all actual Base+Medium
//! group artifacts; missing data is failure, not skipped/fallback tests.

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::diagnostics::{
    CalculationModeStatus, CoverageService, DiagnosticsService, LebInventoryService, TraceService,
};
use kerykeion_core::backend::{EclipticPosition, PositionRequest, PositionService, RiseSetService};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{Perspective, SiderealMode};
use kerykeion_core::subjects::subject::{BirthData, create_subject};
use std::path::PathBuf;

mod support;
pub use support::native_context;

fn directory() -> PathBuf {
    native_context::leb_directory()
}
fn cumulative() -> LibEphemerisBackend {
    native_context::group_files("base");
    native_context::group_files("medium");
    LibEphemerisBackend::with_cumulative_leb_directory(directory(), "medium")
        .expect("real cumulative Base+Medium required")
}
fn request(body: i32, jd: f64) -> PositionRequest {
    PositionRequest {
        julian_day: jd,
        body: BodyId(body),
        point: if body == 0 {
            AstrologicalPoint::Sun
        } else {
            AstrologicalPoint::Moon
        },
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    }
}
fn words(position: EclipticPosition) -> [u64; 7] {
    [
        position.longitude,
        position.latitude,
        position.distance,
        position.longitude_speed,
        position.latitude_speed,
        position.distance_speed,
        position.declination,
    ]
    .map(f64::to_bits)
}

#[test]
fn configured_medium_binds_both_tiers_and_reports_active_not_first_file_tier() {
    let backend = cumulative();
    let inventory = backend.leb_inventory().unwrap();
    assert!(inventory.is_ready());
    assert_eq!(inventory.files.len(), 8);
    assert!(
        inventory.files[..4]
            .iter()
            .all(|path| path.contains("base_"))
    );
    assert!(
        inventory.files[4..]
            .iter()
            .all(|path| path.contains("medium_"))
    );
    assert_eq!(inventory.body_count, Some(53)); // unique index ids, NOT served capability count
    let CalculationModeStatus::LibEphemeris {
        precision_tier,
        network_policy,
        ..
    } = backend.diagnostics().mode
    else {
        panic!("wrong mode");
    };
    assert_eq!(precision_tier, "medium");
    assert_eq!(network_policy, "sealed");
}

#[test]
fn modern_positions_keep_source_base_priority_bit_for_bit() {
    let backend = cumulative();
    let base = LibEphemerisBackend::with_leb_directory(directory(), "base").unwrap();
    for id in [0, 1] {
        let mut req = request(id, 2460000.5);
        for perspective in [Perspective::ApparentGeocentric, Perspective::Topocentric] {
            req.perspective = perspective;
            req.observer = (perspective == Perspective::Topocentric).then_some((12.5, 41.9, 50.0));
            assert_eq!(
                words(backend.position(&req).unwrap()),
                words(base.position(&req).unwrap())
            );
        }
    }
}

#[test]
fn older_date_uses_medium_instead_of_first_wins_base_shadowing() {
    let backend = cumulative();
    let medium = LibEphemerisBackend::with_leb_directory(directory(), "medium").unwrap();
    for id in [0, 1] {
        let mut req = request(id, 2350000.5);
        for zodiac in [ZodiacType::Tropical, ZodiacType::Sidereal] {
            req.zodiac = zodiac;
            req.sidereal = (zodiac == ZodiacType::Sidereal).then_some(SiderealMode::Lahiri);
            assert_eq!(
                words(backend.position(&req).unwrap()),
                words(medium.position(&req).unwrap())
            );
        }
    }
    assert_eq!(
        backend.body_coverage(0, 2350000.5),
        medium.body_coverage(0, 2350000.5)
    );
}

#[test]
fn auxiliary_nutation_and_rise_consumer_follow_the_older_tier() {
    let backend = cumulative();
    let medium = LibEphemerisBackend::with_leb_directory(directory(), "medium").unwrap();
    let events = backend.rise_set(2350000.5, BodyId(0), 41.9, 12.5).unwrap();
    let reference = medium.rise_set(2350000.5, BodyId(0), 41.9, 12.5).unwrap();
    assert_eq!(events, reference);
    assert!(events.rise_jd.is_some() && events.set_jd.is_some());
}

#[test]
fn retarded_and_speed_dates_can_cross_the_base_lower_edge_without_substitution() {
    let backend = cumulative();
    let base = LibEphemerisBackend::with_leb_directory(directory(), "base").unwrap();
    let first = base.body_coverage(0, 2460000.5).unwrap().jd_start;
    assert!(
        base.position(&request(0, first)).is_err(),
        "apparent place needs earlier data than stored lower edge"
    );
    let position = backend.position(&request(0, first)).unwrap();
    assert!(position.longitude.is_finite() && position.longitude_speed.is_finite());
    assert_eq!(
        backend.body_coverage(0, first),
        base.body_coverage(0, first)
    ); // advisory source semantics unchanged
}

#[test]
fn older_real_subject_harvests_selected_medium_coverage_and_trace_is_restored() {
    let backend = cumulative();
    let subject = create_subject(
        &backend,
        &BirthData {
            name: "Cumulative old natal".to_owned(),
            year: Some(1700),
            month: Some(2),
            day: Some(25),
            hour: Some(12),
            minute: Some(0),
            lat: Some(41.9),
            lng: Some(12.5),
            tz_str: Some("Europe/Rome".to_owned()),
            active_points: Some(vec![AstrologicalPoint::Sun, AstrologicalPoint::Moon]),
            ..BirthData::default()
        },
    )
    .unwrap();
    let sun = subject.point(AstrologicalPoint::Sun).unwrap();
    assert_eq!(sun.source.as_deref(), Some("LEB"));
    assert_eq!(sun.source_reviewed, Some(false));
    assert!(sun.ephemeris_coverage_start_jd.unwrap() < subject.julian_day);
    assert!(backend.trace_results().unwrap().is_empty());
}

#[test]
fn configured_tier_and_plain_frame_survive_interleaved_settings_and_errors() {
    let backend = cumulative();
    let req = request(0, 2460000.5);
    let before = words(backend.position(&req).unwrap());
    let diagnostics = backend.diagnostics();
    let mut special = request(1, 2460000.5);
    special.zodiac = ZodiacType::Sidereal;
    special.sidereal = Some(SiderealMode::Lahiri);
    special.perspective = Perspective::Topocentric;
    special.observer = Some((12.5, 41.9, 50.0));
    backend.position(&special).unwrap();
    special.observer = Some((f64::NAN, 41.9, 50.0));
    assert!(backend.position(&special).is_err());
    assert_eq!(words(backend.position(&req).unwrap()), before);
    assert_eq!(backend.diagnostics(), diagnostics);
    assert_eq!(backend.leb_inventory().unwrap().files.len(), 8);
}

#[test]
fn outside_all_tiers_is_hard_failure_with_advisory_union_not_fake_serving() {
    let backend = cumulative();
    let base = LibEphemerisBackend::with_leb_directory(directory(), "base").unwrap();
    let medium = LibEphemerisBackend::with_leb_directory(directory(), "medium").unwrap();
    let union = backend.body_coverage(0, 9999999.0).unwrap();
    assert_eq!(
        union.jd_start,
        medium.body_coverage(0, 2460000.5).unwrap().jd_start
    );
    assert_eq!(
        union.jd_end,
        medium.body_coverage(0, 2460000.5).unwrap().jd_end
    );
    assert!(union.jd_start < base.body_coverage(0, 2460000.5).unwrap().jd_start);
    assert!(backend.position(&request(0, 9999999.0)).is_err());
}
