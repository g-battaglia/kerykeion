//! Check format selection, warning precedence and writing to files and streams.

use super::*;

#[test]
fn checked_aspect_arithmetic_keeps_invalid_and_unexpected_exit_roles() {
    use kerykeion_core::rendering::aspect_grids::AspectListError;
    for (error, expected) in [
        (
            AspectListError::Value("cannot convert float NaN to integer"),
            4,
        ),
        (
            AspectListError::Overflow("cannot convert float infinity to integer"),
            1,
        ),
        (AspectListError::ZeroDivision("division by zero"), 1),
    ] {
        let message = error.to_string();
        let error = error.into_library_error();
        assert_eq!(crate::help::exit_code_for(&error), expected);
        assert_eq!(error.to_string(), message);
    }
}

#[test]
fn subject_text_uses_selected_catalog_metadata() {
    let store = test_store();
    let base = "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome --fixed-stars Spica";
    let outcome = run_store(&format!("{base} -f text"), &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Constellation"),
        "missing catalog column"
    );
    assert!(
        outcome.stdout.contains("Virgo"),
        "missing configured constellation"
    );
    let outcome = run_store(&format!("{base} -f json"), &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("subject");
    assert_eq!(
        payload["fixed_stars"].as_array().expect("star list").len(),
        1
    );
    assert!(payload["fixed_stars"][0].get("constellation").is_none());
    std::fs::remove_dir_all(store).expect("remove isolated store");
}

#[test]
fn chart_text_uses_selected_catalog_metadata() {
    let store = test_store();
    let mut recipe = rome_recipe();
    recipe["active_fixed_stars"] = serde_json::json!(["Spica"]);
    write_recipe(&store, "stars", &recipe);
    write_recipe(&store, "plain", &rome_recipe());
    let outcome = run_store("synastry -s stars -S plain -f text", &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Constellation"),
        "missing chart metadata column"
    );
    assert!(
        outcome.stdout.contains("Virgo"),
        "missing configured constellation"
    );
    let outcome = run_store("synastry -s stars -S plain -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("chart");
    assert_eq!(
        payload["first_subject"]["fixed_stars"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    std::fs::remove_dir_all(store).expect("remove isolated store");
}

#[test]
fn envelope_needs_json() {
    let base = "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome";
    let outcome = run(&argv(&format!("{base} -f text --envelope")), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("--envelope wraps the payload"));
    assert!(outcome.stdout.is_empty());
    let outcome = run(&argv(&format!("{base} -f json --envelope")), true);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("envelope is JSON");
    assert!(payload.get("kerykeion").is_some());
    assert!(payload.get("warnings").is_some());
    assert!(payload.get("data").is_some());
    assert_eq!(payload["data"]["name"], "Now");
}

/// Shared completion keeps physical writes and held failures behind warnings.
#[test]
fn shared_completion_keeps_payload_and_warning_precedence() {
    let opts = EmitOpts {
        envelope: false,
        warnings_as_errors: true,
        traceback: false,
    };
    let warnings = vec!["kerykeion: warning: synthetic".to_owned()];
    let file = test_store().join("payload.txt");
    let written = crate::output::emit(
        Ok("payload\n".into()),
        warnings.clone(),
        file.to_str(),
        opts,
    );
    assert_eq!(written.code, EXIT_WARNINGS_AS_ERRORS);
    assert!(written.stdout.is_empty());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "payload\n");
    assert_eq!(written.stderr, "kerykeion: warning: synthetic\n");
    let failed = crate::output::emit(
        Err(RenderRefusal {
            cause: None,
            message: "synthetic refusal".into(),
            code: EXIT_INVALID_INPUT,
        }),
        warnings.clone(),
        None,
        opts,
    );
    assert_eq!(failed.code, EXIT_WARNINGS_AS_ERRORS);
    assert_eq!(
        failed.stderr,
        "kerykeion: warning: synthetic\nkerykeion: error: synthetic refusal\n"
    );
    let blocked = file.join("child.txt");
    let failed_write = crate::output::emit(Ok("unused".into()), warnings, blocked.to_str(), opts);
    assert_eq!(failed_write.code, EXIT_WARNINGS_AS_ERRORS);
    assert!(failed_write.stdout.is_empty());
    assert!(
        failed_write
            .stderr
            .starts_with("kerykeion: warning: synthetic\nkerykeion: error:")
    );
    std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
}

#[test]
fn warnings_as_errors_wins_after_the_payload() {
    let base = Outcome::ok("payload\n".to_owned(), String::new());
    assert_eq!(
        exit_after_warnings(false, true, base).code,
        EXIT_OK,
        "no warnings: the flag is a no-op"
    );
    let base = Outcome::ok("payload\n".to_owned(), "kerykeion: warning: x\n".to_owned());
    let escalated = exit_after_warnings(true, true, base);
    assert_eq!(escalated.code, EXIT_WARNINGS_AS_ERRORS);
    assert_eq!(escalated.stdout, "payload\n", "the payload stays out");
    let base = Outcome::ok(String::new(), String::new());
    assert_eq!(exit_after_warnings(false, false, base).code, EXIT_OK);
}

#[test]
fn format_resolution_prefers_flag_then_suffix_then_pipe() {
    assert_eq!(resolve_format(Some("json"), None, None, true), Ok("json"));
    assert_eq!(
        resolve_format(None, Some("chart.svg"), None, true),
        Ok("svg")
    );
    assert_eq!(resolve_format(None, None, None, true), Ok("text"));
    assert_eq!(resolve_format(None, None, None, false), Ok("json"));
    assert!(resolve_format(Some("yaml"), None, None, true).is_err());
}

#[test]
fn chart_formats_cover_text_xml_svg_envelope_and_file() {
    let store = test_store();
    write_pair(&store);
    let outcome = run_store("synastry -s ada -S bob -f text", &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    assert!(outcome.stdout.contains("Ada"), "report names the subject");
    let outcome = run_store("progression -s ada --target-year 2020 -f xml", &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains("<chart_analysis"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "transit -s ada --to-date 2024-01-15 --to-time 12:00 -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    assert!(outcome.stdout.contains("<svg"), "svg payload");
    let outcome = run_store("composite -s ada -S bob -f json --envelope", &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("envelope JSON parses");
    assert!(payload.get("data").is_some(), "envelope wraps the payload");
    let path = store.join("synastry.json");
    let outcome = run_store(
        &format!("synastry -s ada -S bob -f json -o {}", path.display()),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    assert!(outcome.stdout.is_empty(), "file output stays off stdout");
    let body = std::fs::read_to_string(&path).expect("payload file written");
    let payload: serde_json::Value = serde_json::from_str(&body).expect("file JSON parses");
    assert_eq!(payload["chart_type"], "Synastry");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn info_text_is_json_and_envelope_is_pinned_shape() {
    let json = run(&argv("info houses -f json"), true);
    let text = run(&argv("info houses -f text"), true);
    assert_eq!(
        json.stdout, text.stdout,
        "text renders the JSON tables verbatim"
    );
    let outcome = run(&argv("info houses -f text --envelope"), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("--envelope wraps the payload"));
    let outcome = run(&argv("info houses -f json --envelope"), true);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let body = outcome.stdout;
    assert!(body.starts_with("{\n  \"kerykeion\": {\n    \"generated_at\": "));
    let meta = body.find("\"kerykeion\"").expect("kerykeion");
    let warnings = body.find("\"warnings\"").expect("warnings");
    let data = body.find("\"data\"").expect("data");
    assert!(
        meta < warnings && warnings < data,
        "envelope keeps the pinned key order"
    );
    assert!(body.contains("\"warnings\": []"));
    let payload: serde_json::Value = serde_json::from_str(&body).expect("envelope is JSON");
    assert!(payload["data"].get("letters").is_some());
}

#[test]
fn sample_warnings_dedup_across_samples() {
    let warning = EphemerisWarning {
        code: "no_source".to_owned(),
        point_name: "Chiron".to_owned(),
        body_id: 15,
        requested_jd: 2460310.5,
        message: "omitted".to_owned(),
        coverage_start_jd: None,
        coverage_end_jd: None,
    };
    let fallback = PolarHouseFallback {
        strategy: "substitute_system".to_owned(),
        requested_house_system_identifier: "P".to_owned(),
        requested_house_system_name: None,
        used_house_system_identifier: "O".to_owned(),
        used_house_system_name: None,
        latitude: 70.0,
        used_latitude: 70.0,
        threshold: None,
        obliquity: None,
        affects: Vec::new(),
        message: "polar".to_owned(),
    };
    let sample =
        |warnings: Vec<EphemerisWarning>| kerykeion_core::techniques::ephemeris::EphemerisSample {
            date: "2024-01-01T00:00:00+00:00".to_owned(),
            planets: Vec::new(),
            houses: Vec::new(),
            fixed_stars: None,
            ephemeris_warnings: warnings,
            polar_house_fallbacks: vec![fallback.clone()],
        };
    let lines = sample_warning_lines(&[sample(vec![warning.clone()]), sample(vec![warning])]);
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("[no_source] Chiron omitted"));
    assert!(lines[1].contains("house fallback (substitute_system) → O: polar"));
}

#[test]
fn warning_dedup_sets_stay_separate_across_families() {
    // The pinned `collect_warnings` dedups the ephemeris list and the
    // polar list separately: an ephemeris warning and a fallback whose
    // key triples coincide still warn twice.
    let warning = EphemerisWarning {
        code: "S".to_owned(),
        point_name: "W".to_owned(),
        body_id: 0,
        requested_jd: 2460310.5,
        message: "m".to_owned(),
        coverage_start_jd: None,
        coverage_end_jd: None,
    };
    let fallback = PolarHouseFallback {
        strategy: "S".to_owned(),
        requested_house_system_identifier: "P".to_owned(),
        requested_house_system_name: None,
        used_house_system_identifier: "W".to_owned(),
        used_house_system_name: None,
        latitude: 70.0,
        used_latitude: 70.0,
        threshold: None,
        obliquity: None,
        affects: Vec::new(),
        message: "m".to_owned(),
    };
    let lines = warning_lines_for([&warning], [&fallback]);
    assert_eq!(lines.len(), 2, "separate dedup sets: {lines:?}");
    assert!(lines[0].contains("[S] W m"), "{lines:?}");
    assert!(lines[1].contains("house fallback (S) → W: m"), "{lines:?}");
    // Same-family duplicates still collapse.
    let lines = warning_lines_for([&warning, &warning], [&fallback, &fallback]);
    assert_eq!(lines.len(), 2, "{lines:?}");
}

#[test]
fn envelope_value_keeps_pin_key_order() {
    // The pinned `_wrap_envelope` returns its keys in insertion order
    // (`kerykeion`, `warnings`, `data`; inner `generated_at`, `version`,
    // `backend`); a `serde_json::json!` map would alphabetise them.
    let body = envelope_value(serde_json::json!({"a": 1}), &["[C1] Sun m".to_owned()]).unwrap();
    let top = body.find("\"kerykeion\"").expect("kerykeion");
    let warnings = body.find("\"warnings\"").expect("warnings");
    let data = body.find("\"data\"").expect("data");
    assert!(
        top < warnings && warnings < data,
        "envelope keeps the pinned key order: {body}"
    );
    let meta = body.find("\"generated_at\"").expect("generated_at");
    let version = body.find("\"version\"").expect("version");
    let backend = body.find("\"backend\"").expect("backend");
    assert!(
        meta < version && version < backend,
        "provenance keeps the pinned key order: {body}"
    );
    assert!(
        body.contains("\"warnings\": [\n    \"[C1] Sun m\"\n  ]"),
        "{body}"
    );
}

#[test]
fn subject_readers_reject_missing_and_bad_formats() {
    let store = test_store();
    let outcome = run_store("subject show", &store);
    assert_eq!(outcome.code, EXIT_USAGE);
    let outcome = run_store("subject show ghost", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("No profile named 'ghost'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("subject path ghost", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    let outcome = run_store("subject verify ghost", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    let outcome = run_store("subject list extra", &store);
    assert_eq!(outcome.code, EXIT_USAGE);

    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("subject show ada -f xml", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("Unsupported model type: Profile"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("subject show ada -f svg", &store);
    assert_eq!(outcome.code, EXIT_KERYKEION);
    let outcome = run_store("subject show ada -f json --envelope", &store);
    assert_eq!(outcome.code, EXIT_OK, "envelope: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"data\""), "{}", outcome.stdout);
    let outcome = run_store("subject show ada -f text --envelope", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("--envelope"), "{}", outcome.stderr);
    let outcome = run_store("subject verify ada -f svg", &store);
    assert_eq!(outcome.code, EXIT_KERYKEION);
    let outcome = run_store("subject list -f xml", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn status_text_json_and_formats() {
    let store = test_store();
    let outcome = run_store("status", &store);
    assert_eq!(outcome.code, EXIT_OK, "status: {}", outcome.stderr);
    assert!(outcome.stdout.contains("Backend:"), "{}", outcome.stdout);
    assert!(
        outcome.stdout.contains("libephemeris"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store("status -f json", &store);
    assert_eq!(outcome.code, EXIT_OK);
    let state: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("status metadata is JSON");
    // Source dispatches diagnostics by backend family; the separately reported
    // version identifies the adapted native implementation of that family.
    assert_eq!(state["backend"], "libephemeris");
    assert_eq!(
        state["backend_version"],
        format!(
            "{} (libephemeris)",
            kerykeion_core::backend::libephemeris::BACKEND_ID
        )
    );
    assert!(
        state["ephemeris"]["file_count"]
            .as_u64()
            .is_some_and(|count| count > 0),
        "native LEB file inventory: {state}"
    );
    assert_eq!(state["ephemeris"]["ready"], true);
    let outcome = run_store("status -f xml", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("status renders text or json"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("status -f json --envelope", &store);
    assert_eq!(outcome.code, EXIT_OK, "envelope: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"warnings\""),
        "{}",
        outcome.stdout
    );
    let outcome = run_store("status -f text --envelope", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    let outcome = run_store("status --bogus", &store);
    assert_eq!(outcome.code, EXIT_USAGE);
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn equal_message_polar_fallbacks_keep_first_source_key() {
    let first: kerykeion_core::foundation::models::PolarHouseFallback =
        serde_json::from_value(serde_json::json!({
            "strategy": "substitute_system", "requested_house_system_identifier": "P",
            "used_house_system_identifier": "O", "latitude": 80.0,
            "used_latitude": 80.0, "message": "same warning"
        }))
        .expect("fallback");
    let mut second = first.clone();
    second.strategy = "clamp_latitude".to_owned();
    second.used_house_system_identifier = "P".to_owned();
    let mut lines = Vec::new();
    let mut seen = Vec::new();
    push_fallback_line(&mut lines, &mut seen, &first);
    push_fallback_line(&mut lines, &mut seen, &second);
    assert_eq!(
        lines,
        ["kerykeion: warning: house fallback (substitute_system) → O: same warning"]
    );
}

#[test]
fn format_resolution_treats_empty_explicit_and_dotfiles_as_absent() {
    assert_eq!(
        resolve_format(Some(""), None, Some("xml"), false).expect("format"),
        "xml"
    );
    assert_eq!(
        resolve_format(None, Some(".txt"), None, false).expect("dotfile"),
        "json"
    );
    assert_eq!(
        resolve_format(None, Some("folder.json/no_suffix"), Some("svg"), false).expect("path"),
        "svg"
    );
}

#[test]
fn empty_output_path_returns_prepared_stdout_without_newline_rewrite() {
    assert_eq!(
        crate::output::deliver_payload("prepared", Some("")).expect("stdout"),
        Some("prepared".to_owned())
    );
}

/// The actual native status caller retains the Source oct(mode) presentation.
#[test]
#[cfg(unix)]
fn status_store_permissions_preserve_source_octal_prefix() {
    use std::os::unix::fs::PermissionsExt as _;
    let store = test_store();
    std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o700)).unwrap();
    let outcome = run_store("status --check -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let state: serde_json::Value = serde_json::from_str(&outcome.stdout).unwrap();
    let row = state["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["check"] == "profile store permissions")
        .unwrap();
    assert_eq!(row["status"], "pass");
    assert_eq!(row["detail"], format!("{} is 0o700", store.display()));
    std::fs::remove_dir_all(&store).unwrap();
}

/// Source checks only directory stores, even when a regular file is private.
#[test]
#[cfg(unix)]
fn status_regular_file_store_is_not_reported_as_a_private_directory() {
    use std::os::unix::fs::PermissionsExt as _;
    let directory = test_store();
    let store = directory.join("regular-store");
    std::fs::write(&store, b"caller data").unwrap();
    std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o700)).unwrap();
    let outcome = run_store("status --check -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let state: serde_json::Value = serde_json::from_str(&outcome.stdout).unwrap();
    let row = state["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["check"] == "profile store permissions")
        .unwrap();
    assert_eq!(row["status"], "warn");
    assert_eq!(
        row["detail"],
        format!("{} does not exist yet", store.display())
    );
    assert_eq!(std::fs::read(&store).unwrap(), b"caller data");
    std::fs::remove_dir_all(&directory).unwrap();
}
