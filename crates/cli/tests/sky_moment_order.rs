//! Essential actual moment-command admission order, without any calculation.

/// Output format resolution must not precede required moment admission.
#[test]
fn moment_commands_require_from_before_format_resolution() {
    let store = std::env::temp_dir().join(format!("kerykeion-moment-order-{}", std::process::id()));
    for name in ["sun-times", "hours"] {
        let args = [
            "sky", name, "--lat", "1", "--lng", "2", "--tz", "UTC", "--format", "wrong",
        ]
        .map(String::from);
        let result = kerykeion_cli::run_command_with_store(&args, false, &store);
        assert_eq!(result.code, 4, "{result:?}");
        assert!(
            result
                .stderr
                .contains(&format!("{name} needs --from (an ISO date or datetime)")),
            "{result:?}"
        );
        assert!(!result.stderr.contains("unknown format"), "{result:?}");
    }
    assert!(
        !store.exists(),
        "inline admission must not read/create a profile store"
    );
}
