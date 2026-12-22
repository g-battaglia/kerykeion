//! Internal cli cmd subject implementation.

mod readers;

use crate::{
    BirthData, BirthFlags, CommandGroup, EXIT_INVALID_INPUT, EXIT_USAGE, EmitOpts, GlobalFlags,
    KerykeionError, Outcome, Path, ProfileRecipe, RenderRefusal, SavedProfile, StoredProfile,
    SubjectReadFlags, VerifySummary, apply_frame, close_matches, collect_flags,
    ensure_trailing_newline, envelope_refusal, fail_with, group_help, overlay_natal_inline,
    parse_date, parse_time, read_profile_text, recipe_geonames_fields, resolve_command_render,
    resolve_format, resolve_profile_path, resolve_store, resolve_subject_place, run_subject_save,
    saved_profile_input, seed_inline_recipe, svg_refusal, version_line, xml_refusal,
};

/// The effective inline flags after `--set`: recipe slots seeded from the
/// flags, overridden by `--set`, written back so the existing inline
/// parse/emit code runs unchanged (every error text stays byte-identical).
///
/// Numbers round-trip through their shortest display (`41.9` → `41.9`);
/// point lists re-resolve identically through the comma-list branch. The
/// city/online/nation slots ride along verbatim (the place merge in
/// [`resolve_subject_place`] consumes them straight off the effective
/// flags); DST/custom-ayanamsa and credential/cache slots are NOT
/// flags: [`apply_inline_recipe_extras`] consumes them straight off the
/// recipe. `is_now` drops the moment slots (`--set date=` on `now` is
/// ignored, like the pin's `_kwargs_for` dropping birth-only keys for the
/// current-moment factory).
fn effective_birth_flags(flags: &BirthFlags, recipe: &ProfileRecipe, is_now: bool) -> BirthFlags {
    let mut effective = BirthFlags {
        name: recipe.name.clone(),
        tz: recipe.tz_str.clone(),
        city: recipe.city.clone(),
        nation: recipe.nation.clone(),
        online: recipe.online,
        offline: flags.offline,
        zodiac: recipe.zodiac_type.clone(),
        sidereal_mode: recipe.sidereal_mode.clone(),
        houses: recipe.houses_system_identifier.clone(),
        perspective: recipe.perspective_type.clone(),
        profile: flags.profile.clone(),
        format: flags.format.clone(),
        output: flags.output.clone(),
        envelope: flags.envelope,
        render: flags.render.clone(),
        ..BirthFlags::default()
    };
    if !is_now {
        effective.date = recipe.date.clone();
        effective.time = recipe.time.clone();
        effective.seconds = recipe.seconds.map(|seconds| seconds.to_string());
    }
    effective.lat = recipe.lat.map(|lat| lat.to_string());
    effective.lng = recipe.lng.map(|lng| lng.to_string());
    effective.altitude = recipe.altitude.map(|altitude| altitude.to_string());
    effective.points = recipe.active_points.clone().map(|points| points.join(","));
    effective.fixed_stars = recipe
        .active_fixed_stars
        .clone()
        .map(|stars| stars.join(","));
    effective
}

/// Consume the non-flag recipe slots onto inline `natal`/`now` `BirthData`,
/// after the frame was applied from the effective flags.
///
/// Toggle defaults follow the factory (`calculate_lunar_phase=True`, the
/// rest `False`), like the pin's merged recipe omitting them. Gauquelin
/// and local space thread through `BirthData.calculate_gauquelin` /
/// `BirthData.calculate_local_space` into the local-space and Gauquelin enrichments, like
/// the pin running them through the factory. Nutation threads through
/// `BirthData.calculate_nutation` since the ECL_NUT serving slice. The city/online merge already ran in
/// [`resolve_subject_place`]; the city-plus-coordinates guard below repeats
/// the pinned text verbatim as defense (inline commands reaching here
/// always carry the merged place). `nation`, `is_dst`, the custom-ayanamsa
/// pair and the GeoNames credentials ride the data like the pin's factory
/// kwargs. `mode`/`iso_utc_time` are ignored (the moment mode is
/// forced to birth/current, like the pin overwriting `mode` and
/// `_kwargs_for` dropping the ISO key).
fn apply_inline_recipe_extras(
    data: &mut BirthData,
    recipe: &ProfileRecipe,
) -> Result<(), KerykeionError> {
    data.calculate_lunar_phase = recipe.calculate_lunar_phase.unwrap_or(true);
    data.calculate_dignities = recipe.calculate_dignities.unwrap_or(false);
    data.calculate_nakshatra = recipe.calculate_nakshatra.unwrap_or(false);
    data.calculate_nutation = recipe.calculate_nutation.unwrap_or(false);
    data.calculate_gauquelin = recipe.calculate_gauquelin.unwrap_or(false);
    data.calculate_local_space = recipe.calculate_local_space.unwrap_or(false);
    if recipe.city.is_some()
        && (recipe.lat.is_some() || recipe.lng.is_some() || recipe.tz_str.is_some())
    {
        return Err(KerykeionError::InvalidConfiguration(
            "pass either --city or --lat/--lng/--tz, not both: mixing them silently picks one place and drops the other.".to_owned(),
        ));
    }
    data.nation = recipe.nation.clone();
    data.is_dst = recipe.is_dst;
    data.custom_ayanamsa_t0 = recipe.custom_ayanamsa_t0;
    data.custom_ayanamsa_ayan_t0 = recipe.custom_ayanamsa_ayan_t0;
    let (geonames_username, cache_expire_after_days) = recipe_geonames_fields(recipe);
    data.geonames_username = geonames_username;
    data.cache_expire_after_days = cache_expire_after_days;
    data.suppress_geonames_warning = true;
    Ok(())
}

/// Run `natal -s PROFILE` from parsed flags: the stored recipe merged with
/// the inline overrides, the pinned
/// `subject_resolver.resolve_subject(_subject_from(locals()), profile)` path.
///
/// Profile, file and recipe problems are invalid input (exit 4), like the
/// pinned `OSError`/`ValidationError` arms; emission (text/json/xml/svg,
/// envelope, exit roles) is the inline `natal` path.
///
/// Execute `run_natal_stored` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_natal_stored(
    spec: &str,
    flags: &BirthFlags,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    store_override: Option<&Path>,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    let format = match resolve_format(
        flags.format.as_deref(),
        flags.output.as_deref(),
        env_format,
        stdout_is_tty,
    ) {
        Ok(format) => format,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    let store = match resolve_store(store_override, globals.traceback) {
        Ok(store) => store,
        Err(outcome) => return outcome,
    };
    let path = match resolve_profile_path(&store, spec) {
        Ok(path) => path,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    let mut profile = match load_profile_document(&path) {
        Ok(profile) => profile,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    if let Err(error) = overlay_natal_inline(&mut profile.input, flags) {
        return fail_with(&error, globals.traceback);
    }
    // Source app.run validates render opts before invoking the natal handler.
    // Select only the scoped complete offline current/birth arms through the existing
    // value-only place owner; other mode/merge domains retain their prior route.
    let host_dispatch = (profile.input.mode.as_deref() == Some("current")
        || crate::profiles::recipe_uses_birth(&profile.input))
        && profile.input.lat.is_some()
        && profile.input.lng.is_some()
        && profile
            .input
            .tz_str
            .as_deref()
            .is_some_and(|key| !key.is_empty())
        && crate::merge_place_inputs(
            profile.input.city.clone(),
            profile.input.nation.clone(),
            profile.input.lat,
            profile.input.lng,
            profile.input.tz_str.clone(),
            if flags.offline {
                Some(false)
            } else {
                flags.online.or(profile.input.online)
            },
            flags.offline,
        )
        .is_ok_and(|place| !place.online);
    let early_render = if host_dispatch {
        match resolve_command_render(&flags.render, globals.traceback) {
            Ok(render) => Some(render),
            Err(outcome) => return outcome,
        }
    } else {
        None
    };
    let mut context = crate::profiles::HostProfileContext::default();
    let data = match match warning_output {
        Some(output) => crate::profiles::recipe_to_birth_data_host_with_warning_output(
            spec,
            &mut profile.input,
            flags.online,
            flags.offline,
            &mut context,
            Some(output),
        ),
        None => crate::profiles::recipe_to_birth_data_host(
            spec,
            &mut profile.input,
            flags.online,
            flags.offline,
            &mut context,
        ),
    } {
        Ok(data) => data,
        Err(error) => {
            return context.forward(error.into_outcome(globals.traceback));
        }
    };
    let render = match early_render {
        Some(render) => render,
        None => match resolve_command_render(&flags.render, globals.traceback) {
            Ok(render) => render,
            Err(outcome) => return context.forward(outcome),
        },
    };
    crate::output::cast_profile_and_emit(
        &data,
        format,
        flags.output.as_deref(),
        EmitOpts {
            envelope: flags.envelope,
            warnings_as_errors: globals.warnings_as_errors,
            traceback: globals.traceback,
        },
        &render,
        &context,
        warning_output,
    )
}

/// Run `natal` from already-split argv (everything after `natal`).
///
/// Both pinned arms of `resolve_subject(_subject_from(locals()), profile)`:
/// `-s PROFILE` merges the stored recipe with the inline overrides
/// (`run_natal_stored`), otherwise the inline flags seed the recipe directly
/// below. Birth uses the configured Source host constructor after the dispatcher
/// render gate and date/time/place/extras/frame stages, with online inferred from
/// missing coordinates unless stated. ISO retains its existing location prefix,
/// shared host converter, observed offset and round-trip guard before the frame.
/// Both modes carry native Source-cache ownership to every actual lookup.
pub(crate) fn run_natal(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    store_override: Option<&Path>,
) -> Outcome {
    run_natal_with_warning_output(
        args,
        stdout_is_tty,
        env_format,
        globals,
        store_override,
        None,
    )
}

/// Run `natal` from already-split argv (everything after `natal`).
///
/// Both pinned arms of `resolve_subject(_subject_from(locals()), profile)`:
/// `-s PROFILE` merges the stored recipe with the inline overrides
/// (`run_natal_stored`), otherwise the inline flags seed the recipe directly
/// below. Birth uses the configured Source host constructor after the dispatcher
/// render gate and date/time/place/extras/frame stages, with online inferred from
/// missing coordinates unless stated. ISO retains its existing location prefix,
/// shared host converter, observed offset and round-trip guard before the frame.
/// Both modes carry native Source-cache ownership to every actual lookup.
///
/// Execute `run_natal` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_natal_with_warning_output(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    store_override: Option<&Path>,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    // Birth mode needs both halves of the moment, like `materialize`: the
    // factory would otherwise fill the time from "now", making a date-only
    // natal nondeterministic.
    let flags = match collect_flags("natal", args, false) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    if let Some(spec) = flags.profile.clone() {
        return run_natal_stored(
            &spec,
            &flags,
            stdout_is_tty,
            env_format,
            globals,
            store_override,
            warning_output,
        );
    }
    // Inline flags → recipe → effective flags: `--with`/`--without`/`--set`
    // fold into the recipe first (pin order), then the existing inline
    // parse/emit code runs over the effective values.
    let recipe = match seed_inline_recipe(&flags) {
        Ok(recipe) => recipe,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    let render = match resolve_command_render(&flags.render, globals.traceback) {
        Ok(render) => render,
        Err(outcome) => return outcome,
    };
    // The ISO-UTC arm converts the instant to the zone wall clock first
    // (the pinned `from_iso_utc_time` prefix); `--seconds` has no
    // spelling there and is ignored, like the pin dropping birth-only keys.
    if recipe.mode.as_deref() == Some("iso_utc") {
        let iso_raw = recipe.iso_utc_time.clone().unwrap_or_default();
        let (place, format) = match resolve_subject_place(
            "natal",
            &effective_birth_flags(&flags, &recipe, false),
            stdout_is_tty,
            env_format,
            globals.traceback,
        ) {
            Ok(resolved) => resolved,
            Err(outcome) => return outcome,
        };
        let mut context = crate::profiles::HostProfileContext::default();
        let flags = effective_birth_flags(&flags, &recipe, false);
        let mut data = BirthData {
            name: flags.name.clone().unwrap_or_else(|| "Now".to_owned()),
            lat: place.lat,
            lng: place.lng,
            tz_str: place.tz_str,
            city: place.city,
            nation: place.nation,
            online: place.online,
            ..BirthData::default()
        };
        if let Err(error) = apply_inline_recipe_extras(&mut data, &recipe) {
            return context.forward(fail_with(&error, globals.traceback));
        }
        data = match match warning_output {
            Some(output) => context.iso_recipe_with_warning_output(&iso_raw, data, Some(output)),
            None => context.iso_recipe(&iso_raw, data),
        } {
            Ok(data) => data,
            Err(error) => {
                return context.forward(crate::profiles::host_profile_failure(
                    error,
                    globals.traceback,
                ));
            }
        };
        if let Err(error) = apply_frame(&flags, &mut data) {
            return context.forward(fail_with(&error, globals.traceback));
        }
        // The ISO factory accepts neither birth-only fold nor cache-day input.
        data.is_dst = None;
        data.cache_expire_after_days = None;
        return crate::output::cast_profile_and_emit(
            &data,
            format,
            flags.output.as_deref(),
            EmitOpts {
                envelope: flags.envelope,
                warnings_as_errors: globals.warnings_as_errors,
                traceback: globals.traceback,
            },
            &render,
            &context,
            warning_output,
        );
    }
    let flags = effective_birth_flags(&flags, &recipe, false);
    let date_raw = match flags.date.as_deref() {
        Some(date) => date,
        None => {
            return Outcome::fail(
                crate::call::cli_validation::MISSING_BIRTH_DATE,
                EXIT_INVALID_INPUT,
            );
        }
    };
    let time_raw = match flags.time.as_deref() {
        Some(time) => time,
        None => {
            return Outcome::fail(
                "birth mode needs --time (HH:MM[:SS]); a natal chart requires a birth time",
                EXIT_INVALID_INPUT,
            );
        }
    };
    let (year, month, day) = match parse_date(date_raw) {
        Ok(parts) => parts,
        Err(message) => return crate::help::fail_value_error(&message, globals.traceback),
    };
    let (hour, minute, parsed_seconds) = match parse_time(time_raw) {
        Ok(parts) => parts,
        Err(message) => return crate::help::fail_value_error(&message, globals.traceback),
    };
    let seconds: u32 = match flags.seconds.as_deref() {
        Some(raw) => match raw.parse::<u32>() {
            Ok(value) if value <= 59 => value,
            _ => {
                return Outcome::fail(
                    &format!("seconds out of range in {raw:?}"),
                    EXIT_INVALID_INPUT,
                );
            }
        },
        None => parsed_seconds,
    };

    let (place, format) = match resolve_subject_place(
        "natal",
        &flags,
        stdout_is_tty,
        env_format,
        globals.traceback,
    ) {
        Ok(resolved) => resolved,
        Err(outcome) => return outcome,
    };

    #[allow(clippy::cast_possible_truncation)]
    let mut data = BirthData {
        name: flags.name.clone().unwrap_or_else(|| "Now".to_owned()),
        year: Some(year),
        month: Some(month as i32),
        day: Some(day as i32),
        hour: Some(hour as i32),
        minute: Some(minute as i32),
        seconds: seconds as u8,
        lat: place.lat,
        lng: place.lng,
        tz_str: place.tz_str,
        city: place.city,
        nation: place.nation,
        online: place.online,
        ..BirthData::default()
    };
    // The place merge already ran in `resolve_subject_place` (pin order:
    // merge-then-materialize); toggles ride the data the factory would take.
    if let Err(error) = apply_inline_recipe_extras(&mut data, &recipe) {
        return fail_with(&error, globals.traceback);
    }
    if let Err(error) = apply_frame(&flags, &mut data) {
        return fail_with(&error, globals.traceback);
    }
    let context =
        crate::profiles::HostProfileContext::civil(crate::invocation_services::timezone_paths())
            .with_source_cache_days(recipe.cache_expire_after_days);
    crate::output::cast_profile_and_emit(
        &data,
        format,
        flags.output.as_deref(),
        EmitOpts {
            envelope: flags.envelope,
            warnings_as_errors: globals.warnings_as_errors,
            traceback: globals.traceback,
        },
        &render,
        &context,
        warning_output,
    )
}

/// Run `now` from already-split argv (everything after `now`).
///
/// Source mode_override=current drops moment keys. Complete offline inputs use
/// the shared current host preparation/context and observed-offset executor after
/// the existing dispatcher render-option gate. Other shapes retain the legacy
/// route. No clock, timezone or renderer policy is implemented here.
pub(crate) fn run_now(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_now_with_warning_output(args, stdout_is_tty, env_format, globals, None)
}

/// Run `now` from already-split argv (everything after `now`).
///
/// Source mode_override=current drops moment keys. Complete offline inputs use
/// the shared current host preparation/context and observed-offset executor after
/// the existing dispatcher render-option gate. Other shapes retain the legacy
/// route. No clock, timezone or renderer policy is implemented here.
///
/// Execute `run_now` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_now_with_warning_output(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    let flags = match collect_flags("now", args, true) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    // Same recipe fold as `natal`; the moment slots stay dropped (the pinned
    // `_kwargs_for` parity for the current-moment factory).
    let recipe = match seed_inline_recipe(&flags) {
        Ok(recipe) => recipe,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    let render = match resolve_command_render(&flags.render, globals.traceback) {
        Ok(render) => render,
        Err(outcome) => return outcome,
    };
    let flags = effective_birth_flags(&flags, &recipe, true);
    let (place, format) =
        match resolve_subject_place("now", &flags, stdout_is_tty, env_format, globals.traceback) {
            Ok(resolved) => resolved,
            Err(outcome) => return outcome,
        };

    let data = BirthData {
        name: flags.name.clone().unwrap_or_else(|| "Now".to_owned()),
        lat: place.lat,
        lng: place.lng,
        tz_str: place.tz_str,
        city: place.city,
        nation: place.nation,
        online: place.online,
        ..BirthData::default()
    };
    let mut context = crate::profiles::HostProfileContext::default();
    let data = match match warning_output {
        Some(output) => {
            context.current_recipe_with_warning_output("now", &recipe, data, Some(output))
        }
        None => context.current_recipe("now", &recipe, data),
    } {
        Ok(data) => data,
        Err(error) => {
            return context.forward(crate::profiles::host_profile_failure(
                error,
                globals.traceback,
            ));
        }
    };
    crate::output::cast_profile_and_emit(
        &data,
        format,
        flags.output.as_deref(),
        EmitOpts {
            envelope: flags.envelope,
            warnings_as_errors: globals.warnings_as_errors,
            traceback: globals.traceback,
        },
        &render,
        &context,
        warning_output,
    )
}

/// Read and schema-check a stored profile file, the pinned `profiles.load`
/// way: unknown envelope keys are ignored (a file written by another
/// version still loads), unknown `input` keys are refused (the pinned
/// `extra="forbid"`), and a wrong-typed recipe is invalid input. A missing
/// `name`/`input` is refused here too (the pin's `Field required`), and a
/// non-UTF-8 file is unreadable on both sides (the pin's
/// `UnicodeDecodeError` is a `ValueError`→4 arm, projected by the shared
/// strict UTF-8 reader before schema validation).
fn load_profile_document(path: &Path) -> Result<StoredProfile, KerykeionError> {
    let text = read_profile_text(path)?;
    crate::profile_schema::parse(&text)
}

/// Consume one reader token; `with_output` is false for `list` (the pin
/// takes no `-o` there).
fn take_subject_read_flag(
    args: &[String],
    index: &mut usize,
    flags: &mut SubjectReadFlags,
    positional: &mut Option<String>,
    sub: &str,
    with_output: bool,
) -> Result<bool, Outcome> {
    let token = args[*index].clone();
    let (flag, inline_value) = match token.split_once('=') {
        Some((flag, value)) if flag.starts_with("--") => (flag.to_owned(), Some(value.to_owned())),
        _ => (token.clone(), None),
    };
    if flag == "-h" || flag == "--help" {
        return Err(Outcome::ok(subject_help(sub), String::new()));
    }
    if flag == "-V" || flag == "--version" {
        return Err(Outcome::ok(version_line(), String::new()));
    }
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
    let slot: &mut Option<String> = match flag.as_str() {
        "-f" | "--format" => &mut flags.format,
        "-o" | "--output" if with_output => &mut flags.output,
        _ if flag.starts_with("--") => {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `kerykeion subject {sub} --help`."),
                EXIT_USAGE,
            ));
        }
        _ if flag.starts_with('-') && flag.len() > 1 => {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `kerykeion subject {sub} --help`."),
                EXIT_USAGE,
            ));
        }
        _ => {
            if positional.is_some() {
                return Err(Outcome::fail(
                    &format!("unexpected argument {flag}; see `kerykeion subject {sub} --help`."),
                    EXIT_USAGE,
                ));
            }
            *positional = Some(flag);
            return Ok(true);
        }
    };
    let value = match inline_value {
        Some(value) => value,
        None => {
            *index += 1;
            if *index >= args.len() {
                return Err(Outcome::fail(
                    &format!("{flag} needs a value; see `kerykeion subject {sub} --help`."),
                    EXIT_USAGE,
                ));
            }
            args[*index].clone()
        }
    };
    *slot = Some(value);
    Ok(true)
}

fn collect_subject_read_flags(
    sub: &str,
    args: &[String],
    with_output: bool,
) -> Result<(SubjectReadFlags, Option<String>), Outcome> {
    let mut flags = SubjectReadFlags::default();
    let mut positional: Option<String> = None;
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--" {
            positional = args.get(index + 1).cloned();
            break;
        }
        match take_subject_read_flag(
            args,
            &mut index,
            &mut flags,
            &mut positional,
            sub,
            with_output,
        ) {
            Ok(_) => {}
            Err(early) => return Err(early),
        }
        index += 1;
    }
    Ok((flags, positional))
}

/// Render a loaded profile, the pinned `show` way: the full `Profile`
/// document (`kerykeion_profile`, `name`, `input`, `meta`) as indented JSON
/// in field order, for both `text` (no report generator claims a profile,
/// so `render_text` falls back to the JSON dump) and `json`. The text branch
/// retains the application-import effect before the rejected report attempt;
/// plain JSON does not import the application. `xml` names
/// the pinned `to_context` refusal and `svg` the chart-model refusal.
fn render_profile_document(
    profile: &StoredProfile,
    format: &str,
    envelope: bool,
) -> Result<String, RenderRefusal> {
    if envelope && format != "json" {
        return Err(envelope_refusal(format));
    }
    let document = SavedProfile {
        kerykeion_profile: profile.kerykeion_profile,
        name: profile.name.clone(),
        input: saved_profile_input(&profile.input),
        meta: profile.meta.clone(),
    };
    match format {
        "json" => {
            let body =
                ensure_trailing_newline(crate::chart_output::typed_ascii_json(&document).map_err(
                    |error| RenderRefusal {
                        cause: None,
                        message: error.to_string(),
                        code: crate::EXIT_UNEXPECTED,
                    },
                )?);
            if envelope {
                crate::profiles::typed_envelope(&document, &[]).map_err(|error| {
                    error.into_refusal(|error| RenderRefusal {
                        cause: None,
                        message: error.to_string(),
                        code: crate::EXIT_UNEXPECTED,
                    })
                })
            } else {
                Ok(body)
            }
        }
        "text" => Ok(ensure_trailing_newline(
            crate::chart_output::typed_ascii_json(&document).map_err(|error| RenderRefusal {
                cause: None,
                message: error.to_string(),
                code: crate::EXIT_UNEXPECTED,
            })?,
        )),
        "xml" => Err(RenderRefusal {
            cause: None,
            message: xml_refusal("Profile"),
            code: EXIT_INVALID_INPUT,
        }),
        _ => Err(svg_refusal()),
    }
}

/// Run `subject show SPEC` from already-split argv.
///
/// The pinned `subject.show`: `_emit(profiles.load(resolve_path(spec)))` —
/// the text arm is the profile model as pretty JSON (`render_text` finds no
/// report for it and falls back to `render_json`), which is what
/// [`render_profile_document`] emits; `-o`/envelope ride the shared emit
/// path like every other command.
///
/// Execute `run_subject_show` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_subject_show(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    let (flags, spec) = match collect_subject_read_flags("show", args, true) {
        Ok(parsed) => parsed,
        Err(outcome) => return outcome,
    };
    let Some(spec) = spec else {
        return Outcome::fail(
            "subject show needs a profile name or file path; see `kerykeion subject show --help`.",
            EXIT_USAGE,
        );
    };
    readers::run(
        readers::ReadCommand::Show(&spec),
        &flags,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `subject list` from already-split argv.
///
/// The pinned `list_cmd`: `_emit(list_profiles())` — text is one name per
/// line (the `render_text` list-of-str arm), JSON the name array; `path`
/// takes no format flags on either side.
fn run_subject_list(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    let (flags, positional) = match collect_subject_read_flags("list", args, false) {
        Ok(parsed) => parsed,
        Err(outcome) => return outcome,
    };
    if positional.is_some() {
        return Outcome::fail(
            "unexpected argument to `subject list`; see `kerykeion subject list --help`.",
            EXIT_USAGE,
        );
    }
    readers::run(
        readers::ReadCommand::List,
        &flags,
        store,
        stdout_is_tty,
        env_format,
        globals,
        None,
    )
}

/// Run `subject path SPEC` from already-split argv: the resolved file path
/// on stdout, nothing else (no format flags, like the pin).
fn run_subject_path(args: &[String], store: &Path, globals: GlobalFlags) -> Outcome {
    if args
        .iter()
        .take_while(|token| token.as_str() != "--")
        .any(|token| token == "-h" || token == "--help")
    {
        return Outcome::ok(subject_help("path"), String::new());
    }
    if args
        .iter()
        .take_while(|token| token.as_str() != "--")
        .any(|token| token == "-V" || token == "--version")
    {
        return Outcome::ok(version_line(), String::new());
    }
    let mut positional: Option<String> = None;
    let mut literal = false;
    for token in args {
        if token == "--" && !literal {
            literal = true;
            continue;
        }
        if !literal && token.starts_with('-') && token.len() > 1 {
            return Outcome::fail(
                &format!("unknown option {token}; see `kerykeion subject path --help`."),
                EXIT_USAGE,
            );
        }
        if positional.is_some() {
            return Outcome::fail(
                "unexpected argument to `subject path`; see `kerykeion subject path --help`.",
                EXIT_USAGE,
            );
        }
        positional = Some(token.clone());
    }
    let Some(spec) = positional else {
        return Outcome::fail(
            "subject path needs a profile name or file path; see `kerykeion subject path --help`.",
            EXIT_USAGE,
        );
    };
    readers::run(
        readers::ReadCommand::Path(&spec),
        &SubjectReadFlags::default(),
        store,
        false,
        None,
        globals,
        None,
    )
}

/// Execute `run_subject_verify` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_subject_verify(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    let (flags, spec) = match collect_subject_read_flags("verify", args, true) {
        Ok(parsed) => parsed,
        Err(outcome) => return outcome,
    };
    let Some(spec) = spec else {
        return Outcome::fail(
            "subject verify needs a profile name or file path; see `kerykeion subject verify --help`.",
            EXIT_USAGE,
        );
    };
    readers::run(
        readers::ReadCommand::Verify(&spec),
        &flags,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `subject <sub>` from already-split argv (everything after `subject`).
pub(crate) fn run_subject(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    store_override: Option<&Path>,
) -> Outcome {
    run_subject_with_warning_output(
        args,
        stdout_is_tty,
        env_format,
        globals,
        store_override,
        None,
    )
}

/// Run `subject <sub>` from already-split argv (everything after `subject`).
///
/// Execute `run_subject` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_subject_with_warning_output(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    store_override: Option<&Path>,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    const SUBS: [&str; 5] = ["save", "show", "list", "path", "verify"];
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        return Outcome::ok(group_help(CommandGroup::Subject), String::new());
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
        return Outcome::fail(
            &format!("unknown subject command {leaf:?}.{hint}"),
            EXIT_USAGE,
        );
    }
    if args
        .iter()
        .take_while(|token| token.as_str() != "--")
        .any(|token| token == "-h" || token == "--help")
    {
        return Outcome::ok(subject_help(leaf), String::new());
    }
    if args
        .iter()
        .take_while(|token| token.as_str() != "--")
        .any(|token| token == "-V" || token == "--version")
    {
        return Outcome::ok(version_line(), String::new());
    }
    let store = match resolve_store(store_override, globals.traceback) {
        Ok(store) => store,
        Err(outcome) => return outcome,
    };
    // The app directory is only known for the real XDG store; a test
    // override points at bare scratch whose parent must stay untouched.
    let app_dir = match store_override {
        Some(_) => None,
        None => store.parent().map(Path::to_path_buf),
    };
    let rest = &args[1..];
    match leaf {
        "save" => run_subject_save(rest, &store, app_dir.as_deref(), globals),
        "show" => run_subject_show(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
        "list" => run_subject_list(rest, &store, stdout_is_tty, env_format, globals),
        "path" => run_subject_path(rest, &store, globals),
        _ => run_subject_verify(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
    }
}

/// `kerykeion subject <sub> --help`.
pub(crate) fn subject_help(sub: &str) -> String {
    crate::CliCommand::ALL
        .into_iter()
        .find(|command| {
            command.group() == Some(CommandGroup::Subject) && command.leaf_name() == sub
        })
        .map(|command| crate::help::leaf_help(command, crate::PresentationProfile::default()))
        .unwrap_or_else(|| group_help(CommandGroup::Subject))
}
