//! Real offline consumer integration over the configured LEB image.
//!
//! These are same-engine structural/self-consistency checks, not external
//! numerical conformance. The suite never downloads data, skips a missing
//! image, changes engines or stores astronomical reference outputs. Return
//! longitude checks retain the existing consumer budget of 0.01 degrees;
//! reported charts have whole-second precision. Source mappings, dependency
//! and data identity are recorded in the migration coverage document.

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::{DataIdentityService, EngineId, EphemerisSource};
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::error::KerykeionError;
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{Perspective, SiderealMode};
use kerykeion_core::sky::sun_times::{SunTimes, SunTimesFactory};
use kerykeion_core::subjects::subject::{BirthData, create_subject};
use kerykeion_core::techniques::returns::{
    ReturnFactory, ReturnLocation, ReturnOptions, ReturnSubject, ReturnType,
};
use libephemeris_core::constants::{FLG_EQUATORIAL, FLG_SPEED, FLG_SWIEPH};

mod support;
pub use support::native_context;

/// Existing consumer self-consistency budget, in degrees, not an oracle budget.
const RETURN_BODY_TOL: f64 = 0.01;

/// Resolve real configured data; missing/corrupt images fail loudly.
fn backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_leb_file(native_context::core_file())
        .expect("consumer tests require the explicitly selected core LEB image")
}

/// Fixed offline London birth; no clock-dependent defaults or geocoding.
fn birth_data() -> BirthData {
    BirthData {
        name: "LebConsumer".to_owned(),
        year: Some(1990),
        month: Some(6),
        day: Some(15),
        hour: Some(12),
        minute: Some(0),
        city: Some("London".to_owned()),
        nation: Some("GB".to_owned()),
        lng: Some(-0.12),
        lat: Some(51.5),
        tz_str: Some("Europe/London".to_owned()),
        ..BirthData::default()
    }
}

/// Recast at Rome, not the birth observer; altitude is in metres.
fn location() -> ReturnLocation {
    ReturnLocation::offline(
        Some(12.4964),
        Some(41.9028),
        Some("Europe/Rome"),
        Some("Rome".to_owned()),
        Some("IT".to_owned()),
        Some(50.0),
    )
    .unwrap()
}

/// Construct the public factory through the actual subject pipeline.
fn factory(backend: &LibEphemerisBackend, data: &BirthData) -> ReturnFactory {
    ReturnFactory::new(
        create_subject(backend, data).expect("real natal subject"),
        location(),
        false,
        ReturnOptions::default(),
    )
    .unwrap()
}

/// Verify bound engine/image identity and the ordinary planetary source labels.
fn assert_identity<M>(backend: &LibEphemerisBackend, subject: &Subject<M>) {
    let identity = backend.data_identity();
    assert_eq!(identity.engine, EngineId::LibEphemeris);
    assert_eq!(identity.source, EphemerisSource::Leb);
    assert_eq!(identity.requested_source, EphemerisSource::Leb);
    assert!(identity.source_is_requested);
    assert_eq!(identity.data_path.as_deref(), Some(backend.label()));
    for point in [
        subject.sun.as_ref().unwrap(),
        subject.moon.as_ref().unwrap(),
    ] {
        assert_eq!(point.source.as_deref(), Some("LEB"));
        assert!(point.abs_pos.is_finite());
    }
}

/// Circular longitude separation, degrees, using Euclidean wrap.
fn angular_difference(a: f64, b: f64) -> f64 {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
}

/// Check frame, location, active points and required return body after recast.
fn assert_return(
    backend: &LibEphemerisBackend,
    factory: &ReturnFactory,
    result: &ReturnSubject,
    kind: ReturnType,
) {
    let natal = factory.natal();
    let subject = &result.subject;
    assert_identity(backend, subject);
    assert_eq!(result.return_type, kind);
    assert_eq!(subject.name, format!("{} {kind} Return", natal.name));
    assert_eq!(subject.lng, Some(factory.location().lng));
    assert_eq!(subject.lat, Some(factory.location().lat));
    assert_eq!(
        subject.tz_str.as_deref(),
        Some(factory.location().tz_str.as_str())
    );
    assert_eq!(subject.altitude, factory.location().altitude);
    assert_eq!(subject.zodiac_type, natal.zodiac_type);
    assert_eq!(subject.sidereal_mode, natal.sidereal_mode);
    assert_eq!(
        subject.houses_system_identifier,
        natal.houses_system_identifier
    );
    assert_eq!(subject.perspective_type, natal.perspective_type);
    assert_eq!(subject.active_points, natal.active_points);
    assert!(subject.lunar_phase.is_some());
    if natal.gauquelin_sector_cusps.is_none() {
        assert!(subject.gauquelin_sector_cusps.is_none());
    }
    if natal.sun.as_ref().is_some_and(|p| p.azimuth.is_none()) {
        assert!(subject.sun.as_ref().unwrap().azimuth.is_none());
    }
    let (point, target) = match kind {
        ReturnType::Solar => (AstrologicalPoint::Sun, natal.sun.as_ref().unwrap().abs_pos),
        ReturnType::Lunar => (
            AstrologicalPoint::Moon,
            natal.moon.as_ref().unwrap().abs_pos,
        ),
        _ => panic!("this assertion is for solar/lunar returns"),
    };
    let separation = angular_difference(result.point_longitude(point).unwrap(), target);
    assert!(
        separation <= RETURN_BODY_TOL,
        "{kind} misses natal longitude: {separation} deg"
    );
}

#[test]
fn tropical_solar_and_lunar_returns_recast_at_the_return_location() {
    let backend = backend();
    let factory = factory(&backend, &birth_data());
    for (label, kind) in [("Solar", ReturnType::Solar), ("Lunar", ReturnType::Lunar)] {
        let result = factory
            .next_return_from_year(&backend, 2025, label)
            .unwrap();
        assert_return(&backend, &factory, &result, kind);
        assert!(
            result
                .subject
                .iso_formatted_utc_datetime
                .as_deref()
                .expect("calculated return carries its UTC instant")
                .starts_with("2025-")
        );
    }
}

#[test]
fn sidereal_and_topocentric_returns_use_the_actual_session_frame() {
    let backend = backend();
    for (zodiac, sidereal, perspective) in [
        (
            ZodiacType::Sidereal,
            Some(SiderealMode::Lahiri),
            Perspective::ApparentGeocentric,
        ),
        (ZodiacType::Tropical, None, Perspective::Topocentric),
    ] {
        let mut data = birth_data();
        data.zodiac_type = zodiac;
        data.sidereal_mode = sidereal;
        data.perspective_type = perspective;
        data.altitude = Some(100.0);
        let factory = factory(&backend, &data);
        for (label, kind) in [("Solar", ReturnType::Solar), ("Lunar", ReturnType::Lunar)] {
            let result = factory
                .next_return_from_year(&backend, 2025, label)
                .unwrap();
            assert_return(&backend, &factory, &result, kind);
        }
    }
}

#[test]
fn reported_return_instants_step_forward_and_backward_at_the_reporting_second() {
    let backend = backend();
    let factory = factory(&backend, &birth_data());
    for label in ["Solar", "Lunar"] {
        let first = factory
            .next_return_from_year(&backend, 2025, label)
            .unwrap();
        let seed = first.subject.iso_formatted_utc_datetime.as_deref().unwrap();
        let next = factory
            .next_return_from_iso(&backend, seed, label, false)
            .unwrap();
        let previous = factory
            .next_return_from_iso(&backend, seed, label, true)
            .unwrap();
        assert!(next.require_julian_day().unwrap() > first.require_julian_day().unwrap());
        assert!(previous.require_julian_day().unwrap() < first.require_julian_day().unwrap());
        let interval = next.require_julian_day().unwrap() - first.require_julian_day().unwrap();
        assert!(if label == "Solar" {
            (350.0..380.0).contains(&interval)
        } else {
            (20.0..35.0).contains(&interval)
        });
        let roundtrip = factory
            .next_return_from_iso(
                &backend,
                next.subject.iso_formatted_utc_datetime.as_deref().unwrap(),
                label,
                true,
            )
            .unwrap();
        assert!(
            (roundtrip.require_julian_day().unwrap() - first.require_julian_day().unwrap()).abs()
                * 86400.0
                <= 2.0,
            "whole-second roundtrip changed by more than the existing second-grid precision"
        );
    }
}

#[test]
fn actual_native_availability_and_cleaned_active_points_are_inherited() {
    let backend = backend();
    let factory = factory(&backend, &birth_data());
    let result = factory
        .next_return_from_year(&backend, 2025, "Solar")
        .unwrap();
    let native = libephemeris_core::native::Session::from_context(native_context::bound_context([
        std::path::PathBuf::from(backend.label()),
    ]));
    let body_ids = kerykeion_core::configuration::settings::standard_body_ids();
    let flags = FLG_SWIEPH | FLG_SPEED;
    for point in kerykeion_core::configuration::settings::DEFAULT_ACTIVE_POINTS {
        let Some(body) = body_ids.get(&point) else {
            // The two house angles are geometry, not position-body operations.
            assert!(matches!(
                point,
                AstrologicalPoint::Ascendant | AstrologicalPoint::MediumCoeli
            ));
            continue;
        };
        let available = native
            .calc_ut(factory.natal().julian_day, body.raw(), flags)
            .is_ok()
            && native
                .calc_ut(
                    factory.natal().julian_day,
                    body.raw(),
                    flags | FLG_EQUATORIAL,
                )
                .is_ok();
        assert_eq!(
            factory.natal().point(point).is_some(),
            available,
            "native availability for {}",
            point.as_str()
        );
        assert_eq!(
            factory.natal().active_points.contains(&point),
            available,
            "cleaned active point {}",
            point.as_str()
        );
        assert_eq!(
            factory
                .natal()
                .ephemeris_warnings
                .iter()
                .any(|warning| warning.point_name == point.as_str()),
            !available,
            "optional warning for {}",
            point.as_str()
        );
    }
    let natal = serde_json::to_value(factory.natal()).unwrap();
    let returned = serde_json::to_value(&result.subject).unwrap();
    // The subject removes failed optional points from active_points. The
    // return inherits this CLEANED list, not the old warning objects/JDs.
    assert_eq!(result.subject.active_points, factory.natal().active_points);
    for warning in &factory.natal().ephemeris_warnings {
        assert!(!warning.code.is_empty() && !warning.message.is_empty());
        let key = warning.point_name.to_ascii_lowercase();
        assert!(
            natal[&key].is_null(),
            "omitted natal {}",
            warning.point_name
        );
        assert!(
            returned[&key].is_null(),
            "return fabricated omitted {}",
            warning.point_name
        );
        assert!(
            !result
                .subject
                .active_points
                .iter()
                .any(|p| p.as_str() == warning.point_name)
        );
    }
}

#[test]
fn return_recast_preserves_natal_gauquelin_and_local_space_enrichments() {
    let backend = backend();
    let mut data = birth_data();
    data.calculate_gauquelin = true;
    data.calculate_local_space = true;
    let factory = factory(&backend, &data);
    assert_eq!(
        factory
            .natal()
            .gauquelin_sector_cusps
            .as_ref()
            .unwrap()
            .len(),
        36
    );
    assert!(factory.natal().sun.as_ref().unwrap().azimuth.is_some());
    let result = factory
        .next_return_from_year(&backend, 2025, "Solar")
        .unwrap();
    assert_eq!(
        result
            .subject
            .gauquelin_sector_cusps
            .as_ref()
            .expect("inherited Gauquelin ring")
            .len(),
        36
    );
    for point in [
        result.subject.sun.as_ref().unwrap(),
        result.subject.ascendant.as_ref().unwrap(),
    ] {
        assert!(point.azimuth.is_some(), "inherited local-space azimuth");
        assert!(
            point.altitude_above_horizon.is_some(),
            "inherited local-space altitude"
        );
    }
    assert_ne!(
        result.subject.sun.as_ref().unwrap().azimuth,
        factory.natal().sun.as_ref().unwrap().azimuth
    );
    assert_ne!(
        result.subject.gauquelin_sector_cusps,
        factory.natal().gauquelin_sector_cusps
    );
}

#[test]
fn an_axis_only_natal_inherits_local_space_on_a_heliocentric_return() {
    let backend = backend();
    let mut data = birth_data();
    data.active_points = Some(vec![AstrologicalPoint::Ascendant]);
    data.calculate_local_space = true;
    let factory = factory(&backend, &data);
    assert!(factory.natal().sun.is_none());
    assert!(
        factory
            .natal()
            .ascendant
            .as_ref()
            .unwrap()
            .azimuth
            .is_some()
    );
    let result = factory
        .next_heliocentric_return_from_year(&backend, "Mercury", 2025)
        .unwrap();
    assert_eq!(
        result.subject.active_points,
        vec![AstrologicalPoint::Ascendant]
    );
    assert!(result.subject.ascendant.as_ref().unwrap().azimuth.is_some());
    assert!(result.subject.sun.is_none());
}

/// Ordinary-site ordering, duration and UTC model serialization invariants.
fn assert_ordinary_sun(sun: &SunTimes) {
    let rise = sun.sunrise.expect("ordinary sunrise");
    let set = sun.sunset.expect("ordinary sunset");
    let noon = sun.solar_noon.expect("meridian transit");
    assert!(rise < noon && noon < set);
    assert_eq!(
        sun.day_length,
        Some(
            set.to_utc().expect("generated UTC instant")
                - rise.to_utc().expect("generated UTC instant")
        )
    );
    assert!(!sun.is_polar_day && !sun.is_polar_night);
    assert!(sun.astronomical_dawn.unwrap() < sun.nautical_dawn.unwrap());
    assert!(sun.nautical_dawn.unwrap() < sun.civil_dawn.unwrap());
    assert!(sun.civil_dawn.unwrap() < rise);
    assert!(set < sun.civil_dusk.unwrap());
    assert!(sun.civil_dusk.unwrap() < sun.nautical_dusk.unwrap());
    assert!(sun.nautical_dusk.unwrap() < sun.astronomical_dusk.unwrap());
    let json = serde_json::to_string(sun).unwrap();
    assert_eq!(serde_json::from_str::<SunTimes>(&json).unwrap(), *sun);
}

#[test]
fn sun_factory_serves_civil_day_transit_and_all_twilight_levels() {
    let backend = backend();
    let sun = SunTimesFactory::from_date(2023, 2, 25, 41.9, 12.5, "Europe/Rome", &backend).unwrap();
    assert_eq!(sun.date, "2023-02-25");
    assert_eq!(sun.timezone, "Europe/Rome");
    assert_ordinary_sun(&sun);
}

#[test]
fn sun_factory_resolves_midnight_dst_gap_and_fold_and_fractional_offset() {
    let backend = backend();
    for (date, lat, lon, zone) in [
        ((2022, 9, 11), -33.45, -70.67, "America/Santiago"),
        ((2023, 11, 5), 23.11, -82.37, "America/Havana"),
        ((2023, 2, 25), 27.72, 85.32, "Asia/Kathmandu"),
    ] {
        let sun =
            SunTimesFactory::from_date(date.0, date.1, date.2, lat, lon, zone, &backend).unwrap();
        assert_eq!(
            sun.date,
            format!("{:04}-{:02}-{:02}", date.0, date.1, date.2)
        );
        assert_ordinary_sun(&sun);
    }
}

#[test]
fn sun_factory_polar_day_and_night_keep_transit_without_fabricating_a_pair() {
    let backend = backend();
    for (month, is_day) in [(6, true), (12, false)] {
        let sun = SunTimesFactory::from_date(
            2023,
            month,
            21,
            78.22,
            15.63,
            "Arctic/Longyearbyen",
            &backend,
        )
        .unwrap();
        assert!(sun.sunrise.is_none() && sun.sunset.is_none());
        assert!(sun.day_length.is_none());
        assert!(sun.solar_noon.is_some());
        assert_eq!(sun.is_polar_day, is_day);
        assert_eq!(sun.is_polar_night, !is_day);
        let json = serde_json::to_value(&sun).unwrap();
        assert!(json.get("sunrise").is_none() && json.get("day_length").is_none());
    }
}

#[test]
fn out_of_image_range_is_a_required_factory_error_not_an_empty_success() {
    let backend = backend();
    let factory = factory(&backend, &birth_data());
    let error = factory
        .next_return_from_year(&backend, 9998, "Solar")
        .unwrap_err();
    assert!(matches!(error, KerykeionError::ApplicationWithCause { .. }));
    assert_eq!(
        error.kind(),
        kerykeion_core::foundation::error::ErrorKind::Application
    );
    assert!(std::error::Error::source(&error).is_some());
    assert!(
        error
            .to_string()
            .contains("Solar return search stepped outside the available ephemeris date range"),
        "{error}"
    );
    let error =
        SunTimesFactory::from_date(9998, 1, 1, 41.9, 12.5, "Europe/Rome", &backend).unwrap_err();
    assert!(matches!(error, KerykeionError::ApplicationWithCause { .. }));
    assert_eq!(
        error.kind(),
        kerykeion_core::foundation::error::ErrorKind::Application
    );
    assert!(std::error::Error::source(&error).is_some());
    assert!(
        error.to_string().contains("failed to evaluate the Sun"),
        "{error}"
    );
}

#[test]
fn missing_or_corrupt_image_refuses_before_any_factory_can_run() {
    let dir = std::env::temp_dir().join(format!("kerykeion-leb-consumer-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let missing = dir.join("base_missing.leb2");
    assert!(matches!(
        LibEphemerisBackend::with_leb_file(missing),
        Err(KerykeionError::IoError { .. })
    ));
    let corrupt = dir.join("base_corrupt.leb2");
    std::fs::write(&corrupt, b"not an ephemeris image").unwrap();
    assert!(matches!(
        LibEphemerisBackend::with_leb_file(corrupt),
        Err(KerykeionError::BackendFailure(_))
    ));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn unavailable_eclipse_consumer_errors_instead_of_empty_results() {
    use kerykeion_core::sky::eclipses::{BackendEclipses, search_global};
    let backend = backend();
    let eclipses = BackendEclipses::new(&backend, ZodiacType::Tropical, None);
    // Services now exist; this date is outside the bound image. The
    // unavailable-data path must still fail, not return an empty success.
    let error = search_global(&eclipses, Some(9998), 1, ZodiacType::Tropical, None).unwrap_err();
    // The public search wraps ALL backend errors in its source-defined
    // search-failure category, preserving the concrete producer detail.
    assert!(matches!(error, KerykeionError::ApplicationWithCause { .. }));
    assert_eq!(
        error.kind(),
        kerykeion_core::foundation::error::ErrorKind::Application
    );
    assert!(std::error::Error::source(&error).is_some());
    assert!(
        error.to_string().contains("global solar eclipse"),
        "{error}"
    );
    assert!(
        error.to_string().contains("libephemeris backend"),
        "{error}"
    );
    assert!(!error.to_string().contains("wiring is pending"), "{error}");
}
