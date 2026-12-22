//! Transit-range acquisition from an already-coerced series and one natal chart.

use crate::call_charts::call_required_arguments;
use crate::cmd_series::model::Model as SeriesModel;
use crate::{
    AstrologicalPoint, CliBackend, GlobalFlags, Outcome, Path, Subject, TransitsFactory,
    TransitsRequest, call_bool_or, call_int_or, call_opt_float, call_opt_string_list, fail_with,
};

use super::{call_opt_active_aspects, payload::Model, supplied_subject};

/// Construct the transit factory before binding its moments or events method.
///
/// The facade converts a supplied series once before profile resolution. This
/// function retains those models and resolves the natal chart before checking
/// constructor requiredness. Active filters and axis limits keep their existing
/// defaults; settings-file metadata does not enter the transit calculation.
/// Moments optionally retain their subjects. Event refinement uses the shared
/// backend only when requested, with negative iteration counts clamped to zero.
///
/// # Errors
/// Returns the first subject, binding, option, construction or method failure
/// without moving a later stage ahead of it.
pub(super) fn acquire_transits(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    invoked: &crate::call::cli_call::InvokePlan,
    points: Option<Vec<Subject>>,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    let spec = invoked.spec.as_str();
    // The supplied series already converted once before any profile or binding;
    // retain those same models through construction rather than decoding again.
    let natal = supplied_subject(
        profiles,
        backend,
        store,
        invoked,
        "natal_chart",
        "-s",
        globals,
    )?;
    call_required_arguments(invoked, true).map_err(|error| fail_with(&error, globals.traceback))?;
    let natal = natal.expect("required natal chart acquired before constructor binding");
    let points = points.expect("required series converted before constructor binding");
    let point_names = match call_opt_string_list(spec, &invoked.kwargs, "active_points") {
        Ok(names) => names,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let active_points = match point_names {
        None => None,
        Some(names) => {
            let mut parsed = Vec::with_capacity(names.len());
            for name in &names {
                match AstrologicalPoint::parse(name) {
                    Ok(point) => parsed.push(point),
                    Err(error) => return Err(fail_with(&error, globals.traceback)),
                }
            }
            Some(parsed)
        }
    };
    let active_aspects = match call_opt_active_aspects(spec, &invoked.kwargs, "active_aspects") {
        Ok(aspects) => aspects,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let axis_orb_limit = match call_opt_float(spec, &invoked.kwargs, "axis_orb_limit") {
        Ok(limit) => limit,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let factory = match TransitsFactory::new_with_warnings(
        natal.as_ref().clone(),
        points,
        TransitsRequest {
            active_points,
            active_aspects,
            axis_orb_limit,
        },
        &mut |message| profiles.diagnostic(&format!("WARNING:root:{message}")),
    ) {
        Ok(factory) => factory,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    call_required_arguments(invoked, false)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    if spec == "TransitsTimeRangeFactory.get_transit_moments" {
        let include_subjects = match call_bool_or(spec, &invoked.kwargs, "include_subjects", false)
        {
            Ok(flag) => flag,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let log = |level, message: &str| profiles.transit_log(level, message);
        let runtime = kerykeion_core::techniques::transits::TransitRuntime {
            log: Some(&log),
            ..Default::default()
        };
        let model = match factory.transit_moments_with(include_subjects, &runtime) {
            Ok(model) => model,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        return Ok(Model::Transit {
            model: Box::new(SeriesModel::Moments(model)),
            natal,
        });
    }
    debug_assert_eq!(spec, "TransitsTimeRangeFactory.get_transit_events");
    let refine = match call_bool_or(spec, &invoked.kwargs, "refine_exact_moments", false) {
        Ok(flag) => flag,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let iterations = match call_int_or(spec, &invoked.kwargs, "refinement_iterations", 21) {
        Ok(count) => count.max(0) as usize,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let model = factory.transit_events_with_log(
        refine.then_some(backend as &dyn kerykeion_core::backend::PositionService),
        iterations,
        &|level, message| profiles.transit_log(level, message),
    );
    let model = match model {
        Ok(model) => model,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(Model::Transit {
        model: Box::new(SeriesModel::Events(Box::new(model))),
        natal,
    })
}
