//! Real sealed-LEB lunar occultation wiring and consumer checks.
//!
//! Structural/self-consistency evidence only, no oracle vectors or numerical
//! acceptance. Missing/corrupt data fails rather than skips or changes engine.

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::OccultationService;
use kerykeion_core::backend::session::RawOccultationQuery;
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::sky::eclipses::january_first_jd;
use kerykeion_core::sky::occultations::{
    BackendOccultations, Occultation, OccultedBody, search_global, search_local,
};

fn backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_default_leb_file()
        .expect("occultations require configured real LEB data")
}

#[test]
fn global_venus_walk_is_forward_and_resumes_past_the_event() {
    let backend = backend();
    let start = january_first_jd(2023);
    let first = backend
        .next_occultation_global(start, BodyId(3))
        .unwrap()
        .unwrap();
    assert!(first.time_maximum_jd > start);
    let second = backend
        .next_occultation_global(first.time_maximum_jd + 1.0, BodyId(3))
        .unwrap()
        .unwrap();
    assert!(second.time_maximum_jd > first.time_maximum_jd + 1.0);
}

#[test]
fn local_san_antonio_venus_walk_returns_a_real_event() {
    let backend = backend();
    let start = january_first_jd(2023);
    let found = backend
        .next_occultation_local(start, BodyId(3), 29.42, -98.49)
        .unwrap()
        .unwrap();
    assert!(found.time_maximum_jd.is_finite() && found.time_maximum_jd > start);
}

#[test]
fn factory_global_order_names_and_json_roundtrip_are_preserved() {
    let backend = backend();
    let provider = BackendOccultations::new(&backend);
    let events = search_global(
        &provider,
        january_first_jd(2023),
        &OccultedBody::from("Venus"),
        2,
    )
    .unwrap();
    assert_eq!(events.len(), 2);
    assert!(events[0].maximum_jd < events[1].maximum_jd);
    for event in &events {
        assert_eq!(event.planet_name, "Venus");
        assert!(!event.occultation_type.is_empty() && event.datestamp.contains('T'));
    }
    let encoded = serde_json::to_vec(&events).unwrap();
    let decoded: Vec<Occultation> = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(decoded, events);
}

#[test]
fn factory_local_keeps_source_shape() {
    let backend = backend();
    let provider = BackendOccultations::new(&backend);
    let events = search_local(
        &provider,
        january_first_jd(2023),
        &OccultedBody::from("Venus"),
        29.42,
        -98.49,
        1,
    )
    .unwrap();
    assert_eq!(events.len(), 1);
    let encoded = serde_json::to_value(&events[0]).unwrap();
    assert_eq!(encoded.as_object().unwrap().len(), 4);
    assert!(encoded.get("source").is_none() && encoded.get("contacts").is_none());
}

#[test]
fn invalid_body_observer_and_uncovered_epochs_error_explicitly() {
    // Wider configured defaults may legitimately cover the requested epoch.
    let backend = LibEphemerisBackend::with_leb_file(native_context::core_file()).unwrap();
    let start = january_first_jd(2023);
    assert!(backend.next_occultation_global(start, BodyId(999)).is_err());
    assert!(backend.next_occultation_global(start, BodyId(1)).is_err());
    assert!(
        backend
            .next_occultation_local(start, BodyId(3), f64::NAN, 0.0)
            .is_err()
    );
    for jd in [f64::NAN, january_first_jd(9998)] {
        assert!(backend.next_occultation_global(jd, BodyId(3)).is_err());
        assert!(
            backend
                .next_occultation_local(jd, BodyId(3), 29.42, -98.49)
                .is_err()
        );
    }
    let provider = BackendOccultations::new(&backend);
    assert!(search_local(&provider, start, &OccultedBody::from("Venus"), 91.0, 0.0, 1).is_err());
    assert!(search_global(&provider, start, &OccultedBody::from("Mean_Node"), 1).is_err());
}

mod support;
pub use support::native_context;

fn raw_native_pair() -> (LibEphemerisBackend, libephemeris_core::api::Session) {
    let path = native_context::core_file();
    let backend = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    let context = native_context::bound_context([path]);
    (backend, context.primary_session_builder().build().unwrap())
}

fn same_raw_words(actual: &[f64], expected: &[f64]) {
    assert!(
        actual.len() == expected.len()
            && actual
                .iter()
                .zip(expected)
                .all(|(a, b)| a.to_bits() == b.to_bits()),
        "raw occultation words differ from the native Session"
    );
}

#[test]
fn raw_global_occultation_matches_the_same_native_target_session() {
    use libephemeris_core::api::Target as EventTarget;
    use libephemeris_core::constants::ECL_ONE_TRY;
    let (backend, session) = raw_native_pair();
    let day = 2_460_310.5;
    for (body, name) in [(3, None), (5, None), (0, Some("Regulus"))] {
        let target = match name {
            Some(name) => EventTarget::Star(name.to_owned()),
            None => EventTarget::Body(body),
        };
        for (backward, one_try) in [(false, false), (false, true), (true, true)] {
            let control = i32::from(backward) | if one_try { ECL_ONE_TRY } else { 0 };
            let expected = session
                .lun_occult_when_glob(day, &target, 2, 0, control)
                .map(|result| (result.status, result.times));
            let actual = backend.lun_occult_when_glob_raw(
                RawOccultationQuery {
                    julian_day: day,
                    body,
                    star_name: name,
                    flags: 2,
                    backward,
                    one_try,
                },
                0,
            );
            let (Ok((expected_status, expected)), Ok((actual_status, actual))) = (expected, actual)
            else {
                panic!("admitted global occultation request did not complete on both native paths");
            };
            assert_eq!(actual_status, expected_status);
            same_raw_words(&actual, &expected);
        }
    }
}

#[test]
fn raw_occultation_geography_matches_the_same_native_target_session() {
    use libephemeris_core::api::Target as EventTarget;
    let (backend, session) = raw_native_pair();
    for (body, name) in [(3, None), (5, None), (0, Some("Regulus"))] {
        let target = match name {
            Some(name) => EventTarget::Star(name.to_owned()),
            None => EventTarget::Body(body),
        };
        // The native maximum is input to both geography calls, never a stored
        // reference or a maximum reconstructed by the consumer.
        let event = session
            .lun_occult_when_glob(2_460_310.5, &target, 2, 0, 0)
            .map(|result| (result.status, result.times));
        let Ok((_, event)) = event else {
            panic!("native global seed did not supply the geography input");
        };
        let expected = session
            .lun_occult_where(event[0], &target, 2)
            .map(|result| (result.status, result.geography, result.attributes));
        let actual = backend.lun_occult_where_raw(event[0], body, name, 2);
        let (
            Ok((expected_status, expected_site, expected)),
            Ok((actual_status, actual_site, actual)),
        ) = (expected, actual)
        else {
            panic!("admitted occultation geography did not complete on both native paths");
        };
        assert_eq!(actual_status, expected_status);
        same_raw_words(&actual_site, &expected_site);
        same_raw_words(&actual, &expected);
    }
}

#[test]
fn raw_occultation_refusals_keep_native_display() {
    use kerykeion_backend_libephemeris::RawOccultationError;
    use libephemeris_core::constants::{ECL_CENTRAL, ECL_PARTIAL};
    use libephemeris_core::errors::Error;
    let (backend, session) = raw_native_pair();
    let day = 2_460_310.5;
    let native = session
        .lun_occult_where(day, &libephemeris_core::api::Target::Body(1), 2)
        .map_err(native_error);
    let actual = backend.lun_occult_where_raw(day, 1, None, 2);
    let (
        Err(
            native @ Error::InvalidEclipseSearch {
                entry: "lun_occult",
                ..
            },
        ),
        Err(RawOccultationError::Search(actual)),
    ) = (native, actual)
    else {
        panic!("Moon-self geography must preserve native request refusal");
    };
    assert!(
        actual == native.to_string(),
        "native geography refusal display differs"
    );

    for (body, mask, entry) in [
        (1, 0, "lun_occult"),
        (3, ECL_CENTRAL | ECL_PARTIAL, "lun_occult_when_glob"),
    ] {
        let native = session
            .lun_occult_when_glob(day, &libephemeris_core::api::Target::Body(body), 2, mask, 0)
            .map_err(native_error);
        let actual = backend.lun_occult_when_glob_raw(
            RawOccultationQuery {
                julian_day: day,
                body,
                star_name: None,
                flags: 2,
                backward: false,
                one_try: false,
            },
            mask,
        );
        let (
            Err(native @ Error::InvalidEclipseSearch { .. }),
            Err(RawOccultationError::Search(actual)),
        ) = (native, actual)
        else {
            panic!("impossible global request must preserve native request refusal");
        };
        assert!(
            matches!(&native, Error::InvalidEclipseSearch { entry: actual_entry, .. } if *actual_entry == entry)
        );
        assert!(
            actual == native.to_string(),
            "native global refusal display differs"
        );
    }
}

/// Retain the real SDK cause for typed refusal assertions.
fn native_error(error: libephemeris_core::api::Error) -> libephemeris_core::errors::Error {
    std::error::Error::source(&error)
        .and_then(|cause| cause.downcast_ref::<libephemeris_core::errors::Error>())
        .expect("primary operation must retain its native refusal")
        .clone()
}
