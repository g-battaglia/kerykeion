//! Real LEB eclipse adapter and consumer checks (no external oracle).
//!
//! Fixed inputs, sealed local data, no downloads/skips/engine fallback. These
//! tests prove wiring, attribute shape, chronology, optional-field behavior
//! and same-engine invariants, NOT astronomical accuracy. Engine revision,
//! image hash and Python mappings are in the migration coverage record.

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::{EclipseSearchService, LocalEclipseService, LunarEclipseKind};
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::systems::SiderealMode;
use kerykeion_core::sky::eclipses::{
    BackendEclipses, january_first_jd, search_from_location, search_global,
};

/// Require configured real data, never skip or switch engines.
fn backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_default_leb_file()
        .expect("real eclipse tests require the configured LEB image")
}

#[test]
fn global_searches_are_forward_and_resume_without_duplicates() {
    let backend = backend();
    let start = january_first_jd(2023);
    let solar = backend.next_solar_eclipse(start).unwrap().unwrap();
    let lunar = backend.next_lunar_eclipse(start).unwrap().unwrap();
    assert!(solar.time_maximum_jd > start && solar.time_maximum_jd < start + 366.0);
    assert!(lunar.time_maximum_jd > start && lunar.time_maximum_jd < start + 366.0);
    let solar_next = backend
        .next_solar_eclipse(solar.time_maximum_jd + 10.0)
        .unwrap()
        .unwrap();
    let lunar_next = backend
        .next_lunar_eclipse(lunar.time_maximum_jd + 10.0)
        .unwrap()
        .unwrap();
    assert!(solar_next.time_maximum_jd > solar.time_maximum_jd + 10.0);
    assert!(lunar_next.time_maximum_jd > lunar.time_maximum_jd + 10.0);
}

#[test]
fn lunar_how_keeps_penumbral_only_zero_and_signed_off_eclipse_attributes() {
    let backend = backend();
    let lunar = backend
        .next_lunar_eclipse(january_first_jd(2023))
        .unwrap()
        .unwrap();
    assert_eq!(lunar.kind, LunarEclipseKind::Penumbral);
    let (umbral, penumbral) = backend
        .lunar_eclipse_magnitudes(lunar.time_maximum_jd)
        .unwrap();
    // Pinned how initializes umbral to zero for a penumbral event.
    // The signed channel is penumbral away from an eclipse.
    assert_eq!(umbral, 0.0);
    assert!(
        penumbral.is_finite() && penumbral > 0.0,
        "penumbral {penumbral}"
    );
    let (_, off_eclipse_pen) = backend
        .lunar_eclipse_magnitudes(january_first_jd(2023))
        .unwrap();
    assert!(
        off_eclipse_pen < 0.0,
        "off-eclipse penumbral {off_eclipse_pen}"
    );
}

#[test]
fn local_solar_observer_attributes_are_not_swapped() {
    let backend = backend();
    let start = january_first_jd(2023);
    let event = backend
        .next_solar_eclipse_local(start, 29.42, -98.49)
        .unwrap()
        .unwrap();
    assert!(event.time_maximum_jd > start && event.time_maximum_jd < start + 366.0);
    assert!(event.magnitude.is_finite() && event.magnitude > 0.0);
    assert!((0.0..=1.0).contains(&event.obscuration));
    assert!((-90.0..=90.0).contains(&event.sun_altitude));
}

#[test]
fn local_lunar_magnitudes_match_the_reported_instant_not_global_maximum() {
    let backend = backend();
    let start = january_first_jd(2023);
    let event = backend
        .next_lunar_eclipse_local(start, 41.9, 12.5)
        .unwrap()
        .unwrap();
    assert!(event.time_maximum_jd > start);
    let (umbral, penumbral) = backend
        .lunar_eclipse_magnitudes(event.time_maximum_jd)
        .unwrap();
    assert_eq!(event.magnitude_umbral, umbral);
    assert_eq!(event.magnitude_penumbral, penumbral);
}

#[test]
fn global_factory_serves_two_ordered_events_of_each_kind_and_json_roundtrip() {
    let backend = backend();
    let provider = BackendEclipses::new(&backend, ZodiacType::Tropical, None);
    let found = search_global(&provider, Some(2023), 2, ZodiacType::Tropical, None).unwrap();
    assert_eq!(found.solar_eclipses.len(), 2);
    assert_eq!(found.lunar_eclipses.len(), 2);
    assert!(found.latitude.is_none() && found.longitude.is_none());
    assert!(found.solar_eclipses[0].maximum_jd < found.solar_eclipses[1].maximum_jd);
    assert!(found.lunar_eclipses[0].maximum_jd < found.lunar_eclipses[1].maximum_jd);
    for event in &found.solar_eclipses {
        assert!(event.magnitude.is_none() && event.obscuration.is_none());
        assert!(event.sun_altitude.is_none());
        assert!(event.sign.is_some() && event.degree.is_some());
        assert!(event.inex.is_none());
        assert!(event.gamma.is_some_and(f64::is_finite));
        assert_eq!(
            event.saros,
            backend
                .solar_eclipse_saros(event.maximum_jd)
                .unwrap()
                .map(i64::from)
        );
        assert!(event.duration_minutes.is_none_or(|minutes| minutes > 0.0));
    }
    for event in &found.lunar_eclipses {
        assert!(event.magnitude_umbral.is_some() && event.magnitude_penumbral.is_some());
        assert!(event.sign.is_some() && event.degree.is_some());
        assert!(event.inex.is_none());
        assert_eq!(
            event.saros,
            backend
                .lunar_eclipse_saros(event.maximum_jd)
                .unwrap()
                .map(i64::from)
        );
    }
    let bytes = serde_json::to_vec(&found).unwrap();
    let decoded: kerykeion_core::sky::eclipses::EclipseSearchResult =
        serde_json::from_slice(&bytes).unwrap();
    assert_eq!(decoded, found);
}

#[test]
fn local_factory_keeps_geometry_fields_and_omits_global_gamma_duration() {
    let backend = backend();
    let provider = BackendEclipses::new(&backend, ZodiacType::Tropical, None);
    let found = search_from_location(
        &provider,
        29.42,
        -98.49,
        Some(2023),
        1,
        ZodiacType::Tropical,
        None,
    )
    .unwrap();
    assert_eq!(found.latitude, Some(29.42));
    assert_eq!(found.longitude, Some(-98.49));
    let solar = &found.solar_eclipses[0];
    assert!(
        solar.magnitude.is_some() && solar.obscuration.is_some() && solar.sun_altitude.is_some()
    );
    assert!(solar.gamma.is_none() && solar.duration_minutes.is_none());
    assert!(found.lunar_eclipses[0].magnitude_penumbral.is_some());
}

#[test]
fn sidereal_zodiac_changes_reported_longitudes_not_eclipse_times() {
    let backend = backend();
    let tropical = BackendEclipses::new(&backend, ZodiacType::Tropical, None);
    let sidereal = BackendEclipses::new(&backend, ZodiacType::Sidereal, Some(SiderealMode::Lahiri));
    let trop = search_global(&tropical, Some(2023), 1, ZodiacType::Tropical, None).unwrap();
    let sid = search_global(
        &sidereal,
        Some(2023),
        1,
        ZodiacType::Sidereal,
        Some(SiderealMode::Lahiri),
    )
    .unwrap();
    assert_eq!(
        trop.solar_eclipses[0].maximum_jd,
        sid.solar_eclipses[0].maximum_jd
    );
    assert_eq!(
        trop.lunar_eclipses[0].maximum_jd,
        sid.lunar_eclipses[0].maximum_jd
    );
    assert_ne!(
        (
            trop.solar_eclipses[0].sign.as_deref(),
            trop.solar_eclipses[0].degree
        ),
        (
            sid.solar_eclipses[0].sign.as_deref(),
            sid.solar_eclipses[0].degree
        )
    );
}

#[test]
fn invalid_or_uncovered_searches_are_errors_never_empty_successes() {
    // Wider configured defaults may legitimately cover the requested epoch.
    let backend = LibEphemerisBackend::with_leb_file(native_context::core_file()).unwrap();
    for jd in [f64::NAN, f64::INFINITY, january_first_jd(9998)] {
        assert!(backend.next_solar_eclipse(jd).is_err());
        assert!(backend.next_lunar_eclipse(jd).is_err());
        assert!(backend.lunar_eclipse_magnitudes(jd).is_err());
    }
    let start = january_first_jd(2023);
    // Producer constructor validates finiteness; the public factory owns
    // coordinate range checks, rather than narrowing the lower-level API.
    for (latitude, longitude) in [(f64::INFINITY, 0.0), (0.0, f64::NAN), (f64::NAN, 0.0)] {
        assert!(
            backend
                .next_solar_eclipse_local(start, latitude, longitude)
                .is_err()
        );
        assert!(
            backend
                .next_lunar_eclipse_local(start, latitude, longitude)
                .is_err()
        );
    }
    let provider = BackendEclipses::new(&backend, ZodiacType::Tropical, None);
    for (latitude, longitude) in [(91.0, 0.0), (0.0, 181.0)] {
        assert!(matches!(
            search_from_location(
                &provider,
                latitude,
                longitude,
                Some(2023),
                1,
                ZodiacType::Tropical,
                None
            ),
            Err(kerykeion_core::KerykeionError::InvalidCoordinates(_))
        ));
    }
    assert!(search_global(&provider, Some(9998), 1, ZodiacType::Tropical, None).is_err());
}

mod support;
pub use support::native_context;
