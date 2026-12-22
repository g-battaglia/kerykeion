//! Internal cli cmd analysis implementation.

mod calculation;
pub(crate) mod model;
pub(crate) mod rendering;

use crate::{
    AnalysisFlags, ContextValue, EmitOpts, GlobalFlags, KerykeionError, Outcome, Path,
    ReportGenerator, ReportModel, current_backend, fail_with, parse_aspects, resolve_format,
    split_csv, take_analysis_flag, to_context,
};

/// Split argv into [`AnalysisFlags`] for one analysis command.
fn collect_analysis_flags(command: &str, args: &[String]) -> Result<AnalysisFlags, Outcome> {
    let mut flags = AnalysisFlags::default();
    let mut index = 0;
    while index < args.len() {
        match take_analysis_flag(command, args, &mut index, &mut flags) {
            Ok(_) => {}
            Err(early) => return Err(early),
        }
        index += 1;
    }
    Ok(flags)
}

/// Parse an [`AnalysisFlags`] float with the factory's error shape.
fn analysis_number(value: &str, flag: &str) -> Result<f64, KerykeionError> {
    value.parse::<f64>().map_err(|_| {
        KerykeionError::InvalidConfiguration(format!(
            "subject flag {flag:?} expects a number, got {value:?}"
        ))
    })
}

/// Run `aspects` from already-split argv (everything after `aspects`).
///
/// Mirrors `commands/analysis.py::aspects`: stored subject(s) via `-s`
/// (`-S` for the dual path), the declination/ecliptic exclusion rules, the
/// axis-orb positivity rule, `--aspects name[:orb]` records, and `_emit`
/// over the warnings funnel. The dual call keeps the pinned
/// `first_subject_is_fixed = second_subject_is_fixed = False` defaults.
pub(crate) fn run_aspects(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_aspects_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Run `aspects` from already-split argv (everything after `aspects`).
///
/// Mirrors `commands/analysis.py::aspects`: stored subject(s) via `-s`
/// (`-S` for the dual path), the declination/ecliptic exclusion rules, the
/// axis-orb positivity rule, `--aspects name[:orb]` records, and `_emit`
/// over the warnings funnel. The dual call keeps the pinned
/// `first_subject_is_fixed = second_subject_is_fixed = False` defaults.
///
/// Execute `run_aspects` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_aspects_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        run_aspects_with_profiles(args, store, stdout_is_tty, env_format, globals, profiles)
    })
}

/// Run ecliptic or declination aspect analysis over the selected stored subjects.
///
/// Arguments are the tokens after `aspects`; `-s` selects the first profile and
/// `-S` the optional second. Standalone numeric admission precedes backend/profile
/// services. The shared analysis owner retains declination/ecliptic exclusions,
/// positive axis-orb checks, degree-valued orb records, subject acquisition order,
/// and the unfixed-subject defaults before selected model emission.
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
fn run_aspects_with_profiles(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    profiles: &crate::profiles::StoredProfiles<'_>,
) -> Outcome {
    let flags = match collect_analysis_flags("aspects", args) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    let calculation = match calculation::aspect_options(&flags, globals.traceback) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };
    let backend = match current_backend(globals.traceback) {
        Ok(backend) => backend,
        Err(outcome) => return outcome,
    };
    let model = match calculation::run(
        calculation::AnalysisArgs {
            flags: &flags,
            calculation,
        },
        &calculation::AnalysisServices {
            backend: &backend,
            profiles,
            store,
            traceback: globals.traceback,
        },
    ) {
        Ok(model) => model,
        Err(outcome) => return outcome,
    };
    emit_analysis_model(&model, &flags, stdout_is_tty, env_format, globals)
}

/// Render one already-computed analysis model through the common stage owner.
/// Format resolution and warning collection precede the envelope guard. A guard
/// error returns before the warning/write funnel; selected render errors enter
/// that existing funnel so warnings-as-errors retains its original precedence.
fn emit_analysis_model(
    model: &crate::cmd_analysis::model::Model,
    flags: &AnalysisFlags,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    let output = flags.output.as_deref();
    let format = match resolve_format(flags.format.as_deref(), output, env_format, stdout_is_tty) {
        Ok(value) => value,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    let warnings = rendering::warnings(model);
    if flags.envelope && format != "json" {
        let refusal = crate::envelope_refusal(format);
        return fail_with(
            &KerykeionError::InvalidConfiguration(refusal.message),
            globals.traceback,
        );
    }
    let warning_texts = strip_warning_prefix(&warnings);
    let rendered = crate::render_dispatch::render(
        &rendering::NativeAnalysisRender {
            envelope: flags.envelope,
            warning_strings: &warning_texts,
        },
        model,
        format,
        &(),
    );
    crate::output::emit(
        rendered,
        warnings,
        output,
        EmitOpts {
            envelope: flags.envelope,
            warnings_as_errors: globals.warnings_as_errors,
            traceback: globals.traceback,
        },
    )
}

/// `--planets` occurrences (repeatable + CSV) → names, or `None`.
///
/// An empty `--planets ""` is "not given", like the pinned `_split_csv`
/// (`out or None`).
pub(crate) fn split_csv_opt(values: &[String]) -> Option<Vec<String>> {
    if values.is_empty() {
        None
    } else {
        split_csv(Some(values))
    }
}

/// `--aspects` occurrences (repeatable + CSV) → parsed records, or `None`.
pub(crate) fn parse_aspects_opt(
    values: &[String],
    traceback: bool,
) -> Result<Option<Vec<crate::call::cli_handlers::ParsedAspect>>, Outcome> {
    if values.is_empty() {
        return Ok(None);
    }
    match parse_aspects(Some(values)) {
        Ok(parsed) => Ok(parsed),
        Err(error) => Err(fail_with(&error, traceback)),
    }
}

/// An optional float flag (`--axis-orb-limit`, `--orb` shape).
pub(crate) fn opt_number(
    raw: Option<&str>,
    flag: &str,
    traceback: bool,
) -> Result<Option<f64>, Outcome> {
    match raw {
        None => Ok(None),
        Some(text) => match analysis_number(text, flag) {
            Ok(value) => Ok(Some(value)),
            Err(error) => Err(fail_with(&error, traceback)),
        },
    }
}

/// Strip the stderr `kerykeion: warning: ` prefix for the in-band envelope
/// list, like the natal path does.
pub(crate) fn strip_warning_prefix(warnings: &[String]) -> Vec<String> {
    warnings
        .iter()
        .map(|line| {
            line.strip_prefix("kerykeion: warning: ")
                .unwrap_or(line)
                .to_owned()
        })
        .collect()
}

/// Forward dominant-analysis arguments and IO through the shared stage owner.
/// Current method metadata, JSON admission and ordered option/factory stages
/// execute there; profile materialization and existing emission remain services.
/// Native JSON decoder limits remain explicit rather than an alternate parser.
pub(crate) fn run_dominants(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_dominants_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Forward dominant-analysis arguments and IO through the shared stage owner.
/// Current method metadata, JSON admission and ordered option/factory stages
/// execute there; profile materialization and existing emission remain services.
/// Native JSON decoder limits remain explicit rather than an alternate parser.
///
/// Execute `run_dominants` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_dominants_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        run_dominants_with_profiles(args, store, stdout_is_tty, env_format, globals, profiles)
    })
}

/// Run dominant analysis with the existing method, distribution and model services.
///
/// Arguments are the tokens after `dominants`. Flag syntax and backend admission
/// precede the shared stage owner; that owner keeps method metadata, profile
/// materialization, supplied planet/weight JSON options and factory execution at
/// their existing stages. Omitted options retain factory defaults. Emission uses
/// the acquired model rather than recalculating it or parsing a second document.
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
fn run_dominants_with_profiles(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    profiles: &crate::profiles::StoredProfiles<'_>,
) -> Outcome {
    let flags = match collect_analysis_flags("dominants", args) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    let backend = match current_backend(globals.traceback) {
        Ok(backend) => backend,
        Err(outcome) => return outcome,
    };
    let model = match calculation::run(
        calculation::AnalysisArgs {
            flags: &flags,
            calculation: calculation::Calculation::Dominants,
        },
        &calculation::AnalysisServices {
            backend: &backend,
            profiles,
            store,
            traceback: globals.traceback,
        },
    ) {
        Ok(model) => model,
        Err(outcome) => return outcome,
    };
    emit_analysis_model(&model, &flags, stdout_is_tty, env_format, globals)
}

/// Run `moon` from already-split argv (everything after `moon`).
///
/// Mirrors `commands/analysis.py::moon`: only the given location knobs reach
/// `MoonPhaseDetailsFactory.from_subject` (defaults `False`/`0`, like the
/// pin). The text payload is the library report and `xml` renders through
/// `to_context`; `svg` names its pinned refusal.
pub(crate) fn run_moon(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_moon_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Run `moon` from already-split argv (everything after `moon`).
///
/// Mirrors `commands/analysis.py::moon`: only the given location knobs reach
/// `MoonPhaseDetailsFactory.from_subject` (defaults `False`/`0`, like the
/// pin). The text payload is the library report and `xml` renders through
/// `to_context`; `svg` names its pinned refusal.
///
/// Execute `run_moon` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_moon_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        run_moon_with_profiles(args, store, stdout_is_tty, env_format, globals, profiles)
    })
}

/// Build and emit the Moon-phase overview for the selected stored subject.
///
/// Arguments are the tokens after `moon`. Standalone location/altitude flag
/// admission and backend selection retain their positions before the shared
/// profile/factory stages. Only supplied location options override the factory's
/// false/zero defaults. Text uses the existing report, XML its context service;
/// SVG remains an explicit unsupported-output refusal.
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
fn run_moon_with_profiles(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    profiles: &crate::profiles::StoredProfiles<'_>,
) -> Outcome {
    let flags = match collect_analysis_flags("moon", args) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    let precision = match flags.location_precision.as_deref() {
        None => 0,
        Some(raw) => match crate::call::cli_introspect::parse_integer_checked(raw) {
            Ok(value) => value,
            Err(crate::call::cli_introspect::IntegerParseError::Syntax) => {
                return fail_with(
                    &KerykeionError::InvalidConfiguration(format!(
                        "subject flag \"--location-precision\" expects an integer, got {raw:?}"
                    )),
                    globals.traceback,
                );
            }
            Err(crate::call::cli_introspect::IntegerParseError::Capacity) => {
                return fail_with(
                    &KerykeionError::InvalidConfiguration(
                        "--location-precision exceeds native i64 capacity".to_owned(),
                    ),
                    globals.traceback,
                );
            }
        },
    };
    let backend = match current_backend(globals.traceback) {
        Ok(backend) => backend,
        Err(outcome) => return outcome,
    };
    let model = match calculation::run(
        calculation::AnalysisArgs {
            flags: &flags,
            calculation: calculation::Calculation::Moon { precision },
        },
        &calculation::AnalysisServices {
            backend: &backend,
            profiles,
            store,
            traceback: globals.traceback,
        },
    ) {
        Ok(model) => model,
        Err(outcome) => return outcome,
    };
    emit_analysis_model(&model, &flags, stdout_is_tty, env_format, globals)
}

/// Forward relationship args/IO through the shared constructor/getter stage owner.
/// Profile resolution and output remain services; prepared scoring retains the
/// constructor's actual synastry vector and original subjects without rescoring.
pub(crate) fn run_relationship_score(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_relationship_score_with_warning_output(
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        None,
    )
}

/// Forward relationship args/IO through the shared constructor/getter stage owner.
/// Profile resolution and output remain services; prepared scoring retains the
/// constructor's actual synastry vector and original subjects without rescoring.
///
/// Execute `run_relationship_score` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_relationship_score_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        run_relationship_score_with_profiles(
            args,
            store,
            stdout_is_tty,
            env_format,
            globals,
            profiles,
        )
    })
}

/// Acquire both stored subjects and emit their relationship-score model.
///
/// Arguments are the tokens after `relationship-score`. Axis-orb input remains
/// in degrees and is parsed before backend/profile services. The shared owner
/// resolves supplied subjects in order, applies the actual constructor options,
/// and retains its synastry vector for the getter and emission; it does not score
/// again while formatting the result. Omitted options keep constructor defaults.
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
fn run_relationship_score_with_profiles(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    profiles: &crate::profiles::StoredProfiles<'_>,
) -> Outcome {
    let flags = match collect_analysis_flags("relationship-score", args) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    let axis = match opt_number(
        flags.axis_orb_limit.as_deref(),
        "--axis-orb-limit",
        globals.traceback,
    ) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };
    let backend = match current_backend(globals.traceback) {
        Ok(backend) => backend,
        Err(outcome) => return outcome,
    };
    let model = match calculation::run(
        calculation::AnalysisArgs {
            flags: &flags,
            calculation: calculation::Calculation::Relationship { axis },
        },
        &calculation::AnalysisServices {
            backend: &backend,
            profiles,
            store,
            traceback: globals.traceback,
        },
    ) {
        Ok(model) => model,
        Err(outcome) => return outcome,
    };
    emit_analysis_model(&model, &flags, stdout_is_tty, env_format, globals)
}

// `technique` subcommands: analytical techniques on a stored
// subject, over the same read-only profile path as the analysis commands.
//
// Each handler mirrors its pinned `commands/technique.py` function: the
// stored subject via `-s` (`-S` for the second house-comparison subject),
// only the given flags reaching the factory (`_given`: `None` lets the
// library default decide), and `_emit` over the warnings funnel. Text is the
// library report where the generator takes the model, else the JSON dump
// verbatim (the pinned `render_text` fallback, including the `# Class`
// per-item blocks for technique lists); `xml` renders through `to_context`
// where the pin supports the model, else the pinned `TypeError` text at
// exit 4; `svg` is always the pinned chart-model refusal at exit 5 — except
// `relocate`, which emits a subject like `natal` (report/json/xml plus the
// natal chart-data wrapper for svg, the pinned `_emit_subject_or_chart`
// rule). Technique models carry no nested subjects, so — like the pin,
// which collects warnings from the emitted model — no warnings surface,
// except on `relocate` (the relocated subject's own warnings).
//
// Help text and flag sets reuse the pinned native signature catalog.

/// `kerykeion technique <sub> --help`.
pub(crate) fn technique_help(leaf: &str) -> String {
    crate::CliCommand::ALL
        .into_iter()
        .find(|command| {
            command.group() == Some(crate::CommandGroup::Technique) && command.leaf_name() == leaf
        })
        .map(|command| crate::help::leaf_help(command, crate::PresentationProfile::default()))
        .unwrap_or_else(|| crate::help::group_help(crate::CommandGroup::Technique))
}

#[cfg(test)]
mod emission_tests {
    use super::*;

    #[test]
    fn analysis_envelope_refusal_precedes_warning_funnel() {
        let mut subject: crate::Subject = serde_json::from_str(include_str!(
            "../../../../validation/references/reference-chartdata/first_subject.json"
        ))
        .unwrap();
        subject
            .ephemeris_warnings
            .push(kerykeion_core::foundation::models::EphemerisWarning {
                code: "synthetic".into(),
                point_name: "Sun".into(),
                body_id: 0,
                requested_jd: 0.0,
                message: "unemitted warning".into(),
                coverage_start_jd: None,
                coverage_end_jd: None,
            });
        let model = crate::cmd_analysis::model::Model::Single(
            kerykeion_core::analysis::aspects::SingleChartAspects {
                subject,
                aspects: Vec::new(),
                active_points: Vec::new(),
                active_aspects: Vec::new(),
            },
        );
        let outcome = emit_analysis_model(
            &model,
            &AnalysisFlags {
                format: Some("text".to_owned()),
                envelope: true,
                ..Default::default()
            },
            true,
            None,
            GlobalFlags {
                warnings_as_errors: true,
                traceback: false,
            },
        );
        assert_eq!(outcome.code, crate::EXIT_INVALID_INPUT);
        assert!(outcome.stdout.is_empty());
        assert!(outcome.stderr.contains("--envelope wraps the payload"));
        assert!(!outcome.stderr.contains("unemitted warning"));

        let xml = emit_analysis_model(
            &model,
            &AnalysisFlags {
                format: Some("xml".to_owned()),
                ..Default::default()
            },
            true,
            None,
            GlobalFlags {
                warnings_as_errors: true,
                traceback: false,
            },
        );
        assert_eq!(xml.code, crate::EXIT_WARNINGS_AS_ERRORS);
        assert!(xml.stderr.contains("unemitted warning"));

        let json = emit_analysis_model(
            &model,
            &AnalysisFlags {
                format: Some("json".to_owned()),
                ..Default::default()
            },
            true,
            None,
            GlobalFlags::default(),
        );
        assert_eq!(json.code, crate::EXIT_OK);
        let payload: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
        assert!(payload.get("subject").is_some());
        assert!(json.stderr.contains("unemitted warning"));
    }
}
