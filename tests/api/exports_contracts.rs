use kerykeion_core::foundation::exports::{
    BEHAVIOUR_CHANGES_NOTE, MIGRATION_GUIDE_URL, RemovedName, V5_REMOVED_NAMES, is_removed_v5_name,
    removed_name_message, unknown_attribute_message, unknown_module_attribute_message,
};

#[test]
fn removed_export_records_preserve_exact_names_and_migration_messages() {
    let names = V5_REMOVED_NAMES.map(|RemovedName { name, .. }| name);
    assert_eq!(
        names,
        [
            "AstrologicalSubject",
            "KerykeionChartSVG",
            "NatalAspects",
            "SynastryAspects"
        ]
    );
    let RemovedName { name, message } = V5_REMOVED_NAMES[2];
    assert_eq!(
        message,
        "'NatalAspects' was removed in v6. Use AspectsFactory instead:\n    from kerykeion import AspectsFactory\n    aspects = AspectsFactory.single_chart_aspects(subject)"
    );
    assert!(is_removed_v5_name(name));
    assert_eq!(
        removed_name_message(name).unwrap(),
        format!("{message}{BEHAVIOUR_CHANGES_NOTE}\nMigration guide: {MIGRATION_GUIDE_URL}")
    );
    assert!(!is_removed_v5_name("AspectsFactory"));
    assert_eq!(removed_name_message("AspectsFactory"), None);
}

#[test]
fn missing_attributes_quote_the_original_namespace_and_name() {
    assert_eq!(
        unknown_attribute_message("can't"),
        "module 'kerykeion' has no attribute \"can't\""
    );
    assert_eq!(
        unknown_module_attribute_message("kerykeion.schemas", "not\npresent"),
        "module 'kerykeion.schemas' has no attribute 'not\\npresent'"
    );
}
