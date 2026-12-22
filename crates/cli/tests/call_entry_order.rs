//! Actual terminal call entry controls, with no astronomical operation.

/// Entry precedence, real metadata short circuits and unchanged invoke fallback.
#[test]
fn call_entry_order_and_metadata_short_circuits_share_the_policy() {
    let store = std::env::temp_dir().join(format!("kerykeion-call-entry-{}", std::process::id()));
    let run = |args: &[&str]| {
        kerykeion_cli::run_command_with_store(
            &args.iter().map(|v| (*v).to_owned()).collect::<Vec<_>>(),
            false,
            &store,
        )
    };
    let missing = run(&["call", "--format", "wrong"]);
    assert_eq!(missing.code, 4, "{missing:?}");
    assert!(
        missing
            .stderr
            .contains("call needs a target (Factory.method) or --list."),
        "{missing:?}"
    );
    assert!(!missing.stderr.contains("unknown format"));
    let unknown = run(&["call", "DefinitelyAbsent", "--explain", "--format", "wrong"]);
    assert_eq!(unknown.code, 4, "{unknown:?}");
    assert!(unknown.stderr.contains("DefinitelyAbsent"), "{unknown:?}");
    assert!(!unknown.stderr.contains("unknown format"));
    let listed = run(&[
        "call",
        "DefinitelyAbsent",
        "--list",
        "--explain",
        "--param",
        "bad",
        "--format",
        "json",
    ]);
    assert_eq!(listed.code, 0, "{listed:?}");
    let rows: serde_json::Value = serde_json::from_str(&listed.stdout).unwrap();
    assert!(
        rows.as_array()
            .unwrap()
            .iter()
            .any(|row| row["owner"] == "ProfectionsFactory")
    );
    let explained = run(&[
        "call",
        "ProfectionsFactory.from_subject",
        "--explain",
        "--param",
        "bad",
        "-s",
        "missing",
        "--format",
        "json",
    ]);
    assert_eq!(explained.code, 0, "{explained:?}");
    let rows: serde_json::Value = serde_json::from_str(&explained.stdout).unwrap();
    assert!(
        rows.as_array()
            .unwrap()
            .iter()
            .any(|row| row["name"] == "subject")
    );
    let invoked = run(&[
        "call",
        "DominantsFactory.available_methods",
        "--format",
        "json",
    ]);
    assert_eq!(invoked.code, 0, "{invoked:?}");
    assert!(invoked.stdout.contains("modern"), "{invoked:?}");
    assert!(
        !store.exists(),
        "metadata/refusal routes must not create a profile store"
    );
}
