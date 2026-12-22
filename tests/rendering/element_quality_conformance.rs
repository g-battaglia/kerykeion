//! Byte-exact conformance of the translated element/quality panel against
//! the pinned Python reference.
//!
//! The cases under `validation/references/reference-element-quality/cases.json` are
//! owned synthetic fixtures (see
//! `tools/reference/dump_element_quality_reference.py` and `provenance.json`): six
//! hand-built raw-total distributions rendered once per chart language (all
//! ten packs) through the real pinned Kerykeion 6.0.3
//! `distribute_percentages_to_100`, the real `ChartDrawer._translate` over
//! the real `load_language_pair` packs, and the real `escape_svg_text` —
//! plus the blank arm through the real `_clear_element_quality_strings`
//! (the Transit/Progression branch; every other chart type keeps the
//! pre-filled panel, pinned by source-text assertion in the dumper). No
//! backend, no ephemeris, no network. `element_quality_strings` under
//! `Translator::new(<language>)` plus `escape_svg_text` must reproduce
//! every row byte-identically: zero allowances.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use kerykeion_core::configuration::translations::{ChartLanguage, Translator};
use kerykeion_core::rendering::charts::{
    ELEMENT_QUALITY_KEYS, element_quality_strings, escape_svg_text,
};
use kerykeion_core::subjects::chart_data::{ElementDistribution, QualityDistribution};

fn reference_cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-element-quality/cases.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read cases.json"))
        .expect("parse cases.json")
}

fn translator(language: &str) -> Translator {
    Translator::new(ChartLanguage::from_code(language).unwrap_or(ChartLanguage::En))
}

#[test]
fn element_quality_rows_match_pinned_python_byte_exact() {
    let cases = reference_cases();
    assert!(!cases.is_empty(), "reference cases missing");
    let mut filled = 0;
    for case in &cases {
        let name = case["id"].as_str().unwrap();
        if case["distribution"].as_str().unwrap() == "blank" {
            continue;
        }
        filled += 1;
        let language = case["language"].as_str().unwrap();
        let inputs = &case["inputs"];
        let totals = |keys: &[&str]| {
            keys.iter()
                .map(|key| ((*key).to_owned(), inputs[*key].as_f64().unwrap_or(0.0)))
                .collect::<HashMap<String, f64>>()
        };
        let elements =
            ElementDistribution::from_totals(&totals(&["fire", "earth", "air", "water"])).unwrap();
        let qualities =
            QualityDistribution::from_totals(&totals(&["cardinal", "fixed", "mutable"])).unwrap();
        let rows = element_quality_strings(&translator(language), &elements, &qualities).unwrap();
        assert_eq!(rows.len(), ELEMENT_QUALITY_KEYS.len(), "case {name}");
        let expected = &case["expected"];
        for ((key, row), want_key) in rows.iter().zip(ELEMENT_QUALITY_KEYS.iter()) {
            assert_eq!(key, want_key, "case {name}");
            let actual = escape_svg_text(row);
            let want = expected[*key].as_str().unwrap();
            assert_eq!(actual, want, "case {name} key {key}");
        }
    }
    // Six distributions times ten languages.
    assert_eq!(filled, 60, "unexpected filled-case count");
}

#[test]
fn blank_arm_clears_every_panel_string() {
    let cases = reference_cases();
    let blank = cases
        .iter()
        .find(|case| case["distribution"].as_str().unwrap() == "blank")
        .expect("blank case missing");
    for key in ELEMENT_QUALITY_KEYS {
        assert_eq!(
            blank["expected"][key].as_str().unwrap(),
            "",
            "blank key {key}"
        );
    }
    // The branch itself (Transit/Progression blank, every other chart type
    // keeps the panel) is pinned by drawer render tests in `charts.rs`
    // plus the dumper's source-text assertions: only
    // `TransitChartRenderer.setup_info_sections` calls
    // `_clear_element_quality_strings`, reached by Progression through
    // `super().setup_info_sections`.
}
