//! Actual chart/drawer/report/strategy/moon results acquired before output.
//! Existing coercion, profile, factory and rendering owners execute unchanged;
//! only their actual return values and print side effects cross the late boundary.
use super::*;

/// Original callable result classes; large native models remain boxed.
pub(crate) enum Model {
    ChartData(Box<ChartData>),
    Text(String),
    None,
    Dominants(Box<Dominants>),
    Moon(Box<MoonPhaseOverview>),
}
/// Actual result and existing backend context, without serialization or format
/// selection. Stdout contains only the method's already-performed print effect.
pub(crate) struct Acquired {
    pub(crate) model: Model,
    pub(crate) backend: Option<CliBackend>,
    pub(crate) stdout: String,
}
/// Exact finite family of chart-related public callable targets.
pub(crate) fn owns(spec: &str) -> bool {
    matches!(
        spec,
        "ChartDataFactory.create_chart_data"
            | "ChartDataFactory.create_natal_chart_data"
            | "ChartDataFactory.create_synastry_chart_data"
            | "ChartDataFactory.create_transit_chart_data"
            | "ChartDataFactory.create_progression_chart_data"
            | "ChartDataFactory.create_composite_chart_data"
            | "ChartDataFactory.create_return_chart_data"
            | "ChartDataFactory.create_single_wheel_return_chart_data"
            | "ChartDrawer.generate_svg_string"
            | "ChartDrawer.generate_wheel_only_svg_string"
            | "ChartDrawer.generate_aspect_grid_only_svg_string"
            | "ChartDrawer.save_svg"
            | "ChartDrawer.save_wheel_only_svg_file"
            | "ChartDrawer.save_aspect_grid_only_svg_file"
            | "ChartDrawer.set_up_theme"
            | "ReportGenerator.generate_report"
            | "ReportGenerator.print_report"
            | "BaseDominantStrategy.compute"
            | "BaseDominantStrategy.build_model"
            | "MoonPhaseDetailsFactory.from_subject"
    )
}
/// Acquire through actual argument/model/factory services before any format
/// resolution. Pure document/drawer/report and base-build paths need no store;
/// profile-backed paths retain their existing store/backend order and errors.
pub(crate) fn acquire(
    profiles: &crate::profiles::StoredProfiles<'_>,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
    store_override: Option<&Path>,
) -> Result<Acquired, Outcome> {
    let spec = invoked.spec.as_str();
    if spec.starts_with("ChartDrawer.") {
        let mut stdout = Vec::new();
        let result = drawer(profiles, invoked, globals, &mut stdout);
        // This private sink receives only the adapter's formatted UTF-8 warning
        // strings; raw response/image bytes never reach its Write interface.
        let stdout = String::from_utf8(stdout)
            .expect("native SVG diagnostics contain only formatted UTF-8 text");
        return match result {
            Ok(model) => Ok(Acquired {
                model,
                backend: None,
                stdout,
            }),
            Err(mut outcome) => {
                outcome.stdout = format!("{stdout}{}", outcome.stdout);
                Err(outcome)
            }
        };
    }
    if spec.starts_with("ReportGenerator.") {
        return report(invoked, globals);
    }
    if spec == "BaseDominantStrategy.build_model" {
        return strategy(profiles, None, None, invoked, globals).map(|model| Acquired {
            model,
            backend: None,
            stdout: String::new(),
        });
    }
    // Without supplied profiles there is no earlier subject-resolution stage.
    // Drawer/report and base-build entries bind at their own constructor stages
    // above. The remaining base-compute constructor is the empty object one;
    // bind it before the method, without acquiring body services or options.
    if !invoked
        .kwargs
        .iter()
        .any(|(_, value)| matches!(value, CallArgValue::Subject(_)))
    {
        if invoked.needs_instance {
            call_required_arguments(invoked, true)
                .map_err(|error| fail_with(&error, globals.traceback))?;
        }
        call_required_arguments(invoked, false)
            .map_err(|error| fail_with(&error, globals.traceback))?;
    }
    let store = crate::resolve_store(store_override, globals.traceback)?;
    let backend = current_backend(globals.traceback)?;
    let model = match spec {
        "ChartDataFactory.create_chart_data"
        | "ChartDataFactory.create_natal_chart_data"
        | "ChartDataFactory.create_synastry_chart_data"
        | "ChartDataFactory.create_transit_chart_data"
        | "ChartDataFactory.create_progression_chart_data" => {
            chart_data(profiles, &backend, &store, invoked, globals)
        }
        "ChartDataFactory.create_composite_chart_data"
        | "ChartDataFactory.create_return_chart_data"
        | "ChartDataFactory.create_single_wheel_return_chart_data" => {
            chart_data_trio(profiles, &backend, &store, invoked, globals)
        }
        "BaseDominantStrategy.compute" => {
            strategy(profiles, Some(&backend), Some(&store), invoked, globals)
        }
        "MoonPhaseDetailsFactory.from_subject" => {
            moon(profiles, &backend, &store, invoked, globals)
        }
        _ => Err(fail_with(
            &KerykeionError::InternalError(format!("unsupported chart callable {spec}")),
            globals.traceback,
        )),
    }?;
    Ok(Acquired {
        model,
        backend: Some(backend),
        stdout: String::new(),
    })
}

/// Acquire supplied quintet subjects in flag order, then bind the method before
/// options and the unchanged typed factory. Absent required slots do not prevent
/// a supplied later profile from resolving; no profile is calculated twice.
fn chart_data(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    let spec = invoked.spec.as_str();
    let (first_slot, second_slot): (&str, Option<&str>) = match spec {
        "ChartDataFactory.create_chart_data" | "ChartDataFactory.create_synastry_chart_data" => {
            ("first_subject", Some("second_subject"))
        }
        "ChartDataFactory.create_natal_chart_data" => ("subject", None),
        "ChartDataFactory.create_transit_chart_data" => ("natal_subject", Some("transit_subject")),
        "ChartDataFactory.create_progression_chart_data" => {
            ("natal_subject", Some("progressed_subject"))
        }
        _ => {
            return Err(fail_with(
                &KerykeionError::InternalError(format!(
                    "call chart-data dispatch reached for {spec}"
                )),
                globals.traceback,
            ));
        }
    };
    if matches!(
        spec,
        "ChartDataFactory.create_chart_data" | "ChartDataFactory.create_natal_chart_data"
    ) {
        return canonical_chart_data(
            profiles,
            backend,
            store,
            invoked,
            globals,
            first_slot,
            second_slot,
        );
    }
    let first = call_optional_subject_slot(
        profiles,
        backend,
        store,
        crate::CallSubjectSlot {
            spec,
            name: first_slot,
            profile_flag: "-s",
            kwargs: &invoked.kwargs,
        },
        globals.traceback,
    )?;
    let second = match second_slot {
        Some(slot) => call_optional_subject_slot(
            profiles,
            backend,
            store,
            crate::CallSubjectSlot {
                spec,
                name: slot,
                profile_flag: "-S",
                kwargs: &invoked.kwargs,
            },
            globals.traceback,
        )?,
        None => None,
    };
    call_required_arguments(invoked, false)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let first = first.expect("required first subject acquired before method binding");
    // The synastry convenience entry enables the relationship score by
    // default, like the pin; the generic dispatcher stays opt-in.
    let options = match call_chart_data_options(
        spec,
        &invoked.kwargs,
        spec == "ChartDataFactory.create_synastry_chart_data",
    ) {
        Ok(options) => options,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let data = match match spec {
        "ChartDataFactory.create_chart_data" => {
            let raw = match call_opt_string(spec, &invoked.kwargs, "chart_type") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let Some(raw) = raw else {
                return Err(fail_with(
                    &KerykeionError::InvalidConfiguration(format!(
                        "{spec} needs --param chart_type=<type> (Natal, Synastry, Transit, Composite, DualReturnChart, SingleReturnChart, Progression)"
                    )),
                    globals.traceback,
                ));
            };
            let chart_type = match ChartType::parse(&raw) {
                Ok(chart_type) => chart_type,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            create_chart_data(chart_type, &first, second.as_deref(), &options)
        }
        "ChartDataFactory.create_natal_chart_data" => create_natal_chart_data(&first, &options),
        "ChartDataFactory.create_synastry_chart_data" => {
            let second = second.expect("required second subject acquired before method binding");
            create_synastry_chart_data(&first, &second, &options)
        }
        "ChartDataFactory.create_transit_chart_data" => {
            let second = second.expect("required second subject acquired before method binding");
            create_transit_chart_data(&first, &second, &options)
        }
        "ChartDataFactory.create_progression_chart_data" => {
            let second = second.expect("required second subject acquired before method binding");
            create_progression_chart_data(&first, &second, &options)
        }
        _ => unreachable!("specs filtered above"),
    } {
        Ok(data) => data,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    // The JSON payload is the inner model dump (flat, like the pin's
    // `model_dump`), never the Rust `ChartData` enum wrapper.
    Ok(Model::ChartData(Box::new(data)))
}

/// Acquire the two declared AnySubject convenience/generic entries.
/// Subject files use the canonical class reader before options, like the old
/// dated reader; the existing factory owns kind checks and all calculations.
fn canonical_chart_data(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
    first_slot: &str,
    second_slot: Option<&str>,
) -> Result<Model, Outcome> {
    let spec = invoked.spec.as_str();
    let first = if call_kw(&invoked.kwargs, first_slot).is_some() {
        Some(call_canonical_subject_slot(
            profiles,
            backend,
            store,
            crate::CallSubjectSlot {
                spec,
                name: first_slot,
                profile_flag: "-s",
                kwargs: &invoked.kwargs,
            },
            globals.traceback,
            true,
        )?)
    } else {
        None
    };
    // Null has already passed the declared Optional coercion. Only an
    // optional subject slot in the real signature may share its omitted None;
    // required/unadmitted values still reach the original subject reader.
    let target = crate::call::cli_targets::resolve_target(spec)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let second = match second_slot {
        Some(slot)
            if matches!(
                call_kw(&invoked.kwargs, slot),
                Some(CallArgValue::Param(CoercedValue::Null))
            ) && target
                .method_params
                .iter()
                .any(|parameter| parameter.name == slot && !parameter.required) =>
        {
            None
        }
        Some(slot) if call_kw(&invoked.kwargs, slot).is_some() => {
            Some(call_canonical_subject_slot(
                profiles,
                backend,
                store,
                crate::CallSubjectSlot {
                    spec,
                    name: slot,
                    profile_flag: "-S",
                    kwargs: &invoked.kwargs,
                },
                globals.traceback,
                false,
            )?)
        }
        _ => None,
    };
    call_required_arguments(invoked, false)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let first = first.expect("required canonical first subject acquired before method binding");
    let options = call_chart_data_options(spec, &invoked.kwargs, false)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let kind = if spec == "ChartDataFactory.create_natal_chart_data" {
        ChartType::Natal
    } else {
        let raw = call_required_string(spec, &invoked.kwargs, "chart_type")
            .map_err(|error| fail_with(&error, globals.traceback))?;
        ChartType::parse(&raw).map_err(|error| fail_with(&error, globals.traceback))?
    };
    kerykeion_core::subjects::chart_data::create_chart_data_with_models(
        kind,
        first.as_ref(),
        second
            .as_ref()
            .map(kerykeion_core::subjects::chart_data::AnySubject::as_ref),
        &options,
    )
    .map(|data| Model::ChartData(Box::new(data)))
    .map_err(|error| fail_with(&error, globals.traceback))
}

/// Existing composite/return trio over current document/profile services.
fn chart_data_trio(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    let spec = invoked.spec.as_str();
    // The Source dispatcher resolves supplied profiles before method binding.
    // Retain this one acquired subject for the body rather than resolving again.
    let natal = if spec == "ChartDataFactory.create_return_chart_data"
        && call_kw(&invoked.kwargs, "natal_subject").is_some()
    {
        Some(Box::new(call_subject_slot(
            profiles,
            backend,
            store,
            crate::CallSubjectSlot {
                spec,
                name: "natal_subject",
                profile_flag: "-s",
                kwargs: &invoked.kwargs,
            },
            globals.traceback,
        )?))
    } else {
        None
    };
    call_required_arguments(invoked, false)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let options = match call_chart_data_options(spec, &invoked.kwargs, false) {
        Ok(options) => options,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let data = match match spec {
        "ChartDataFactory.create_composite_chart_data" => {
            let document = match call_required_model_document(invoked, "composite_subject") {
                Ok(document) => document,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let composite = match call_composite_document(spec, document) {
                Ok(composite) => composite,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            create_composite_chart_data(&composite, &options)
        }
        "ChartDataFactory.create_return_chart_data" => {
            let natal = natal
                .as_deref()
                .expect("required natal subject acquired before method binding");
            let document = match call_required_model_document(invoked, "return_subject") {
                Ok(document) => document,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let returned = match call_return_document(spec, document) {
                Ok(returned) => returned,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            create_return_chart_data(natal, &returned, &options)
        }
        "ChartDataFactory.create_single_wheel_return_chart_data" => {
            let document = match call_required_model_document(invoked, "return_subject") {
                Ok(document) => document,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let returned = match call_return_document(spec, document) {
                Ok(returned) => returned,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            create_single_wheel_return_chart_data(&returned, &options)
        }
        _ => {
            return Err(fail_with(
                &KerykeionError::InternalError(format!(
                    "call chart-data trio dispatch reached for {spec}"
                )),
                globals.traceback,
            ));
        }
    } {
        Ok(data) => data,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(Model::ChartData(Box::new(data)))
}

/// Existing Moon subject factory, returning the actual overview without report/JSON work.
fn moon(
    profiles: &crate::profiles::StoredProfiles<'_>,
    auto_backend: &CliBackend,
    store: &Path,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    let spec = invoked.spec.as_str();
    debug_assert!(spec == "MoonPhaseDetailsFactory.from_subject");
    let subject = call_subject_slot(
        profiles,
        auto_backend,
        store,
        crate::CallSubjectSlot {
            spec,
            name: "subject",
            profile_flag: "-s",
            kwargs: &invoked.kwargs,
        },
        globals.traceback,
    )?;
    call_required_arguments(invoked, false)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let using_default_location =
        match call_bool_or(spec, &invoked.kwargs, "using_default_location", false) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
    // The declared int coercer already checks i64 capacity. Keep precision as
    // metadata rather than passing it through the unrelated civil-year reader.
    let location_precision = if matches!(
        call_kw(&invoked.kwargs, "location_precision"),
        Some(CallArgValue::Param(CoercedValue::Null))
    ) {
        0
    } else {
        match call_int_or(spec, &invoked.kwargs, "location_precision", 0) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        }
    };
    let model = match MoonPhaseDetailsFactory::from_subject(
        auto_backend,
        &subject,
        using_default_location,
        location_precision,
    ) {
        Ok(model) => model,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(Model::Moon(Box::new(model)))
}

/// Construct the actual drawer before invoking its selected method. String
/// methods return strings; save/theme methods retain their original None result.
/// Existing checked render/file errors propagate before output selection.
fn drawer(
    profiles: &crate::profiles::StoredProfiles<'_>,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
    stdout: &mut Vec<u8>,
) -> Result<Model, Outcome> {
    let spec = invoked.spec.as_str();
    let failure = |error: KerykeionError| fail_with(&error, globals.traceback);
    call_required_arguments(invoked, true).map_err(failure)?;
    let stored = call_stored_chart_document(invoked, "chart_data").map_err(failure)?;
    let typed = if stored.is_none() {
        let document = call_required_model_document(invoked, "chart_data").map_err(failure)?;
        Some(call_chart_data_document(spec, &document).map_err(failure)?)
    } else {
        None
    };
    let options = call_drawer_options(spec, &invoked.kwargs).map_err(failure)?;
    let drawer = match &stored {
        Some(data) => ChartDrawer::with_stored_options(data, options),
        None => ChartDrawer::with_options(typed.as_ref().expect("selected typed chart"), options),
    }
    .map_err(failure)?;
    call_required_arguments(invoked, false).map_err(failure)?;
    let mut postprocess = |svg: &str, minify, css| {
        let mut resources = crate::svg_rasters::NativeSvgResources::lazy(&mut *stdout);
        let (svg, notice) =
            kerykeion_core::rendering::charts::apply_svg_post_processing_with_notices(
                svg,
                minify,
                css,
                &mut resources,
            );
        if let Some(notice) = notice {
            profiles
                .diagnostic(&format!("WARNING:root:{notice}"))
                .map_err(kerykeion_core::rendering::aspect_grids::AspectListError::Application)?;
        }
        Ok(svg)
    };
    match spec {
        "ChartDrawer.generate_svg_string"
        | "ChartDrawer.generate_wheel_only_svg_string"
        | "ChartDrawer.generate_aspect_grid_only_svg_string" => {
            let render = call_drawer_render_options(spec, &invoked.kwargs).map_err(failure)?;
            let rendered = match spec {
                "ChartDrawer.generate_svg_string" => {
                    drawer.render_with_postprocessor(&render, &mut postprocess)
                }
                "ChartDrawer.generate_wheel_only_svg_string" => {
                    drawer.render_wheel_with_postprocessor(&render, &mut postprocess)
                }
                _ => drawer.render_aspect_grid_with_postprocessor(&render, &mut postprocess),
            }
            .map_err(|error| failure(error.into_library_error()))?;
            Ok(Model::Text(rendered.svg))
        }
        "ChartDrawer.save_svg"
        | "ChartDrawer.save_wheel_only_svg_file"
        | "ChartDrawer.save_aspect_grid_only_svg_file" => {
            let render = call_drawer_render_options(spec, &invoked.kwargs).map_err(failure)?;
            let path = call_opt_output_path(spec, &invoked.kwargs).map_err(failure)?;
            let filename = call_opt_string(spec, &invoked.kwargs, "filename").map_err(failure)?;
            match spec {
                "ChartDrawer.save_svg" => drawer.save_svg_with_postprocessor(
                    path.as_deref(),
                    filename.as_deref(),
                    &render,
                    &mut postprocess,
                ),
                "ChartDrawer.save_wheel_only_svg_file" => drawer.save_wheel_svg_with_postprocessor(
                    path.as_deref(),
                    filename.as_deref(),
                    &render,
                    &mut postprocess,
                ),
                _ => drawer.save_aspect_grid_svg_with_postprocessor(
                    path.as_deref(),
                    filename.as_deref(),
                    &render,
                    &mut postprocess,
                ),
            }
            .map_err(failure)?;
            Ok(Model::None)
        }
        "ChartDrawer.set_up_theme" => {
            match call_kw(&invoked.kwargs, "theme") {
                None | Some(CallArgValue::Param(CoercedValue::Null)) => {}
                Some(CallArgValue::Param(CoercedValue::Str(name))) => {
                    ChartThemeName::parse(name).map_err(failure)?;
                }
                Some(CallArgValue::Subject(_)) => {
                    return Err(failure(KerykeionError::InternalError(format!(
                        "call target {spec} bound a subject to non-subject parameter \"theme\""
                    ))));
                }
                Some(other) => {
                    return Err(failure(KerykeionError::InvalidConfiguration(format!(
                        "{spec}: parameter \"theme\" expects a theme name, got {other:?}"
                    ))));
                }
            }
            Ok(Model::None)
        }
        _ => Err(failure(KerykeionError::InternalError(format!(
            "call drawer dispatch reached for {spec}"
        )))),
    }
}

/// Invoke the existing report service exactly once before emitting its returned
/// string/None. Required catalog metadata belongs to this method invocation,
/// even when the later output is JSON or invalid. Print output is retained for
/// the common outcome owner, so later formatting/IO failures cannot erase it.
fn report(
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Acquired, Outcome> {
    let spec = invoked.spec.as_str();
    let failure = |error: KerykeionError| fail_with(&error, globals.traceback);
    call_required_arguments(invoked, true).map_err(failure)?;
    let model = if let Some(stored) =
        call_stored_chart_document(invoked, "model").map_err(failure)?
    {
        CallReportModel::StoredChart(Box::new(stored))
    } else if let Some(stored) =
        call_stored_profections_document(invoked, "model").map_err(failure)?
    {
        CallReportModel::StoredProfections(Box::new(stored))
    } else if let Some(stored) = call_stored_firdaria_document(invoked, "model").map_err(failure)? {
        CallReportModel::StoredFirdaria(Box::new(stored))
    } else if let Some(stored) = call_stored_moon_document(invoked, "model").map_err(failure)? {
        CallReportModel::StoredMoon(Box::new(stored))
    } else if let Some(stored) = call_stored_horary_document(invoked, "model").map_err(failure)? {
        CallReportModel::StoredHorary(Box::new(stored))
    } else if let Some(stored) =
        call_stored_dominants_document(invoked, "model").map_err(failure)?
    {
        CallReportModel::StoredDominants(Box::new(stored))
    } else if let Some(stored) =
        call_stored_releasing_document(invoked, "model").map_err(failure)?
    {
        CallReportModel::StoredReleasing(Box::new(stored))
    } else {
        let document = call_required_model_document(invoked, "model").map_err(failure)?;
        let selected_model = match call_kw(&invoked.kwargs, "model") {
            Some(CallArgValue::Param(
                CoercedValue::ModelDocument { model, .. }
                | CoercedValue::RawModelDocument { model, .. },
            )) => model.as_str(),
            _ => {
                return Err(failure(KerykeionError::InternalError(
                    "report document lost its coerced model declaration".into(),
                )));
            }
        };
        call_report_model(spec, selected_model, &document).map_err(failure)?
    };
    let include_aspects =
        call_bool_or(spec, &invoked.kwargs, "include_aspects", true).map_err(failure)?;
    let limit = call_opt_max_aspects(spec, &invoked.kwargs, "max_aspects").map_err(failure)?;
    let method_include =
        call_opt_bool(spec, &invoked.kwargs, "include_aspects").map_err(failure)?;
    let probe = ReportGenerator::with_defaults(report_model_view(&model));
    let backend = if probe.needs_catalog_metadata() {
        Some(current_backend(globals.traceback)?)
    } else {
        None
    };
    let catalog = match backend.as_ref() {
        Some(backend) => backend.discovery_catalog().map_err(failure)?,
        None => Vec::new(),
    };
    let report =
        ReportGenerator::with_presentation_limit(report_model_view(&model), include_aspects, limit)
            .with_catalog_metadata(&catalog);
    call_required_arguments(invoked, false).map_err(failure)?;
    let text = report
        .generate_report(method_include, None)
        .map_err(|error| failure(crate::output::report_error(error)))?;
    match spec {
        "ReportGenerator.generate_report" => Ok(Acquired {
            model: Model::Text(text),
            backend,
            stdout: String::new(),
        }),
        "ReportGenerator.print_report" => Ok(Acquired {
            model: Model::None,
            backend,
            stdout: format!("{text}\n"),
        }),
        _ => Err(failure(KerykeionError::InternalError(format!(
            "call report dispatch reached for {spec}"
        )))),
    }
}

/// Preserve the base strategy's actual abstract compute error and model builder.
/// Only compute consumes a subject/backend; a build result remains a native
/// Dominants model until the selected renderer needs its fields.
fn strategy(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: Option<&CliBackend>,
    store: Option<&Path>,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    let spec = invoked.spec.as_str();
    let failure = |error: KerykeionError| fail_with(&error, globals.traceback);
    if spec == "BaseDominantStrategy.compute" {
        let (Some(backend), Some(store)) = (backend, store) else {
            return Err(failure(KerykeionError::InternalError(
                "base compute has no acquisition context".into(),
            )));
        };
        let _subject = call_optional_subject_slot(
            profiles,
            backend,
            store,
            crate::CallSubjectSlot {
                spec,
                name: "subject",
                profile_flag: "-s",
                kwargs: &invoked.kwargs,
            },
            globals.traceback,
        )?;
        // The base class has no custom constructor; the resolved subject stays
        // owned until the actual abstract method has completed.
        call_required_arguments(invoked, true).map_err(failure)?;
        call_required_arguments(invoked, false).map_err(failure)?;
        return Err(failure(KerykeionError::InternalError(
            "BaseDominantStrategy must implement compute(subject, config).".into(),
        )));
    }
    if spec == "BaseDominantStrategy.build_model" {
        call_required_arguments(invoked, true).map_err(failure)?;
        call_required_arguments(invoked, false).map_err(failure)?;
        let categories = call_strategy_categories(spec, &invoked.kwargs).map_err(failure)?;
        let breakdown = call_strategy_breakdown(spec, &invoked.kwargs).map_err(failure)?;
        let model =
            build_json_dominants_model("base", None, categories, &breakdown).map_err(failure)?;
        return Ok(Model::Dominants(Box::new(model)));
    }
    Err(failure(KerykeionError::InternalError(format!(
        "call strategy dispatch reached for {spec}"
    ))))
}
