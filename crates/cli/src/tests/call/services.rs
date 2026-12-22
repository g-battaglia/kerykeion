//! Invocation-local clocks, timezone resolution and online-service ordering.

use super::*;

#[test]
fn call_birth_factory_complete_online_reaches_source_preparation() {
    check_call_subject_factory_online_preparation("birth");
}

#[test]
fn call_iso_factory_complete_online_reaches_source_preparation() {
    check_call_subject_factory_online_preparation("iso");
}

#[test]
fn call_current_factory_complete_online_reaches_source_preparation() {
    check_call_subject_factory_online_preparation("current");
}

#[test]
fn call_timing_factories_use_invocation_timezone_paths_before_calendar_work() {
    let store = test_store();
    for (target, clock) in [
        ("SunTimesFactory.from_date", ""),
        ("PlanetaryHoursFactory.from_datetime", "--param hour=12"),
    ] {
        // Both factories resolve the timezone before validating the civil
        // year. An owned empty TZPATH must fail there, without reaching a
        // system zone, calendar range failure or astronomical backend.
        let outcome = run_owned_subject_factory_failure(
            &format!(
                "call {target} --param year=10000 --param month=6 --param day=15 {clock} --param latitude=0 --param longitude=0 --param tz_str=Etc/UTC -f json"
            ),
            &store,
        );
        assert!(outcome.stdout.is_empty());
        assert_eq!(outcome.code, EXIT_KERYKEION, "{target}: {}", outcome.stderr);
        assert_eq!(
            outcome.stderr,
            "kerykeion: error: Unknown timezone: 'Etc/UTC'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York').\n",
            "{target}"
        );
        let invalid = run_owned_subject_factory_failure(
            &format!(
                "call {target} --param year=10000 --param month=6 --param day=15 {clock} --param latitude=91 --param longitude=0 --param tz_str=Etc/UTC -f json"
            ),
            &store,
        );
        assert!(invalid.stdout.is_empty());
        assert_eq!(
            invalid.code, EXIT_INVALID_INPUT,
            "{target}: {}",
            invalid.stderr
        );
        assert_eq!(
            invalid.stderr,
            "kerykeion: error: Latitude 91 is out of range; it must be between -90 and 90 degrees.\n",
            "{target}"
        );
    }
    for command in ["sun-times", "hours"] {
        // Naive ISO parsing requires no timezone. The same owned path service
        // must reach the actual timing factory after that earlier stage.
        let outcome = run_owned_subject_factory_failure(
            &format!(
                "sky {command} --from 2024-06-15T12:00:00 --lat 0 --lng 0 --tz Etc/UTC -f json"
            ),
            &store,
        );
        assert!(outcome.stdout.is_empty());
        assert_eq!(
            outcome.code, EXIT_KERYKEION,
            "{command}: {}",
            outcome.stderr
        );
        assert_eq!(
            outcome.stderr,
            "kerykeion: error: Unknown timezone: 'Etc/UTC'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York').\n",
            "{command}"
        );
    }
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn sky_aware_timing_bounds_use_invocation_timezone_paths_at_conversion() {
    let store = test_store();
    for command in ["sun-times", "hours"] {
        let outcome = run_owned_subject_factory_failure(
            &format!(
                "sky {command} --from 2024-06-15T12:00:00Z --lat 0 --lng 0 --tz Etc/UTC -f json"
            ),
            &store,
        );
        assert!(outcome.stdout.is_empty());
        assert_eq!(
            outcome.code, EXIT_INVALID_INPUT,
            "{command}: {}",
            outcome.stderr
        );
        assert_eq!(
            outcome.stderr,
            format!("kerykeion: error: {command}: unknown timezone 'Etc/UTC'\n"),
            "{command}"
        );
    }
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn sky_helpers_use_invocation_timezone_paths_only_at_required_stages() {
    use std::{
        ffi::OsString,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };
    struct EmptyPaths(Arc<AtomicUsize>);
    impl crate::invocation_services::CommandEnvironment for EmptyPaths {
        fn var_os(&self, key: &str) -> Option<OsString> {
            assert_eq!(key, "PYTHONTZPATH");
            self.0.fetch_add(1, Ordering::Relaxed);
            Some(OsString::new())
        }
    }
    let reads = Arc::new(AtomicUsize::new(0));
    let services = Arc::new(crate::invocation_services::CommandServices {
        environment: Some(Arc::new(EmptyPaths(reads.clone()))),
        ..Default::default()
    });
    crate::invocation_services::with_services(services, || {
        let error = crate::attach_tz_offset("2024-06-15", Some("Etc/UTC"), "owned").unwrap_err();
        assert_eq!(error.to_string(), "owned: unknown timezone 'Etc/UTC'");
        assert_eq!(reads.load(Ordering::Relaxed), 1);
        let error =
            crate::sky_moment(Some("2024-06-15T12:00:00Z"), "owned", Some("Etc/UTC")).unwrap_err();
        assert_eq!(error.to_string(), "owned: unknown timezone 'Etc/UTC'");
        assert_eq!(reads.load(Ordering::Relaxed), 2);
        let aware = "2024-06-15T12:00:00Z";
        assert_eq!(
            crate::attach_tz_offset(aware, Some("Etc/UTC"), "owned").unwrap(),
            aware
        );
        let naive = crate::sky_moment(Some("2024-06-15"), "owned", Some("Etc/UTC")).unwrap();
        assert!(!naive.is_aware());
        assert_eq!(reads.load(Ordering::Relaxed), 2);
    });
}

#[test]
fn cli_iso_capacity_resolves_the_key_before_utc_projection() {
    let store = test_store();
    for raw in ["0001-01-01T00:00:00+01:00", "9999-12-31T23:59:59-01:00"] {
        write_recipe(
            &store,
            "iso-boundary",
            &serde_json::json!({
                "name":"Boundary", "mode":"iso_utc", "iso_utc_time":raw,
                "lng":0.0, "lat":0.0, "tz_str":"Scope/BoundaryMissing", "online":false
            }),
        );
        for command in [
            format!(
                "call AstrologicalSubjectFactory.from_iso_utc_time --param name=Boundary --param iso_utc_time={raw} --param lng=0 --param lat=0 --param tz_str=Scope/BoundaryMissing --param online=false -f json"
            ),
            "natal -s iso-boundary -f json".to_owned(),
        ] {
            let outcome = run_owned_subject_factory_failure(&command, &store);
            assert_eq!(
                outcome.code, EXIT_KERYKEION,
                "{command}: {}",
                outcome.stderr
            );
            assert!(outcome.stdout.is_empty());
            assert_eq!(
                outcome.stderr,
                "kerykeion: error: Unknown timezone: 'Scope/BoundaryMissing'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York').\n"
            );
        }
    }
    // A genuine parse failure still wins over the same missing timezone.
    let outcome = run_owned_subject_factory_failure(
        "call AstrologicalSubjectFactory.from_iso_utc_time --param name=Boundary --param iso_utc_time=not-a-date --param tz_str=Scope/BoundaryMissing --param online=false -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION);
    assert!(outcome.stdout.is_empty());
    assert!(
        outcome
            .stderr
            .contains("Invalid ISO UTC timestamp 'not-a-date'")
    );
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn cli_iso_capacity_keeps_converter_range_wrapper_and_cause() {
    let store = test_store();
    std::fs::create_dir_all(store.join("Scope")).unwrap();
    std::fs::copy("/usr/share/zoneinfo/Etc/GMT", store.join("Scope/CLIUTC")).unwrap();
    with_owned_iso_capacity_paths(&store, || {
        // Validate the fixture through the existing private wall service only;
        // a successful subject calculation is not needed for this input proof.
        let mut context = crate::profiles::HostProfileContext::default();
        let ordinary = context
            .iso_wall("2023-06-15T12:00:00Z", 0.0, 0.0, "Scope/CLIUTC".into())
            .unwrap();
        assert_eq!(
            (ordinary.year, ordinary.month, ordinary.day, ordinary.hour),
            (2023, 6, 15, 12)
        );
        for raw in ["0001-01-01T00:00:00+01:00", "9999-12-31T23:59:59-01:00"] {
            write_recipe(
                &store,
                "iso-boundary",
                &serde_json::json!({
                    "name":"Boundary", "mode":"iso_utc", "iso_utc_time":raw,
                    "lng":0.0, "lat":0.0, "tz_str":"Scope/CLIUTC", "online":false
                }),
            );
            let message = format!(
                "ISO UTC timestamp '{raw}' is outside the representable date range once converted to 'Scope/CLIUTC': date value out of range."
            );
            for command in [
                format!(
                    "call AstrologicalSubjectFactory.from_iso_utc_time --param name=Boundary --param iso_utc_time={raw} --param lng=0 --param lat=0 --param tz_str=Scope/CLIUTC --param online=false -f json"
                ),
                "natal -s iso-boundary -f json".to_owned(),
            ] {
                for trace in [false, true] {
                    let line = format!("{}{command}", if trace { "--traceback " } else { "" });
                    let outcome = run_impl(&argv(&line), true, Some(&store));
                    assert_eq!(outcome.code, EXIT_KERYKEION, "{line}: {}", outcome.stderr);
                    assert!(outcome.stdout.is_empty());
                    let expected = if trace {
                        format!(
                            "OverflowError: date value out of range\n\nThe above exception was the direct cause of the following exception:\n\nKerykeionException: {message}\n"
                        )
                    } else {
                        format!("kerykeion: error: {message}\n")
                    };
                    assert_eq!(outcome.stderr, expected, "{line}");
                }
            }
        }
    });
    std::fs::remove_dir_all(store).unwrap();
}
