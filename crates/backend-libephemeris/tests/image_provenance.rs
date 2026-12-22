//! Real bound-image metadata, subject provenance and trace lifecycle.
//!
//! Structural/same-engine assertions, not independent numerical acceptance.
//! Require real configured LEB data; no skips/downloads/alternative source.
//! Temporary corruption/unlisted-image inputs are consumer-owned and removed.

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::diagnostics::{
    CalculationModeStatus, CoverageService, DiagnosticsService, LebCalculationMode,
    LebInventoryService, TraceService,
};
use kerykeion_core::backend::{DataIdentityService, PositionRequest, PositionService, StarService};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::Perspective;
use kerykeion_core::subjects::subject::{
    BirthData, CalculationEffect, PreparedSubject, SubjectStarSample, create_subject,
};
use libephemeris_core::{leb::LebFile, trace};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const JD: f64 = 2460000.5;

mod support;
pub use support::native_context;

fn backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_leb_file(native_context::core_file())
        .expect("metadata tests require real configured LEB image")
}

fn request(body: i32) -> PositionRequest {
    PositionRequest {
        julian_day: JD,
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

struct TestDirectory(PathBuf);
impl TestDirectory {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/mig02b-365")
            .join(format!(
                "test-inputs-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for TestDirectory {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("remove only this test's owned inputs");
    }
}

#[test]
fn actual_instance_diagnostics_and_inventory_describe_bound_image() {
    let backend = backend();
    let diagnostics = backend.diagnostics();
    assert_eq!(diagnostics.identity, backend.data_identity());
    assert_eq!(diagnostics.engine_version.as_deref(), Some("2.0.0"));
    let CalculationModeStatus::LibEphemeris {
        mode,
        precision_tier,
        network_policy,
    } = diagnostics.mode
    else {
        panic!("not Swiss metadata");
    };
    assert_eq!(mode, LebCalculationMode::Leb);
    assert_eq!(precision_tier, "base");
    assert_eq!(network_policy, "sealed");
    let inventory = backend.leb_inventory().unwrap();
    assert!(inventory.is_ready());
    assert_eq!(inventory.files, vec![backend.label().to_owned()]);
    let image = LebFile::open(std::path::Path::new(backend.label())).unwrap();
    assert_eq!(
        inventory.body_count,
        Some(image.index().unwrap().bodies().len() as u64)
    );
    assert!(inventory.body_count.unwrap() > 0);
}

#[test]
fn stored_per_body_bounds_and_review_are_not_fabricated_or_date_shifted() {
    let backend = backend();
    let image = LebFile::open(std::path::Path::new(backend.label())).unwrap();
    for id in [0, 1, 2, 3] {
        let bounds = image.index().unwrap().body_coverage(id).unwrap();
        let coverage = backend.body_coverage(id, JD).unwrap();
        assert_eq!(
            (coverage.jd_start.to_bits(), coverage.jd_end.to_bits()),
            (bounds.0.to_bits(), bounds.1.to_bits())
        );
        assert!(!coverage.reviewed && coverage.contains(JD));
        assert_eq!(coverage.precision_class, "unverified-local");
        assert_eq!(backend.body_coverage(id, 9999999.0), Some(coverage)); // advisory, never source-selection gating
    }
    for id in [999, 1_000_004, 40] {
        assert!(backend.body_coverage(id, JD).is_none());
    }
}

#[test]
fn subject_star_magnitude_reader_keeps_optional_none_and_query_order() {
    let backend = backend();
    let input = BirthData {
        name: "Metadata callback".to_owned(),
        year: Some(2023),
        month: Some(6),
        day: Some(15),
        hour: Some(14),
        minute: Some(30),
        lng: Some(12.5),
        lat: Some(41.9),
        tz_str: Some("Europe/Rome".to_owned()),
        active_fixed_stars: Some(vec![" Sirius ".into(), "Regulus".into(), "Sirius".into()]),
        ..BirthData::default()
    };
    let prepared = PreparedSubject::from_civil_offset(&input, 7200).unwrap();
    let mut queries = Vec::new();
    let result = prepared
        .calculate_with_star_magnitudes(
            &backend,
            |_| Ok(()),
            |query, native| {
                queries.push(query.to_owned());
                Ok(if query == "Sirius" { None } else { native })
            },
        )
        .result
        .unwrap();
    assert_eq!(queries, ["Sirius", "Regulus"]);
    assert_eq!(result.fixed_stars.len(), 2);
    assert!(result.fixed_stars[0].magnitude.is_none());
    assert!(result.fixed_stars[1].magnitude.is_some());
    let parent = backend.start_tracing();
    backend.position(&request(0)).unwrap();
    let snapshot = backend.trace_snapshot();
    let failed = prepared.calculate_with_star_magnitudes(
        &backend,
        |_| Ok(()),
        |_, _| {
            Err(kerykeion_core::KerykeionError::InternalError(
                "metadata abort".into(),
            ))
        },
    );
    assert!(failed.result.is_err());
    assert_eq!(backend.trace_snapshot(), snapshot);
    assert!(backend.reset_tracing(parent));
    assert_eq!(
        prepared
            .calculate(&backend)
            .result
            .unwrap()
            .fixed_stars
            .len(),
        2
    );
}

#[test]
fn subject_star_reader_replaces_generic_reads_and_restores_parent_on_abort() {
    let backend = backend();
    let input = BirthData {
        year: Some(2023),
        month: Some(6),
        day: Some(15),
        hour: Some(14),
        minute: Some(30),
        lng: Some(12.5),
        lat: Some(41.9),
        tz_str: Some("Europe/Rome".into()),
        active_fixed_stars: Some(vec![" Sirius ".into(), "Regulus".into(), "Sirius".into()]),
        ..BirthData::default()
    };
    let prepared = PreparedSubject::from_civil_offset(&input, 7200).unwrap();
    let mut names = Vec::new();
    let mut reader = |name: &str, query: &str, request: &PositionRequest| {
        names.push((name.to_owned(), query.to_owned()));
        if query == "Sirius" {
            return Ok(None);
        }
        let star = backend.star(query, request)?;
        Ok(Some(SubjectStarSample {
            longitude: star.longitude,
            latitude: Some(star.latitude),
            speed: star.speed,
            declination: Some(star.declination),
            magnitude: None,
            source: None,
            precision_class: None,
        }))
    };
    let mut effects = Vec::new();
    let result = prepared
        .calculate_with_star_readers(
            &backend,
            |e| {
                effects.push(e.clone());
                Ok(())
            },
            |_, _| panic!("sample reader replaces magnitude reader"),
            Some(&mut reader),
        )
        .result
        .unwrap();
    assert_eq!(
        names,
        [
            ("Sirius".into(), "Sirius".into()),
            ("Regulus".into(), "Regulus".into())
        ]
    );
    assert_eq!(result.fixed_stars.len(), 1);
    assert_eq!(result.fixed_stars[0].name, "Regulus");
    assert!(result.fixed_stars[0].magnitude.is_none());
    assert!(result.fixed_stars[0].source.is_none());
    assert!(result.fixed_stars[0].precision_class.is_none());
    assert_eq!(
        effects,
        [CalculationEffect::FixedStarsIncomplete {
            attempted: 2,
            calculated: 1
        }]
    );
    let parent = backend.start_tracing();
    backend.position(&request(0)).unwrap();
    let snapshot = backend.trace_snapshot();
    let mut abort = |_: &str, _: &str, _: &PositionRequest| {
        Err(kerykeion_core::KerykeionError::InternalError(
            "sample abort".into(),
        ))
    };
    assert!(
        prepared
            .calculate_with_star_readers(
                &backend,
                |_| Ok(()),
                |_, native| Ok(native),
                Some(&mut abort)
            )
            .result
            .is_err()
    );
    assert_eq!(backend.trace_snapshot(), snapshot);
    assert!(backend.reset_tracing(parent));
    assert_eq!(
        prepared
            .calculate(&backend)
            .result
            .unwrap()
            .fixed_stars
            .len(),
        2
    );
}

#[test]
fn public_trace_thread_exit_closes_abandoned_nested_scopes() {
    std::thread::spawn(|| {
        let backend = backend();
        backend.start_tracing();
        backend.position(&request(0)).unwrap();
        backend.start_tracing();
        backend.position(&request(1)).unwrap();
        // Registry destruction must run before producer TLS destruction, with
        // inner guards dropped first, even without explicit token resets.
    })
    .join()
    .expect("abandoned public scopes must not panic at thread exit");
}

#[test]
fn public_trace_tokens_preserve_real_parent_records_and_generation() {
    let backend = backend();
    let native_parent = trace::start_tracing();
    backend.position(&request(0)).unwrap();
    let parent = trace::get_trace_results();
    let first = backend.start_tracing();
    assert!(backend.trace_snapshot().is_empty());
    backend.position(&request(1)).unwrap();
    let child = backend.trace_snapshot();
    let second = backend.start_tracing();
    assert!(backend.trace_snapshot().is_empty());
    assert!(!backend.reset_tracing(first));
    backend.position(&request(0)).unwrap();
    assert!(backend.reset_tracing(second));
    assert_eq!(backend.trace_snapshot(), child);
    assert!(!backend.reset_tracing(second));
    assert!(backend.reset_tracing(first));
    assert_eq!(backend.trace_snapshot(), parent);
    assert!(trace::reset_tracing(native_parent));
    assert!(!trace::is_active());
}

#[test]
fn empty_and_nested_real_traces_restore_without_leaking() {
    let backend = backend();
    assert!(!trace::is_active());
    assert!(backend.trace_results().unwrap().is_empty());
    let outer = backend.begin_trace_scope().unwrap();
    backend.position(&request(0)).unwrap();
    let parent = backend.trace_results().unwrap();
    assert_eq!(parent.get(&0).map(String::as_str), Some("LEB"));
    {
        let _inner = backend.begin_trace_scope().unwrap();
        assert!(backend.trace_results().unwrap().is_empty());
        backend.position(&request(1)).unwrap();
        let child = backend.trace_results().unwrap();
        assert_eq!(child.get(&1).map(String::as_str), Some("LEB"));
        assert!(!child.contains_key(&0));
    }
    assert_eq!(backend.trace_results().unwrap(), parent);
    drop(outer);
    assert!(!trace::is_active() && backend.trace_results().unwrap().is_empty());
}

#[test]
fn borrowed_native_parent_token_remains_live_after_adapter_scope() {
    let backend = backend();
    let token = trace::start_tracing();
    backend.position(&request(0)).unwrap();
    let parent = trace::get_trace_results();
    {
        let _scope = backend.begin_trace_scope().unwrap();
        backend.position(&request(1)).unwrap();
    }
    assert_eq!(trace::get_trace_results(), parent);
    assert!(
        trace::reset_tracing(token),
        "adapter must not invalidate the enclosing native generation"
    );
}

#[test]
fn star_and_failure_scopes_preserve_enclosing_body_provenance() {
    let backend = backend();
    let _scope = backend.begin_trace_scope().unwrap();
    backend.position(&request(0)).unwrap();
    let parent = backend.trace_results().unwrap();
    backend.star("Sirius", &request(0)).unwrap();
    assert_eq!(backend.trace_results().unwrap(), parent);
    assert!(backend.star("DefinitelyNotARealStar", &request(0)).is_err());
    assert_eq!(backend.trace_results().unwrap(), parent);
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _inner = backend.begin_trace_scope().unwrap();
        backend.position(&request(1)).unwrap();
        panic!("owned unwind lifecycle probe");
    }));
    assert!(caught.is_err());
    assert_eq!(backend.trace_results().unwrap(), parent);
}

#[test]
fn uncovered_required_call_records_no_success_and_scope_restores() {
    let backend = backend();
    let token = trace::start_tracing();
    backend.position(&request(0)).unwrap();
    let parent = trace::get_trace_results();
    {
        let _scope = backend.begin_trace_scope().unwrap();
        let mut uncovered = request(1);
        uncovered.julian_day = 9999999.0;
        assert!(backend.position(&uncovered).is_err());
        assert!(backend.trace_results().unwrap().is_empty());
        assert!(
            !trace::reset_tracing(token.wrapping_add(1)),
            "foreign token changes nothing"
        );
        assert!(trace::is_active());
    }
    assert_eq!(trace::get_trace_results(), parent);
    assert!(trace::reset_tracing(token));
    assert!(
        !trace::reset_tracing(token),
        "double reset is not a new reset"
    );
}

#[test]
fn shared_backend_trace_maps_are_thread_independent() {
    let backend = backend();
    std::thread::scope(|threads| {
        let handles: Vec<_> = [0, 1]
            .into_iter()
            .map(|id| {
                let backend = &backend;
                threads.spawn(move || {
                    let _scope = backend.begin_trace_scope().unwrap();
                    backend.position(&request(id)).unwrap();
                    let trace = backend.trace_results().unwrap();
                    assert!(trace.contains_key(&id));
                    assert!(!trace.contains_key(&(1 - id)));
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
    });
    assert!(!trace::is_active());
}

#[test]
fn real_subject_harvests_unverified_coverage_and_restores_trace() {
    let backend = backend();
    let subject = create_subject(
        &backend,
        &BirthData {
            name: "Metadata natal".to_owned(),
            year: Some(1990),
            month: Some(6),
            day: Some(15),
            hour: Some(12),
            minute: Some(0),
            lng: Some(-0.12),
            lat: Some(51.5),
            tz_str: Some("Europe/London".to_owned()),
            ..BirthData::default()
        },
    )
    .unwrap();
    for name in [AstrologicalPoint::Sun, AstrologicalPoint::Moon] {
        let point = subject.point(name).unwrap();
        assert_eq!(point.source.as_deref(), Some("LEB"));
        assert_eq!(point.source_reviewed, Some(false));
        assert!(point.ephemeris_coverage_start_jd.unwrap() < subject.julian_day);
        assert!(point.ephemeris_coverage_end_jd.unwrap() > subject.julian_day);
    }
    assert!(!trace::is_active() && backend.trace_results().unwrap().is_empty());
}

#[test]
fn corrupt_container_errors_and_unlisted_local_copy_is_not_reviewed() {
    let backend = backend();
    let dir = TestDirectory::new();
    let corrupt = dir.0.join("base_core.leb2");
    std::fs::write(&corrupt, b"owned corrupt manifest-identity test").unwrap();
    let error = match LibEphemerisBackend::with_leb_file(corrupt) {
        Err(error) => error,
        Ok(_) => panic!("corrupt manifest asset admitted"),
    };
    assert!(error.to_string().contains("cannot decode"));
    // Exact configured data, verified source/data identity above; temporary
    // consumer-owned copy for the unreviewed filename arm, removed by Drop.
    let local = dir.0.join("base_local-test.leb2");
    std::fs::copy(backend.label(), &local).unwrap();
    let local = LibEphemerisBackend::with_leb_file(local).unwrap();
    let coverage = local.body_coverage(0, JD).unwrap();
    assert!(!coverage.reviewed);
    assert_eq!(coverage.precision_class, "unverified-local");
    assert!(local.leb_inventory().unwrap().is_ready());
}
