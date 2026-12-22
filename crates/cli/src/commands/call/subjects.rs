//! Subject-family routing and shared admission over existing factory engines.
//!
//! Inline coercion and entry binding stay here, before store/backend acquisition.
//! Family modules retain constructor/method order and return the existing payload.

mod aspects;
mod dual;
pub(crate) mod payload;
mod returns;
mod transit;

use crate::call_charts::call_required_arguments;
use crate::call_techniques::payload::{Acquired, Model as PayloadModel, Product};
use crate::cmd_techniques::selected::Model as SelectedModel;
use crate::{
    CallArgValue, CliBackend, CoercedValue, GlobalFlags, KerykeionError, Outcome, Path,
    PlanetaryNodesFactory, SolarPhaseThresholds, Subject, call_kw, call_literal_or,
    call_opt_string_list, call_required_float, call_subject_slot, fail_with,
    subject_from_model_document,
};

use payload::Model;

/// Invoke the one wired subject-free static target,
/// `PlanetaryNodesFactory.from_julian_day`, straight off its `--param`
/// values: no profile store, no subject (a `-s` already refused in
/// `plan_call`, like the pin). Text is the JSON dump and `xml`/`svg` name
/// their pinned refusals, like `technique nodes`.
fn acquire_nodes_julian_day(
    backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    let spec = invoked.spec.as_str();
    call_required_arguments(invoked, false)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let julian_day = match call_required_float(spec, &invoked.kwargs, "julian_day") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let method = match call_literal_or(spec, &invoked.kwargs, "method", "mean") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let planets = match call_opt_string_list(spec, &invoked.kwargs, "planets") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let planet_refs: Option<Vec<&str>> = planets
        .as_deref()
        .map(|names| names.iter().map(String::as_str).collect());
    let model = match PlanetaryNodesFactory::from_julian_day(
        backend,
        julian_day,
        method.as_str(),
        planet_refs.as_deref(),
    ) {
        Ok(model) => model,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(Model::Selected(Box::new(SelectedModel::Nodes(model))))
}

/// Acquire a present subject once while leaving an absent key for binding.
///
/// The existing profile/model reader retains flags, errors and conversion policy.
/// Present null or malformed values are checked there before any caller unwraps
/// the result. Missing keys remain None until the real constructor/method's
/// required group is collected. The complete subject stays boxed for reuse;
/// this adds no default, calculation, class selection or parameter-name table.
///
/// # Errors
/// Returns the original subject-reader Outcome for a malformed value, profile,
/// model or calculation failure. An absent key is not an error at this stage.
fn supplied_subject(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    invoked: &crate::call::cli_call::InvokePlan,
    slot: &str,
    flag: &str,
    globals: GlobalFlags,
) -> Result<Option<Box<Subject>>, Outcome> {
    if call_kw(&invoked.kwargs, slot).is_some() {
        call_subject_slot(
            profiles,
            backend,
            store,
            crate::CallSubjectSlot {
                spec: &invoked.spec,
                name: slot,
                profile_flag: flag,
                kwargs: &invoked.kwargs,
            },
            globals.traceback,
        )
        .map(Box::new)
        .map(Some)
    } else {
        Ok(None)
    }
}

/// A required `--param` subject-document array (the pin's
/// `List[AstrologicalSubjectModel]` init shape).
///
/// A missing entry is invalid input naming the parameter (the pin's
/// missing-argument `TypeError` classifies the same way). Every element
/// deserializes from its admitted inline JSON document. The planner's sequence
/// coercion validates each object before invocation; inline strings never
/// become file paths. The retained ModelDocument arm supports already-admitted
/// internal plans, without opening a file here. Callee conversion errors name
/// their index; the CLI keeps the invalid-input exit role.
fn call_required_subject_list(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Vec<Subject>, KerykeionError> {
    let items = match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{spec} needs --param {name}=<json-array> for required parameter '{name}'"
            )));
        }
        Some(CallArgValue::Param(CoercedValue::List(items))) => items,
        Some(CallArgValue::Subject(_)) => {
            return Err(KerykeionError::InternalError(format!(
                "call target {spec} bound a subject to non-subject parameter {name:?}"
            )));
        }
        Some(other) => {
            return Err(KerykeionError::InternalError(format!(
                "call target {spec} coerced {name:?} to {other:?}, expected a subject list"
            )));
        }
    };
    let mut out = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let document = match item {
            CoercedValue::Json(document) => document,
            CoercedValue::ModelDocument { json, .. } => json,
            _ => {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "{spec}: parameter {name:?} expects a JSON array of subject documents, got {item:?} at index {index}"
                )));
            }
        };
        match subject_from_model_document(document) {
            Ok(subject) => out.push(subject),
            Err(error) => {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "{spec}: parameter {name:?} holds an invalid subject document at index {index}: {error}"
                )));
            }
        }
    }
    Ok(out)
}

/// The optional `active_aspects` table (the pin's `List[ActiveAspect]`
/// init shape: `{name, orb}` objects).
///
/// Absent/null keeps the tight 3° predictive defaults and an explicit
/// empty list stays empty (the pin accepts `[]`). Non-empty lists
/// deserialize element-wise into [`ActiveAspectConfig`](kerykeion_core::analysis::aspects::ActiveAspectConfig) with the index
/// named on failure (the pin's `TypeAdapter` validation error refuses the
/// whole value the same way, exit 4); unknown aspect names surface
/// downstream from the transit math, like the pin.
pub(crate) fn call_opt_active_aspects(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Option<Vec<kerykeion_core::analysis::aspects::ActiveAspectConfig>>, KerykeionError> {
    match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(None),
        Some(CallArgValue::Param(CoercedValue::List(items))) => {
            let mut out = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                let document = match item {
                    CoercedValue::Json(document) => document,
                    CoercedValue::ModelDocument { json, .. } => json,
                    _ => {
                        return Err(KerykeionError::InvalidConfiguration(format!(
                            "{spec}: parameter {name:?} expects a JSON array of {{\"name\":..., \"orb\":...}} objects, got {item:?} at index {index}"
                        )));
                    }
                };
                match serde_json::from_value::<kerykeion_core::analysis::aspects::ActiveAspectConfig>(
                    document.clone(),
                ) {
                    Ok(config) => out.push(config),
                    Err(error) => {
                        return Err(KerykeionError::InvalidConfiguration(format!(
                            "{spec}: parameter {name:?} holds an invalid aspect document at index {index}: {error}"
                        )));
                    }
                }
            }
            Ok(Some(out))
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a JSON array of {{\"name\":..., \"orb\":...}} objects, got {other:?}"
        ))),
    }
}

/// One optional `--param solar_phase_thresholds=` model document for the
/// phenomena pair (`None` = not given or explicit null, like the pin's
/// default; a document parses through the checked constructor, like the
/// pinned model validation).
pub(crate) fn call_opt_thresholds(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
) -> Result<Option<SolarPhaseThresholds>, KerykeionError> {
    match call_kw(kwargs, "solar_phase_thresholds") {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(None),
        Some(CallArgValue::Param(CoercedValue::ModelDocument { json, .. })) => {
            let raw: SolarPhaseThresholds =
                serde_json::from_value(json.clone()).map_err(|error| {
                    KerykeionError::InvalidConfiguration(format!(
                        "{spec}: --param solar_phase_thresholds= holds an invalid SolarPhaseThresholdsModel document: {error}"
                    ))
                })?;
            SolarPhaseThresholds::new(raw.cazimi_deg, raw.combust_deg, raw.under_beams_deg)
                .map(Some)
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter \"solar_phase_thresholds\""
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter \"solar_phase_thresholds\" needs a path to a JSON file, got {other:?}"
        ))),
    }
}

/// Exact admitted subject-family targets; other result families stay separate.
pub(crate) fn owns(spec: &str) -> bool {
    matches!(
        spec,
        "PlanetaryNodesFactory.from_julian_day"
            | "HouseComparisonFactory.get_house_comparison"
            | "RelationshipScoreFactory.get_relationship_score"
            | "RelationshipScoreFactoryV1.get_relationship_score"
            | "RelationshipScoreFactoryV2.get_relationship_score"
            | "CompositeSubjectFactory.get_midpoint_composite_subject_model"
            | "CompositeSubjectFactory.get_davison_composite_subject_model"
            | "TransitsTimeRangeFactory.get_transit_moments"
            | "TransitsTimeRangeFactory.get_transit_events"
            | "PlanetaryReturnFactory.next_return_from_year"
            | "PlanetaryReturnFactory.next_return_from_date"
            | "PlanetaryReturnFactory.next_return_from_month_and_year"
            | "PlanetaryReturnFactory.next_return_from_iso_formatted_time"
            | "PlanetaryReturnFactory.next_heliocentric_return_from_year"
            | "PlanetaryReturnFactory.next_heliocentric_return_from_date"
            | "PlanetaryReturnFactory.next_heliocentric_return"
            | "PlanetaryReturnFactory.next_heliocentric_return_from_iso_formatted_time"
            | "PlanetaryReturnFactory.next_lunar_node_crossing"
            | "PlanetaryReturnFactory.next_lunar_node_crossing_from_year"
            | "PlanetaryReturnFactory.next_lunar_node_crossing_from_date"
            | "PlanetaryReturnFactory.next_lunar_node_crossing_from_iso_formatted_time"
            | "AspectsFactory.single_chart_aspects"
            | "AspectsFactory.natal_aspects"
            | "AspectsFactory.dual_chart_aspects"
            | "AspectsFactory.synastry_aspects"
            | "AspectsFactory.single_chart_declination_aspects"
            | "AspectsFactory.dual_chart_declination_aspects"
    )
}
/// Acquire one actual model through its original profile and factory stages.
/// Without supplied profiles the selected constructor or static method binds
/// before body-service admission. Supplied profiles resolve in their adapter
/// before that binding; instance method binding waits for its real constructor.
/// No report, context or serialized view overtakes model acquisition.
pub(crate) fn acquire(
    profiles: &crate::profiles::StoredProfiles<'_>,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
    store_override: Option<&Path>,
) -> Result<Acquired, Outcome> {
    // Inline sequence items retain raw JSON in the invocation plan. Complete
    // their existing model coercion before required binding, profile resolution
    // or body services, then move that one result to the actual transit owner.
    let transit_points = match invoked.spec.as_str() {
        "TransitsTimeRangeFactory.get_transit_moments"
        | "TransitsTimeRangeFactory.get_transit_events"
            if call_kw(&invoked.kwargs, "ephemeris_data_points").is_some() =>
        {
            Some(
                call_required_subject_list(&invoked.spec, &invoked.kwargs, "ephemeris_data_points")
                    .map_err(|error| fail_with(&error, globals.traceback))?,
            )
        }
        _ => None,
    };
    // Bind only the current callable entry. An instance constructor must
    // complete before any method-requiredness check; supplied profiles precede
    // this stage in their acquisition owner below.
    if !invoked
        .kwargs
        .iter()
        .any(|(_, value)| matches!(value, CallArgValue::Subject(_)))
    {
        call_required_arguments(invoked, invoked.needs_instance)
            .map_err(|error| fail_with(&error, globals.traceback))?;
    }
    let store = crate::resolve_store(store_override, globals.traceback)?;
    let backend = crate::current_backend(globals.traceback)?;
    let model = match invoked.spec.as_str() {
        "PlanetaryNodesFactory.from_julian_day" => {
            acquire_nodes_julian_day(&backend, invoked, globals)
        }
        "HouseComparisonFactory.get_house_comparison"
        | "RelationshipScoreFactory.get_relationship_score"
        | "RelationshipScoreFactoryV1.get_relationship_score"
        | "RelationshipScoreFactoryV2.get_relationship_score"
        | "CompositeSubjectFactory.get_midpoint_composite_subject_model"
        | "CompositeSubjectFactory.get_davison_composite_subject_model" => {
            dual::acquire_pair(profiles, &backend, &store, invoked, globals)
        }
        "TransitsTimeRangeFactory.get_transit_moments"
        | "TransitsTimeRangeFactory.get_transit_events" => {
            transit::acquire_transits(profiles, &backend, &store, invoked, transit_points, globals)
        }
        "PlanetaryReturnFactory.next_return_from_year"
        | "PlanetaryReturnFactory.next_return_from_date"
        | "PlanetaryReturnFactory.next_return_from_month_and_year"
        | "PlanetaryReturnFactory.next_return_from_iso_formatted_time"
        | "PlanetaryReturnFactory.next_heliocentric_return_from_year"
        | "PlanetaryReturnFactory.next_heliocentric_return_from_date"
        | "PlanetaryReturnFactory.next_heliocentric_return"
        | "PlanetaryReturnFactory.next_heliocentric_return_from_iso_formatted_time"
        | "PlanetaryReturnFactory.next_lunar_node_crossing"
        | "PlanetaryReturnFactory.next_lunar_node_crossing_from_year"
        | "PlanetaryReturnFactory.next_lunar_node_crossing_from_date"
        | "PlanetaryReturnFactory.next_lunar_node_crossing_from_iso_formatted_time" => {
            returns::acquire_returns(profiles, &backend, &store, invoked, globals)
        }
        "AspectsFactory.single_chart_aspects"
        | "AspectsFactory.natal_aspects"
        | "AspectsFactory.dual_chart_aspects"
        | "AspectsFactory.synastry_aspects"
        | "AspectsFactory.single_chart_declination_aspects"
        | "AspectsFactory.dual_chart_declination_aspects" => {
            aspects::acquire_aspects(profiles, &backend, &store, invoked, globals)
        }
        _ => {
            return Err(fail_with(
                &KerykeionError::InternalError("unsupported subject result owner".into()),
                globals.traceback,
            ));
        }
    }?;
    Ok(Acquired::new(
        Product::plain(PayloadModel::SubjectsFamily(Box::new(model))),
        backend,
    ))
}
