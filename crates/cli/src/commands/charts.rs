//! Internal cli cmd charts implementation.

use crate::{
    BirthData, ChartData, ChartDataOptions, ChartFlags, CliBackend, CompositeHouseAnchor,
    CompositeSubjectFactory, EXIT_INVALID_INPUT, EXIT_USAGE, EmitOpts, GlobalFlags, KerykeionError,
    LocationLookup, Outcome, Path, ResolvedRender, ReturnFactory, ReturnLocation, ReturnOptions,
    Subject, cast_stored_subject, choose, compute_progressed_subject, create_composite_chart_data,
    create_progression_chart_data, create_return_chart_data, create_synastry_chart_data,
    create_transit_chart_data, current_backend, envelope_refusal, fail_with, opt_int, parse_date,
    parse_number, parse_time, py_repr, resolve_command_render, resolve_format,
    resolve_online_location, strip_warning_prefix, take_render_flag, warning_lines_many,
};

use crate::call::cli_handlers::{
    check_progression_target, check_return_year, check_transit_moment,
};

mod rendering;

/// Consume one chart-command argv token; mirrors the internal `parsing::take_flag` helper including
/// the `--flag value` / `--flag=value` shapes and the bare `--envelope`
/// rule. The geocoding/online flags are recorded, not refused here: the
/// relocation validation runs first with the pin-verbatim errors, then the
/// runner resolves whatever still needs the network through the composed
/// native Source cache/session transport or lets an explicit `--online` ride along
/// offline when the coordinates are complete, like the pin's factory.
fn take_chart_flag(
    command: &str,
    args: &[String],
    index: &mut usize,
    flags: &mut ChartFlags,
) -> Result<bool, Outcome> {
    let help_for = format!("kerykeion {command} --help");
    let token = args[*index].clone();
    // Report/chart knobs ride every chart command (the pinned
    // `with_render_flags` set); anything else falls through below.
    if let Some(consumed) = take_render_flag(command, args, index, &mut flags.render) {
        return consumed;
    }
    let (flag, inline_value) = match token.split_once('=') {
        Some((flag, value)) if flag.starts_with("--") => (flag.to_owned(), Some(value.to_owned())),
        _ => (token.clone(), None),
    };
    // Bare switches: `--envelope` like `take_flag`; `--online`,
    // `--offline` and `--no-online` are store-true upstream, so a value is
    // a usage error like argparse. `--online`/`--no-online` share one
    // destination upstream (a single `Bool` with a `/` pair), so the last
    // spelling wins; `--offline` keeps its own switch so the online/offline
    // mutual exclusion stays detectable downstream.
    if flag == "--envelope" || flag == "--online" || flag == "--offline" || flag == "--no-online" {
        if !crate::parsing::declares_option(command, &flag) {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `{help_for}`."),
                EXIT_USAGE,
            ));
        }
        if inline_value.is_some() {
            return Err(Outcome::fail(
                &format!("{flag} takes no value; pass it bare."),
                EXIT_USAGE,
            ));
        }
        match flag.as_str() {
            "--envelope" => flags.envelope = true,
            "--online" => {
                flags.online = true;
                flags.no_online = false;
            }
            "--offline" => flags.offline = true,
            _ => {
                flags.no_online = true;
                flags.online = false;
            }
        }
        return Ok(true);
    }
    if !crate::parsing::declares_option(command, &flag) {
        if flag.starts_with("--") || (flag.starts_with('-') && flag.len() > 1) {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `{help_for}`."),
                EXIT_USAGE,
            ));
        }
        return Err(Outcome::fail(
            &format!("unexpected argument {flag}; see `{help_for}`."),
            EXIT_USAGE,
        ));
    }
    let slot: &mut Option<String> = match flag.as_str() {
        "-s" | "--subject" => &mut flags.profile,
        "-S" | "--subject2" => &mut flags.subject2,
        "--lat" => &mut flags.lat,
        "--lng" => &mut flags.lng,
        "--tz" => &mut flags.tz,
        "--city" => &mut flags.city,
        "--nation" => &mut flags.nation,
        "--altitude" => &mut flags.altitude,
        "--to-date" => &mut flags.to_date,
        "--to-time" => &mut flags.to_time,
        "--type" => &mut flags.return_type,
        "--year" => &mut flags.year,
        "--month" => &mut flags.month,
        "--day" => &mut flags.day,
        "--target-year" => &mut flags.target_year,
        "--score-version" => &mut flags.score_version,
        "-f" | "--format" => &mut flags.format,
        "-o" | "--output" => &mut flags.output,
        _ => {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `{help_for}`."),
                EXIT_USAGE,
            ));
        }
    };
    // Single-letter flags take a separate value; `--flag=value` inlines it.
    let value = match inline_value {
        Some(value) => value,
        None => {
            if flag == "-s" || flag == "-S" || flag == "-f" || flag == "-o" {
                *index += 1;
                if *index >= args.len() {
                    return Err(Outcome::fail(
                        &format!("`{flag}` needs a value; see `{help_for}`."),
                        EXIT_USAGE,
                    ));
                }
                args[*index].clone()
            } else {
                *index += 1;
                if *index >= args.len() {
                    return Err(Outcome::fail(
                        &format!("{flag} needs a value; see `{help_for}`."),
                        EXIT_USAGE,
                    ));
                }
                args[*index].clone()
            }
        }
    };
    *slot = Some(value);
    Ok(true)
}

/// Split argv into flags for one chart command.
fn collect_chart_flags(command: &str, args: &[String]) -> Result<ChartFlags, Outcome> {
    let mut flags = ChartFlags::default();
    let mut index = 0;
    while index < args.len() {
        match take_chart_flag(command, args, &mut index, &mut flags) {
            Ok(_) => {}
            Err(early) => return Err(early),
        }
        index += 1;
    }
    Ok(flags)
}

/// Resolve the payload format for a chart command, like `natal`.
fn chart_format(
    flags: &ChartFlags,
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

/// Validate the relocated-place flags shared by transit and return.
fn check_relocation(flags: &ChartFlags, command: &str) -> Result<bool, Outcome> {
    crate::call::cli_handlers::check_relocation(
        [flags.lat.is_some(), flags.lng.is_some(), flags.tz.is_some()],
        flags.city.is_some(),
        flags.offline || flags.no_online,
        command,
    )
    .map_err(|detail| Outcome::fail(&detail, EXIT_INVALID_INPUT))
}

/// Reject the `--online`/`--offline` exclusion after relocation validation.
///
/// Mirrors the pin's merge order: the relocation validation runs first
/// (`check_relocation`, verbatim exit-4 errors — a partial coordinate group
/// wins over this exclusion), then the subject-flags merge arm raises the
/// verbatim exclusion (invalid input, exit 4, like the pinned `ValueError`).
/// `--no-online` already folded into the shared online slot at parse time
/// (last spelling wins, like the pinned single-destination pair), so only
/// `--online` with `--offline` can reach this refusal.
fn reject_chart_online_exclusion(flags: &ChartFlags, traceback: bool) -> Result<(), Outcome> {
    if flags.online && flags.offline {
        return Err(fail_with(
            &KerykeionError::InvalidConfiguration(
                "--online and --offline are mutually exclusive; pass one (or use --no-online, which means the same as --offline).".to_owned(),
            ),
            traceback,
        ));
    }
    Ok(())
}

/// Resolve a `--city` relocation through the composed GeoNames transport.
///
/// The return command geocodes its city before constructing the offline typed
/// return factory. Acquisition retains its existing location/username policy;
/// the native Source session owns path, signed default expiration, SQLite and
/// HTTP lifetime. Merely constructing the transport performs no IO.
///
/// Execute `resolve_chart_city` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn resolve_chart_city_with_warning_output(
    city: &str,
    nation: Option<&str>,
    traceback: bool,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Result<(f64, f64, String), Outcome> {
    if let Some(message) =
        kerykeion_core::techniques::returns::missing_online_place(Some(city), nation, true)
    {
        let error = KerykeionError::ApplicationError(message.to_owned());
        return Err(fail_with(&error, traceback));
    }
    let geonames_transport = crate::geonames::cli_geonames_transport(
        None,
        i64::from(kerykeion_core::subjects::location::DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS),
    );
    let location = match geonames_transport.with_warning_output(warning_output, |transport| {
        resolve_online_location(
            LocationLookup {
                city: Some(city),
                nation,
                online: true,
                suppress_geonames_warning: true,
                ..LocationLookup::default()
            },
            transport,
        )
    }) {
        Ok(location) => location,
        Err(error) => return Err(fail_with(&error, traceback)),
    };
    Ok((location.lat, location.lng, location.tz_str))
}

/// Emit one chart-data payload for the chart commands.
///
/// Mirrors `rendering.render` over a chart-data model: text is the library
/// report (with the `--no-aspects` / `--max-aspects` knobs, like the pinned
/// `report_kwargs`), JSON the model dump, `xml` the pinned `to_context` body
/// and `svg` the real wheel with the given drawer knobs and `--svg-variant`,
/// with the involved subjects' warnings on stderr. `json`/`xml` ignore the
/// render knobs, like the pin.
/// Report text and its descriptive catalog are acquired only for text output;
/// stored stars use the command's existing selected backend. Catalog errors
/// pass through the ordinary warning/output/error policy without a fallback.
/// Warning collection precedes the envelope guard; an invalid envelope exits
/// before rendering or warning emission. Each format then invokes only its
/// selected native service through the shared live/native stage owner.
pub(crate) fn emit_chart_data(
    backend: &CliBackend,
    data: &ChartData,
    format: &str,
    envelope: bool,
    output: Option<&str>,
    globals: GlobalFlags,
    render: &ResolvedRender,
) -> Outcome {
    emit_chart_data_with_composite(
        backend,
        data,
        format,
        envelope,
        output,
        globals,
        (render, None),
    )
}

/// Retain an existing composite model when emitting its flattened wheel.
/// All other chart formats/paths retain the ordinary emitter and borrowed data.
fn emit_chart_data_with_composite(
    backend: &CliBackend,
    data: &ChartData,
    format: &str,
    envelope: bool,
    output: Option<&str>,
    globals: GlobalFlags,
    render_context: (
        &ResolvedRender,
        Option<&kerykeion_core::subjects::composite::CompositeSubject>,
    ),
) -> Outcome {
    let (render, composite) = render_context;
    let warnings = match data {
        ChartData::Single(single) => warning_lines_many(&[&single.subject]),
        ChartData::Dual(dual) => warning_lines_many(&[&dual.first_subject, &dual.second_subject]),
        ChartData::CanonicalSingle(single) => {
            let subject = single.subject.as_ref().fields();
            crate::profiles::warning_lines_for(
                subject.ephemeris_warnings(),
                subject.polar_house_fallbacks(),
            )
        }
        ChartData::CanonicalDual(dual) => {
            let first = dual.first_subject.as_ref().fields();
            let second = dual.second_subject.as_ref().fields();
            crate::profiles::warning_lines_for(
                first
                    .ephemeris_warnings()
                    .iter()
                    .chain(second.ephemeris_warnings()),
                first
                    .polar_house_fallbacks()
                    .iter()
                    .chain(second.polar_house_fallbacks()),
            )
        }
    };
    // This guard precedes the render/write/warning funnel in the source.
    // An invalid envelope does not emit collected warnings or apply exit 9.
    if envelope && format != "json" {
        return fail_with(
            &KerykeionError::InvalidConfiguration(envelope_refusal(format).message),
            globals.traceback,
        );
    }
    let opts = EmitOpts {
        envelope,
        warnings_as_errors: globals.warnings_as_errors,
        traceback: globals.traceback,
    };
    let warning_texts = strip_warning_prefix(&warnings);
    let rendered = crate::render_dispatch::render(
        &rendering::NativeChartRender {
            backend,
            envelope,
            warning_strings: &warning_texts,
            composite,
        },
        data,
        format,
        render,
    );
    crate::output::emit(rendered, warnings, output, opts)
}

/// Run `synastry` from already-split argv (everything after `synastry`).
///
/// Mirrors `commands/charts.py::synastry`: the dual wheel of two stored
/// subjects, `-s` first and `-S` second.
pub(crate) fn run_chart_synastry(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_chart_synastry_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Run `synastry` from already-split argv (everything after `synastry`).
///
/// Mirrors `commands/charts.py::synastry`: the dual wheel of two stored
/// subjects, `-s` first and `-S` second.
///
/// Execute `run_chart_synastry` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_chart_synastry_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        run_chart_synastry_with_profiles(args, store, stdout_is_tty, env_format, globals, profiles)
    })
}

/// Create and emit a synastry dual wheel from two stored subjects.
///
/// Arguments are the tokens after `synastry`: `-s` resolves first and `-S` second.
/// Omitted `--score-version` selects V2; explicit `v1` selects legacy scoring.
/// Both profiles include house comparisons and a relationship score. Invalid
/// scoring profiles fail before subject acquisition. Existing flag/format
/// admission and backend selection precede the acquisitions. The existing
/// chart-data factory then owns aspect/options policy,
/// and the existing emitter owns warnings, selected rendering and destination IO.
/// A second-profile failure retains diagnostics already observed for the first.
///
/// The borrowed `profiles` packet retains host-path diagnostics in acquisition
/// order, including those from an earlier successful profile if a later stage
/// fails. This body returns the original owned outcome; its outer entry consumes
/// that packet once. No collector borrow spans a service or caller callback.
///
/// # Errors and limits
///
/// Flag, profile-path/UTF-8/schema, host preparation, backend/factory, format,
/// rendering and output errors retain the selected service's existing outcome and
/// exit role; branches that do not reach a service do not introduce its errors.
/// The packet changes neither stdout nor later warning/error bytes and supplies
/// no timezone, astronomical, callback or unsupported-output fallback.
fn run_chart_synastry_with_profiles(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    profiles: &crate::profiles::StoredProfiles<'_>,
) -> Outcome {
    let flags = match collect_chart_flags("synastry", args) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    // Validate the requested scoring profile before acquiring either subject.
    // The convenience factory includes both comparisons and a relationship score.
    let score_version = match kerykeion_core::analysis::relationship::ScoreVersion::parse(
        flags.score_version.as_deref().unwrap_or("v2"),
    ) {
        Ok(version) => version,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    let options = ChartDataOptions {
        score_version,
        ..ChartDataOptions::synastry_defaults()
    };
    let format = match chart_format(&flags, stdout_is_tty, env_format, globals.traceback) {
        Ok(format) => format,
        Err(outcome) => return outcome,
    };
    let backend = match current_backend(globals.traceback) {
        Ok(backend) => backend,
        Err(outcome) => return outcome,
    };
    let first = match cast_stored_subject(
        profiles,
        &backend,
        store,
        flags.profile.as_deref(),
        "synastry",
        "-s",
        globals.traceback,
    ) {
        Ok(subject) => subject,
        Err(outcome) => return outcome,
    };
    let second = match cast_stored_subject(
        profiles,
        &backend,
        store,
        flags.subject2.as_deref(),
        "synastry",
        "-S",
        globals.traceback,
    ) {
        Ok(subject) => subject,
        Err(outcome) => return outcome,
    };
    let data = match create_synastry_chart_data(&first, &second, &options) {
        Ok(data) => data,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    let render = match resolve_command_render(&flags.render, globals.traceback) {
        Ok(render) => render,
        Err(outcome) => return outcome,
    };
    emit_chart_data(
        &backend,
        &data,
        format,
        flags.envelope,
        flags.output.as_deref(),
        globals,
        &render,
    )
}

/// Cast the `transit` moment: the natal birthplace (or the relocated
/// place) at `--to-date`/`--to-time`, defaulting to now.
///
/// Mirrors the pin's `transit_flags`: only given values travel, the natal
/// `_FRAME` keeps both rings in agreement, and an omitted moment charts
/// the current time (the `mode_override="current"` factory path — the
/// date/time components stay `None` like `run_now`). A `--city` place
/// resolves through the native Source cache/session; explicit
/// coordinates cast offline with `--online` riding along but performing no
/// lookup, like the pin's factory — so this cast takes the already-validated
/// relocation flags straight through to the subject factory.
///
/// Execute `cast_transit_moment` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn cast_transit_moment_with_warning_output(
    backend: &CliBackend,
    natal: &Subject,
    place: Option<(f64, f64, String)>,
    flags: &ChartFlags,
    traceback: bool,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Result<Subject, Outcome> {
    // Relocated coordinates win; a `--city` place carries no coordinates
    // (the relocation validation excludes the mix) so the factory resolves
    // it online through the Source session. Otherwise the natal birthplace
    // stands. `--nation` travels as a label in every arm, like the pin's
    // transit flags; an explicit `--online` rides along on complete
    // coordinates and performs no lookup.
    let (lat, lng, tz, city, online) = match place {
        Some((lat, lng, tz)) => (Some(lat), Some(lng), Some(tz), None, flags.online),
        None if flags.city.is_some() => (None, None, None, flags.city.clone(), true),
        None => (
            Some(natal.lat),
            Some(natal.lng),
            Some(natal.tz_str.clone()),
            None,
            flags.online,
        ),
    };
    let (year, month, day) = match flags.to_date.as_deref() {
        Some(raw) => match parse_date(raw) {
            Ok((year, month, day)) => (Some(year), Some(month as i32), Some(day as i32)),
            Err(message) => return Err(Outcome::fail(&message, EXIT_INVALID_INPUT)),
        },
        None => (None, None, None),
    };
    let (hour, minute, seconds) = match flags.to_time.as_deref() {
        Some(raw) => match parse_time(raw) {
            Ok((hour, minute, seconds)) => (
                Some(hour as i32),
                Some(minute as i32),
                u8::try_from(seconds).unwrap_or(0),
            ),
            Err(message) => return Err(Outcome::fail(&message, EXIT_INVALID_INPUT)),
        },
        None => (None, None, 0),
    };
    let altitude = match flags.altitude.as_deref() {
        Some(raw) => match parse_number(raw, "--altitude") {
            Ok(value) => Some(value),
            Err(error) => return Err(fail_with(&error, traceback)),
        },
        None => None,
    };
    let data = BirthData {
        name: "Transit".to_owned(),
        year,
        month,
        day,
        hour,
        minute,
        seconds,
        lat,
        lng,
        tz_str: tz,
        city,
        nation: flags.nation.clone(),
        online,
        suppress_geonames_warning: true,
        zodiac_type: natal.zodiac_type,
        sidereal_mode: natal.sidereal_mode,
        houses_system: natal.houses_system_identifier,
        perspective_type: natal.perspective_type,
        altitude,
        custom_ayanamsa_t0: natal.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: natal.custom_ayanamsa_ayan_t0,
        ..BirthData::default()
    };
    let transport = crate::geonames::cli_geonames_transport(
        data.geonames_username.as_deref(),
        i64::from(kerykeion_core::subjects::location::DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS),
    );
    let paths = crate::invocation_services::timezone_paths();
    let context = crate::profiles::HostProfileContext::from_paths(&paths);
    let result = transport.with_warning_output(warning_output, |transport| {
        if flags.to_date.is_some() {
            crate::environment_consumers::create_subject_from_complete_civil_source_with_transport(
                backend, &data, transport, &paths,
            )
        } else {
            crate::environment_consumers::create_subject_from_current_time_host_with_transport(
                backend,
                &kerykeion_core::subjects::subject::CurrentData {
                    birth: data,
                    now_utc: None,
                },
                transport,
                &paths,
            )
        }
    });
    result.map_err(|error| context.forward(crate::profiles::host_profile_failure(error, traceback)))
}

/// Run `transit` from already-split argv (everything after `transit`).
///
/// Mirrors `commands/charts.py::transit`: the natal chart against a transit
/// moment (dual wheel), at the natal birthplace (offline) unless relocated
/// with `--lat/--lng/--tz`, at the current moment unless `--to-date` and
/// `--to-time` name one together. The pin additionally geocodes a `--city`
/// place into the transit subject; here that arm resolves through the
/// native Source cache/session, `--nation` travels as a label and an
/// explicit `--online` rides along offline on complete coordinates, while
/// `--offline`/`--no-online` stay satisfied no-ops, as the help states.
pub(crate) fn run_chart_transit(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_chart_transit_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Run `transit` from already-split argv (everything after `transit`).
///
/// Mirrors `commands/charts.py::transit`: the natal chart against a transit
/// moment (dual wheel), at the natal birthplace (offline) unless relocated
/// with `--lat/--lng/--tz`, at the current moment unless `--to-date` and
/// `--to-time` name one together. The pin additionally geocodes a `--city`
/// place into the transit subject; here that arm resolves through the
/// native Source cache/session, `--nation` travels as a label and an
/// explicit `--online` rides along offline on complete coordinates, while
/// `--offline`/`--no-online` stay satisfied no-ops, as the help states.
///
/// Execute `run_chart_transit` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_chart_transit_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        run_chart_transit_with_profiles(args, store, stdout_is_tty, env_format, globals, profiles)
    })
}

/// Create a natal/transit dual wheel with the existing moment and relocation owners.
///
/// Arguments are the tokens after `transit`. The date/time pair and relocation
/// coordinate group are checked before format/backend/profile acquisition. A
/// missing pair selects the current moment; a supplied pair uses the declared
/// civil date/time. The natal birthplace is retained unless relocated; latitude
/// and longitude are degrees and the zone is an IANA key. Credentialed city lookup,
/// frame propagation and the complete-coordinate offline arm keep their existing
/// services and ordering before chart creation and emission.
///
/// The borrowed `profiles` packet retains host-path diagnostics in acquisition
/// order, including those from an earlier successful profile if a later stage
/// fails. This body returns the original owned outcome; its outer entry consumes
/// that packet once. No collector borrow spans a service or caller callback.
///
/// # Errors and limits
///
/// Flag, profile-path/UTF-8/schema, host preparation, backend/factory, format,
/// rendering and output errors retain the selected service's existing outcome and
/// exit role; branches that do not reach a service do not introduce its errors.
/// The packet changes neither stdout nor later warning/error bytes and supplies
/// no timezone, astronomical, callback or unsupported-output fallback.
fn run_chart_transit_with_profiles(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    profiles: &crate::profiles::StoredProfiles<'_>,
) -> Outcome {
    let flags = match collect_chart_flags("transit", args) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    if let Err(detail) = check_transit_moment(flags.to_date.as_deref(), flags.to_time.as_deref()) {
        return Outcome::fail(detail, EXIT_INVALID_INPUT);
    }
    let relocated = match check_relocation(&flags, "transit") {
        Ok(relocated) => relocated,
        Err(outcome) => return outcome,
    };
    let format = match chart_format(&flags, stdout_is_tty, env_format, globals.traceback) {
        Ok(format) => format,
        Err(outcome) => return outcome,
    };
    let backend = match current_backend(globals.traceback) {
        Ok(backend) => backend,
        Err(outcome) => return outcome,
    };
    let natal = match cast_stored_subject(
        profiles,
        &backend,
        store,
        flags.profile.as_deref(),
        "transit",
        "-s",
        globals.traceback,
    ) {
        Ok(subject) => subject,
        Err(outcome) => return outcome,
    };
    if let Err(outcome) = reject_chart_online_exclusion(&flags, globals.traceback) {
        return outcome;
    }
    let place = if relocated {
        let lat = match parse_number(flags.lat.as_deref().unwrap_or_default(), "--lat") {
            Ok(value) => value,
            Err(error) => return fail_with(&error, globals.traceback),
        };
        let lng = match parse_number(flags.lng.as_deref().unwrap_or_default(), "--lng") {
            Ok(value) => value,
            Err(error) => return fail_with(&error, globals.traceback),
        };
        Some((lat, lng, flags.tz.clone().unwrap_or_default()))
    } else {
        None
    };
    let transit_subject = match cast_transit_moment_with_warning_output(
        &backend,
        &natal,
        place,
        &flags,
        globals.traceback,
        profiles.warning_output(),
    ) {
        Ok(subject) => subject,
        Err(outcome) => return outcome,
    };
    let data = match create_transit_chart_data(
        &natal,
        &transit_subject,
        &ChartDataOptions::with_defaults(),
    ) {
        Ok(data) => data,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    let render = match resolve_command_render(&flags.render, globals.traceback) {
        Ok(render) => render,
        Err(outcome) => return outcome,
    };
    emit_chart_data(
        &backend,
        &data,
        format,
        flags.envelope,
        flags.output.as_deref(),
        globals,
        &render,
    )
}

/// Run `composite` from already-split argv (everything after `composite`).
///
/// Mirrors `commands/charts.py::composite`: the midpoint composite of two
/// stored subjects through `CompositeSubjectFactory` with the pinned
/// defaults (no chart name, automatic house anchor).
pub(crate) fn run_chart_composite(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_chart_composite_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Run `composite` from already-split argv (everything after `composite`).
///
/// Mirrors `commands/charts.py::composite`: the midpoint composite of two
/// stored subjects through `CompositeSubjectFactory` with the pinned
/// defaults (no chart name, automatic house anchor).
///
/// Execute `run_chart_composite` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_chart_composite_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        run_chart_composite_with_profiles(args, store, stdout_is_tty, env_format, globals, profiles)
    })
}

/// Create and emit the midpoint composite of two stored subjects.
///
/// Arguments are the tokens after `composite`. Existing flag/format admission and
/// backend selection precede ordered `-s` then `-S` profile acquisition. The actual
/// composite factory retains its unnamed-chart and automatic-house-anchor defaults;
/// chart construction, warnings and selected rendering use the acquired canonical
/// models without substituting a dated projection or re-reading either profile.
///
/// The borrowed `profiles` packet retains host-path diagnostics in acquisition
/// order, including those from an earlier successful profile if a later stage
/// fails. This body returns the original owned outcome; its outer entry consumes
/// that packet once. No collector borrow spans a service or caller callback.
///
/// # Errors and limits
///
/// Flag, profile-path/UTF-8/schema, host preparation, backend/factory, format,
/// rendering and output errors retain the selected service's existing outcome and
/// exit role; branches that do not reach a service do not introduce its errors.
/// The packet changes neither stdout nor later warning/error bytes and supplies
/// no timezone, astronomical, callback or unsupported-output fallback.
fn run_chart_composite_with_profiles(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    profiles: &crate::profiles::StoredProfiles<'_>,
) -> Outcome {
    let flags = match collect_chart_flags("composite", args) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    let format = match chart_format(&flags, stdout_is_tty, env_format, globals.traceback) {
        Ok(format) => format,
        Err(outcome) => return outcome,
    };
    let backend = match current_backend(globals.traceback) {
        Ok(backend) => backend,
        Err(outcome) => return outcome,
    };
    let first = match cast_stored_subject(
        profiles,
        &backend,
        store,
        flags.profile.as_deref(),
        "composite",
        "-s",
        globals.traceback,
    ) {
        Ok(subject) => subject,
        Err(outcome) => return outcome,
    };
    let second = match cast_stored_subject(
        profiles,
        &backend,
        store,
        flags.subject2.as_deref(),
        "composite",
        "-S",
        globals.traceback,
    ) {
        Ok(subject) => subject,
        Err(outcome) => return outcome,
    };
    let factory =
        match CompositeSubjectFactory::new(&first, &second, None, CompositeHouseAnchor::Auto) {
            Ok(factory) => factory,
            Err(error) => return fail_with(&error, globals.traceback),
        };
    let composite = match factory.midpoint() {
        Ok(composite) => composite,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    let data = match create_composite_chart_data(&composite, &ChartDataOptions::default()) {
        Ok(data) => data,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    let render = match resolve_command_render(&flags.render, globals.traceback) {
        Ok(render) => render,
        Err(outcome) => return outcome,
    };
    emit_chart_data_with_composite(
        &backend,
        &data,
        format,
        flags.envelope,
        flags.output.as_deref(),
        globals,
        (&render, Some(&composite)),
    )
}

/// Parse `--year`/`--month`/`--day` for `return` (month/day default to 1,
/// like the pin); the calendar semantics stay with the core seed.
fn parse_return_seed(flags: &ChartFlags, traceback: bool) -> Result<(i32, u8, u8), Outcome> {
    let year = check_return_year(opt_int(flags.year.as_deref(), "--year", traceback)?)
        .map_err(|detail| Outcome::fail(detail, EXIT_INVALID_INPUT))?;
    let year = i32::try_from(year).map_err(|_| {
        fail_with(
            &KerykeionError::InvalidConfiguration(format!(
                "subject flag \"--year\" expects a year, got {year:?}"
            )),
            traceback,
        )
    })?;
    let month = match opt_int(flags.month.as_deref(), "--month", traceback)? {
        Some(month) => match u8::try_from(month) {
            Ok(month) => month,
            Err(_) => {
                return Err(fail_with(
                    &KerykeionError::InvalidConfiguration(format!(
                        "subject flag \"--month\" expects an integer, got {month:?}"
                    )),
                    traceback,
                ));
            }
        },
        None => 1,
    };
    let day = match opt_int(flags.day.as_deref(), "--day", traceback)? {
        Some(day) => match u8::try_from(day) {
            Ok(day) => day,
            Err(_) => {
                return Err(fail_with(
                    &KerykeionError::InvalidConfiguration(format!(
                        "subject flag \"--day\" expects an integer, got {day:?}"
                    )),
                    traceback,
                ));
            }
        },
        None => 1,
    };
    Ok((year, month, day))
}

/// Run `return` from already-split argv (everything after `return`).
///
/// Mirrors `commands/charts.py::return_chart`: the solar or lunar return
/// for a year (dual wheel), cast for the natal birthplace (offline) unless
/// relocated with `--lat/--lng/--tz`. `--year` is required, `--type`
/// defaults to `Solar` (case-insensitive, like the pin's `_RETURN_TYPES`
/// lookup), and the return is the first one on or after `--month`/`--day`
/// (default January 1st, per `parse_return_seed`). The pin additionally
/// takes `--city --nation` geocoded (`PlanetaryReturnFactory(...,
/// online=True)`); here that arm resolves through the composed GeoNames
/// native Source cache/session and the factory always runs offline, as the help
/// states. A bare `--nation` without `--city` carries no lookup in the pin
/// (the factory takes no nation on the coordinate arm), so it is dropped;
/// an explicit `--online` rides along offline on complete coordinates.
pub(crate) fn run_chart_return(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_chart_return_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Run `return` from already-split argv (everything after `return`).
///
/// Mirrors `commands/charts.py::return_chart`: the solar or lunar return
/// for a year (dual wheel), cast for the natal birthplace (offline) unless
/// relocated with `--lat/--lng/--tz`. `--year` is required, `--type`
/// defaults to `Solar` (case-insensitive, like the pin's `_RETURN_TYPES`
/// lookup), and the return is the first one on or after `--month`/`--day`
/// (default January 1st, per `parse_return_seed`). The pin additionally
/// takes `--city --nation` geocoded (`PlanetaryReturnFactory(...,
/// online=True)`); here that arm resolves through the composed GeoNames
/// native Source cache/session and the factory always runs offline, as the help
/// states. A bare `--nation` without `--city` carries no lookup in the pin
/// (the factory takes no nation on the coordinate arm), so it is dropped;
/// an explicit `--online` rides along offline on complete coordinates.
///
/// Execute `run_chart_return` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_chart_return_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        run_chart_return_with_profiles(args, store, stdout_is_tty, env_format, globals, profiles)
    })
}

/// Create a solar or lunar return dual wheel from the selected natal profile.
///
/// Arguments are the tokens after `return`. Required year/seed admission,
/// case-insensitive Solar/Lunar selection (Solar by default), relocation checks,
/// and format/backend selection precede profile acquisition. The search starts
/// on or after the month/day seed, January 1 by default. Location stays natal
/// unless relocated; coordinate units are degrees. City resolution uses the
/// existing credentialed transport, then the return factory runs offline. A
/// nation alone does not trigger lookup; search and rendering retain their owners.
///
/// The borrowed `profiles` packet retains host-path diagnostics in acquisition
/// order, including those from an earlier successful profile if a later stage
/// fails. This body returns the original owned outcome; its outer entry consumes
/// that packet once. No collector borrow spans a service or caller callback.
///
/// # Errors and limits
///
/// Flag, profile-path/UTF-8/schema, host preparation, backend/factory, format,
/// rendering and output errors retain the selected service's existing outcome and
/// exit role; branches that do not reach a service do not introduce its errors.
/// The packet changes neither stdout nor later warning/error bytes and supplies
/// no timezone, astronomical, callback or unsupported-output fallback.
fn run_chart_return_with_profiles(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    profiles: &crate::profiles::StoredProfiles<'_>,
) -> Outcome {
    let flags = match collect_chart_flags("return", args) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    let (year, month, day) = match parse_return_seed(&flags, globals.traceback) {
        Ok(seed) => seed,
        Err(outcome) => return outcome,
    };
    // Case-insensitive canonical `--type`, like the pin's `_choose` over
    // `_RETURN_TYPES` (`Solar` default, verbatim `--type must be ...` refusal).
    let return_type = match choose(flags.return_type.as_deref(), &["Solar", "Lunar"], "type") {
        Ok(return_type) => return_type.unwrap_or_else(|| "Solar".to_owned()),
        Err(error) => return fail_with(&error, globals.traceback),
    };
    let relocated = match check_relocation(&flags, "return") {
        Ok(relocated) => relocated,
        Err(outcome) => return outcome,
    };
    let format = match chart_format(&flags, stdout_is_tty, env_format, globals.traceback) {
        Ok(format) => format,
        Err(outcome) => return outcome,
    };
    let backend = match current_backend(globals.traceback) {
        Ok(backend) => backend,
        Err(outcome) => return outcome,
    };
    let natal = match cast_stored_subject(
        profiles,
        &backend,
        store,
        flags.profile.as_deref(),
        "return",
        "-s",
        globals.traceback,
    ) {
        Ok(subject) => subject,
        Err(outcome) => return outcome,
    };
    if let Err(outcome) = reject_chart_online_exclusion(&flags, globals.traceback) {
        return outcome;
    }
    // A `--city` place resolves through the native Source session; the
    // pin geocodes it inside `PlanetaryReturnFactory`. Otherwise the
    // relocated coordinates or the natal birthplace stand, and the factory
    // always runs offline. `--nation` without `--city` takes no lookup in
    // the pin (the coordinate arm takes no nation), so only the city arm
    // keeps the labels. Empty-string filtering stays downstream in
    // `resolve_online_location`, like the `natal` path.
    let city_given = flags.city.is_some();
    let (lat, lng, tz) = if relocated {
        let lat = match parse_number(flags.lat.as_deref().unwrap_or_default(), "--lat") {
            Ok(value) => value,
            Err(error) => return fail_with(&error, globals.traceback),
        };
        let lng = match parse_number(flags.lng.as_deref().unwrap_or_default(), "--lng") {
            Ok(value) => value,
            Err(error) => return fail_with(&error, globals.traceback),
        };
        (lat, lng, flags.tz.clone().unwrap_or_default())
    } else if city_given {
        let (city_lat, city_lng, city_tz) = match resolve_chart_city_with_warning_output(
            flags.city.as_deref().unwrap_or_default(),
            flags.nation.as_deref(),
            globals.traceback,
            profiles.warning_output(),
        ) {
            Ok(resolved) => resolved,
            Err(outcome) => return outcome,
        };
        (city_lat, city_lng, city_tz)
    } else {
        (natal.lat, natal.lng, natal.tz_str.clone())
    };
    if tz.is_empty() {
        return Outcome::fail(
            "return needs the return-chart location: pass --lat/--lng/--tz (or -s a profile with coordinates), or --city (geocoded).",
            EXIT_INVALID_INPUT,
        );
    }
    let (city_label, nation_label) = if city_given {
        (flags.city.clone(), flags.nation.clone())
    } else {
        (None, None)
    };
    let factory = match ReturnFactory::new(
        natal.clone(),
        ReturnLocation {
            lat,
            lng,
            tz_str: tz,
            city: city_label,
            nation: nation_label,
            altitude: None,
        },
        false,
        ReturnOptions::default(),
    ) {
        Ok(factory) => factory,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    let mut return_subject =
        match factory.next_return_from_date(&backend, year, month, day, &return_type, false) {
            Ok(subject) => subject,
            Err(error) => return fail_with(&error, globals.traceback),
        };
    crate::subject_presentation::recast(&backend, &mut return_subject.subject);
    let data =
        match create_return_chart_data(&natal, &return_subject, &ChartDataOptions::with_defaults())
        {
            Ok(data) => data,
            Err(error) => return fail_with(&error, globals.traceback),
        };
    let render = match resolve_command_render(&flags.render, globals.traceback) {
        Ok(render) => render,
        Err(outcome) => return outcome,
    };
    emit_chart_data(
        &backend,
        &data,
        format,
        flags.envelope,
        flags.output.as_deref(),
        globals,
        &render,
    )
}

/// Run `progression` from already-split argv (everything after
/// `progression`).
///
/// Mirrors `commands/charts.py::progression`: the secondary progression to
/// a target year (dual wheel) through `compute_progressed_subject` (the
/// pinned `SecondaryProgressionFactory.compute` path).
pub(crate) fn run_chart_progression(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_chart_progression_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Run `progression` from already-split argv (everything after
/// `progression`).
///
/// Mirrors `commands/charts.py::progression`: the secondary progression to
/// a target year (dual wheel) through `compute_progressed_subject` (the
/// pinned `SecondaryProgressionFactory.compute` path).
///
/// Execute `run_chart_progression` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_chart_progression_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        run_chart_progression_with_profiles(
            args,
            store,
            stdout_is_tty,
            env_format,
            globals,
            profiles,
        )
    })
}

/// Create and emit a secondary-progression dual wheel for a target year.
///
/// Arguments are the tokens after `progression`. Required target-year integer
/// admission, format selection and backend selection precede the natal profile.
/// The existing progressed-subject calculator owns the date/rate/geometry policy;
/// the resulting natal/progressed models enter the original chart-data factory
/// and warning/render/output funnel without a second profile materialization.
///
/// The borrowed `profiles` packet retains host-path diagnostics in acquisition
/// order, including those from an earlier successful profile if a later stage
/// fails. This body returns the original owned outcome; its outer entry consumes
/// that packet once. No collector borrow spans a service or caller callback.
///
/// # Errors and limits
///
/// Flag, profile-path/UTF-8/schema, host preparation, backend/factory, format,
/// rendering and output errors retain the selected service's existing outcome and
/// exit role; branches that do not reach a service do not introduce its errors.
/// The packet changes neither stdout nor later warning/error bytes and supplies
/// no timezone, astronomical, callback or unsupported-output fallback.
fn run_chart_progression_with_profiles(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    profiles: &crate::profiles::StoredProfiles<'_>,
) -> Outcome {
    let flags = match collect_chart_flags("progression", args) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    let target_year = match opt_int(
        flags.target_year.as_deref(),
        "--target-year",
        globals.traceback,
    )
    .and_then(|year| {
        check_progression_target(year).map_err(|detail| Outcome::fail(detail, EXIT_INVALID_INPUT))
    }) {
        Ok(year) => year,
        Err(outcome) => return outcome,
    };
    let target_year = match i32::try_from(target_year) {
        Ok(year) => year,
        Err(_) => {
            return fail_with(
                &KerykeionError::InvalidConfiguration(format!(
                    "subject flag \"--target-year\" expects a year, got {target_year:?}"
                )),
                globals.traceback,
            );
        }
    };
    let format = match chart_format(&flags, stdout_is_tty, env_format, globals.traceback) {
        Ok(format) => format,
        Err(outcome) => return outcome,
    };
    let backend = match current_backend(globals.traceback) {
        Ok(backend) => backend,
        Err(outcome) => return outcome,
    };
    let natal = match cast_stored_subject(
        profiles,
        &backend,
        store,
        flags.profile.as_deref(),
        "progression",
        "-s",
        globals.traceback,
    ) {
        Ok(subject) => subject,
        Err(outcome) => return outcome,
    };
    let progressed =
        match compute_progressed_subject(&backend, &natal, None, Some(target_year), None) {
            Ok(subject) => subject,
            Err(error) => return fail_with(&error, globals.traceback),
        };
    let data = match create_progression_chart_data(
        &natal,
        &progressed,
        &ChartDataOptions::with_defaults(),
    ) {
        Ok(data) => data,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    let render = match resolve_command_render(&flags.render, globals.traceback) {
        Ok(render) => render,
        Err(outcome) => return outcome,
    };
    emit_chart_data(
        &backend,
        &data,
        format,
        flags.envelope,
        flags.output.as_deref(),
        globals,
        &render,
    )
}

/// Strip the root-level switches (`app.py`: `--traceback` and
/// `--warnings-as-errors` live on the root parser, ahead of the command).
/// Unique long-option abbreviations are accepted before the command. Boolean
/// actions reject explicit values with the original usage-error diagnostic.
/// Stop at the first command/other token; its arguments remain unchanged.
pub(crate) fn strip_global_flags(argv: &[String]) -> Result<(GlobalFlags, Vec<String>), Outcome> {
    let mut globals = GlobalFlags::default();
    let mut prefix = 0;
    for token in argv {
        let Some(flag) = root_switch_name(token) else {
            break;
        };
        if let Some((_, value)) = token.split_once('=') {
            return Err(Outcome::fail(
                &format!(
                    "argument {flag}: ignored explicit argument {}",
                    py_repr(value)
                ),
                EXIT_USAGE,
            ));
        }
        match flag {
            "--traceback" => globals.traceback = true,
            "--warnings-as-errors" => globals.warnings_as_errors = true,
            _ => unreachable!("root switch declaration is exhaustive"),
        }
        prefix += 1;
    }
    Ok((globals, argv[prefix..].to_vec()))
}

/// Resolve an exact root boolean switch or its unique long-option prefix.
/// An optional `=value` does not affect recognition; its rejection belongs to
/// the root parser before dispatch. Bare `--` and foreign options stay unknown.
pub(crate) fn root_switch_name(token: &str) -> Option<&'static str> {
    let name = token.split_once('=').map_or(token, |(name, _)| name);
    if name.len() <= 2 || !name.starts_with("--") {
        return None;
    }
    ["--traceback", "--warnings-as-errors"]
        .into_iter()
        .find(|candidate| candidate.starts_with(name))
}

/// Keep the original private test entry on the same no-writer continuation.
#[cfg(test)]
fn resolve_chart_city(
    city: &str,
    nation: Option<&str>,
    traceback: bool,
) -> Result<(f64, f64, String), Outcome> {
    resolve_chart_city_with_warning_output(city, nation, traceback, None)
}

#[cfg(test)]
mod lazy_render_tests {
    use super::*;

    fn warned_chart() -> ChartData {
        let mut subject: Subject = serde_json::from_str(include_str!(
            "../../../../validation/references/reference-chartdata/first_subject.json"
        ))
        .unwrap();
        subject
            .ephemeris_warnings
            .push(kerykeion_core::foundation::models::EphemerisWarning {
                code: "synthetic".into(),
                point_name: "Sun".into(),
                body_id: 0,
                requested_jd: subject.julian_day,
                message: "synthetic chart warning".into(),
                coverage_start_jd: None,
                coverage_end_jd: None,
            });
        kerykeion_core::subjects::chart_data::create_natal_chart_data(
            &subject,
            &ChartDataOptions::default(),
        )
        .unwrap()
    }

    #[test]
    fn invalid_envelope_precedes_chart_services_and_warning_funnel() {
        let data = warned_chart();
        let backend =
            CliBackend::select(kerykeion_core::backend::engine_selection::EngineKind::LibEphemeris)
                .unwrap();
        let outcome = emit_chart_data(
            &backend,
            &data,
            "text",
            true,
            None,
            GlobalFlags {
                warnings_as_errors: true,
                traceback: false,
            },
            &ResolvedRender::default(),
        );
        assert_eq!(outcome.code, EXIT_INVALID_INPUT);
        assert!(outcome.stdout.is_empty());
        assert!(outcome.stderr.contains("--envelope wraps"));
        assert!(!outcome.stderr.contains("synthetic chart warning"));
        assert!(outcome.stderr.contains("not 'text'."));
    }

    #[test]
    fn selected_services_defer_drawer_settings_and_keep_render_warning_precedence() {
        let data = warned_chart();
        let backend =
            CliBackend::select(kerykeion_core::backend::engine_selection::EngineKind::LibEphemeris)
                .unwrap();
        let render = ResolvedRender {
            settings: Some(crate::ChartSettingsOverlay {
                path: "unused-chart-settings".into(),
                sections: vec![(
                    "colors_settings".into(),
                    crate::render_options::raw_settings::RawJson::Null,
                )],
            }),
            ..ResolvedRender::default()
        };
        assert!(render.drawer_options().is_err());
        for format in ["json", "xml"] {
            let outcome = emit_chart_data(
                &backend,
                &data,
                format,
                false,
                None,
                GlobalFlags::default(),
                &render,
            );
            assert_eq!(outcome.code, 0, "{}", outcome.stderr);
            assert!(!outcome.stdout.is_empty());
            assert!(outcome.stdout.ends_with('\n'));
            assert!(outcome.stderr.contains("synthetic chart warning"));
        }
        for warnings_as_errors in [false, true] {
            let outcome = emit_chart_data(
                &backend,
                &data,
                "svg",
                false,
                None,
                GlobalFlags {
                    warnings_as_errors,
                    traceback: false,
                },
                &render,
            );
            assert_eq!(outcome.code, if warnings_as_errors { 9 } else { 4 });
            assert!(outcome.stdout.is_empty());
            assert!(outcome.stderr.contains("synthetic chart warning"));
            assert!(outcome.stderr.contains("kerykeion: error:"));
        }
    }
}

#[cfg(test)]
mod online_place_tests {
    use super::*;
    use std::{
        ffi::OsString,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };

    /// Required online place fields fail with Kerykeion's own messages before HTTP.
    #[test]
    fn online_place_guards_keep_kerykeion_errors() {
        struct Environment {
            accounts: Arc<AtomicUsize>,
        }
        impl crate::invocation_services::CommandEnvironment for Environment {
            fn var_os(&self, key: &str) -> Option<OsString> {
                match key {
                    "KERYKEION_BACKEND" => Some("native".into()),
                    "KERYKEION_EPHE_PATH" => Some(std::env::temp_dir().into_os_string()),
                    "PYTHONTZPATH" => Some(OsString::new()),
                    _ => None,
                }
            }
            fn account_home(
                &self,
                name: Option<&str>,
            ) -> std::result::Result<Option<OsString>, kerykeion_core::platform_home::HomeError>
            {
                assert_eq!(name, None);
                self.accounts.fetch_add(1, Ordering::Relaxed);
                Ok(None)
            }
        }
        struct NoClock;
        impl crate::invocation_services::CommandClock for NoClock {
            fn now_utc(&self) -> chrono::DateTime<chrono::Utc> {
                panic!("lookup must precede clock")
            }
        }
        let accounts = Arc::new(AtomicUsize::new(0));
        let services = Arc::new(crate::invocation_services::CommandServices {
            environment: Some(Arc::new(Environment {
                accounts: accounts.clone(),
            })),
            clock: Some(Arc::new(NoClock)),
            ..Default::default()
        });
        crate::invocation_services::with_services(services, || {
            for (city, nation, message) in [
                (
                    "",
                    None,
                    "You need to set the city if you want to use the online mode!",
                ),
                (
                    "",
                    Some("GB"),
                    "You need to set the city if you want to use the online mode!",
                ),
                (
                    "Owned",
                    None,
                    "You need to set the nation if you want to use the online mode!",
                ),
                (
                    "Owned",
                    Some(""),
                    "You need to set the nation if you want to use the online mode!",
                ),
            ] {
                for traceback in [false, true] {
                    let outcome = resolve_chart_city(city, nation, traceback).unwrap_err();
                    assert_eq!(outcome.code, crate::EXIT_KERYKEION, "{}", outcome.stderr);
                    if traceback {
                        assert!(
                            outcome
                                .stderr
                                .ends_with(&format!("KerykeionException: {message}\n")),
                            "{}",
                            outcome.stderr
                        );
                    } else {
                        assert_eq!(outcome.stderr, format!("kerykeion: error: {message}\n"));
                    }
                    assert!(outcome.stdout.is_empty());
                    assert_eq!(accounts.load(Ordering::Relaxed), 0);
                }
            }
        });
    }
}
