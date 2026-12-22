//! End-to-end smoke for all fourteen
//! `technique` subcommands on stored profiles through the real binary.
//!
//! Each subcommand casts a real stored subject through the LibEphemeris
//! backend and emits text/json/xml/svg with the envelope and exit roles;
//! refusals name their pinned texts. The store is a temporary directory
//! wired via `XDG_CONFIG_HOME`, so user profiles are never touched.

mod common;

use std::process::Command;

// The full native gate retains its existing valid Swiss data directory.

/// Run the built binary with `args` and `store` as the profile home.
fn run(args: &[&str], store: &std::path::Path) -> (String, String, i32) {
    let binary = common::binary();
    let output = Command::new(binary)
        .args(args)
        .env("XDG_CONFIG_HOME", store)
        .env("KERYKEION_CLI_FORMAT", "json")
        .output()
        .expect("the kerykeion binary runs");
    (
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        output.status.code().unwrap_or(-1),
    )
}

/// A fresh profile home with `ada`/`bob` Rome birth recipes.
fn seed_store() -> std::path::PathBuf {
    // pid + wall-clock nanos collide when parallel tests seed in the same
    // tick (the flake that empties a sibling test's store mid-loop), so a
    // process-wide counter keeps every home unique.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let home = std::env::temp_dir().join(format!(
        "kerykeion-tech-smoke-{}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock runs")
            .as_nanos()
    ));
    let dir = home.join("kerykeion").join("subjects");
    std::fs::create_dir_all(&dir).expect("store is creatable");
    for (name, date) in [("ada", "1990-07-15"), ("bob", "1985-03-22")] {
        let body = serde_json::json!({
            "kerykeion_profile": 1,
            "name": name,
            "input": {
                "name": name,
                "date": date,
                "time": "10:30",
                "lat": 41.9,
                "lng": 12.5,
                "tz_str": "Europe/Rome",
            },
            "meta": {},
        });
        std::fs::write(
            dir.join(format!("{name}.json")),
            serde_json::to_string_pretty(&body).expect("recipe serializes"),
        )
        .expect("recipe is writable");
    }
    home
}

/// A technique case: subcommand, extra argv and JSON payload assertion.
type TechniqueCase = (
    &'static str,
    &'static [&'static str],
    fn(&serde_json::Value),
);

#[test]
fn directed_commands_share_profile_order_and_existing_engines() {
    let home = seed_store();
    for (command, extras) in [
        ("directions", vec!["--aspects", "wrong"]),
        ("relocate", vec![]),
    ] {
        let mut args = vec!["technique", command, "-f", "bad"];
        args.extend(extras);
        let (stdout, stderr, code) = run(&args, &home);
        assert_eq!(code, 4, "{command}: {stderr}");
        assert!(stdout.is_empty());
        assert!(
            stderr.contains(&format!("{command} needs -s <profile>")),
            "{command}: {stderr}"
        );
    }
    let (stdout, stderr, code) = run(
        &[
            "technique",
            "directions",
            "-s",
            "ada",
            "--max-years",
            "1",
            "--rate",
            "naibod",
            "-f",
            "json",
        ],
        &home,
    );
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.ends_with('\n'));
    assert!(
        serde_json::from_str::<serde_json::Value>(&stdout)
            .unwrap()
            .is_array()
    );
    let (stdout, stderr, code) = run(
        &[
            "technique",
            "relocate",
            "-s",
            "ada",
            "--new-lat",
            "45.4",
            "--new-lng",
            "9.2",
            "-f",
            "xml",
        ],
        &home,
    );
    assert_eq!(code, 0, "{stderr}");
    assert!(!stdout.is_empty());
    assert!(stdout.ends_with('\n'));
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn selected_commands_share_profile_before_admission_and_real_factories() {
    let home = seed_store();
    for (command, extras) in [
        ("zr", vec!["--levels", "9"]),
        ("nodes", vec!["--method", "wrong"]),
        ("solar-arc", vec![]),
        ("house-comparison", vec![]),
    ] {
        let mut args = vec!["technique", command];
        args.extend(extras);
        let (stdout, stderr, code) = run(&args, &home);
        assert_eq!(code, 4, "{command}: {stderr}");
        assert!(stdout.is_empty());
        assert!(
            stderr.contains(&format!("{command} needs -s <profile>")),
            "{command}: {stderr}"
        );
    }
    for (command, extras, field) in [
        (
            "zr",
            vec!["--target-date", "2020-01-01", "--life-cap-years", "1"],
            "periods",
        ),
        ("nodes", vec!["--planets", "Mars"], "nodes"),
        (
            "solar-arc",
            vec!["--target-year", "2020", "--no-compute-aspects"],
            "directed_points",
        ),
        (
            "house-comparison",
            vec!["-S", "bob", "--planets", "Sun"],
            "first_subject_name",
        ),
    ] {
        let mut args = vec!["technique", command, "-s", "ada", "-f", "json"];
        args.extend(extras);
        let (stdout, stderr, code) = run(&args, &home);
        assert_eq!(code, 0, "{command}: {stderr}");
        let value: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert!(value.get(field).is_some(), "{command}: missing {field}");
    }
    for (command, extras) in [
        ("solar-arc", vec!["--target-year", "2020"]),
        ("house-comparison", vec!["-S", "bob", "--planets", "Sun"]),
    ] {
        let mut args = vec!["technique", command, "-s", "ada", "-f", "xml"];
        args.extend(extras);
        let (stdout, stderr, code) = run(&args, &home);
        assert_eq!(code, 0, "{command}: {stderr}");
        assert!(!stdout.trim().is_empty(), "{command}: missing XML");
        assert!(stdout.ends_with('\n'), "{command}: missing final newline");
    }
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn technique_json_payloads_are_real_casts() {
    let home = seed_store();
    // (sub, extra argv, JSON assertion on the payload)
    let cases: &[TechniqueCase] = &[
        ("profections", &[], |payload| {
            assert!(payload.get("current").is_some());
            assert!(payload.get("years").is_some());
        }),
        ("firdaria", &[], |payload| {
            assert!(payload.get("periods").is_some());
        }),
        ("zr", &[], |payload| {
            assert_eq!(
                payload.get("lot").and_then(|lot| lot.as_str()),
                Some("fortune")
            );
        }),
        ("receptions", &[], |payload| {
            assert!(payload.get("receptions").is_some());
        }),
        ("horary", &[], |payload| {
            assert!(payload.get("querent").is_some());
        }),
        ("midpoints", &[], |payload| {
            assert!(payload.is_array());
        }),
        ("directions", &["--max-years", "2"], |payload| {
            assert!(payload.is_array());
        }),
        ("acg", &["--step", "30"], |payload| {
            assert!(payload.is_array());
        }),
        ("heliacal", &["--count", "1"], |payload| {
            assert!(payload.is_array());
        }),
        ("nodes", &[], |payload| {
            assert!(payload.is_object());
        }),
        ("house-comparison", &["-S", "bob"], |payload| {
            assert!(payload.get("first_points_in_second_houses").is_some());
        }),
        ("solar-arc", &["--target-year", "2030"], |payload| {
            assert!(payload.get("solar_arc").is_some());
        }),
        ("fixed-stars", &[], |payload| {
            assert!(payload.is_array());
        }),
    ];
    for (sub, extra, check) in cases {
        let mut args = vec!["technique", *sub, "-s", "ada"];
        args.extend(*extra);
        let (stdout, stderr, code) = run(&args, &home);
        assert_eq!(code, 0, "technique {sub}: {stderr}");
        assert_eq!(stderr, "", "technique {sub}: {stderr}");
        let payload: serde_json::Value =
            serde_json::from_str(&stdout).expect("stdout is clean JSON");
        check(&payload);
    }
    // Relocate recasts the same instant at the new place.
    let (stdout, stderr, code) = run(
        &[
            "technique",
            "relocate",
            "-s",
            "ada",
            "--new-lat",
            "45.4",
            "--new-lng",
            "9.2",
        ],
        &home,
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    let payload: serde_json::Value = serde_json::from_str(&stdout).expect("relocated JSON");
    assert_eq!(
        payload.get("city").and_then(|city| city.as_str()),
        Some("Relocated")
    );
    let (natal, _, _) = run(&["technique", "profections", "-s", "ada"], &home);
    let _ = natal;
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn technique_text_reports_and_list_blocks() {
    let home = seed_store();
    let binary = common::binary();
    let text = |args: &[&str]| {
        let output = Command::new(&binary)
            .args(args)
            .env("XDG_CONFIG_HOME", &home)
            .env_remove("KERYKEION_CLI_FORMAT")
            .output()
            .expect("the binary runs");
        (
            String::from_utf8(output.stdout).expect("UTF-8"),
            output.status.code().unwrap_or(-1),
        )
    };
    // With no format env and a pipe, the binary still defaults per call:
    // force text explicitly for determinism.
    let (stdout, code) = text(&["technique", "profections", "-s", "ada", "-f", "text"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("Profection"), "stdout: {stdout:.200}");
    let (stdout, code) = text(&["technique", "midpoints", "-s", "ada", "-f", "text"]);
    assert_eq!(code, 0);
    assert!(stdout.starts_with("# MidpointModel\n"));
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn technique_refusals_and_exits() {
    let home = seed_store();
    let (stdout, stderr, code) = run(&["technique", "zr", "-s", "ada", "--levels", "9"], &home);
    assert_eq!(code, 4);
    assert!(stderr.contains("--levels must be between 1 and 4"));
    assert!(stdout.is_empty());
    let (_, stderr, code) = run(&["technique", "relocate", "-s", "ada"], &home);
    assert_eq!(code, 4);
    assert!(stderr.contains("relocate needs --new-lat and --new-lng"));
    let (_, stderr, code) = run(&["technique", "solar-arc", "-s", "ada"], &home);
    assert_eq!(code, 4);
    assert!(stderr.contains("solar-arc needs --target-year or --target-iso"));
    let (_, stderr, code) = run(&["technique", "midpoints", "-s", "ada", "-f", "svg"], &home);
    assert_eq!(code, 5);
    assert!(stderr.contains("SVG output needs a chart-data model"));
    let (stdout, stderr, code) = run(
        &[
            "technique",
            "relocate",
            "-s",
            "ada",
            "--new-lat",
            "45.4",
            "--new-lng",
            "9.2",
            "-f",
            "svg",
        ],
        &home,
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("<svg"));
    // `relocate` carries the pinned `with_render_flags` set, like `natal`:
    // the svg variant and theme knobs run, bad knobs refuse exit 4.
    let (stdout, stderr, code) = run(
        &[
            "technique",
            "relocate",
            "-s",
            "ada",
            "--new-lat",
            "45.4",
            "--new-lng",
            "9.2",
            "-f",
            "svg",
            "--svg-variant",
            "wheel",
            "--theme",
            "dark",
        ],
        &home,
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("<svg"));
    let (_, stderr, code) = run(
        &[
            "technique",
            "relocate",
            "-s",
            "ada",
            "--new-lat",
            "45.4",
            "--new-lng",
            "9.2",
            "--svg-variant",
            "bogus",
        ],
        &home,
    );
    assert_eq!(code, 4);
    assert!(stderr.contains("--svg-variant must be one of"));
    let (_, stderr, code) = run(
        &["technique", "midpoints", "-s", "ada", "--theme", "dark"],
        &home,
    );
    assert_eq!(code, 2);
    assert!(
        stderr.contains("unrecognized arguments: --theme dark"),
        "{stderr}"
    );
    let (_, stderr, code) = run(&["technique", "nope", "-s", "ada"], &home);
    assert_eq!(code, 2);
    assert!(
        stderr.contains("argument <command>: invalid choice: 'nope'"),
        "{stderr}"
    );
    std::fs::remove_dir_all(&home).ok();
}
