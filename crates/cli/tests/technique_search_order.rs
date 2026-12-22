//! Essential standalone search-command stage controls; no astronomical query.

/// Application profile refusal must precede latitude-band conversion.
#[test]
fn acg_profile_refusal_precedes_latitude_conversion() {
    let store = std::env::temp_dir().join(format!("kerykeion-search-order-{}", std::process::id()));
    let args = ["technique", "acg", "--lat-range", "bad", "-f", "json"].map(String::from);
    let result = kerykeion_cli::run_command_with_store(&args, false, &store);
    assert_eq!(result.code, 4, "{result:?}");
    assert!(
        result.stderr.contains("acg needs -s <profile>"),
        "{result:?}"
    );
    assert!(!result.stderr.contains("--lat-range needs"), "{result:?}");
    assert!(!store.exists(), "read refusal must not create a store");
}
