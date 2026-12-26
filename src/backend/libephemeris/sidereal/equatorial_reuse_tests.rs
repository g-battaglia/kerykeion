//! Check that equatorial requests retain their input frame across reused sessions.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use crate::backend::{EphemerisSource, EquatorialRequest, EquatorialService};
use crate::configuration::settings::BodyId;
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::Perspective;
use libephemeris_core::api::Session;
use libephemeris_core::config::ConfigurationSources;
use libephemeris_core::constants::{
    FLG_EQUATORIAL, FLG_SPEED, FLG_SWIEPH, MOON, SIDBIT_USER_UT, SIDM_USER, SUN,
};
use libephemeris_core::trace::{self, TraceEvent};

use crate::backend::libephemeris::{
    LebValidationPolicy, LibEphemerisBackend, external_test_data, normalize,
    runtime::ContextAdmissionError,
};

const J2000: f64 = 2_451_545.0;
const EQUATORIAL_FLAGS: i32 = FLG_SWIEPH | FLG_SPEED | FLG_EQUATORIAL;

fn base_image() -> Option<PathBuf> {
    let path = external_test_data::base_core()?;
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 10_232_271);
    Some(path)
}

fn fresh_sdk(backend: &LibEphemerisBackend) -> Session {
    // The previous equatorial path built this fresh SDK session per request.
    backend
        .context_for(None)
        .unwrap()
        .primary_session_builder()
        .build()
        .unwrap()
}

fn retained(backend: &LibEphemerisBackend) -> Arc<Session> {
    backend
        .retained_position_session(None)
        .expect("sealed LEB owner")
        .map_err(ContextAdmissionError::into_domain)
        .expect("admitted position frame")
}

fn assert_match(backend: &LibEphemerisBackend, retained: &Arc<Session>) {
    assert!(Arc::ptr_eq(
        &backend
            .matching_position_session()
            .expect("matching retained frame"),
        retained
    ));
}

fn compare_equatorial(
    backend: &LibEphemerisBackend,
    request: &EquatorialRequest,
    frame: Option<(&Arc<Session>, bool)>,
) {
    let (actual, events) = if let Some((frame, should_borrow)) = frame {
        // The SDK publishes synchronously. A weak observer can distinguish
        // the borrowed frame from a disposable session without owning it.
        let frame = Arc::downgrade(frame);
        let count = frame.strong_count() + usize::from(should_borrow);
        trace::capture_events_with_sink(
            || backend.equatorial_full(request).unwrap(),
            Arc::new(move |_| assert_eq!(frame.strong_count(), count)),
        )
    } else {
        trace::capture_events(|| backend.equatorial_full(request).unwrap())
    };
    let body = request.body.raw();
    let (direct, direct_events) = trace::capture_events(|| {
        fresh_sdk(backend)
            .calc_ut(request.julian_day, body, EQUATORIAL_FLAGS)
            .unwrap()
    });
    assert_eq!(events, direct_events);
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, TraceEvent::Record { body: id, .. } if *id == body))
            .count(),
        1,
        "the request must publish one native record for its body"
    );
    let actual_words = [
        actual.right_ascension,
        actual.declination,
        actual.distance,
        actual.ra_speed,
        actual.dec_speed,
        actual.distance_speed,
    ];
    let mut direct_words = direct.values;
    direct_words[0] = normalize(direct_words[0]);
    assert_eq!(
        actual_words.map(f64::to_bits),
        direct_words.map(f64::to_bits)
    );
    assert_eq!(actual.source, EphemerisSource::Leb);
    assert!(actual.source_is_requested);

    if let Some((frame, true)) = frame {
        // The six raw SDK words, returned flags and diagnostic are compared
        // separately because the public equatorial result projects them.
        let (warm, warm_events) = trace::capture_events(|| {
            frame
                .calc_ut(request.julian_day, body, EQUATORIAL_FLAGS)
                .unwrap()
        });
        assert_eq!(
            warm.values.map(f64::to_bits),
            direct.values.map(f64::to_bits)
        );
        assert_eq!(warm.returned_flags, direct.returned_flags);
        assert_eq!(warm.diagnostic, direct.diagnostic);
        assert_eq!(warm_events, direct_events);
    }
}

fn verify_frames(mut backend: LibEphemerisBackend, indexed: bool) {
    let request = EquatorialRequest {
        julian_day: J2000,
        body: BodyId(SUN),
        point: AstrologicalPoint::Sun,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    };
    assert!(backend.matching_position_session().is_none());
    compare_equatorial(&backend, &request, None);
    assert!(backend.matching_position_session().is_none());

    let admitted = backend.context_for(None).unwrap();
    let images = admitted.leb_files();
    assert!(!images.is_empty());
    for image in images {
        assert_eq!(image.indexed_resource_usage().is_some(), indexed);
        assert_eq!(image.allocated_image_bytes() == 0, indexed);
    }
    // Do not keep an extra context owner across close and reopen.
    drop(admitted);

    let neutral = retained(&backend);
    assert_match(&backend, &neutral);
    for (point, body) in [
        (AstrologicalPoint::Sun, SUN),
        (AstrologicalPoint::Moon, MOON),
    ] {
        let request = EquatorialRequest {
            point,
            body: BodyId(body),
            ..request.clone()
        };
        backend
            .calc_ut_raw(J2000, body, FLG_SWIEPH | FLG_SPEED)
            .unwrap();
        compare_equatorial(&backend, &request, Some((&neutral, true)));
    }

    backend.reset_session().unwrap();
    assert_match(&backend, &neutral);
    compare_equatorial(&backend, &request, Some((&neutral, true)));

    backend.set_sid_mode(SIDM_USER | SIDBIT_USER_UT, J2000, 23.5);
    backend.set_topo(12.5, 41.9, 100.0);
    assert!(backend.matching_position_session().is_none());
    compare_equatorial(&backend, &request, Some((&neutral, false)));
    // A mismatching equatorial read must leave the old frame available.
    backend.clear_sid_mode();
    backend.use_request_topo();
    assert_match(&backend, &neutral);

    // A frame that matches non-neutral raw settings is also reused.
    backend.set_sid_mode(SIDM_USER | SIDBIT_USER_UT, J2000, 23.5);
    backend.set_topo(12.5, 41.9, 100.0);
    let non_neutral = retained(&backend);
    assert!(!Arc::ptr_eq(&non_neutral, &neutral));
    assert_match(&backend, &non_neutral);
    compare_equatorial(&backend, &request, Some((&non_neutral, true)));

    backend.reset_session().unwrap();
    assert!(backend.matching_position_session().is_none());
    assert!(
        backend
            .leb_context
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .raw_positions
            .is_none()
    );
    compare_equatorial(&backend, &request, Some((&non_neutral, false)));
    assert!(backend.matching_position_session().is_none());
    let restored = retained(&backend);
    assert!(!Arc::ptr_eq(&restored, &neutral));
    assert!(!Arc::ptr_eq(&restored, &non_neutral));

    backend.close();
    assert!(backend.matching_position_session().is_none());
    let (closed, events) = trace::capture_events(|| backend.equatorial_full(&request));
    assert_eq!(closed.unwrap_err(), backend.context_for(None).unwrap_err());
    assert!(events.is_empty());

    backend.reopen().unwrap();
    assert!(backend.matching_position_session().is_none());
    compare_equatorial(&backend, &request, Some((&restored, false)));
    assert!(backend.matching_position_session().is_none());
    let reopened = retained(&backend);
    assert!(!Arc::ptr_eq(&reopened, &restored));
    assert_match(&backend, &reopened);
    compare_equatorial(&backend, &request, Some((&reopened, true)));
}

#[test]
fn owned_equatorial_reuses_only_the_retained_matching_frame() {
    let Some(path) = base_image() else {
        return;
    };
    let digest = libephemeris_core::download::file_sha256(&path).unwrap();
    let whole_file_copy = LibEphemerisBackend::with_leb_file_with_validation(
        path.clone(),
        LebValidationPolicy::StrictManifest(BTreeMap::from([(path.clone(), digest)])),
    )
    .unwrap();
    verify_frames(whole_file_copy, false);
    // An explicitly selected file is read by blocks wherever the SDK allows it.
    verify_frames(
        LibEphemerisBackend::with_leb_file(path).unwrap(),
        !crate::backend::libephemeris::storage::copies_selected_files(),
    );
}

#[test]
fn indexed_runtime_equatorial_reuses_only_the_retained_matching_frame() {
    let Some(path) = base_image() else {
        return;
    };
    let sources = ConfigurationSources::load(
        BTreeMap::from([
            (
                "LIBEPHEMERIS_LEB".into(),
                path.to_string_lossy().into_owned(),
            ),
            ("LIBEPHEMERIS_LEB_READER".into(), "indexed".into()),
            ("LIBEPHEMERIS_PRECISION".into(), "base".into()),
            ("LIBEPHEMERIS_NETWORK_POLICY".into(), "sealed".into()),
            ("LIBEPHEMERIS_IERS_DELTA_T".into(), "false".into()),
        ]),
        None,
        None,
    );
    verify_frames(
        LibEphemerisBackend::with_native_sources(sources, "leb").unwrap(),
        true,
    );
}
