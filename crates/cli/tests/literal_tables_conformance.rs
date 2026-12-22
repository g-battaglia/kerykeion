//! Literal options shown by the CLI agree with the pinned input catalog.

use kerykeion_cli::call::cli_literals::LITERAL_TABLES;
use kerykeion_core::foundation::enums::{HouseName, Sign};
use std::collections::HashMap;
use std::path::PathBuf;

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .to_owned()
}

fn cases() -> serde_json::Value {
    let text = std::fs::read_to_string(
        workspace().join("validation/references/reference-literals/cases.json"),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

/// Reference values for one literal alias, in pin source order.
/// `LITERAL_TABLES` as a name → values map.
fn shipped_tables() -> HashMap<&'static str, Vec<&'static str>> {
    LITERAL_TABLES
        .iter()
        .map(|(name, values)| (*name, values.to_vec()))
        .collect()
}

#[test]
fn literal_tables_match_reference() {
    let cases = cases();
    let shipped = shipped_tables();
    let mut count = 0;
    for case in cases.as_array().unwrap() {
        if case["kind"] != "table" {
            continue;
        }
        let alias = case["payload"]["alias"].as_str().unwrap();
        let want: Vec<&str> = case["expected"]["values"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect();
        let got = shipped
            .get(alias)
            .unwrap_or_else(|| panic!("LITERAL_TABLES lacks {alias}"));
        assert_eq!(got, &want, "alias {alias}");
        count += 1;
    }
    assert_eq!(count, 33, "every pin string alias must be pinned");
    assert_eq!(shipped.len(), 33, "no extra tables beyond the pin");
}

#[test]
fn non_string_aliases_stay_excluded() {
    let cases = cases();
    let case = cases
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == "exclusion.non-string-aliases")
        .expect("exclusion case");
    let expected = &case["expected"];
    assert_eq!(
        expected["int_aliases"],
        serde_json::json!(["HouseNumbers", "SignNumbers"])
    );
    assert_eq!(expected["tuple_constant"], serde_json::json!("SIGN_CODES"));
    let shipped = shipped_tables();
    for name in ["HouseNumbers", "SignNumbers", "SIGN_CODES"] {
        assert!(
            !shipped.contains_key(name),
            "{name} must stay excluded like the pin"
        );
    }
    // The int domains stay covered by the typed vocabularies: twelve sign
    // codes (`0..12` index domain) and one-based house numbers (`1..=12`).
    assert_eq!(Sign::ORDERED.len(), 12);
    for number in 1..=12u8 {
        assert!(HouseName::from_number(number).is_some(), "house {number}");
    }
    assert!(HouseName::from_number(0).is_none());
    assert!(HouseName::from_number(13).is_none());
}
