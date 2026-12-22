//! Existing analysis and subject-save argv admission, without parser redesign.
//!
//! Recipe overlays and scalar admission remain with the recipe owner. Save
//! execution delegates to the existing staged command after positional admission.

use super::save_command;
use crate::{
    AnalysisFlags, EXIT_USAGE, GlobalFlags, Outcome, Path, SubjectSaveFlags, aspects_help,
    dominants_help, moon_help, relationship_score_help, subject_help, version_line,
};

/// Consume one analysis argv token; mirrors the internal `parsing::take_flag` helper including the
/// `--flag value` / `--flag=value` shapes and the bare `--envelope` rule.
pub(crate) fn take_analysis_flag(
    command: &str,
    args: &[String],
    index: &mut usize,
    flags: &mut AnalysisFlags,
) -> Result<bool, Outcome> {
    let token = args[*index].clone();
    let (flag, inline_value) = match token.split_once('=') {
        Some((flag, value)) if flag.starts_with("--") => (flag.to_owned(), Some(value.to_owned())),
        _ => (token.clone(), None),
    };
    if flag == "--envelope" {
        if inline_value.is_some() {
            return Err(Outcome::fail(
                "--envelope takes no value; pass it bare with -f json.",
                EXIT_USAGE,
            ));
        }
        flags.envelope = true;
        return Ok(true);
    }
    if !crate::parsing::declares_option(command, &flag) {
        if flag.starts_with("--") || (flag.starts_with('-') && flag.len() > 1) {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `kerykeion {command} --help`."),
                EXIT_USAGE,
            ));
        }
        return Err(Outcome::fail(
            &format!("unexpected argument {flag}; see `kerykeion {command} --help`."),
            EXIT_USAGE,
        ));
    }
    // Store-true analysis flags (the pinned `Bool` options without a
    // `--no-` face on these commands).
    if matches!(
        flag.as_str(),
        "--declinations"
            | "--accidental-dignities"
            | "--score-breakdown"
            | "--all-aspects"
            | "--using-default-location"
    ) {
        if inline_value.is_some() {
            return Err(Outcome::fail(
                &format!("{flag} takes no value; pass it bare."),
                EXIT_USAGE,
            ));
        }
        match flag.as_str() {
            "--declinations" => flags.declinations = true,
            "--accidental-dignities" => flags.accidental_dignities = true,
            "--score-breakdown" => flags.score_breakdown = true,
            "--all-aspects" => flags.all_aspects = true,
            _ => flags.using_default_location = true,
        }
        return Ok(true);
    }
    let slot: &mut Option<String> = match flag.as_str() {
        "-s" | "--subject" => &mut flags.profile,
        "-S" | "--subject2" => &mut flags.subject2,
        "--axis-orb-limit" => &mut flags.axis_orb_limit,
        "--score-version" => &mut flags.score_version,
        "--orb" => &mut flags.orb,
        "--method" => &mut flags.method,
        "--distribution-method" => &mut flags.distribution_method,
        "--custom-weights" => &mut flags.custom_weights,
        "--location-precision" => &mut flags.location_precision,
        "-f" | "--format" => &mut flags.format,
        "-o" | "--output" => &mut flags.output,
        "-h" | "--help" => {
            return Err(Outcome::ok(
                match command {
                    "aspects" => aspects_help(),
                    "dominants" => dominants_help(),
                    "moon" => moon_help(),
                    _ => relationship_score_help(),
                },
                String::new(),
            ));
        }
        "-V" | "--version" => return Err(Outcome::ok(version_line(), String::new())),
        _ => {
            // Repeatable CSV options (`--planets`, `--aspects`): every
            // occurrence appends, like the pinned `Strs` options.
            let value = match inline_value {
                Some(value) => value,
                None => {
                    *index += 1;
                    if *index >= args.len() {
                        return Err(Outcome::fail(
                            &format!("{flag} needs a value; see `kerykeion {command} --help`."),
                            EXIT_USAGE,
                        ));
                    }
                    args[*index].clone()
                }
            };
            match flag.as_str() {
                "--planets" => flags.planets.push(value),
                _ => flags.aspects.push(value),
            }
            return Ok(true);
        }
    };
    let value = match inline_value {
        Some(value) => value,
        None => {
            *index += 1;
            if *index >= args.len() {
                return Err(Outcome::fail(
                    &format!("{flag} needs a value; see `kerykeion {command} --help`."),
                    EXIT_USAGE,
                ));
            }
            args[*index].clone()
        }
    };
    *slot = Some(value);
    Ok(true)
}

/// Consume one `subject save` token.
///
/// `--online`/`--offline`/`--no-online` are bare switches,
/// `--with`/`--without`/`--set` repeat, everything else takes a value
/// (`--flag value` or `--flag=value`); the first positional is the profile
/// name. Unknown `--*` flags and extra positionals are usage errors naming
/// the subcommand help, like argparse rejecting an undeclared option with
/// exit 2. `save` takes no `-f`/`-o`/`--envelope`: the path goes to stdout
/// and the human line to stderr, like the pin.
fn take_subject_save_flag(
    args: &[String],
    index: &mut usize,
    flags: &mut SubjectSaveFlags,
) -> Result<bool, Outcome> {
    let token = args[*index].clone();
    if token == "--online" {
        flags.online = true;
        return Ok(true);
    }
    if token == "--offline" || token == "--no-online" {
        flags.offline = true;
        return Ok(true);
    }
    let (flag, inline_value) = match token.split_once('=') {
        Some((flag, value)) if flag.starts_with("--") => (flag.to_owned(), Some(value.to_owned())),
        _ => (token.clone(), None),
    };
    if flag == "-h" || flag == "--help" {
        return Err(Outcome::ok(subject_help("save"), String::new()));
    }
    if flag == "-V" || flag == "--version" {
        return Err(Outcome::ok(version_line(), String::new()));
    }
    if flag == "--with" || flag == "--without" || flag == "--set" {
        let value = match inline_value {
            Some(value) => value,
            None => {
                *index += 1;
                if *index >= args.len() {
                    return Err(Outcome::fail(
                        &format!("{flag} needs a value; see `kerykeion subject save --help`."),
                        EXIT_USAGE,
                    ));
                }
                args[*index].clone()
            }
        };
        match flag.as_str() {
            "--with" => flags.with_flags.push(value),
            "--without" => flags.without_flags.push(value),
            _ => flags.set_flags.push(value),
        }
        return Ok(true);
    }
    let slot: &mut Option<String> = match flag.as_str() {
        "--name" => &mut flags.name,
        "--date" => &mut flags.date,
        "--time" => &mut flags.time,
        "--seconds" => &mut flags.seconds,
        "--iso-utc" | "--iso_utc" => &mut flags.iso_utc,
        "--lat" => &mut flags.lat,
        "--lng" => &mut flags.lng,
        "--tz" => &mut flags.tz,
        "--city" => &mut flags.city,
        "--nation" => &mut flags.nation,
        "--altitude" => &mut flags.altitude,
        "--zodiac" => &mut flags.zodiac,
        "--sidereal-mode" => &mut flags.sidereal_mode,
        "--houses" => &mut flags.houses,
        "--perspective" => &mut flags.perspective,
        "--points" => &mut flags.points,
        "--fixed-stars" => &mut flags.fixed_stars,
        _ if flag.starts_with("--") => {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `kerykeion subject save --help`."),
                EXIT_USAGE,
            ));
        }
        _ if flag.starts_with('-') && flag.len() > 1 => {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `kerykeion subject save --help`."),
                EXIT_USAGE,
            ));
        }
        _ => {
            if flags.store_name.is_some() {
                return Err(Outcome::fail(
                    &format!("unexpected argument {flag}; see `kerykeion subject save --help`."),
                    EXIT_USAGE,
                ));
            }
            flags.store_name = Some(flag);
            return Ok(true);
        }
    };
    let value = match inline_value {
        Some(value) => value,
        None => {
            *index += 1;
            if *index >= args.len() {
                return Err(Outcome::fail(
                    &format!("{flag} needs a value; see `kerykeion subject save --help`."),
                    EXIT_USAGE,
                ));
            }
            args[*index].clone()
        }
    };
    *slot = Some(value);
    Ok(true)
}

/// Run `subject save NAME` from already-split argv (everything after `save`).
pub(crate) fn run_subject_save(
    args: &[String],
    store: &Path,
    app_dir: Option<&Path>,
    globals: GlobalFlags,
) -> Outcome {
    let mut flags = SubjectSaveFlags::default();
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--" {
            flags.store_name = args.get(index + 1).cloned();
            break;
        }
        match take_subject_save_flag(args, &mut index, &mut flags) {
            Ok(_) => {}
            Err(early) => return early,
        }
        index += 1;
    }
    let Some(_) = flags.store_name.as_ref() else {
        return Outcome::fail(
            "subject save needs a NAME; see `kerykeion subject save --help`.",
            EXIT_USAGE,
        );
    };
    // Positional admission is syntax; the shared owner performs suffix, flag,
    // recipe, metadata, path, atomic-save and output operations in Source order.
    save_command::run(flags, store, app_dir, globals)
}
