//! Output-variant translation review against the pinned Python reference.
//!
//! The cases under `validation/references/reference-output-variant-i18n/cases.json`
//! are pinned source-text facts (see
//! `tools/reference/dump_output_variant_i18n_reference.py`): the `ast` parse of
//! `kerykeion/charts/drawer.py` at Kerykeion 6.0.3
//! (`f7608a1dee404afc16a440e4bf565eeeec46bcbd`, no import, no backend)
//! records that every string-render entry point
//! (`generate_svg_string`, `generate_wheel_only_svg_string`,
//! `generate_aspect_grid_only_svg_string`) builds its substitution
//! mapping from the single shared `_create_template_dictionary()` with
//! zero `_translate` calls of its own, the `$slot` sets of the four
//! templates at the pin, and the complete `_translate` call-site
//! inventory with enclosing methods.
//!
//! The Rust port mirrors the single-path design: all variant documents
//! (`chart.xml`, `wheel_only.xml`, `modern_wheel.xml`,
//! `aspect_grid_only.xml`) render the translated title/description
//! through the shared builders. This suite pins that design:
//! entry-point/dict facts, template title slots in the vendored assets,
//! and full `_translate` key coverage (the only key without a live call
//! site is `lunation_day`, confined to the dead
//! `_format_lunation_day_string` helper the pinned package never calls).
//! Cross-document title identity across variants is pinned by the
//! drawer wiring test in `src/rendering/charts/mod.rs`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use kerykeion_core::configuration::translations::{ChartLanguage, Translator, is_known_leaf_key};

fn reference_cases() -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references")
        .join("reference-output-variant-i18n")
        .join("cases.json");
    let text = fs::read_to_string(&path).expect("read output-variant-i18n reference");
    serde_json::from_str(&text).expect("parse output-variant-i18n reference")
}

#[test]
fn variant_entry_points_share_the_single_translation_path() {
    let cases = reference_cases();
    let methods = cases["methods"].as_object().expect("methods map");
    assert_eq!(methods.len(), 3, "pinned string-render entry points");
    for name in [
        "generate_svg_string",
        "generate_wheel_only_svg_string",
        "generate_aspect_grid_only_svg_string",
    ] {
        let method = &methods[name];
        assert!(
            method["calls_create_template_dictionary"]
                .as_u64()
                .expect("dict-call count")
                >= 1,
            "{name} builds from _create_template_dictionary",
        );
        assert_eq!(
            method["translate_call_count"]
                .as_u64()
                .expect("translate count"),
            0,
            "{name} carries no _translate call of its own",
        );
        assert!(
            method["substitutes_full_model_dump"]
                .as_bool()
                .expect("model_dump flag"),
            "{name} substitutes the full template-dict dump",
        );
    }
}

#[test]
fn vendored_variant_templates_carry_the_pinned_title_slots() {
    let cases = reference_cases();
    let templates = cases["templates"].as_object().expect("templates map");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/templates");
    for name in ["wheel_only.xml", "modern_wheel.xml", "aspect_grid_only.xml"] {
        let pinned: Vec<&str> = templates[name]
            .as_array()
            .expect("pinned slot list")
            .iter()
            .map(|slot| slot.as_str().expect("slot string"))
            .collect();
        assert!(
            pinned.contains(&"stringTitle"),
            "{name} declares the translated title slot at the pin",
        );
        assert!(
            pinned.contains(&"stringDescription"),
            "{name} declares the translated description slot at the pin",
        );
        let asset = fs::read_to_string(root.join(name)).expect("read vendored template");
        for slot in pinned {
            assert!(
                asset.contains(&format!("${slot}")),
                "vendored {name} keeps the pinned ${slot} slot",
            );
        }
    }
}

#[test]
fn every_live_translate_key_resolves_through_translator() {
    let cases = reference_cases();
    let callsites = cases["translate_callsites"]
        .as_array()
        .expect("callsite list");
    assert!(!callsites.is_empty(), "pinned call-site inventory");
    let dead: HashSet<&str> = cases["dead_enclosing_methods"]
        .as_array()
        .expect("dead list")
        .iter()
        .map(|name| name.as_str().expect("dead method name"))
        .collect();
    assert_eq!(dead.len(), 4, "pinned dead-helper set");

    // Keys used only inside dead helpers.
    let mut live_keys: HashSet<&str> = HashSet::new();
    let mut dead_only: HashMap<&str, &str> = HashMap::new();
    for site in callsites {
        let key = site["key"].as_str().expect("key string");
        let enclosing = site["enclosing"].as_str().expect("enclosing method");
        assert!(
            is_known_leaf_key(key),
            "literal key {key} (in {enclosing}) is a known language-table leaf",
        );
        if dead.contains(enclosing) {
            dead_only.entry(key).or_insert(enclosing);
        } else {
            live_keys.insert(key);
        }
    }
    // Every dead-helper key is live elsewhere -- except `lunation_day`,
    // whose only call site is the never-called
    // `_format_lunation_day_string` (the label table entry itself ships
    // in every pack, so a future caller would resolve it).
    for (key, enclosing) in &dead_only {
        if *key == "lunation_day" {
            assert_eq!(
                *enclosing, "_format_lunation_day_string",
                "lunation_day stays confined to its dead helper",
            );
        } else {
            assert!(
                live_keys.contains(key),
                "dead-helper key {key} (in {enclosing}) is also live elsewhere",
            );
        }
    }
    assert!(
        dead_only.contains_key("lunation_day"),
        "the audit actually observes the dead lunation_day call site",
    );
    // Spot-check the live resolution path end to end.
    assert_eq!(
        Translator::new(ChartLanguage::It).translate("birth_chart", "Natal"),
        "Tema Natale",
    );
    assert_eq!(
        Translator::new(ChartLanguage::Cn).translate("transits", "Transits"),
        "流年合盤",
    );
}

#[test]
fn dynamic_translate_shapes_match_the_pinned_inventory() {
    let cases = reference_cases();
    let dynamic = cases["dynamic_translate_callsites"]
        .as_array()
        .expect("dynamic call-site list");
    // Pass-through delegates (`key`), weekday/house-system/phase builders
    // and return-label keys: all ported through `Translator` with the
    // same dynamic families (weekdays./celestial_points./houses_system_).
    let mut enclosing: Vec<&str> = dynamic
        .iter()
        .map(|site| site["enclosing"].as_str().expect("enclosing method"))
        .collect();
    enclosing.sort_unstable();
    let mut expected = vec![
        "_estimate_left_content_right_edge",
        "_estimate_required_width_full",
        "_format_houses_system_string",
        "_format_lunar_phase_name_string",
        "_get_chart_description",
        "_get_chart_title",
        "_get_chart_title",
        "_get_domification_string",
        "_get_perspective_string",
        "_return_label",
        "_translate",
        "_translate",
        "_translated_house_system",
        "build_lunar_phase_info",
        "build_relationship_score_info",
        "setup_info_sections",
    ];
    expected.sort_unstable();
    assert_eq!(enclosing, expected, "pinned dynamic _translate inventory");
}
