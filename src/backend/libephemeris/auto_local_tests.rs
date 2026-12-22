//! Actual fast-LEB miss to the selected local native owner, without HTTP.
//! Only runtime comparisons against the same public native Session are made;
//! no source oracle, reference vector, alternate data or science claim is used.

use super::*;
use crate::backend::diagnostics::TraceService;
use libephemeris_core::constants::{FLG_TOPOCTR, SIDM_LAHIRI, SUN};
use libephemeris_core::context::NetworkPolicy;
use libephemeris_core::native::Session;
use libephemeris_core::trace::{self, TraceEvent};
use std::sync::atomic::{AtomicU64, Ordering};

/// Original provisioned group, not a fabricated/mutated coefficient image.
/// Its missing Sun row is an actual native fast-attempt miss at an ordinary JD.
fn group(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").expect("HOME is set"))
        .join(".libephemeris/leb")
        .join(format!("medium_{name}.leb2"))
}

/// Bind the public Auto constructor with the caller's captured local data root.
fn setup(name: &str, home: PathBuf) -> LibEphemerisBackend {
    LibEphemerisBackend::with_default_leb_file_in(
        Some(group(name).to_str().expect("fixture path is Unicode")),
        Some("auto"),
        home,
    )
    .expect("the existing reviewed LEB group must bind")
}

/// Private temporary HOME for an absent or deliberately invalid selected SPK.
/// Its data are not ephemeris samples; all scratch bytes are removed on drop.
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "kerykeion-auto-local-{}-{}",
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

/// Same configured native UT or TT kernel; only its provider mode differs.
fn native(
    context: EphemerisContext,
    jd: f64,
    flags: i32,
    is_ut: bool,
) -> libephemeris_core::native::Position {
    let session = Session::from_context(context.with_mode(ProviderMode::NativeJpl));
    if is_ut {
        session.calc_ut(jd, SUN, flags)
    } else {
        session.calc(jd, SUN, flags)
    }
    .expect("selected local DE440 must serve the same configured native request")
}

#[test]
fn auto_local_raw_miss_preserves_native_ut_tt_site_mode_flags_and_trace() {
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
    let mut backend = setup("asteroids", home);
    assert!(!backend.image.as_ref().unwrap().has_body(SUN).unwrap());
    backend.set_sid_mode(SIDM_LAHIRI, 0.0, 0.0);
    backend.set_topo(12.5, 41.9, 80.0);
    let jd = 2_451_545.0;
    for (is_ut, extra) in [
        (true, 0),
        (false, 0),
        (true, FLG_TOPOCTR | FLG_SIDEREAL),
        (false, FLG_TOPOCTR | FLG_SIDEREAL),
    ] {
        let flags = FLG_SWIEPH | FLG_SPEED | extra;
        let context = backend
            .raw_position_context()
            .unwrap()
            .with_jpl_data_dir(Some(directory.clone()))
            .with_network_policy(Some(NetworkPolicy::Sealed));
        let (expected, expected_events) =
            trace::capture_events(|| native(context, jd, flags, is_ut));
        let label = expected_events
            .iter()
            .rev()
            .find_map(|event| match event {
                TraceEvent::Record { body: SUN, source } => Some(source.clone()),
                _ => None,
            })
            .expect("the actual native acquisition must publish its source");
        let token = backend.start_tracing();
        trace::try_record(900, "parent marker").unwrap();
        let (actual, events) = trace::capture_events(|| {
            if is_ut {
                backend.calc_ut_raw(jd, SUN, flags)
            } else {
                backend
                    .calc_tt_raw(jd, SUN, flags)
                    .map_err(|error| match error {
                        RawPositionError::Calculation(error) => error,
                        _ => panic!("the fixture has a valid observer and standard body"),
                    })
            }
        });
        let records = backend.trace_results().unwrap();
        let reset = backend.reset_tracing(token);
        assert!(reset, "Auto replaced its enclosing trace token");
        let (actual, returned) =
            actual.expect("Auto must route an eligible actual fast miss to selected local DE440");
        assert!(
            actual.map(f64::to_bits) == expected.values.map(f64::to_bits),
            "Auto changed native words or entry clock"
        );
        assert_eq!(returned, expected.returned_flags);
        assert!(events.iter().any(
            |event| matches!(event, TraceEvent::Record { body: SUN, source } if source == &label)
        ));
        assert_eq!(records.get(&SUN), Some(&label));
        assert_eq!(records.get(&900).map(String::as_str), Some("parent marker"));
        assert!(!trace::is_active(), "Auto leaked its native trace scope");
    }
}

#[test]
fn auto_local_hit_never_opens_the_selected_invalid_spk() {
    if !external_test_data::available(&[&group("core")]) {
        return;
    }
    let scratch = Scratch::new();
    std::fs::write(scratch.0.join(".libephemeris/de440.bsp"), b"not an SPK").unwrap();
    let auto = setup("core", scratch.0.clone());
    let leb = LibEphemerisBackend::with_leb_file(group("core")).unwrap();
    let flags = FLG_SWIEPH | FLG_SPEED;
    let expected = leb.calc_ut_raw(2_451_545.0, SUN, flags).unwrap();
    let actual = auto
        .calc_ut_raw(2_451_545.0, SUN, flags)
        .expect("successful LEB fast attempt must never open the invalid selected SPK");
    assert!(
        actual.0.map(f64::to_bits) == expected.0.map(f64::to_bits),
        "Auto changed its successful LEB leg"
    );
    assert_eq!(actual.1, expected.1);
}

#[test]
fn auto_local_miss_without_local_data_and_unrelated_errors_stay_explicit() {
    if !external_test_data::available(&[&group("asteroids")]) {
        return;
    }
    let scratch = Scratch::new();
    let mut backend = setup("asteroids", scratch.0.clone());
    let flags = FLG_SWIEPH | FLG_SPEED;
    let token = backend.start_tracing();
    trace::try_record(900, "parent marker").unwrap();
    let missing = backend.calc_ut_raw(2_451_545.0, SUN, flags);
    assert_eq!(missing.is_ok(), cfg!(feature = "analytical"));
    if missing.is_ok() {
        assert_eq!(backend.trace_results().unwrap()[&SUN], "DE441-H1");
    }
    let invalid = backend.calc_ut_raw(f64::NAN, SUN, flags).unwrap_err();
    assert!(
        matches!(invalid, KerykeionError::InvalidConfiguration(_)),
        "a nonfinite argument must not become a retry failure"
    );
    assert_eq!(
        backend
            .trace_results()
            .unwrap()
            .get(&900)
            .map(String::as_str),
        Some("parent marker")
    );
    assert!(backend.reset_tracing(token));
    assert!(!trace::is_active());
    backend.reset_session().unwrap();
    backend.close();
    assert!(matches!(
        backend.calc_ut_raw(2_451_545.0, SUN, flags),
        Err(KerykeionError::BackendFailure(_))
    ));
    backend.reopen().unwrap();
    assert_eq!(
        backend.calc_ut_raw(2_451_545.0, SUN, flags).is_ok(),
        cfg!(feature = "analytical")
    );
    assert!(
        !scratch.0.join(".libephemeris/de440.bsp").exists(),
        "sealed missing-local branch created a kernel"
    );
}
