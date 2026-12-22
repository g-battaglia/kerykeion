//! Shared fixtures and capability-specific callable-command tests.

use super::*;

/// Exercise the real factory-call consumer without a network or ephemeris call.
/// Complete coordinates bypass GeoNames even when online defaults to true;
/// the missing owned timezone keeps every route before numerical calculation.
fn check_call_subject_factory_online_preparation(kind: &str) {
    use chrono::TimeZone;
    use std::{
        ffi::OsString,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };
    struct Files(PathBuf);
    impl Drop for Files {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    struct Environment(PathBuf);
    impl crate::invocation_services::CommandEnvironment for Environment {
        fn var_os(&self, key: &str) -> Option<OsString> {
            match key {
                "PYTHONTZPATH" => Some(OsString::new()),
                "KERYKEION_EPHE_PATH" => Some(self.0.clone().into_os_string()),
                "KERYKEION_BACKEND" => Some("libephemeris".into()),
                _ => None,
            }
        }
    }
    struct Clock(Arc<AtomicUsize>);
    impl crate::invocation_services::CommandClock for Clock {
        fn now_utc(&self) -> chrono::DateTime<chrono::Utc> {
            self.0.fetch_add(1, Ordering::Relaxed);
            chrono::Utc.with_ymd_and_hms(2023, 6, 15, 12, 0, 0).unwrap()
        }
    }
    let files = Files(test_store());
    let clock_reads = Arc::new(AtomicUsize::new(0));
    let services = Arc::new(crate::invocation_services::CommandServices {
        environment: Some(Arc::new(Environment(files.0.clone()))),
        clock: Some(Arc::new(Clock(clock_reads.clone()))),
        ..Default::default()
    });
    let (method, fields) = match kind {
        "birth" => (
            "from_birth_data",
            "--param year=2023 --param month=6 --param day=15 --param hour=12 --param minute=0",
        ),
        "iso" => (
            "from_iso_utc_time",
            "--param iso_utc_time=2023-06-15T12:00:00Z",
        ),
        "current" => ("from_current_time", ""),
        _ => unreachable!("only the three actual subject factory consumers"),
    };
    let invoke = |fields: &str, mode: &str, globals: &str| {
        let line = format!(
            "{globals} call AstrologicalSubjectFactory.{method} --param name=Probe {fields} --param lat=41.9 --param lng=12.5 --param tz_str=Scope/CallFactory {mode} -f json"
        );
        crate::invocation_services::with_services(services.clone(), || {
            run_impl(&argv(&line), true, Some(&files.0))
        })
    };
    for mode in ["", "--param online=true", "--param online=false"] {
        clock_reads.store(0, Ordering::Relaxed);
        let outcome = invoke(fields, mode, "");
        assert_eq!(outcome.code, EXIT_KERYKEION, "{kind}: {}", outcome.stderr);
        assert!(outcome.stdout.is_empty());
        assert_eq!(
            outcome.stderr,
            "kerykeion: error: Unknown timezone: 'Scope/CallFactory'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York').\n"
        );
        assert_eq!(
            clock_reads.load(Ordering::Relaxed),
            usize::from(kind == "current")
        );
        if kind == "birth" {
            for days in [-1_i64, i64::from(u32::MAX) + 1] {
                let extra = format!("{mode} --param cache_expire_after_days={days}");
                let unused = invoke(fields, &extra, "");
                assert_eq!(unused.code, EXIT_KERYKEION, "{}", unused.stderr);
                assert!(unused.stdout.is_empty());
                assert_eq!(unused.stderr, outcome.stderr);
                assert_eq!(clock_reads.load(Ordering::Relaxed), 0);
            }
            let invalid = "--param year=2023 --param month=13 --param day=15 --param hour=12 --param minute=0";
            let outcome = invoke(invalid, mode, "--traceback");
            assert_eq!(outcome.code, EXIT_KERYKEION);
            assert!(outcome.stdout.is_empty());
            assert_eq!(
                outcome.stderr,
                "ValueError: month must be in 1..12, not 13\n\nThe above exception was the direct cause of the following exception:\n\nKerykeionException: Invalid birth date/time component: month must be in 1..12, not 13. Check year/month/day/hour/minute/seconds are within valid ranges.\n"
            );
            assert_eq!(clock_reads.load(Ordering::Relaxed), 0);
        } else if kind == "iso" {
            let outcome = invoke("--param iso_utc_time=not-a-date", mode, "");
            assert_eq!(outcome.code, EXIT_KERYKEION);
            assert!(outcome.stdout.is_empty());
            assert!(
                outcome
                    .stderr
                    .contains("Invalid ISO UTC timestamp 'not-a-date'")
            );
            assert_eq!(clock_reads.load(Ordering::Relaxed), 0);
        }
    }
}

/// Select the established sealed transport without inheriting live credentials.
/// Existing call argv/cases are unchanged; the isolated owner prevents network,
/// cache/home writes and clock sampling before the expected location failure.
fn run_owned_subject_factory_failure(line: &str, store: &Path) -> Outcome {
    use std::{ffi::OsString, sync::Arc};
    struct Environment(PathBuf);
    impl crate::invocation_services::CommandEnvironment for Environment {
        fn var_os(&self, key: &str) -> Option<OsString> {
            match key {
                "KERYKEION_BACKEND" => Some("libephemeris".into()),
                "KERYKEION_EPHE_PATH" => Some(self.0.clone().into_os_string()),
                "KERYKEION_GEONAMES_CACHE_NAME" => {
                    Some(self.0.join("owned-cache").into_os_string())
                }
                "PYTHONTZPATH" => Some(OsString::new()),
                _ => None,
            }
        }
    }
    struct NoClock;
    impl crate::invocation_services::CommandClock for NoClock {
        fn now_utc(&self) -> chrono::DateTime<chrono::Utc> {
            panic!("lookup failure must precede the selected clock")
        }
    }
    let services = Arc::new(crate::invocation_services::CommandServices {
        environment: Some(Arc::new(Environment(store.to_path_buf()))),
        clock: Some(Arc::new(NoClock)),
        ..Default::default()
    });
    crate::invocation_services::with_services(services, || run_impl(&argv(line), true, Some(store)))
}

/// Select an existing host TZif fixture without a process-environment mutation.
/// Every tested failure precedes the backend and selected clock; absolute paths
/// add no diagnostics, package fallback, network or alternative timezone owner.
fn with_owned_iso_capacity_paths<T>(store: &Path, operation: impl FnOnce() -> T) -> T {
    use std::{ffi::OsString, sync::Arc};
    struct Environment(PathBuf);
    impl crate::invocation_services::CommandEnvironment for Environment {
        fn var_os(&self, key: &str) -> Option<OsString> {
            match key {
                "KERYKEION_BACKEND" => Some("libephemeris".into()),
                "KERYKEION_EPHE_PATH" | "PYTHONTZPATH" => Some(self.0.clone().into_os_string()),
                _ => None,
            }
        }
    }
    struct NoClock;
    impl crate::invocation_services::CommandClock for NoClock {
        fn now_utc(&self) -> chrono::DateTime<chrono::Utc> {
            panic!("ISO conversion failures precede the selected clock")
        }
    }
    let services = Arc::new(crate::invocation_services::CommandServices {
        environment: Some(Arc::new(Environment(store.to_path_buf()))),
        clock: Some(Arc::new(NoClock)),
        ..Default::default()
    });
    crate::invocation_services::with_services(services, operation)
}

/// Exercise only retained parser failures through the real CLI dispatch. The
/// complete offline coordinates keep recipe validation before the factory valid;
/// the sealed services refuse any later clock, network or live timezone work.
fn check_cli_iso_parser_error_channel(stored: bool, traceback: bool) {
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../validation/manifests/rust-core/iso-grammar-cases.json"
    ))
    .unwrap();
    let cases = &manifest["runtime_errors"]["3.12"];
    let store = test_store();
    for raw in ["bad", "2023-13-01"] {
        let expected = &cases[raw];
        assert_eq!(expected["exception"][0], "KerykeionException");
        assert_eq!(expected["exception"][3][0], "ValueError");
        assert_eq!(expected["exception"][5], true);
        let message = expected["error"].as_str().unwrap();
        let detail = expected["exception"][3][1].as_str().unwrap();
        write_recipe(
            &store,
            "iso-parser-error",
            &serde_json::json!({
                "name":"Owned", "mode":"iso_utc", "iso_utc_time":raw,
                "lng":0.0, "lat":0.0, "tz_str":"Scope/ParseUnused", "online":false
            }),
        );
        let command = if stored {
            "natal -s iso-parser-error -f json".to_owned()
        } else {
            format!(
                "call AstrologicalSubjectFactory.from_iso_utc_time --param name=Owned --param iso_utc_time={raw} --param lng=0 --param lat=0 --param tz_str=Scope/ParseUnused --param online=false -f json"
            )
        };
        let line = format!("{}{command}", if traceback { "--traceback " } else { "" });
        let outcome = run_owned_subject_factory_failure(&line, &store);
        assert!(outcome.stdout.is_empty(), "{line}");
        if traceback {
            // Check the structured chain independently of physical frame text.
            let cause = format!("ValueError: {detail}");
            let outer = format!("KerykeionException: {message}");
            let banner = "The above exception was the direct cause of the following exception:";
            let lines: Vec<_> = outcome.stderr.lines().collect();
            for expected_line in [&cause[..], banner, &outer[..]] {
                assert_eq!(
                    lines.iter().filter(|line| **line == expected_line).count(),
                    1,
                    "{line}: missing or repeated {expected_line:?}: {}",
                    outcome.stderr
                );
            }
            let cause_position = lines.iter().position(|line| *line == cause).unwrap();
            let banner_position = lines.iter().position(|line| *line == banner).unwrap();
            let outer_position = lines.iter().position(|line| *line == outer).unwrap();
            assert!(cause_position < banner_position && banner_position < outer_position);
            assert!(outcome.stderr.ends_with(&format!("{outer}\n")), "{line}");
            assert!(
                !outcome
                    .stderr
                    .contains("During handling of the above exception")
            );
        } else {
            assert_eq!(
                outcome.stderr,
                format!("kerykeion: error: {message}\n"),
                "{line}"
            );
        }
        assert_eq!(outcome.code, EXIT_KERYKEION, "{line}: {}", outcome.stderr);
    }
    std::fs::remove_dir_all(store).unwrap();
}

/// Use the same complete offline recipe and sealed services for mode selection.
/// Every expected error precedes timezone acquisition, clock sampling and backend
/// calculation; the selected profile strings are kept exactly as supplied.
fn check_cli_iso_recipe_selection_message(input: serde_json::Value, code: i32, message: &str) {
    let store = test_store();
    write_recipe(&store, "iso-selection", &input);
    let outcome = run_owned_subject_factory_failure("natal -s iso-selection -f json", &store);
    assert!(outcome.stdout.is_empty());
    assert_eq!(outcome.code, code, "{}", outcome.stderr);
    assert_eq!(outcome.stderr, format!("kerykeion: error: {message}\n"));
    std::fs::remove_dir_all(store).unwrap();
}

mod charts;
mod events;
mod registry;
mod returns;
mod series;
mod services;
mod subjects;
mod techniques;
