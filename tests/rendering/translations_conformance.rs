//! Chart label translations conformance vs pinned Python.
//!
//! Inputs: owned fixtures in `validation/references/reference-translations/`
//! (Kerykeion 6.0.3 `LANGUAGE_SETTINGS` leaves plus the real
//! `get_translations` / `load_language_pair` / `load_language_settings`
//! behavior arms, no backend; provenance in `provenance.json`; see
//! `tools/reference/dump_translations_reference.py`). Every string compares byte-exact
//! (zero allowances).
//!
//! Documented adaptations (recorded, not hidden): the `None`-means-missing
//! primary arm and the override-merge `language_pack` path have no direct
//! Rust analogue — every stored value is a `&'static str`, so only absent key
//! paths fall through.
//! `fallback_missing_keys_use_default` pins the Rust fall-through on keys the
//! shipped packs both lack, mirroring the synthetic-dict reference arms.

use std::path::PathBuf;

use kerykeion_core::configuration::translations::{
    ChartLanguage, lookup, resolve_code, select, translate,
};

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn cases() -> serde_json::Value {
    let text = std::fs::read_to_string(
        workspace().join("validation/references/reference-translations/cases.json"),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn language(code: &str) -> ChartLanguage {
    code.parse().unwrap()
}

#[test]
fn full_table_byte_exact() {
    let cases = cases();
    let mut count = 0;
    for case in cases.as_array().unwrap() {
        if case["kind"] != "lookup" {
            continue;
        }
        let lang = language(case["payload"]["language"].as_str().unwrap());
        let key = case["payload"]["key"].as_str().unwrap();
        let want = case["expected"]["value"].as_str().unwrap();
        assert_eq!(lookup(lang, key), Some(want), "{}", case["name"]);
        count += 1;
    }
    assert_eq!(count, 2140, "every shipped leaf must be pinned");
}

#[test]
fn fallback_chain_byte_exact() {
    let cases = cases();
    for case in cases.as_array().unwrap() {
        if case["kind"] != "fallback" {
            continue;
        }
        let name = case["name"].as_str().unwrap();
        let want = case["expected"]["value"].as_str().unwrap();
        let got = match name {
            "fallback.unknown-key-default" => {
                translate(ChartLanguage::It, "no_such_key", "dflt").to_owned()
            }
            "fallback.unknown-language-selects-english" => {
                translate(resolve_code("XX"), "info", "dflt").to_owned()
            }
            "fallback.nested-weekday" => {
                translate(ChartLanguage::It, "weekdays.Monday", "dflt").to_owned()
            }
            // Synthetic-dict arms: both shipped packs carry identical key
            // sets, so divergent primary/fallback tables cannot occur in
            // the static packs. The precedence core they pin is `select`,
            // fed here with the same layer shapes the reference used.
            "fallback.none-primary-falls-through" => select(None, Some("FB"), "dflt").to_owned(),
            "fallback.missing-both-yields-default" => select(None, None, "dflt").to_owned(),
            "fallback.selected-beats-fallback" => {
                select(Some("SEL"), Some("FB"), "dflt").to_owned()
            }
            "fallback.fallback-beats-builtin" => select(None, Some("FB"), "dflt").to_owned(),
            other => panic!("unmapped fallback case {other}"),
        };
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn fallback_missing_keys_use_default() {
    // Rust fall-through: an absent key path yields the caller default, the
    // analogue of the source `_SENTINEL`-to-default arm (pinned above on the
    // unknown-key reference case as well).
    assert_eq!(translate(ChartLanguage::It, "no_such_key", "dflt"), "dflt");
    assert_eq!(
        translate(ChartLanguage::En, "weekdays.Nope", "dflt"),
        "dflt"
    );
    assert_eq!(
        translate(ChartLanguage::Cn, "celestial_points.Nope", "dflt"),
        "dflt"
    );
}

#[test]
fn pair_and_settings_shape_byte_exact() {
    let cases = cases();
    let by_name: std::collections::HashMap<&str, &serde_json::Value> = cases
        .as_array()
        .unwrap()
        .iter()
        .map(|case| (case["name"].as_str().unwrap(), case))
        .collect();
    for lang in ["IT", "CN"] {
        let key = format!("pair.{lang}.info");
        let case = by_name[key.as_str()];
        let want_selected = case["expected"]["selected"].as_str().unwrap();
        let want_fallback = case["expected"]["fallback"].as_str().unwrap();
        assert_eq!(translate(language(lang), "info", "dflt"), want_selected);
        assert_eq!(translate(ChartLanguage::En, "info", "dflt"), want_fallback);
    }
    // Unknown codes resolve to English, matching `_select_language`.
    let case = by_name["pair.XX.info"];
    assert_eq!(
        translate(resolve_code("XX"), "info", "dflt"),
        case["expected"]["selected"].as_str().unwrap()
    );
    assert_eq!(
        case["expected"]["selected"].as_str().unwrap(),
        case["expected"]["fallback"].as_str().unwrap()
    );
    // Static tables need no aliasing copies; the lookup is repeatable.
    let case = by_name["pair.independence"];
    assert_eq!(
        translate(ChartLanguage::It, "info", "dflt"),
        case["expected"]["value"].as_str().unwrap()
    );
    let shape = &by_name["settings.shape"]["expected"];
    assert_eq!(shape["languages"].as_array().unwrap().len(), 10);
    assert_eq!(shape["top_keys"], 133);
    assert_eq!(shape["weekdays"], 7);
    assert_eq!(shape["celestial_points"], 76);
    let over = &by_name["settings.override"]["expected"];
    // The shipped value
    // the merge would replace is pinned here.
    assert_eq!(
        translate(ChartLanguage::It, "info", "dflt"),
        over["untouched"].as_str().unwrap()
    );
    assert_ne!(
        over["selected"].as_str().unwrap(),
        over["untouched"].as_str().unwrap()
    );
}

#[test]
fn language_codes_round_trip() {
    for code in ["EN", "FR", "PT", "IT", "CN", "ES", "RU", "TR", "DE", "HI"] {
        let lang: ChartLanguage = code.parse().unwrap();
        assert_eq!(lang.as_code(), code);
        assert_eq!(lang.to_string(), code);
        assert_eq!(resolve_code(code), lang);
    }
    assert!("it".parse::<ChartLanguage>().is_err());
    assert!("XX".parse::<ChartLanguage>().is_err());
    assert_eq!(resolve_code("XX"), ChartLanguage::En);
    assert_eq!(resolve_code(""), ChartLanguage::En);
}
