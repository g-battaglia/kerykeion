//! Typed Auto equatorial transport over the same native local owner.
//! Existing real images supply actual missing/hit cases. Numerical expectations
//! remain in RAM and come from the configured SDK.

use super::*;
use crate::backend::diagnostics::{LebInventoryService, TraceService};
use libephemeris_core::constants::SUN;
use libephemeris_core::context::NetworkPolicy;
use libephemeris_core::native::Session;
use libephemeris_core::trace::{self, TraceEvent};
use std::sync::atomic::{AtomicU64, Ordering};

/// Original provisioned group, with no renamed or rewritten image fixture.
fn group(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").expect("HOME is set"))
        .join(".libephemeris/leb")
        .join(format!("medium_{name}.leb2"))
}

/// Capture the existing public Auto setup and caller-selected local root once.
fn backend(name: &str, home: PathBuf) -> LibEphemerisBackend {
    LibEphemerisBackend::with_default_leb_file_in(
        Some(group(name).to_str().unwrap()),
        Some("auto"),
        home,
    )
    .unwrap()
}

/// Equatorial output remains tropical while preserving requested perspective.
fn request(perspective: Perspective) -> EquatorialRequest {
    EquatorialRequest {
        julian_day: 2_451_545.0,
        body: crate::configuration::settings::BodyId(SUN),
        point: AstrologicalPoint::Sun,
        perspective,
        observer: Some((12.5, 41.9, 80.0)),
        planetocentric_center: None,
    }
}

#[test]
fn auto_equatorial_local_miss_keeps_native_six_words_source_and_parent_trace() {
    let home = PathBuf::from(std::env::var_os("HOME").expect("HOME is set"));
    let directory = home.join(".libephemeris");
    if !external_test_data::available(&[&directory.join("de440.bsp"), &group("asteroids")]) {
        return;
    }
    assert_eq!(
        std::fs::metadata(directory.join("de440.bsp"))
            .unwrap()
            .len(),
        119_799_808
    );
    assert_eq!(
        std::fs::metadata(group("asteroids")).unwrap().len(),
        6_476_624
    );
    let mut backend = backend("asteroids", home);
    assert!(!backend.image.as_ref().unwrap().has_body(SUN).unwrap());
    // This stored raw mode must not turn an equatorial request sidereal.
    backend.set_sid_mode(SIDM_LAHIRI, 0.0, 0.0);
    let identity = backend.data_identity();
    let inventory = backend.leb_inventory().unwrap();
    for perspective in [Perspective::ApparentGeocentric, Perspective::Topocentric] {
        let request = request(perspective);
        let mut context = backend
            .context_for(None)
            .unwrap()
            .with_jpl_data_dir(Some(directory.clone()))
            .with_network_policy(Some(NetworkPolicy::Sealed))
            .with_mode(ProviderMode::NativeJpl);
        if perspective == Perspective::Topocentric {
            context.set_observer(Observer::new(12.5, 41.9, 80.0).unwrap());
        }
        let flags = FLG_SWIEPH
            | FLG_SPEED
            | FLG_EQUATORIAL
            | LibEphemerisBackend::center_flags(perspective);
        let (expected, expected_events) = trace::capture_events(|| {
            Session::from_context(context)
                .calc_ut(request.julian_day, SUN, flags)
                .unwrap()
        });
        let expected_labels = expected_events
            .iter()
            .filter_map(|event| match event {
                TraceEvent::Record { body: SUN, source } => Some(source.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(
            !expected_labels.is_empty(),
            "native success must own its source"
        );
        let token = backend.start_tracing();
        trace::try_record(900, "parent marker").unwrap();
        let (actual, events) = trace::capture_events(|| backend.equatorial_full(&request));
        let records = backend.trace_results().unwrap();
        assert!(backend.reset_tracing(token));
        let actual = actual.expect("typed Auto equatorial must continue its actual local miss");
        assert!(
            [
                actual.right_ascension,
                actual.declination,
                actual.distance,
                actual.ra_speed,
                actual.dec_speed,
                actual.distance_speed,
            ]
            .map(f64::to_bits)
                == expected.values.map(f64::to_bits),
            "typed Auto equatorial changed native words"
        );
        assert_eq!(actual.source, crate::backend::EphemerisSource::Jpl);
        assert!(!actual.source_is_requested);
        let labels = events
            .iter()
            .filter_map(|event| match event {
                TraceEvent::Record { body: SUN, source } => Some(source.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(
            labels.ends_with(&expected_labels),
            "native event order changed"
        );
        assert_eq!(records.get(&SUN), expected_labels.last());
        assert_eq!(records.get(&900).map(String::as_str), Some("parent marker"));
        assert!(!trace::is_active());
        let simple = backend.equatorial(&request).unwrap();
        assert!(
            simple.right_ascension.to_bits() == expected.values[0].to_bits()
                && simple.declination.to_bits() == expected.values[1].to_bits(),
            "simple equatorial did not use the same acquisition policy"
        );
        assert_eq!(backend.data_identity(), identity);
        let current = backend.leb_inventory().unwrap();
        assert_eq!(current.files, inventory.files);
        assert_eq!(current.ready, inventory.ready);
        assert_eq!(current.body_count, inventory.body_count);
        assert_eq!(current.error, inventory.error);
        assert!(
            !trace::is_active(),
            "temporary source trace escaped the simple call"
        );
    }
}

/// Temporary selected root supplies no alternate ephemeris fixture. An invalid
/// SPK proves that successful LEB calls do not inspect the later native leg.
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "kerykeion-auto-equatorial-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir_all(path.join(".libephemeris")).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn auto_equatorial_local_hit_and_error_admission_keep_scope_and_cleanup() {
    if !external_test_data::available(&[&group("core"), &group("asteroids")]) {
        return;
    }
    let scratch = Scratch::new();
    let selected = scratch.0.join(".libephemeris/de440.bsp");
    std::fs::write(&selected, b"not an SPK").unwrap();
    let auto = backend("core", scratch.0.clone());
    let leb = LibEphemerisBackend::with_leb_file(group("core")).unwrap();
    let request = request(Perspective::ApparentGeocentric);
    let expected = leb.equatorial_full(&request).unwrap();
    let actual = auto
        .equatorial_full(&request)
        .expect("a successful fast equatorial call must not open an invalid SPK");
    assert!(
        actual == expected,
        "successful LEB equatorial output changed"
    );
    assert!(actual.source_is_requested);
    std::fs::remove_file(selected).unwrap();
    let mut missing = backend("asteroids", scratch.0.clone());
    let token = missing.start_tracing();
    trace::try_record(900, "parent marker").unwrap();
    let result = missing.equatorial_full(&request);
    if cfg!(feature = "analytical") {
        assert_eq!(
            result.unwrap().source,
            crate::backend::EphemerisSource::Analytical
        );
    } else {
        assert!(result.is_err());
    }
    let mut invalid = request.clone();
    invalid.perspective = Perspective::Selenocentric;
    assert!(matches!(
        missing.equatorial_full(&invalid),
        Err(KerykeionError::UnsupportedCapability { .. })
    ));
    invalid = request.clone();
    invalid.julian_day = f64::NAN;
    assert!(missing.equatorial_full(&invalid).is_err());
    assert_eq!(
        missing
            .trace_results()
            .unwrap()
            .get(&900)
            .map(String::as_str),
        Some("parent marker")
    );
    assert!(missing.reset_tracing(token));
    assert!(!trace::is_active());
    missing.close();
    assert!(matches!(
        missing.equatorial_full(&request),
        Err(KerykeionError::BackendFailure(_))
    ));
}
