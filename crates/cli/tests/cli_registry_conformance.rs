//! Registry conformance: the Rust command tree matches the pin.
//!
//! The reference (`validation/references/reference-cli-registry/cases.json`, dumped by
//! `tools/reference/dump_cli_registry_reference.py` from `git show <pin>` blobs via
//! AST parsing, no import or backend) encodes the `build_parser` mount
//! order, every leaf path, every one-line summary and every group help
//! string. This suite asserts the [`kerykeion_cli::call::cli`] registry reproduces all
//! of them with zero allowances: a renamed command, a reworded docstring or
//! a reordered mount is a port defect, not a cosmetic difference.

mod support;

use kerykeion_cli::call::cli::{CliCommand, CliRoute, CommandGroup, route_segments};
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Deserialize)]
struct Reference {
    groups: Vec<ReferenceGroup>,
    commands: Vec<ReferenceCommand>,
}

#[derive(Deserialize)]
struct ReferenceGroup {
    name: String,
    help: String,
}

#[derive(Deserialize, Debug)]
struct ReferenceCommand {
    path: Vec<String>,
    summary: String,
}

/// Preserve the original mount order around the three new sky commands.
fn load_reference() -> Reference {
    let text = include_str!("../../../validation/references/reference-cli-registry/cases.json");
    let baseline = serde_json::from_str(text).expect("reference-cli-registry/cases.json parses");
    serde_json::from_value(support::longitude_api_extension::commands(baseline))
        .expect("extended registry parses")
}

#[test]
fn registry_matches_pin_in_mount_order() {
    let reference = load_reference();
    assert_eq!(
        CliCommand::ALL.len(),
        reference.commands.len(),
        "registry size drift vs pin"
    );
    for (command, expected) in CliCommand::ALL.iter().zip(reference.commands.iter()) {
        let mut expected_path = match command.group() {
            Some(group) => vec![group.name().to_owned()],
            None => Vec::new(),
        };
        expected_path.push(command.leaf_name().to_owned());
        assert_eq!(expected_path, expected.path, "path drift for {command:?}");
        assert_eq!(
            command.summary(),
            expected.summary,
            "summary drift for {command:?}"
        );
    }
}

#[test]
fn group_help_matches_pin() {
    let reference = load_reference();
    assert_eq!(CommandGroup::ALL.len(), reference.groups.len());
    for (group, expected) in CommandGroup::ALL.iter().zip(reference.groups.iter()) {
        assert_eq!(group.name(), expected.name);
        assert_eq!(group.help(), expected.help);
    }
}

#[test]
fn router_resolves_every_reference_path() {
    let reference = load_reference();
    let mut routed = HashSet::new();
    for expected in &reference.commands {
        let segments: Vec<&str> = expected.path.iter().map(String::as_str).collect();
        let route = route_segments(&segments).expect("reference path routes");
        let CliRoute::Command(command) = route else {
            panic!("reference path {expected:?} did not route to a command");
        };
        assert_eq!(command.summary(), expected.summary);
        assert!(routed.insert(command), "duplicate route for {command:?}");
    }
    assert_eq!(routed.len(), reference.commands.len());
}
