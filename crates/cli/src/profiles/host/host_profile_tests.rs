//! Host-profile preparation, checked failures and stored acquisition regressions.
//! Kept beneath the host owner so tests can inspect its private value context.

use super::super::acquisition::with_stored_profiles_and_output;
use super::*;
use crate::Path;

use std::{
    ffi::OsString,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

/// Supply only this invocation's timezone search path without changing process state.
/// The counter observes selection reads; absent services never fall back to the host.
fn with_timezone_path<R>(path: OsString, operation: impl FnOnce(&AtomicUsize) -> R) -> R {
    struct Environment {
        path: OsString,
        reads: Arc<AtomicUsize>,
    }
    impl crate::invocation_services::CommandEnvironment for Environment {
        fn var_os(&self, name: &str) -> Option<OsString> {
            if name == "PYTHONTZPATH" {
                self.reads.fetch_add(1, Ordering::Relaxed);
                Some(self.path.clone())
            } else {
                None
            }
        }
    }
    let reads = Arc::new(AtomicUsize::new(0));
    let services = Arc::new(crate::invocation_services::CommandServices {
        environment: Some(Arc::new(Environment {
            path,
            reads: reads.clone(),
        })),
        ..Default::default()
    });
    crate::invocation_services::with_services(services, || operation(&reads))
}

/// Own a real host TZif under the recipe's ordinary missing-zone default key.
/// The selected UTC+2 file distinguishes host bytes from embedded Etc/GMT (UTC).
struct IsoHostZone(std::path::PathBuf);
impl IsoHostZone {
    /// Copy one selected host file into an isolated directory; setup failures fail the test.
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "kerykeion-cli-iso-host-{}-{stamp}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(directory.join("Etc")).unwrap();
        std::fs::copy("/usr/share/zoneinfo/Etc/GMT-2", directory.join("Etc/GMT")).unwrap();
        Self(directory)
    }
}
impl Drop for IsoHostZone {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Build an incomplete offline ISO recipe before its real merge/preparation stages.
fn incomplete_iso_recipe(raw: &str) -> ProfileRecipe {
    ProfileRecipe {
        mode: Some("iso_utc".into()),
        iso_utc_time: Some(raw.into()),
        online: Some(false),
        seconds: Some(42),
        is_dst: Some(true),
        ..Default::default()
    }
}

#[test]
fn iso_incomplete_profiles_refuse_empty_host_paths_before_frame_options() {
    with_timezone_path(OsString::new(), |reads| {
        let mut recipe = incomplete_iso_recipe("2023-06-15T23:30:17Z");
        recipe.zodiac_type = Some("not-a-zodiac".into());
        let mut context = HostProfileContext::default();
        let error =
            recipe_to_birth_data_host("owned", &mut recipe, None, false, &mut context).unwrap_err();
        assert!(
            matches!(error, RecipePreparationError::Subject(HostSubjectError::Timezone(
                kerykeion_core::foundation::time::iso_local::HostPreparationError::Lookup {
                    ref key,
                    cause: kerykeion_core::foundation::host_timezone::HostTimezoneError::NotFound(_),
                }
            )) if key == "Etc/GMT")
        );
        assert_eq!(reads.load(Ordering::Relaxed), 1);
        assert!(context.prepared_offset.is_none());
        assert!(context.iso_source.is_none());
    });
    with_timezone_path(OsString::new(), |reads| {
        let mut recipe = incomplete_iso_recipe("not-an-instant");
        let mut context = HostProfileContext::default();
        assert!(matches!(
            recipe_to_birth_data_host("owned", &mut recipe, None, false, &mut context),
            Err(RecipePreparationError::Subject(HostSubjectError::Subject(KerykeionError::ApplicationWithCause { ref message, .. })))
                if message.starts_with("Invalid ISO UTC timestamp")
        ));
        assert_eq!(reads.load(Ordering::Relaxed), 0);
    });
    with_timezone_path(OsString::from("relative"), |reads| {
        let mut recipe = incomplete_iso_recipe("2023-06-15T23:30:17Z");
        let mut context = HostProfileContext::default();
        let error =
            recipe_to_birth_data_host("owned", &mut recipe, None, false, &mut context).unwrap_err();
        let outcome = context.forward(error.into_outcome(false));
        assert_eq!(outcome.code, EXIT_KERYKEION);
        assert!(outcome.stdout.is_empty());
        assert!(
            outcome.stderr.starts_with(
                "kerykeion: warning: Ignoring relative PYTHONTZPATH entry: relative\n"
            )
        );
        assert_eq!(reads.load(Ordering::Relaxed), 1);
    });
}

#[test]
fn iso_incomplete_profiles_retain_selected_host_wall_and_context() {
    let zone = IsoHostZone::new();
    with_timezone_path(zone.0.clone().into_os_string(), |reads| {
        let raw = "2023-06-15T23:30:17.987654Z";
        let mut direct = HostProfileContext::default();
        let wall = direct
            .iso_wall(raw, 51.5074, 0.0, "Etc/GMT".into())
            .unwrap();
        assert_eq!(direct.prepared_offset, Some(7200));
        assert_eq!(direct.iso_source.as_ref().unwrap().raw, raw);
        assert_eq!(
            (
                wall.year,
                wall.month,
                wall.day,
                wall.hour,
                wall.minute,
                wall.seconds
            ),
            (2023, 6, 16, 1, 30, 17)
        );
        assert_eq!(wall.lmt_offset_seconds, Some(7200));
        assert_eq!(
            (wall.lat, wall.lng, wall.tz_str.as_str()),
            (51.5074, 0.0, "Etc/GMT")
        );
        for mode in [Some("iso_utc"), None] {
            let mut recipe = incomplete_iso_recipe(raw);
            recipe.mode = mode.map(str::to_owned);
            let mut context = HostProfileContext::default();
            let data =
                recipe_to_birth_data_host("owned", &mut recipe, None, false, &mut context).unwrap();
            assert_eq!(
                (
                    data.year,
                    data.month,
                    data.day,
                    data.hour,
                    data.minute,
                    data.seconds
                ),
                (Some(2023), Some(6), Some(16), Some(1), Some(30), 17)
            );
            assert_eq!(
                (data.lat, data.lng, data.tz_str.as_deref()),
                (Some(51.5074), Some(0.0), Some("Etc/GMT"))
            );
            assert_eq!(data.lmt_offset_seconds, Some(7200));
            assert_eq!(data.is_dst, None);
            assert!(!data.online);
            assert_eq!(context.prepared_offset, Some(7200));
            let source = context
                .iso_source
                .as_ref()
                .expect("ISO round-trip owner retained");
            assert_eq!(source.raw, raw);
            assert_eq!(source.key, "Etc/GMT");
            assert_eq!(source.utc.nanosecond(), 987_654_000);
            assert!(context.civil_paths.is_none());
            assert!(context.diagnostics.is_empty());
        }
        assert_eq!(reads.load(Ordering::Relaxed), 3);
        std::fs::write(zone.0.join("Etc/GMT"), b"invalid selected TZif").unwrap();
        let mut recipe = incomplete_iso_recipe(raw);
        let mut context = HostProfileContext::default();
        assert!(matches!(
            recipe_to_birth_data_host("owned", &mut recipe, None, false, &mut context),
            Err(RecipePreparationError::Subject(HostSubjectError::Timezone(
                kerykeion_core::foundation::time::iso_local::HostPreparationError::Lookup {
                    ref key,
                    cause: kerykeion_core::foundation::host_timezone::HostTimezoneError::InvalidTzif { .. },
                }
            ))) if key == "Etc/GMT"
        ));
        assert_eq!(reads.load(Ordering::Relaxed), 4);
        assert!(context.prepared_offset.is_none());
        assert!(context.iso_source.is_none());
    });
}

#[test]
fn iso_profile_inconsistent_wall_is_refused_after_calculation() {
    let mut context = HostProfileContext::default();
    let wall = context
        .iso_wall("2023-06-15T00:30:17Z", 41.9, 12.5, "UTC".into())
        .unwrap();
    let data = BirthData {
        year: Some(wall.year),
        month: Some(wall.month),
        day: Some(wall.day),
        hour: Some(wall.hour + 1),
        minute: Some(wall.minute),
        seconds: wall.seconds,
        lat: Some(wall.lat),
        lng: Some(wall.lng),
        tz_str: Some(wall.tz_str),
        online: false,
        calculate_lunar_phase: false,
        ..BirthData::default()
    };
    let backend = crate::current_backend(false).unwrap();
    assert!(matches!(
        context.calculate_with_diagnostics(&backend, &data, &kerykeion_core::subjects::location::SealedTransport, &mut |_| Ok(())),
        Err(HostSubjectError::Subject(KerykeionError::InvalidConfiguration(ref message)))
            if message.contains("Cannot represent 2023-06-15T00:30:17Z in UTC")
    ));
}

#[test]
fn iso_profile_success_keeps_allocations_and_errors_precede_guard() {
    let mut context = HostProfileContext::default();
    let raw = "2023-06-15T00:30:17.987654+00:00";
    let wall = context.iso_wall(raw, 41.9, 12.5, "UTC".into()).unwrap();
    let source = context.iso_source.as_ref().unwrap();
    assert_eq!(source.raw, raw);
    assert_eq!(source.key, "UTC");
    assert_eq!(source.utc.nanosecond(), 987_654_000);
    let mut data = BirthData {
        name: "Keep allocation".into(),
        year: Some(wall.year),
        month: Some(wall.month),
        day: Some(wall.day),
        hour: Some(wall.hour),
        minute: Some(wall.minute),
        seconds: wall.seconds,
        lat: Some(wall.lat),
        lng: Some(wall.lng),
        tz_str: Some(wall.tz_str),
        online: false,
        calculate_lunar_phase: false,
        ..BirthData::default()
    };
    let backend = crate::current_backend(false).unwrap();
    let subject = context
        .calculate_with_diagnostics(
            &backend,
            &data,
            &kerykeion_core::subjects::location::SealedTransport,
            &mut |_| Ok(()),
        )
        .unwrap();
    let name = subject.name.as_ptr();
    let points = subject.active_points.as_ptr();
    let subject = context.check_iso_subject(subject).unwrap();
    assert_eq!(subject.name.as_ptr(), name);
    assert_eq!(subject.active_points.as_ptr(), points);
    data.seconds = 99;
    assert!(matches!(
        context.calculate_with_diagnostics(&backend, &data, &kerykeion_core::subjects::location::SealedTransport, &mut |_| Ok(())),
        Err(HostSubjectError::Subject(KerykeionError::InvalidDateTime(ref message))) if message.contains("seconds")
    ));
}

#[test]
fn host_profile_civil_paths_refuse_empty_selection_without_embedded_fallback() {
    let context = HostProfileContext::civil(
        kerykeion_core::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
            std::ffi::OsStr::new(""),
        )),
    );
    assert!(context.prepared_offset.is_none());
    assert!(context.iso_source.is_none());
    assert!(context.civil_paths.as_ref().unwrap().directories.is_empty());
    let data = BirthData {
        year: Some(2023),
        month: Some(6),
        day: Some(15),
        hour: Some(12),
        minute: Some(30),
        lat: Some(41.9),
        lng: Some(12.5),
        tz_str: Some("UTC".into()),
        online: false,
        calculate_lunar_phase: false,
        ..BirthData::default()
    };
    let backend = crate::current_backend(false).unwrap();
    assert!(matches!(
        context.calculate_with_diagnostics(&backend, &data, &kerykeion_core::subjects::location::SealedTransport, &mut |_| Ok(())),
        Err(HostSubjectError::Timezone(
            kerykeion_core::foundation::time::iso_local::HostPreparationError::Lookup {
                ref key,
                cause: kerykeion_core::foundation::host_timezone::HostTimezoneError::NotFound(_),
            }
        )) if key == "UTC"
    ));
}

#[test]
fn host_profile_diagnostics_forward_success_and_each_failure_without_stdout_changes() {
    let context = HostProfileContext {
        prepared_offset: None,
        source_cache_days: None,
        civil_paths: None,
        iso_source: None,
        diagnostics: vec![
            "kerykeion: warning: Ignoring relative PYTHONTZPATH entry: relative".into(),
        ],
    };
    for outcome in [
        Outcome::ok("payload".into(), "existing warning\n".into()),
        Outcome::fail("lookup", EXIT_INVALID_INPUT),
        Outcome::fail("calculate", EXIT_KERYKEION),
        Outcome::fail("render", EXIT_KERYKEION),
    ] {
        let stdout = outcome.stdout.clone();
        let code = outcome.code;
        let stderr = outcome.stderr.clone();
        let forwarded = context.forward(outcome);
        assert_eq!(forwarded.stdout, stdout);
        assert_eq!(forwarded.code, code);
        assert_eq!(
            forwarded.stderr,
            format!("{}\n{stderr}", context.diagnostics[0])
        );
    }
}

#[test]
fn host_profile_checked_offset_uses_existing_executor_without_embedded_lookup() {
    let backend = crate::current_backend(false).unwrap();
    let data = BirthData {
        year: Some(2023),
        month: Some(10),
        day: Some(29),
        hour: Some(2),
        minute: Some(30),
        lat: Some(41.9),
        lng: Some(12.5),
        tz_str: Some("Scope/Zone".into()),
        online: false,
        calculate_lunar_phase: false,
        ..BirthData::default()
    };
    let context = HostProfileContext {
        prepared_offset: Some(7200),
        source_cache_days: None,
        civil_paths: None,
        iso_source: None,
        diagnostics: vec![],
    };
    assert!(context.iso_source.is_none());
    let subject = context
        .calculate_with_diagnostics(
            &backend,
            &data,
            &kerykeion_core::subjects::location::SealedTransport,
            &mut |_| Ok(()),
        )
        .unwrap();
    assert_eq!(
        subject.iso_formatted_local_datetime,
        "2023-10-29T02:30:00+02:00"
    );
    assert_eq!(subject.tz_str, "Scope/Zone");
    assert!(matches!(
        HostProfileContext::default().calculate_with_diagnostics(
            &backend,
            &data,
            &kerykeion_core::subjects::location::SealedTransport,
            &mut |_| Ok(()),
        ),
        Err(HostSubjectError::Subject(KerykeionError::UnknownTimezone(
            _
        )))
    ));
}
/// Actual generic command consumers retain the existing host preparation and
/// its diagnostics before any selected format or technique/analysis body.
#[test]
fn stored_subject_commands_keep_current_and_iso_host_context() {
    let zone = IsoHostZone::new();
    for (input, key) in [
        (
            serde_json::json!({
                "mode":"current", "online":false, "lat":1., "lng":2.,
                "tz_str":"Scope/Missing", "calculate_lunar_phase":false
            }),
            "Scope/Missing",
        ),
        (
            serde_json::json!({
                "mode":"iso_utc", "online":false,
                "iso_utc_time":"2023-06-15T23:30:17.987654Z",
                "calculate_lunar_phase":false
            }),
            "Etc/GMT",
        ),
    ] {
        std::fs::write(
            zone.0.join("owned.json"),
            serde_json::to_vec(&serde_json::json!({"name":"owned", "input":input})).unwrap(),
        )
        .unwrap();
        for command in [
            vec!["aspects", "-s", "owned", "--format", "wat"],
            vec![
                "call",
                "ProfectionsFactory.from_subject",
                "-s",
                "owned",
                "--format",
                "wat",
            ],
        ] {
            with_timezone_path(OsString::from("relative"), |reads| {
                let args = command
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect::<Vec<_>>();
                let outcome = crate::run_command_with_store(&args, false, &zone.0);
                assert_eq!(outcome.code, EXIT_KERYKEION, "{}", outcome.stderr);
                assert!(outcome.stdout.is_empty());
                assert!(
                    outcome.stderr.starts_with(
                        "kerykeion: warning: Ignoring relative PYTHONTZPATH entry: relative\n"
                    ),
                    "{}",
                    outcome.stderr
                );
                assert!(
                    outcome
                        .stderr
                        .contains(&format!("Unknown timezone: '{key}'")),
                    "{}",
                    outcome.stderr
                );
                assert!(!outcome.stderr.contains("unknown format"));
                assert!(!outcome.stderr.contains("charts the current moment"));
                assert_eq!(reads.load(Ordering::Relaxed), 1);
            });
        }
    }
}
/// Neutral executors inspect the actual prepared packet without astronomy.
/// Earlier diagnostics survive a later profile read or selected output error.
#[test]
fn stored_profiles_retain_prepared_offset_and_diagnostics_through_late_errors() {
    let zone = IsoHostZone::new();
    std::fs::write(
        zone.0.join("owned.json"),
        br#"{"name":"owned","input":{"mode":"iso_utc","online":false,"iso_utc_time":"2023-06-15T23:30:17.987654Z"}}"#,
    ).unwrap();
    let paths = std::env::join_paths([Path::new("outer"), zone.0.as_path()]).unwrap();
    for late in [
        Outcome::ok("original payload".into(), "later warning\n".into()),
        Outcome::fail("later model", EXIT_INVALID_INPUT),
        Outcome::fail("later body", EXIT_KERYKEION),
        Outcome::fail("later format", EXIT_INVALID_INPUT),
        Outcome::fail("later output", EXIT_KERYKEION),
    ] {
        with_timezone_path(paths.clone(), |reads| {
            let expected = (late.code, late.stdout.clone(), late.stderr.clone());
            let outcome = with_stored_profiles_and_output(None, |profiles| {
                let value = profiles
                    .cast_using(
                        &zone.0,
                        Some("owned"),
                        "owned",
                        "-s",
                        false,
                        |context, data| {
                            assert_eq!(context.prepared_offset, Some(7200));
                            assert!(context.civil_paths.is_none());
                            assert_eq!(
                                context.iso_source.as_ref().unwrap().raw,
                                "2023-06-15T23:30:17.987654Z"
                            );
                            assert_eq!(data.lmt_offset_seconds, Some(7200));
                            assert_eq!(data.is_dst, None);
                            assert_eq!(
                                (data.day, data.hour, data.minute, data.seconds),
                                (Some(16), Some(1), Some(30), 17)
                            );
                            Ok(Box::new(String::from("neutral executor result")))
                        },
                    )
                    .unwrap();
                assert_eq!(*value, "neutral executor result");
                late
            });
            assert_eq!((outcome.code, outcome.stdout), (expected.0, expected.1));
            assert_eq!(
                outcome.stderr,
                format!(
                    "kerykeion: warning: Ignoring relative PYTHONTZPATH entry: outer\n{}",
                    expected.2,
                )
            );
            assert_eq!(reads.load(Ordering::Relaxed), 1);
        });
    }
    with_timezone_path(paths, |reads| {
        let outcome = with_stored_profiles_and_output(None, |profiles| {
            profiles
                .cast_using(&zone.0, Some("owned"), "owned", "-s", false, |_, _| Ok(()))
                .unwrap();
            profiles
                .cast_using::<()>(&zone.0, Some("missing"), "owned", "-S", false, |_, _| {
                    panic!("missing profile must not calculate")
                })
                .unwrap_err()
        });
        assert_eq!(outcome.code, EXIT_INVALID_INPUT);
        assert!(outcome.stdout.is_empty());
        assert!(
            outcome
                .stderr
                .starts_with("kerykeion: warning: Ignoring relative PYTHONTZPATH entry: outer\n")
        );
        assert!(outcome.stderr.contains("No profile named 'missing'"));
        assert_eq!(reads.load(Ordering::Relaxed), 1);
    });
}

/// Preparation lines precede a reentrant executor; nested command packets
/// cannot consume the outer packet or leave any borrowed collector live.
#[test]
fn stored_profile_packets_keep_reentrant_order_and_nested_diagnostics_separate() {
    let zone = IsoHostZone::new();
    std::fs::write(
        zone.0.join("owned.json"),
        br#"{"name":"owned","input":{"mode":"iso_utc","online":false,"iso_utc_time":"2023-06-15T23:30:17Z"}}"#,
    ).unwrap();
    let paths = |label: &str| std::env::join_paths([Path::new(label), zone.0.as_path()]).unwrap();
    with_timezone_path(paths("outer"), |outer_reads| {
        let outcome = with_stored_profiles_and_output(None, |profiles| {
            let result = profiles.cast_using::<()>(
                &zone.0, Some("owned"), "owned", "-s", false, |_, _| {
                    with_timezone_path(paths("reentrant"), |reads| {
                        profiles.cast_using(&zone.0, Some("owned"), "owned", "-S", false,
                            |_, _| Ok(())).unwrap();
                        assert_eq!(reads.load(Ordering::Relaxed), 1);
                    });
                    with_timezone_path(paths("nested"), |reads| {
                        let nested = with_stored_profiles_and_output(None, |nested_profiles| {
                            nested_profiles.cast_using(&zone.0, Some("owned"), "nested", "-s", false,
                                |_, _| Ok(())).unwrap();
                            Outcome::ok("nested payload".into(), "nested tail\n".into())
                        });
                        assert_eq!(nested.stdout, "nested payload");
                        assert_eq!(nested.stderr,
                            "kerykeion: warning: Ignoring relative PYTHONTZPATH entry: nested\nnested tail\n");
                        assert_eq!(reads.load(Ordering::Relaxed), 1);
                    });
                    Err(KerykeionError::InternalError("later executor failure".into()).into())
                },
            );
            result.unwrap_err()
        });
        assert_eq!(outcome.code, crate::EXIT_UNEXPECTED);
        assert!(outcome.stdout.is_empty());
        assert_eq!(
            outcome.stderr,
            "kerykeion: warning: Ignoring relative PYTHONTZPATH entry: outer\n\
                 kerykeion: warning: Ignoring relative PYTHONTZPATH entry: reentrant\n\
                 kerykeion: error: later executor failure\n\
                 InternalError(\"later executor failure\")\n\
                 kerykeion: rerun with --traceback to see the full error.\n"
        );
        assert_eq!(outer_reads.load(Ordering::Relaxed), 1);
    });
}
/// A checked timezone failure keeps its actual Source stage at presentation:
/// safe lookup/range wrappers are applications; raw data/IO is invalid input.
#[test]
fn checked_host_errors_keep_lookup_application_and_raw_input_roles() {
    use kerykeion_core::foundation::host_timezone::{HostTimezoneError, HostTimezonePaths};
    use kerykeion_core::foundation::time::iso_local::HostPreparationError;
    use kerykeion_core::subjects::subject::HostSubjectError;
    use std::error::Error;

    let zone = IsoHostZone::new();
    let path = zone.0.join("Etc/GMT");
    std::fs::write(&path, b"owned invalid TZif bytes").unwrap();
    for traceback in [false, true] {
        let cause = HostTimezonePaths::from_python_tzpath(Some(zone.0.as_os_str()))
            .resolve("Etc/GMT")
            .unwrap_err();
        let detail = cause.to_string();
        let checked = HostPreparationError::Lookup {
            key: "Etc/GMT".into(),
            cause,
        };
        assert_eq!(checked.source().unwrap().to_string(), detail);
        let outcome = host_profile_failure(HostSubjectError::Timezone(checked), traceback);
        assert_eq!(outcome.code, EXIT_KERYKEION);
        assert!(outcome.stdout.is_empty());
        assert!(
            outcome
                .stderr
                .contains("Unknown timezone: 'Etc/GMT'. Use a valid IANA timezone name")
        );
        if traceback {
            assert!(outcome.stderr.contains("KerykeionException:"));
            assert!(
                outcome
                    .stderr
                    .contains("ValueError: Invalid TZif file: magic not found\n")
            );
            assert!(!outcome.stderr.contains(&detail));
            assert!(!outcome.stderr.contains("owned invalid TZif bytes"));
        }
    }
    for lookup in [false, true] {
        let io = std::io::Error::from_raw_os_error(13);
        let detail = format!(
            "[Errno 13] Permission denied: {}",
            py_repr(&path.to_string_lossy())
        );
        let cause = HostTimezoneError::Io {
            error: io,
            path: path.clone(),
        };
        let checked = if lookup {
            HostPreparationError::Lookup {
                key: "Etc/GMT".into(),
                cause,
            }
        } else {
            HostPreparationError::Data {
                key: "Etc/GMT".into(),
                cause,
            }
        };
        assert_eq!(
            checked
                .source()
                .unwrap()
                .source()
                .unwrap()
                .downcast_ref::<std::io::Error>()
                .unwrap()
                .raw_os_error(),
            Some(13)
        );
        let outcome = host_profile_failure(HostSubjectError::Timezone(checked), true);
        assert_eq!(
            outcome.code,
            if lookup {
                EXIT_KERYKEION
            } else {
                EXIT_INVALID_INPUT
            }
        );
        assert!(outcome.stderr.contains("PermissionError:"));
        assert!(outcome.stderr.contains(&detail));
        assert!(outcome.stderr.contains(path.to_str().unwrap()));
        if lookup {
            assert!(outcome.stderr.contains("KerykeionException:"));
        }
    }
    let outcome = host_profile_failure(
        HostSubjectError::Timezone(HostPreparationError::Data {
            key: "Etc/GMT".into(),
            cause: HostTimezoneError::InvalidData("owned raw offset failure".into()),
        }),
        true,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("ValueError: owned raw offset failure")
    );
    assert!(!outcome.stderr.contains("Ephemeris backend failure"));
    let outcome = host_profile_failure(
        HostSubjectError::Timezone(HostPreparationError::Application {
            error: KerykeionError::InvalidConfiguration("owned ISO range wrapper".into()),
            cause: Box::new(HostPreparationError::Conversion(
                KerykeionError::UnrepresentableInstant("date value out of range".into()),
            )),
        }),
        true,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION);
    assert!(
        outcome
            .stderr
            .contains("KerykeionException: owned ISO range wrapper")
    );
    assert!(outcome.stderr.contains("date value out of range"));
    let outcome = host_profile_failure(
        HostSubjectError::Subject(KerykeionError::BackendFailure(
            "owned backend refusal".into(),
        )),
        false,
    );
    assert_eq!(outcome.code, crate::EXIT_EPHEMERIS);
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: Ephemeris backend failure: owned backend refusal\n"
    );
}

/// The actual ISO context must preserve a selected lookup failure until the
/// command writer; a DTO must not replace its stage or discard its cause.
#[test]
fn actual_iso_context_retains_checked_lookup_stage_until_outcome() {
    let zone = IsoHostZone::new();
    std::fs::write(zone.0.join("Etc/GMT"), b"owned invalid TZif bytes").unwrap();
    with_timezone_path(zone.0.clone().into_os_string(), |reads| {
        let mut context = HostProfileContext::default();
        let error = context
            .iso_wall("2023-06-15T12:00:00Z", 51.5074, 0.0, "Etc/GMT".into())
            .err()
            .unwrap();
        let outcome = context.forward(host_profile_failure(error, false));
        assert_eq!(outcome.code, EXIT_KERYKEION);
        assert_eq!(
            outcome.stderr,
            "kerykeion: error: Unknown timezone: 'Etc/GMT'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York').\n"
        );
        assert!(context.prepared_offset.is_none());
        assert!(context.iso_source.is_none());
        assert_eq!(reads.load(Ordering::Relaxed), 1);
    });
    // The later valid file must not replace the first selected rejection.
    // These exact bytes reach the count-block unpack in the stdlib reader.
    let fallback = IsoHostZone::new();
    let mut truncated = b"TZif\0".to_vec();
    truncated.extend_from_slice(&[0; 15]);
    std::fs::write(zone.0.join("Etc/GMT"), &truncated).unwrap();
    let paths = std::env::join_paths([zone.0.as_path(), fallback.0.as_path()]).unwrap();
    with_timezone_path(paths, |reads| {
        let mut context = HostProfileContext::default();
        let error = context
            .iso_wall("2023-06-15T12:00:00Z", 51.5074, 0.0, "Etc/GMT".into())
            .err()
            .unwrap();
        let HostSubjectError::Timezone(
            kerykeion_core::foundation::time::iso_local::HostPreparationError::Lookup {
                key,
                cause,
            },
        ) = &error
        else {
            panic!("selected header must retain its checked lookup failure");
        };
        assert_eq!(key, "Etc/GMT");
        assert!(matches!(cause,
            kerykeion_core::foundation::host_timezone::HostTimezoneError::InvalidTzif { bytes, .. }
                if bytes == &truncated));
        let outcome = context.forward(host_profile_failure(error, true));
        assert_eq!(outcome.code, EXIT_KERYKEION);
        assert!(outcome.stdout.is_empty());
        assert_eq!(
            outcome.stderr,
            concat!(
                "struct.error: unpack requires a buffer of 24 bytes\n\n",
                "The above exception was the direct cause of the following exception:\n\n",
                "KerykeionException: Unknown timezone: 'Etc/GMT'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York').\n",
            )
        );
        assert!(context.prepared_offset.is_none());
        assert!(context.iso_source.is_none());
        assert_eq!(reads.load(Ordering::Relaxed), 1);
    });

    // A missing/foreign version or complete header is outside this finite
    // diagnostic. Preserve native detail instead of guessing another cause.
    let mut complete = b"TZif\0".to_vec();
    complete.resize(44, 0);
    for bytes in [b"TZif".to_vec(), b"TZifx".to_vec(), complete] {
        let error = kerykeion_core::foundation::host_timezone::HostTimezoneError::InvalidTzif {
            message: "owned native diagnostic".into(),
            bytes,
        };
        assert_eq!(
            host_timezone_cause(&error),
            ("ValueError", "owned native diagnostic".into())
        );
    }
}
