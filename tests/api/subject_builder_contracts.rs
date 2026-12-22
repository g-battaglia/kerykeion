//! Typed fluent setters at the normal civil, ISO and current builder routes.

use super::{HostIsoPaths, SyntheticBackend, input};
use kerykeion_core::backend::{EphemerisSource, HorizontalPosition, PrecisionClass, StarPosition};
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::models::NutationObliquity;
use kerykeion_core::foundation::systems::SiderealMode;
use kerykeion_core::subjects::location::{
    CitySearchQuery, DEFAULT_GEONAMES_USERNAME, GEONAMES_DEFAULT_USERNAME_WARNING,
    GeonamesTransport, OFFLINE_LOCATION_ERROR, TimezoneQuery, TransportError,
};
use kerykeion_core::{AstrologicalSubjectFactory, KerykeionError};
use serde_json::{Value, json};
use std::cell::Cell;

#[test]
fn civil_builder_consumes_replaced_seconds_and_explicit_fold_policy() {
    let zone = HostIsoPaths::new();
    let backend = SyntheticBackend::default();
    let factory = AstrologicalSubjectFactory::new(&backend);
    let civil = "2023-10-29T02:30:00".parse().unwrap();
    let build = || {
        factory
            .birth_data("Fold", civil)
            .online(false)
            .latitude(41.25)
            .longitude(12.5)
            .timezone("Scope/Zone")
            .active_points(input().active_points.unwrap())
            .host_timezone_paths(zone.paths.clone())
            .seconds(99)
            .seconds(17)
    };
    let earlier = build().is_dst(true);
    assert_eq!(backend.calls.get(), 0);
    let earlier = earlier.build().unwrap();
    let later = build().is_dst(false).build().unwrap();
    assert_eq!(
        earlier.iso_formatted_local_datetime,
        "2023-10-29T02:30:17+02:00"
    );
    assert_eq!(
        later.iso_formatted_local_datetime,
        "2023-10-29T02:30:17+01:00"
    );
    assert_eq!(
        earlier.iso_formatted_utc_datetime,
        "2023-10-29T00:30:17+00:00"
    );
    assert_eq!(
        later.iso_formatted_utc_datetime,
        "2023-10-29T01:30:17+00:00"
    );
    let calls = backend.calls.get();
    assert!(build().is_dst(true).is_dst(None).build().is_err());
    assert_eq!(backend.calls.get(), calls);
}

#[test]
fn builder_offline_gate_and_zero_day_ttl_preserve_the_selected_credential_and_nation() {
    struct Coordinates(Cell<usize>);
    impl GeonamesTransport for Coordinates {
        fn cache_namespace(&self) -> String {
            format!("rust_api:subject_builder_location:{}", std::process::id())
        }
        fn search_city(&self, _: &CitySearchQuery) -> Result<Value, TransportError> {
            panic!("coordinates-only birth lookup must not search city")
        }
        fn timezone_for(&self, query: &TimezoneQuery) -> Result<Value, TransportError> {
            assert_eq!(query.username, "fixture builder user");
            assert_eq!(query.lat, "41.25");
            assert_eq!(query.lng, "12.5");
            self.0.set(self.0.get() + 1);
            Ok(json!({"timezoneId": "Etc/UTC"}))
        }
    }
    let backend = SyntheticBackend::default();
    let coordinates = Coordinates(Cell::new(0));
    let factory = AstrologicalSubjectFactory::new(&backend).with_transport(&coordinates);
    let build = || {
        factory
            .birth_options(input())
            .latitude(41.25)
            .longitude(12.5)
            .timezone("")
            .geonames_username("first user")
            .geonames_username("fixture builder user")
            .nation("IT")
            .nation(String::from("FR"))
            .cache_expire_after_days(7)
            .cache_expire_after_days(0)
    };
    let offline = build().online(true).online(false);
    assert_eq!(coordinates.0.get(), 0);
    assert_eq!(backend.calls.get(), 0);
    assert!(matches!(
        offline.build(),
        Err(KerykeionError::InvalidDateTime(message)) if message == OFFLINE_LOCATION_ERROR
    ));
    assert_eq!(coordinates.0.get(), 0);
    assert_eq!(backend.calls.get(), 0);
    for _ in 0..2 {
        let result = build().online(false).online(true).build().unwrap();
        assert_eq!(result.tz_str, "Etc/UTC");
        assert_eq!(result.nation, "FR");
        assert_eq!((result.lat, result.lng), (41.25, 12.5));
    }
    assert_eq!(coordinates.0.get(), 2);
}

#[test]
fn builder_projects_custom_epoch_and_offset_and_captures_the_nakshatra_mode() {
    let backend = SyntheticBackend::default();
    let factory = AstrologicalSubjectFactory::new(&backend);
    let user = || {
        factory
            .birth_options(input())
            .zodiac(ZodiacType::Sidereal)
            .sidereal_mode(SiderealMode::User)
            .custom_ayanamsa_t0(2_451_544.5)
            .custom_ayanamsa_t0(2_451_545.25_f64)
            .custom_ayanamsa_ayan_t0(-2.5)
            .custom_ayanamsa_ayan_t0(-1.125_f64)
    };
    let subject = user().build().unwrap();
    assert_eq!(
        subject.custom_ayanamsa_t0.unwrap().to_bits(),
        2_451_545.25_f64.to_bits()
    );
    assert_eq!(
        subject.custom_ayanamsa_ayan_t0.unwrap().to_bits(),
        (-1.125_f64).to_bits()
    );
    assert_eq!(subject.sidereal_mode, Some(SiderealMode::User));

    let calls = backend.calls.get();
    for refused in [
        user().custom_ayanamsa_t0(None).build(),
        user().custom_ayanamsa_ayan_t0(None).build(),
    ] {
        assert!(matches!(
            refused,
            Err(KerykeionError::InvalidConfiguration(message))
                if message.contains("Sidereal mode 'USER' requires both")
        ));
    }
    assert_eq!(backend.calls.get(), calls);

    let mansion = || {
        factory
            .birth_options(input())
            .nakshatra(true)
            .nakshatra_ayanamsa(SiderealMode::Raman)
    };
    let rotated = mansion().build().unwrap();
    assert_eq!(rotated.nakshatra_ayanamsa, Some(SiderealMode::Raman));
    assert_eq!(rotated.nakshatra_ayanamsa_value, Some(24.0));
    let unchanged = mansion().nakshatra_ayanamsa(None).build().unwrap();
    assert_eq!(unchanged.nakshatra_ayanamsa, None);
    assert_eq!(unchanged.nakshatra_ayanamsa_value, None);
}

#[test]
fn builder_selects_star_catalog_horizon_and_nutation_without_implicit_enrichment() {
    let words = NutationObliquity {
        true_obliquity: 23.4375,
        mean_obliquity: 23.46875,
        nutation_longitude: -0.015625,
        nutation_obliquity: -0.03125,
    };
    let backend = SyntheticBackend {
        horizontal_fixture: Some(HorizontalPosition {
            azimuth: 175.125,
            altitude: -18.5,
        }),
        nutation_fixture: Some(words.clone()),
        star_fixture: Some(StarPosition {
            name: "Canonical catalog fixture".into(),
            longitude: 230.5,
            latitude: 1.5,
            speed: 0.00025,
            declination: 8.0,
            magnitude: Some(1.25),
            source: EphemerisSource::Analytical,
            precision_class: PrecisionClass::Analytical,
            source_is_requested: true,
        }),
        ..SyntheticBackend::default()
    };
    let factory = AstrologicalSubjectFactory::new(&backend);
    let first = factory
        .birth_options(input())
        .active_fixed_stars(["unread"])
        .active_fixed_stars(std::iter::empty::<&str>())
        .local_space(true)
        .local_space(false)
        .nutation(true)
        .nutation(false)
        .build()
        .unwrap();
    assert!(first.fixed_stars.is_empty());
    assert!(backend.star_queries.borrow().is_empty());
    assert_eq!(first.sun.as_ref().unwrap().azimuth, None);
    assert_eq!(first.sun.as_ref().unwrap().altitude_above_horizon, None);
    assert_eq!(first.nutation, None);

    let request = [" Alpha_Centauri ", "alpha-centauri", " ", "Regulus"].map(str::to_owned);
    let requested = factory
        .birth_options(input())
        .active_fixed_stars(request.iter().map(String::as_str))
        .local_space(true)
        .nutation(true);
    drop(request);
    assert!(backend.star_queries.borrow().is_empty());
    let complete = requested.build().unwrap();
    assert_eq!(
        *backend.star_queries.borrow(),
        ["Alpha Centauri", "Regulus"]
    );
    assert_eq!(
        complete
            .fixed_stars
            .iter()
            .map(|point| point.name.as_str())
            .collect::<Vec<_>>(),
        ["Alpha_Centauri", "Regulus"]
    );
    for point in complete.sun.iter().chain(&complete.fixed_stars) {
        assert_eq!(point.azimuth, Some(175.125));
        assert_eq!(point.altitude_above_horizon, Some(-18.5));
    }
    assert_eq!(complete.nutation, Some(words));
}

#[test]
fn builder_warning_suppression_is_local_to_geonames_diagnostic() {
    const CHILD: &str = "KERYKEION_RUST_API_SUBJECT_BUILDER_WARNING_CHILD";
    if std::env::var_os(CHILD).is_none() {
        // The Rust global log sink is process-wide. A filtered child isolates
        // capture from tests that install their own log sink.
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg("subject_builder_contracts::builder_warning_suppression_is_local_to_geonames_diagnostic")
            .arg("--nocapture")
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(stdout.contains("1 passed"));
        return;
    }

    struct WarningCounter;
    static WARNINGS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    impl log::Log for WarningCounter {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.level() == log::Level::Warn
        }
        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata())
                && record.args().to_string() == GEONAMES_DEFAULT_USERNAME_WARNING
            {
                WARNINGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
        fn flush(&self) {}
    }
    log::set_logger(&WarningCounter).unwrap();
    log::set_max_level(log::LevelFilter::Warn);

    struct Refusal(Cell<usize>);
    impl GeonamesTransport for Refusal {
        fn cache_namespace(&self) -> String {
            format!("rust_api:subject_builder_warning:{}", std::process::id())
        }
        fn search_city(&self, _: &CitySearchQuery) -> Result<Value, TransportError> {
            panic!("coordinates-only current request must not search city")
        }
        fn timezone_for(&self, query: &TimezoneQuery) -> Result<Value, TransportError> {
            assert_eq!(query.username, DEFAULT_GEONAMES_USERNAME);
            self.0.set(self.0.get() + 1);
            Err(TransportError::new("fixture timezone refusal"))
        }
    }

    let backend = SyntheticBackend::default();
    let transport = Refusal(Cell::new(0));
    let factory = AstrologicalSubjectFactory::new(&backend).with_transport(&transport);
    let instant = "2023-10-29T01:30:17Z".parse().unwrap();
    for (suppress, expected) in [(true, 0), (false, 1)] {
        let error = factory
            .current_time_at("Current", instant)
            .latitude(41.25)
            .longitude(12.5)
            .geonames_username(DEFAULT_GEONAMES_USERNAME)
            .suppress_geonames_warning(suppress)
            .build()
            .unwrap_err();
        assert!(
            matches!(error, KerykeionError::NetworkError(message) if message == "GeoNames request failed: fixture timezone refusal")
        );
        assert_eq!(
            WARNINGS.load(std::sync::atomic::Ordering::Relaxed),
            expected
        );
    }
    assert_eq!(transport.0.get(), 2);
    assert_eq!(backend.calls.get(), 0);
}
