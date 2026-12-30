//! Internal cli cmd info implementation.

use crate::{
    CliBackend, CommandGroup, EXIT_INVALID_INPUT, EXIT_USAGE, EmitOpts, GlobalFlags, InfoFlags,
    InfoJson, Outcome, Path, RenderRefusal, SkyFlags, close_matches, ensure_trailing_newline, env,
    envelope_refusal, fail_with, group_help, parse_number, render_info_json, resolve_format,
    resolve_store, run_sky_eclipses, run_sky_hours, run_sky_ingresses, run_sky_lunations,
    run_sky_mundane, run_sky_occultations, run_sky_phenomena, run_sky_stations, run_sky_sun_times,
    run_sky_voc, svg_refusal, version_line, xml_refusal,
};

mod metadata;
mod place_services;

/// The `--envelope` object over an `info` payload, mirroring
/// `warnings._wrap_envelope`.
///
/// Key order is pinned (`kerykeion`, `warnings`, `data`; provenance as
/// `generated_at`, `version`, `backend`). The common stage owner retains the
/// current primitive clock/version/backend sequence; this adapter keeps ordered
/// InfoJson values and the existing render_info_json serializer unchanged.
fn info_envelope(payload: &InfoJson) -> Result<InfoJson, crate::KerykeionError> {
    let parts = crate::emission::envelope_stages(
        || -> Result<InfoJson, crate::KerykeionError> {
            Ok(InfoJson::Object(
                crate::emission::checked_provenance(
                    crate::emission::utc_seconds,
                    || env!("CARGO_PKG_VERSION").to_owned(),
                    CliBackend::active_backend_label,
                )?
                .into_iter()
                .map(|(name, value)| (name.to_owned(), InfoJson::Str(value)))
                .collect(),
            ))
        },
        || Ok(InfoJson::Array(Vec::new())),
        || Ok(payload.clone()),
    )?;
    Ok(InfoJson::Object(
        parts
            .into_fields()
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
    ))
}

/// Consume one `info` token.
///
/// Only `literals` takes a positional (the alias, at most one); anything
/// else starting with `-` is a usage error naming the leaf help, like
/// argparse rejecting an undeclared option with exit 2.
/// `--envelope=<value>` is a usage error, like the sibling families.
fn take_info_flag(
    leaf: &str,
    args: &[String],
    index: &mut usize,
    flags: &mut InfoFlags,
    extras: &mut Vec<String>,
    profile: crate::PresentationProfile,
) -> Result<bool, Outcome> {
    let token = args[*index].clone();
    if token == "--envelope" {
        flags.envelope = true;
        return Ok(true);
    }
    let (mut flag, mut inline_value) = match token.split_once('=') {
        Some((flag, value)) if flag.starts_with("--") || flag == "-h" => {
            (flag.to_owned(), Some(value.to_owned()))
        }
        _ => (token.clone(), None),
    };
    if flag.starts_with("--") && flag.len() > 2 {
        if let Some(full) = ["--format", "--output", "--envelope", "--help"]
            .into_iter()
            .find(|full| full.starts_with(&flag))
        {
            flag = full.to_owned();
        }
    } else if token.len() > 2 && (token.starts_with("-f") || token.starts_with("-o")) {
        flag = token[..2].to_owned();
        inline_value = Some(
            token[2..]
                .strip_prefix('=')
                .unwrap_or(&token[2..])
                .to_owned(),
        );
    }
    if flag == "--envelope" {
        if inline_value.is_none() {
            flags.envelope = true;
            return Ok(true);
        }
        return Err(info_argument_error(
            leaf,
            &format!(
                "argument --envelope: ignored explicit argument {}",
                crate::help::py_repr(inline_value.as_deref().unwrap())
            ),
            profile,
        ));
    }
    let slot: &mut Option<String> = match flag.as_str() {
        "-f" | "--format" => &mut flags.format,
        "-o" | "--output" => &mut flags.output,
        "-h" | "--help" => {
            if let Some(value) = inline_value {
                return Err(info_argument_error(
                    leaf,
                    &format!(
                        "argument -h/--help: ignored explicit argument {}",
                        crate::help::py_repr(&value)
                    ),
                    profile,
                ));
            }
            return Err(Outcome::ok(
                crate::help::leaf_help(info_command(leaf), profile),
                String::new(),
            ));
        }
        _ if flag.starts_with('-') => {
            extras.push(token);
            return Ok(true);
        }
        _ => {
            if leaf != "literals" {
                extras.push(token);
                return Ok(true);
            }
            if flags.name.is_some() {
                extras.push(token);
                return Ok(true);
            }
            flags.name = Some(token);
            return Ok(true);
        }
    };
    let value = match inline_value {
        Some(value) => value,
        None => {
            *index += 1;
            if *index >= args.len() || crate::dispatch::root_optional(&args[*index], profile) {
                let label = if flag == "-f" || flag == "--format" {
                    "-f/--format"
                } else {
                    "-o/--output"
                };
                return Err(info_argument_error(
                    leaf,
                    &format!("argument {label}: expected one argument"),
                    profile,
                ));
            }
            args[*index].clone()
        }
    };
    *slot = Some(value);
    Ok(true)
}

/// Split argv into flags for one `info` leaf.
pub(crate) fn collect_info_flags(
    leaf: &str,
    args: &[String],
    profile: crate::PresentationProfile,
) -> Result<InfoFlags, Outcome> {
    collect_info_flags_with_extras(leaf, args, profile, &[])
}

/// Collect one info leaf after its parent retained ordered unknown options.
///
/// Leaf argument errors and help actions run before the final root extra error,
/// preserving parser precedence without executing the command or backend. The
/// parent's borrowed extras precede newly discovered leaf extras in diagnostics.
pub(crate) fn collect_info_flags_with_extras(
    leaf: &str,
    args: &[String],
    profile: crate::PresentationProfile,
    inherited_extras: &[&str],
) -> Result<InfoFlags, Outcome> {
    let mut flags = InfoFlags::default();
    let mut extras = Vec::new();
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--" {
            if leaf == "literals" && flags.name.is_none() && index + 1 < args.len() {
                flags.name = Some(args[index + 1].clone());
                extras.extend_from_slice(&args[index + 2..]);
            } else {
                extras.extend_from_slice(&args[index..]);
            }
            break;
        }
        match take_info_flag(leaf, args, &mut index, &mut flags, &mut extras, profile) {
            Ok(_) => {}
            Err(early) => return Err(early),
        }
        index += 1;
    }
    if !inherited_extras.is_empty() || !extras.is_empty() {
        let all_extras = inherited_extras
            .iter()
            .copied()
            .chain(extras.iter().map(String::as_str))
            .collect::<Vec<_>>();
        return Err(crate::help::root_extra_error(&all_extras, profile));
    }
    Ok(flags)
}

/// Resolve the declared info command without changing the group registry.
fn info_command(leaf: &str) -> crate::CliCommand {
    match leaf {
        "literals" => crate::CliCommand::InfoLiterals,
        "points" => crate::CliCommand::InfoPoints,
        "stars" => crate::CliCommand::InfoStars,
        "houses" => crate::CliCommand::InfoHouses,
        _ => crate::CliCommand::InfoMethods,
    }
}

/// Leaf-owned parser errors use compact declared usage and the nested program.
fn info_argument_error(leaf: &str, message: &str, profile: crate::PresentationProfile) -> Outcome {
    let help = crate::help::leaf_help(info_command(leaf), profile);
    let usage = help.split("\n\n").next().unwrap();
    Outcome {
        stdout: String::new(),
        stderr: format!("{usage}\nkerykeion info {leaf}: error: {message}\n"),
        code: EXIT_USAGE,
    }
}

/// Emit one `info` payload through the `_emit` contract.
///
/// `text` renders the JSON tables verbatim (the pinned `render_text`
/// fallback for non-model payloads); `json` is the same dump, wrapped when
/// `--envelope` is set (which needs `json`); `xml` names the pinned
/// `to_context` refusal for a `dict` (exit 4); `svg` names the chart-model
/// refusal (exit 5). Info payloads never warn, so `--warnings-as-errors`
/// cannot fire here — the exit stays 0 through [`crate::output::emit`].
fn emit_info(payload: &InfoJson, format: &str, output: Option<&str>, opts: EmitOpts) -> Outcome {
    let rendered = crate::render_dispatch::render(&InfoRenderer { opts }, payload, format, &());
    crate::output::emit(rendered, Vec::new(), output, opts)
}

/// Existing metadata serializers/refusals behind the common format-stage owner.
struct InfoRenderer {
    opts: EmitOpts,
}
impl crate::render_dispatch::RenderPayload for InfoRenderer {
    type Error = RenderRefusal;
    type Payload = InfoJson;
    type Options = ();
    fn json_service(&self, payload: &InfoJson) -> Result<String, RenderRefusal> {
        let body = if self.opts.envelope {
            render_info_json(
                &info_envelope(payload)
                    .map_err(crate::profiles::EnvelopeError::bootstrap_refusal)?,
                0,
            )
        } else {
            render_info_json(payload, 0)
        };
        Ok(ensure_trailing_newline(body))
    }
    fn text_service(&self, payload: &InfoJson, _: &()) -> Result<String, RenderRefusal> {
        if self.opts.envelope {
            return Err(envelope_refusal("text"));
        }
        Ok(ensure_trailing_newline(render_info_json(payload, 0)))
    }
    fn xml_service(&self, _: &InfoJson) -> Result<String, RenderRefusal> {
        Err(RenderRefusal {
            cause: None,
            message: xml_refusal("dict"),
            code: EXIT_INVALID_INPUT,
        })
    }
    fn svg_service(&self, _: &InfoJson, _: &()) -> Result<String, RenderRefusal> {
        Err(svg_refusal())
    }
}

/// Run `info <sub>` from already-split argv (everything after `info`).
///
/// Mirrors the pinned `COMMANDS` table: the five leaves, each taking only
/// `-f`/`-o`/`--envelope` (`literals` plus its optional positional alias).
/// A bare `info` shows the group menu, like `app.py::run`; an unknown leaf
/// is a usage error with a hint, like the root router.
pub(crate) fn run_info(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    profile: crate::PresentationProfile,
    parsed: Option<InfoFlags>,
) -> Outcome {
    const SUBS: [&str; 5] = ["literals", "points", "stars", "houses", "methods"];
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        return Outcome::ok(group_help(CommandGroup::Info), String::new());
    }
    if args[0] == "-V" || args[0] == "--version" {
        return Outcome::ok(version_line(), String::new());
    }
    let leaf = args[0].as_str();
    if !SUBS.contains(&leaf) {
        let pool: Vec<String> = SUBS.iter().map(|sub| (*sub).to_owned()).collect();
        let hints = close_matches(leaf, &pool, 3, 0.6);
        let hint = if hints.is_empty() {
            String::new()
        } else {
            format!(" Did you mean: {}?", hints.join(", "))
        };
        return Outcome::fail(&format!("unknown info command {leaf:?}.{hint}"), EXIT_USAGE);
    }
    let flags = match parsed
        .map(Ok)
        .unwrap_or_else(|| collect_info_flags(leaf, &args[1..], profile))
    {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    let request = match leaf {
        "literals" => metadata::InfoArgs::Literals(flags.name.as_deref()),
        "points" => metadata::InfoArgs::Points,
        "stars" => metadata::InfoArgs::Stars,
        "houses" => metadata::InfoArgs::Houses,
        "methods" => metadata::InfoArgs::Methods,
        _ => unreachable!("only declared info commands are parsed"),
    };
    let payload = match metadata::run(request) {
        Ok(payload) => payload,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    let output = flags.output.as_deref();
    let format = match resolve_format(flags.format.as_deref(), output, env_format, stdout_is_tty) {
        Ok(format) => format,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    emit_info(
        &payload,
        format,
        output,
        EmitOpts {
            envelope: flags.envelope,
            warnings_as_errors: globals.warnings_as_errors,
            traceback: globals.traceback,
        },
    )
}

/// Consume one sky flag token into [`SkyFlags`], mirroring
/// `take_technique_flag`: `--flag value`, `--flag=value` and bare booleans
/// (`--envelope`, `--periods`); repeatable CSV options append.
fn take_sky_flag(
    leaf: &str,
    args: &[String],
    index: &mut usize,
    flags: &mut SkyFlags,
) -> Result<bool, Outcome> {
    let invocation = format!("sky {leaf}");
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
    if flag == "--periods" {
        if !crate::parsing::declares_option(leaf, &flag) {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `kerykeion {invocation} --help`."),
                EXIT_USAGE,
            ));
        }
        if inline_value.is_some() {
            return Err(Outcome::fail(
                &format!("{flag} takes no value; pass it bare."),
                EXIT_USAGE,
            ));
        }
        flags.periods = true;
        return Ok(true);
    }
    if !crate::parsing::declares_option(leaf, &flag) {
        if flag.starts_with("--") || (flag.starts_with('-') && flag.len() > 1) {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `kerykeion {invocation} --help`."),
                EXIT_USAGE,
            ));
        }
        return Err(Outcome::fail(
            &format!("unexpected argument {flag}; see `kerykeion {invocation} --help`."),
            EXIT_USAGE,
        ));
    }
    let slot: &mut Option<String> = match flag.as_str() {
        "-s" | "--subject" => &mut flags.profile,
        "--lat" => &mut flags.lat,
        "--lng" => &mut flags.lng,
        "--tz" | "--tz-str" => &mut flags.tz,
        "--from" => &mut flags.from,
        "--to" => &mut flags.to,
        "--zodiac" => &mut flags.zodiac,
        "--sidereal-mode" => &mut flags.sidereal_mode,
        "--start-year" => &mut flags.start_year,
        "--count" => &mut flags.count,
        "--planet" => &mut flags.planet,
        "--source" => &mut flags.source,
        "--target" => &mut flags.target,
        "--end-longitude" => &mut flags.end_longitude,
        "--angle" => &mut flags.angle,
        "--orb" => &mut flags.orb,
        "-f" | "--format" => &mut flags.format,
        "-o" | "--output" => &mut flags.output,
        "-h" | "--help" => {
            return Err(Outcome::ok(sky_help(leaf), String::new()));
        }
        "-V" | "--version" => return Err(Outcome::ok(version_line(), String::new())),
        _ => {
            // Repeatable CSV options (`--phase`, `--planets`, `--aspects`):
            // every occurrence appends, like the pinned `Strs` options.
            let value = match inline_value {
                Some(value) => value,
                None => {
                    *index += 1;
                    if *index >= args.len() {
                        return Err(Outcome::fail(
                            &format!("{flag} needs a value; see `kerykeion {invocation} --help`."),
                            EXIT_USAGE,
                        ));
                    }
                    args[*index].clone()
                }
            };
            match flag.as_str() {
                "--phase" => flags.phase.push(value),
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
                    &format!("{flag} needs a value; see `kerykeion {invocation} --help`."),
                    EXIT_USAGE,
                ));
            }
            args[*index].clone()
        }
    };
    *slot = Some(value);
    Ok(true)
}

/// Split argv into [`SkyFlags`] for one `sky` subcommand.
pub(crate) fn collect_sky_flags(leaf: &str, args: &[String]) -> Result<SkyFlags, Outcome> {
    let mut flags = SkyFlags::default();
    let mut index = 0;
    while index < args.len() {
        match take_sky_flag(leaf, args, &mut index, &mut flags) {
            Ok(_) => {}
            Err(early) => return Err(early),
        }
        index += 1;
    }
    Ok(flags)
}

/// The shared `-f`/`-o`/env/TTY format contract for the `sky` commands.
pub(crate) fn sky_format(
    flags: &SkyFlags,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    traceback: bool,
) -> Result<&'static str, Outcome> {
    match resolve_format(
        flags.format.as_deref(),
        flags.output.as_deref(),
        env_format,
        stdout_is_tty,
    ) {
        Ok(format) => Ok(format),
        Err(error) => Err(fail_with(&error, traceback)),
    }
}

/// An optional float flag (`--lat`, `--lng` shape): arg-shaped number
/// failures stay the binary's exit-4 convention (the pinned argparse would
/// exit 2), like the analysis commands.
pub(crate) fn sky_coord(
    raw: Option<&str>,
    flag: &str,
    traceback: bool,
) -> Result<Option<f64>, Outcome> {
    match raw {
        None => Ok(None),
        Some(text) => match parse_number(text, flag) {
            Ok(value) => Ok(Some(value)),
            Err(error) => Err(fail_with(&error, traceback)),
        },
    }
}

/// Resolve a moment-command place: fully inline flags win without touching
/// the store, otherwise the `-s` profile fills the gaps (the pinned
/// `_location` rule, both `require_tz` arities).
pub(crate) fn sky_place(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    flags: &SkyFlags,
    cmd: &str,
    require_tz: bool,
    traceback: bool,
) -> Result<crate::call::cli_sky::ResolvedPlace, Outcome> {
    place_services::location(profiles, backend, store, flags, cmd, require_tz, traceback)
}

/// The `--tz` flag, else the `-s` profile's zone, else `None` (the pinned
/// `_profile_tz` rule: the profile is read only when no `--tz` is given).
pub(crate) fn sky_profile_tz(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    flags: &SkyFlags,
    cmd: &str,
    traceback: bool,
) -> Result<Option<String>, Outcome> {
    place_services::profile_zone(profiles, backend, store, flags, cmd, traceback)
}

/// `kerykeion sky <sub> --help`.
fn sky_help(leaf: &str) -> String {
    crate::CliCommand::ALL
        .into_iter()
        .find(|command| command.group() == Some(CommandGroup::Sky) && command.leaf_name() == leaf)
        .map(|command| crate::help::leaf_help(command, crate::PresentationProfile::default()))
        .unwrap_or_else(|| group_help(CommandGroup::Sky))
}

/// Run `sky <sub>` from already-split argv.
pub(crate) fn run_sky(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    store_override: Option<&Path>,
) -> Outcome {
    run_sky_with_warning_output(
        args,
        stdout_is_tty,
        env_format,
        globals,
        store_override,
        None,
    )
}

/// Run `sky <sub>` from already-split argv.
///
/// Execute `run_sky` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_sky_with_warning_output(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    store_override: Option<&Path>,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    const SUBS: [&str; 13] = [
        "crossings",
        "longitude-windows",
        "aspect-windows",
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
    ];
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        return Outcome::ok(group_help(CommandGroup::Sky), String::new());
    }
    if args[0] == "-V" || args[0] == "--version" {
        return Outcome::ok(version_line(), String::new());
    }
    let leaf = args[0].as_str();
    if !SUBS.contains(&leaf) {
        let pool: Vec<String> = SUBS.iter().map(|sub| (*sub).to_owned()).collect();
        let hints = close_matches(leaf, &pool, 3, 0.6);
        let hint = if hints.is_empty() {
            String::new()
        } else {
            format!(" Did you mean: {}?", hints.join(", "))
        };
        return Outcome::fail(&format!("unknown sky command {leaf:?}.{hint}"), EXIT_USAGE);
    }
    if args.iter().any(|token| token == "-h" || token == "--help") {
        return Outcome::ok(sky_help(leaf), String::new());
    }
    if args
        .iter()
        .any(|token| token == "-V" || token == "--version")
    {
        return Outcome::ok(version_line(), String::new());
    }
    let store = match resolve_store(store_override, globals.traceback) {
        Ok(store) => store,
        Err(outcome) => return outcome,
    };
    let rest = &args[1..];
    let outcome = match leaf {
        "sun-times" => match warning_output {
            Some(output) => crate::cmd_sky::run_sky_sun_times_with_warning_output(
                rest,
                &store,
                stdout_is_tty,
                env_format,
                globals,
                Some(output),
            ),
            None => run_sky_sun_times(rest, &store, stdout_is_tty, env_format, globals),
        },
        "hours" => match warning_output {
            Some(output) => crate::cmd_sky::run_sky_hours_with_warning_output(
                rest,
                &store,
                stdout_is_tty,
                env_format,
                globals,
                Some(output),
            ),
            None => run_sky_hours(rest, &store, stdout_is_tty, env_format, globals),
        },
        "voc" => match warning_output {
            Some(output) => crate::cmd_sky::run_sky_voc_with_warning_output(
                rest,
                &store,
                stdout_is_tty,
                env_format,
                globals,
                Some(output),
            ),
            None => run_sky_voc(rest, &store, stdout_is_tty, env_format, globals),
        },
        "eclipses" => match warning_output {
            Some(output) => crate::cmd_sky::run_sky_eclipses_with_warning_output(
                rest,
                &store,
                stdout_is_tty,
                env_format,
                globals,
                Some(output),
            ),
            None => run_sky_eclipses(rest, &store, stdout_is_tty, env_format, globals),
        },
        "lunations" => run_sky_lunations(rest, stdout_is_tty, env_format, globals),
        "ingresses" => run_sky_ingresses(rest, stdout_is_tty, env_format, globals),
        "stations" => run_sky_stations(rest, stdout_is_tty, env_format, globals),
        "mundane" => run_sky_mundane(rest, stdout_is_tty, env_format, globals),
        "crossings" | "longitude-windows" | "aspect-windows" => {
            crate::cmd_sky::longitude::run(leaf, rest, stdout_is_tty, env_format, globals)
                .unwrap_or_else(|outcome| outcome)
        }
        "phenomena" => match warning_output {
            Some(output) => crate::cmd_sky::run_sky_phenomena_with_warning_output(
                rest,
                &store,
                stdout_is_tty,
                env_format,
                globals,
                Some(output),
            ),
            None => run_sky_phenomena(rest, &store, stdout_is_tty, env_format, globals),
        },
        _ => match warning_output {
            Some(output) => crate::cmd_sky::run_sky_occultations_with_warning_output(
                rest,
                &store,
                stdout_is_tty,
                env_format,
                globals,
                Some(output),
            ),
            None => run_sky_occultations(rest, &store, stdout_is_tty, env_format, globals),
        },
    };
    if matches!(leaf, "sun-times" | "hours" | "voc") {
        let paths = crate::invocation_services::timezone_paths();
        crate::profiles::HostProfileContext::from_paths(&paths).forward(outcome)
    } else {
        outcome
    }
}
