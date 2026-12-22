//! Internal CLI ephemeris and transit series commands.

use chrono::TimeZone;

use crate::{
    EXIT_USAGE, EphemerisWarning, FixedOffset, GlobalFlags, IsoMoment, KerykeionError, NaiveDate,
    Outcome, Path, PolarHouseFallback, SeriesBound, Utc, fail_with, map_sampled_error,
    parse_ceiling_refusal, resolve_format, version_line,
};

pub(crate) mod model;
pub(crate) mod rendering;
/// Raw series flag values straight off argv (`None` = flag not given).
#[derive(Debug, Default)]
struct SeriesArgs {
    /// `-s` / `--subject` (`transits` only).
    profile: Option<String>,
    /// `--lat` (`ephemeris` only).
    lat: Option<String>,
    /// `--lng` (`ephemeris` only).
    lng: Option<String>,
    /// `--tz` / `--tz-str` (`ephemeris` only).
    tz: Option<String>,
    /// `--from`.
    from: Option<String>,
    /// `--to`.
    to: Option<String>,
    /// `--step-type`.
    step_type: Option<String>,
    /// `--step`.
    step: Option<String>,
    /// `--zodiac` (`ephemeris` only).
    zodiac: Option<String>,
    /// `--sidereal-mode` (`ephemeris` only).
    sidereal_mode: Option<String>,
    /// `--houses` (`ephemeris` only).
    houses: Option<String>,
    /// `--calculate-dignities`.
    calculate_dignities: bool,
    /// `--no-limit`.
    no_limit: bool,
    /// `--include-subjects` (`transits` only).
    include_subjects: bool,
    /// `--events` (`transits` only).
    events: bool,
    /// `--refine` (`transits --events` only).
    refine: bool,
    /// `-f` / `--format`.
    format: Option<String>,
    /// `-o` / `--output`.
    output: Option<String>,
    /// `--envelope` (flag, no value).
    envelope: bool,
}

enum SeriesCommand<'a> {
    Ephemeris,
    Transits { store: &'a Path },
}

impl SeriesCommand<'_> {
    fn name(&self) -> &'static str {
        match self {
            Self::Ephemeris => "ephemeris",
            Self::Transits { .. } => "transits",
        }
    }
}

/// Consume one series flag token into [`SeriesArgs`], mirroring
/// `take_sky_flag` with the boolean sampling/event faces added.
fn take_series_flag(
    command: &str,
    args: &[String],
    index: &mut usize,
    flags: &mut SeriesArgs,
) -> Result<bool, Outcome> {
    let invocation = command.to_owned();
    let token = args[*index].clone();
    let (flag, inline_value) = match token.split_once('=') {
        Some((flag, value)) if flag.starts_with("--") => (flag.to_owned(), Some(value.to_owned())),
        _ => (token.clone(), None),
    };
    if matches!(
        flag.as_str(),
        "--envelope"
            | "--calculate-dignities"
            | "--no-limit"
            | "--include-subjects"
            | "--events"
            | "--refine"
    ) {
        if !crate::parsing::declares_option(command, &flag) {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `kerykeion {invocation} --help`."),
                EXIT_USAGE,
            ));
        }
        if inline_value.is_some() {
            let message = if flag == "--envelope" {
                "--envelope takes no value; pass it bare with -f json.".to_owned()
            } else {
                format!("{flag} takes no value; pass it bare.")
            };
            return Err(Outcome::fail(&message, EXIT_USAGE));
        }
        match flag.as_str() {
            "--envelope" => flags.envelope = true,
            "--calculate-dignities" => flags.calculate_dignities = true,
            "--no-limit" => flags.no_limit = true,
            "--include-subjects" => flags.include_subjects = true,
            "--events" => flags.events = true,
            _ => flags.refine = true,
        }
        return Ok(true);
    }
    if !crate::parsing::declares_option(command, &flag) {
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
        "--step-type" => &mut flags.step_type,
        "--step" => &mut flags.step,
        "--zodiac" => &mut flags.zodiac,
        "--sidereal-mode" => &mut flags.sidereal_mode,
        "--houses" => &mut flags.houses,
        "-f" | "--format" => &mut flags.format,
        "-o" | "--output" => &mut flags.output,
        "-h" | "--help" => {
            return Err(Outcome::ok(
                if command == "ephemeris" {
                    ephemeris_help()
                } else {
                    transits_help()
                },
                String::new(),
            ));
        }
        "-V" | "--version" => return Err(Outcome::ok(version_line(), String::new())),
        _ => {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `kerykeion {invocation} --help`."),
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

/// Split argv into [`SeriesArgs`] for one series command.
fn collect_series_flags(command: &str, args: &[String]) -> Result<SeriesArgs, Outcome> {
    let mut flags = SeriesArgs::default();
    let mut index = 0;
    while index < args.len() {
        match take_series_flag(command, args, &mut index, &mut flags) {
            Ok(_) => {}
            Err(early) => return Err(early),
        }
        index += 1;
    }
    Ok(flags)
}

/// The shared `-f`/`-o`/env/TTY format contract for the series commands.
fn series_format(
    flags: &SeriesArgs,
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

/// `kerykeion ephemeris --help`.
pub(crate) fn ephemeris_help() -> String {
    crate::help::leaf_help(
        crate::CliCommand::Ephemeris,
        crate::PresentationProfile::default(),
    )
}

/// `kerykeion transits --help`.
pub(crate) fn transits_help() -> String {
    crate::help::leaf_help(
        crate::CliCommand::Transits,
        crate::PresentationProfile::default(),
    )
}

/// A validated series bound as the grid reads it: naive bounds step on the
/// factory-zone wall clock, aware bounds step in UTC (the pinned
/// `EphemerisDataFactory` naive/aware contract).
pub(crate) fn series_bound(moment: IsoMoment) -> Result<SeriesBound, KerykeionError> {
    let invalid = || {
        KerykeionError::InvalidConfiguration(format!(
            "unrepresentable series bound {}",
            moment.isoformat()
        ))
    };
    let date =
        NaiveDate::from_ymd_opt(moment.year, moment.month, moment.day).ok_or_else(invalid)?;
    let naive = if moment.micros == 0 {
        date.and_hms_opt(moment.hour, moment.minute, moment.second)
            .ok_or_else(invalid)?
    } else {
        date.and_hms_micro_opt(moment.hour, moment.minute, moment.second, moment.micros)
            .ok_or_else(invalid)?
    };
    match moment.offset_minutes {
        None => Ok(SeriesBound::Wall(naive)),
        Some(offset) => {
            let fixed = FixedOffset::east_opt(offset * 60).ok_or_else(invalid)?;
            let instant = fixed
                .from_local_datetime(&naive)
                .single()
                .ok_or_else(invalid)?;
            Ok(SeriesBound::Instant(instant.with_timezone(&Utc)))
        }
    }
}

/// Map a validated `--step` stride onto the grid request (the range
/// validation already refused non-positive strides with the pinned text).
fn series_stride(step: i64) -> Result<u32, KerykeionError> {
    u32::try_from(step).map_err(|_| {
        KerykeionError::InvalidConfiguration(format!(
            "--step must be a positive integer, got {step}."
        ))
    })
}

/// Map a sampling failure onto the exit table: a ceiling refusal keeps exit
/// 8 with the pinned `SamplingLimitError` wording; every other failure keeps
/// its own variant (a backend failure mid-series stays exit 6, like the
/// pinned `KerykeionException` arm). The ceiling text is matched against the
/// bare factory message too, because `InvalidDateTime` renders with an
/// "Invalid birth date/time component: " prefix that the pinned factory
/// never emits.
pub(crate) fn map_series_error(error: &KerykeionError, traceback: bool) -> Outcome {
    if let KerykeionError::InvalidDateTime(inner) = error
        && parse_ceiling_refusal(inner).is_some()
    {
        return fail_with(&map_sampled_error(inner), traceback);
    }
    if parse_ceiling_refusal(&error.to_string()).is_some() {
        return fail_with(&map_sampled_error(&error.to_string()), traceback);
    }
    fail_with(error, traceback)
}

/// Warning lines over ephemeris samples, deduplicated across the whole
/// series like the pinned `_dedup` (one shared key set, not per sample).
pub(crate) fn sample_warning_lines(
    samples: &[kerykeion_core::techniques::ephemeris::EphemerisSample],
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut seen: Vec<(String, String, String)> = Vec::new();
    for sample in samples {
        for warning in &sample.ephemeris_warnings {
            push_warning_line(&mut lines, &mut seen, warning);
        }
    }
    seen.clear();
    for sample in samples {
        for fallback in &sample.polar_house_fallbacks {
            push_fallback_line(&mut lines, &mut seen, fallback);
        }
    }
    lines
}

/// One `kerykeion: warning: [code] point message` line unless already seen.
pub(crate) fn push_warning_line(
    lines: &mut Vec<String>,
    seen: &mut Vec<(String, String, String)>,
    warning: &EphemerisWarning,
) {
    let key = (
        warning.code.clone(),
        warning.point_name.clone(),
        warning.message.clone(),
    );
    if seen.contains(&key) {
        return;
    }
    seen.push(key);
    let body = crate::warning_output::ephemeris_text(
        &warning.code,
        &warning.point_name,
        &warning.message,
        &format!("{warning:?}"),
    );
    lines.push(format!("kerykeion: warning: {body}"));
}

/// One `kerykeion: warning: house fallback (strategy) → used: message` line
/// unless already seen.
pub(crate) fn push_fallback_line(
    lines: &mut Vec<String>,
    seen: &mut Vec<(String, String, String)>,
    fallback: &PolarHouseFallback,
) {
    // Polar models have no code or point_name: the Source key is (None, None, message).
    let key = (String::new(), String::new(), fallback.message.clone());
    if seen.contains(&key) {
        return;
    }
    seen.push(key);
    let body = crate::warning_output::polar_text(
        &fallback.strategy,
        &fallback.used_house_system_identifier,
        &fallback.message,
    );
    lines.push(format!("kerykeion: warning: {body}"));
}

/// Run the existing ephemeris services through the shared series command stages.
/// Argument parsing stays here; range/config/sampling errors precede format
/// resolution. Numerical acquisition and selected output remain their owners.
pub(crate) fn run_series_ephemeris(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_series_ephemeris_with_warning_output(args, stdout_is_tty, env_format, globals, None)
}

/// Run the existing ephemeris services through the shared series command stages.
/// Argument parsing stays here; range/config/sampling errors precede format
/// resolution. Numerical acquisition and selected output remain their owners.
///
/// Execute `run_series_ephemeris` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_series_ephemeris_with_warning_output(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    run_series(
        args,
        SeriesCommand::Ephemeris,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run transit moments/events through the same range/factory/emission stages.
/// Transit exclusions precede range/profile reads; original sampled subjects,
/// natal frame, refinement and warning behavior retain their existing services.
pub(crate) fn run_series_transits(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_series_transits_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Run transit moments/events through the same range/factory/emission stages.
/// Transit exclusions precede range/profile reads; original sampled subjects,
/// natal frame, refinement and warning behavior retain their existing services.
///
/// Execute `run_series_transits` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_series_transits_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    run_series(
        args,
        SeriesCommand::Transits { store },
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Complete sampling before resolving output format. Profile diagnostics stay
/// with their invocation even when an acquisition or later output fails.
fn run_series(
    argv: &[String],
    command: SeriesCommand<'_>,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        let flags = match collect_series_flags(command.name(), argv) {
            Ok(flags) => flags,
            Err(outcome) => return outcome,
        };
        let services = model::SeriesServices {
            profiles,
            stdout_is_tty,
            env_format,
            globals,
        };
        match services.run(command, &flags) {
            Ok(outcome) | Err(outcome) => outcome,
        }
    })
}

#[cfg(test)]
mod stage_tests {
    use super::*;

    #[test]
    fn range_and_transit_flags_precede_format_resolution() {
        let ephemeris = run_series_ephemeris(
            &["--format".into(), "wat".into()],
            false,
            None,
            GlobalFlags::default(),
        );
        assert_eq!(ephemeris.code, 4);
        assert!(ephemeris.stderr.contains("ephemeris needs --from and --to"));
        assert!(!ephemeris.stderr.contains("unknown format"));
        let transits = run_series_transits(
            &["--refine".into(), "--format".into(), "wat".into()],
            Path::new("unused-invalid-flags-store"),
            false,
            None,
            GlobalFlags::default(),
        );
        assert_eq!(transits.code, 4);
        assert!(
            transits
                .stderr
                .contains("--refine sharpens exact moments and requires --events")
        );
        assert!(!transits.stderr.contains("unknown format"));
    }
}
