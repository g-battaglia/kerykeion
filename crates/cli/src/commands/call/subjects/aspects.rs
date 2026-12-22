//! Static longitudinal and declination aspect acquisition over admitted charts.

use crate::call_charts::call_required_arguments;
use crate::cmd_analysis::model::Model as AnalysisModel;
use crate::{
    AspectOptions, CliBackend, GlobalFlags, OrbAdjustmentStrategy, Outcome, Path, Subject,
    call_bool_or, call_float_or, call_literal_or, call_opt_float, call_opt_string_list,
    call_point_orb_adjustments, check_axis_orb_limit, dual_chart_aspects,
    dual_chart_declination_aspects, fail_with, natal_aspects, single_chart_aspects,
    single_chart_declination_aspects, synastry_aspects,
};

use super::{call_opt_active_aspects, payload::Model, supplied_subject};

/// Acquire one of the six static aspect targets without an instance constructor.
///
/// Supplied charts resolve first-to-second before static requiredness, even if
/// another chart slot is absent. Declination targets admit only points and orb;
/// longitudinal targets retain the existing aspect and axis checks. Deprecated
/// natal/synastry aliases keep their narrower signatures without orb adjustments.
/// Other longitudinal calls use the existing adjustment strategy and fixed flags.
/// The result moves directly into the existing analysis payload owner.
///
/// # Errors
/// Returns the first subject, binding, option or aspect-calculation failure in
/// its original order; no model projection or output selection intervenes.
pub(super) fn acquire_aspects(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    let spec = invoked.spec.as_str();
    let dual = spec == "AspectsFactory.dual_chart_aspects"
        || spec == "AspectsFactory.synastry_aspects"
        || spec == "AspectsFactory.dual_chart_declination_aspects";
    let first_slot = if dual { "first_subject" } else { "subject" };
    let first = supplied_subject(profiles, backend, store, invoked, first_slot, "-s", globals)?;
    let second = if dual {
        supplied_subject(
            profiles,
            backend,
            store,
            invoked,
            "second_subject",
            "-S",
            globals,
        )?
    } else {
        None
    };
    call_required_arguments(invoked, false)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let first = first
        .as_deref()
        .expect("required first subject acquired before static binding");
    let point_names = match call_opt_string_list(spec, &invoked.kwargs, "active_points") {
        Ok(names) => names,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    if spec == "AspectsFactory.single_chart_declination_aspects"
        || spec == "AspectsFactory.dual_chart_declination_aspects"
    {
        let orb = match call_float_or(spec, &invoked.kwargs, "orb", 1.0) {
            Ok(orb) => orb,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        return match second.as_deref() {
            Some(second) => {
                aspect_declination_dual(first, second, point_names.as_deref(), orb, globals)
            }
            None => aspect_declination_single(first, point_names.as_deref(), orb, globals),
        };
    }
    let active_aspects = match call_opt_active_aspects(spec, &invoked.kwargs, "active_aspects") {
        Ok(aspects) => aspects,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let axis_orb_limit = match call_opt_float(spec, &invoked.kwargs, "axis_orb_limit") {
        Ok(limit) => limit,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    if let Err(error) = check_axis_orb_limit(axis_orb_limit) {
        return Err(fail_with(&error, globals.traceback));
    }
    // The deprecated aliases keep the pin's narrower signature: no
    // orb-adjustment parameters and both charts moving.
    if spec == "AspectsFactory.natal_aspects" {
        return aspect_natal_alias(
            first,
            point_names.as_deref(),
            active_aspects,
            axis_orb_limit,
            globals,
        );
    }
    if spec == "AspectsFactory.synastry_aspects" {
        return aspect_synastry_alias(
            first,
            second.as_deref().expect("dual specs bind -S above"),
            point_names.as_deref(),
            active_aspects,
            axis_orb_limit,
            globals,
        );
    }
    let adjustments =
        match call_point_orb_adjustments(spec, &invoked.kwargs, "point_orb_adjustments") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
    let strategy_name = match call_literal_or(
        spec,
        &invoked.kwargs,
        "point_orb_adjustment_strategy",
        "max_explicit",
    ) {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let strategy = match OrbAdjustmentStrategy::parse(strategy_name.as_str()) {
        Ok(strategy) => strategy,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let options = AspectOptions {
        active_points: point_names,
        active_aspects,
        axis_orb_limit,
        point_orb_adjustments: adjustments,
        orb_strategy: strategy,
        ..AspectOptions::default()
    };
    if spec == "AspectsFactory.single_chart_aspects" {
        return aspect_single(first, &options, globals);
    }
    debug_assert_eq!(spec, "AspectsFactory.dual_chart_aspects");
    let first_fixed = match call_bool_or(spec, &invoked.kwargs, "first_subject_is_fixed", false) {
        Ok(flag) => flag,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let second_fixed = match call_bool_or(spec, &invoked.kwargs, "second_subject_is_fixed", false) {
        Ok(flag) => flag,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    aspect_dual(
        first,
        second.as_deref().expect("dual specs bind -S above"),
        &options,
        first_fixed,
        second_fixed,
        globals,
    )
}

/// Run the single declination method in its own bounded result frame.
/// Arguments retain their acquired order; Core errors keep their public role.
fn aspect_declination_single(
    first: &Subject,
    points: Option<&[String]>,
    orb: f64,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    single_chart_declination_aspects(first, points, orb)
        .map(|model| Model::Analysis(Box::new(AnalysisModel::Declination(model))))
        .map_err(|error| fail_with(&error, globals.traceback))
}

/// Run the dual declination method after both original subjects bind.
/// No option validation, model projection or subject copy occurs in this frame.
fn aspect_declination_dual(
    first: &Subject,
    second: &Subject,
    points: Option<&[String]>,
    orb: f64,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    dual_chart_declination_aspects(first, second, points, orb)
        .map(|model| Model::Analysis(Box::new(AnalysisModel::Declination(model))))
        .map_err(|error| fail_with(&error, globals.traceback))
}

/// Delegate the deprecated natal method with its narrower original arguments.
/// The original alias owns factory validation; errors are transported unchanged.
fn aspect_natal_alias(
    first: &Subject,
    points: Option<&[String]>,
    active: Option<Vec<kerykeion_core::analysis::aspects::ActiveAspectConfig>>,
    axis: Option<f64>,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    natal_aspects(first, points, active, axis)
        .map(|model| Model::Analysis(Box::new(AnalysisModel::Single(model))))
        .map_err(|error| fail_with(&error, globals.traceback))
}

/// Delegate the synastry alias after original subject/option admission.
/// Its checked model moves to the owning result without serialization.
fn aspect_synastry_alias(
    first: &Subject,
    second: &Subject,
    points: Option<&[String]>,
    active: Option<Vec<kerykeion_core::analysis::aspects::ActiveAspectConfig>>,
    axis: Option<f64>,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    synastry_aspects(first, second, points, active, axis)
        .map(|model| Model::Analysis(Box::new(AnalysisModel::Dual(model))))
        .map_err(|error| fail_with(&error, globals.traceback))
}

/// Borrow admitted options for the single longitudinal calculation.
/// This dedicated frame prevents unrelated method result temporaries stacking.
fn aspect_single(
    first: &Subject,
    options: &AspectOptions,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    single_chart_aspects(first, options)
        .map(|model| Model::Analysis(Box::new(AnalysisModel::Single(model))))
        .map_err(|error| fail_with(&error, globals.traceback))
}

/// Borrow original fixed flags/options for the dual longitudinal method.
/// No geometry, defaults, filtering or warning policy is implemented here.
fn aspect_dual(
    first: &Subject,
    second: &Subject,
    options: &AspectOptions,
    first_fixed: bool,
    second_fixed: bool,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    dual_chart_aspects(first, second, options, first_fixed, second_fixed)
        .map(|model| Model::Analysis(Box::new(AnalysisModel::Dual(model))))
        .map_err(|error| fail_with(&error, globals.traceback))
}
