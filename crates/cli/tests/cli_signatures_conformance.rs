//! Signature conformance: each command takes the pinned flags.
//!
//! The reference (`validation/references/reference-cli-signatures/cases.json`, dumped by
//! `tools/reference/dump_cli_signatures_reference.py` from `git show <pin>` via AST
//! parsing, no import or backend) encodes every leaf command's parameters in
//! signature order — the shared `options.py` alias plus default for `Opt`
//! flags, the verbatim help for `Arg` positionals and the status-only inline
//! flag — alongside the `@with_render_flags` marker, the `fmt`-implies-
//! `--envelope` rule and the shared `_RENDER_FLAGS` expansion. This suite
//! asserts [`kerykeion_cli::call::cli_signatures`] reproduces all of them with zero
//! allowances: a dropped flag, a reordered parameter or a changed default is
//! a port defect, not a cosmetic difference. Command paths are resolved
//! through [`kerykeion_cli::call::cli::route_segments`], so this suite also pins that
//! the signature table and the static registry agree on all 49 original leaves and three longitude searches.

mod support;
use support::discepolo_api_extension;

use kerykeion_cli::call::cli::{CliCommand, route_segments};
use kerykeion_cli::call::cli_options::CliOption;
use kerykeion_cli::call::cli_signatures::{CliParamDefault, RENDER_FLAGS, command_signature};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
struct Reference {
    commands: Vec<ReferenceCommand>,
    render_flags: Vec<ReferenceRenderFlag>,
}

#[derive(Deserialize, Debug)]
struct ReferenceCommand {
    path: Vec<String>,
    func: String,
    params: Vec<ReferenceParam>,
    render_flags: bool,
    has_fmt: bool,
    has_envelope: bool,
}

#[derive(Deserialize, Debug)]
struct ReferenceParam {
    dest: String,
    entry: String,
    alias: Option<String>,
    names: Option<Vec<String>>,
    help: Option<String>,
    default: ReferenceDefault,
}

#[derive(Deserialize, Debug, PartialEq)]
struct ReferenceDefault {
    #[serde(rename = "type")]
    kind: String,
    value: Option<serde_json::Value>,
}

#[derive(Deserialize, Debug)]
struct ReferenceRenderFlag {
    dest: String,
    alias: String,
    param: Option<String>,
}

/// Check historical signatures and the separately declared native extensions.
fn load_reference() -> Reference {
    let text = include_str!("../../../validation/references/reference-cli-signatures/cases.json");
    let baseline: serde_json::Value =
        serde_json::from_str(text).expect("reference-cli-signatures/cases.json parses");
    let scored = discepolo_api_extension::signatures(baseline);
    serde_json::from_value(support::longitude_api_extension::commands(scored))
        .expect("extended command signatures parse")
}

fn expected_default(default: &ReferenceDefault) -> CliParamDefault {
    match default.kind.as_str() {
        "none" => CliParamDefault::None,
        "int" => CliParamDefault::Int(
            default
                .value
                .as_ref()
                .and_then(serde_json::Value::as_i64)
                .expect("int default"),
        ),
        "bool" => CliParamDefault::Bool(
            default
                .value
                .as_ref()
                .and_then(serde_json::Value::as_bool)
                .expect("bool default"),
        ),
        "required" => CliParamDefault::Required,
        other => panic!("unknown reference default {other}"),
    }
}

fn option_by_alias(alias: &str) -> CliOption {
    CliOption::ALL
        .iter()
        .find(|option| option.alias() == alias)
        .copied()
        .unwrap_or_else(|| panic!("signature alias {alias} is not a CliOption"))
}

fn command_of(path: &[String]) -> CliCommand {
    match route_segments(path.iter().map(String::as_str)) {
        Ok(kerykeion_cli::call::cli::CliRoute::Command(command)) => command,
        other => panic!("reference path {path:?} does not route to a command: {other:?}"),
    }
}

#[test]
fn signatures_match_pin_in_mount_order() {
    let reference = load_reference();
    assert_eq!(
        reference.commands.len(),
        49 + 3,
        "reference command count drift"
    );
    assert_eq!(
        CliCommand::ALL.len(),
        reference.commands.len(),
        "registry command count drift"
    );
    let mut seen = HashSet::new();
    for expected in &reference.commands {
        let command = command_of(&expected.path);
        assert!(seen.insert(command), "duplicate reference path {command:?}");
        let signature = command_signature(command);
        assert_eq!(signature.command, command, "signature identity drift");

        let expected_shared: Vec<&ReferenceParam> = expected
            .params
            .iter()
            .filter(|p| p.entry == "shared")
            .collect();
        assert_eq!(
            signature.params.len(),
            expected_shared.len(),
            "shared-param count drift for {}",
            expected.func,
        );
        for (param, want) in signature.params.iter().zip(expected_shared.iter()) {
            assert_eq!(param.dest, want.dest, "dest drift for {}", expected.func);
            assert_eq!(
                param.option,
                option_by_alias(want.alias.as_ref().expect("shared alias")),
                "alias drift for {}.{}",
                expected.func,
                want.dest,
            );
            assert_eq!(
                param.default,
                expected_default(&want.default),
                "default drift for {}.{}",
                expected.func,
                want.dest,
            );
        }

        let expected_positionals: Vec<&ReferenceParam> = expected
            .params
            .iter()
            .filter(|p| p.entry == "positional")
            .collect();
        assert_eq!(
            signature.positionals.len(),
            expected_positionals.len(),
            "positional count drift for {}",
            expected.func,
        );
        for (param, want) in signature
            .positionals
            .iter()
            .zip(expected_positionals.iter())
        {
            assert_eq!(
                param.dest, want.dest,
                "positional dest drift for {}",
                expected.func
            );
            assert_eq!(
                param.help,
                want.help.as_ref().expect("positional help"),
                "positional help drift for {}.{}",
                expected.func,
                want.dest,
            );
            let want_required = want.default.kind == "required";
            assert_eq!(
                param.required, want_required,
                "positional required drift for {}.{}",
                expected.func, want.dest,
            );
        }

        let expected_locals: Vec<&ReferenceParam> = expected
            .params
            .iter()
            .filter(|p| p.entry == "local_flag")
            .collect();
        assert_eq!(
            signature.local_flags.len(),
            expected_locals.len(),
            "local-flag count drift for {}",
            expected.func,
        );
        for (param, want) in signature.local_flags.iter().zip(expected_locals.iter()) {
            assert_eq!(
                param.dest, want.dest,
                "local-flag dest drift for {}",
                expected.func
            );
            let want_names: Vec<&str> = want
                .names
                .as_ref()
                .expect("local names")
                .iter()
                .map(String::as_str)
                .collect();
            assert_eq!(
                param.names, want_names,
                "local-flag names drift for {}",
                expected.func
            );
            assert_eq!(
                param.help,
                want.help.as_ref().expect("local help"),
                "local-flag help drift for {}",
                expected.func,
            );
            assert_eq!(
                param.default,
                want.default
                    .value
                    .as_ref()
                    .and_then(serde_json::Value::as_bool)
                    .expect("local default"),
                "local-flag default drift for {}",
                expected.func,
            );
        }

        assert_eq!(
            signature.takes_render_flags, expected.render_flags,
            "render-flags marker drift for {}",
            expected.func,
        );
        assert_eq!(
            signature.takes_envelope, expected.has_envelope,
            "envelope marker drift for {}",
            expected.func,
        );
        // The reference `has_fmt` / `has_envelope` pair pins the parser rule
        // `if "fmt" in hints`: envelope holds exactly on the `fmt` commands.
        let has_fmt = expected.params.iter().any(|p| p.dest == "fmt");
        assert_eq!(
            has_fmt, expected.has_fmt,
            "fmt marker drift for {}",
            expected.func
        );
        assert_eq!(
            expected.has_envelope, expected.has_fmt,
            "envelope-without-fmt for {}",
            expected.func,
        );
    }
    // Every registry leaf has a reference entry (routing proved it above).
    assert_eq!(
        seen.len(),
        CliCommand::ALL.len(),
        "signature table misses registry leaves"
    );
}

#[test]
fn implicit_expansions_match_pin() {
    let reference = load_reference();
    assert_eq!(
        RENDER_FLAGS.len(),
        reference.render_flags.len(),
        "render-flag expansion size drift"
    );
    for (flag, want) in RENDER_FLAGS.iter().zip(reference.render_flags.iter()) {
        assert_eq!(flag.dest, want.dest, "render dest drift");
        assert_eq!(
            flag.option,
            option_by_alias(&want.alias),
            "render alias drift"
        );
        assert_eq!(
            flag.library_param.map(str::to_owned),
            want.param,
            "render library-param drift for {}",
            want.dest,
        );
    }

    // The 20 aliases no signature spells directly are exactly the implicit
    // set: the 19 render expansion plus `--envelope`, which the parser adds
    // for `fmt` commands without touching the function signature.
    let direct: HashSet<&str> = CliCommand::ALL
        .iter()
        .flat_map(|c| {
            command_signature(*c)
                .params
                .iter()
                .map(|p| p.option.alias())
        })
        .collect();
    let implicit: Vec<&str> = CliOption::ALL
        .iter()
        .map(|o| o.alias())
        .filter(|a| !direct.contains(*a))
        .collect();
    let mut implicit_sorted: Vec<&str> = implicit;
    implicit_sorted.sort_unstable();
    let mut want: Vec<String> = reference
        .render_flags
        .iter()
        .map(|f| f.alias.clone())
        .collect();
    want.push("EnvelopeFlag".to_owned());
    want.sort();
    assert_eq!(implicit_sorted, want, "implicit alias set drift");

    // The render expansion spells live in the option catalog, so a dropped
    // render flag fails here even before handler wiring exists.
    let catalog: HashMap<&str, CliOption> =
        CliOption::ALL.iter().map(|o| (o.alias(), *o)).collect();
    for flag in RENDER_FLAGS {
        assert_eq!(
            catalog[flag.option.alias()],
            flag.option,
            "render alias not cataloged"
        );
    }
}

#[test]
fn notable_defaults_are_pinned() {
    // `return` searches from January 1st unless told otherwise; everything
    // else shared defaults to not-given.
    let signature = command_signature(CliCommand::ReturnChart);
    for dest in ["month", "day"] {
        let param = signature
            .params
            .iter()
            .find(|p| p.dest == dest)
            .expect("return dest");
        assert_eq!(
            param.default,
            CliParamDefault::Int(1),
            "return {dest} default drift"
        );
    }
    for param in signature
        .params
        .iter()
        .filter(|p| !["month", "day"].contains(&p.dest))
    {
        assert_eq!(
            param.default,
            CliParamDefault::None,
            "unexpected non-None default on return.{}",
            param.dest
        );
    }
    // The only required positionals in the pin.
    for (command, dest) in [
        (CliCommand::SubjectSave, "store_name"),
        (CliCommand::SubjectShow, "profile_spec"),
        (CliCommand::SubjectPath, "profile_spec"),
        (CliCommand::SubjectVerify, "profile_spec"),
    ] {
        let positionals = command_signature(command).positionals;
        assert_eq!(
            positionals.len(),
            1,
            "positional count drift for {command:?}"
        );
        assert_eq!(positionals[0].dest, dest);
        assert!(
            positionals[0].required,
            "{command:?} positional must stay required"
        );
    }
    // The only inline flag in the pin.
    let status = command_signature(CliCommand::Status);
    assert_eq!(
        status.local_flags.len(),
        1,
        "status must carry exactly --check"
    );
    assert_eq!(status.local_flags[0].dest, "check");
    assert_eq!(status.local_flags[0].names, &["--check"]);
    assert!(
        !status.local_flags[0].default,
        "status --check stays opt-in"
    );
    let check_commands: Vec<CliCommand> = CliCommand::ALL
        .iter()
        .copied()
        .filter(|c| !command_signature(*c).local_flags.is_empty())
        .collect();
    assert_eq!(
        check_commands,
        [CliCommand::Status],
        "local flags must stay status-only"
    );
}
