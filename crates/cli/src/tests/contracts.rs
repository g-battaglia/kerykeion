//! Check command services, failures and the order of externally visible effects.

use super::*;

#[test]
fn every_top_level_command_is_wired() {
    // The `other` fallback arm stays unreachable defense: every
    // top-level leaf routes to a real handler (or its group runner),
    // never to "is not wired yet".
    for command in [
        "natal",
        "now",
        "synastry",
        "transit",
        "composite",
        "return",
        "progression",
        "aspects",
        "dominants",
        "moon",
        "relationship-score",
        "ephemeris",
        "transits",
        "status",
        "call",
    ] {
        let outcome = run(&argv(command), true);
        assert!(
            !outcome.stderr.contains("is not wired yet"),
            "command {command} fell through to the pending-slice fallback: {}",
            outcome.stderr
        );
    }
}

#[test]
fn global_switches_strip_before_routing() {
    let (globals, rest) = strip_global_flags(&argv(
        "--traceback --warnings-as-errors natal --date 1990-07-15",
    ))
    .expect("valid prefix switches");
    assert!(globals.traceback);
    assert!(globals.warnings_as_errors);
    assert_eq!(
        rest,
        argv("natal --date 1990-07-15"),
        "only the root switches are consumed"
    );
    let outcome = run(&argv("--traceback --warnings-as-errors --version"), true);
    assert_eq!(outcome.code, EXIT_OK);
}

#[test]
fn info_unique_envelope_abbreviation_preserves_payload() {
    let long = run(&argv("info points --envelope -f json"), false);
    let short = run(&argv("info points --env -fjson"), false);
    assert_eq!(long.code, EXIT_OK);
    assert_eq!(short.code, EXIT_OK);
    assert!(short.stdout.contains("\"warnings\""));
    assert!(short.stderr.is_empty());
}

#[test]
fn root_extras_preserve_actions_command_choices_and_end_marker() {
    for input in ["--bogus", "-x", "--", "--bogus --traceback info"] {
        let result = run(&argv(input), false);
        assert_eq!(result.code, EXIT_USAGE);
        assert!(result.stderr.starts_with("usage: kerykeion"));
        assert!(result.stderr.contains("unrecognized arguments:"));
    }
    for input in ["--bogus --help", "--bogus info --help", "-- info"] {
        let result = run(&argv(input), false);
        assert_eq!(result.code, EXIT_OK);
        assert!(result.stdout.starts_with("usage: kerykeion"));
        assert!(result.stderr.is_empty());
    }
    let result = run(&argv("--bogus --version"), false);
    assert_eq!(result.stdout, concat!(env!("CARGO_PKG_VERSION"), "\n"));
    for input in ["-1", "-", "--bogus nattal"] {
        let result = run(&argv(input), false);
        assert!(
            result
                .stderr
                .contains("argument <command>: invalid choice:")
        );
        assert!(!result.stderr.contains("invalid choice: '--bogus'"));
    }
}

#[test]
fn root_action_abbreviations_values_and_first_error_preserve_source_order() {
    for input in ["--ver", "--bogus --ver"] {
        assert_eq!(
            run(&argv(input), false).stdout,
            concat!(env!("CARGO_PKG_VERSION"), "\n")
        );
    }
    for input in ["--he", "--bogus --he", "--help --version=1"] {
        assert_eq!(run(&argv(input), false).code, EXIT_OK);
    }
    for (input, label) in [
        ("--help=1", "-h/--help"),
        ("-V=1", "-V/--version"),
        ("--traceback=1 --version=1", "--traceback"),
    ] {
        let result = run(&argv(input), false);
        assert_eq!(result.code, EXIT_USAGE);
        assert!(result.stderr.starts_with("usage: kerykeion"));
        assert!(result.stderr.ends_with(&format!(
            "argument {label}: ignored explicit argument '1'\n"
        )));
    }
    let result = run(&argv("--bogus info --other"), false);
    assert!(
        result
            .stderr
            .ends_with("unrecognized arguments: --bogus --other\n")
    );
}

#[test]
fn group_options_keep_leaf_actions_and_leaf_error_precedence() {
    let result = run(&argv("--earlier info --bogus points --later"), false);
    assert!(
        result
            .stderr
            .ends_with("unrecognized arguments: --earlier --bogus --later\n")
    );
    let result = run(&argv("--earlier info --bogus points -f"), false);
    assert!(
        result
            .stderr
            .starts_with("usage: kerykeion info points [flags]")
    );
    assert!(
        result
            .stderr
            .ends_with("argument -f/--format: expected one argument\n")
    );
    let help = run(&argv("info --bogus points --help"), false);
    assert_eq!(help.code, EXIT_OK);
    assert!(
        help.stdout
            .starts_with("usage: kerykeion info points [flags]")
    );
    for group in ["info", "subject", "sky", "technique"] {
        let help = run(&argv(&format!("{group} --he")), false);
        assert_eq!(help.code, EXIT_OK);
        let invalid = run(&argv(&format!("{group} --help=1")), false);
        assert!(
            invalid
                .stderr
                .contains(&format!("kerykeion {group}: error:"))
        );
        let choice = run(&argv(&format!("{group} --bogus unknown-leaf")), false);
        assert!(
            choice
                .stderr
                .contains("argument <command>: invalid choice:")
        );
    }
}

#[test]
fn render_integer_parse_precedes_subject_and_accepts_unicode_separators() {
    for flag in ["--padding", "--max-aspects"] {
        let outcome = run(
            &argv(&format!("natal -s missing {flag} bad -f json")),
            false,
        );
        assert_eq!(outcome.code, EXIT_USAGE);
        assert!(
            outcome
                .stderr
                .contains(&format!("argument {flag}: invalid int value: 'bad'"))
        );
        let mut flags = RenderFlags::default();
        let args = vec![flag.to_owned(), " +١_٢ ".to_owned()];
        assert_eq!(
            take_render_flag("natal", &args, &mut 0, &mut flags),
            Some(Ok(true))
        );
        assert_eq!(
            if flag == "--padding" {
                flags.padding
            } else {
                flags.max_aspects
            },
            Some("12".to_owned())
        );
    }
}

#[test]
fn root_switches_after_command_remain_arguments_and_fail_usage() {
    let (globals, rest) = strip_global_flags(&argv("info --traceback")).expect("command boundary");
    assert!(!globals.traceback);
    assert_eq!(rest, argv("info --traceback"));
    for command in ["info", "technique", "sky", "subject"] {
        for flag in ["--traceback", "--warnings-as-errors"] {
            let outcome = run(&argv(&format!("{command} {flag}")), false);
            assert_eq!(outcome.code, EXIT_USAGE);
            assert_eq!(outcome.stdout, "");
            assert_eq!(
                outcome.stderr,
                format!(
                    "{}\nkerykeion: error: unrecognized arguments: {flag}\n",
                    super::super::help::root_help_profile(crate::PresentationProfile::default())
                        .split("\n\n")
                        .next()
                        .unwrap(),
                )
            );
        }
    }
    let help = run(&argv("info --help --traceback"), false);
    assert_eq!(help.code, EXIT_OK);
}

#[test]
fn root_boolean_actions_accept_unique_prefixes_and_reject_values() {
    let (globals, rest) = strip_global_flags(&argv("--trace --w info")).expect("unique prefixes");
    assert!(globals.traceback);
    assert!(globals.warnings_as_errors);
    assert_eq!(rest, argv("info"));
    for (flag, canonical) in [
        ("--trace", "--traceback"),
        ("--warnings", "--warnings-as-errors"),
    ] {
        let outcome = run(&argv(&format!("{flag}=0 info")), false);
        assert_eq!(outcome.code, EXIT_USAGE);
        assert!(outcome.stderr.starts_with("usage: kerykeion"));
        assert!(outcome.stderr.ends_with(&format!(
            "kerykeion: error: argument {canonical}: ignored explicit argument '0'\n"
        )));
    }
    assert_eq!(super::super::cmd_charts::root_switch_name("--"), None);
    assert_eq!(super::super::cmd_charts::root_switch_name("--other"), None);
}

#[test]
fn traceback_expands_unexpected_errors() {
    let error = KerykeionError::InternalError("boom".to_owned());
    let plain = fail_with(&error, false);
    assert_eq!(plain.code, EXIT_UNEXPECTED);
    assert!(plain.stderr.contains("kerykeion: error: boom"));
    assert!(plain.stderr.contains("rerun with --traceback"));
    let verbose = fail_with(&error, true);
    assert_eq!(verbose.code, EXIT_UNEXPECTED);
    assert!(verbose.stderr.contains("InternalError"));
    assert!(!verbose.stderr.contains("rerun with --traceback"));
    let user = fail_with(
        &KerykeionError::InvalidConfiguration("bad".to_owned()),
        false,
    );
    assert_eq!(user.code, EXIT_INVALID_INPUT);
    assert!(!user.stderr.contains("rerun with --traceback"));
}

#[test]
fn frame_flags_reject_bad_values_as_invalid_input() {
    let base = "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome";
    let outcome = run(&argv(&format!("{base} --zodiac Placid")), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("--zodiac must be"));
    let outcome = run(&argv(&format!("{base} --houses ??")), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("house"));
    let outcome = run(&argv(&format!("{base} --perspective mars")), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("unknown perspective"));
    let outcome = run(&argv(&format!("{base} --sidereal-mode bogus")), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("unknown sidereal mode"));
    let outcome = run(&argv(&format!("{base} --points Not_A_Planet")), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
}

#[test]
fn apply_frame_maps_valid_values_onto_birth_data() {
    let flags = BirthFlags {
        zodiac: Some("sidereal".to_owned()),
        houses: Some("W".to_owned()),
        perspective: Some("heliocentric".to_owned()),
        sidereal_mode: Some("lahiri".to_owned()),
        altitude: Some("250".to_owned()),
        points: Some("nodes".to_owned()),
        fixed_stars: Some("royal".to_owned()),
        ..BirthFlags::default()
    };
    let mut data = BirthData::default();
    apply_frame(&flags, &mut data).expect("valid frame flags apply");
    assert_eq!(data.zodiac_type, ZodiacType::Sidereal);
    assert_eq!(
        data.houses_system,
        kerykeion_core::foundation::systems::HouseSystem::WholeSign
    );
    assert_eq!(
        data.perspective_type,
        kerykeion_core::foundation::systems::Perspective::Heliocentric
    );
    assert_eq!(
        data.sidereal_mode,
        Some(kerykeion_core::foundation::systems::SiderealMode::Lahiri)
    );
    assert_eq!(data.altitude, Some(250.0));
    assert_eq!(data.active_points.map(|points| points.len()), Some(2));
    assert!(
        data.active_fixed_stars
            .map(|stars| !stars.is_empty())
            .unwrap_or(false)
    );
}

#[test]
fn date_grammar_covers_bce_and_rejects_shapes() {
    assert_eq!(parse_date("1990-07-15"), Ok((1990, 7, 15)));
    assert_eq!(parse_date("-044-03-15"), Ok((-44, 3, 15)));
    assert!(parse_date("15/07/1990").is_err());
    assert!(parse_date("1990-13-01").is_err());
}

#[test]
fn civil_parsers_share_source_grammar_and_unicode_decimal_conversion() {
    assert_eq!(parse_date("١٩٩٠-٠١-٠١"), Ok((1990, 1, 1)));
    assert_eq!(parse_date("\u{1c}-４４-３-１５\u{1f}"), Ok((-44, 3, 15)));
    assert_eq!(parse_time("１２:３０:００"), Ok((12, 30, 0)));
    assert_eq!(parse_time("\u{1c}1:01\u{1f}"), Ok((1, 1, 0)));
    assert_eq!(parse_date("2024-2-30"), Ok((2024, 2, 30)));
    for value in ["1-001-1", "1-1-001", "+1-1-1", "1-1-1x"] {
        assert_eq!(
            parse_date(value),
            Err(format!(
                "invalid date {}; expected YYYY-MM-DD (negative year = BCE)",
                py_repr(value)
            ))
        );
    }
    assert_eq!(
        parse_date("\u{85}x"),
        Err("invalid date '\\x85x'; expected YYYY-MM-DD (negative year = BCE)".into())
    );
    assert_eq!(
        parse_time("\u{200b}x"),
        Err("invalid time '\\u200bx'; expected HH:MM or HH:MM:SS".into())
    );
    for value in ["1:1", "001:01", "1:01:1", "1:01x"] {
        assert_eq!(
            parse_time(value),
            Err(format!(
                "invalid time {}; expected HH:MM or HH:MM:SS",
                py_repr(value)
            ))
        );
    }
}

#[test]
fn exit_codes_follow_the_full_table() {
    assert_eq!(EXIT_OK, 0);
    assert_eq!(EXIT_UNEXPECTED, 1);
    assert_eq!(EXIT_USAGE, 2);
    assert_eq!(EXIT_INVALID_INPUT, 4);
    assert_eq!(EXIT_KERYKEION, 5);
    assert_eq!(EXIT_EPHEMERIS, 6);
    assert_eq!(EXIT_NETWORK, 7);
    assert_eq!(EXIT_SAMPLING_LIMIT, 8);
    assert_eq!(EXIT_WARNINGS_AS_ERRORS, 9);
    assert_eq!(EXIT_INTERRUPTED, 130);
    assert_eq!(
        exit_code_for(&KerykeionError::InvalidConfiguration("bad".to_owned())),
        EXIT_INVALID_INPUT
    );
    assert_eq!(
        exit_code_for(&KerykeionError::io_diagnostic(
            "out.json".to_owned(),
            "denied",
            std::io::ErrorKind::PermissionDenied,
        )),
        EXIT_INVALID_INPUT,
        "-o failures mirror the pinned OSError arm"
    );
    assert_eq!(
        exit_code_for(&KerykeionError::SamplingLimit("ceiling".to_owned())),
        EXIT_SAMPLING_LIMIT
    );
    assert_eq!(
        exit_code_for(&KerykeionError::BackendFailure("down".to_owned())),
        EXIT_EPHEMERIS
    );
    assert_eq!(
        exit_code_for(&KerykeionError::InternalError("bug".to_owned())),
        EXIT_UNEXPECTED
    );
    // Host timezone input/data is not an ephemeris backend failure. The
    // checked error owns full provenance until the compatibility DTO boundary.
    use kerykeion_core::foundation::host_timezone::HostTimezoneError;
    use kerykeion_core::foundation::time::iso_local::HostPreparationError;
    for lookup in [false, true] {
        let cause = HostTimezoneError::InvalidData("owned timezone offset".into());
        let error = if lookup {
            HostPreparationError::Lookup {
                key: "Scope/Zone".into(),
                cause,
            }
        } else {
            HostPreparationError::Data {
                key: "Scope/Zone".into(),
                cause,
            }
        }
        .into_kerykeion_error();
        assert_eq!(
            error,
            KerykeionError::InvalidConfiguration("owned timezone offset".into())
        );
        assert_eq!(exit_code_for(&error), EXIT_INVALID_INPUT);
        assert_eq!(
            crate::error_categories::native_constructor_role(&error).code(),
            EXIT_INVALID_INPUT
        );
        assert_eq!(
            fail_with(&error, false).stderr,
            "kerykeion: error: owned timezone offset\n"
        );
    }
    let error = HostPreparationError::Lookup {
        key: "Scope/Zone".into(),
        cause: HostTimezoneError::Io {
            error: std::io::Error::from_raw_os_error(13),
            path: std::path::PathBuf::from("/owned/zone.tzif"),
        },
    }
    .into_kerykeion_error();
    assert!(
        matches!(error, KerykeionError::IoError { ref path, .. } if path == "/owned/zone.tzif")
    );
    assert_eq!(exit_code_for(&error), EXIT_INVALID_INPUT);
    // The pre-existing native IO carrier has different semantics. This fix
    // does not globally reclassify it; checked CLI timezone formatting is separate.
    assert_eq!(
        crate::error_categories::native_constructor_role(&error).code(),
        EXIT_UNEXPECTED
    );
}

#[test]
fn engine_gate_uses_libephemeris_and_checks_optional_swiss_support() {
    for request in [
        None,
        Some(""),
        Some("   "),
        Some("leb"),
        Some("libephemeris"),
    ] {
        assert!(engine_gate(request).is_none());
    }
    for request in ["native", "swisseph-native"] {
        {
            let error = engine_gate(Some(request)).expect("Swiss was not compiled");
            assert_eq!(error.code, 6);
            assert!(error.stderr.contains("native-swiss"));
        }
    }
    for request in ["temp", "de405"] {
        let unknown = engine_gate(Some(request)).expect("unknown engine must refuse");
        assert_eq!(unknown.code, EXIT_INVALID_INPUT);
        assert!(unknown.stderr.contains("KERYKEION_BACKEND"));
    }
}

#[test]
fn chart_flag_sets_reject_foreign_options() {
    let store = test_store();
    write_pair(&store);
    let outcome = run_store("synastry -s ada -S bob --lat 1", &store);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(outcome.stderr.contains("unrecognized arguments: --lat 1"));
    let outcome = run_store(
        "progression -s ada --target-year 2020 --to-date 2020-01-01",
        &store,
    );
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(
        outcome
            .stderr
            .contains("unrecognized arguments: --to-date 2020-01-01")
    );
    let outcome = run_store("return -s ada --year 1991 --target-year 1991", &store);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(
        outcome
            .stderr
            .contains("unrecognized arguments: --target-year 1991")
    );
    let outcome = run_store("composite -s ada -S bob --type Solar", &store);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(
        outcome
            .stderr
            .contains("unrecognized arguments: --type Solar")
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn chart_online_flags_resolve_sealed_and_offline_passes() {
    let store = test_store();
    write_pair(&store);
    // `--nation` alone takes no lookup upstream: it travels as a label on
    // `transit` (natal place) and is dropped on the `return` coordinate
    // arm, like the pin — both succeed offline.
    let outcome = run_store(
        "transit -s ada --to-date 2024-01-15 --to-time 12:00 --nation IT -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let outcome = run_store("return -s ada --year 1991 --nation IT -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    // A bare `--online` rides along offline on complete coordinates and
    // performs no lookup, like the pin's factory.
    for command in [
        "transit -s ada --to-date 2024-01-15 --to-time 12:00 --online -f json",
        "return -s ada --year 1991 --online -f json",
    ] {
        let outcome = run_store(command, &store);
        assert_eq!(
            outcome.code, EXIT_OK,
            "command {command}: {}",
            outcome.stderr
        );
    }
    // `--online`/`--no-online` share one destination upstream: the last
    // spelling wins, so the pair still runs offline.
    let outcome = run_store(
        "transit -s ada --to-date 2024-01-15 --to-time 12:00 --online --no-online -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    // `--online` with `--offline` stays mutually exclusive (exit 4,
    // verbatim, after the relocation validation like the pin's merge).
    for command in [
        "transit -s ada --to-date 2024-01-15 --to-time 12:00",
        "return -s ada --year 1991",
    ] {
        let outcome = run_store(&format!("{command} --online --offline"), &store);
        assert_eq!(outcome.code, EXIT_INVALID_INPUT, "command {command}");
        assert!(
            outcome
                .stderr
                .contains("--online and --offline are mutually exclusive"),
            "command {command}: {}",
            outcome.stderr
        );
    }
    // `--offline` / `--no-online` are satisfied no-ops: the run succeeds.
    for flag in ["--offline", "--no-online"] {
        let outcome = run_store(
            &format!("transit -s ada --to-date 2024-01-15 --to-time 12:00 {flag} -f json"),
            &store,
        );
        assert_eq!(outcome.code, EXIT_OK, "flag {flag}: {}", outcome.stderr);
    }
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn chart_help_names_usage() {
    let store = test_store();
    for command in ["synastry", "transit", "composite", "return", "progression"] {
        let outcome = run_store(&format!("{command} --help"), &store);
        assert_eq!(outcome.code, EXIT_OK, "command {command}");
        assert!(
            outcome.stdout.starts_with("usage: kerykeion"),
            "command {command}"
        );
    }
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn recipe_refusals_name_their_owner() {
    let store = test_store();
    write_recipe(
        &store,
        "partial",
        &serde_json::json!({"name": "P", "lat": 41.9}),
    );
    let outcome = run_store("aspects -s partial", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("all-or-nothing"));
    write_recipe(&store, "nodate", &serde_json::json!({"name": "N"}));
    let outcome = run_store("aspects -s nodate", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains(crate::call::cli_validation::MISSING_BIRTH_DATE)
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn subject_chart_render_knobs_run() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    write_recipe(
        &store,
        "bob",
        &serde_json::json!({
            "name": "Bob",
            "date": "1985-03-02",
            "time": "08:00",
            "lat": 41.9, "lng": 12.5, "tz_str": "Europe/Rome",
        }),
    );
    // Subject commands: knobs are accepted on `natal` and `now`.
    for line in [
        "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f text --no-aspects",
        "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f text --max-aspects 5",
        "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f svg --theme dark",
        "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f svg --style modern",
        "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f svg --svg-variant wheel",
        "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f svg --svg-variant aspect-grid",
        "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f svg --chart-language IT --custom-title Hi --padding 8",
        "now --lat 41.9 --lng 12.5 --tz Europe/Rome -f svg --theme dark --no-aspects",
    ] {
        let outcome = run_store(line, &store);
        assert_eq!(outcome.code, EXIT_OK, "{line}: {}", outcome.stderr);
        assert!(!outcome.stdout.is_empty(), "{line}");
    }
    // Every chart command takes the set: one knob each, all green.
    for line in [
        "synastry -s ada -S bob -f text --no-aspects",
        "transit -s ada -f svg --theme dark",
        "composite -s ada -S bob -f svg --svg-variant wheel",
        "return -s ada --year 2026 -f text --max-aspects 3",
        "progression -s ada --target-year 2030 -f svg --style modern",
    ] {
        let outcome = run_store(line, &store);
        assert_eq!(outcome.code, EXIT_OK, "{line}: {}", outcome.stderr);
        assert!(!outcome.stdout.is_empty(), "{line}");
    }
    // Bad knob values refuse as invalid input with the pinned texts.
    let outcome = run_store(
        "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f svg --theme neon",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("--theme must be one of"));
    let outcome = run_store(
        "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f svg --svg-variant grid",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("--svg-variant must be one of"));
    let outcome = run_store(
        "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f svg --chart-settings /no/such/file.json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("--chart-settings"));
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn moon_runs_text_and_xml() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("moon -s ada", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(!outcome.stdout.is_empty());
    let outcome = run_store("moon -s ada -f xml", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(outcome.stdout.trim_start().starts_with('<'));
    assert!(outcome.stdout.ends_with('\n'));
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn relationship_score_needs_two_subjects() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    write_recipe(&store, "bob", &rome_recipe());
    let outcome = run_store("relationship-score -s ada -S bob -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("score json");
    assert!(payload.get("score_value").is_some());
    assert!(payload.get("subjects").is_some());
    let outcome = run_store(
        "relationship-score -s ada -S bob --score-version v1 --all-aspects",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn info_json_escaping_matches_python_ensure_ascii() {
    assert_eq!(py_json_escape("plain"), "\"plain\"");
    assert_eq!(py_json_escape("a\"b\\c"), "\"a\\\"b\\\\c\"");
    assert_eq!(py_json_escape("a\nb\rc\td"), "\"a\\nb\\rc\\td\"");
    assert_eq!(py_json_escape("a\x08b\x0Cc"), "\"a\\bb\\fc\"");
    assert_eq!(
        py_json_escape("\u{0}\u{1f}\u{7f}"),
        "\"\\u0000\\u001f\\u007f\""
    );
    assert_eq!(py_json_escape("é"), "\"\\u00e9\"");
    assert_eq!(py_json_escape("🌑"), "\"\\ud83c\\udf11\"");
    assert_eq!(py_json_escape("♈️"), "\"\\u2648\\ufe0f\"");
    assert_eq!(py_json_escape("a/b"), "\"a/b\"");
}

#[test]
fn info_renderer_matches_python_indent_two() {
    let value = InfoJson::Object(vec![
        (
            "letters".to_owned(),
            InfoJson::Array(vec![
                InfoJson::Str("P".to_owned()),
                InfoJson::Str("K".to_owned()),
            ]),
        ),
        (
            "names".to_owned(),
            InfoJson::Object(vec![("koch".to_owned(), InfoJson::Str("K".to_owned()))]),
        ),
        ("empty".to_owned(), InfoJson::Array(Vec::new())),
    ]);
    assert_eq!(
        render_info_json(&value, 0),
        "{\n  \"letters\": [\n    \"P\",\n    \"K\"\n  ],\n  \"names\": {\n    \"koch\": \"K\"\n  },\n  \"empty\": []\n}"
    );
}

#[test]
fn info_literals_single_and_miss() {
    let outcome = run(&argv("info literals HousesSystemIdentifier -f json"), true);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(
        outcome
            .stdout
            .starts_with("{\n  \"HousesSystemIdentifier\": [")
    );
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("payload is JSON");
    assert_eq!(payload["HousesSystemIdentifier"][0], "A");
    // Strip/case-insensitive, canonical spelling back.
    let outcome = run(&argv("info literals housessystemidentifier -f json"), true);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"HousesSystemIdentifier\""));
    // Misses keep the verbatim pinned text (exit 4), hint included.
    let outcome = run(&argv("info literals Sidereal -f json"), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains(
            "kerykeion: error: no literal named 'Sidereal' (did you mean 'SiderealMode'?). Run `kerykeion info literals` for the list."
        ));
    assert!(outcome.stdout.is_empty());
    // A second positional is a usage error, like argparse.
    let outcome = run(&argv("info literals ApsisKind Sign -f json"), true);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(outcome.stderr.contains("unrecognized arguments:"));
}

#[test]
fn info_presets_keep_pin_order_and_emoji_escaping() {
    for (leaf, first_key) in [
        ("points", "\"default\""),
        ("stars", "\"royal\""),
        ("houses", "\"letters\""),
        ("methods", "\"dominants_method\""),
    ] {
        let outcome = run(&argv(&format!("info {leaf} -f json")), true);
        assert_eq!(outcome.code, EXIT_OK, "{leaf}: {}", outcome.stderr);
        assert!(
            outcome.stdout.starts_with(&format!("{{\n  {first_key}:")),
            "{leaf} keeps the pinned key order: {}",
            outcome
                .stdout
                .lines()
                .take(2)
                .collect::<Vec<_>>()
                .join("\n")
        );
        assert!(outcome.stderr.is_empty());
    }
    // `methods` lists chart_theme before chart_language (not alphabetical).
    let outcome = run(&argv("info methods -f json"), true);
    let theme = outcome.stdout.find("\"chart_theme\"").expect("theme");
    let language = outcome.stdout.find("\"chart_language\"").expect("language");
    assert!(theme < language);
    // Emoji members travel escaped, like `json.dumps(ensure_ascii=True)`.
    let outcome = run(&argv("info literals LunarPhaseEmoji -f json"), true);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\\ud83c\\udf11"));
    assert!(!outcome.stdout.contains('🌑'));
}

#[test]
fn info_refusals_and_flag_errors() {
    let outcome = run(&argv("info points -f xml"), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: dict. Supported types are:")
    );
    let outcome = run(&argv("info points -f svg"), true);
    assert_eq!(outcome.code, EXIT_KERYKEION);
    assert!(
        outcome
            .stderr
            .contains("SVG output needs a chart-data model")
    );
    let outcome = run(&argv("info points --bogus"), true);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(outcome.stderr.contains("unrecognized arguments: --bogus"));
    let outcome = run(&argv("info points extra"), true);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(outcome.stderr.contains("unrecognized arguments: extra"));
    let outcome = run(&argv("info points -f yaml"), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("unknown format"));
    let outcome = run(&argv("info points --envelope=x"), true);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(
        outcome
            .stderr
            .contains("argument --envelope: ignored explicit argument 'x'")
    );
    for leaf in ["literals", "points", "stars", "houses", "methods"] {
        let outcome = run(&argv(&format!("info {leaf} --help")), true);
        assert_eq!(outcome.code, EXIT_OK, "{leaf} help");
        assert!(outcome.stdout.contains(&format!("kerykeion info {leaf}")));
    }
}

#[test]
fn series_commands_need_a_range() {
    let outcome = run(&argv("ephemeris --from 2024-01-01"), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("ephemeris needs --from and --to"));
    let outcome = run(&argv("transits --from 2024-01-01 --to 2024-01-03"), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("transits needs -s <profile>"));
}

#[test]
fn series_rejects_mixed_awareness_and_bad_steps() {
    let outcome = run(
        &argv("ephemeris --from 2024-01-01 --to 2024-01-03T00:00:00+00:00"),
        true,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("same ISO form"));
    let outcome = run(
        &argv("ephemeris --from 2024-01-01 --to 2024-01-03 --step 0"),
        true,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("--step must be a positive integer"));
    let outcome = run(
        &argv("ephemeris --from 2024-01-01 --to 2024-01-03 --step-type weeks"),
        true,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("--step-type must be"));
}

#[test]
fn series_ceiling_keeps_exit_8() {
    let outcome = run(&argv("ephemeris --from 2024-01-01 --to 2030-01-01"), true);
    assert_eq!(outcome.code, EXIT_SAMPLING_LIMIT);
    assert!(outcome.stderr.contains("the ceiling is 730"));
}

#[test]
fn series_flag_sets_reject_foreign_options() {
    let outcome = run(
        &argv("ephemeris --from 2024-01-01 --to 2024-01-03 -s ada"),
        true,
    );
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(outcome.stderr.contains("unrecognized arguments: -s ada"));
    let outcome = run(
        &argv("transits -s ada --from 2024-01-01 --to 2024-01-03 --lat 1"),
        true,
    );
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(outcome.stderr.contains("unrecognized arguments: --lat 1"));
}

#[test]
fn series_bound_maps_naive_and_aware() {
    let naive = crate::call::cli_handlers::parse_iso_dt("2024-01-15").expect("date");
    let bound = series_bound(naive).expect("wall");
    assert!(matches!(bound, SeriesBound::Wall(_)));
    let aware = crate::call::cli_handlers::parse_iso_dt("2024-01-15T10:30Z").expect("aware");
    let bound = series_bound(aware).expect("instant");
    match bound {
        SeriesBound::Instant(instant) => {
            assert_eq!(
                instant.format("%Y-%m-%dT%H:%M:%S%:z").to_string(),
                "2024-01-15T10:30:00+00:00"
            );
        }
        SeriesBound::Wall(_) => panic!("aware bounds step in UTC"),
    }
}

#[test]
fn subject_group_menu_and_hints() {
    let outcome = run_store("subject", &test_store());
    assert_eq!(outcome.code, EXIT_OK);
    assert!(outcome.stdout.contains("save"));
    assert!(outcome.stdout.contains("verify"));
    let store = test_store();
    let outcome = run_store("subject sav", &store);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(
        outcome
            .stderr
            .contains("argument <command>: invalid choice: 'sav'")
    );
    assert!(outcome.stderr.contains("save"));
    for sub in ["save", "show", "list", "path", "verify"] {
        let outcome = run_store(&format!("subject {sub} --help"), &store);
        assert_eq!(outcome.code, EXIT_OK, "sub {sub}");
        assert!(outcome.stdout.contains(sub), "sub {sub}");
    }
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn coerce_set_scalar_matches_python_numerics() {
    // Ground truth from the pinned `introspect.coerce_scalar`.
    for (raw, expected) in [
        ("true", serde_json::json!(true)),
        ("FALSE", serde_json::json!(false)),
        ("none", serde_json::Value::Null),
        ("07", serde_json::json!(7)),
        ("-3", serde_json::json!(-3)),
        ("+4", serde_json::json!(4)),
        ("1_000", serde_json::json!(1000)),
        ("0_0", serde_json::json!(0)),
        ("1.5", serde_json::json!(1.5)),
        ("1_0.5", serde_json::json!(10.5)),
        ("1e3", serde_json::json!(1000.0)),
        ("1e1_0", serde_json::json!(1e10)),
        ("١_٢.٥", serde_json::json!(12.5)),
        (" +１２.５e-١ ", serde_json::json!(1.25)),
        ("-٠.٠", serde_json::json!(-0.0)),
    ] {
        assert_eq!(
            coerce_set_scalar(raw).expect("representable scalar"),
            expected,
            "raw {raw}"
        );
    }
    // Surrounding whitespace coerces like Python's `int`/`float`.
    assert_eq!(
        coerce_set_scalar(" 10 ").expect("integer"),
        serde_json::json!(10)
    );
    // Misplaced underscores, hex and words stay strings.
    for raw in [
        "1__0",
        "_1",
        "1_",
        "1_e5",
        "1_.5",
        "0x10",
        "nan_1",
        "2020-01-01",
        "i_nf",
        "in_fin_ity",
        "n_an",
        "1e+-2",
    ] {
        assert_eq!(
            coerce_set_scalar(raw).expect("representable scalar"),
            serde_json::Value::String(raw.to_owned()),
            "raw {raw}"
        );
    }
    assert_eq!(
        coerce_set_scalar("  spaced  ").expect("text"),
        serde_json::json!("  spaced  ")
    );
    for raw in ["inf", "nan", "1e9999"] {
        assert_eq!(
            coerce_set_scalar(raw)
                .expect_err("nonfinite JSON")
                .to_string(),
            "nonfinite value cannot be represented by the native JSON profile"
        );
    }
    for (raw, expected) in [("١_٢", 12), (" -１２ ", -12)] {
        assert_eq!(
            coerce_set_scalar(raw).expect("Unicode integer"),
            serde_json::json!(expected)
        );
    }
    assert!(
        coerce_set_scalar("9223372036854775808")
            .expect_err("capacity")
            .to_string()
            .contains("integer outside native i64 capacity")
    );
}

#[test]
fn status_check_runs_and_reports() {
    let store = test_store();
    let outcome = run_store("status --check", &store);
    assert_eq!(outcome.code, EXIT_OK, "check: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("sample calculation"),
        "{}",
        outcome.stdout
    );
    assert!(outcome.stdout.contains("Sun in Cap"), "{}", outcome.stdout);
    let outcome = run_store("status --check -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "json check: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"checks\""), "{}", outcome.stdout);
    assert!(
        outcome.stdout.contains("\"sample calculation\""),
        "{}",
        outcome.stdout
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn global_report_limits_preserve_signed_prefixes_and_nontext_payloads() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    write_recipe(
        &store,
        "bob",
        &serde_json::json!({
            "name": "Bob", "date": "1985-03-02", "time": "08:00",
            "lat": 41.9, "lng": 12.5, "tz_str": "Europe/Rome",
        }),
    );
    let json = run_store("synastry -s ada -S bob -f json", &store);
    assert_eq!(json.code, EXIT_OK, "{}", json.stderr);
    let model: serde_json::Value =
        serde_json::from_str(&json.stdout).expect("transient chart payload");
    let total = model["aspects"].as_array().expect("chart aspects").len();
    assert!(total > 1);
    for (end, kept) in [
        ("-1", total - 1),
        ("0", 0),
        ("1", 1),
        ("-9223372036854775808", 0),
    ] {
        let outcome = run_store(
            &format!("synastry -s ada -S bob -f text --max-aspects {end}"),
            &store,
        );
        assert_eq!(outcome.code, EXIT_OK, "{end}: {}", outcome.stderr);
        assert!(
            outcome
                .stdout
                .contains(&format!("Aspects (showing {kept} of {total})")),
            "{}",
            outcome.stdout
        );
        let unchanged = run_store(
            &format!("synastry -s ada -S bob -f json --max-aspects {end}"),
            &store,
        );
        assert_eq!(unchanged.code, EXIT_OK, "{}", unchanged.stderr);
        assert_eq!(
            unchanged.stdout, json.stdout,
            "nontext output ignores report limit"
        );
    }
    let no_aspects = run_store(
        "synastry -s ada -S bob -f text --max-aspects -1 --no-aspects",
        &store,
    );
    assert_eq!(no_aspects.code, EXIT_OK, "{}", no_aspects.stderr);
    assert!(!no_aspects.stdout.contains("Aspects (showing"));
    let natal = run_store("natal -s ada -f text --max-aspects -1", &store);
    assert_eq!(natal.code, EXIT_OK, "{}", natal.stderr);
    std::fs::remove_dir_all(store).ok();
}

#[test]
fn chart_settings_raw_sections_defer_until_svg_and_variant_is_first() {
    let store = test_store();
    write_pair(&store);
    let path = store.join("settings.json");
    std::fs::write(&path, r#"{"colors_settings":false,"aspects_settings":7}"#).unwrap();
    for line in [
        "natal -s ada -f json",
        "natal -s ada -f xml",
        "synastry -s ada -S bob -f json",
        "synastry -s ada -S bob -f xml",
    ] {
        let outcome = run_store(
            &format!("{line} --chart-settings {}", path.display()),
            &store,
        );
        assert_eq!(outcome.code, EXIT_OK, "{line}: {}", outcome.stderr);
        assert!(!outcome.stdout.is_empty());
    }
    let outcome = run_store(
        &format!("natal -s ada -f svg --chart-settings {}", path.display()),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("colors_settings"));
    let outcome = run_store("natal --svg-variant BAD --theme BAD -f json", &store);
    assert!(outcome.stderr.contains("--svg-variant"));
    assert!(!outcome.stderr.contains("--theme"));
    std::fs::write(&path, r#"{"z_first":false,"a_second":7}"#).unwrap();
    let outcome = run_store(
        &format!("natal -s ada -f json --chart-settings {}", path.display()),
        &store,
    );
    assert!(outcome.stderr.contains("unknown key 'z_first'"));
    // The ordinary codec ValueError keeps its message without an IO wrapper.
    std::fs::write(&path, [0xff]).unwrap();
    let outcome = run_store(
        &format!("natal -s ada -f json --chart-settings {}", path.display()),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("'utf-8' codec can't decode byte 0xff in position 0: invalid start byte")
    );
    assert!(!outcome.stderr.contains("--chart-settings: cannot read"));
    std::fs::remove_dir_all(&store).unwrap();
}

#[test]
fn max_aspects_wide_integers_keep_slice_policy_and_padding_capacity() {
    use crate::invocation_services::{CommandEnvironment, CommandServices};
    use std::{ffi::OsString, sync::Arc};
    struct EmptyEnvironment;
    impl CommandEnvironment for EmptyEnvironment {
        fn var_os(&self, _: &str) -> Option<OsString> {
            None
        }
    }
    crate::invocation_services::with_services(
        Arc::new(CommandServices {
            environment: Some(Arc::new(EmptyEnvironment)),
            ..CommandServices::default()
        }),
        || {
            for (raw, expected) in [
                (
                    "1000000000000000000000000000000",
                    PresentationLimit::Prefix(usize::MAX),
                ),
                (
                    "-1000000000000000000000000000000",
                    PresentationLimit::DropLast(usize::MAX),
                ),
                (
                    " +١_٠٠٠_٠٠٠_٠٠٠_٠٠٠_٠٠٠_٠٠٠_٠٠٠_٠٠٠ ",
                    PresentationLimit::Prefix(usize::MAX),
                ),
            ] {
                let args = vec!["--max-aspects".to_owned(), raw.to_owned()];
                let mut flags = RenderFlags::default();
                assert_eq!(
                    take_render_flag("natal", &args, &mut 0, &mut flags),
                    Some(Ok(true))
                );
                let resolved = resolve_command_render(&flags, false).expect("valid slice end");
                assert_eq!(resolved.max_aspects, Some(expected));
                assert_eq!(
                    expected.count(7),
                    if raw.trim().starts_with('-') { 0 } else { 7 }
                );
                assert!(expected.is_limited());
            }
            for raw in ["1__2", "1.0", "--1", "²"] {
                let args = vec!["--max-aspects".to_owned(), raw.to_owned()];
                let mut flags = RenderFlags::default();
                let error = take_render_flag("natal", &args, &mut 0, &mut flags)
                    .expect("recognized flag")
                    .expect_err("invalid decimal grammar");
                assert_eq!(error.code, EXIT_USAGE);
                assert_eq!(error.stdout, "");
                assert!(
                    error
                        .stderr
                        .contains("argument --max-aspects: invalid int value:")
                );
            }
            let mut flags = RenderFlags::default();
            let args = vec![
                "--padding".to_owned(),
                "1000000000000000000000000000000".to_owned(),
            ];
            let error = take_render_flag("natal", &args, &mut 0, &mut flags)
                .expect("recognized padding")
                .expect_err("padding retains its native domain");
            assert_eq!(error.code, EXIT_USAGE);
            assert!(error.stderr.contains("integer outside native i64 capacity"));
        },
    );
}

#[test]
fn max_aspects_handoff_converts_each_occurrence_once() {
    use crate::invocation_services::{CommandInteger, CommandIntegerParser, CommandServices};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    struct OrderedParser(AtomicUsize);
    impl CommandIntegerParser for OrderedParser {
        fn parse_integer(&self, raw: &str) -> Result<CommandInteger, KerykeionError> {
            assert_eq!(raw, "7");
            // A converter can reenter after its owner has been detached from
            // all frame borrows; the nested command restores this exact frame.
            let nested = crate::run_command_with_services(
                &["info".into(), "--help".into()],
                false,
                Arc::new(CommandServices::default()),
            );
            assert_eq!(nested.code, EXIT_OK);
            Ok(CommandInteger::Signed(
                self.0.fetch_add(1, Ordering::SeqCst) as i64 + 1,
            ))
        }
    }
    let parser = Arc::new(OrderedParser(AtomicUsize::new(0)));
    crate::invocation_services::with_services(
        Arc::new(CommandServices {
            integer_parser: Some(parser.clone()),
            ..CommandServices::default()
        }),
        || {
            crate::invocation_services::with_integer_parser(|| {
                let normalized = crate::leaf_arguments::collect(
                    CliCommand::Natal,
                    &[
                        "--max-aspects".into(),
                        "7".into(),
                        "--max-aspects".into(),
                        "7".into(),
                    ],
                    &[],
                    crate::PresentationProfile::default(),
                )
                .expect("each occurrence admitted");
                assert_eq!(parser.0.load(Ordering::SeqCst), 2);
                let mut flags = RenderFlags::default();
                let mut index = 0;
                while index < normalized.len() {
                    assert_eq!(
                        take_render_flag("natal", &normalized, &mut index, &mut flags),
                        Some(Ok(true))
                    );
                    index += 1;
                }
                let resolved = resolve_command_render(&flags, false).expect("prepared count");
                assert_eq!(resolved.max_aspects, Some(PresentationLimit::Prefix(2)));
                assert_eq!(
                    parser.0.load(Ordering::SeqCst),
                    2,
                    "collector/finish must not convert again"
                );
            })
        },
    );
    struct FailureParser(Arc<std::io::Error>);
    impl CommandIntegerParser for FailureParser {
        fn parse_integer(&self, _: &str) -> Result<CommandInteger, KerykeionError> {
            Err(KerykeionError::OperationFailed(self.0.to_string()))
        }
    }
    crate::invocation_services::with_services(
        Arc::new(CommandServices {
            integer_parser: Some(Arc::new(FailureParser(Arc::new(std::io::Error::other(
                "owned backing",
            ))))),
            ..CommandServices::default()
        }),
        || {
            crate::invocation_services::with_integer_parser(|| {
                let failure = crate::leaf_arguments::collect(
                    CliCommand::Natal,
                    &["--max-aspects".into(), "7".into()],
                    &[],
                    crate::PresentationProfile::default(),
                )
                .expect_err("non-conversion failure stays unexpected");
                assert_eq!(failure.code, EXIT_UNEXPECTED);
                assert_eq!(failure.stdout, "");
                assert!(failure.stderr.contains("RuntimeError: owned backing"));
                assert!(!failure.stderr.contains("invalid int value"));
            })
        },
    );
}
