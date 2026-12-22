//! Signature-annotation conformance: live `call` annotations match the pin.
//!
//! The reference (`validation/references/reference-cli-call-annotations/cases.json`,
//! dumped by `tools/reference/dump_cli_call_annotations_reference.py` from
//! `git show <pin>` by evaluating every dispatchable parameter's annotation
//! in a controlled namespace and running the real pinned `introspect.py`
//! over it, no backend) records, for each of the 596 registry parameters,
//! the neutral annotation shape, the pinned introspect answers
//! (`ann_name` / `class` / `csv_scalar` / `is_subject`), the `--explain`
//! default column and the `in_explain` skip flag. This suite asserts the
//! generated [`kerykeion_cli::call::cli_annotations`] tables reproduce all of them
//! with zero allowances: a remapped annotation, a shifted default or a
//! dropped parameter is a port defect, not a cosmetic difference.
//!
//! Stub-qualified model members in the structural capture are restored to
//! their immutable declaration modules for public command output. The pin's
//! `_UNSET = object()` sentinel defaults carry a per-process address, represented
//! here as the normalized `<object object at 0x0>` placeholder. Container spellings
//! (`list` vs `List`, `tuple` vs `Tuple`) are byte-exact through
//! `verbatim_annotation`, not an adaptation.

mod support;
use support::discepolo_api_extension;

use kerykeion_cli::call::cli_annotations::{function_specs, init_specs, method_specs};
use kerykeion_cli::call::cli_introspect::{
    CliAnnotation, LiteralChoice, ParamDefault, ParamSpec, classify, explain, is_csv_scalar,
    is_subject,
};
use kerykeion_cli::call::cli_targets::{ParamKind, function_params_of, init_params_of, members_of};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Reference {
    entries: Vec<ReferenceEntry>,
}

#[derive(Deserialize, Debug)]
struct ReferenceEntry {
    owner: String,
    member: Option<String>,
    section: String,
    param: String,
    kind: String,
    in_explain: bool,
    required: bool,
    ann_name: String,
    class: String,
    csv_scalar: bool,
    is_subject: bool,
    neutral: serde_json::Value,
    default_repr: String,
    default_deterministic: bool,
}

fn load_reference() -> Reference {
    let text = std::fs::read_to_string(
        "../../validation/references/reference-cli-call-annotations/cases.json",
    )
    .expect("reference cases.json must exist");
    let baseline: serde_json::Value = serde_json::from_str(&text).expect("reference must parse");
    serde_json::from_value(discepolo_api_extension::annotations(baseline))
        .expect("declared V2 API extension parses")
}

fn expected_kind(kind: &str) -> ParamKind {
    match kind {
        "pos" => ParamKind::PositionalOrKeyword,
        "posonly" => ParamKind::PositionalOnly,
        "kwonly" => ParamKind::KeywordOnly,
        "vararg" => ParamKind::VarPositional,
        "kwarg" => ParamKind::VarKeyword,
        other => panic!("unknown reference param kind {other}"),
    }
}

fn expected_choice(choice: &serde_json::Value) -> LiteralChoice {
    let pair = choice.as_array().expect("literal choice must be a pair");
    match pair[0].as_str().expect("choice tag must be a string") {
        "str" => LiteralChoice::Str(
            pair[1]
                .as_str()
                .expect("str choice must be a string")
                .to_owned(),
        ),
        "bool" => LiteralChoice::Bool(pair[1].as_bool().expect("bool choice")),
        "int" => LiteralChoice::Int(pair[1].as_i64().expect("int choice")),
        "float" => LiteralChoice::Float(pair[1].as_f64().expect("float choice")),
        "null" => LiteralChoice::Null,
        other => panic!("unknown literal choice tag {other}"),
    }
}

fn expected_annotation(neutral: &serde_json::Value) -> CliAnnotation {
    match neutral["kind"].as_str().expect("neutral kind") {
        "empty" => CliAnnotation::Empty,
        "any" => CliAnnotation::Any,
        "bool" => CliAnnotation::Bool,
        "int" => CliAnnotation::Int,
        "float" => CliAnnotation::Float,
        "str" => CliAnnotation::Str,
        "datetime" => CliAnnotation::Datetime,
        "date" => CliAnnotation::Date,
        "literal" => CliAnnotation::Literal(
            neutral["choices"]
                .as_array()
                .expect("literal choices")
                .iter()
                .map(expected_choice)
                .collect(),
        ),
        "optional" => CliAnnotation::Optional(Box::new(expected_annotation(&neutral["inner"]))),
        "union" => CliAnnotation::Union(
            neutral["arms"]
                .as_array()
                .expect("union arms")
                .iter()
                .map(expected_annotation)
                .collect(),
        ),
        "nullable_union" => CliAnnotation::NullableUnion(
            neutral["arms"]
                .as_array()
                .expect("nullable-union arms")
                .iter()
                .map(expected_annotation)
                .collect(),
        ),
        "list" => CliAnnotation::List(Box::new(expected_annotation(&neutral["inner"]))),
        "set" => CliAnnotation::Set(Box::new(expected_annotation(&neutral["inner"]))),
        "frozenset" => CliAnnotation::FrozenSet(Box::new(expected_annotation(&neutral["inner"]))),
        "tuple" => CliAnnotation::Tuple {
            args: neutral["args"]
                .as_array()
                .expect("tuple args")
                .iter()
                .map(expected_annotation)
                .collect(),
            variadic: false,
        },
        "tuple_variadic" => CliAnnotation::Tuple {
            args: vec![],
            variadic: true,
        },
        "sequence" => CliAnnotation::Sequence(Box::new(expected_annotation(&neutral["inner"]))),
        "dict" => CliAnnotation::Dict,
        "dict_of" => CliAnnotation::DictOf(
            Box::new(expected_annotation(&neutral["key"])),
            Box::new(expected_annotation(&neutral["value"])),
        ),
        "mapping_of" => CliAnnotation::MappingOf(
            Box::new(expected_annotation(&neutral["key"])),
            Box::new(expected_annotation(&neutral["value"])),
        ),
        "model" => CliAnnotation::Model(neutral["name"].as_str().expect("model name").to_owned()),
        "subject" => CliAnnotation::Subject,
        "custom" => {
            CliAnnotation::Custom(neutral["name"].as_str().expect("custom name").to_owned())
        }
        other => panic!("unknown neutral kind {other}"),
    }
}

/// Restore the immutable declaration modules hidden by the stub reference.
/// Public CLI output qualifies model members inside unions and generic aliases.
fn bare_ann_name(ann_name: &str) -> String {
    let mut result = ann_name.to_owned();
    for (name, module) in [
        ("BreakdownItem", "kerykeion.dominants.base"),
        ("Category", "kerykeion.dominants.base"),
        ("DominantStrategy", "kerykeion.dominants.base"),
        (
            "KerykeionSettingsModel",
            "kerykeion.schemas.settings_models",
        ),
        ("MidpointModel", "kerykeion.midpoints.factory"),
        (
            "SolarArcSubjectModel",
            "kerykeion.secondary_progressions.solar_arc",
        ),
        (
            "_CelestialPointSetting",
            "kerykeion.settings.chart_defaults",
        ),
        ("_ChartAspectSetting", "kerykeion.settings.chart_defaults"),
    ] {
        result = result.replace(
            &format!("kerykeion.stub.{name}"),
            &format!("{module}.{name}"),
        );
    }
    result.replace("kerykeion.stub.", "kerykeion.schemas.models.")
}

fn specs_for(entry: &ReferenceEntry) -> Vec<ParamSpec> {
    match entry.section.as_str() {
        "init" => {
            init_specs(&entry.owner).unwrap_or_else(|| panic!("unknown init owner {}", entry.owner))
        }
        "method" => method_specs(
            &entry.owner,
            entry.member.as_deref().expect("method member"),
        )
        .unwrap_or_else(|| {
            panic!(
                "unknown method {}.{}",
                entry.owner,
                entry.member.as_deref().unwrap_or("?")
            )
        }),
        "function" => function_specs(&entry.owner)
            .unwrap_or_else(|| panic!("unknown function {}", entry.owner)),
        other => panic!("unknown section {other}"),
    }
}

#[test]
fn annotation_tables_cover_every_reference_entry() {
    let reference = load_reference();
    assert_eq!(reference.entries.len(), 599, "pinned entry count");

    // Group the reference by (owner, member, section) preserving order, then
    // pin each group against the generated table entry by entry.
    let mut groups: BTreeMap<(String, Option<String>, String), Vec<&ReferenceEntry>> =
        BTreeMap::new();
    for entry in &reference.entries {
        groups
            .entry((
                entry.owner.clone(),
                entry.member.clone(),
                entry.section.clone(),
            ))
            .or_default()
            .push(entry);
    }
    for ((owner, member, section), group) in &groups {
        let probe = ReferenceEntry {
            owner: owner.clone(),
            member: member.clone(),
            section: section.clone(),
            param: String::new(),
            kind: String::new(),
            in_explain: true,
            required: true,
            ann_name: String::new(),
            class: String::new(),
            csv_scalar: false,
            is_subject: false,
            neutral: serde_json::Value::Null,
            default_repr: String::new(),
            default_deterministic: true,
        };
        let specs = specs_for(&probe);
        assert_eq!(
            specs.len(),
            group.len(),
            "{owner}.{member:?} ({section}): spec count drift"
        );
        for (spec, entry) in specs.iter().zip(group.iter()) {
            let label = format!(
                "{}.{}.{}",
                entry.owner,
                entry.member.as_deref().unwrap_or("-"),
                entry.param
            );
            assert_eq!(spec.name, entry.param, "{label}: name drift");
            assert_eq!(spec.kind, expected_kind(&entry.kind), "{label}: kind drift");
            assert_eq!(
                spec.annotation,
                expected_annotation(&entry.neutral),
                "{label}: annotation drift"
            );
            // The neutral annotation drives coercion (canonical `List` /
            // `Tuple`); the live source spelling (`list` vs `List`,
            // `tuple` vs `Tuple`) rides in `verbatim_annotation` so
            // `explain` renders the pin's `_annotation_name` byte-exactly.
            assert_eq!(
                spec.verbatim_annotation.as_deref(),
                Some(bare_ann_name(&entry.ann_name).as_str()),
                "{label}: verbatim-spelling drift"
            );
            assert_eq!(
                classify(&spec.annotation).as_str(),
                entry.class,
                "{label}: classification drift"
            );
            assert_eq!(
                is_csv_scalar(&spec.annotation),
                entry.csv_scalar,
                "{label}: csv-scalar drift"
            );
            assert_eq!(
                is_subject(&spec.annotation),
                entry.is_subject,
                "{label}: subject drift"
            );
            let expected_default = if entry.required {
                assert_eq!(entry.default_repr, "<required>", "{label}: required repr");
                ParamDefault::Required
            } else if entry.default_deterministic {
                ParamDefault::Repr(entry.default_repr.clone())
            } else {
                ParamDefault::Unset
            };
            assert_eq!(spec.default, expected_default, "{label}: default drift");
            assert_eq!(
                spec.default.render(),
                entry.default_repr,
                "{label}: default-column drift"
            );
        }
    }
}

#[test]
fn signature_tables_join_registry_shape() {
    let reference = load_reference();
    // Every reference group must join a registry surface entry with the
    // same names in the same order; the generator asserts this at build
    // time, and this test pins it at the Rust API level.
    let mut groups: BTreeMap<(String, Option<String>, String), Vec<&ReferenceEntry>> =
        BTreeMap::new();
    for entry in &reference.entries {
        groups
            .entry((
                entry.owner.clone(),
                entry.member.clone(),
                entry.section.clone(),
            ))
            .or_default()
            .push(entry);
    }
    let mut factory_inits = 0_usize;
    let mut method_groups = 0_usize;
    let mut function_groups = 0_usize;
    for ((owner, member, section), group) in &groups {
        let names: Vec<&str> = group.iter().map(|entry| entry.param.as_str()).collect();
        match section.as_str() {
            "init" => {
                factory_inits += 1;
                let surface = init_params_of(owner);
                let surface_names: Vec<&str> = surface.iter().map(|param| param.name).collect();
                assert_eq!(names, surface_names, "{owner}: init join drift");
                let specs = init_specs(owner).expect("known init owner");
                for (spec, target) in specs.iter().zip(surface.iter()) {
                    assert_eq!(spec.name, target.name, "{owner}: init name drift");
                    assert_eq!(spec.kind, target.kind, "{owner}: init kind drift");
                    assert_eq!(
                        spec.default == ParamDefault::Required,
                        target.required,
                        "{owner}: init required drift"
                    );
                }
            }
            "method" => {
                method_groups += 1;
                let member_name = member.as_deref().expect("method member");
                let surface = members_of(owner)
                    .iter()
                    .find(|sig| sig.name == member_name)
                    .unwrap_or_else(|| panic!("unknown member {owner}.{member_name}"));
                let surface_names: Vec<&str> =
                    surface.params.iter().map(|param| param.name).collect();
                assert_eq!(
                    names, surface_names,
                    "{owner}.{member_name}: method join drift"
                );
                let specs = method_specs(owner, member_name).expect("known member");
                for (spec, target) in specs.iter().zip(surface.params.iter()) {
                    assert_eq!(spec.kind, target.kind, "{owner}.{member_name}: kind drift");
                    assert_eq!(
                        spec.default == ParamDefault::Required,
                        target.required,
                        "{owner}.{member_name}: required drift"
                    );
                }
            }
            "function" => {
                function_groups += 1;
                let surface = function_params_of(owner);
                let surface_names: Vec<&str> = surface.iter().map(|param| param.name).collect();
                assert_eq!(names, surface_names, "{owner}: function join drift");
            }
            other => panic!("unknown section {other}"),
        }
    }
    assert_eq!(factory_inits, 9, "factories with a non-empty __init__");
    assert_eq!(function_groups, 3, "bare dispatchable functions");
    assert!(method_groups > 80, "method groups, got {method_groups}");

    // Unknown owners/members stay `None`; models refuse dispatch.
    assert!(init_specs("NoSuchFactory").is_none());
    assert!(method_specs("ChartDrawer", "no_such_member").is_none());
    assert!(method_specs("NoSuchFactory", "generate_svg_string").is_none());
    assert!(function_specs("AstrologicalSubjectModel").is_none());
    assert!(function_specs("no_such_function").is_none());

    // The `_UNSET` sentinel shape: thirteen nondeterministic defaults across
    // the chart overrides and the return `nakshatra_ayanamsa` default.
    let nondet = reference
        .entries
        .iter()
        .filter(|entry| !entry.default_deterministic)
        .count();
    assert_eq!(nondet, 13, "nondeterministic _UNSET defaults");
    // `*args` / `**kwargs` entries are kept for coercion but skipped by
    // `--explain`: one strategy keyword capture and both variadic alias signatures.
    let skipped = reference
        .entries
        .iter()
        .filter(|entry| !entry.in_explain)
        .count();
    assert_eq!(skipped, 5, "vararg/kwarg entries");
}

#[test]
fn explain_over_live_tables_matches_reference() {
    let reference = load_reference();
    // Representative targets: the chart overrides with `_UNSET` defaults, a
    // member carrying a `**kwargs` entry, and the largest method table.
    let targets = [
        ("ChartDrawer", Some("generate_svg_string")),
        ("DominantsFactory", Some("from_birth_data")),
        ("AstrologicalSubjectFactory", Some("from_birth_data")),
        ("PlanetaryReturnFactory", None),
    ];
    for (owner, member) in targets {
        let (init_specs_live, method_specs_live);
        let (init_entries, method_entries): (Vec<&ReferenceEntry>, Vec<&ReferenceEntry>);
        if let Some(member) = member {
            init_specs_live = init_specs(owner).expect("known init owner");
            method_specs_live = method_specs(owner, member).expect("known member");
            init_entries = reference
                .entries
                .iter()
                .filter(|entry| {
                    entry.owner == owner && entry.member.is_none() && entry.section == "init"
                })
                .collect();
            method_entries = reference
                .entries
                .iter()
                .filter(|entry| {
                    entry.owner == owner
                        && entry.member.as_deref() == Some(member)
                        && entry.section == "method"
                })
                .collect();
        } else {
            init_specs_live = init_specs(owner).expect("known init owner");
            method_specs_live = vec![];
            init_entries = reference
                .entries
                .iter()
                .filter(|entry| {
                    entry.owner == owner && entry.member.is_none() && entry.section == "init"
                })
                .collect();
            method_entries = vec![];
        }
        let explained = explain(&init_specs_live, &method_specs_live);
        // The pin's `{**init, **method}` merge with method-wins dedup and
        // the vararg/kwarg skip, replayed over the reference rows.
        let mut merged: Vec<&&ReferenceEntry> = Vec::new();
        for entry in init_entries.iter().chain(method_entries.iter()) {
            if !entry.in_explain {
                continue;
            }
            if let Some(position) = merged
                .iter()
                .position(|existing| existing.param == entry.param)
            {
                merged[position] = entry;
            } else {
                merged.push(entry);
            }
        }
        let label = format!("{owner}.{member:?}");
        assert_eq!(explained.len(), merged.len(), "{label}: explain row count");
        for (row, entry) in explained.iter().zip(merged.iter()) {
            assert_eq!(row.name, entry.param, "{label}: explain name");
            assert_eq!(
                row.annotation,
                bare_ann_name(&entry.ann_name),
                "{label}: explain annotation"
            );
            assert_eq!(row.class.as_str(), entry.class, "{label}: explain class");
            assert_eq!(row.default, entry.default_repr, "{label}: explain default");
            let (key, _) = row.ordered_fields()[0];
            assert_eq!(key, "name", "{label}: explain key order");
        }
    }
}

#[test]
fn reference_provenance_pins_baseline() {
    let text = std::fs::read_to_string(
        "../../validation/references/reference-cli-call-annotations/provenance.json",
    )
    .expect("provenance must exist");
    let provenance: serde_json::Value = serde_json::from_str(&text).expect("provenance parses");
    assert_eq!(
        provenance["pin"].as_str().expect("pin"),
        "6ed3438f9ac9bb5b3bef1d3e1386923b3caef292",
        "source pin"
    );
    assert_eq!(
        provenance["entry_count"].as_u64().expect("entry count"),
        596,
        "entry count"
    );
}
