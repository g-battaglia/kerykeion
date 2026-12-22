//! Real native command clock selection at unchanged subject/provenance stages.
//! Only civil fields and service counts are asserted, never astronomy vectors.
use chrono::{DateTime, Utc};
use kerykeion_cli::{
    invocation_services::{CommandClock, CommandServices},
    run_command_with_services,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

struct SequenceClock {
    values: [DateTime<Utc>; 2],
    calls: AtomicUsize,
}
impl CommandClock for SequenceClock {
    fn now_utc(&self) -> DateTime<Utc> {
        self.values[self.calls.fetch_add(1, Ordering::SeqCst)]
    }
}

#[test]
fn injected_native_clock_keeps_current_and_envelope_sampling_positions() {
    let clock = Arc::new(SequenceClock {
        values: [
            "2001-02-03T04:05:06.789123Z".parse().unwrap(),
            "2002-03-04T05:06:07.987123Z".parse().unwrap(),
        ],
        calls: AtomicUsize::new(0),
    });
    let services = Arc::new(CommandServices {
        clock: Some(clock.clone()),
        ..Default::default()
    });
    let args = [
        "now",
        "--offline",
        "--lat",
        "0",
        "--lng",
        "0",
        "--tz",
        "UTC",
        "--points",
        "Sun",
        "-f",
        "json",
        "--envelope",
    ]
    .map(String::from);
    let outcome = run_command_with_services(&args, false, services.clone());
    assert_eq!(outcome.code, 0, "{}", outcome.stderr);
    let value: serde_json::Value = serde_json::from_str(&outcome.stdout).unwrap();
    assert_eq!(value["data"]["year"], 2001);
    assert_eq!(value["data"]["month"], 2);
    assert_eq!(value["data"]["day"], 3);
    assert_eq!(value["data"]["hour"], 4);
    assert_eq!(value["data"]["minute"], 5);
    assert!(
        value["data"]["iso_formatted_utc_datetime"]
            .as_str()
            .unwrap()
            .starts_with("2001-02-03T04:05:06")
    );
    assert_eq!(
        value["kerykeion"]["generated_at"],
        "2002-03-04T05:06:07+00:00"
    );
    assert_eq!(clock.calls.load(Ordering::SeqCst), 2);
    let invalid = [
        "now", "--city", "Owned", "--lat", "0", "--lng", "0", "--tz", "UTC",
    ]
    .map(String::from);
    let outcome = run_command_with_services(&invalid, false, services);
    assert_eq!(outcome.code, 4, "{}", outcome.stderr);
    assert_eq!(
        clock.calls.load(Ordering::SeqCst),
        2,
        "earlier place refusal sampled the clock"
    );
}
