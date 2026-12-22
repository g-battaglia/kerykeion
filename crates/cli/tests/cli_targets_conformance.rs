//! Call-target conformance: the Rust dispatch table matches the pin.
//!
//! The reference (`validation/references/reference-cli-targets/cases.json`, dumped by
//! `tools/reference/dump_cli_call_targets_reference.py` from `git show <pin>` by
//! exec-ing the real pinned `registry.py` against an AST-mirrored stub
//! `kerykeion` module, no backend) encodes the `kerykeion.__all__` owner
//! order and categories, the complete dispatch surface (stripped `__init__`
//! and member signatures, data attributes), a 56-case `resolve_target`
//! battery covering every dispatch arm, and the full 40-entry
//! `list_targets` table. This suite asserts the
//! [`kerykeion_cli::call::cli_targets`] module reproduces all of them with zero
//! allowances: a renamed owner, a reclassified member, a shifted signature
//! or a reworded error text is a port defect, not a cosmetic difference.

mod support;
use support::discepolo_api_extension;

use kerykeion_cli::call::cli_targets::{
    MemberKind, OwnerCategory, PUBLIC_NAMES, ParamKind, data_members_of, function_params_of,
    init_params_of, list_targets, members_of, owner_category, owner_is_callable, owner_is_model,
    owner_is_type, public_sorted_of, resolve_target,
};
use kerykeion_core::foundation::error::KerykeionError;
use serde::Deserialize;

#[derive(Deserialize)]
struct Reference {
    public_names: Vec<ReferenceOwner>,
    surface: Vec<ReferenceSurface>,
    resolve: Vec<ReferenceResolve>,
    list_targets: Vec<ReferenceListTarget>,
}

#[derive(Deserialize)]
struct ReferenceOwner {
    name: String,
    is_type: bool,
    is_callable: bool,
    category: String,
    #[serde(default)]
    is_model: bool,
}

#[derive(Deserialize, Debug)]
struct ReferenceParam {
    name: String,
    required: bool,
    kind: String,
}

#[derive(Deserialize, Debug)]
struct ReferenceMember {
    name: String,
    kind: String,
    params: Vec<ReferenceParam>,
}

#[derive(Deserialize)]
struct ReferenceSurface {
    name: String,
    category: String,
    init: Vec<ReferenceParam>,
    members: Vec<ReferenceMember>,
    data_members: Option<Vec<String>>,
    params: Option<Vec<ReferenceParam>>,
}

#[derive(Deserialize)]
struct ReferenceResolve {
    spec: String,
    ok: bool,
    owner: Option<String>,
    member: Option<String>,
    kind: Option<String>,
    needs_instance: Option<bool>,
    init_params: Option<Vec<ReferenceParam>>,
    method_params: Option<Vec<ReferenceParam>>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct ReferenceListTarget {
    owner: String,
    kind: String,
    members: Vec<ReferenceListMember>,
}

#[derive(Deserialize)]
struct ReferenceListMember {
    name: String,
    kind: String,
}

fn load_reference() -> Reference {
    let text = include_str!("../../../validation/references/reference-cli-targets/cases.json");
    let baseline: serde_json::Value =
        serde_json::from_str(text).expect("reference-cli-targets/cases.json parses");
    serde_json::from_value(discepolo_api_extension::targets(baseline))
        .expect("declared V2 API extension parses")
}

fn expected_category(name: &str) -> OwnerCategory {
    match name {
        "factory" => OwnerCategory::Factory,
        "model" => OwnerCategory::Model,
        "function" => OwnerCategory::Function,
        "other" => OwnerCategory::Other,
        other => panic!("unknown category {other:?}"),
    }
}

fn expected_member_kind(name: &str) -> MemberKind {
    match name {
        "static" => MemberKind::Static,
        "classmethod" => MemberKind::Classmethod,
        "instance" => MemberKind::Instance,
        "function" => MemberKind::Function,
        other => panic!("unknown member kind {other:?}"),
    }
}

fn expected_param_kind(name: &str) -> ParamKind {
    match name {
        "POSITIONAL_ONLY" | "posonly" => ParamKind::PositionalOnly,
        "POSITIONAL_OR_KEYWORD" | "pos" => ParamKind::PositionalOrKeyword,
        "VAR_POSITIONAL" | "vararg" => ParamKind::VarPositional,
        "KEYWORD_ONLY" | "kwonly" => ParamKind::KeywordOnly,
        "VAR_KEYWORD" | "kwarg" => ParamKind::VarKeyword,
        other => panic!("unknown param kind {other:?}"),
    }
}

fn check_params(
    actual: &[kerykeion_cli::call::cli_targets::TargetParam],
    expected: &[ReferenceParam],
    ctx: &str,
) {
    assert_eq!(actual.len(), expected.len(), "param count drift for {ctx}");
    for (param, want) in actual.iter().zip(expected.iter()) {
        assert_eq!(param.name, want.name, "param name drift for {ctx}");
        assert_eq!(
            param.required, want.required,
            "required drift for {ctx}.{}",
            want.name
        );
        assert_eq!(
            param.kind,
            expected_param_kind(&want.kind),
            "kind drift for {ctx}.{}",
            want.name
        );
    }
}

fn invalid_text(err: KerykeionError) -> String {
    let KerykeionError::InvalidConfiguration(text) = err else {
        panic!("expected InvalidConfiguration, got {err:?}");
    };
    text
}

#[test]
fn public_names_match_pin_in_order() {
    let reference = load_reference();
    assert_eq!(
        PUBLIC_NAMES.len(),
        reference.public_names.len(),
        "owner count drift vs pin"
    );
    for (actual, expected) in PUBLIC_NAMES.iter().zip(reference.public_names.iter()) {
        assert_eq!(*actual, expected.name, "owner order drift vs pin");
        assert_eq!(
            owner_category(actual),
            Some(expected_category(&expected.category)),
            "category drift for {actual}"
        );
        assert_eq!(
            owner_is_type(actual),
            expected.is_type,
            "is-type drift for {actual}"
        );
        assert_eq!(
            owner_is_callable(actual),
            expected.is_callable,
            "is-callable drift for {actual}"
        );
        assert_eq!(
            owner_is_model(actual),
            expected.is_model,
            "is-model drift for {actual}"
        );
    }
    // Off-list names resolve to no category.
    assert_eq!(owner_category("Nope"), None);
    assert_eq!(owner_category("KerykeionException"), None);
    assert_eq!(owner_category("DominantStrategy"), None);
}

#[test]
fn surface_tables_match_pin() {
    let reference = load_reference();
    assert_eq!(
        reference.surface.len(),
        reference.public_names.len(),
        "surface covers public_names"
    );
    for owner in &reference.surface {
        check_params(
            init_params_of(&owner.name),
            &owner.init,
            &format!("{}.__init__", owner.name),
        );
        let actual_members = members_of(&owner.name);
        assert_eq!(
            actual_members.len(),
            owner.members.len(),
            "member count drift for {}",
            owner.name
        );
        for (actual, expected) in actual_members.iter().zip(owner.members.iter()) {
            assert_eq!(
                actual.name, expected.name,
                "member order drift for {}",
                owner.name
            );
            assert_eq!(
                actual.kind,
                expected_member_kind(&expected.kind),
                "member kind drift for {}.{}",
                owner.name,
                expected.name
            );
            check_params(
                actual.params,
                &expected.params,
                &format!("{}.{}", owner.name, expected.name),
            );
        }
        // The missing-member message source: merged code-point-sorted names.
        let mut merged: Vec<String> = owner
            .members
            .iter()
            .map(|m| m.name.clone())
            .chain(owner.data_members.clone().unwrap_or_default())
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();
        merged.sort();
        let actual_sorted = public_sorted_of(&owner.name);
        assert_eq!(
            actual_sorted,
            merged.iter().map(String::as_str).collect::<Vec<_>>(),
            "public-sorted drift for {}",
            owner.name
        );
        if owner.category == "factory" {
            let want_data = owner.data_members.clone().unwrap_or_default();
            assert_eq!(
                data_members_of(&owner.name),
                want_data.iter().map(String::as_str).collect::<Vec<_>>(),
                "data-member drift for {}",
                owner.name
            );
        }
        if let Some(want) = &owner.params {
            check_params(
                function_params_of(&owner.name),
                want,
                &format!("{}(...)", owner.name),
            );
        }
    }
}

#[test]
fn resolve_battery_matches_pin() {
    let reference = load_reference();
    assert_eq!(reference.resolve.len(), 56, "resolve battery size drift");
    for case in &reference.resolve {
        let outcome = resolve_target(&case.spec);
        if case.ok {
            let target =
                outcome.unwrap_or_else(|err| panic!("{:?} should resolve: {err:?}", case.spec));
            assert_eq!(target.spec, case.spec, "spec echo drift");
            assert_eq!(
                target.owner,
                case.owner.as_deref().expect("ok case has owner")
            );
            assert_eq!(
                target.member,
                case.member.as_deref(),
                "member drift for {:?}",
                case.spec
            );
            assert_eq!(
                target.kind,
                expected_member_kind(case.kind.as_deref().expect("ok case has kind")),
                "kind drift for {:?}",
                case.spec
            );
            assert_eq!(
                target.needs_instance,
                case.needs_instance.expect("ok case has needs_instance"),
                "needs-instance drift for {:?}",
                case.spec
            );
            check_params(
                target.init_params,
                case.init_params
                    .as_deref()
                    .expect("ok case has init_params"),
                &format!("{:?}.__init__", case.spec),
            );
            check_params(
                target.method_params,
                case.method_params
                    .as_deref()
                    .expect("ok case has method_params"),
                &case.spec,
            );
        } else {
            let err = match outcome {
                Ok(target) => panic!("{:?} should fail, resolved to {target:?}", case.spec),
                Err(err) => err,
            };
            assert_eq!(
                invalid_text(err),
                case.error.as_deref().expect("fail case has error"),
                "verbatim text drift for {:?}",
                case.spec
            );
        }
    }
}

#[test]
fn list_targets_matches_pin() {
    let reference = load_reference();
    let actual = list_targets();
    assert_eq!(
        actual.len(),
        reference.list_targets.len(),
        "list_targets size drift"
    );
    assert_eq!(
        actual.len(),
        43,
        "41 pinned targets plus the two explicit versioned factories"
    );
    for (entry, expected) in actual.iter().zip(reference.list_targets.iter()) {
        assert_eq!(entry.owner, expected.owner, "list owner drift");
        assert_eq!(
            entry.is_class,
            expected.kind == "class",
            "is-class drift for {}",
            expected.owner
        );
        assert_eq!(
            entry.members.len(),
            expected.members.len(),
            "member count drift for {}",
            expected.owner
        );
        for (member, want) in entry.members.iter().zip(expected.members.iter()) {
            assert_eq!(
                member.name, want.name,
                "member order drift for {}",
                expected.owner
            );
            assert_eq!(
                member.kind,
                expected_member_kind(&want.kind),
                "member kind drift for {}.{}",
                expected.owner,
                want.name
            );
        }
    }
}
