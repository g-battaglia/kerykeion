//! Bounded subprocess proof for synchronous same-owner native trace reentry.

use super::*;
use crate::backend::diagnostics::TraceService;
use libephemeris_core::context::NetworkPolicy;
use libephemeris_core::horizons::{HorizonsConfig, StateVector};
use libephemeris_core::positions::{ServingRequest, TierPolicy};
use libephemeris_core::time::DeltaTModel;
use libephemeris_core::trace::{self, TraceEvent};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const CHILD: &str = "KERYKEION_HORIZONS_REENTRY_CHILD";
const TEST: &str =
    "horizons_reentry_tests::horizons_trace_sink_reentry_is_bounded_and_restores_owner";

/// Kill and reap the isolated test process on every parent exit, including panic.
struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Reuse the typed-position fixture's synthetic target/Earth linear records.
/// These are transport inputs, not saved astronomical states or reference values.
fn vector(command: &str, day: f64) -> std::result::Result<StateVector, LebError> {
    let d = day - 2_451_545.0;
    let (p, v) = if command == "399" {
        ([1.0, 0.2, -0.1], [0.001, 0.002, 0.003])
    } else {
        ([2.0, 1.0, 0.5], [0.003, 0.001, 0.002])
    };
    StateVector::new(
        p[0] + d * v[0],
        p[1] + d * v[1],
        p[2] + d * v[2],
        v[0],
        v[1],
        v[2],
    )
}

/// The same public serving configuration as the already admitted typed fixture.
fn serving(context: &EphemerisContext) -> ServingRequest<'_> {
    ServingRequest {
        ctx: context,
        delta_t_model: DeltaTModel::Smh2016,
        iers_enabled: false,
        observer: context.observer(),
        tier_policy: TierPolicy::AttachOrder,
        skip_closed: false,
    }
}

/// Check the explicit same-owner busy refusal without displaying native results.
fn busy<T>(result: Result<T>) {
    match result {
        Err(KerykeionError::InvalidConfiguration(message)) => {
            assert!(message == "Horizons context is already in use");
        }
        _ => panic!("same-owner reentry did not retain its explicit busy refusal"),
    }
}

/// Seed only the actual sealed client's existing cache, then enter native code.
/// A trace callback re-enters both scalar and typed services on that same owner;
/// no replacement provider or nested observer hides the original callbacks.
fn run_child() {
    let backend = LibEphemerisBackend::with_discovered_setup_in(
        LebDiscoveryOptions {
            directory: Some("/definitely/absent-horizons-typed-spk".into()),
            tier: Some("medium".into()),
            ..Default::default()
        },
        &LebDiscoveryEnv {
            mode: Some("horizons".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let context = EphemerisContext::new()
        .with_mode(ProviderMode::HorizonsRemote)
        .with_tier(Tier::Medium)
        .with_network_policy(Some(NetworkPolicy::Sealed))
        .with_horizons_config(HorizonsConfig::default())
        .unwrap();
    let request = PositionRequest {
        julian_day: 2_451_545.0,
        body: crate::configuration::settings::BodyId(4),
        point: AstrologicalPoint::Mars,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::TrueGeocentric,
        observer: None,
        planetocentric_center: None,
    };
    let flags = FLG_SWIEPH | FLG_SPEED | FLG_TRUEPOS;
    let expected = crate::backend::libephemeris::horizons_test_input::seeded_position(
        serving(&context),
        request.julian_day,
        4,
        flags,
        true,
        &vector,
    )
    .unwrap();
    let equatorial = crate::backend::libephemeris::horizons_test_input::seeded_position(
        serving(&context),
        request.julian_day,
        4,
        flags | FLG_EQUATORIAL,
        true,
        &vector,
    )
    .unwrap();
    *backend.horizons_context.as_ref().unwrap().lock().unwrap() = Some(context.clone());
    let backend = Arc::new(backend);
    let calls = Arc::new(AtomicUsize::new(0));
    let nested_owner = Arc::clone(&backend);
    let nested_calls = Arc::clone(&calls);
    let nested_request = request.clone();
    let sink: trace::TraceEventSink = Arc::new(move |event| {
        if matches!(event, TraceEvent::Record { body: 4, .. })
            && nested_calls.fetch_add(1, Ordering::SeqCst) == 0
        {
            busy(nested_owner.delta_t_days(nested_request.julian_day));
            busy(nested_owner.position(&nested_request));
        }
    });
    let token = backend.start_tracing();
    trace::try_record(900, "parent marker").unwrap();
    let (actual, _) = trace::capture_events_with_sink(|| backend.position(&request), sink);
    let actual = actual.expect("outer cached native query must succeed");
    assert!(
        calls.load(Ordering::SeqCst) >= 1,
        "the native callback was not reached"
    );
    assert!(
        [
            actual.longitude,
            actual.latitude,
            actual.distance,
            actual.longitude_speed,
            actual.latitude_speed,
            actual.distance_speed
        ]
        .map(f64::to_bits)
            == expected.0.map(f64::to_bits),
        "outer native words changed"
    );
    assert!(actual.declination.to_bits() == equatorial.0[1].to_bits());
    let result = backend.trace_results().unwrap();
    assert!(result.get(&900).map(String::as_str) == Some("parent marker"));
    assert!(result.get(&4).map(String::as_str) == Some("Horizons"));
    assert!(
        backend.reset_tracing(token),
        "reentry replaced the parent generation"
    );
    assert!(!trace::is_active());

    // An actual native failure must release the query owner and any local trace.
    let mut invalid = request.clone();
    invalid.julian_day = f64::NAN;
    let native_error = libephemeris_core::positions::calc_horizons_ut(
        serving(&context),
        invalid.julian_day,
        4,
        flags,
    )
    .unwrap_err();
    let expected_error = map_leb_error("position", invalid.julian_day, native_error);
    let actual_error = backend.position(&invalid).unwrap_err();
    assert!(std::mem::discriminant(&actual_error) == std::mem::discriminant(&expected_error));
    assert!(actual_error.kind() == expected_error.kind());
    assert!(actual_error.to_string() == expected_error.to_string());
    assert!(!trace::is_active());
    assert!(backend.delta_t_days(request.julian_day).is_ok());
    assert!(backend.position(&request).is_ok());
    assert!(!trace::is_active());
}

#[test]
fn horizons_trace_sink_reentry_is_bounded_and_restores_owner() {
    if std::env::var_os(CHILD).as_deref() == Some(std::ffi::OsStr::new("1")) {
        run_child();
        return;
    }
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", TEST, "--test-threads=1"])
        .env(CHILD, "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn isolated native reentry control");
    let mut child = ChildGuard(child);
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(status) = child.0.try_wait().expect("read child status") {
            assert!(status.success(), "isolated native reentry control failed");
            return;
        }
        assert!(
            Instant::now() < deadline,
            "native trace reentry exceeded its three-second bound"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
