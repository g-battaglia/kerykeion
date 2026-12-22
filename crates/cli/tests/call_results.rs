//! Essential reportable call result acquisition and selected-output controls.

mod geonames;
use geonames::stack;

/// Real factory results preserve model-before-format and planner error order.
#[test]
fn reportable_call_results_acquire_before_selected_output() {
    let home = std::env::temp_dir().join(format!(
        "kerykeion-call-results-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let run = |args: &[&str]| {
        stack::run(|| {
            kerykeion_cli::run_command_with_store(
                &args.iter().map(|v| (*v).to_owned()).collect::<Vec<_>>(),
                false,
                &home,
            )
        })
    };
    let targets = [
        "ProfectionsFactory.from_subject",
        "FirdariaFactory.from_subject",
        "MutualReceptionsFactory.from_subject",
        "HoraryIndicatorsFactory.from_subject",
    ];
    for target in targets {
        let missing = run(&[
            "call",
            target,
            "-s",
            "__missing_call_result_profile__",
            "--format",
            "wrong",
        ]);
        assert_eq!(missing.code, 4, "{target}: {missing:?}");
        assert!(
            missing.stderr.contains("__missing_call_result_profile__"),
            "{target}: {missing:?}"
        );
        assert!(
            !missing.stderr.contains("unknown format"),
            "{target}: {missing:?}"
        );
    }
    let malformed = run(&["call", targets[0], "--param", "bad", "--format", "wrong"]);
    assert_eq!(malformed.code, 4, "{malformed:?}");
    assert!(
        malformed.stderr.contains("--param expects key=value"),
        "{malformed:?}"
    );
    assert!(!malformed.stderr.contains("unknown format"));
    std::fs::create_dir_all(&home).unwrap();
    let file = home.join("subject.json");
    let recipe = serde_json::json!({"kerykeion_profile":1,"name":"Synthetic profile","input":{"name":"Synthetic profile","date":"1990-07-15","time":"10:30","lat":41.9,"lng":12.5,"tz_str":"Europe/Rome","online":false},"meta":{}});
    std::fs::write(&file, serde_json::to_string(&recipe).unwrap()).unwrap();
    for (index, target) in targets.iter().enumerate() {
        let mut args = vec![
            "call",
            *target,
            "-s",
            file.to_str().unwrap(),
            "--format",
            "json",
        ];
        if index < 2 {
            args.extend(["--param", "target_date=2025-01-01"]);
        } else if index == 3 {
            args.extend(["--param", "is_moon_void=false"]);
        }
        let output = run(&args);
        assert_eq!(output.code, 0, "{target}: {output:?}");
        let value: serde_json::Value = serde_json::from_str(&output.stdout).unwrap();
        assert!(
            value.as_object().is_some_and(|fields| !fields.is_empty()),
            "{target}: {value}"
        );
        assert!(output.stdout.ends_with('\n'));
    }
    std::fs::remove_dir_all(home).unwrap();
}

/// Every local technique family admits its actual parameters/profiles before
/// output; no registry target is added or an astronomical engine substituted.
#[test]
fn whole_technique_result_family_acquires_before_format() {
    let home = std::env::temp_dir().join(format!("kerykeion-whole-call-{}", std::process::id()));
    let run = |args: &[&str]| {
        stack::run(|| {
            kerykeion_cli::run_command_with_store(
                &args.iter().map(|v| (*v).to_owned()).collect::<Vec<_>>(),
                false,
                &home,
            )
        })
    };
    std::fs::create_dir_all(&home).unwrap();
    let peer = geonames::Peer::new(503);
    let run_default_factory = |args: &[&str]| {
        let (stdout, stderr, code) = peer.run(args, &home);
        kerykeion_cli::CommandOutcome {
            stdout,
            stderr,
            code,
        }
    };
    let subjects = [
        "ZodiacalReleasingFactory.from_subject",
        "DominantsFactory.from_subject",
        "MidpointFactory.compute",
        "MidpointFactory.compute_active_midpoint_points",
        "PrimaryDirectionsFactory.compute",
        "PrimaryDirectionsFactory.compute_speculum",
        "AstroCartographyFactory.compute",
        "PlanetaryNodesFactory.from_subject",
        "RelocatedChartFactory.relocate",
        "SolarArcFactory.compute",
        "SolarArcFactory.compute_directed_subject",
        "FixedStarDiscoveryFactory.find_prominent_stars",
        "SecondaryProgressionFactory.compute",
        "SecondaryProgressionFactory.compute_full",
    ];
    for target in subjects {
        let result = run(&[
            "call",
            target,
            "-s",
            "__missing_whole_technique__",
            "--format",
            "wrong",
        ]);
        assert_eq!(result.code, 4, "{target}: {result:?}");
        assert!(
            result.stderr.contains("__missing_whole_technique__"),
            "{target}: {result:?}"
        );
        assert!(
            !result.stderr.contains("unknown format"),
            "{target}: {result:?}"
        );
    }
    let parameter_targets = [
        "SunTimesFactory.from_date",
        "PlanetaryHoursFactory.from_datetime",
        "VoidOfCourseMoonFactory.from_datetime",
        "VoidOfCourseMoonFactory.from_iso_range",
        "EphemerisDataFactory.get_ephemeris_data",
        "EphemerisDataFactory.get_ephemeris_data_as_astrological_subjects",
        "AstrologicalSubjectFactory.from_birth_data",
        "AstrologicalSubjectFactory.from_iso_utc_time",
        "AstrologicalSubjectFactory.from_current_time",
        "DominantsFactory.from_birth_data",
    ];
    for target in parameter_targets {
        let args = ["call", target, "--format", "wrong"];
        let default_factory = matches!(
            target,
            "AstrologicalSubjectFactory.from_birth_data"
                | "AstrologicalSubjectFactory.from_current_time"
        );
        let result = if default_factory {
            run_default_factory(&args)
        } else {
            run(&args)
        };
        if default_factory {
            assert!(result.stdout.is_empty());
            assert_eq!(result.code, 7);
            assert_eq!(
                result.stderr,
                "kerykeion: error: GeoNames request failed: HTTP status 503\n"
            );
        } else {
            assert_eq!(result.code, 4, "{target}: {result:?}");
        }
        assert!(
            !result.stderr.contains("unknown format"),
            "{target}: {result:?}"
        );
    }
    assert_eq!(peer.requests().len(), 2);
    let sun = run(&["call", "SunTimesFactory.from_date", "--format", "wrong"]);
    // The positional missing group precedes the keyword-only locations and
    // selected format. Keep both clean text and the actual TypeError carrier.
    let missing_sun = "SunTimesFactory.from_date() missing 3 required positional arguments: 'year', 'month', and 'day'";
    assert_eq!(sun.code, 4, "{sun:?}");
    assert!(sun.stdout.is_empty());
    assert_eq!(sun.stderr, format!("kerykeion: error: {missing_sun}\n"));
    let traced_sun = run(&[
        "--traceback",
        "call",
        "SunTimesFactory.from_date",
        "--format",
        "wrong",
    ]);
    assert_eq!(traced_sun.code, 4, "{traced_sun:?}");
    assert!(traced_sun.stdout.is_empty());
    assert_eq!(traced_sun.stderr, format!("TypeError: {missing_sun}\n"));
    let methods = run(&[
        "call",
        "DominantsFactory.available_methods",
        "--format",
        "json",
    ]);
    assert_eq!(methods.code, 0, "{methods:?}");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&methods.stdout).unwrap(),
        serde_json::json!(["almuten_figuris", "elemental", "modern"])
    );
    let sun_args = [
        "call",
        "SunTimesFactory.from_date",
        "--param",
        "year=2025",
        "--param",
        "month=1",
        "--param",
        "day=1",
        "--param",
        "latitude=41.9",
        "--param",
        "longitude=12.5",
        "--param",
        "tz_str=Europe/Rome",
        "--format",
        "json",
    ];
    let output = run(&sun_args);
    assert_eq!(output.code, 0, "{output:?}");
    let value: serde_json::Value = serde_json::from_str(&output.stdout).unwrap();
    assert!(value.get("sunrise").is_some(), "{value}");
    if home.exists() {
        std::fs::remove_dir_all(home).unwrap();
    }
}
/// File-backed arguments retain their raw planned scalars until acquisition.
mod file_subject_slot_admission {
    use serde_json::{Value, json};

    /// Reuse the retained schema-valid input; no backend calculates this chart.
    fn subject() -> Value {
        serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../validation/references/reference-aspects/first_subject.json"
        )))
        .unwrap()
    }

    /// Enter actual file coercion and CLI planning/acquisition with an owned
    /// environment. Only the owned JSON input is written, then removed before
    /// assertions inspect the outcome; no profile casting or lookup is requested.
    fn invoke(document: &Value, admitted: bool) -> kerykeion_cli::CommandOutcome {
        struct Environment(std::path::PathBuf);
        impl kerykeion_cli::invocation_services::CommandEnvironment for Environment {
            fn var_os(&self, key: &str) -> Option<std::ffi::OsString> {
                match key {
                    "HOME" | "XDG_CONFIG_HOME" => Some(self.0.clone().into_os_string()),
                    _ => None,
                }
            }
        }
        let home = std::env::temp_dir().join(format!(
            "kerykeion-file-subject-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&home).unwrap();
        let path = home.join("subject.json");
        std::fs::write(&path, serde_json::to_vec(document).unwrap()).unwrap();
        // The same owner is called by plan_call. Successful model admission
        // retains raw JSON, rather than replacing it with its converted model.
        let planned = kerykeion_cli::call::cli_introspect::coerce_value(
            &kerykeion_cli::call::cli_introspect::CliAnnotation::Subject,
            path.to_str().unwrap(),
        );
        if admitted {
            let kerykeion_cli::call::cli_introspect::CoercedValue::ModelDocument { json, .. } =
                planned.unwrap()
            else {
                panic!("subject file must retain its model document");
            };
            assert_eq!(json, *document);
        } else {
            assert!(planned.is_err());
        }
        let services = std::sync::Arc::new(kerykeion_cli::invocation_services::CommandServices {
            environment: Some(std::sync::Arc::new(Environment(home.clone()))),
            ..Default::default()
        });
        let outcome = super::stack::run(|| {
            kerykeion_cli::run_command_with_services(
                &[
                    "call".to_owned(),
                    "MutualReceptionsFactory.from_subject".to_owned(),
                    "--param".to_owned(),
                    format!("subject={}", path.display()),
                    "--format".to_owned(),
                    "json".to_owned(),
                ],
                false,
                services,
            )
        });
        std::fs::remove_dir_all(home).unwrap();
        outcome
    }

    /// Ordinary accepted bool scalars must survive the consuming subject read,
    /// after the planner has already admitted and retained their original JSON.
    #[test]
    fn file_subject_slot_preserves_admitted_boolean_scalars() {
        let original = subject();
        let baseline = invoke(&original, true);
        assert_eq!(baseline.code, 0, "{baseline:?}");
        assert!(baseline.stderr.is_empty(), "{baseline:?}");
        let expected: Value = serde_json::from_str(&baseline.stdout).unwrap();
        assert!(expected["receptions"].is_array());
        for raw in [json!("TrUe"), json!(1)] {
            let mut document = original.clone();
            document["is_diurnal"] = raw;
            let outcome = invoke(&document, true);
            assert_eq!(outcome.code, 0, "{outcome:?}");
            assert!(outcome.stderr.is_empty(), "{outcome:?}");
            assert_eq!(
                serde_json::from_str::<Value>(&outcome.stdout).unwrap(),
                expected
            );
        }
    }

    /// Required/null sect and invalid names fail during initial file coercion
    /// before subject acquisition, with a clear native model-admission error.
    #[test]
    fn file_subject_slot_keeps_prior_required_and_location_errors() {
        let original = subject();
        for (value, hint) in [(None, "is_diurnal"), (Some(Value::Null), "null")] {
            let mut document = original.clone();
            document.as_object_mut().unwrap().remove("is_diurnal");
            if let Some(value) = value {
                document["is_diurnal"] = value;
            }
            let outcome = invoke(&document, false);
            assert_eq!(outcome.code, 4, "{outcome:?}");
            assert!(outcome.stdout.is_empty(), "{outcome:?}");
            assert!(outcome.stderr.starts_with("kerykeion: error:"));
            assert!(outcome.stderr.contains(hint), "{outcome:?}");
        }
        let mut document = original;
        document["name"] = json!([]);
        let outcome = invoke(&document, false);
        assert_eq!(outcome.code, 4, "{outcome:?}");
        assert!(outcome.stdout.is_empty(), "{outcome:?}");
        assert!(outcome.stderr.starts_with("kerykeion: error:"));
        assert!(outcome.stderr.contains("string"), "{outcome:?}");
    }
}

/// The real report command consumes stored reception names through its existing
/// model union. No subject, factory or ephemeris produces or repairs these rows.
#[test]
fn stored_reception_report_cli_enforces_classical_names_and_keeps_empty_default() {
    use serde_json::{Value, json};
    let store = std::env::temp_dir().join(format!(
        "kerykeion-reception-report-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&store).unwrap();
    let path = store.join("receptions.json");
    let invoke = |document: &Value| {
        std::fs::write(&path, serde_json::to_vec(document).unwrap()).unwrap();
        stack::run(|| {
            kerykeion_cli::run_command_with_store(
                &[
                    "call".to_owned(),
                    "ReportGenerator.generate_report".to_owned(),
                    "--param".to_owned(),
                    format!("model={}", path.display()),
                    "--format".to_owned(),
                    "json".to_owned(),
                ],
                false,
                &store,
            )
        })
    };
    let pair = json!({"first_planet":"Sun", "second_planet":"Moon", "reception_type":"domicile"});
    let document = json!({"receptions":[pair.clone()]});
    let valid = invoke(&document);
    assert_eq!(valid.code, 0, "{valid:?}");
    assert!(valid.stderr.is_empty(), "{valid:?}");
    let report: String = serde_json::from_str(&valid.stdout).unwrap();
    for text in ["Mutual Receptions", "Sun", "Moon", "Domicile"] {
        assert!(report.contains(text), "missing stored report field {text}");
    }
    for field in ["first_planet", "second_planet"] {
        for invalid in [
            json!("Uranus"),
            json!("sun"),
            json!(" Sun"),
            Value::Null,
            json!(31),
        ] {
            let mut pair = pair.clone();
            pair[field] = invalid;
            let outcome = invoke(&json!({"receptions":[pair]}));
            assert_eq!(outcome.code, 4, "{field}: {outcome:?}");
            assert!(outcome.stdout.is_empty(), "{outcome:?}");
            assert!(
                outcome.stderr.contains(concat!(
                    "matches none of ['SingleChartDataModel', 'DualChartDataModel', ",
                    "'AstrologicalSubjectModel', 'MoonPhaseOverviewModel', 'ProfectionsModel', ",
                    "'FirdariaModel', 'HoraryIndicatorsModel', 'MutualReceptionsModel', ",
                    "'DominantsModel', 'ZodiacalReleasingModel']"
                )),
                "{outcome:?}"
            );
        }
    }
    let implicit = invoke(&json!({}));
    let explicit = invoke(&json!({"receptions":[]}));
    assert_eq!(implicit.code, 0, "{implicit:?}");
    assert_eq!(explicit.code, 0, "{explicit:?}");
    assert_eq!(implicit.stdout, explicit.stdout);
    let report: String = serde_json::from_str(&implicit.stdout).unwrap();
    assert!(report.contains("No mutual receptions between the classical planets."));
    std::fs::remove_dir_all(store).unwrap();
}

/// Stored Firdaria sub-lords are validated before the existing report union
/// selects its later default reception model. Major-period lords remain text.
#[test]
fn stored_firdaria_sub_lords_use_classical_admission_in_the_report_command() {
    use serde_json::{Value, json};
    let store = std::env::temp_dir().join(format!(
        "kerykeion-firdaria-sub-lord-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&store).unwrap();
    let path = store.join("firdaria.json");
    let invoke = |document: &Value| {
        std::fs::write(&path, serde_json::to_vec(document).unwrap()).unwrap();
        stack::run(|| {
            kerykeion_cli::run_command_with_store(
                &[
                    "call".to_owned(),
                    "ReportGenerator.generate_report".to_owned(),
                    "--param".to_owned(),
                    format!("model={}", path.display()),
                    "--format".to_owned(),
                    "json".to_owned(),
                ],
                false,
                &store,
            )
        })
    };
    let sub = json!({"lord":"Moon","start":"00012","end":"00013"});
    let period = json!({"lord":"North_Node","years":3,"age_start":12,"age_end":15,"start":"00012","end":"00015","sub_periods":[sub.clone()]});
    let document =
        json!({"is_diurnal":true,"periods":[period.clone()],"current":period,"current_sub":sub});
    let valid = invoke(&document);
    assert_eq!(valid.code, 0, "{valid:?}");
    assert!(valid.stderr.is_empty(), "{valid:?}");
    let report: String = serde_json::from_str(&valid.stdout).unwrap();
    for text in [
        "Firdaria Summary",
        "Current Sub-Lord",
        "Moon",
        "00012",
        "00013",
    ] {
        assert!(report.contains(text), "missing stored report field {text}");
    }
    let fallback = invoke(&json!({}));
    assert_eq!(fallback.code, 0, "{fallback:?}");
    let text: String = serde_json::from_str(&fallback.stdout).unwrap();
    assert!(text.contains("No mutual receptions between the classical planets."));
    for pointer in [
        "/current_sub/lord",
        "/current/sub_periods/0/lord",
        "/periods/0/sub_periods/0/lord",
    ] {
        for invalid in [json!("North_Node"), json!("moon"), Value::Null] {
            let mut supplied = document.clone();
            *supplied.pointer_mut(pointer).unwrap() = invalid;
            let actual = invoke(&supplied);
            assert_eq!(actual.code, 0, "{pointer}: {actual:?}");
            assert!(actual.stderr.is_empty(), "{actual:?}");
            assert_eq!(actual.stdout, fallback.stdout, "{pointer}");
        }
    }
    let mut omitted = document.clone();
    omitted.as_object_mut().unwrap().remove("current_sub");
    let implicit = invoke(&omitted);
    omitted["current_sub"] = Value::Null;
    let explicit = invoke(&omitted);
    assert_eq!(implicit.code, 0, "{implicit:?}");
    assert_eq!(explicit.code, 0, "{explicit:?}");
    assert_eq!(implicit.stdout, explicit.stdout);
    let text: String = serde_json::from_str(&implicit.stdout).unwrap();
    assert!(text.contains("Firdaria Summary"));
    assert!(!text.contains("Current Sub-Lord"));
    std::fs::remove_dir_all(store).unwrap();
}
