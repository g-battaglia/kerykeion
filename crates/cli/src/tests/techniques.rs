//! Exercise technique requests, selection flags and report output.

use super::*;

#[test]
fn technique_group_menu_and_unknown_subs() {
    let store = test_store();
    let outcome = run_store("technique", &store);
    assert_eq!(outcome.code, EXIT_OK);
    assert!(outcome.stdout.contains("profections"));
    assert!(outcome.stdout.contains("fixed-stars"));
    let outcome = run_store("technique --help", &store);
    assert_eq!(outcome.code, EXIT_OK);
    let outcome = run_store("technique frobnicate -s ada", &store);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(outcome.stderr.contains("invalid choice: 'frobnicate'"));
    // The pinned parser includes the complete command choices.
    let outcome = run_store("technique relocete -s ada", &store);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(outcome.stderr.contains("relocate"), "{}", outcome.stderr);
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn technique_helps_and_unknown_options() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    for sub in [
        "profections",
        "firdaria",
        "zr",
        "receptions",
        "horary",
        "midpoints",
        "directions",
        "acg",
        "heliacal",
        "relocate",
        "nodes",
        "house-comparison",
        "solar-arc",
        "fixed-stars",
    ] {
        let outcome = run_store(&format!("technique {sub} --help"), &store);
        assert_eq!(outcome.code, EXIT_OK, "sub {sub}");
        assert!(outcome.stdout.contains("-s"), "sub {sub}");
    }
    let outcome = run_store("technique midpoints -s ada --bogus", &store);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(
        outcome.stderr.contains("unrecognized arguments: --bogus"),
        "{}",
        outcome.stderr
    );
    // `relocate` takes the pinned `with_render_flags` set, like the
    // subject/chart commands: knobs run, bad knobs refuse exit 4.
    let outcome = run_store(
        "technique relocate -s ada --new-lat 45.4 --new-lng 9.2 --theme dark -f json",
        &store,
    );
    assert_eq!(
        outcome.code, EXIT_OK,
        "relocate --theme: {}",
        outcome.stderr
    );
    let outcome = run_store(
        "technique relocate -s ada --new-lat 45.4 --new-lng 9.2 --theme bogus -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("--theme must be one of"),
        "{}",
        outcome.stderr
    );
    // Render knobs stay undeclared on the other technique subs (exit 2,
    // like argparse rejecting an unknown option).
    let outcome = run_store("technique midpoints -s ada --theme dark", &store);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(
        outcome
            .stderr
            .contains("unrecognized arguments: --theme dark"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn technique_single_models_report_and_refuse() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    // Report text for the five single-model techniques…
    for (sub, marker) in [
        ("profections", "Profection"),
        ("firdaria", "Firdaria"),
        ("zr", "Zodiacal"),
        ("receptions", "Reception"),
        ("horary", "Horary"),
    ] {
        let outcome = run_store(&format!("technique {sub} -s ada"), &store);
        assert_eq!(outcome.code, EXIT_OK, "sub {sub}: {}", outcome.stderr);
        assert!(
            outcome.stdout.contains(marker),
            "sub {sub} reports: {}",
            &outcome.stdout[..outcome.stdout.len().min(200)]
        );
        assert!(outcome.stderr.is_empty(), "sub {sub}: {}", outcome.stderr);
    }
    // …JSON parses, and xml/svg name the pinned refusals.
    let outcome = run_store("technique profections -s ada -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert!(payload.get("current").is_some());
    assert!(payload.get("years").is_some());
    let outcome = run_store("technique profections -s ada -f xml", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: ProfectionsModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("technique horary -s ada -f svg", &store);
    assert_eq!(outcome.code, EXIT_KERYKEION);
    assert!(
        outcome
            .stderr
            .contains("SVG output needs a chart-data model")
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn technique_flag_guards_match_the_pin() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("technique zr -s ada --levels 5", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("--levels must be between 1 and 4"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("technique zr -s ada --lot comet", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("--lot must be"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("technique relocate -s ada --new-lat 45.4", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("relocate needs --new-lat and --new-lng"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("technique solar-arc -s ada", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("solar-arc needs --target-year or --target-iso"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("technique directions -s ada --aspects bogus", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("--aspects must be one of"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("technique directions -s ada --aspects trine:6", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("without an orb; drop the ':orb'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("technique acg -s ada --lat-range nope", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("--lat-range needs 'min,max'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("technique horary -s ada --moon-void --no-moon-void", &store);
    assert_eq!(outcome.code, EXIT_OK, "last face wins: {}", outcome.stderr);
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn technique_lists_render_blocks_and_json() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("technique midpoints -s ada", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(outcome.stdout.starts_with("# MidpointModel\n"));
    let outcome = run_store("technique midpoints -s ada -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json list");
    assert!(payload.is_array() && !payload.as_array().expect("list").is_empty());
    let outcome = run_store("technique midpoints -s ada -f xml", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(outcome.stdout.trim_start().starts_with('<'));
    let outcome = run_store("technique directions -s ada --max-years 1", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(outcome.stdout.starts_with("# PrimaryDirectionModel\n"));
    let outcome = run_store("technique acg -s ada --step 30", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(outcome.stdout.starts_with("# ACGLineModel\n"));
    let outcome = run_store("technique nodes -s ada", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("nodes json");
    assert!(payload.get("nodes").is_some() || payload.is_object());
    let outcome = run_store("technique fixed-stars -s ada --orb 0.01 -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    // Structural: a JSON list either way (empty without data files).
    assert!(
        serde_json::from_str::<serde_json::Value>(&outcome.stdout)
            .expect("json")
            .is_array()
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn technique_dual_and_target_commands_run() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    write_recipe(&store, "bob", &rome_recipe());
    let outcome = run_store("technique house-comparison -s ada -S bob -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert!(payload.get("first_points_in_second_houses").is_some());
    let outcome = run_store("technique house-comparison -s ada -S bob -f xml", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(outcome.stdout.trim_start().starts_with('<'));
    let outcome = run_store(
        "technique solar-arc -s ada --target-year 2030 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert!(payload.get("solar_arc").is_some());
    assert!(payload.get("directed_points").is_some());
    let outcome = run_store(
        "technique solar-arc -s ada --target-year 2030 -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let outcome = run_store("technique heliacal -s ada --count 1 -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(
        serde_json::from_str::<serde_json::Value>(&outcome.stdout)
            .expect("json")
            .is_array()
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn technique_relocate_recases_and_draws() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store(
        "technique relocate -s ada --new-lat 45.4 --new-lng 9.2 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("city").and_then(|city| city.as_str()),
        Some("Relocated")
    );
    assert!(
        (payload
            .get("lat")
            .and_then(|lat| lat.as_f64())
            .unwrap_or(0.0)
            - 45.4)
            .abs()
            < 1e-12
    );
    // The moment is unchanged: only its local representation moves.
    let relocated_jd = payload
        .get("julian_day")
        .and_then(|jd| jd.as_f64())
        .expect("relocated instant");
    let cast = run_store("aspects -s ada -f json", &store);
    assert_eq!(cast.code, EXIT_OK, "stderr: {}", cast.stderr);
    let natal_jd = serde_json::from_str::<serde_json::Value>(&cast.stdout)
        .expect("aspects json")
        .get("subject")
        .and_then(|subject| subject.get("julian_day"))
        .and_then(|jd| jd.as_f64())
        .expect("natal instant");
    assert!(
        (relocated_jd - natal_jd).abs() < 1e-9,
        "relocation keeps the instant: {relocated_jd} vs {natal_jd}"
    );
    let outcome = run_store(
        "technique relocate -s ada --new-lat 45.4 --new-lng 9.2 -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(outcome.stdout.contains("<svg"));
    let outcome = run_store(
        "technique relocate -s ada --new-lat 45.4 --new-lng 9.2 -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(outcome.stdout.trim_start().starts_with('<'));
    // The relocated subject's own warnings surface on stderr.
    write_recipe(
        &store,
        "tromso",
        &serde_json::json!({
            "name": "Tromso",
            "date": "1990-07-15",
            "time": "10:30",
            "lat": 41.9,
            "lng": 12.5,
            "tz_str": "Europe/Rome",
        }),
    );
    let outcome = run_store(
        "technique relocate -s tromso --new-lat 69.65 --new-lng 18.96",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    assert!(
        outcome.stderr.contains("kerykeion: warning:"),
        "relocated fallback warns: {}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn technique_envelope_needs_json() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("technique midpoints -s ada -f text --envelope", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("--envelope wraps the payload"));
    let outcome = run_store("technique midpoints -s ada -f json --envelope", &store);
    assert_eq!(outcome.code, EXIT_OK, "stderr: {}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("envelope is JSON");
    assert!(payload.get("kerykeion").is_some());
    assert!(payload.get("data").is_some());
    std::fs::remove_dir_all(&store).ok();
}
