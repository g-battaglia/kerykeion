//! Internal cli call charts implementation.

mod acquisition;
pub(crate) use acquisition::{Model, acquire, owns};

use kerykeion_core::reports::report::presentation::PresentationLimit;

use crate::{
    BreakdownItem, CallArgValue, CallReportModel, CelestialPointSetting, ChartAspectSetting,
    ChartData, ChartDataOptions, ChartDrawer, ChartDrawerOptions, ChartLanguage, ChartStyle,
    ChartThemeName, ChartType, CliBackend, CoercedValue, CompositeSubject, DistributionMethod,
    Dominants, DoubleChartAspectGridType, Firdaria, GlobalFlags, GlyphSize, HoraryIndicators,
    KerykeionError, MoonPhaseDetailsFactory, MoonPhaseOverview, MutualReceptions,
    OrbAdjustmentStrategy, Outcome, Path, PathBuf, Profections, ReportGenerator, ReportModel,
    ReturnSubject, Subject, SvgRenderOptions, ZodiacalReleasing, build_json_dominants_model,
    call_bool_or, call_int_or, call_kw, call_literal_or, call_opt_active_aspects, call_opt_bool,
    call_opt_float, call_opt_string, call_opt_string_list, call_opt_weight_map,
    call_point_orb_adjustments, call_required_string, call_subject_slot, check_axis_orb_limit,
    composite_from_model_document, create_chart_data, create_composite_chart_data,
    create_natal_chart_data, create_progression_chart_data, create_return_chart_data,
    create_single_wheel_return_chart_data, create_synastry_chart_data, create_transit_chart_data,
    current_backend, fail_with, return_subject_from_model_document,
};

/// The shared chart-data options for a `call` chart-data target.
///
/// Only the given `--param` values travel (`active_points=` as plain
/// names, stars included, like `analysis aspects`; `active_aspects=` as
/// `{name, orb}` objects; `axis_orb_limit=` through the shared axis check;
/// `point_orb_adjustments=` / `point_orb_adjustment_strategy=` defaulting
/// to `"max_explicit"`; `distribution_method=` defaulting to `"weighted"`;
/// `custom_distribution_weights=` as a JSON object), so absent params take
/// the per-chart-type library defaults. The two inclusion flags default
/// like the source dispatcher (`include_house_comparison` true,
/// `include_relationship_score` false); the synastry convenience entry
/// passes its own `True` score default, like the pin.
fn call_chart_data_options(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    include_relationship_score_default: bool,
) -> Result<ChartDataOptions, KerykeionError> {
    let point_names = call_opt_string_list(spec, kwargs, "active_points")?;
    let active_aspects = call_opt_active_aspects(spec, kwargs, "active_aspects")?;
    let axis_orb_limit = call_opt_float(spec, kwargs, "axis_orb_limit")?;
    check_axis_orb_limit(axis_orb_limit)?;
    let adjustments = call_point_orb_adjustments(spec, kwargs, "point_orb_adjustments")?;
    let strategy_name = call_literal_or(
        spec,
        kwargs,
        "point_orb_adjustment_strategy",
        "max_explicit",
    )?;
    let strategy = OrbAdjustmentStrategy::parse(strategy_name.as_str())?;
    let distribution_name = call_literal_or(spec, kwargs, "distribution_method", "weighted")?;
    let distribution = DistributionMethod::parse(&distribution_name)?;
    let weights = call_opt_weight_map(spec, kwargs, "custom_distribution_weights")?;
    let include_house_comparison = call_bool_or(spec, kwargs, "include_house_comparison", true)?;
    let include_relationship_score = call_bool_or(
        spec,
        kwargs,
        "include_relationship_score",
        include_relationship_score_default,
    )?;
    Ok(ChartDataOptions {
        score_version: kerykeion_core::analysis::relationship::ScoreVersion::parse(
            &call_literal_or(spec, kwargs, "score_version", "v2")?,
        )?,
        active_points: point_names,
        active_aspects,
        axis_orb_limit,
        point_orb_adjustments: adjustments,
        orb_strategy: strategy,
        distribution_method: distribution,
        custom_weights: weights,
        include_house_comparison,
        include_relationship_score,
    })
}

/// Acquire a supplied dated subject without interpreting an absent required key.
/// Profile flags retain their original order/name; present values, including
/// null, pass through the existing subject reader. The caller keeps the boxed
/// result and binds the complete signature only after supplied profiles finish.
/// This helper does not supply defaults or validate the chart's options.
fn call_optional_subject_slot(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    request: crate::CallSubjectSlot<'_>,
    traceback: bool,
) -> Result<Option<Box<Subject>>, Outcome> {
    if call_kw(request.kwargs, request.name).is_none() {
        return Ok(None);
    }
    call_subject_slot(profiles, backend, store, request, traceback)
        .map(Box::new)
        .map(Some)
}

/// Enforce required keys at one selected callable entry using the real registry.
/// Constructor and method stages remain separate: callers select the stage only
/// after its preceding profile/constructor work has completed. The shared core
/// collector owns required/default/kind/order handling; the existing formatter
/// retains TypeError wording. No parameter-name table or argument coercion is
/// repeated, and present values (including null) stay bound.
pub(crate) fn call_required_arguments(
    invoked: &crate::call::cli_call::InvokePlan,
    constructor: bool,
) -> Result<(), KerykeionError> {
    let target = crate::call::cli_targets::resolve_target(&invoked.spec)?;
    let (parameters, callable) = if constructor {
        (target.init_params, format!("{}.__init__", target.owner))
    } else {
        (target.method_params, invoked.spec.clone())
    };
    if let Some((kind, missing)) =
        crate::call::cli_call::missing_required_arguments(parameters, invoked)
    {
        return Err(crate::call_techniques::missing_method_args(
            &callable, &missing, kind,
        ));
    }
    Ok(())
}

/// Read one required `--param` model-document JSON file for `call`.
///
/// The pin's file-backed model coercion needs a path to a JSON file (a
/// missing entry is the missing-argument `TypeError`; anything else is the
/// coercion failure). The existing invocation plan selects the constructor's
/// qualified `__init__` name for instance methods, or the method name otherwise.
/// Requiredness stays at acquisition, before the required model read or output;
/// the caller deserializes supplied documents with the expected shape named on
/// failure. Lossless documents use this same typed boundary's checked projection;
/// unsupported integer capacity remains an explicit error. No missing model is
/// defaulted or synthesized.
fn call_required_model_document(
    invoked: &crate::call::cli_call::InvokePlan,
    name: &str,
) -> Result<serde_json::Value, KerykeionError> {
    let spec = invoked.spec.as_str();
    match call_kw(&invoked.kwargs, name) {
        Some(CallArgValue::Param(CoercedValue::ModelDocument { json, .. })) => Ok(json.clone()),
        Some(CallArgValue::Param(CoercedValue::RawModelDocument { json, .. })) => json
            .value()
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string())),
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} needs a path to a JSON file, got {other:?}"
        ))),
        None => {
            let callable = if invoked.needs_instance {
                let owner = spec.split_once('.').map_or(spec, |(owner, _)| owner);
                format!("{owner}.__init__")
            } else {
                spec.to_owned()
            };
            Err(crate::call_techniques::missing_method_args(
                &callable,
                &[name],
                crate::call::cli_targets::ParamKind::PositionalOrKeyword,
            ))
        }
    }
}

/// Preserve the nominal lossless chart owner chosen during model coercion.
/// The selected declaration, not a caught typed error, chooses this branch.
/// Other models keep their existing reader. Constructor/default/child errors
/// propagate before options and method arguments; no union is re-guessed.
fn call_stored_chart_document(
    invoked: &crate::call::cli_call::InvokePlan,
    name: &str,
) -> Result<Option<kerykeion_core::subjects::chart_data::StoredChartDocument>, KerykeionError> {
    match call_kw(&invoked.kwargs, name) {
        Some(CallArgValue::Param(CoercedValue::RawModelDocument { model, json }))
            if kerykeion_core::foundation::model_validation::document::chart_model_kind(model)
                .is_some() =>
        {
            kerykeion_core::subjects::chart_data::StoredChartDocument::from_model_document(
                model, json,
            )
            .map(Some)
        }
        _ => Ok(None),
    }
}

/// Preserve the exact stored profection declaration admitted by file coercion.
/// Admission/defaults stay canonical; no type retry, birthday or house is solved.
fn call_stored_profections_document(
    invoked: &crate::call::cli_call::InvokePlan,
    name: &str,
) -> Result<
    Option<kerykeion_core::techniques::profections::StoredProfectionsDocument>,
    KerykeionError,
> {
    match call_kw(&invoked.kwargs, name) {
        Some(CallArgValue::Param(CoercedValue::RawModelDocument { model, json }))
            if model == "ProfectionsModel" =>
        {
            kerykeion_core::techniques::profections::StoredProfectionsDocument::from_model_document(
                json,
            )
            .map(Some)
        }
        _ => Ok(None),
    }
}

/// Preserve the exact stored firdaria declaration admitted by file coercion.
/// Admission/defaults stay canonical; no type retry, timeline or output runs.
fn call_stored_firdaria_document(
    invoked: &crate::call::cli_call::InvokePlan,
    name: &str,
) -> Result<Option<kerykeion_core::techniques::firdaria::StoredFirdariaDocument>, KerykeionError> {
    match call_kw(&invoked.kwargs, name) {
        Some(CallArgValue::Param(CoercedValue::RawModelDocument { model, json }))
            if model == "FirdariaModel" =>
        {
            kerykeion_core::techniques::firdaria::StoredFirdariaDocument::from_model_document(json)
                .map(Some)
        }
        _ => Ok(None),
    }
}

/// Preserve the exact stored horary declaration admitted by file coercion.
/// Admission/defaults stay canonical; no significator or house is calculated.
fn call_stored_horary_document(
    invoked: &crate::call::cli_call::InvokePlan,
    name: &str,
) -> Result<Option<kerykeion_core::analysis::horary::StoredHoraryDocument>, KerykeionError> {
    match call_kw(&invoked.kwargs, name) {
        Some(CallArgValue::Param(CoercedValue::RawModelDocument { model, json }))
            if model == "HoraryIndicatorsModel" =>
        {
            kerykeion_core::analysis::horary::StoredHoraryDocument::from_model_document(json)
                .map(Some)
        }
        _ => Ok(None),
    }
}

/// Preserve the Moon declaration selected by file coercion without calculation.
/// Canonical defaults and temporal normalization belong to the stored owner.
fn call_stored_moon_document(
    invoked: &crate::call::cli_call::InvokePlan,
    name: &str,
) -> Result<Option<kerykeion_core::sky::moon_phase::StoredMoonOverviewDocument>, KerykeionError> {
    match call_kw(&invoked.kwargs, name) {
        Some(CallArgValue::Param(CoercedValue::RawModelDocument { model, json }))
            if model == "MoonPhaseOverviewModel" =>
        {
            kerykeion_core::sky::moon_phase::StoredMoonOverviewDocument::from_model_document(json)
                .map(Some)
        }
        _ => Ok(None),
    }
}

/// Preserve the exact dominant declaration already selected by file coercion.
/// Admission/defaults stay canonical; no strategy or category ordering runs.
fn call_stored_dominants_document(
    invoked: &crate::call::cli_call::InvokePlan,
    name: &str,
) -> Result<Option<kerykeion_core::analysis::dominants::StoredDominantsDocument>, KerykeionError> {
    match call_kw(&invoked.kwargs, name) {
        Some(CallArgValue::Param(CoercedValue::RawModelDocument { model, json }))
            if model == "DominantsModel" =>
        {
            kerykeion_core::analysis::dominants::StoredDominantsDocument::from_model_document(json)
                .map(Some)
        }
        _ => Ok(None),
    }
}

/// Preserve the exact stored releasing declaration admitted by file coercion.
/// Admission/defaults stay canonical; no lot or period sequence is computed.
fn call_stored_releasing_document(
    invoked: &crate::call::cli_call::InvokePlan,
    name: &str,
) -> Result<
    Option<kerykeion_core::techniques::zodiacal_releasing::StoredZodiacalReleasingDocument>,
    KerykeionError,
> {
    match call_kw(&invoked.kwargs, name) {
        Some(CallArgValue::Param(CoercedValue::RawModelDocument { model, json }))
            if model == "ZodiacalReleasingModel" =>
        {
            kerykeion_core::techniques::zodiacal_releasing::StoredZodiacalReleasingDocument::from_model_document(
                json,
            )
            .map(Some)
        }
        _ => Ok(None),
    }
}

/// Decode a supplied chart through the canonical shared raw-model reader.
/// The actual subject classes, supplied analyses and boxed storage are retained;
/// malformed model/schema input keeps the existing CLI invalid-input boundary.
pub(crate) fn call_chart_data_document(
    spec: &str,
    document: &serde_json::Value,
) -> Result<ChartData, KerykeionError> {
    kerykeion_core::subjects::chart_data::chart_data_from_model_document(document).map_err(|error| {
        KerykeionError::InvalidConfiguration(format!(
            "{spec}: --param chart_data= holds an invalid SingleChartDataModel or DualChartDataModel document: {error}"
        ))
    })
}

/// Acquire one actual canonical model from a file, or the existing dated profile.
/// File unions retain their declared class rank and optional base metadata.
/// Profile/missing-argument handling and store/backend order remain unchanged.
fn call_canonical_subject_slot(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    request: crate::CallSubjectSlot<'_>,
    traceback: bool,
    allow_composite: bool,
) -> Result<kerykeion_core::subjects::chart_data::AnySubject, Outcome> {
    match call_kw(request.kwargs, request.name) {
        Some(CallArgValue::Param(CoercedValue::ModelDocument { json, .. })) => {
            kerykeion_core::subjects::chart_data::AnySubject::from_model_document(
                json,
                allow_composite,
            )
            .map_err(|error| fail_with(&error, traceback))
        }
        _ => call_subject_slot(profiles, backend, store, request, traceback).map(|subject| {
            kerykeion_core::subjects::chart_data::AnySubject::Dated(Box::new(subject))
        }),
    }
}

/// Deserialize one `--param composite_subject=` document.
///
/// Runs the pin's `CompositeSubjectModel` validators (base ayanamsa/group
/// arms plus the Davison/midpoint frame invariant), so a stored document
/// gets the same verdict as the pin's `model_validate`.
fn call_composite_document(
    spec: &str,
    document: serde_json::Value,
) -> Result<CompositeSubject, KerykeionError> {
    composite_from_model_document(&document).map_err(|error| {
        KerykeionError::InvalidConfiguration(format!(
            "{spec}: --param composite_subject= holds an invalid CompositeSubjectModel document: {error}"
        ))
    })
}

/// Deserialize one `--param return_subject=` document.
///
/// Runs the pin's subject-base validators over the flattened subject half
/// (pre-a88 derivation, ayanamsa invariant, group shape).
fn call_return_document(
    spec: &str,
    document: serde_json::Value,
) -> Result<ReturnSubject, KerykeionError> {
    return_subject_from_model_document(&document).map_err(|error| {
        KerykeionError::InvalidConfiguration(format!(
            "{spec}: --param return_subject= holds an invalid PlanetReturnModel document: {error}"
        ))
    })
}

/// Deserialize one `--param {slot}=` subject document.
///
/// Reuse the same checked dated-subject reader used by initial parameter
/// coercion. The planner retains raw JSON, so acquisition must preserve its
/// admitted non-strict scalars rather than request strict Serde fields again.
/// Raw-cusp derivation, required sect, scalar admission and ordered validators
/// remain with that existing owner. No profile casting or backend call occurs.
/// The original unboxed return and contextual failure wrapper are unchanged;
/// canonical file/field errors normally fail earlier during coercion.
pub(crate) fn call_subject_document(
    spec: &str,
    slot: &str,
    document: &serde_json::Value,
) -> Result<Subject, KerykeionError> {
    kerykeion_core::subjects::subject::dated_subject_from_model_document(document)
        .map(|subject| *subject)
        .map_err(|error| {
            KerykeionError::InvalidConfiguration(format!(
                "{spec}: --param {slot}= holds an invalid AstrologicalSubjectModel document: {error}"
            ))
        })
}

/// One per-render boolean override (`None` = flag not given, like the pin's
/// `_UNSET` sentinel keeping the drawer default): a real boolean travels,
/// any other spelling is invalid input (the pin's `bool | object` union
/// coerces anything, but the renderer only understands booleans).
fn call_opt_bool_override(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Option<bool>, KerykeionError> {
    match call_kw(kwargs, name) {
        None => Ok(None),
        Some(CallArgValue::Param(CoercedValue::Bool(value))) => Ok(Some(*value)),
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a boolean, got {other:?}"
        ))),
    }
}

/// One per-render style override (`None` = flag not given, like the pin's
/// `_UNSET` sentinel keeping the drawer default).
fn call_opt_style_override(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Option<ChartStyle>, KerykeionError> {
    match call_kw(kwargs, name) {
        None => Ok(None),
        Some(CallArgValue::Param(CoercedValue::Str(text))) => match ChartStyle::parse(text) {
            Ok(style) => Ok(Some(style)),
            Err(error) => Err(error),
        },
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a chart style, got {other:?}"
        ))),
    }
}

/// One per-render glyph-size override (`None` = flag not given, like the
/// pin's `_UNSET` sentinel keeping the drawer default).
fn call_opt_glyph_override(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Option<GlyphSize>, KerykeionError> {
    match call_kw(kwargs, name) {
        None => Ok(None),
        Some(CallArgValue::Param(CoercedValue::Str(text))) => match GlyphSize::parse(text) {
            Ok(size) => Ok(Some(size)),
            Err(error) => Err(error),
        },
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a glyph size, got {other:?}"
        ))),
    }
}

/// Build the drawer initialization options for the supported methods.
///
/// Only the given `--param` values travel (absent entries keep the library
/// defaults, like the pin); the theme spelling resolves case-sensitively,
/// the language through the ten-code table, and the structured settings
/// (`language_pack=`, `colors_settings=`, `celestial_points_settings=`,
/// `aspects_settings=`) deserialize element-wise with the entry named on
/// failure. `show_aspect_movement=` threads into the drawer's separating
/// dash (classic `5 3.2`, modern core `1.5 1`), like the pin's constructor
/// flag.
fn call_drawer_options(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
) -> Result<ChartDrawerOptions, KerykeionError> {
    let mut options = ChartDrawerOptions::default();
    match call_kw(kwargs, "theme") {
        None => {}
        Some(CallArgValue::Param(CoercedValue::Null)) => options.theme = None,
        Some(CallArgValue::Param(CoercedValue::Str(name))) => {
            options.theme = Some(ChartThemeName::parse(name)?);
        }
        Some(CallArgValue::Subject(_)) => {
            return Err(KerykeionError::InternalError(format!(
                "call target {spec} bound a subject to non-subject parameter \"theme\""
            )));
        }
        Some(other) => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter \"theme\" expects a theme name, got {other:?}"
            )));
        }
    }
    options.double_chart_aspect_grid_type = DoubleChartAspectGridType::parse(&call_literal_or(
        spec,
        kwargs,
        "double_chart_aspect_grid_type",
        "list",
    )?)?;
    let language_name = call_literal_or(spec, kwargs, "chart_language", "EN")?;
    options.chart_language = match ChartLanguage::from_code(&language_name) {
        Some(language) => language,
        None => {
            return Err(KerykeionError::InternalError(format!(
                "call target {spec} coerced chart_language={language_name:?} past the ten-code table"
            )));
        }
    };
    match call_kw(kwargs, "language_pack") {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => {}
        Some(CallArgValue::Param(CoercedValue::Map(entries))) => {
            options.language_pack = Some(serde_json::Value::Object(
                entries
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect(),
            ));
        }
        Some(CallArgValue::Subject(_)) => {
            return Err(KerykeionError::InternalError(format!(
                "call target {spec} bound a subject to non-subject parameter \"language_pack\""
            )));
        }
        Some(other) => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter \"language_pack\" expects a JSON object, got {other:?}"
            )));
        }
    }
    options.external_view = call_bool_or(spec, kwargs, "external_view", false)?;
    options.transparent_background = call_bool_or(spec, kwargs, "transparent_background", false)?;
    match call_kw(kwargs, "colors_settings") {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => {}
        Some(CallArgValue::Param(CoercedValue::Map(entries))) => {
            let mut colors = std::collections::HashMap::with_capacity(entries.len());
            for (key, value) in entries {
                match value {
                    serde_json::Value::String(ink) => {
                        colors.insert(key.clone(), ink.clone());
                    }
                    _ => {
                        return Err(KerykeionError::InvalidConfiguration(format!(
                            "{spec}: parameter \"colors_settings\" expects string inks, got {value} at {key:?}"
                        )));
                    }
                }
            }
            options.colors_settings = colors;
        }
        Some(CallArgValue::Subject(_)) => {
            return Err(KerykeionError::InternalError(format!(
                "call target {spec} bound a subject to non-subject parameter \"colors_settings\""
            )));
        }
        Some(other) => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter \"colors_settings\" expects a JSON object, got {other:?}"
            )));
        }
    }
    match call_kw(kwargs, "celestial_points_settings") {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => {}
        Some(CallArgValue::Param(CoercedValue::List(items))) => {
            let mut settings = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                let document = match item {
                    CoercedValue::Json(document) => document,
                    _ => {
                        return Err(KerykeionError::InvalidConfiguration(format!(
                            "{spec}: parameter \"celestial_points_settings\" expects an array of point-setting objects, got {item:?} at index {index}"
                        )));
                    }
                };
                match serde_json::from_value::<CelestialPointSetting>(document.clone()) {
                    Ok(setting) => settings.push(setting),
                    Err(error) => {
                        return Err(KerykeionError::InvalidConfiguration(format!(
                            "{spec}: parameter \"celestial_points_settings\" holds an invalid point-setting document at index {index}: {error}"
                        )));
                    }
                }
            }
            options.celestial_points_settings = settings;
        }
        Some(CallArgValue::Subject(_)) => {
            return Err(KerykeionError::InternalError(format!(
                "call target {spec} bound a subject to non-subject parameter \"celestial_points_settings\""
            )));
        }
        Some(other) => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter \"celestial_points_settings\" expects a JSON array, got {other:?}"
            )));
        }
    }
    match call_kw(kwargs, "aspects_settings") {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => {}
        Some(CallArgValue::Param(CoercedValue::List(items))) => {
            let mut settings = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                let document = match item {
                    CoercedValue::Json(document) => document,
                    _ => {
                        return Err(KerykeionError::InvalidConfiguration(format!(
                            "{spec}: parameter \"aspects_settings\" expects an array of aspect-setting objects, got {item:?} at index {index}"
                        )));
                    }
                };
                match serde_json::from_value::<ChartAspectSetting>(document.clone()) {
                    Ok(setting) => settings.push(setting),
                    Err(error) => {
                        return Err(KerykeionError::InvalidConfiguration(format!(
                            "{spec}: parameter \"aspects_settings\" holds an invalid aspect-setting document at index {index}: {error}"
                        )));
                    }
                }
            }
            options.aspects_settings = settings;
        }
        Some(CallArgValue::Subject(_)) => {
            return Err(KerykeionError::InternalError(format!(
                "call target {spec} bound a subject to non-subject parameter \"aspects_settings\""
            )));
        }
        Some(other) => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter \"aspects_settings\" expects a JSON array, got {other:?}"
            )));
        }
    }
    options.custom_title = call_opt_string(spec, kwargs, "custom_title")?;
    options.show_house_position_comparison =
        call_bool_or(spec, kwargs, "show_house_position_comparison", true)?;
    options.show_cusp_position_comparison =
        call_bool_or(spec, kwargs, "show_cusp_position_comparison", false)?;
    options.auto_size = call_bool_or(spec, kwargs, "auto_size", true)?;
    options.padding = call_int_or(spec, kwargs, "padding", 20)?;
    options.show_degree_indicators = call_bool_or(spec, kwargs, "show_degree_indicators", true)?;
    options.show_aspect_icons = call_bool_or(spec, kwargs, "show_aspect_icons", true)?;
    options.style = ChartStyle::parse(&call_literal_or(spec, kwargs, "style", "modern")?)?;
    options.show_zodiac_background_ring =
        call_bool_or(spec, kwargs, "show_zodiac_background_ring", true)?;
    options.glyph_size = GlyphSize::parse(&call_literal_or(spec, kwargs, "glyph_size", "medium")?)?;
    options.show_diurnality = call_bool_or(spec, kwargs, "show_diurnality", true)?;
    if call_bool_or(spec, kwargs, "show_motion_state", false)? {
        options.show_motion_state = true;
    }
    if call_bool_or(spec, kwargs, "show_out_of_bounds", false)? {
        options.show_out_of_bounds = true;
    }
    if call_bool_or(spec, kwargs, "show_aspect_movement", false)? {
        options.show_aspect_movement = true;
    }
    if call_bool_or(spec, kwargs, "show_relationship_score", false)? {
        options.show_relationship_score = true;
    }
    if call_bool_or(spec, kwargs, "show_ayanamsa_value", false)? {
        options.show_ayanamsa_value = true;
    }
    options.show_ephemeris_notes = call_bool_or(spec, kwargs, "show_ephemeris_notes", false)?;
    if call_bool_or(spec, kwargs, "show_polar_fallback_note", false)? {
        options.show_polar_fallback_note = true;
    }
    Ok(options)
}

/// Build one per-render options value for the drawer string/file methods.
///
/// `custom_title` falls back to the drawer default when not given (like the
/// pin's `None` default); the style/ring/glyph-size overrides keep the
/// drawer defaults when not given (like the pin's `_UNSET` sentinel).
fn call_drawer_render_options(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
) -> Result<SvgRenderOptions, KerykeionError> {
    Ok(SvgRenderOptions {
        minify: call_bool_or(spec, kwargs, "minify", false)?,
        remove_css_variables: call_bool_or(spec, kwargs, "remove_css_variables", false)?,
        custom_title: call_opt_string(spec, kwargs, "custom_title")?,
        style: call_opt_style_override(spec, kwargs, "style")?,
        show_zodiac_background_ring: call_opt_bool_override(
            spec,
            kwargs,
            "show_zodiac_background_ring",
        )?,
        glyph_size: call_opt_glyph_override(spec, kwargs, "glyph_size")?,
    })
}

/// Read one `--param output_path=` directory for the drawer file methods
/// (`None` = not given or explicit null, like the pin defaulting to the
/// home directory downstream).
fn call_opt_output_path(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
) -> Result<Option<PathBuf>, KerykeionError> {
    match call_kw(kwargs, "output_path") {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(None),
        Some(CallArgValue::Param(CoercedValue::Str(path))) => Ok(Some(PathBuf::from(path))),
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter \"output_path\""
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter \"output_path\" expects a path string, got {other:?}"
        ))),
    }
}

/// Read the report model selected by the original file-coercion declaration.
/// Coercion is the sole union-selection owner. Source-ignored extra fields may
/// not change the selected class during this consuming read; a reader failure
/// propagates without trying a different model. Actual scalar/default policy
/// stays with the established readers. Native explicit composite/return labels
/// retain their existing readers independently of the ten Source CLI classes.
/// No input is changed, model dumped, calculation run or report rendered here.
fn call_report_model(
    spec: &str,
    selected_model: &str,
    document: &serde_json::Value,
) -> Result<CallReportModel, KerykeionError> {
    let invalid =
        |error: serde_json::Error| KerykeionError::InvalidConfiguration(error.to_string());
    match selected_model {
        "SingleChartDataModel" | "DualChartDataModel" => {
            let chart = call_chart_data_document(spec, document)?;
            if chart.chart_type().is_dual() != (selected_model == "DualChartDataModel") {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "{spec}: document does not validate as {selected_model}"
                )));
            }
            Ok(match chart {
                ChartData::Single(value) => CallReportModel::Single(value),
                ChartData::Dual(value) => CallReportModel::Dual(value),
                ChartData::CanonicalSingle(value) => CallReportModel::CanonicalSingle(value),
                ChartData::CanonicalDual(value) => CallReportModel::CanonicalDual(value),
            })
        }
        "AstrologicalSubjectModel" => {
            kerykeion_core::subjects::subject::dated_subject_from_model_document(document)
                .map(|model| CallReportModel::Subject(*model))
        }
        "MoonPhaseOverviewModel" => kerykeion_core::foundation::model_validation::document::numeric_fields::<
            MoonPhaseOverview,
        >(document)
        .map(CallReportModel::Moon)
        .map_err(invalid),
        "ProfectionsModel" => {
            kerykeion_core::foundation::model_validation::document::numeric_fields::<Profections>(document)
                .map(CallReportModel::Profections)
                .map_err(invalid)
        }
        "FirdariaModel" => {
            kerykeion_core::foundation::model_validation::document::numeric_fields::<Firdaria>(document)
                .map(CallReportModel::Firdaria)
                .map_err(invalid)
        }
        "HoraryIndicatorsModel" => {
            kerykeion_core::foundation::model_validation::document::numeric_fields::<HoraryIndicators>(document)
                .map(CallReportModel::Horary)
                .map_err(invalid)
        }
        "MutualReceptionsModel" => serde_json::from_value::<MutualReceptions>(document.clone())
            .map(CallReportModel::Receptions)
            .map_err(invalid),
        "DominantsModel" => serde_json::from_value::<Dominants>(document.clone())
            .map(CallReportModel::Dominants)
            .map_err(invalid),
        "ZodiacalReleasingModel" => serde_json::from_value::<ZodiacalReleasing>(document.clone())
            .map(CallReportModel::Releasing)
            .map_err(invalid),
        "CompositeSubjectModel" => {
            composite_from_model_document(document).map(CallReportModel::Composite)
        }
        "PlanetReturnModel" => {
            return_subject_from_model_document(document).map(CallReportModel::Return)
        }
        _ => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: unsupported ReportGenerator model declaration {selected_model}"
        ))),
    }
}

/// Admit one report prefix slice end through the existing CLI integer values.
/// Missing/null values are unlimited; signed values use the shared native
/// prefix policy and saturate only at the host index boundary. This does not
/// alter parsing or the separate drawer/render option contract.
fn call_opt_max_aspects(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<PresentationLimit, KerykeionError> {
    let end = match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => {
            return Ok(PresentationLimit::Unlimited);
        }
        Some(CallArgValue::Param(CoercedValue::Int(value))) => {
            isize::try_from(*value).unwrap_or(if *value < 0 { isize::MIN } else { isize::MAX })
        }
        Some(CallArgValue::Param(CoercedValue::Float(value)))
            if value.is_finite() && value.fract() == 0.0 =>
        {
            *value as isize
        }
        Some(CallArgValue::Subject(_)) => {
            return Err(KerykeionError::InternalError(format!(
                "call target {spec} bound a subject to non-subject parameter {name:?}"
            )));
        }
        Some(other) => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter {name:?} expects an integer, got {other:?}"
            )));
        }
    };
    Ok(PresentationLimit::from_signed(end))
}

/// Borrow the already-deserialized native report model without projecting fields.
///
/// This exhaustively maps the existing command union to the core report union;
/// no constructor, data read, formatting or validation executes. The borrowed
/// lifetime is the command model's lifetime and all stored references survive.
fn report_model_view(model: &CallReportModel) -> ReportModel<'_> {
    match model {
        CallReportModel::Single(model) => ReportModel::SingleChart(model),
        CallReportModel::Dual(model) => ReportModel::DualChart(model),
        CallReportModel::CanonicalSingle(model) => ReportModel::CanonicalSingleChart(model),
        CallReportModel::CanonicalDual(model) => ReportModel::CanonicalDualChart(model),
        CallReportModel::StoredChart(model) => ReportModel::StoredChart(model),
        CallReportModel::Return(model) => ReportModel::Return(model),
        CallReportModel::Composite(model) => ReportModel::Composite(model),
        CallReportModel::Subject(model) => ReportModel::Subject(model),
        CallReportModel::Moon(model) => ReportModel::MoonPhaseOverview(model),
        CallReportModel::StoredMoon(model) => ReportModel::StoredMoonOverview(model),
        CallReportModel::Profections(model) => ReportModel::Profections(model),
        CallReportModel::StoredProfections(model) => ReportModel::StoredProfections(model),
        CallReportModel::Firdaria(model) => ReportModel::Firdaria(model),
        CallReportModel::StoredFirdaria(model) => ReportModel::StoredFirdaria(model),
        CallReportModel::Horary(model) => ReportModel::Horary(model),
        CallReportModel::StoredHorary(model) => ReportModel::StoredHorary(model),
        CallReportModel::Dominants(model) => ReportModel::Dominants(model),
        CallReportModel::StoredDominants(model) => ReportModel::StoredDominants(model),
        CallReportModel::Releasing(model) => ReportModel::ZodiacalReleasing(model),
        CallReportModel::StoredReleasing(model) => ReportModel::StoredZodiacalReleasing(model),
        CallReportModel::Receptions(model) => ReportModel::Receptions(model),
    }
}

/// Borrow the original mapping's plain JSON category values.
/// Source mapping coercion leaves values unconverted. Shared base policy owns
/// recognized-key lookup/defaults/attribute reads; this binder adds no ranking,
/// category validation or JSON-to-dataclass projection. Missing/non-map admission
/// retains the existing CLI boundary, whose full coercion wording remains open.
fn call_strategy_categories<'a>(
    spec: &str,
    kwargs: &'a [(String, CallArgValue)],
) -> Result<&'a std::collections::BTreeMap<String, serde_json::Value>, KerykeionError> {
    match call_kw(kwargs, "categories") {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => {
            Err(KerykeionError::InvalidConfiguration(format!(
                "{spec} needs --param categories=<json-object> for required parameter 'categories'"
            )))
        }
        Some(CallArgValue::Param(CoercedValue::Map(entries))) => Ok(entries),
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter \"categories\""
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter \"categories\" expects a JSON object, got {other:?}"
        ))),
    }
}

/// Parse one `--param breakdown=` audit trail into breakdown items.
///
/// Absent/null keeps no audit trail (like the pin default); each entry
/// carries the pin's `BreakdownItem` fields with the entry index named on
/// failure.
fn call_strategy_breakdown(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
) -> Result<Vec<BreakdownItem>, KerykeionError> {
    let items = match call_kw(kwargs, "breakdown") {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => return Ok(Vec::new()),
        Some(CallArgValue::Param(CoercedValue::List(items))) => items,
        Some(CallArgValue::Subject(_)) => {
            return Err(KerykeionError::InternalError(format!(
                "call target {spec} bound a subject to non-subject parameter \"breakdown\""
            )));
        }
        Some(other) => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter \"breakdown\" expects a JSON array, got {other:?}"
            )));
        }
    };
    let mut out = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let document = match item {
            CoercedValue::Json(document) => document,
            _ => {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "{spec}: parameter \"breakdown\" expects breakdown objects, got {item:?} at index {index}"
                )));
            }
        };
        let object = match document.as_object() {
            Some(object) => object,
            None => {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "{spec}: parameter \"breakdown\" expects a breakdown object at index {index}, got {document}"
                )));
            }
        };
        let field = |key: &str| match object.get(key).and_then(|value| value.as_str()) {
            Some(text) => Ok(text.to_owned()),
            None => Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter \"breakdown\" expects a string {key:?} at index {index}"
            ))),
        };
        let points = match object.get("points").and_then(|value| value.as_f64()) {
            Some(points) => points,
            None => {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "{spec}: parameter \"breakdown\" expects a number \"points\" at index {index}"
                )));
            }
        };
        out.push(BreakdownItem {
            category: field("category")?,
            target: field("target")?,
            rule: field("rule")?,
            points,
            detail: object
                .get("detail")
                .and_then(|value| value.as_str())
                .map(str::to_owned),
        });
    }
    Ok(out)
}
