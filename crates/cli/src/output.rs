//! Internal cli output implementation.

pub(crate) mod subject_json;

use super::{
    BirthData, BirthFlags, ChartDataOptions, ChartDrawer, ChartSettingsOverlay, ChartStyle,
    ChartThemeName, CliBackend, ContextValue, DoubleChartAspectGridType, EmitOpts, KerykeionError,
    Outcome, ProfileRecipe, RenderFlags, ReportGenerator, ReportModel, ResolvedRender, Subject,
    SvgVariant, apply_calc_flag_pair, apply_set_flag_list, canonicalize_recipe_enums,
    create_natal_chart_data, current_backend, ensure_trailing_newline, exit_after_warnings,
    fail_with, parse_number, py_repr, resolve_fixed_stars, resolve_house_system, resolve_points,
    to_context, warning_lines,
};

/// Rendering results with their command-specific warning treatment.
pub(crate) enum PreparedOutput {
    Rendered(Result<String, crate::RenderRefusal>),
    Subject(Result<String, KerykeionError>),
}

impl From<Result<String, crate::RenderRefusal>> for PreparedOutput {
    fn from(rendered: Result<String, crate::RenderRefusal>) -> Self {
        Self::Rendered(rendered)
    }
}

/// Deliver a rendering to stdout or the requested path, then attach diagnostics.
/// Subject warnings are reported only after successful delivery, or by themselves
/// when warning escalation takes precedence over a subject rendering failure.
pub(crate) fn emit(
    rendered: impl Into<PreparedOutput>,
    warnings: Vec<String>,
    destination: Option<&str>,
    opts: EmitOpts,
) -> Outcome {
    let (rendered, subject) = match rendered.into() {
        PreparedOutput::Rendered(rendered) => (rendered, false),
        PreparedOutput::Subject(rendered) => (
            rendered.map_err(|error| crate::RenderRefusal {
                cause: Some(Box::new(error)),
                message: String::new(),
                code: crate::EXIT_UNEXPECTED,
            }),
            true,
        ),
    };
    let has_warnings = !warnings.is_empty();
    let escalated = crate::emission::escalates(has_warnings, opts.warnings_as_errors);
    let (mut outcome, attach_warnings) = match rendered {
        Ok(payload) => match deliver_payload(payload, destination) {
            Ok(stdout) => (Outcome::ok(stdout.unwrap_or_default(), String::new()), true),
            Err(error) => (fail_with(&error, opts.traceback), !subject),
        },
        Err(_) if subject && escalated => (Outcome::ok(String::new(), String::new()), true),
        Err(refusal) => {
            let outcome = match refusal.cause {
                Some(error) => fail_with(&error, opts.traceback),
                None => {
                    let mut stderr = format!("kerykeion: error: {}\n", refusal.message);
                    if opts.traceback {
                        stderr.push_str(&format!("refusal detail: {}\n", refusal.message));
                    }
                    Outcome {
                        stdout: String::new(),
                        stderr,
                        code: refusal.code,
                    }
                }
            };
            (outcome, !subject)
        }
    };
    if attach_warnings && has_warnings {
        outcome.stderr = format!("{}\n{}", warnings.join("\n"), outcome.stderr);
    }
    exit_after_warnings(has_warnings, opts.warnings_as_errors, outcome)
}

/// Wrap the same public JSON subject under `data`, with product/backend
/// provenance under `kerykeion` and warning strings alongside it.
/// The shared envelope service samples `generated_at` in UTC seconds and
/// retains its bootstrap errors. Subject serialization errors become an
/// internal CLI failure (exit 1).
fn envelope_payload(
    subject: &Subject,
    warning_strings: &[String],
) -> Result<String, KerykeionError> {
    let subject = subject_json::SubjectJson(subject);
    crate::profiles::typed_envelope(&subject, warning_strings).map_err(|error| {
        error.into_error(|error| {
            KerykeionError::InternalError(format!(
                "cannot serialize the subject for --envelope: {error}"
            ))
        })
    })
}

/// Match a flag value case-insensitively against canonical literals, the
/// pinned `_validate_choice` rule (the drawer constructor itself stays
/// case-sensitive; the CLI layer canonicalises first).
///
/// The error names the flag and the sorted canonical members with the raw
/// value in `repr` form, like the pin.
///
/// Tables are pinned static mirrors of the `ChartDrawer` Literals the pin
/// reads off the signature via `chart_choices`: a new drawer member needs
/// the owning enum and the call-site table updated together.
fn match_choice<T: Copy>(
    flag: &str,
    raw: &str,
    choices: &[(&str, T)],
) -> Result<T, KerykeionError> {
    let members = choices.iter().map(|(name, _)| *name).collect::<Vec<_>>();
    let selected = crate::render_options::text_choice(raw, &members, flag)
        .map_err(KerykeionError::InvalidConfiguration)?;
    Ok(choices
        .iter()
        .rev()
        .find(|(name, _)| *name == selected)
        .expect("canonical member comes from supplied choices")
        .1)
}

/// Parse the existing signed i64 SVG padding knob.
///
/// Command parsing validates these values before profile/backend work. Reuse
/// that checked grammar for direct internal callers; normal usage errors belong
/// to the parser. Capacity remains explicit rather than a float conversion.
fn parse_count_flag(flag: &str, raw: &str) -> Result<i64, KerykeionError> {
    crate::call::cli_introspect::parse_integer_checked(raw).map_err(|_| {
        KerykeionError::InvalidConfiguration(format!(
            "invalid {flag} value {}; pass an integer.",
            py_repr(raw)
        ))
    })
}

/// Read and whitelist ordered raw JSON sections without drawer conversion.
/// Common JSON token diagnostics use the shared native decoder owner; extended
/// CPython numbers and other parser-specific cases remain explicit decoder
/// requirements. IO uses strerror spelling without the Rust OS-code suffix.
fn read_chart_settings_file(path: &str) -> Result<ChartSettingsOverlay, KerykeionError> {
    let expanded =
        crate::render_options::path_settings::expand(path).map_err(|error| match error {
            crate::render_options::path_settings::PathError::Home(
                kerykeion_core::platform_home::HomeError::EmbeddedNul,
            ) => KerykeionError::InvalidConfiguration(error.to_string()),
            crate::render_options::path_settings::PathError::Home(
                kerykeion_core::platform_home::HomeError::Io(error),
            ) => settings_read_error(path, &error),
            _ => KerykeionError::InternalError(error.to_string()),
        })?;
    let bytes = crate::invocation_io::read_file(&expanded)
        .map_err(|error| settings_read_error(path, &error))?;
    let text = crate::render_options::path_settings::decode_utf8(&bytes)
        .map_err(KerykeionError::InvalidConfiguration)?;
    let sections = crate::render_options::raw_settings::parse(text, path)
        .map_err(KerykeionError::InvalidConfiguration)?;
    Ok(ChartSettingsOverlay {
        path: path.into(),
        sections,
    })
}

/// Preserve the current path repr and host strerror for a caught read/lookup
/// OSError. An intrinsic host-open NUL is the plain ValueError outside that
/// catch; supplied input errors retain this wrapper and their original detail.
/// UTF-8 codec failures do not enter this source-specific wrapper.
fn settings_read_error(path: &str, error: &std::io::Error) -> KerykeionError {
    if let Some(error) = crate::invocation_io::host_path_value_error(error) {
        return error;
    }
    let detail = error.to_string();
    let detail = detail
        .rsplit_once(" (os error ")
        .map_or(detail.as_str(), |(message, _)| message);
    KerykeionError::InvalidConfiguration(format!(
        "--chart-settings: cannot read {} ({detail})",
        py_repr(path)
    ))
}

/// Validate variant and named choices before reading any settings file.
fn resolve_render_flags(flags: &RenderFlags) -> Result<ResolvedRender, KerykeionError> {
    let variant = match crate::render_options::settings::text_variant(flags.svg_variant.as_deref())
        .map_err(KerykeionError::InvalidConfiguration)?
    {
        "wheel" => SvgVariant::Wheel,
        "aspect-grid" => SvgVariant::AspectGrid,
        _ => SvgVariant::Full,
    };
    let theme = flags
        .theme
        .as_deref()
        .map(|value| {
            match_choice(
                "--theme",
                value,
                &[
                    ("classic", ChartThemeName::Classic),
                    ("dark", ChartThemeName::Dark),
                    ("black-and-white", ChartThemeName::BlackAndWhite),
                ],
            )
        })
        .transpose()?;
    let chart_language = flags
        .chart_language
        .as_deref()
        .map(|value| {
            let choices = kerykeion_core::configuration::translations::ALL_LANGUAGES
                .iter()
                .map(|language| (language.as_code(), *language))
                .collect::<Vec<_>>();
            match_choice("--chart-language", value, &choices)
        })
        .transpose()?;
    let style = flags
        .style
        .as_deref()
        .map(|value| {
            match_choice(
                "--style",
                value,
                &[
                    ("classic", ChartStyle::Classic),
                    ("modern", ChartStyle::Modern),
                ],
            )
        })
        .transpose()?;
    let grid_type = flags
        .aspect_grid_type
        .as_deref()
        .map(|value| {
            match_choice(
                "--aspect-grid-type",
                value,
                &[
                    ("list", DoubleChartAspectGridType::List),
                    ("table", DoubleChartAspectGridType::Table),
                ],
            )
        })
        .transpose()?;
    let settings = flags
        .chart_settings
        .as_deref()
        .map(read_chart_settings_file)
        .transpose()?;
    let mut resolved = ResolvedRender {
        variant,
        theme,
        chart_language,
        style,
        grid_type,
        settings,
        ..ResolvedRender::default()
    };
    if flags.no_aspects {
        resolved.include_aspects = Some(false);
    }
    if let Some(raw) = flags.max_aspects.as_deref() {
        resolved.max_aspects = Some(match flags.prepared_max_aspects {
            Some(limit) => limit,
            None => crate::invocation_services::parse_integer(raw)
                .map(|integer| integer.presentation_limit())
                .map_err(|error| {
                    if crate::invocation_services::invalid_integer(&error) {
                        KerykeionError::InvalidConfiguration(format!(
                            "invalid --max-aspects value {}; pass an integer.",
                            py_repr(raw)
                        ))
                    } else {
                        error
                    }
                })?,
        });
    }
    resolved.custom_title = flags.custom_title.clone();
    resolved.padding = flags
        .padding
        .as_deref()
        .map(|raw| parse_count_flag("--padding", raw))
        .transpose()?;
    resolved.external_view = flags.external_view.then_some(true);
    resolved.transparent_background = flags.transparent_background.then_some(true);
    resolved.auto_size = flags.auto_size;
    resolved.degree_indicators = flags.degree_indicators;
    resolved.aspect_icons = flags.aspect_icons;
    resolved.zodiac_ring = flags.zodiac_ring;
    resolved.diurnality = flags.diurnality;
    resolved.show_ephemeris_notes = flags.show_ephemeris_notes.then_some(true);
    resolved.house_position_comparison = flags.house_position_comparison;
    resolved.cusp_position_comparison = flags.cusp_position_comparison.then_some(true);
    Ok(resolved)
}

/// Resolve the render knobs on a subject/chart command, mapping a bad knob
/// to invalid input (exit 4), like the pinned `ValueError` arms.
pub(super) fn resolve_command_render(
    flags: &RenderFlags,
    traceback: bool,
) -> Result<ResolvedRender, Outcome> {
    match resolve_render_flags(flags) {
        Ok(render) => Ok(render),
        Err(error) => Err(fail_with(&error, traceback)),
    }
}

/// Render the cast subject for `format`, mirroring `rendering.render`.
///
/// `text` is the library report verbatim; unlike the pin's `render_text`
/// there is no JSON-fallback branch, because the generator returns the
/// report infallibly (`ReportGenerator::generate_report` has no rejection
/// arm for subjects, so the pin's `None`-means-rejected case is
/// unrepresentable here); `json` is the pretty model dump, wrapped when
/// `--envelope` is set (which needs `json`, like the pinned `ValueError`);
/// `xml` is `to_context`; `svg` wraps the subject in default natal
/// chart data and draws through `ChartDrawer` — the pinned
/// `_emit_subject_or_chart` rule with the requested `--svg-variant`
/// (`full` by default) and the given drawer knobs (never `save_svg`, which
/// writes into the home directory; `-o` writes only where asked, with
/// parents created like the pinned `mkdir(parents=True)`).
/// Report knobs (`--no-aspects`,
/// `--max-aspects`) reach the text report only, like the pinned
/// `report_kwargs`; `json`/`xml` ignore the render knobs.
/// The already-selected backend supplies descriptive catalog metadata only
/// for text with stored stars. Metadata read errors propagate through this
/// Result without another backend, while other formats acquire no catalog.
pub(super) fn render_payload(
    backend: &CliBackend,
    subject: &Subject,
    format: &str,
    opts: EmitOpts,
    warning_strings: &[String],
    render: &ResolvedRender,
) -> Result<String, KerykeionError> {
    if opts.envelope && format != "json" {
        return Err(KerykeionError::InvalidConfiguration(
            crate::profiles::envelope_refusal(format).message,
        ));
    }
    crate::render_dispatch::render(
        &NativeSubjectRender {
            backend,
            opts,
            warning_strings,
        },
        subject,
        format,
        render,
    )
}

/// Native subject services behind the same live format-stage dispatcher.
///
/// Each method retains its existing owner and side effects: envelope clock in
/// JSON only, descriptive catalog in text only, and chart preparation/options
/// in SVG only. Borrowed subject, warning and backend references stay unchanged.
struct NativeSubjectRender<'a> {
    /// Already selected backend, used only by the report service.
    backend: &'a CliBackend,
    /// Existing envelope/output flags, observed without another clock read.
    opts: EmitOpts,
    /// Original warning text, included only by the envelope service.
    warning_strings: &'a [String],
}

impl crate::render_dispatch::RenderPayload for NativeSubjectRender<'_> {
    type Error = KerykeionError;
    type Payload = Subject;
    type Options = ResolvedRender;

    fn json_service(&self, subject: &Subject) -> Result<String, KerykeionError> {
        if self.opts.envelope {
            return envelope_payload(subject, self.warning_strings);
        }
        crate::chart_output::typed_ascii_json(&subject_json::SubjectJson(subject))
            .map(ensure_trailing_newline)
            .map_err(|error| {
                KerykeionError::InternalError(format!("cannot serialize the subject: {error}"))
            })
    }
    fn text_service(
        &self,
        subject: &Subject,
        render: &ResolvedRender,
    ) -> Result<String, KerykeionError> {
        let (include_aspects, max_aspects) = render.report_args();
        let generator = ReportGenerator::with_presentation_limit(
            ReportModel::Subject(subject),
            include_aspects,
            max_aspects,
        );
        let mut report = configured_report(self.backend, generator)?;
        report.push('\n');
        Ok(report)
    }
    fn xml_service(&self, subject: &Subject) -> Result<String, KerykeionError> {
        Ok(ensure_trailing_newline(to_context(ContextValue::Subject(
            subject,
        ))))
    }
    fn svg_service(
        &self,
        subject: &Subject,
        render: &ResolvedRender,
    ) -> Result<String, KerykeionError> {
        let chart_data = create_natal_chart_data(subject, &ChartDataOptions::default())?;
        let drawer = ChartDrawer::with_options(&chart_data, render.drawer_options()?)?;
        let svg = match render.variant {
            SvgVariant::Full => drawer
                .render()
                .map_err(
                    kerykeion_core::rendering::aspect_grids::AspectListError::into_library_error,
                )?
                .svg,
            SvgVariant::Wheel => drawer
                .render_wheel()
                .map_err(
                    kerykeion_core::rendering::aspect_grids::AspectListError::into_library_error,
                )?
                .svg,
            SvgVariant::AspectGrid => drawer
                .render_aspect_grid()
                .map_err(
                    kerykeion_core::rendering::aspect_grids::AspectListError::into_library_error,
                )?
                .svg,
        };
        Ok(ensure_trailing_newline(svg))
    }
}

/// Map a source table IndexError to the CLI's unexpected-error category.
///
/// Keeps the original row diagnostic and exit-1 classification. This boundary
/// transports a report failure; it does not retry rendering or alter model data.
pub(super) fn report_error(
    error: kerykeion_core::reports::report::table::TableError,
) -> KerykeionError {
    KerykeionError::InternalError(error.to_string())
}

/// Render one stored model through the selected backend's metadata service.
///
/// Reuses the core's star-presence query, catalog projection and report policy.
/// Acquires descriptive metadata only for a nonempty stored star list; it does
/// not calculate positions, choose another backend or change model fields.
/// Callers invoke this for text only and retain their existing warning/output
/// handling. Catalog errors propagate unchanged; malformed report rows become
/// an unexpected CLI error before any payload is emitted.
pub(super) fn configured_report(
    backend: &CliBackend,
    generator: ReportGenerator<'_>,
) -> Result<String, KerykeionError> {
    let catalog = if generator.needs_catalog_metadata() {
        backend.discovery_catalog()?
    } else {
        Vec::new()
    };
    generator
        .with_catalog_metadata(&catalog)
        .generate_report(None, None)
        .map_err(report_error)
}

/// Write the payload to `-o` FILE (creating parents, byte-exact, no CRLF
/// translation) or return it for stdout.
///
/// A file failure is invalid input (exit 4), mirroring the pinned `OSError`
/// arm (unknown profile, missing input file, `-o` on a directory).
pub(super) fn deliver_payload(
    payload: impl Into<String>,
    output: Option<&str>,
) -> Result<Option<String>, KerykeionError> {
    let payload = payload.into();
    let Some(destination) = output.filter(|value| !value.is_empty()) else {
        return Ok(Some(payload));
    };
    let path = std::path::Path::new(destination);
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| {
            KerykeionError::InvalidConfiguration(format!(
                "cannot create the output directory for {destination:?}: {error}",
            ))
        })?;
    }
    std::fs::write(path, payload).map_err(|error| {
        KerykeionError::InvalidConfiguration(format!("cannot write {destination:?}: {error}",))
    })?;
    Ok(None)
}

/// Emit one prepared subject's checked calculation and invocation diagnostics.
/// Uses the same renderer/warning/output policy, including each error exit;
/// the context only selects pre-resolved offset execution and prefixes stderr.
///
/// Execute `cast_profile_and_emit` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(super) fn cast_profile_and_emit(
    data: &BirthData,
    format: &str,
    output: Option<&str>,
    opts: EmitOpts,
    render: &ResolvedRender,
    context: &super::profiles::HostProfileContext,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |diagnostics| {
        if let Err(error) = context.emit_diagnostics(&mut |line| diagnostics.diagnostic(line)) {
            return crate::fail_with(&error, opts.traceback);
        }
        cast_and_emit_context(data, format, output, opts, render, context, diagnostics)
    })
}

/// Shared cast/emission policy with the invocation's checked context.
/// Only calculation dispatch differs. Render, model, warning, delivery and exit
/// ordering retain the existing implementation and error behavior.
fn cast_and_emit_context(
    data: &BirthData,
    format: &str,
    output: Option<&str>,
    opts: EmitOpts,
    render: &ResolvedRender,
    context: &super::profiles::HostProfileContext,
    diagnostics: &super::profiles::StoredProfiles<'_>,
) -> Outcome {
    let backend = match current_backend(opts.traceback) {
        Ok(backend) => backend,
        Err(outcome) => return outcome,
    };
    let geonames_transport = context.source_transport(data);
    let calculated =
        geonames_transport.with_warning_output(diagnostics.warning_output(), |transport| {
            context.calculate_with_diagnostics(&backend, data, transport, &mut |message| {
                diagnostics.diagnostic(message)
            })
        });
    let subject = match calculated {
        Ok(subject) => subject,
        Err(error) => return super::profiles::host_profile_failure(error, opts.traceback),
    };

    let warnings = warning_lines(&subject);
    let warning_texts: Vec<String> = warnings
        .iter()
        .map(|line| {
            line.strip_prefix("kerykeion: warning: ")
                .unwrap_or(line)
                .to_owned()
        })
        .collect();
    let rendered = render_payload(&backend, &subject, format, opts, &warning_texts, render);
    emit(PreparedOutput::Subject(rendered), warnings, output, opts)
}

/// Seed a recipe from the inline `natal`/`now` flags: the no-profile arm of
/// `subject_resolver.merge_inputs` before the structured flags.
///
/// Only given flags travel; numbers parse now with the exact texts the
/// inline path reports today (`--lat`/`--lng`/`--altitude` via
/// [`parse_number`], `--seconds` via the `run_natal` range check), so
/// seeding never changes an existing error. `--with`/`--without`/`--set`
/// apply next through the shared helpers (pin order: inline → `--with` →
/// `--without` → `--set`, then the enum canonicalisation), then the mode
/// follows what is actually present: inline `--iso-utc` pins `iso_utc`
/// (winning over `--date`/`--time`, like the pin), else inline
/// `--date`/`--time` pin `birth`, else the recipe-carried mode wins, else
/// the carried moment decides. `now` never fills the moment slots, so its
/// recipe keeps the derived `birth` mode unread (the current-moment factory
/// needs no mode, like the pin's `mode_override` arm ignoring the rest).
pub(super) fn seed_inline_recipe(flags: &BirthFlags) -> Result<ProfileRecipe, KerykeionError> {
    let mut recipe = ProfileRecipe {
        name: flags.name.clone(),
        date: flags.date.clone(),
        time: flags.time.clone(),
        iso_utc_time: flags.iso_utc.clone(),
        tz_str: flags.tz.clone(),
        city: flags.city.clone(),
        nation: flags.nation.clone(),
        online: flags.online,
        zodiac_type: flags.zodiac.clone(),
        sidereal_mode: flags.sidereal_mode.clone(),
        perspective_type: flags.perspective.clone(),
        ..ProfileRecipe::default()
    };
    if let Some(raw) = flags.seconds.as_deref() {
        let seconds: i64 = raw.parse().map_err(|_| {
            KerykeionError::InvalidConfiguration(format!("seconds out of range in {raw:?}"))
        })?;
        recipe.seconds = Some(seconds);
    }
    if let Some(raw) = flags.lat.as_deref() {
        recipe.lat = Some(parse_number(raw, "--lat")?);
    }
    if let Some(raw) = flags.lng.as_deref() {
        recipe.lng = Some(parse_number(raw, "--lng")?);
    }
    if let Some(raw) = flags.altitude.as_deref() {
        recipe.altitude = Some(parse_number(raw, "--altitude")?);
    }
    if flags.houses.is_some() {
        recipe.houses_system_identifier =
            resolve_house_system(flags.houses.as_deref())?.map(|system| system.code().to_string());
    }
    if flags.points.is_some() {
        recipe.active_points = resolve_points(flags.points.as_deref())?;
    }
    if flags.fixed_stars.is_some() {
        recipe.active_fixed_stars = resolve_fixed_stars(flags.fixed_stars.as_deref())?;
    }
    apply_calc_flag_pair(&mut recipe, &flags.with_flags, &flags.without_flags)?;
    apply_set_flag_list(&mut recipe, &flags.set_flags)?;
    canonicalize_recipe_enums(&mut recipe)?;
    if flags.iso_utc.is_some() {
        recipe.mode = Some("iso_utc".to_owned());
    } else if flags.date.is_some() || flags.time.is_some() {
        recipe.mode = Some("birth".to_owned());
    } else if recipe.mode.is_none() {
        recipe.mode = Some(
            if recipe.iso_utc_time.is_some() {
                "iso_utc"
            } else {
                "birth"
            }
            .to_owned(),
        );
    }
    Ok(recipe)
}

#[cfg(test)]
mod render_stage_tests {
    use super::*;
    use crate::render_options::raw_settings::RawJson;

    #[test]
    fn native_json_keeps_chart_settings_deferred_and_envelope_guard_first() {
        let subject: Subject = serde_json::from_str(include_str!(
            "../../../validation/references/reference-chartdata/first_subject.json"
        ))
        .unwrap();
        let backend =
            CliBackend::select(kerykeion_core::backend::engine_selection::EngineKind::LibEphemeris)
                .unwrap();
        // Source-valid raw settings are rejected only by the eventual SVG
        // drawer. JSON does not create chart data, materialize the settings,
        // acquire report metadata or generate an envelope timestamp.
        let render = ResolvedRender {
            settings: Some(ChartSettingsOverlay {
                path: "unused-json-settings".into(),
                sections: vec![("colors_settings".into(), RawJson::Null)],
            }),
            ..ResolvedRender::default()
        };
        assert!(render.drawer_options().is_err());
        let output = render_payload(
            &backend,
            &subject,
            "json",
            EmitOpts::default(),
            &[],
            &render,
        )
        .unwrap();
        let json: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(json["name"], subject.name);
        assert!(output.ends_with('\n'));
        let error = render_payload(
            &backend,
            &subject,
            "svg",
            EmitOpts {
                envelope: true,
                ..EmitOpts::default()
            },
            &[],
            &render,
        )
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "--envelope wraps the payload in a JSON object; it needs --format json (or an -o path ending in .json), not 'svg'."
        );
    }
}

#[cfg(test)]
mod chart_settings_host_io_tests {
    use super::*;
    use crate::invocation_io::{CommandInput, HostCommandInput};
    use crate::invocation_services::{self, CommandServices};
    use std::{
        io,
        path::{Path, PathBuf},
        sync::{Arc, Mutex},
    };

    /// A supplied reader owns its actual success/failure for the original path.
    /// Its NulError backing is deliberately not an intrinsic host-open marker.
    struct Supplied {
        fail: bool,
        paths: Mutex<Vec<PathBuf>>,
    }
    impl CommandInput for Supplied {
        fn read_file(&self, path: &Path) -> io::Result<Vec<u8>> {
            self.paths.lock().unwrap().push(path.to_path_buf());
            if self.fail {
                let cause = std::ffi::CString::new(path.as_os_str().as_encoded_bytes())
                    .expect_err("the supplied path contains the original NUL");
                Err(io::Error::new(io::ErrorKind::InvalidInput, cause))
            } else {
                Ok(b"{}".to_vec())
            }
        }
    }

    /// Host open rejects a NUL as an uncaught plain ValueError; supplied readers
    /// still receive the original path, and ordinary OSError keeps its wrapper.
    #[test]
    fn chart_settings_host_nul_preserves_supplied_reader_and_oserror_boundaries() {
        let path = "settings\0.json";
        let host = invocation_services::with_services(Arc::new(CommandServices::default()), || {
            read_chart_settings_file(path).unwrap_err()
        });
        // The public host byte service keeps its old IO signature/text/kind for
        // non-settings consumers, even when settings project a builtin error.
        let ordinary = std::fs::read(path).unwrap_err();
        let host_io = HostCommandInput.read_file(Path::new(path)).unwrap_err();
        assert_eq!(host_io.kind(), ordinary.kind());
        assert_eq!(host_io.raw_os_error(), ordinary.raw_os_error());
        assert_eq!(host_io.to_string(), ordinary.to_string());

        for fail in [false, true] {
            let input = Arc::new(Supplied {
                fail,
                paths: Mutex::new(Vec::new()),
            });
            let services = Arc::new(CommandServices {
                input: Some(input.clone()),
                ..Default::default()
            });
            let result =
                invocation_services::with_services(services, || read_chart_settings_file(path));
            assert_eq!(*input.paths.lock().unwrap(), [PathBuf::from(path)]);
            if fail {
                let cause = std::ffi::CString::new(path.as_bytes()).unwrap_err();
                let error = result.unwrap_err();
                assert!(matches!(error, KerykeionError::InvalidConfiguration(_)));
                assert_eq!(
                    error.to_string(),
                    format!("--chart-settings: cannot read {} ({cause})", py_repr(path))
                );
            } else {
                let settings = result.unwrap();
                assert_eq!(settings.path, path);
                assert!(settings.sections.is_empty());
            }
        }

        let missing = std::env::temp_dir()
            .join(format!(
                "kerykeion-missing-chart-settings-{}",
                std::process::id()
            ))
            .join("missing.json");
        assert!(!missing.exists());
        let missing = missing.to_str().unwrap();
        let error =
            invocation_services::with_services(Arc::new(CommandServices::default()), || {
                read_chart_settings_file(missing).unwrap_err()
            });
        assert!(matches!(error, KerykeionError::InvalidConfiguration(_)));
        assert!(error.to_string().starts_with(&format!(
            "--chart-settings: cannot read {} (",
            py_repr(missing)
        )));
        assert!(error.to_string().contains("No such file or directory"));

        assert_eq!(host.to_string(), "The input path contains a null byte");
        assert!(matches!(host, KerykeionError::InvalidValue(_)));
        let source = std::error::Error::source(&host).expect("the host path check owns the cause");
        assert!(source.is::<std::ffi::NulError>());
    }
}
