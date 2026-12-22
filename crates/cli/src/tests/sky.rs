//! Check admission and rendering for sky events, instant queries and ranges.

use super::*;

#[test]
fn bare_invocation_prints_root_help() {
    let outcome = run(&[], true);
    assert_eq!(outcome.code, EXIT_OK);
    assert!(outcome.stdout.contains("natal"));
    assert!(outcome.stderr.is_empty());
}

#[test]
fn sky_group_help_lists_all_leaves() {
    let outcome = run(&argv("sky"), true);
    assert_eq!(outcome.code, EXIT_OK);
    for leaf in [
        "sun-times",
        "hours",
        "voc",
        "eclipses",
        "lunations",
        "ingresses",
        "stations",
        "mundane",
        "phenomena",
        "occultations",
    ] {
        assert!(outcome.stdout.contains(leaf), "{leaf} listed");
    }
}

#[test]
fn sky_unknown_leaf_uses_source_choice_error() {
    let outcome = run(&argv("sky vocc"), true);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(
        outcome
            .stderr
            .contains("argument <command>: invalid choice: 'vocc'")
    );
    assert!(outcome.stderr.contains("voc"));
}

#[test]
fn sky_unknown_flag_and_positional_are_usage() {
    let outcome = run(&argv("sky lunations --bogus"), true);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(outcome.stderr.contains("unrecognized arguments: --bogus"));
    let outcome = run(&argv("sky lunations extra"), true);
    assert_eq!(outcome.code, EXIT_USAGE);
    assert!(outcome.stderr.contains("unrecognized arguments: extra"));
}

#[test]
fn sky_leaf_help_names_the_leaf() {
    for leaf in ["sun-times", "voc", "eclipses", "mundane", "occultations"] {
        let outcome = run(&argv(&format!("sky {leaf} --help")), true);
        assert_eq!(outcome.code, EXIT_OK, "{leaf} help");
        assert!(outcome.stdout.contains(&format!("kerykeion sky {leaf}")));
    }
}

#[test]
fn sky_moment_commands_need_a_place() {
    let outcome = run(&argv("sky sun-times --from 2024-06-01"), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("sun-times needs -s <profile> or --lat/--lng/--tz")
    );
    let outcome = run(&argv("sky sun-times --lat 41.9 --from 2024-06-01"), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("sun-times needs -s <profile> or --lat/--lng/--tz")
    );
}

#[test]
fn sky_moment_commands_need_a_moment() {
    let outcome = run(
        &argv("sky sun-times --lat 41.9 --lng 12.5 --tz Europe/Rome"),
        true,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("needs --from"));
}

#[test]
fn sky_voc_range_guards() {
    let outcome = run(&argv("sky voc --to 2024-06-10"), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("voc --to also needs --from"));
    let outcome = run(&argv("sky voc --from 2024-06-01"), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("voc at a moment needs --tz"));
}

#[test]
fn sky_eclipses_rejects_half_place() {
    let outcome = run(&argv("sky eclipses --lat 41.9"), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("eclipses needs both --lat and --lng")
    );
}

#[test]
fn sky_range_commands_need_bounds() {
    let outcome = run(&argv("sky lunations --from 2024-01-01"), true);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("lunations needs --from and --to"));
    let outcome = run(&argv("sky mundane --from x --to 2024-02-01"), true);
    assert_eq!(outcome.code, EXIT_KERYKEION);
    assert!(outcome.stderr.contains("Invalid ISO date/datetime"));
}

#[test]
fn sky_mundane_refuses_aspect_orbs_by_name() {
    let outcome = run(
        &argv("sky mundane --from 2024-01-01 --to 2024-01-03 --aspects trine:6"),
        true,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("mundane aspects takes aspect names without an orb")
    );
}
