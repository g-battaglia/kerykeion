//! Bind two original subjects once for house comparisons, scores and composites.

use super::{payload::Model, supplied_subject};
use crate::call::cli_call::InvokePlan;
use crate::call_charts::call_required_arguments;
use crate::cmd_analysis::model::Model as AnalysisModel;
use crate::cmd_techniques::selected::Model as SelectedModel;
use crate::{
    AstrologicalPoint, CliBackend, CompositeHouseAnchor, CompositeSubjectFactory, GlobalFlags,
    HouseComparisonFactory, KerykeionError, Outcome, Path, RelationshipScoreFactory, Subject,
    call_literal_or, call_opt_bool, call_opt_float, call_opt_string, call_opt_string_list,
    fail_with,
};
use kerykeion_core::analysis::relationship::{ScoreVersion, v2::score_subjects};

/// Read supplied profiles or documents in order, then bind the constructor.
///
/// A malformed second input must still fail before a missing first argument.
/// Keep large charts boxed and borrow them through the selected factory.
///
/// # Errors
/// Returns the first acquisition, binding or calculation failure as a CLI outcome.
pub(super) fn acquire_pair(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    invoked: &InvokePlan,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    let read =
        |name, flag| supplied_subject(profiles, backend, store, invoked, name, flag, globals);
    let first = read("first_subject", "-s")?;
    let second = read("second_subject", "-S")?;
    call_required_arguments(invoked, true).map_err(|error| fail_with(&error, globals.traceback))?;
    let (Some(first), Some(second)) = (first.as_deref(), second.as_deref()) else {
        // The registry requires both slots. Never invent a chart if it drifts.
        let error = KerykeionError::InternalError(format!(
            "{} accepted an incomplete subject pair",
            invoked.spec
        ));
        return Err(fail_with(&error, globals.traceback));
    };
    match invoked.spec.as_str() {
        "HouseComparisonFactory.get_house_comparison" => {
            house_comparison_result(first, second, invoked)
        }
        spec if spec.starts_with("CompositeSubjectFactory.") => {
            composite_result(first, second, backend, invoked)
        }
        _ => relationship_result(first, second, invoked),
    }
    .map_err(|error| fail_with(&error, globals.traceback))
}

/// Parse the optional point list in caller order before binding the house getter.
fn house_comparison_result(
    first: &Subject,
    second: &Subject,
    invoked: &InvokePlan,
) -> kerykeion_core::Result<Model> {
    let active = call_opt_string_list(&invoked.spec, &invoked.kwargs, "active_points")?
        .map(|names| {
            names
                .iter()
                .map(|name| AstrologicalPoint::parse(name))
                .collect::<kerykeion_core::Result<Vec<_>>>()
        })
        .transpose()?;
    let factory = HouseComparisonFactory::new(first, second, active)?;
    call_required_arguments(invoked, false)?;
    let model = factory.get_house_comparison()?;
    Ok(Model::Selected(Box::new(SelectedModel::House(model))))
}

/// Score the original charts before checking the getter's required arguments.
fn relationship_result(
    first: &Subject,
    second: &Subject,
    invoked: &InvokePlan,
) -> kerykeion_core::Result<Model> {
    let spec = invoked.spec.as_str();
    debug_assert!(spec.starts_with("RelationshipScoreFactory"));
    // Null means omission for either profile. Only V1 supplies a boolean default.
    let use_only_major = call_opt_bool(spec, &invoked.kwargs, "use_only_major_aspects")?;
    let axis = call_opt_float(spec, &invoked.kwargs, "axis_orb_limit")?;
    let default_version = if spec.starts_with("RelationshipScoreFactoryV1.") {
        "v1"
    } else {
        "v2"
    };
    let selector = call_literal_or(spec, &invoked.kwargs, "score_version", default_version)?;
    let version = ScoreVersion::parse(&selector)?;
    let model = match version {
        ScoreVersion::V1 => {
            RelationshipScoreFactory::new(first, second, use_only_major.unwrap_or(true), axis)?
                .get_relationship_score()?
        }
        ScoreVersion::V2 if use_only_major.is_some() || axis.is_some() => {
            return Err(KerykeionError::InvalidConfiguration(
                "use_only_major_aspects and axis_orb_limit require score_version='v1'; \
                 V2 uses a fixed profile."
                    .into(),
            ));
        }
        ScoreVersion::V2 => score_subjects(first, second, version)?,
    };
    call_required_arguments(invoked, false)?;
    Ok(Model::Analysis(Box::new(AnalysisModel::Relationship(
        model,
    ))))
}

/// Bind the composite getter before any recast or custom ayanamsa reads.
fn composite_result(
    first: &Subject,
    second: &Subject,
    backend: &CliBackend,
    invoked: &InvokePlan,
) -> kerykeion_core::Result<Model> {
    let spec = invoked.spec.as_str();
    let chart_name = call_opt_string(spec, &invoked.kwargs, "chart_name")?;
    let anchor = call_literal_or(spec, &invoked.kwargs, "house_anchor", "auto")?;
    let factory = CompositeSubjectFactory::new(
        first,
        second,
        chart_name.as_deref(),
        CompositeHouseAnchor::parse(&anchor)?,
    )?;
    call_required_arguments(invoked, false)?;
    let model = if spec == "CompositeSubjectFactory.get_midpoint_composite_subject_model" {
        factory.midpoint()?
    } else {
        let epoch = call_opt_float(spec, &invoked.kwargs, "custom_ayanamsa_t0")?;
        let offset = call_opt_float(spec, &invoked.kwargs, "custom_ayanamsa_ayan_t0")?;
        // A lone value leaves the parents' definition in effect. Core still
        // rejects USER mode without a complete definition at recast time.
        let mut model = factory.davison(backend, epoch.zip(offset))?;
        crate::subject_presentation::recast(backend, &mut model.subject);
        model
    };
    Ok(Model::Composite(Box::new(model)))
}
