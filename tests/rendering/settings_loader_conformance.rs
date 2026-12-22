//! Conformance for the settings-table loader.
//!
//! Ports `kerykeion/settings/loader.py` (`load_settings_mapping`,
//! `SettingsSource`) and the merge layer it shares with
//! `kerykeion/settings/translations.py` (`load_language_settings`,
//! `_deep_merge`) at the pin (`f7608a1`, tag `v6.0.3`). Expectations were
//! probed against the pinned modules via an ephemeral `git archive`
//! (stub-loaded, no engine, read-only): `None`/default/empty equivalence,
//! bare-vs-wrapped overrides, recursive nested merge with sibling
//! preservation, scalar/mapping replacement in both directions, unvalidated
//! extra keys and new languages, wrapper-wins-siblings, copy independence
//! in both directions, and the `DeprecationWarning` on every
//! `load_settings_mapping` call (a compile-time `#[deprecated]` in Rust).

#![allow(deprecated)]

use kerykeion_core::configuration::translations::{
    ALL_LANGUAGES, KNOWN_LEAF_KEYS, load_language_settings, load_settings_mapping, lookup,
};
use serde_json::{Value, json};

/// Count the string leaves under a nested language pack.
fn count_leaves(value: &Value) -> usize {
    match value {
        Value::String(_) => 1,
        Value::Object(fields) => fields.values().map(count_leaves).sum(),
        _ => 0,
    }
}

#[test]
fn none_returns_full_shipped_table() {
    let mapping = load_settings_mapping(None).expect("None resolves");
    assert_eq!(
        mapping
            .as_object()
            .expect("mapping object")
            .keys()
            .collect::<Vec<_>>(),
        vec!["language_settings"]
    );
    let table = &mapping["language_settings"];
    let mut codes: Vec<&str> = table
        .as_object()
        .expect("table object")
        .keys()
        .map(String::as_str)
        .collect();
    codes.sort_unstable();
    let mut expected: Vec<&str> = ALL_LANGUAGES
        .iter()
        .map(|language| language.as_code())
        .collect();
    expected.sort_unstable();
    assert_eq!(codes, expected);
    // Spot-checks against the generated lookup table (byte-exactness itself
    // is proven by `tests/rendering/translations_conformance.rs`).
    assert_eq!(table["IT"]["domification"], "Domificazione");
    assert_eq!(table["IT"]["transits"], "Transiti per");
    assert_eq!(table["EN"]["weekdays"]["Monday"], "Monday");
    assert_eq!(table["EN"]["celestial_points"]["Sun"], "Sun");
    // Every pack carries exactly the shipped leaf set.
    for language in ALL_LANGUAGES {
        assert_eq!(
            count_leaves(&table[language.as_code()]),
            KNOWN_LEAF_KEYS.len(),
            "{}",
            language.as_code()
        );
    }
}

#[test]
fn empty_object_is_unmerged_like_falsy_source() {
    // The pin tests `if settings_source:` — an empty dict is falsy and
    // returns the table untouched.
    let plain = load_settings_mapping(None).expect("None resolves");
    let empty = load_settings_mapping(Some(&json!({}))).expect("empty resolves");
    assert_eq!(empty, plain);
    let wrapped_empty = load_settings_mapping(Some(&json!({"language_settings": {}})))
        .expect("wrapped empty merges to an equal table");
    assert_eq!(wrapped_empty, plain);
}

#[test]
fn bare_and_wrapped_overrides_merge_recursively() {
    let bare = load_settings_mapping(Some(&json!({"IT": {"domification": "XXX"}})))
        .expect("bare overrides merge");
    let wrapped = load_settings_mapping(Some(
        &json!({"language_settings": {"IT": {"domification": "XXX"}}}),
    ))
    .expect("wrapped overrides merge");
    assert_eq!(bare, wrapped);
    let table = &bare["language_settings"];
    assert_eq!(table["IT"]["domification"], "XXX");
    // Siblings survive the recursive merge; other languages are untouched.
    assert_eq!(
        table["IT"]["transits"],
        lookup("IT".parse().expect("shipped code"), "transits").expect("shipped leaf")
    );
    assert_eq!(
        table["EN"]["domification"],
        lookup("EN".parse().expect("shipped code"), "domification").expect("shipped leaf")
    );
    // Nested blocks merge leaf by leaf.
    let nested = load_settings_mapping(Some(&json!({"IT": {"celestial_points": {"Sun": "SOL"}}})))
        .expect("nested overrides merge");
    assert_eq!(
        nested["language_settings"]["IT"]["celestial_points"]["Sun"],
        "SOL"
    );
    assert_eq!(
        nested["language_settings"]["IT"]["celestial_points"]["Moon"],
        lookup("IT".parse().expect("shipped code"), "celestial_points.Moon").expect("shipped leaf")
    );
}

#[test]
fn scalar_and_mapping_replace_each_other() {
    // Pin probe: `{"celestial_points": "X"}` replaces the whole block, and
    // `{"domification": {"sub": "x"}}` replaces the string with a mapping.
    let scalar = load_settings_mapping(Some(&json!({"IT": {"celestial_points": "X"}})))
        .expect("scalar replaces block");
    assert_eq!(scalar["language_settings"]["IT"]["celestial_points"], "X");
    let mapped = load_settings_mapping(Some(&json!({"IT": {"domification": {"sub": "x"}}})))
        .expect("mapping replaces string");
    assert_eq!(
        mapped["language_settings"]["IT"]["domification"],
        json!({"sub": "x"})
    );
}

#[test]
fn loader_keeps_unknown_keys_and_new_languages() {
    // The loader validates nothing (unlike the drawer model): extra keys
    // and whole new languages pass through.
    let out = load_settings_mapping(Some(&json!({
        "IT": {"no_such_key": "Q"},
        "XX": {"a": "b"},
    })))
    .expect("extras pass through");
    assert_eq!(out["language_settings"]["IT"]["no_such_key"], "Q");
    assert_eq!(out["language_settings"]["XX"], json!({"a": "b"}));
}

#[test]
fn wrapper_wins_and_siblings_beside_it_drop() {
    // The pin rebinds `overrides` to the wrapper, so keys beside
    // `"language_settings"` never merge.
    let out = load_settings_mapping(Some(&json!({
        "language_settings": {"IT": {"domification": "W"}},
        "IT": {"transits": "STALE"},
        "XX": {"a": "b"},
    })))
    .expect("wrapper unwraps");
    assert_eq!(out["language_settings"]["IT"]["domification"], "W");
    assert_eq!(out["language_settings"]["IT"]["transits"], "Transiti per");
    assert!(out["language_settings"].get("XX").is_none());
}

#[test]
fn results_and_sources_stay_independent() {
    // Mutating a result never affects later calls (pin `deepcopy`), and the
    // caller's document is never mutated by the merge.
    let mut first = load_settings_mapping(None).expect("None resolves");
    first["language_settings"]["IT"]["domification"] = json!("MUT");
    let second = load_settings_mapping(None).expect("None resolves again");
    assert_eq!(
        second["language_settings"]["IT"]["domification"],
        "Domificazione"
    );
    let source = json!({"IT": {"celestial_points": {"Sun": "SOL"}}});
    let snapshot = source.clone();
    load_settings_mapping(Some(&source)).expect("merge reads source");
    assert_eq!(source, snapshot);
}

#[test]
fn non_object_inputs_fail_instead_of_crashing() {
    // The pin indexes `.items()`/`.get()` on the mapping, so a non-mapping
    // raises there; Rust reports `InvalidConfiguration` (the failure, not
    // the Python exception text, is the contract).
    for bad in [json!(["IT"]), json!("IT"), json!(5), json!(null)] {
        assert!(
            load_settings_mapping(Some(&bad)).is_err(),
            "{bad} must fail"
        );
        assert!(
            load_language_settings(Some(&bad)).is_err(),
            "{bad} must fail"
        );
    }
    assert!(
        load_settings_mapping(Some(&json!({"language_settings": null}))).is_err(),
        "null wrapper must fail"
    );
    assert!(
        load_settings_mapping(Some(&json!({"language_settings": ["IT"]}))).is_err(),
        "array wrapper must fail"
    );
}

#[test]
fn language_settings_layer_matches_mapping_inner() {
    let overrides = json!({"IT": {"domification": "XXX"}});
    let layer = load_language_settings(Some(&overrides)).expect("layer merges");
    let mapping = load_settings_mapping(Some(&overrides)).expect("mapping merges");
    assert_eq!(&mapping["language_settings"], &layer);
    let bare_layer = load_language_settings(None).expect("None layer");
    assert_eq!(count_leaves(&bare_layer["EN"]), KNOWN_LEAF_KEYS.len());
}
