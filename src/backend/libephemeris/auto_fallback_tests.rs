//! Typed Auto local fallback against the same native Session, without Source.
//! The existing real asteroid group has no Sun row. All expected words remain
//! transient RAM values; this is transport/provenance evidence, not science.

use super::*;
use crate::backend::diagnostics::TraceService;
use libephemeris_core::constants::SUN;
use libephemeris_core::context::NetworkPolicy;
use libephemeris_core::native::Session;
use libephemeris_core::trace::{self, TraceEvent};
use std::sync::atomic::{AtomicU64, Ordering};

/// Existing provisioned groups retain their actual filenames/owned bytes.
fn group(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").expect("HOME is set"))
        .join(".libephemeris/leb")
        .join(format!("medium_{name}.leb2"))
}

/// The public constructor retains caller-supplied HOME and selected Auto mode.
fn backend(name: &str, home: PathBuf) -> LibEphemerisBackend {
    let file = group(name);
    LibEphemerisBackend::with_default_leb_file_in(Some(file.to_str().unwrap()), Some("auto"), home)
        .unwrap()
}

/// Existing neutral Sun request, with explicit mode and optional native site.
fn request(zodiac: ZodiacType, perspective: Perspective) -> PositionRequest {
    PositionRequest {
        julian_day: 2_451_545.0,
        body: crate::configuration::settings::BodyId(SUN),
        point: AstrologicalPoint::Sun,
        zodiac,
        sidereal: Some(SiderealMode::Lahiri),
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective,
        observer: Some((12.5, 41.9, 80.0)),
        planetocentric_center: None,
    }
}

#[test]
fn auto_typed_local_position_uses_native_words_source_and_parent_trace() {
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
    let backend = backend("asteroids", home);
    assert!(!backend.image.as_ref().unwrap().has_body(SUN).unwrap());
    let identity = backend.data_identity();
    for (zodiac, perspective) in [
        (ZodiacType::Tropical, Perspective::ApparentGeocentric),
        (ZodiacType::Sidereal, Perspective::Topocentric),
    ] {
        let request = request(zodiac, perspective);
        let sidereal = (zodiac == ZodiacType::Sidereal).then_some((SIDM_LAHIRI, 0.0, 0.0));
        let mut context = backend
            .context_for(sidereal)
            .unwrap()
            .with_jpl_data_dir(Some(directory.clone()))
            .with_network_policy(Some(NetworkPolicy::Sealed))
            .with_mode(ProviderMode::NativeJpl);
        if perspective == Perspective::Topocentric {
            context.set_observer(Observer::new(12.5, 41.9, 80.0).unwrap());
        }
        let session = Session::from_context(context);
        let base = FLG_SWIEPH | FLG_SPEED | LibEphemerisBackend::center_flags(perspective);
        let flags = base | if sidereal.is_some() { FLG_SIDEREAL } else { 0 };
        let ((expected, equatorial), expected_events) = trace::capture_events(|| {
            (
                session.calc_ut(request.julian_day, SUN, flags).unwrap(),
                session
                    .calc_ut(request.julian_day, SUN, base | FLG_EQUATORIAL)
                    .unwrap(),
            )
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
            "native successful source is required"
        );
        let token = backend.start_tracing();
        trace::try_record(900, "parent marker").unwrap();
        let (actual, events) = trace::capture_events(|| backend.position(&request));
        let records = backend.trace_results().unwrap();
        assert!(backend.reset_tracing(token));
        let actual = actual.expect("typed Auto must continue its actual eligible miss locally");
        assert!(
            [
                actual.longitude,
                actual.latitude,
                actual.distance,
                actual.longitude_speed,
                actual.latitude_speed,
                actual.distance_speed,
            ]
            .map(f64::to_bits)
                == expected.values.map(f64::to_bits),
            "typed Auto changed native ecliptic words"
        );
        assert!(
            actual.declination.to_bits() == equatorial.values[1].to_bits(),
            "declination must remain the tropical equatorial tail"
        );
        assert_eq!(actual.source, crate::backend::EphemerisSource::Jpl);
        assert!(
            !actual.source_is_requested,
            "a local native continuation is not the requested LEB first leg"
        );
        assert_eq!(actual.precision_class, PrecisionClass::Ephemeris);
        let labels = events
            .iter()
            .filter_map(|event| match event {
                TraceEvent::Record { body: SUN, source } => Some(source.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(
            labels.ends_with(&expected_labels),
            "actual native trace publication/order changed"
        );
        assert_eq!(records.get(&SUN), expected_labels.last());
        assert_eq!(records.get(&900).map(String::as_str), Some("parent marker"));
        assert!(!trace::is_active());
        assert_eq!(
            backend.data_identity(),
            identity,
            "per-result acquisition must not relabel configured inventory"
        );
    }
}

/// Temporary selected root for a valid first leg and invalid native image.
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "kerykeion-auto-typed-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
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
fn auto_typed_local_hit_keeps_leb_and_missing_local_errors_cleanup() {
    if !external_test_data::available(&[&group("core"), &group("asteroids")]) {
        return;
    }
    let scratch = Scratch::new();
    let selected = scratch.0.join(".libephemeris/de440.bsp");
    std::fs::write(&selected, b"not an SPK").unwrap();
    let auto = backend("core", scratch.0.clone());
    let leb = LibEphemerisBackend::with_leb_file(group("core")).unwrap();
    let request = request(ZodiacType::Tropical, Perspective::ApparentGeocentric);
    let expected = leb.position(&request).unwrap();
    let actual = auto
        .position(&request)
        .expect("successful fast leg must not open invalid SPK");
    assert!(actual == expected, "the successful LEB first leg changed");
    assert!(actual.source_is_requested);
    std::fs::remove_file(selected).unwrap();
    let mut missing = backend("asteroids", scratch.0.clone());
    let token = missing.start_tracing();
    trace::try_record(900, "parent marker").unwrap();
    let result = missing.position(&request);
    if cfg!(feature = "analytical") {
        assert_eq!(
            result.unwrap().source,
            crate::backend::EphemerisSource::Analytical
        );
    } else {
        assert!(result.is_err());
    }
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
        missing.position(&request),
        Err(KerykeionError::BackendFailure(_))
    ));
}
