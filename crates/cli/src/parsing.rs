//! Internal cli parsing implementation.

use super::{
    AstrologicalPoint, BirthData, BirthFlags, EXIT_USAGE, KerykeionError, MergedPlace, Outcome,
    RenderFlags, Subject, VALID_FORMATS, ZodiacType, choose, env, fail_with, merge_place_inputs,
    natal_help, now_help, push_fallback_line, push_warning_line, resolve_fixed_stars,
    resolve_house_system, resolve_perspective, resolve_points, resolve_sidereal_mode,
};

/// Parse `HH:MM` or `HH:MM:SS` with the `subject_resolver.parse_time`
/// grammar and ranges.
pub(super) fn parse_time(value: &str) -> Result<(u32, u32, u32), String> {
    crate::call::cli_validation::parse_time(value).map_err(|error| match error {
        kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(message) => message,
        other => other.to_string(),
    })
}

/// Parse a decimal CLI number with the factory's error shape on failure.
///
/// Rust deliberately rejects the exotic Python `float()` spellings the CLI
/// never emits (hex, underscores, infinities-as-words): they fail here with
/// the same verbatim error arm, so error behavior is exact.
pub(super) fn parse_number(value: &str, flag: &str) -> Result<f64, KerykeionError> {
    let parsed: f64 = value.parse().map_err(|_| {
        KerykeionError::InvalidConfiguration(format!(
            "subject flag {flag:?} expects a number, got {value:?}"
        ))
    })?;
    if parsed.is_finite() {
        Ok(parsed)
    } else {
        Err(KerykeionError::InvalidConfiguration(format!(
            "subject flag {flag:?} expects a finite number, got {value:?}"
        )))
    }
}

/// Resolve the payload format, mirroring `rendering.resolve_format`:
///
/// `-f` → the `-o` suffix → `$KERYKEION_CLI_FORMAT` → text on a TTY, JSON
/// when piped. An explicit value outside `VALID_FORMATS` is invalid input
/// (exit 4), like the pinned `ValueError`.
pub(super) fn resolve_format(
    explicit: Option<&str>,
    output: Option<&str>,
    env_format: Option<&str>,
    stdout_is_tty: bool,
) -> Result<&'static str, KerykeionError> {
    if let Some(format) = explicit.filter(|value| !value.is_empty()) {
        return known_format(format).ok_or_else(|| {
            KerykeionError::InvalidConfiguration(format!(
                "unknown format {}; choose from {}",
                crate::help::py_repr(format),
                VALID_FORMATS.join(", "),
            ))
        });
    }
    let inferred = output
        .and_then(|path| std::path::Path::new(path).extension())
        .and_then(|suffix| suffix.to_str())
        .map(str::to_lowercase);
    let suffix = match inferred.as_deref() {
        Some("txt") => Some("text"),
        Some("text" | "json" | "xml" | "svg") => inferred.as_deref().and_then(known_format),
        _ => None,
    };
    Ok(suffix
        .or_else(|| env_format.and_then(known_format))
        .unwrap_or(if stdout_is_tty { "text" } else { "json" }))
}

fn known_format(value: &str) -> Option<&'static str> {
    VALID_FORMATS
        .iter()
        .copied()
        .find(|format| *format == value)
}

/// Read named options from the generated parser declarations. Transit and
/// return have always exposed only the `--tz` spelling for relocation.
pub(crate) fn declares_option(leaf: &str, flag: &str) -> bool {
    use crate::call::cli_signatures::{RENDER_FLAGS, command_signature};

    let Some(command) = crate::CliCommand::ALL
        .into_iter()
        .find(|command| command.leaf_name() == leaf)
    else {
        return false;
    };
    if flag == "--tz-str"
        && matches!(
            command,
            crate::CliCommand::Transit | crate::CliCommand::ReturnChart
        )
    {
        return false;
    }
    let signature = command_signature(command);
    let matches_option = |option: crate::call::cli_options::CliOption| {
        option
            .names()
            .iter()
            .any(|names| names.split('/').any(|name| name == flag))
    };
    signature
        .params
        .iter()
        .any(|parameter| matches_option(parameter.option))
        || (signature.takes_render_flags
            && RENDER_FLAGS
                .iter()
                .any(|render| matches_option(render.option)))
        || signature
            .local_flags
            .iter()
            .any(|option| option.names.contains(&flag))
        || (signature.takes_envelope && flag == "--envelope")
}

/// Format the subject warnings the way `warnings.emit_warnings` spells them:
///
/// `[code] point message` for ephemeris warnings, `house fallback
/// (strategy) → used: message` for polar fallbacks, each prefixed with
/// `kerykeion: warning: ` on its own stderr line. Duplicates collapse like
/// the pinned `_dedup` (separate sets per family, cleared between the two
/// loops): both families by code/point/message. Polar models have no code or
/// point_name fields, so their effective key is `(None, None, message)`, including
/// hand-built equal-message fallbacks with different strategies.
pub(super) fn warning_lines(subject: &Subject) -> Vec<String> {
    let mut lines = Vec::new();
    let mut seen: Vec<(String, String, String)> = Vec::new();
    for warning in &subject.ephemeris_warnings {
        push_warning_line(&mut lines, &mut seen, warning);
    }
    seen.clear();
    for fallback in &subject.polar_house_fallbacks {
        push_fallback_line(&mut lines, &mut seen, fallback);
    }
    lines
}

/// Consume one render-knob token for a subject/chart command.
///
/// Returns `None` when the token is not a render knob (the caller keeps
/// parsing); otherwise whether the token was consumed. Bare switches take no
/// value (`--flag=value` is a usage error, like argparse rejecting a value
/// for `store_true`); paired `--x` / `--no-x` faces write one destination
/// with last-wins, like argparse; valued options take `--flag value` or
/// `--flag=value`, and a missing value names the command help (exit 2).
#[allow(clippy::too_many_lines)]
pub(super) fn take_render_flag(
    help_for: &str,
    args: &[String],
    index: &mut usize,
    flags: &mut RenderFlags,
) -> Option<Result<bool, Outcome>> {
    let token = args[*index].clone();
    let (flag, inline_value) = match token.split_once('=') {
        Some((flag, value)) if flag.starts_with("--") => (flag.to_owned(), Some(value.to_owned())),
        _ => (token.clone(), None),
    };
    // Bare switches (the pinned `store_true` faces).
    if matches!(
        flag.as_str(),
        "--no-aspects"
            | "--external-view"
            | "--transparent-background"
            | "--cusp-position-comparison"
            | "--show-ephemeris-notes"
    ) {
        if inline_value.is_some() {
            return Some(Err(Outcome::fail(
                &format!("{flag} takes no value; pass it bare."),
                EXIT_USAGE,
            )));
        }
        match flag.as_str() {
            "--no-aspects" => flags.no_aspects = true,
            "--external-view" => flags.external_view = true,
            "--transparent-background" => flags.transparent_background = true,
            "--show-ephemeris-notes" => flags.show_ephemeris_notes = true,
            _ => flags.cusp_position_comparison = true,
        }
        return Some(Ok(true));
    }
    // Paired boolean faces (a knob the library defaults to True is declared
    // in the paired form, otherwise the negative would be unreachable).
    let paired: Option<(&mut Option<bool>, bool)> = match flag.as_str() {
        "--auto-size" => Some((&mut flags.auto_size, true)),
        "--no-auto-size" => Some((&mut flags.auto_size, false)),
        "--degree-indicators" => Some((&mut flags.degree_indicators, true)),
        "--no-degree-indicators" => Some((&mut flags.degree_indicators, false)),
        "--aspect-icons" => Some((&mut flags.aspect_icons, true)),
        "--no-aspect-icons" => Some((&mut flags.aspect_icons, false)),
        "--zodiac-ring" => Some((&mut flags.zodiac_ring, true)),
        "--no-zodiac-ring" => Some((&mut flags.zodiac_ring, false)),
        "--diurnality" => Some((&mut flags.diurnality, true)),
        "--no-diurnality" => Some((&mut flags.diurnality, false)),
        "--house-position-comparison" => Some((&mut flags.house_position_comparison, true)),
        "--no-house-position-comparison" => Some((&mut flags.house_position_comparison, false)),
        _ => None,
    };
    if let Some((slot, value)) = paired {
        if inline_value.is_some() {
            return Some(Err(Outcome::fail(
                &format!("{flag} takes no value; pass it bare."),
                EXIT_USAGE,
            )));
        }
        *slot = Some(value);
        return Some(Ok(true));
    }
    let slot: &mut Option<String> = match flag.as_str() {
        "--max-aspects" => &mut flags.max_aspects,
        "--theme" => &mut flags.theme,
        "--chart-language" => &mut flags.chart_language,
        "--style" => &mut flags.style,
        "--custom-title" => &mut flags.custom_title,
        "--padding" => &mut flags.padding,
        "--aspect-grid-type" => &mut flags.aspect_grid_type,
        "--svg-variant" => &mut flags.svg_variant,
        "--chart-settings" => &mut flags.chart_settings,
        _ => return None,
    };
    let value = match inline_value {
        Some(value) => value,
        None => {
            *index += 1;
            if *index >= args.len() {
                return Some(Err(Outcome::fail(
                    &format!("{flag} needs a value; see `kerykeion {help_for} --help`."),
                    EXIT_USAGE,
                )));
            }
            args[*index].clone()
        }
    };
    let mut prepared_max_aspects = None;
    let value = if flag == "--max-aspects" {
        match crate::invocation_services::parse_integer(&value) {
            Ok(number) => {
                prepared_max_aspects = Some(number.presentation_limit());
                match number {
                    crate::invocation_services::CommandInteger::Signed(number) => {
                        number.to_string()
                    }
                    _ => value,
                }
            }
            Err(error) if crate::invocation_services::invalid_integer(&error) => {
                return Some(Err(Outcome {
                    stdout: String::new(),
                    stderr: format!(
                        "kerykeion {help_for}: error: argument {flag}: invalid int value: {}\n",
                        super::py_repr(&value)
                    ),
                    code: EXIT_USAGE,
                }));
            }
            Err(error) => return Some(Err(fail_with(&error, false))),
        }
    } else if flag == "--padding" {
        match crate::call::cli_introspect::parse_integer_checked(&value) {
            Ok(number) => number.to_string(),
            Err(error) => {
                let detail = match error {
                    crate::call::cli_introspect::IntegerParseError::Syntax => format!(
                        "argument {flag}: invalid int value: {}",
                        super::py_repr(&value)
                    ),
                    crate::call::cli_introspect::IntegerParseError::Capacity => format!(
                        "argument {flag}: integer outside native i64 capacity: {}",
                        super::py_repr(&value)
                    ),
                };
                return Some(Err(Outcome {
                    stdout: String::new(),
                    stderr: format!("kerykeion {help_for}: error: {detail}\n"),
                    code: EXIT_USAGE,
                }));
            }
        }
    } else {
        value
    };
    *slot = Some(value);
    if flag == "--max-aspects" {
        flags.prepared_max_aspects = prepared_max_aspects;
    }
    Some(Ok(true))
}

/// Consume one `--flag value` / `--flag=value` / `-x value` token.
///
/// Returns `true` when the token was a consumed flag pair. Unknown `--*`
/// flags either name their pending slice (exit 4) or are usage errors
/// (exit 2); positional tokens are usage errors too. With `is_now`, the
/// moment flags are usage errors: `now` charts the current moment, like the
/// pinned command having no such parameters.
fn take_flag(
    args: &[String],
    index: &mut usize,
    flags: &mut BirthFlags,
    is_now: bool,
) -> Result<bool, Outcome> {
    let token = args[*index].clone();
    let help_for = if is_now { "now" } else { "natal" };
    // `-s` / `--subject`: the stored profile (`natal` only — the pinned
    // `now` takes no profile, so it stays a usage error there, like
    // argparse rejecting an unknown option).
    if token == "-s" || token == "--subject" || token.starts_with("--subject=") {
        if is_now {
            return Err(Outcome::fail(
                "unknown option -s; see `kerykeion now --help`.",
                EXIT_USAGE,
            ));
        }
        let value = match token.strip_prefix("--subject=") {
            Some(inline) => inline.to_owned(),
            None => {
                *index += 1;
                if *index >= args.len() {
                    return Err(Outcome::fail(
                        "`-s` needs a value; see `kerykeion natal --help`.",
                        EXIT_USAGE,
                    ));
                }
                args[*index].clone()
            }
        };
        flags.profile = Some(value);
        return Ok(true);
    }
    // The pinned `now` takes no moment flags at all: `--iso-utc` is not a
    // pending slice there but an undeclared option (exit 2), like argparse
    // rejecting it.
    if is_now
        && (token == "--iso-utc"
            || token == "--iso_utc"
            || token.starts_with("--iso-utc=")
            || token.starts_with("--iso_utc="))
    {
        let flag = token.split('=').next().unwrap_or(&token);
        return Err(Outcome::fail(
            &format!("unknown option {flag}; see `kerykeion now --help`."),
            EXIT_USAGE,
        ));
    }
    // Online place flags: `--city`/`--nation` take values (parsed as
    // slots below); `--online`/`--offline`/`--no-online` are bare
    // store-true switches upstream, so a value is a usage error, like
    // `--envelope`. `--online`/`--no-online` share the `online` tri-state
    // while `--offline` keeps its own switch, like the pinned
    // `SubjectFlags.online`/`offline` pair, so their mutual exclusion
    // stays detectable. Resolution runs through the injectable GeoNames
    // service at materialization time, with the Source session/defaults.
    if token == "--online" || token == "--no-online" {
        flags.online = Some(token == "--online");
        return Ok(true);
    }
    if token == "--offline" {
        flags.offline = true;
        return Ok(true);
    }
    if token.starts_with("--online=")
        || token.starts_with("--offline=")
        || token.starts_with("--no-online=")
    {
        let flag = token.split('=').next().unwrap_or(&token);
        return Err(Outcome::fail(
            &format!("{flag} takes no value; pass it bare."),
            EXIT_USAGE,
        ));
    }
    // `--with` / `--without` / `--set` are repeatable (`--flag value` or
    // `--flag=value`), like the pinned `Strs` options and `subject save`.
    if token == "--with"
        || token == "--without"
        || token == "--set"
        || token.starts_with("--with=")
        || token.starts_with("--without=")
        || token.starts_with("--set=")
    {
        let help_for = if is_now { "now" } else { "natal" };
        let (flag, inline_value) = match token.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => {
                (flag.to_owned(), Some(value.to_owned()))
            }
            _ => (token.clone(), None),
        };
        let value = match inline_value {
            Some(value) => value,
            None => {
                *index += 1;
                if *index >= args.len() {
                    return Err(Outcome::fail(
                        &format!("{flag} needs a value; see `kerykeion {help_for} --help`."),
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
    // Report/chart knobs (the pinned `with_render_flags` set, on both
    // commands); anything else falls through to the per-command slots.
    if let Some(consumed) = take_render_flag(help_for, args, index, &mut flags.render) {
        return consumed;
    }
    let (flag, inline_value) = match token.split_once('=') {
        Some((flag, value)) if flag.starts_with("--") => (flag.to_owned(), Some(value.to_owned())),
        _ => (token.clone(), None),
    };
    // `--envelope` is a store-true command flag (`takes_envelope` in the
    // command tables). `--envelope=<value>` is a usage error.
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
    // Options taking a value.
    if is_now && matches!(flag.as_str(), "--date" | "--time" | "--seconds") {
        return Err(Outcome::fail(
            &format!(
                "{flag} takes no value on `now`: it charts the current moment. Use `kerykeion natal` for a birth moment."
            ),
            EXIT_USAGE,
        ));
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
        "--zodiac" => &mut flags.zodiac,
        "--sidereal-mode" => &mut flags.sidereal_mode,
        "--houses" => &mut flags.houses,
        "--perspective" => &mut flags.perspective,
        "--altitude" => &mut flags.altitude,
        "--points" => &mut flags.points,
        "--fixed-stars" => &mut flags.fixed_stars,
        "-f" | "--format" => &mut flags.format,
        "-o" | "--output" => &mut flags.output,
        "-h" | "--help" => {
            return Err(Outcome::ok(
                if is_now { now_help() } else { natal_help() },
                String::new(),
            ));
        }
        "-V" | "--version" => return Err(Outcome::ok(version_line(), String::new())),
        _ if flag.starts_with("--") => {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `kerykeion {help_for} --help`."),
                EXIT_USAGE,
            ));
        }
        _ if flag.starts_with('-') && flag.len() > 1 => {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `kerykeion {help_for} --help`."),
                EXIT_USAGE,
            ));
        }
        _ => {
            return Err(Outcome::fail(
                &format!("unexpected argument {flag}; see `kerykeion {help_for} --help`."),
                EXIT_USAGE,
            ));
        }
    };
    let value = match inline_value {
        Some(value) => value,
        None => {
            *index += 1;
            if *index >= args.len() {
                return Err(Outcome::fail(
                    &format!("{flag} needs a value; see `kerykeion {help_for} --help`."),
                    EXIT_USAGE,
                ));
            }
            args[*index].clone()
        }
    };
    *slot = Some(value);
    Ok(true)
}

/// Render only the approved CLI distribution version, followed by one newline.
/// This matches the pinned argparse version action without selecting a backend,
/// opening ephemeris data or calculating. Diagnostic identities remain in status.
pub(super) fn version_line() -> String {
    format!("{}\n", env!("CARGO_PKG_VERSION"))
}

/// Apply the frame flags onto `data`, mirroring the inline arm of
/// `subject_resolver.merge_inputs`. The stored-profile path assembles its own
/// inputs.
///
/// `--zodiac` goes through the shared `_choose` table (`Tropical` |
/// `Sidereal`, case-insensitive); `--sidereal-mode`, `--perspective` and
/// `--houses` through the core validators with their verbatim pinned error
/// texts; `--points` / `--fixed-stars` through the preset-or-list
/// resolvers, with each point name validated to its exact source spelling
/// (the factory would otherwise drop it from the chart). Every failure is
/// invalid input (exit 4) via [`exit_code_for`](crate::help::exit_code_for).
pub(super) fn apply_frame(flags: &BirthFlags, data: &mut BirthData) -> Result<(), KerykeionError> {
    if let Some(zodiac) = choose(flags.zodiac.as_deref(), &["Tropical", "Sidereal"], "zodiac")? {
        data.zodiac_type = match zodiac.as_str() {
            "Tropical" => ZodiacType::Tropical,
            _ => ZodiacType::Sidereal,
        };
    }
    data.sidereal_mode = resolve_sidereal_mode(flags.sidereal_mode.as_deref())?;
    if let Some(system) = resolve_house_system(flags.houses.as_deref())? {
        data.houses_system = system;
    }
    if let Some(perspective) = resolve_perspective(flags.perspective.as_deref())? {
        data.perspective_type = perspective;
    }
    if let Some(raw) = flags.altitude.as_deref() {
        data.altitude = Some(parse_number(raw, "--altitude")?);
    }
    if let Some(names) = resolve_points(flags.points.as_deref())? {
        let mut points = Vec::with_capacity(names.len());
        for name in &names {
            points.push(AstrologicalPoint::parse(name)?);
        }
        data.active_points = Some(points);
    }
    data.active_fixed_stars = resolve_fixed_stars(flags.fixed_stars.as_deref())?;
    Ok(())
}

/// Split argv into flags for `natal` (`is_now = false`) or `now`.
pub(super) fn collect_flags(
    command: &str,
    args: &[String],
    is_now: bool,
) -> Result<BirthFlags, Outcome> {
    let _ = command;
    let mut flags = BirthFlags::default();
    let mut index = 0;
    while index < args.len() {
        match take_flag(args, &mut index, &mut flags, is_now) {
            Ok(_) => {}
            Err(early) => return Err(early),
        }
        index += 1;
    }
    Ok(flags)
}

/// Resolve the `natal`/`now` place from already-merged flags.
///
/// Numbers parse with the existing `--lat`/`--lng` texts, then the
/// source's place merge runs ([`merge_place_inputs`]: all-or-nothing
/// coordinates, online/​offline exclusivity, city/coordinates and
/// city/offline refusals — all verbatim, exit 4). Complete coordinates
/// skip GeoNames; incomplete coordinates retain the Source inferred-online
/// result. The actual birth/ISO/current owner resolves that request and owns
/// its location defaults, session construction and checked errors.
pub(super) fn resolve_subject_place(
    _command: &str,
    flags: &BirthFlags,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    traceback: bool,
) -> Result<(MergedPlace, &'static str), Outcome> {
    let lat = match &flags.lat {
        Some(raw) => match parse_number(raw, "--lat") {
            Ok(value) => Some(value),
            Err(error) => return Err(fail_with(&error, traceback)),
        },
        None => None,
    };
    let lng = match &flags.lng {
        Some(raw) => match parse_number(raw, "--lng") {
            Ok(value) => Some(value),
            Err(error) => return Err(fail_with(&error, traceback)),
        },
        None => None,
    };
    let merged = match merge_place_inputs(
        flags.city.clone(),
        flags.nation.clone(),
        lat,
        lng,
        flags.tz.clone(),
        flags.online,
        flags.offline,
    ) {
        Ok(merged) => merged,
        Err(error) => return Err(fail_with(&error, traceback)),
    };
    let format = match resolve_format(
        flags.format.as_deref(),
        flags.output.as_deref(),
        env_format,
        stdout_is_tty,
    ) {
        Ok(format) => format,
        Err(error) => return Err(fail_with(&error, traceback)),
    };
    Ok((merged, format))
}

/// Ensure exactly one trailing newline, like `rendering.write_output`.
pub(super) fn ensure_trailing_newline(mut body: String) -> String {
    if !body.ends_with('\n') {
        body.push('\n');
    }
    body
}
