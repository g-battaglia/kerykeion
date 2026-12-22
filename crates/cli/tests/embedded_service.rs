//! Public in-process CLI service and standalone envelope equivalence.

use kerykeion_cli::{CommandOutcome, run_command, run_command_with_store};
use std::process::Command;

#[test]
fn embedded_service_matches_binary_help_version_and_invalid_input() {
    for args in [vec!["--help"], vec!["--version"], vec!["does-not-exist"]] {
        let argv: Vec<String> = args.iter().map(|value| (*value).to_owned()).collect();
        let actual: CommandOutcome = run_command(&argv, false);
        let binary = Command::new(env!("CARGO_BIN_EXE_kerykeion"))
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(actual.code, binary.status.code().unwrap());
        assert_eq!(actual.stdout.as_bytes(), binary.stdout);
        assert_eq!(actual.stderr.as_bytes(), binary.stderr);
    }
}

#[test]
fn explicit_store_service_does_not_touch_the_default_store() {
    let dir = std::env::temp_dir().join(format!("kerykeion-service-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let argv = [
        "subject".to_owned(),
        "list".to_owned(),
        "-f".to_owned(),
        "json".to_owned(),
    ];
    let outcome = run_command_with_store(&argv, false, &dir);
    assert_eq!(outcome.code, 0, "{}", outcome.stderr);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&outcome.stdout).unwrap(),
        serde_json::json!([])
    );
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    std::fs::remove_dir(&dir).unwrap();
}
