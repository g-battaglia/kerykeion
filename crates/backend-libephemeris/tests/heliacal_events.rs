//! Real sealed-LEB heliacal adapter and public consumer checks.
//!
//! Fixed requests, no oracle vectors or external accuracy claim. Serving
//! failures must not be downgraded to an empty window; recognized no-events
//! keep the source's separate absence path. No downloads, data skips or engine
//! substitution. The migration coverage record identifies source/data/pins.

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::session::{HeliacalObservingConditions, RawHeliacalObservation};
use kerykeion_core::backend::{
    HeliacalAtmosphere, HeliacalEventKind, HeliacalObserver, HeliacalService, HeliacalViewer,
};
use kerykeion_core::sky::eclipses::january_first_jd;
use kerykeion_core::sky::heliacal::HeliacalObservation;
use kerykeion_core::sky::heliacal::{BackendHeliacal, next_heliacal_rising, search_events};

fn backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_default_leb_file()
        .expect("heliacal tests require configured real LEB data")
}

/// Keep coverage-error checks independent of a wider configured default tier.
fn bounded_base_backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_leb_file(native_context::core_file())
        .expect("coverage failures require the selected existing Base image")
}

fn observer() -> HeliacalObserver {
    HeliacalObserver {
        longitude: 12.4964,
        latitude: 41.9028,
        altitude_m: 50.0,
    }
}
fn atmosphere() -> HeliacalAtmosphere {
    HeliacalAtmosphere {
        pressure_mbar: 1013.25,
        temperature_c: 15.0,
        humidity_pct: 40.0,
        extinction: 0.2,
    }
}
fn viewer() -> HeliacalViewer {
    HeliacalViewer {
        age_years: 36.0,
        snellen_ratio: 1.0,
        binocular: 0.0,
        magnification: 0.0,
        aperture_mm: 0.0,
        transmission: 0.0,
    }
}

#[test]
fn venus_rising_is_a_positive_forward_instant() {
    let backend = backend();
    let start = january_first_jd(2023);
    let found = backend
        .next_heliacal_event(
            start,
            "Venus",
            HeliacalEventKind::Rising,
            observer(),
            atmosphere(),
            viewer(),
        )
        .unwrap()
        .unwrap();
    assert!(found.is_finite() && found >= start);
}

#[test]
fn mercury_evening_first_and_morning_last_are_served() {
    let backend = backend();
    let start = january_first_jd(2023);
    for event in [
        HeliacalEventKind::EveningFirst,
        HeliacalEventKind::MorningLast,
    ] {
        let found = backend
            .next_heliacal_event(start, "Mercury", event, observer(), atmosphere(), viewer())
            .unwrap()
            .unwrap();
        assert!(found.is_finite() && found >= start);
    }
}

#[test]
fn mars_setting_has_a_positive_forward_instant() {
    let backend = backend();
    let start = january_first_jd(2023);
    let found = backend
        .next_heliacal_event(
            start,
            "Mars",
            HeliacalEventKind::Setting,
            observer(),
            atmosphere(),
            viewer(),
        )
        .unwrap()
        .unwrap();
    assert!(found.is_finite() && found >= start);
}

#[test]
fn recognized_star_and_unknown_star_keep_distinct_paths() {
    let backend = backend();
    let start = january_first_jd(2023);
    let found = backend
        .next_heliacal_event(
            start,
            "Sirius",
            HeliacalEventKind::Rising,
            observer(),
            atmosphere(),
            viewer(),
        )
        .unwrap()
        .unwrap();
    assert!(found.is_finite() && found >= start);
    assert_eq!(
        backend
            .next_heliacal_event(
                start,
                "DefinitelyNotARealStar",
                HeliacalEventKind::Rising,
                observer(),
                atmosphere(),
                viewer()
            )
            .unwrap(),
        None
    );
}

#[test]
fn required_failures_do_not_become_benign_no_events() {
    let backend = bounded_base_backend();
    for jd in [f64::NAN, january_first_jd(9998)] {
        assert!(
            backend
                .next_heliacal_event(
                    jd,
                    "Venus",
                    HeliacalEventKind::Rising,
                    observer(),
                    atmosphere(),
                    viewer()
                )
                .is_err()
        );
    }
    let mut bad = observer();
    bad.latitude = f64::NAN;
    assert!(
        backend
            .next_heliacal_event(
                january_first_jd(2023),
                "Venus",
                HeliacalEventKind::Rising,
                bad,
                atmosphere(),
                viewer()
            )
            .is_err()
    );
    let mut bad_atmo = atmosphere();
    bad_atmo.pressure_mbar = f64::NAN;
    assert!(
        backend
            .next_heliacal_event(
                january_first_jd(2023),
                "Venus",
                HeliacalEventKind::Rising,
                observer(),
                bad_atmo,
                viewer()
            )
            .is_err()
    );
}

#[test]
fn public_rising_factory_preserves_name_date_and_no_event_message() {
    let backend = backend();
    let provider = BackendHeliacal::new(&backend);
    let start = january_first_jd(2023);
    let found = next_heliacal_rising(
        &provider,
        start,
        "Venus",
        HeliacalObservation {
            geopos: Some(&[12.4964, 41.9028, 50.0]),
            ..HeliacalObservation::default()
        },
    )
    .unwrap();
    assert_eq!(found.planet_name, "Venus");
    assert!(found.julian_day >= start && !found.datestamp.contains('T'));
    let error = next_heliacal_rising(
        &provider,
        start,
        "DefinitelyNotARealStar",
        HeliacalObservation {
            geopos: Some(&[12.4964, 41.9028, 50.0]),
            ..HeliacalObservation::default()
        },
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("No heliacal rising found"),
        "{error}"
    );
    for name in ["Sun", "Moon", "3", ""] {
        let error = next_heliacal_rising(
            &provider,
            start,
            name,
            HeliacalObservation {
                geopos: Some(&[12.4964, 41.9028, 50.0]),
                ..HeliacalObservation::default()
            },
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("No heliacal rising found"),
            "{name}: {error}"
        );
    }
    let bounded_backend = bounded_base_backend();
    let bounded_provider = BackendHeliacal::new(&bounded_backend);
    let error = next_heliacal_rising(
        &bounded_provider,
        january_first_jd(9998),
        "Venus",
        HeliacalObservation {
            geopos: Some(&[12.4964, 41.9028, 50.0]),
            ..HeliacalObservation::default()
        },
    )
    .unwrap_err();
    assert!(error.to_string().contains("could not complete"), "{error}");
}

#[test]
fn public_merge_orders_two_real_mercury_events_and_json_roundtrip() {
    let backend = backend();
    let provider = BackendHeliacal::new(&backend);
    let found = search_events(
        &provider,
        january_first_jd(2023),
        2,
        Some(&["Mercury"]),
        Some(&[3, 4]),
        HeliacalObservation {
            geopos: Some(&[12.4964, 41.9028, 50.0]),
            ..HeliacalObservation::default()
        },
    )
    .unwrap();
    assert_eq!(found.len(), 2);
    assert!(found[0].julian_day <= found[1].julian_day);
    let encoded = serde_json::to_vec(&found).unwrap();
    let decoded: Vec<kerykeion_core::sky::heliacal::HeliacalEvent> =
        serde_json::from_slice(&encoded).unwrap();
    assert_eq!(found, decoded);
}

mod support;
pub use support::native_context;

/// Bind the same physical image and public configuration on both sides. A
/// discovery label is not a filename and no different provider is admitted.
fn raw_native_pair(configured: bool) -> (LibEphemerisBackend, libephemeris_core::native::Session) {
    let path = native_context::core_file();
    let mut backend = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    let mut context = native_context::bound_context([path]);
    if configured {
        let mode = libephemeris_core::constants::SIDM_LAHIRI;
        backend.set_sid_mode(mode, 0.0, 0.0);
        backend.set_topo(-70.0, -33.0, 1200.0);
        let _ = context.set_sidereal_mode(mode, 0.0, 0.0);
        context
            .set_observer(libephemeris_core::context::Observer::new(-70.0, -33.0, 1200.0).unwrap());
    }
    (
        backend,
        libephemeris_core::native::Session::from_context(context),
    )
}

fn same_raw_words(actual: &[f64], expected: &[f64]) {
    assert!(
        actual.len() == expected.len()
            && actual
                .iter()
                .zip(expected)
                .all(|(a, b)| a.to_bits() == b.to_bits()),
        "raw native result words differ"
    );
}

#[test]
fn raw_heliacal_search_matches_complete_native_session() {
    let day = 2_460_310.5;
    let site = [12.5, 41.9, 0.0];
    let viewer = [36.0, 1.0, 0.0, 1.0, 10.0, 0.8];
    for (configured, name, body, event, flags, pressure) in [
        (false, "Venus", 3, HeliacalEventKind::Rising, 0, 1013.25),
        (false, "Venus", 3, HeliacalEventKind::Rising, 1024, 0.0),
        (
            true,
            "Mercury",
            2,
            HeliacalEventKind::EveningFirst,
            2,
            1013.25,
        ),
        (
            false,
            "Sirius",
            1_000_001,
            HeliacalEventKind::Rising,
            0,
            1013.25,
        ),
    ] {
        let (backend, session) = raw_native_pair(configured);
        let air = [pressure, 15.0, 40.0, 0.0];
        let expected = session
            .native_heliacal_ut(day, site, air, &viewer, name, event.raw_value(), flags)
            .expect("complete native heliacal request must complete");
        let atmosphere = HeliacalAtmosphere {
            pressure_mbar: pressure,
            temperature_c: air[1],
            humidity_pct: air[2],
            extinction: air[3],
        };
        let observer = HeliacalObserver {
            longitude: site[0],
            latitude: site[1],
            altitude_m: site[2],
        };
        let actual = backend
            .heliacal_ut_raw(
                day,
                name,
                None,
                event,
                HeliacalObservingConditions {
                    observer,
                    atmosphere,
                    viewer_words: &viewer,
                },
                flags,
            )
            .unwrap()
            .expect("the native event must remain present");
        same_raw_words(&[actual.0, actual.1, actual.2], &expected);
        // Planets have an independent numeric-object entry. Catalog names
        // keep their native resolved identity rather than an invented alias.
        if body < 1_000_000 {
            let actual = backend
                .heliacal_ut_raw(
                    day,
                    name,
                    Some(body),
                    event,
                    HeliacalObservingConditions {
                        observer,
                        atmosphere,
                        viewer_words: &viewer,
                    },
                    flags,
                )
                .unwrap()
                .expect("the numeric event must remain present");
            same_raw_words(&[actual.0, actual.1, actual.2], &expected);
        }
    }
}

#[test]
fn raw_heliacal_phenomena_match_the_same_native_session() {
    let day = 2_460_310.5;
    let site = [12.5, 41.9, 0.0];
    let air = [1013.25, 15.0, 40.0, 0.0];
    let viewer = [36.0, 1.0, 0.0, 1.0, 10.0, 0.8];
    for (configured, name, event) in [
        (false, "Venus", 1),
        (false, "Moon", 3),
        (false, "Sun", 1),
        (false, "Sirius", 1),
        (true, "Venus", 1),
    ] {
        let (backend, session) = raw_native_pair(configured);
        // The public phenomena operation admits the Sun, unlike a heliacal
        // rising/setting search. Use the same operation-specific admission as
        // the binding before comparing the two native result buffers.
        use kerykeion_core::backend::events::heliacal::{Operation, object};
        let body = object(
            Operation::Phenomena,
            name,
            kerykeion_backend_libephemeris::heliacal_object_number(name).unwrap(),
        )
        .unwrap();
        let expected = session.native_heliacal_pheno_ut(day, site, air, &viewer, name, event, 2);
        let actual = backend.heliacal_pheno_ut_raw(
            day,
            name,
            body,
            event,
            RawHeliacalObservation {
                geopos: site,
                atmosphere: air,
                viewer: &viewer,
            },
            2,
        );
        let (Ok(expected), Ok(actual)) = (expected, actual) else {
            panic!("admitted raw phenomena input did not complete on both native paths");
        };
        same_raw_words(&actual, &expected);
    }
}

#[test]
fn raw_visibility_matches_the_same_native_session() {
    let site = [12.5, 41.9, 0.0];
    let air = [1013.25, 15.0, 40.0, 0.0];
    let viewer = [36.0, 1.0, 0.0, 1.0, 10.0, 0.8];
    let compare = |configured, day, name: &str, body, flags| {
        let (backend, session) = raw_native_pair(configured);
        let expected = session.vis_limit_mag(day, site, air, &viewer, name, flags);
        let actual = backend.vis_limit_mag_raw(
            day,
            name,
            body,
            RawHeliacalObservation {
                geopos: site,
                atmosphere: air,
                viewer: &viewer,
            },
            flags,
        );
        let (Ok((expected_status, expected)), Ok((actual_status, actual))) = (expected, actual)
        else {
            panic!("admitted raw visibility input did not complete on both native paths");
        };
        assert!(
            actual_status.to_bits() == expected_status.to_bits(),
            "native visibility status differs"
        );
        same_raw_words(&actual, &expected);
    };
    for (name, body) in [("Venus", Some(3)), ("Moon", Some(1)), ("Sirius", None)] {
        for quarter in 0..4 {
            compare(false, 2_460_310.5 + f64::from(quarter) / 4.0, name, body, 2);
        }
    }
    for flags in [4, 2 | 512, 2 | 4096, 2 | 8192] {
        compare(false, 2_460_310.75, "Venus", Some(3), flags);
    }
    compare(true, 2_460_310.75, "Venus", Some(3), 2);
}

#[test]
fn raw_heliacal_public_refusals_keep_native_variant_and_complete_display() {
    use kerykeion_backend_libephemeris::{RawHeliacalError, RawVisibilityError};
    use libephemeris_core::errors::Error;
    let day = 2_460_310.5;
    let site = [12.5, 41.9, 0.0];
    let air = [1013.25, 15.0, 40.0, 0.0];
    let viewer = [36.0, 1.0, 0.0, 1.0, 10.0, 0.8];
    let (backend, session) = raw_native_pair(false);
    for (name, event) in [("Venus", 0), ("DefinitelyNotARealStar", 1)] {
        let expected = session.native_heliacal_pheno_ut(day, site, air, &viewer, name, event, 2);
        let actual = backend.heliacal_pheno_ut_raw(
            day,
            name,
            3,
            event,
            RawHeliacalObservation {
                geopos: site,
                atmosphere: air,
                viewer: &viewer,
            },
            2,
        );
        let (Err(expected), Err(RawHeliacalError::Public(actual))) = (expected, actual) else {
            panic!("heliacal public refusal lost its typed public carrier");
        };
        assert!(matches!(
            expected,
            Error::InvalidEclipseSearch {
                entry: "heliacal_ut",
                ..
            }
        ));
        assert!(
            actual == expected.to_string(),
            "heliacal public display changed"
        );
    }
    for (name, body) in [("", None), ("Sun", Some(0))] {
        let expected = session.vis_limit_mag(day, site, air, &viewer, name, 2);
        let actual = backend.vis_limit_mag_raw(
            day,
            name,
            body,
            RawHeliacalObservation {
                geopos: site,
                atmosphere: air,
                viewer: &viewer,
            },
            2,
        );
        let (Err(expected), Err(RawVisibilityError::Public(actual))) = (expected, actual) else {
            panic!("visibility public refusal lost its typed public carrier");
        };
        assert!(matches!(
            expected,
            Error::InvalidEclipseSearch {
                entry: "vis_limit_mag",
                ..
            }
        ));
        assert!(
            actual == expected.to_string(),
            "visibility public display changed"
        );
    }
}
