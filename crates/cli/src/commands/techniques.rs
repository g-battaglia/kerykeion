//! Internal cli cmd techniques implementation.

pub(crate) mod search;
pub(crate) mod selected;
pub(crate) mod simple;

use crate::{
    AstroCartographyFactory, CommandGroup, EXIT_USAGE, EmitOpts, FirdariaFactory, GlobalFlags,
    HoraryIndicatorsFactory, InfoJson, KerykeionError, MidpointFactory, MutualReceptionsFactory,
    Outcome, Path, ProfectionsFactory, RenderRefusal, TechniqueFlags, cast_stored_subject,
    close_matches, current_backend, exit_code_for, fail_with, group_help, opt_number,
    render_payload, resolve_command_render, resolve_format, resolve_store, search_heliacal_events,
    strip_warning_prefix, take_render_flag, technique_help, version_line, warning_lines_many,
};

/// Consume one technique argv token; mirrors [`take_analysis_flag`](crate::profiles::take_analysis_flag)
/// including the `--flag value` / `--flag=value` shapes, the bare
/// `--envelope` rule and the paired `--x` / `--no-x` faces (last wins, like
/// argparse writing one destination). `relocate` additionally accepts the
/// pinned `with_render_flags` set, like the subject/chart commands; every
/// other subcommand leaves those as undeclared options (exit 2), like
/// argparse.
fn take_technique_flag(
    leaf: &str,
    args: &[String],
    index: &mut usize,
    flags: &mut TechniqueFlags,
) -> Result<bool, Outcome> {
    let invocation = format!("technique {leaf}");
    if leaf == "relocate"
        && let Some(consumed) = take_render_flag(&invocation, args, index, &mut flags.render)
    {
        return consumed;
    }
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
    // Paired boolean faces (horary, solar-arc).
    if matches!(
        flag.as_str(),
        "--moon-void" | "--no-moon-void" | "--compute-aspects" | "--no-compute-aspects"
    ) {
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
        match flag.as_str() {
            "--moon-void" => flags.moon_void = Some(true),
            "--no-moon-void" => flags.moon_void = Some(false),
            "--compute-aspects" => flags.compute_aspects = Some(true),
            _ => flags.compute_aspects = Some(false),
        }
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
        "-S" | "--subject2" => &mut flags.subject2,
        "--target-date" => &mut flags.target_date,
        "--years-before" => &mut flags.years_before,
        "--years-after" => &mut flags.years_after,
        "--life-cap-years" => &mut flags.life_cap_years,
        "--lot" => &mut flags.lot,
        "--levels" => &mut flags.levels,
        "--orb" => &mut flags.orb,
        "--max-years" => &mut flags.max_years,
        "--rate" => &mut flags.rate,
        "--step" => &mut flags.step,
        "--lat-range" => &mut flags.lat_range,
        "--count" => &mut flags.count,
        "--new-lat" => &mut flags.new_lat,
        "--new-lng" => &mut flags.new_lng,
        "--new-city" => &mut flags.new_city,
        "--new-nation" => &mut flags.new_nation,
        "--new-tz" => &mut flags.new_tz,
        "--method" => &mut flags.method,
        "--target-year" => &mut flags.target_year,
        "--target-iso" => &mut flags.target_iso,
        "--aspect-orb" => &mut flags.aspect_orb,
        "-f" | "--format" => &mut flags.format,
        "-o" | "--output" => &mut flags.output,
        "-h" | "--help" => {
            return Err(Outcome::ok(technique_help(leaf), String::new()));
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
                            &format!("{flag} needs a value; see `kerykeion {invocation} --help`."),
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

/// Split argv into [`TechniqueFlags`] for one technique subcommand.
fn collect_technique_flags(leaf: &str, args: &[String]) -> Result<TechniqueFlags, Outcome> {
    let mut flags = TechniqueFlags::default();
    let mut index = 0;
    while index < args.len() {
        match take_technique_flag(leaf, args, &mut index, &mut flags) {
            Ok(_) => {}
            Err(early) => return Err(early),
        }
        index += 1;
    }
    Ok(flags)
}

/// The shared `-f`/`-o`/env/TTY format contract for the technique commands.
fn technique_format(
    flags: &TechniqueFlags,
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

/// An optional integer flag (`--years-before`, `--levels`, `--count`,
/// `--target-year` shape): `None` stays "not given" for the library default.
pub(crate) fn opt_int(
    raw: Option<&str>,
    flag: &str,
    traceback: bool,
) -> Result<Option<i64>, Outcome> {
    match raw {
        None => Ok(None),
        Some(text) => match text.parse::<i64>() {
            Ok(value) => Ok(Some(value)),
            Err(_) => Err(fail_with(
                &KerykeionError::InvalidConfiguration(format!(
                    "subject flag {flag:?} expects an integer, got {text:?}"
                )),
                traceback,
            )),
        },
    }
}

/// One `# PinnedModel` text block per technique-list item, mirroring the
/// pinned `render_text` list branch (`_report` can only reject these models,
/// so the JSON dump is the whole block).
pub(crate) fn list_text<T: serde::Serialize>(
    items: impl IntoIterator<Item = T>,
    class: &str,
) -> Result<String, crate::RenderRefusal> {
    // Serialize the borrowed public views directly. A Value round trip sorts
    // keys and loses the declaration order of nested models as well.
    let mut output = String::new();
    for item in items {
        if !output.is_empty() {
            output.push_str("\n\n");
        }
        output.push_str("# ");
        output.push_str(class);
        output.push('\n');
        let body =
            crate::chart_output::typed_ascii_json(&item).map_err(|error| crate::RenderRefusal {
                cause: None,
                message: error.to_string(),
                code: crate::EXIT_UNEXPECTED,
            })?;
        output.push_str(&body);
    }
    Ok(crate::ensure_trailing_newline(output))
}

/// Finish selected ACG/heliacal rendering through the existing output funnel.
///
/// These list models contain no subjects; acquisition supplies its existing
/// warning lines. A non-JSON envelope stops before any selected serializer,
/// while ordinary render failures retain warning and file-delivery precedence.
fn emit_technique(
    model: &search::Model,
    format: &str,
    flags: &TechniqueFlags,
    globals: GlobalFlags,
    warnings: Vec<String>,
) -> Outcome {
    if flags.envelope && format != "json" {
        return fail_with(
            &KerykeionError::InvalidConfiguration(crate::envelope_refusal(format).message),
            globals.traceback,
        );
    }
    crate::output::emit(
        crate::render_dispatch::render(
            &search::Renderer {
                envelope: flags.envelope,
            },
            model,
            format,
            &(),
        ),
        warnings,
        flags.output.as_deref(),
        EmitOpts {
            envelope: flags.envelope,
            warnings_as_errors: globals.warnings_as_errors,
            traceback: globals.traceback,
        },
    )
}

/// Bind six direct commands into the existing shared stage owner.
/// Numeric flags retain the existing standalone typed admission; omitted values
/// remain absent until factory binding. Profile and format resolution are actual
/// services: the owner reads the profile and constructs the model before emit.
///
/// Execute `run_simple_technique` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_simple_technique(
    command: simple::Command,
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        run_simple_technique_with_profiles(
            command,
            args,
            store,
            stdout_is_tty,
            env_format,
            globals,
            profiles,
        )
    })
}

/// Run one of the six direct technique commands through their shared stage owner.
///
/// The caller supplies the selected command and its remaining argv tokens.
/// Declared standalone numeric flags are admitted before backend/profile services;
/// omitted values remain absent for the selected factory's defaults. The shared
/// owner requests the actual stored subject, constructs the selected technique
/// model, and only then selects format/output. Numerical units, search limits,
/// sect/location rules and optional-point behavior remain in those factories.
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
fn run_simple_technique_with_profiles(
    command: simple::Command,
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    profiles: &crate::profiles::StoredProfiles<'_>,
) -> Outcome {
    let flags = match collect_technique_flags(command.name(), args) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    let args = match simple::Args::parse(&flags, globals) {
        Ok(args) => args,
        Err(outcome) => return outcome,
    };
    let backend = match current_backend(globals.traceback) {
        Ok(backend) => backend,
        Err(outcome) => return outcome,
    };
    let subject = match cast_stored_subject(
        profiles,
        &backend,
        store,
        flags.profile.as_deref(),
        command.name(),
        "-s",
        globals.traceback,
    ) {
        Ok(subject) => subject,
        Err(outcome) => return outcome,
    };
    let model = match args.calculate(command, &subject, &backend, profiles, globals) {
        Ok(model) => model,
        Err(outcome) => return outcome,
    };
    let output = flags.output.as_deref();
    let format = match resolve_format(flags.format.as_deref(), output, env_format, stdout_is_tty) {
        Ok(format) => format,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    if flags.envelope && format != "json" {
        let refusal = crate::envelope_refusal(format);
        return fail_with(
            &KerykeionError::InvalidConfiguration(refusal.message),
            globals.traceback,
        );
    }
    let rendered = crate::render_dispatch::render(
        &simple::Renderer {
            envelope: flags.envelope,
        },
        &model,
        format,
        &(),
    );
    crate::output::emit(
        rendered,
        Vec::new(),
        output,
        EmitOpts {
            envelope: flags.envelope,
            warnings_as_errors: globals.warnings_as_errors,
            traceback: globals.traceback,
        },
    )
}

/// Bind selected factories into the common Source-order command stages.
/// Arg syntax and backend/profile IO remain services. Choice, target and range
/// admission execute only at the shared owner's original application stages.
///
/// Execute `run_selected_technique` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_selected_technique(
    command: selected::Command,
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        run_selected_technique_with_profiles(
            command,
            args,
            store,
            stdout_is_tty,
            env_format,
            globals,
            profiles,
        )
    })
}

/// Run the selected subject or dual-subject technique using its existing factory.
///
/// The command and remaining argv identify one supported selected-technique arm.
/// Numeric syntax and backend admission precede the shared policy; that policy
/// retains subject acquisition, choice, target-date and range validation at their
/// original stages before model construction and emission. Provided options keep
/// their declared units and absent options keep factory defaults. No profile,
/// search, geometry calculation or backend selection is repeated during output.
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
fn run_selected_technique_with_profiles(
    command: selected::Command,
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    profiles: &crate::profiles::StoredProfiles<'_>,
) -> Outcome {
    let flags = match collect_technique_flags(command.name(), args) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    let args = match selected::Args::parse(&flags, globals) {
        Ok(args) => args,
        Err(outcome) => return outcome,
    };
    let backend = match current_backend(globals.traceback) {
        Ok(backend) => backend,
        Err(outcome) => return outcome,
    };
    let emit = |model: &selected::Model, raw_format: Option<&str>, output: Option<&str>| {
        let format = match resolve_format(raw_format, output, env_format, stdout_is_tty) {
            Ok(format) => format,
            Err(error) => return fail_with(&error, globals.traceback),
        };
        if flags.envelope && format != "json" {
            return fail_with(
                &KerykeionError::InvalidConfiguration(crate::envelope_refusal(format).message),
                globals.traceback,
            );
        }
        crate::output::emit(
            crate::render_dispatch::render(
                &selected::Renderer {
                    envelope: flags.envelope,
                },
                model,
                format,
                &(),
            ),
            Vec::new(),
            output,
            EmitOpts {
                envelope: flags.envelope,
                warnings_as_errors: globals.warnings_as_errors,
                traceback: globals.traceback,
            },
        )
    };
    let emit_subject =
        |subject: &crate::Subject, raw_format: Option<&str>, output: Option<&str>| {
            let format = match resolve_format(raw_format, output, env_format, stdout_is_tty) {
                Ok(format) => format,
                Err(error) => return fail_with(&error, globals.traceback),
            };
            let render = match resolve_command_render(&flags.render, globals.traceback) {
                Ok(render) => render,
                Err(outcome) => return outcome,
            };
            let warnings = warning_lines_many(&[subject]);
            let warning_texts = strip_warning_prefix(&warnings);
            let opts = EmitOpts {
                envelope: flags.envelope,
                warnings_as_errors: globals.warnings_as_errors,
                traceback: globals.traceback,
            };
            let rendered = render_payload(&backend, subject, format, opts, &warning_texts, &render)
                .map_err(|error| RenderRefusal {
                    cause: None,
                    message: error.to_string(),
                    code: exit_code_for(&error),
                });
            crate::output::emit(rendered, warnings, output, opts)
        };
    let format = flags.format.as_deref();
    let output = flags.output.as_deref();
    match args.calculate(command, &backend, profiles, store, globals) {
        Ok(selected::Payload::Model(model)) => emit(&model, format, output),
        Ok(selected::Payload::Subject(subject)) => emit_subject(&subject, format, output),
        Err(outcome) => outcome,
    }
}

/// Run `technique profections` from already-split argv.
///
/// Mirrors `commands/technique.py::profections`: only the given
/// `--target-date`/`--years-before`/`--years-after` reach
/// `ProfectionsFactory.from_subject` (defaults 3/4); the text payload is
/// the library report, `xml`/`svg` name their pinned refusals.
///
/// Execute `run_tech_profections` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_tech_profections(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    run_simple_technique(
        simple::Command::Profections,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `technique firdaria` from already-split argv.
///
/// Mirrors `commands/technique.py::firdaria`: only the given
/// `--target-date`/`--life-cap-years` reach `FirdariaFactory.from_subject`
/// (life-cap default 120); report text, pinned `xml`/`svg` refusals.
///
/// Execute `run_tech_firdaria` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_tech_firdaria(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    run_simple_technique(
        simple::Command::Firdaria,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `technique zr` from already-split argv.
///
/// Mirrors `commands/technique.py::zr`: the `--levels` range refuses before
/// the factory runs, `--lot` resolves case-insensitively (default fortune),
/// and only given flags reach `ZodiacalReleasingFactory.from_subject`
/// (levels default 2, life-cap default 100); report text, pinned
/// `xml`/`svg` refusals.
///
/// Execute `run_tech_zr` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_tech_zr(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    run_selected_technique(
        selected::Command::Zr,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `technique receptions` from already-split argv.
///
/// Mirrors `commands/technique.py::receptions`: `MutualReceptionsFactory`
/// over the stored subject; report text, pinned `xml`/`svg` refusals.
///
/// Execute `run_tech_receptions` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_tech_receptions(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    run_simple_technique(
        simple::Command::Receptions,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `technique horary` from already-split argv.
///
/// Mirrors `commands/technique.py::horary`: only a given
/// `--moon-void`/`--no-moon-void` face reaches
/// `HoraryIndicatorsFactory.from_subject` (else the void state is
/// computed); report text, pinned `xml`/`svg` refusals.
///
/// Execute `run_tech_horary` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_tech_horary(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    run_simple_technique(
        simple::Command::Horary,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `technique midpoints` from already-split argv.
///
/// Mirrors `commands/technique.py::midpoints`: only the given
/// `--planets`/`--orb` reach `MidpointFactory.compute` (orb default 1.0,
/// aspects computed over the default table). Text is one `# MidpointModel`
/// block per midpoint; `xml` renders the midpoint list (an empty set names
/// the pinned ambiguity refusal); `svg` names the chart-model refusal.
///
/// Execute `run_tech_midpoints` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_tech_midpoints(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    run_simple_technique(
        simple::Command::Midpoints,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `technique directions` from already-split argv.
///
/// Mirrors `commands/technique.py::directions`: `--aspects` parses to names
/// (an `:orb` suffix is refused by name), unknown names fail against the
/// library's own angle table, `--rate` resolves case-insensitively
/// (default ptolemy), `--max-years` defaults to 100. Text is one
/// `# PrimaryDirectionModel` block per direction; `xml`/`svg` name their
/// pinned refusals.
///
/// Execute `run_tech_directions` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_tech_directions(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    run_selected_technique(
        selected::Command::Directions,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `technique acg` from already-split argv.
///
/// Mirrors `commands/technique.py::acg`: `--lat-range` parses to its band
/// (default −66,66), only the given `--step`/`--lat-range`/`--planets`
/// reach `AstroCartographyFactory.compute` (step default 1.0). Text is one
/// `# ACGLineModel` block per line; `xml`/`svg` name their pinned refusals.
///
/// Execute `run_tech_acg` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_tech_acg(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    search::run(
        search::Command::Acg,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `technique heliacal` from already-split argv.
///
/// Mirrors `commands/technique.py::heliacal`: the subject must carry its
/// Julian day and birthplace (the pinned refusals otherwise), and only the
/// given `--count`/`--planets` join the observer position in the search
/// (count default 5, altitude defaulting to 0 like the pin's `or 0.0`).
/// Text is one `# HeliacalEventModel` block per event; `xml`/`svg` name
/// their pinned refusals.
///
/// Execute `run_tech_heliacal` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_tech_heliacal(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    search::run(
        search::Command::Heliacal,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `technique relocate` from already-split argv.
///
/// Mirrors `commands/technique.py::relocate`: both `--new-lat` and
/// `--new-lng` are required, the city defaults to `Relocated` (an empty
/// value counts as missing, like the pin's `or`), the nation to `""`, the
/// timezone to the natal one. A relocated chart is a subject, so it emits
/// through the natal render path — report/json/xml plus the natal
/// chart-data wrapper for svg (never `save_svg`) — with the pinned
/// `with_render_flags` knobs, resolved like the subject/chart commands.
/// Warnings come from the relocated subject itself.
///
/// Execute `run_tech_relocate` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_tech_relocate(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    run_selected_technique(
        selected::Command::Relocate,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `technique nodes` from already-split argv.
///
/// Mirrors `commands/technique.py::nodes`: `--method` resolves
/// case-insensitively (default mean), only given flags reach
/// `PlanetaryNodesFactory.from_subject`. Text is the JSON dump (the report
/// generator rejects the collection, like the pin); `xml`/`svg` name their
/// pinned refusals.
///
/// Execute `run_tech_nodes` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_tech_nodes(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    run_selected_technique(
        selected::Command::Nodes,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `technique house-comparison` from already-split argv.
///
/// Mirrors `commands/technique.py::house_comparison`: two stored subjects
/// (both required, `-S` for the second), only given `--planets` reaching
/// the factory. Text is the JSON dump (the generator rejects the model,
/// like the pin); `xml` renders the comparison; `svg` names the
/// chart-model refusal. The comparison model nests no subjects, so no
/// warnings surface — like the pin collecting from the emitted model.
///
/// Execute `run_tech_house_comparison` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_tech_house_comparison(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    run_selected_technique(
        selected::Command::HouseComparison,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `technique solar-arc` from already-split argv.
///
/// Mirrors `commands/technique.py::solar_arc`: one of `--target-year` /
/// `--target-iso` is required, `--aspects` parses to names (an `:orb`
/// suffix is refused by name), directed aspects default on with orb 3.0.
/// Text is the JSON dump (the generator rejects the model, like the pin);
/// `xml` renders the directed subject; `svg` names the chart-model
/// refusal. The result nests no subjects, so no warnings surface.
///
/// Execute `run_tech_solar_arc` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_tech_solar_arc(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    run_selected_technique(
        selected::Command::SolarArc,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `technique fixed-stars` from already-split argv.
///
/// Mirrors `commands/technique.py::fixed_stars`: only a given `--orb`
/// reaches `FixedStarDiscoveryFactory.find_prominent_stars` (default 1.0).
/// Discovery scans the backend's live star catalog — empty without
/// ephemeris data files, so nothing is found there (never fabricated).
/// Text is one `# KerykeionPointModel` block per star; `xml`/`svg` name
/// their pinned refusals; discovered points carry no subjects, so no
/// warnings surface.
///
/// Execute `run_tech_fixed_stars` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
fn run_tech_fixed_stars(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    run_simple_technique(
        simple::Command::FixedStars,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Dispatch `technique <sub>` argv (everything after `technique`).
///
/// A bare `technique` shows the group menu; an unknown subcommand is a
/// usage error with close matches, like the pinned argparse choice refusal;
/// `-h`/`--help` and `-V`/`--version` win before the store resolves.
pub(crate) fn run_technique(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    store_override: Option<&Path>,
) -> Outcome {
    run_technique_with_warning_output(
        args,
        stdout_is_tty,
        env_format,
        globals,
        store_override,
        None,
    )
}

/// Dispatch `technique <sub>` argv (everything after `technique`).
///
/// A bare `technique` shows the group menu; an unknown subcommand is a
/// usage error with close matches, like the pinned argparse choice refusal;
/// `-h`/`--help` and `-V`/`--version` win before the store resolves.
///
/// Execute `run_technique` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_technique_with_warning_output(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    store_override: Option<&Path>,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    const SUBS: [&str; 14] = [
        "profections",
        "firdaria",
        "zr",
        "receptions",
        "horary",
        "midpoints",
        "directions",
        "acg",
        "heliacal",
        "relocate",
        "nodes",
        "house-comparison",
        "solar-arc",
        "fixed-stars",
    ];
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        return Outcome::ok(group_help(CommandGroup::Technique), String::new());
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
        return Outcome::fail(&format!("unknown technique {leaf:?}.{hint}"), EXIT_USAGE);
    }
    if args.iter().any(|token| token == "-h" || token == "--help") {
        return Outcome::ok(technique_help(leaf), String::new());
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
    match leaf {
        "profections" => run_tech_profections(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
        "firdaria" => run_tech_firdaria(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
        "zr" => run_tech_zr(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
        "receptions" => run_tech_receptions(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
        "horary" => run_tech_horary(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
        "midpoints" => run_tech_midpoints(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
        "directions" => run_tech_directions(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
        "acg" => run_tech_acg(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
        "heliacal" => run_tech_heliacal(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
        "relocate" => run_tech_relocate(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
        "nodes" => run_tech_nodes(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
        "house-comparison" => run_tech_house_comparison(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
        "solar-arc" => run_tech_solar_arc(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
        _ => run_tech_fixed_stars(
            rest,
            &store,
            stdout_is_tty,
            env_format,
            globals,
            warning_output,
        ),
    }
}

// `info` command family: what the flags accept.
//
// The pinned `commands/info.py` handlers derive every payload at runtime
// from the library so the report cannot drift from what the flags validate
// against. This section ports the emission half: `info literals [NAME]`,
// `info points`, `info stars`, `info houses` and `info methods` run end to
// end through the `_emit` contract — text/json/xml/svg routing, `-o`
// files, `--envelope` and the exit roles — with no backend and no profile
// store. Payload tables come from the same Rust constants the validators
// resolve against (`cli_info` preset maps, `cli_literals` for the literal
// aliases, all proven against `validation/references/reference-cli-info/cases.json` by
// the information-command conformance suite).

/// Escape a string exactly like `json.dumps(..., ensure_ascii=True)`.
///
/// `"` and `\` take their short escapes, as do `\n`/`\r`/`\t`/`\b`/`\f`;
/// every other character outside printable ASCII (including DEL and every
/// non-ASCII code point, via UTF-16 units with surrogate pairs in lowercase
/// hex) becomes `\uXXXX`. `/` stays bare, like the pin.
pub(crate) fn py_json_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            _ => {
                let code = u32::from(ch);
                if (0x20..0x7F).contains(&code) {
                    out.push(ch);
                } else if code <= 0xFFFF {
                    out.push_str(&format!("\\u{code:04x}"));
                } else {
                    // Astral characters travel as UTF-16 surrogate pairs,
                    // like CPython's `ensure_ascii` encoder.
                    let code = code - 0x1_0000;
                    out.push_str(&format!(
                        "\\u{:04x}\\u{:04x}",
                        0xD800 + (code >> 10),
                        0xDC00 + (code & 0x3FF)
                    ));
                }
            }
        }
    }
    out.push('"');
    out
}

/// Render an [`InfoJson`] value exactly like `json.dumps(value, indent=2)`.
///
/// Objects keep their entry order and arrays their item order; empty
/// collections render `[]`/`{}` with no interior newline; the separators
/// are `,` and `": "` — the shape `rendering.render_json` gives the same
/// payloads upstream.
pub(crate) fn render_info_json(value: &InfoJson, indent: usize) -> String {
    match value {
        InfoJson::Str(text) => py_json_escape(text),
        InfoJson::Array(items) => {
            if items.is_empty() {
                return "[]".to_owned();
            }
            let pad = " ".repeat(indent + 2);
            let close = " ".repeat(indent);
            let mut out = String::from("[\n");
            for (index, item) in items.iter().enumerate() {
                out.push_str(&pad);
                out.push_str(&render_info_json(item, indent + 2));
                if index + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&close);
            out.push(']');
            out
        }
        InfoJson::Object(entries) => {
            if entries.is_empty() {
                return "{}".to_owned();
            }
            let pad = " ".repeat(indent + 2);
            let close = " ".repeat(indent);
            let mut out = String::from("{\n");
            for (index, (key, item)) in entries.iter().enumerate() {
                out.push_str(&pad);
                out.push_str(&py_json_escape(key));
                out.push_str(": ");
                out.push_str(&render_info_json(item, indent + 2));
                if index + 1 < entries.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&close);
            out.push('}');
            out
        }
    }
}
