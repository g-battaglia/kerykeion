//! Exercise profile storage, location resolution and recipe overrides.

use super::*;

#[test]
fn natal_selects_stored_profiles() {
    // `natal -s` runs the stored recipe end to end. A saved recipe casts the same
    // subject as the equivalent inline flags.
    let store = test_store();
    let outcome = run_store(
        "subject save ada --name Ada --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "save: {}", outcome.stderr);
    let via_profile = run_store("natal -s ada -f json", &store);
    assert_eq!(
        via_profile.code, EXIT_OK,
        "natal -s: {}",
        via_profile.stderr
    );
    let via_inline = run_store(
        "natal --name Ada --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f json",
        &store,
    );
    assert_eq!(via_inline.code, EXIT_OK, "inline: {}", via_inline.stderr);
    assert_eq!(
        via_profile.stdout, via_inline.stdout,
        "stored recipe and inline flags cast the same subject"
    );
    // The `--subject=` form resolves the same profile.
    let via_long = run_store("natal --subject=ada -f json", &store);
    assert_eq!(via_long.code, EXIT_OK, "--subject=: {}", via_long.stderr);
    assert_eq!(via_long.stdout, via_inline.stdout);
    // Inline flags override the stored recipe (profile first, flags win).
    let overridden = run_store("natal -s ada --date 2000-01-01 -f json", &store);
    assert_eq!(overridden.code, EXIT_OK, "override: {}", overridden.stderr);
    assert!(
        overridden.stdout.contains("2000-01-01"),
        "inline --date wins: {}",
        &overridden.stdout[..overridden.stdout.len().min(400)]
    );
    assert!(
        !overridden.stdout.contains("1990-07-15"),
        "stored date is replaced"
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn natal_stored_overlay_applies_calc_and_set() {
    // `natal -s` folds the inline `--with`/`--without`/`--set` over the
    // stored recipe (profile → inline → with → without → set): the same
    // toggles the recipe carries, plus per-invocation overrides.
    let store = test_store();
    let outcome = run_store(
        "subject save ada --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "save: {}", outcome.stderr);

    let toggled = run_store("natal -s ada --with dignities -f json", &store);
    assert_eq!(toggled.code, EXIT_OK, "--with: {}", toggled.stderr);
    assert!(
        toggled.stdout.contains("\"decan_number\":"),
        "overlay enables dignities"
    );

    let renamed = run_store("natal -s ada --set name=Overlay -f json", &store);
    assert_eq!(renamed.code, EXIT_OK, "--set: {}", renamed.stderr);
    assert!(
        renamed.stdout.contains("\"name\": \"Overlay\""),
        "overlay renames"
    );

    // `--without` clears a toggle the stored recipe enables.
    let outcome = run_store(
        "subject save dee --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome --with dignities",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "save dee: {}", outcome.stderr);
    let cleared = run_store("natal -s dee --without dignities -f json", &store);
    assert_eq!(cleared.code, EXIT_OK, "--without: {}", cleared.stderr);
    super::commands::assert_point_field_null(&cleared.stdout, "decan_number");

    // The stored recipe itself is untouched by the overlay.
    let plain = run_store("natal -s dee -f json", &store);
    assert_eq!(plain.code, EXIT_OK, "plain: {}", plain.stderr);
    assert!(
        plain.stdout.contains("\"decan_number\":"),
        "stored toggle survives"
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn natal_stored_profiles_keep_pinned_errors() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    // A missing profile names the store miss with suggestions.
    let outcome = run_store("natal -s ad", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("No profile named 'ad'"));
    assert!(outcome.stderr.contains("Did you mean: ada?"));
    // A stale `iso_utc` recipe mode without a moment is a recipe error.
    write_recipe(
        &store,
        "stale",
        &serde_json::json!({
            "name": "s", "mode": "iso_utc", "date": "2001-01-01", "time": "10:00",
            "lat": 1.0, "lng": 2.0, "tz_str": "Europe/Rome", "online": false,
        }),
    );
    let outcome = run_store("natal -s stale -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("iso_utc mode needs --iso-utc"));
    // ...unless inline flags re-pin the mode to `birth`.
    let outcome = run_store("natal -s stale --date 2001-01-01 -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "re-pinned: {}", outcome.stderr);
    // A stored partial coordinate group refuses like the merge guard.
    write_recipe(
        &store,
        "partial",
        &serde_json::json!({"name": "s", "date": "2001-01-01", "time": "10:00", "lat": 1.0}),
    );
    let outcome = run_store("natal -s partial -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("all-or-nothing"));
    assert!(outcome.stderr.contains("geocoded defaults"));
    // A stored bad sidereal mode names the pinned error.
    write_recipe(
        &store,
        "badsid",
        &serde_json::json!({
            "name": "s", "date": "2001-01-01", "time": "10:00",
            "lat": 1.0, "lng": 2.0, "tz_str": "Europe/Rome", "sidereal_mode": "not-a-mode",
        }),
    );
    let outcome = run_store("natal -s badsid -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("unknown sidereal mode 'not-a-mode'")
    );
    // A recipe `extra` block folds over the base fields.
    write_recipe(
        &store,
        "withex",
        &serde_json::json!({
            "name": "s", "date": "2001-01-01", "time": "10:00",
            "lat": 1.0, "lng": 2.0, "tz_str": "Europe/Rome", "online": false,
            "extra": {"lat": 5.0, "altitude": 99},
        }),
    );
    let outcome = run_store("natal -s withex -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "extra fold: {}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("natal -s emits JSON");
    assert_eq!(payload["lat"], serde_json::json!(5.0), "extra wins");
    assert_eq!(payload["altitude"], serde_json::json!(99.0));
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn now_takes_no_profile() {
    // The pinned `now` has no profile parameter: `-s` is a usage error.
    let outcome = run(&argv("now -s ada"), true);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(outcome.stderr.contains("unrecognized arguments: -s ada"));
}

#[test]
fn analysis_commands_need_a_stored_profile() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    for command in ["aspects", "dominants", "moon", "relationship-score"] {
        let outcome = run_store(command, &store);
        assert_eq!(outcome.code, EXIT_INVALID_INPUT, "command {command}");
        assert!(
            outcome
                .stderr
                .contains(&format!("{command} needs -s <profile>")),
            "command {command}: {}",
            outcome.stderr
        );
    }
    // The second subject is checked after the first resolves.
    let outcome = run_store("aspects -s ada", &store);
    assert_eq!(outcome.code, EXIT_OK, "single path needs no -S");
    let outcome = run_store("relationship-score -s ada", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("relationship-score needs -S <profile>"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn chart_commands_need_stored_profiles() {
    let store = test_store();
    write_pair(&store);
    for command in [
        "synastry",
        "transit",
        "composite",
        "return --year 1991",
        "progression --target-year 2020",
    ] {
        let outcome = run_store(command, &store);
        assert_eq!(outcome.code, EXIT_INVALID_INPUT, "command {command}");
        let cmd = command.split(' ').next().unwrap_or(command);
        assert!(
            outcome
                .stderr
                .contains(&format!("{cmd} needs -s <profile>")),
            "command {command}: {}",
            outcome.stderr
        );
    }
    // The second subject is checked after the first resolves.
    for (command, extra) in [("synastry", ""), ("composite", "")] {
        let outcome = run_store(&format!("{command} -s ada{extra}"), &store);
        assert_eq!(outcome.code, EXIT_INVALID_INPUT, "command {command}");
        assert!(
            outcome
                .stderr
                .contains(&format!("{command} needs -S <profile>")),
            "command {command}: {}",
            outcome.stderr
        );
    }
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn unknown_profile_suggests_close_names() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("aspects -s ad", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("No profile named 'ad'"));
    assert!(outcome.stderr.contains("Did you mean: ada?"));
    assert!(
        !outcome.stderr.contains("ada?."),
        "no trailing dot after the pinned `?`: {}",
        outcome.stderr
    );
    let outcome = run_store("aspects -s missing --help", &store);
    assert_eq!(outcome.code, EXIT_OK, "help wins before resolution");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn profile_name_charset_is_guarded() {
    let store = test_store();
    assert!(check_profile_name("ada lovelace-1.5").is_ok());
    assert!(check_profile_name("a*b").is_err());
    assert!(check_profile_name("..").is_err());
    assert!(check_profile_name(" leading").is_err());
    assert_eq!(
        check_profile_name("\u{ad}"),
        Err(KerykeionError::InvalidConfiguration(
            "invalid profile name '\\xad': use only ASCII letters, digits, spaces, '_', '-' and '.', with no leading or trailing spaces or dots".into()
        ))
    );
    // The pin raises before the charset check on an empty name.
    let empty = check_profile_name("").unwrap_err();
    assert_eq!(empty.to_string(), "profile name must not be empty");
    // Path-shaped specs never reach the store: they are missing files.
    let outcome = run_store("aspects -s ../evil", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("No such profile file"));
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn missing_named_home_is_an_unexpected_runtime_error() {
    let store = test_store();
    let error =
        resolve_profile_path(&store, "~kerykeion-no-such-account-9701/missing.json").unwrap_err();
    assert!(matches!(error, KerykeionError::InternalError(_)));
    assert_eq!(error.to_string(), "Could not determine home directory.");
}

#[test]
fn profile_envelope_requires_name_and_input() {
    // The pin's `Profile` requires `name`/`input` (`Field required` at
    // load); the readers refuse a file missing either before any other
    // work, on `show` and on the factory-backed `verify` alike.
    let store = test_store();
    std::fs::write(
        store.join("noname.json"),
        "{\"kerykeion_profile\": 1, \"input\": {\"name\": \"X\"}}",
    )
    .expect("nameless recipe is writable");
    std::fs::write(
        store.join("noinput.json"),
        "{\"kerykeion_profile\": 1, \"name\": \"ghost\"}",
    )
    .expect("inputless recipe is writable");
    for line in [
        "subject show noname",
        "subject show noinput",
        "subject verify noname",
    ] {
        let outcome = run_store(line, &store);
        assert_eq!(outcome.code, EXIT_INVALID_INPUT, "{line}");
        assert!(
            outcome.stderr.contains("invalid input at "),
            "{line}: {}",
            outcome.stderr
        );
        assert!(
            outcome.stderr.contains("Field required"),
            "{line}: {}",
            outcome.stderr
        );
    }
    // Field errors retain Source declaration order before typed projection.
    std::fs::write(
            store.join("multi.json"),
            "{\"kerykeion_profile\": 1, \"name\": \"M\", \"input\": {\"active_points\": 7, \"custom_ayanamsa_t0\": \"abc\"}}",
        )
        .expect("multi-bad recipe is writable");
    let outcome = run_store("subject show multi", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("invalid input at input.active_points: Input should be a valid array"),
        "canonical order surfaces the pin's first error: {}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn stored_subject_warnings_reach_stderr() {
    // A polar recipe keeps its house fallback on the analysis path: the
    // single-chart model nests the subject, like the pin.
    let store = test_store();
    write_recipe(
        &store,
        "tromso",
        &serde_json::json!({
            "name": "Tromso",
            "date": "1990-07-15",
            "time": "10:30",
            "lat": 69.65,
            "lng": 18.96,
            "tz_str": "Europe/Oslo",
        }),
    );
    let outcome = run_store("aspects -s tromso", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(
        outcome.stderr.contains("kerykeion: warning:"),
        "fallback warns: {}",
        outcome.stderr
    );
    // …and `--warnings-as-errors` escalates after the payload is out.
    let outcome = run_store("--warnings-as-errors aspects -s tromso", &store);
    assert_eq!(outcome.code, EXIT_WARNINGS_AS_ERRORS);
    assert!(!outcome.stdout.is_empty(), "the payload stays out");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn technique_subs_need_a_stored_profile() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    write_recipe(&store, "bob", &rome_recipe());
    // Every sub names its missing `-s` like the pin (`{cmd} needs -s`).
    for line in [
        "technique profections",
        "technique firdaria",
        "technique zr",
        "technique receptions",
        "technique horary",
        "technique midpoints",
        "technique directions",
        "technique acg",
        "technique heliacal",
        "technique relocate --new-lat 45.4 --new-lng 9.2",
        "technique nodes",
        "technique solar-arc --target-year 2030",
        "technique fixed-stars",
    ] {
        let outcome = run_store(line, &store);
        assert_eq!(outcome.code, EXIT_INVALID_INPUT, "line {line}");
        let cmd = line.split_whitespace().nth(1).expect("sub");
        assert!(
            outcome
                .stderr
                .contains(&format!("{cmd} needs -s <profile>")),
            "line {line}: {}",
            outcome.stderr
        );
    }
    // House comparison checks `-s` first, then `-S`.
    let outcome = run_store("technique house-comparison", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("house-comparison needs -s"));
    let outcome = run_store("technique house-comparison -s ada", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("house-comparison needs -S"));
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn sky_profile_commands_name_their_spec() {
    let outcome = run(&argv("sky phenomena"), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("phenomena needs -s <profile>"));
    let outcome = run(&argv("sky occultations -s ada"), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("occultations needs --planet"));
}

#[test]
fn subject_save_round_trip_and_readers() {
    let store = test_store();
    let outcome = run_store(
        "subject save ada --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "save: {}", outcome.stderr);
    let saved = store.join("ada.json");
    assert!(saved.is_file(), "recipe persisted");
    assert!(
        outcome.stdout.trim_end() == saved.display().to_string(),
        "path on stdout: {}",
        outcome.stdout
    );
    assert!(
        outcome.stderr.contains("Saved profile 'ada'"),
        "human line: {}",
        outcome.stderr
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&saved)
            .expect("stat")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "recipe is 0600");
    }

    let outcome = run_store("subject show ada -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "show: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"Europe/Rome\""),
        "{}",
        outcome.stdout
    );

    let outcome = run_store("subject list -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "list: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"ada\""), "{}", outcome.stdout);
    let outcome = run_store("subject list", &store);
    assert_eq!(outcome.code, EXIT_OK);
    assert!(
        outcome.stdout.lines().any(|line| line == "ada"),
        "{}",
        outcome.stdout
    );

    let outcome = run_store("subject path ada", &store);
    assert_eq!(outcome.code, EXIT_OK, "path: {}", outcome.stderr);
    assert_eq!(outcome.stdout.trim_end(), saved.display().to_string());
    assert!(outcome.stderr.is_empty());

    let outcome = run_store("subject verify ada -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "verify: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"ok\": true"),
        "{}",
        outcome.stdout
    );
    assert!(
        outcome.stdout.contains("\"sun\": \"Can\""),
        "{}",
        outcome.stdout
    );
    assert!(outcome.stdout.contains("\"moon\""), "{}", outcome.stdout);
    assert!(
        outcome.stdout.contains("\"ascendant\""),
        "{}",
        outcome.stdout
    );
    std::fs::remove_dir_all(&store).ok();
}

/// Observe metadata sampling without changing the process clock or allowing
/// profile/settings reads. The store assertion executes at the clock callback,
/// not merely before/after the complete command.
fn with_save_observers<R>(
    store: &Path,
    store_exists_at_metadata: bool,
    operation: impl FnOnce(&std::sync::atomic::AtomicUsize) -> R,
) -> R {
    use chrono::TimeZone;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    struct Clock {
        store: PathBuf,
        expected_exists: bool,
        reads: Arc<AtomicUsize>,
    }
    impl crate::invocation_services::CommandClock for Clock {
        fn now_utc(&self) -> chrono::DateTime<chrono::Utc> {
            assert_eq!(self.store.exists(), self.expected_exists);
            self.reads.fetch_add(1, Ordering::Relaxed);
            chrono::Utc.with_ymd_and_hms(2023, 6, 15, 12, 0, 0).unwrap()
        }
    }
    struct NoInput;
    impl crate::invocation_io::CommandInput for NoInput {
        fn read_file(&self, path: &Path) -> std::io::Result<Vec<u8>> {
            panic!("saving must not read {}", path.display());
        }
    }
    let reads = Arc::new(AtomicUsize::new(0));
    let services = Arc::new(crate::invocation_services::CommandServices {
        clock: Some(Arc::new(Clock {
            store: store.to_owned(),
            expected_exists: store_exists_at_metadata,
            reads: reads.clone(),
        })),
        input: Some(Arc::new(NoInput)),
        ..Default::default()
    });
    crate::invocation_services::with_services(services, || operation(&reads))
}

#[test]
fn subject_save_keeps_suffix_recipe_metadata_and_path_failure_order() {
    use std::sync::atomic::Ordering;
    let root = test_store();
    let store = root.join("not-created");
    for (line, expected_code, needle, expected_reads) in [
        (
            "subject save bad.json --lat 1 --online --offline --with teleportation",
            EXIT_INVALID_INPUT,
            "cannot end in '.json'",
            0,
        ),
        (
            "subject save ../bad --lat invalid",
            crate::EXIT_USAGE,
            "invalid float value",
            0,
        ),
        (
            "subject save ../bad --lat 1",
            EXIT_INVALID_INPUT,
            "all-or-nothing",
            0,
        ),
        (
            "subject save ../bad --online --offline",
            EXIT_INVALID_INPUT,
            "mutually exclusive",
            0,
        ),
        (
            "subject save ../bad --city Rome --offline",
            EXIT_INVALID_INPUT,
            "--city cannot be resolved with --offline",
            0,
        ),
        (
            "subject save ../bad",
            EXIT_INVALID_INPUT,
            "invalid profile name",
            1,
        ),
    ] {
        with_save_observers(&store, false, |reads| {
            // Keep invocation services on this thread: run_store deliberately
            // spawns a thread and therefore would not inherit these observers.
            let outcome = crate::run_command_with_store(&argv(line), false, &store);
            assert_eq!(outcome.code, expected_code, "{line}: {}", outcome.stderr);
            assert!(outcome.stdout.is_empty(), "{line}");
            assert!(
                outcome.stderr.contains(needle),
                "{line}: {}",
                outcome.stderr
            );
            assert_eq!(reads.load(Ordering::Relaxed), expected_reads, "{line}");
            assert!(!store.exists(), "no directory after {line}");
        });
    }
    with_save_observers(&store, false, |reads| {
        let args = ["subject", "save", ""].map(str::to_owned);
        let outcome = crate::run_command_with_store(&args, false, &store);
        assert_eq!(outcome.code, EXIT_INVALID_INPUT);
        assert!(outcome.stderr.contains("profile name must not be empty"));
        assert!(outcome.stdout.is_empty());
        assert_eq!(reads.load(Ordering::Relaxed), 1);
        assert!(!store.exists());
    });
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn subject_save_distinguishes_store_display_and_overlaid_input_names() {
    use std::sync::atomic::Ordering;
    let root = test_store();
    for (index, (display, assignment, envelope_name, input_name)) in [
        (None, None, "ada", "ada"),
        (Some(""), None, "ada", "ada"),
        (Some(" "), None, " ", " "),
        (Some("Display"), Some("name=Recipe"), "Display", "Recipe"),
        (None, Some("name=null"), "ada", "ada"),
        (None, Some("name="), "ada", ""),
    ]
    .into_iter()
    .enumerate()
    {
        let store = root.join(format!("case-{index}"));
        let mut args = vec!["subject".into(), "save".into(), "ada".into()];
        if let Some(display) = display {
            args.extend(["--name".into(), display.into()]);
        }
        if let Some(assignment) = assignment {
            args.extend(["--set".into(), assignment.into()]);
        }
        with_save_observers(&store, false, |reads| {
            let outcome = crate::run_command_with_store(&args, false, &store);
            assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
            let path = store.join("ada.json");
            assert_eq!(outcome.stdout, format!("{}\n", path.display()));
            assert_eq!(
                outcome.stderr,
                format!("Saved profile 'ada' ({}).\n", path.display())
            );
            assert_eq!(reads.load(Ordering::Relaxed), 1);
            let raw = std::fs::read_to_string(&path).unwrap();
            let document: serde_json::Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(document["name"], envelope_name);
            assert_eq!(document["input"]["name"], input_name);
            assert_eq!(document["meta"]["created_at"], "2023-06-15T12:00:00+00:00");
            assert!(!raw.ends_with('\n'));
            assert_eq!(std::fs::read_dir(&store).unwrap().count(), 1);
        });
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn subject_save_directory_and_atomic_failures_emit_no_success_lines() {
    use std::sync::atomic::Ordering;
    let root = test_store();
    let blocker = root.join("not-a-directory");
    std::fs::write(&blocker, "untouched").unwrap();
    let store = blocker.join("store");
    with_save_observers(&store, false, |reads| {
        let outcome = crate::run_command_with_store(&argv("subject save ada"), false, &store);
        assert_eq!(outcome.code, EXIT_INVALID_INPUT);
        assert!(outcome.stdout.is_empty());
        assert!(outcome.stderr.contains("cannot create the profile store"));
        assert!(!outcome.stderr.contains("Saved profile"));
        assert_eq!(reads.load(Ordering::Relaxed), 1);
        assert_eq!(std::fs::read_to_string(&blocker).unwrap(), "untouched");
    });
    let store = root.join("store");
    std::fs::create_dir_all(store.join("ada.json")).unwrap();
    with_save_observers(&store, true, |reads| {
        let outcome = crate::run_command_with_store(&argv("subject save ada"), false, &store);
        assert_eq!(outcome.code, EXIT_INVALID_INPUT);
        assert!(outcome.stdout.is_empty());
        assert!(outcome.stderr.contains("cannot write"));
        assert!(!outcome.stderr.contains("Saved profile"));
        assert_eq!(reads.load(Ordering::Relaxed), 1);
        assert!(store.join("ada.json").is_dir());
        assert_eq!(std::fs::read_dir(&store).unwrap().count(), 1);
    });
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn subject_save_rejects_bad_input() {
    let store = test_store();
    for (line, needle) in [
        (
            "subject save ada.json --date 1990-07-15",
            "cannot end in '.json'",
        ),
        (
            "subject save ../ada --date 1990-07-15",
            "invalid profile name",
        ),
        (
            "subject save ada --date 1990-07-15 --time 10:30 --lat 41.9",
            "all-or-nothing",
        ),
        (
            "subject save ada --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome --city Roma --online",
            "either --city or --lat",
        ),
        (
            "subject save ada --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome --online --offline",
            "mutually exclusive",
        ),
        (
            "subject save ada --date 1990-07-15 --with teleportation",
            "unknown feature 'teleportation'",
        ),
        (
            "subject save ada --date 1990-07-15 --set dignities",
            "--set expects key=value",
        ),
        (
            "subject save ada --date 1990-07-15 --set _x=1",
            "refuses private parameter",
        ),
        (
            "subject save ada --date 1990-07-15 --set nosuchfield=1",
            "is not a profile field",
        ),
        (
            "subject save ada --date 1990-07-15 --set lat=abc",
            "wrong type",
        ),
        (
            "subject save ada --date 1990-07-15 --houses Nope",
            "unknown house system",
        ),
    ] {
        let outcome = run_store(line, &store);
        assert_eq!(outcome.code, EXIT_INVALID_INPUT, "line {line}");
        assert!(
            outcome.stderr.contains(needle),
            "line {line}: {}",
            outcome.stderr
        );
    }
    assert!(!store.join("ada.json").exists(), "no recipe on failure");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn subject_save_with_set_and_toggles() {
    let store = test_store();
    let outcome = run_store(
        "subject save ada --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome --with dignities --without gauquelin --set altitude=120 --set online=false",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "save: {}", outcome.stderr);
    let outcome = run_store("subject show ada -f json", &store);
    assert_eq!(outcome.code, EXIT_OK);
    assert!(
        outcome.stdout.contains("\"calculate_dignities\": true"),
        "{}",
        outcome.stdout
    );
    assert!(
        outcome.stdout.contains("\"calculate_gauquelin\": false"),
        "{}",
        outcome.stdout
    );
    assert!(
        outcome.stdout.contains("\"altitude\": 120"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store("subject verify ada -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "verify: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"ok\": true"));
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn stored_profile_with_gauquelin_serves_on_load() {
    // A recipe enabling both horizon enrichments materializes them on
    // `natal -s` (the stored-profile frame threads the same `BirthData`
    // slots as the inline path): inputs mirror the owned pin+LEB
    // fixture `validation/references/reference-local-space-gauquelin/tropical_rome.json`,
    // so the Sun sector reuses the back04 budget (0.002).
    let store = test_store();
    let outcome = run_store(
        "subject save gq --date 1990-06-16 --time 20:30 --lat 41.9028 --lng 12.4964 --tz Europe/Rome --with gauquelin --with local_space --set online=false",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "save: {}", outcome.stderr);
    let outcome = run_store("natal -s gq -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "natal -s: {}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("stdout is a clean JSON payload");
    let ring_len = payload
        .get("gauquelin_sector_cusps")
        .and_then(|ring| ring.as_array())
        .expect("36-sector ring present")
        .len();
    assert_eq!(ring_len, 36, "ring has 36 cusps");
    let sector = payload
        .get("sun")
        .and_then(|sun| sun.get("gauquelin_sector"))
        .and_then(|value| value.as_f64())
        .expect("Sun sector numeric");
    assert!(
        (sector - 18.7634).abs() <= 0.002,
        "Sun sector ~18.7634, got {sector}"
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn subject_save_file_matches_pinned_shape() {
    // The saved file is the pinned `Profile` byte shape: envelope and
    // recipe keys in field-definition order, two-space indent, UTF-8
    // with no trailing newline, mode 0600 over a 0700 store.
    let store = test_store();
    let outcome = run_store(
        "subject save ada --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome --set altitude=1_000",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "save: {}", outcome.stderr);
    let raw = std::fs::read_to_string(store.join("ada.json")).expect("recipe file");
    assert!(
        !raw.ends_with('\n'),
        "no trailing newline, like model_dump_json"
    );
    let version = raw.find("\"kerykeion_profile\"").expect("envelope key");
    let name = raw.find("\"name\"").expect("envelope key");
    let input = raw.find("\"input\"").expect("envelope key");
    let meta = raw.find("\"meta\"").expect("envelope key");
    assert!(
        version < name && name < input && input < meta,
        "envelope order"
    );
    let mode = raw.find("\"mode\"").expect("recipe key");
    let date = raw.find("\"date\"").expect("recipe key");
    let lat = raw.find("\"lat\"").expect("recipe key");
    let calculate = raw.find("\"calculate_dignities\"").expect("recipe key");
    let extra = raw.find("\"extra\"").expect("recipe key");
    assert!(
        input < mode && mode < date && date < lat,
        "recipe head order"
    );
    assert!(calculate < extra, "recipe tail order");
    let meta_version = raw.find("\"kerykeion_version\"").expect("meta key");
    let backend = raw.find("\"backend\"").expect("meta key");
    let created = raw.find("\"created_at\"").expect("meta key");
    assert!(
        meta < meta_version && meta_version < backend && backend < created,
        "meta order"
    );
    // The underscore coercion follows Python's `int`: `1_000` is 1000.
    assert!(raw.contains("\"altitude\": 1000"), "coerced int: {raw}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(store.join("ada.json"))
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "recipe is 0600");
        let mode = std::fs::metadata(&store)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o700, "store is 0700");
    }
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn subject_show_uses_pinned_key_order() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("subject show ada -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "show: {}", outcome.stderr);
    let stdout = outcome.stdout;
    let version = stdout.find("\"kerykeion_profile\"").expect("envelope key");
    let name = stdout.find("\"name\"").expect("envelope key");
    let input = stdout.find("\"input\"").expect("envelope key");
    let meta = stdout.find("\"meta\"").expect("envelope key");
    assert!(version < name && name < input && input < meta, "show order");
}

#[test]
fn subject_verify_summary_uses_pinned_key_order() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("subject verify ada -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "verify: {}", outcome.stderr);
    let stdout = outcome.stdout;
    let mut positions = [
        "\"ok\"",
        "\"name\"",
        "\"zodiac_type\"",
        "\"sun\"",
        "\"moon\"",
        "\"ascendant\"",
    ]
    .iter()
    .map(|key| stdout.find(key).unwrap_or(usize::MAX));
    let mut last = 0;
    for position in positions.by_ref() {
        assert!(
            position > last && position != usize::MAX,
            "summary order: {stdout}"
        );
        last = position;
    }
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn subject_verify_rejects_unknown_recipe_keys() {
    // The pinned `ProfileInput(extra="forbid")` refuses unknown `input`
    // keys (exit 4); unknown envelope keys still load.
    let store = test_store();
    write_recipe(&store, "badinput", &serde_json::json!({"bogus_key": 1}));
    let outcome = run_store("subject verify badinput -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("invalid input at input.bogus_key: Extra inputs are not permitted")
    );
    write_recipe(
        &store,
        "future",
        &serde_json::json!({
            "name": "s", "date": "2001-01-01", "time": "10:00",
            "lat": 1.0, "lng": 2.0, "tz_str": "Europe/Rome", "online": false,
        }),
    );
    let path = store.join("future.json");
    let mut document: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("recipe")).expect("json");
    document["future_envelope"] = serde_json::json!(true);
    document["kerykeion_profile"] = serde_json::json!(99);
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&document).expect("json"),
    )
    .expect("recipe");
    let outcome = run_store("subject verify future -f json", &store);
    assert_eq!(
        outcome.code, EXIT_OK,
        "envelope tolerance: {}",
        outcome.stderr
    );
    let outcome = run_store("subject show future -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "show: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"kerykeion_profile\": 99"),
        "version echoes"
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn atomic_profile_exclusive_collision_replace_and_failure_cleanup() {
    use std::os::unix::fs::PermissionsExt as _;
    let store = test_store();
    std::fs::create_dir_all(&store).unwrap();
    let path = store.join("exclusive.json");
    let collision = store.join(format!(".exclusive.json.{}.1.tmp", std::process::id()));
    std::fs::write(&collision, "untouched").unwrap();
    std::fs::write(&path, "old").unwrap();
    crate::profiles::write_profile_atomic(&path, "名字\n😀").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "名字\n😀");
    assert_eq!(std::fs::read_to_string(&collision).unwrap(), "untouched");
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let refused = store.join("directory.json");
    std::fs::create_dir(&refused).unwrap();
    assert!(crate::profiles::write_profile_atomic(&refused, "body").is_err());
    assert!(refused.is_dir());
    let names = std::fs::read_dir(&store)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect::<Vec<_>>();
    assert_eq!(
        names.len(),
        3,
        "failed replacement leaves no temporary file"
    );
    std::fs::remove_dir_all(store).unwrap();
}
