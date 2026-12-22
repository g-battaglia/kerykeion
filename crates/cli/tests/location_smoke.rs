//! Native location command tests: offline inputs, merge errors and real
//! loopback HTTP through the invocation's native GeoNames transport.

mod geonames;

use std::process::Command;

/// Run offline/early-refusal cases through the actual binary.
fn run(args: &[&str], store: &std::path::Path) -> (String, String, i32) {
    let output = Command::new(env!("CARGO_BIN_EXE_kerykeion"))
        .args(args)
        .env("XDG_CONFIG_HOME", store)
        .env("KERYKEION_CLI_FORMAT", "json")
        .env_remove("KERYKEION_GEONAMES_USERNAME")
        .output()
        .expect("the kerykeion binary runs");
    (
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        output.status.code().unwrap_or(-1),
    )
}

/// A fresh profile home.
fn fresh_store(tag: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!(
        "kerykeion-location-smoke-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock runs")
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).expect("home is creatable");
    home
}

/// Write a stored profile document directly (for recipes the `subject
/// save` spellings cannot express, like a bare city recipe).
fn write_profile(store: &std::path::Path, name: &str, input: &serde_json::Value) {
    let dir = store.join("kerykeion").join("subjects");
    std::fs::create_dir_all(&dir).expect("store dir is creatable");
    let document = serde_json::json!({
        "kerykeion_profile": 1,
        "name": name,
        "input": input,
    });
    std::fs::write(dir.join(format!("{name}.json")), document.to_string())
        .expect("profile is writable");
}

#[test]
fn explicit_online_lookup_uses_native_http_and_resolved_fields() {
    let store = fresh_store("online");
    let peer = geonames::Peer::new(200);
    // LocationData preserves the requested city; GeoNames fills coordinates,
    // nation and timezone rather than replacing it with the response label.
    for (args, city) in [
        (
            vec![
                "natal",
                "--date",
                "1990-07-15",
                "--time",
                "10:30",
                "--city",
                "Rome",
                "--nation",
                "IT",
            ],
            "Rome",
        ),
        (
            vec![
                "natal",
                "--date",
                "1990-07-15",
                "--time",
                "10:30",
                "--online",
            ],
            "Greenwich",
        ),
        (vec!["now", "--city", "Rome"], "Rome"),
    ] {
        let (stdout, stderr, code) = peer.run(&args, &store);
        assert_eq!(code, 0, "{stderr}");
        let result: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(result["city"], city);
        assert_eq!(result["tz_str"], "Europe/Rome");
        assert_eq!(result["lat"], 41.9);
        assert_eq!(result["lng"], 12.5);
    }
    let requests = peer.requests();
    assert!(requests.iter().any(|line| line.contains("/searchJSON?")));
    assert!(requests.iter().any(|line| line.contains("/timezoneJSON?")));
    assert!(
        requests
            .iter()
            .all(|line| line.contains("username=owned-offline-user"))
    );
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn place_merge_refusals_keep_the_pin_texts() {
    let store = fresh_store("merge");
    let base = [
        "natal",
        "--date",
        "1990-07-15",
        "--time",
        "10:30",
        "--lat",
        "41.9",
        "--lng",
        "12.5",
        "--tz",
        "Europe/Rome",
    ];
    // City with coordinates: two answers to one place.
    let mut args = base.to_vec();
    args.extend(["--city", "Rome"]);
    let (_stdout, stderr, code) = run(&args, &store);
    assert_eq!(code, 4, "stderr: {stderr}");
    assert!(
        stderr.contains("pass either --city or --lat/--lng/--tz, not both"),
        "stderr: {stderr}"
    );
    // `--online` with `--offline`: mutually exclusive.
    let mut args = base.to_vec();
    args.extend(["--online", "--offline"]);
    let (_stdout, stderr, code) = run(&args, &store);
    assert_eq!(code, 4, "stderr: {stderr}");
    assert!(stderr.contains("mutually exclusive"), "stderr: {stderr}");
    // City with `--offline`: geocoding needs the network.
    let (_stdout, stderr, code) = run(
        &[
            "natal",
            "--date",
            "1990-07-15",
            "--time",
            "10:30",
            "--city",
            "Rome",
            "--offline",
        ],
        &store,
    );
    assert_eq!(code, 4, "stderr: {stderr}");
    assert!(
        stderr.contains("--city cannot be resolved with --offline"),
        "stderr: {stderr}"
    );
    // Partial coordinates keep the all-or-nothing text.
    let (_stdout, stderr, code) = run(
        &[
            "natal",
            "--date",
            "1990-07-15",
            "--time",
            "10:30",
            "--lat",
            "41.9",
        ],
        &store,
    );
    assert_eq!(code, 4, "stderr: {stderr}");
    assert!(stderr.contains("all-or-nothing"), "stderr: {stderr}");
    // Bare `--online` takes no value, like `--envelope`.
    let mut args = base.to_vec();
    args.extend(["--online=yes"]);
    let (_stdout, stderr, code) = run(&args, &store);
    assert_eq!(code, 2, "stderr: {stderr}");
    assert!(
        stderr.contains("argument --online/--no-online: ignored explicit argument 'yes'"),
        "stderr: {stderr}"
    );
    let _ = std::fs::remove_dir_all(&store);
}

#[test]
fn offline_flags_are_satisfied_no_ops_on_complete_coordinates() {
    let store = fresh_store("offline");
    for flag in ["--offline", "--no-online"] {
        let (stdout, stderr, code) = run(
            &[
                "natal",
                "--date",
                "1990-07-15",
                "--time",
                "10:30",
                "--lat",
                "41.9",
                "--lng",
                "12.5",
                "--tz",
                "Europe/Rome",
                flag,
            ],
            &store,
        );
        assert_eq!(code, 0, "{flag} stderr: {stderr}");
        assert!(stdout.contains("\"city\": \"Greenwich\""), "{flag} payload");
    }
    // Explicit `--online` with complete coordinates performs no lookup
    // (explicit values win, like the pin): the cast succeeds offline.
    let (stdout, stderr, code) = run(
        &[
            "now",
            "--lat",
            "41.9",
            "--lng",
            "12.5",
            "--tz",
            "Europe/Rome",
            "--online",
        ],
        &store,
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("\"city\": \"Greenwich\""), "payload");
    let peer = geonames::Peer::new(200);
    let (stdout, stderr, code) = peer.run(&["now"], &store);
    assert_eq!(code, 0, "{stderr}");
    let result: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(result["city"], "Greenwich");
    assert_eq!(result["lat"], 41.9);
    assert_eq!(result["tz_str"], "Europe/Rome");
    assert!(!peer.requests().is_empty());
    let _ = std::fs::remove_dir_all(&store);
}

#[test]
fn stored_recipes_resolve_online_through_the_cast() {
    let store = fresh_store("stored");
    // Stored city recipes use the same native HTTP location owner.
    let peer = geonames::Peer::new(200);
    write_profile(
        &store,
        "city",
        &serde_json::json!({
            "name": "C",
            "date": "1990-07-15",
            "time": "10:30",
            "city": "Rome",
            "nation": "IT",
        }),
    );
    let (stdout, stderr, code) = peer.run(&["natal", "-s", "city"], &store);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&stdout).unwrap()["city"],
        "Rome"
    );
    // A stored online recipe with complete coordinates casts offline.
    write_profile(
        &store,
        "wired",
        &serde_json::json!({
            "name": "W",
            "date": "1990-07-15",
            "time": "10:30",
            "lat": 41.9,
            "lng": 12.5,
            "tz_str": "Europe/Rome",
            "online": true,
        }),
    );
    let (stdout, stderr, code) = run(&["natal", "-s", "wired"], &store);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("\"city\": \"Greenwich\""), "payload");
    // With no date, the birth recipe fails at its original moment parser
    // before any selected-cache or location acquisition.
    write_profile(&store, "placeless", &serde_json::json!({"name": "N"}));
    let (stdout, stderr, code) = run(&["natal", "-s", "placeless"], &store);
    assert_eq!(code, 4, "stderr: {stderr}");
    assert!(stdout.is_empty());
    assert_eq!(
        stderr,
        format!(
            "kerykeion: error: {}\n",
            kerykeion_cli::call::cli_validation::MISSING_BIRTH_DATE
        )
    );
    // `--set online=true` over a stored offline recipe attempts the lookup.
    let (_stdout, stderr, code) =
        peer.run(&["natal", "-s", "city", "--set", "online=true"], &store);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(!peer.requests().is_empty());
    let _ = std::fs::remove_dir_all(&store);
}

#[test]
fn native_http_failure_keeps_network_exit_and_offline_bypass() {
    let store = fresh_store("network-error");
    let peer = geonames::Peer::new(503);
    let (stdout, stderr, code) = peer.run(
        &[
            "natal",
            "--date",
            "1990-07-15",
            "--time",
            "10:30",
            "--city",
            "Rome",
            "--nation",
            "IT",
        ],
        &store,
    );
    assert_eq!(code, 7, "{stderr}");
    assert!(stdout.is_empty());
    assert_eq!(
        stderr,
        "kerykeion: error: GeoNames request failed: HTTP status 503\n"
    );
    let requests = peer.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].contains("/searchJSON?"));
    let (_, stderr, code) = peer.run(
        &[
            "natal",
            "--date",
            "1990-07-15",
            "--time",
            "10:30",
            "--lat",
            "41.9",
            "--lng",
            "12.5",
            "--tz",
            "Europe/Rome",
            "--online",
        ],
        &store,
    );
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(
        peer.requests(),
        requests,
        "complete coordinates bypass HTTP"
    );
    std::fs::remove_dir_all(store).unwrap();
}
