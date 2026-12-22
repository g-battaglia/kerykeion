//! Real same-tier grouped images wired through positions, subject and metadata.
//! Same-engine structural checks, not external numerical/default acceptance.
//! All live pinned group files are required; absent data fails, never skips.

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::diagnostics::{
    CalculationModeStatus, CoverageService, DiagnosticsService, LebInventoryService, TraceService,
};
use kerykeion_core::backend::{DataIdentityService, PositionRequest, PositionService};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::Perspective;
use kerykeion_core::subjects::subject::{BirthData, create_subject};
use libephemeris_core::constants::{FLG_EQUATORIAL, FLG_SPEED, FLG_SWIEPH, WHITE_MOON};
use libephemeris_core::leb::{LEB2_GROUPS, LebFile};
use std::collections::BTreeSet;
use std::path::PathBuf;

mod support;
pub use support::native_context;

fn directory() -> PathBuf {
    native_context::leb_directory()
}
fn backend(tier: &str) -> LibEphemerisBackend {
    native_context::group_files(tier);
    LibEphemerisBackend::with_leb_directory(directory(), tier)
        .expect("all actual pinned groups of selected tier required")
}
fn request(id: i32, point: AstrologicalPoint, jd: f64) -> PositionRequest {
    PositionRequest {
        julian_day: jd,
        body: BodyId(id),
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
fn actual_group_inventory_is_ordered_unique_and_ignores_retired_files() {
    let backend = backend("base");
    let inventory = backend.leb_inventory().unwrap();
    assert!(inventory.is_ready());
    let expected: Vec<_> = LEB2_GROUPS
        .into_iter()
        .map(|group| {
            directory()
                .join(format!("base_{group}.leb2"))
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(inventory.files, expected);
    let mut body_ids = BTreeSet::new();
    for file in inventory.files {
        let image = LebFile::open(std::path::Path::new(&file)).unwrap();
        body_ids.extend(
            image
                .index()
                .unwrap()
                .bodies()
                .iter()
                .map(|entry| entry.body_id()),
        );
    }
    assert_eq!(inventory.body_count, Some(body_ids.len() as u64));
    assert!(inventory.body_count.unwrap() > 14);
    assert_eq!(
        backend.data_identity().data_path,
        Some(directory().to_string_lossy().into_owned())
    );
}

#[test]
fn planets_asteroids_and_exotics_use_actual_companions() {
    let backend = backend("base");
    for (id, point) in [
        (0, AstrologicalPoint::Sun),
        (15, AstrologicalPoint::Chiron),
        (17, AstrologicalPoint::Ceres),
        (146199, AstrologicalPoint::Eris),
    ] {
        let position = backend
            .position(&request(id, point, 2460000.5))
            .unwrap_or_else(|error| panic!("{}: {error}", point.as_str()));
        assert!(
            position.longitude.is_finite()
                && position.latitude.is_finite()
                && position.longitude_speed.is_finite()
        );
        let coverage = backend.body_coverage(id, 2460000.5).unwrap();
        assert!(!coverage.reviewed && coverage.contains(2460000.5));
        assert_eq!(coverage.precision_class, "unverified-local");
    }
}

#[test]
fn real_subject_optional_companions_survive_and_receive_trace_metadata() {
    let backend = backend("base");
    let points = vec![
        AstrologicalPoint::Sun,
        AstrologicalPoint::Moon,
        AstrologicalPoint::Chiron,
        AstrologicalPoint::Ceres,
        AstrologicalPoint::Eris,
        AstrologicalPoint::InterpolatedLilith,
    ];
    let subject = create_subject(
        &backend,
        &BirthData {
            name: "Grouped natal".to_owned(),
            year: Some(2023),
            month: Some(2),
            day: Some(25),
            hour: Some(12),
            minute: Some(0),
            lat: Some(41.9),
            lng: Some(12.5),
            tz_str: Some("Europe/Rome".to_owned()),
            active_points: Some(points.clone()),
            ..BirthData::default()
        },
    )
    .unwrap();
    // Every requested companion is served on the real tier, including the
    // interpolated apogee, and keeps the actual LEB source label.
    for point in points.iter().copied() {
        let calculated = subject
            .point(point)
            .unwrap_or_else(|| panic!("{} omitted", point.as_str()));
        assert_eq!(calculated.source.as_deref(), Some("LEB"));
    }
    // Stored-channel companions additionally carry the traced review window.
    for point in [
        AstrologicalPoint::Sun,
        AstrologicalPoint::Moon,
        AstrologicalPoint::Chiron,
        AstrologicalPoint::Ceres,
        AstrologicalPoint::Eris,
    ] {
        let calculated = subject.point(point).expect("traced companion served");
        assert_eq!(calculated.source_reviewed, Some(false));
    }
    // The current public SDK traces the interpolated apogee's unreviewed
    // coverage too. A computed channel does not imply absent provenance.
    let interp = subject
        .point(AstrologicalPoint::InterpolatedLilith)
        .expect("interpolated companion served");
    assert_eq!(interp.source_reviewed, Some(false));
    let bounds = backend
        .body_coverage(21, subject.julian_day)
        .expect("apogee bounds");
    assert!(!bounds.reviewed && bounds.contains(subject.julian_day));
    assert!(subject.ephemeris_warnings.is_empty());
    assert!(backend.trace_results().unwrap().is_empty());
}

#[test]
fn explicit_medium_tier_serves_its_actual_older_coverage_without_base_substitution() {
    let medium = backend("medium");
    let base = backend("base");
    let jd = 2350000.5;
    assert!(
        base.position(&request(0, AstrologicalPoint::Sun, jd))
            .is_err()
    );
    assert!(
        medium
            .position(&request(0, AstrologicalPoint::Sun, jd))
            .unwrap()
            .longitude
            .is_finite()
    );
    assert!(medium.body_coverage(0, jd).unwrap().contains(jd));
    let CalculationModeStatus::LibEphemeris {
        precision_tier,
        network_policy,
        ..
    } = medium.diagnostics().mode
    else {
        panic!("wrong engine regime");
    };
    assert_eq!(precision_tier, "medium");
    assert_eq!(network_policy, "sealed");
    assert!(medium.leb_inventory().unwrap().files.iter().all(|file| {
        PathBuf::from(file)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("medium_")
    }));
}

#[test]
fn interpolated_apogee_and_white_moon_preserve_current_native_serving() {
    let backend = backend("base");
    // The stored apogee index stays advisory (unverified), but the position
    // no longer fails on the stored direct-ecliptic channel: slices 385+
    // serve the interpolated apogee through the fitted-model dispatch.
    assert!(!backend.body_coverage(21, 2460000.5).unwrap().reviewed);
    let position = backend
        .position(&request(
            21,
            AstrologicalPoint::InterpolatedLilith,
            2460000.5,
        ))
        .expect("interpolated apogee must serve, not fail on the stored channel");
    assert!(
        position.longitude.is_finite()
            && position.latitude.is_finite()
            && position.longitude_speed.is_finite()
    );
    // No stored channel is not a capability refusal: the public SDK owns
    // the White Moon model over the same explicitly bound image set.
    assert!(backend.body_coverage(56, 2460000.5).is_none());
    let native = libephemeris_core::native::Session::from_context(native_context::bound_context(
        native_context::group_files("base"),
    ));
    let flags = FLG_SWIEPH | FLG_SPEED;
    let expected = native.calc_ut(2460000.5, WHITE_MOON, flags).unwrap();
    let expected_equatorial = native
        .calc_ut(2460000.5, WHITE_MOON, flags | FLG_EQUATORIAL)
        .unwrap();
    let actual = backend
        .position(&request(56, AstrologicalPoint::WhiteMoon, 2460000.5))
        .unwrap();
    for (actual, expected) in [
        (actual.longitude, expected.values[0]),
        (actual.latitude, expected.values[1]),
        (actual.distance, expected.values[2]),
        (actual.longitude_speed, expected.values[3]),
        (actual.latitude_speed, expected.values[4]),
        (actual.distance_speed, expected.values[5]),
        (actual.declination, expected_equatorial.values[1]),
    ] {
        assert!(
            actual.to_bits() == expected.to_bits(),
            "native White Moon projection"
        );
    }
    assert_eq!(actual.source, kerykeion_core::backend::EphemerisSource::Leb);
    assert!(actual.source_is_requested);
}

#[test]
fn invalid_tier_or_missing_required_set_is_not_a_ready_empty_dataset() {
    let missing =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/mig02b-366/no-such-dataset");
    assert!(LibEphemerisBackend::with_leb_directory(missing.clone(), "base").is_err());
    assert!(LibEphemerisBackend::with_leb_directory(missing.clone(), " MeDiuM ").is_err());
    assert!(
        LibEphemerisBackend::with_leb_directory(missing, "unknown")
            .err()
            .unwrap()
            .to_string()
            .contains("precision tier")
    );
}
