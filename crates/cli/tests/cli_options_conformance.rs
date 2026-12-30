//! Option-catalog conformance: the Rust flag table matches the pin.
//!
//! The reference (`validation/references/reference-cli-options/cases.json`, dumped by
//! `tools/reference/dump_cli_options_reference.py` from `git show <pin>` via AST
//! parsing, no import or backend) encodes every `options.py` alias in file
//! order with its normalized base kind, exact flag spellings, verbatim help
//! text and help-section group. This suite asserts the
//! [`kerykeion_cli::call::cli_options`] catalog reproduces all of them with zero
//! allowances: a respelled flag, a reworded help or a regrouped section is a
//! port defect, not a cosmetic difference. The parser-behavior rules
//! (`BooleanOptionalAction` pairing, `append` repeatability, `METAVAR`
//! derivation) are pinned against the reference spellings and kinds, not
//! against the implementation's own accessors, so a wrong rule fails here.

mod support;
use support::discepolo_api_extension;

use kerykeion_cli::call::cli_options::{CliOption, CliOptionKind};
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Deserialize)]
struct Reference {
    options: Vec<ReferenceOption>,
}

#[derive(Deserialize, Debug)]
struct ReferenceOption {
    alias: String,
    kind: String,
    names: Vec<String>,
    help: String,
    group: Option<String>,
}

/// Apply both v7 extensions without changing the historical flag catalog.
fn load_reference() -> Reference {
    let text = include_str!("../../../validation/references/reference-cli-options/cases.json");
    let baseline: serde_json::Value =
        serde_json::from_str(text).expect("reference-cli-options/cases.json parses");
    let scored = discepolo_api_extension::options(baseline);
    serde_json::from_value(support::longitude_api_extension::options(scored))
        .expect("extended option catalog parses")
}

fn expected_kind(kind: &str) -> CliOptionKind {
    match kind {
        "str" => CliOptionKind::String,
        "int" => CliOptionKind::Integer,
        "float" => CliOptionKind::Float,
        "bool" => CliOptionKind::Boolean,
        "list[str]" => CliOptionKind::StringList,
        other => panic!("unknown reference kind {other}"),
    }
}

/// The pinned `parser.py` metavar rule: longest spelling, dashes stripped,
/// `-` mapped to `_`, uppercased; boolean switches take no value.
fn expected_metavar(names: &[String], kind: &str) -> Option<String> {
    if kind == "bool" {
        return None;
    }
    names.iter().max_by_key(|name| name.len()).map(|name| {
        name.trim_start_matches('-')
            .replace('-', "_")
            .to_uppercase()
    })
}

#[test]
fn catalog_matches_pin_in_file_order() {
    let reference = load_reference();
    assert_eq!(
        CliOption::ALL.len(),
        reference.options.len(),
        "option catalog size drift vs pin"
    );
    let mut seen_aliases = HashSet::new();
    for (option, expected) in CliOption::ALL.iter().zip(reference.options.iter()) {
        assert_eq!(option.alias(), expected.alias, "alias drift in file order");
        assert!(
            seen_aliases.insert(option.alias()),
            "duplicate alias {}",
            option.alias()
        );
        let expected_names: Vec<&str> = expected.names.iter().map(String::as_str).collect();
        assert_eq!(
            option.names(),
            expected_names,
            "spellings drift for {}",
            option.alias()
        );
        assert_eq!(
            option.help(),
            expected.help,
            "help drift for {}",
            option.alias()
        );
        assert_eq!(
            option.group().map(str::to_owned),
            expected.group,
            "group drift for {}",
            option.alias()
        );
        assert_eq!(
            option.kind(),
            expected_kind(&expected.kind),
            "kind drift for {}",
            option.alias()
        );
    }
}

#[test]
fn parser_behavior_rules_match_pin() {
    let reference = load_reference();
    let mut paired = 0;
    let mut repeatable = 0;
    for (option, expected) in CliOption::ALL.iter().zip(reference.options.iter()) {
        let expected_paired = expected.names[0].contains('/');
        assert_eq!(
            option.is_paired_bool(),
            expected_paired,
            "pairing drift for {}",
            option.alias()
        );
        paired += usize::from(expected_paired);
        let expected_repeatable = expected.kind == "list[str]";
        assert_eq!(
            option.is_repeatable(),
            expected_repeatable,
            "repeatability drift for {}",
            option.alias()
        );
        repeatable += usize::from(expected_repeatable);
        assert_eq!(
            option.takes_value(),
            expected.kind != "bool",
            "takes_value drift for {}",
            option.alias()
        );
        assert_eq!(
            option.metavar(),
            expected_metavar(&expected.names, &expected.kind),
            "metavar drift for {}",
            option.alias()
        );
    }
    // The pin carries both paired `--x/--no-x` switches and repeatable
    // `append` flags; a degenerate catalog with neither would still pass the
    // per-entry arms above, so pin their presence.
    assert!(paired > 0, "no paired switch pinned");
    assert!(repeatable > 0, "no repeatable flag pinned");
}

#[test]
fn shared_spellings_are_scoped_per_command() {
    // Spellings such as `--orb`, `--zodiac` or `--method` repeat across
    // aliases with command-specific meanings (midpoint vs declination vs
    // star orbs); the catalog keeps one entry per alias, so the table is
    // larger than the distinct-spelling set. This pins that scoping instead
    // of asserting a global uniqueness the source never had.
    let distinct: HashSet<&str> = CliOption::ALL
        .iter()
        .flat_map(|option| option.names())
        .copied()
        .collect();
    let total: usize = CliOption::ALL
        .iter()
        .map(|option| option.names().len())
        .sum();
    assert!(distinct.len() < total, "expected scoped spelling reuse");
}
