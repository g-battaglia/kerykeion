//! Bare public callable acquisition using existing typed context services.
//!
//! The registry and planner own names, parameters and input decoding. This
//! adapter projects admitted documents to their existing checked models in the
//! declared Source union order. Only the actual returned string enters output.
use crate::call_techniques::payload::{Acquired, Model, Product};
use crate::{CallArgValue, CoercedValue, GlobalFlags, KerykeionError, Outcome};
use kerykeion_core::subjects::context::{ContextValue, to_context};
use serde_json::Value;

/// Shared schema-directed scalar input for declared context models.
use kerykeion_core::foundation::model_validation::document as model_document;

/// Genuine bare exports listed by the existing native registry.
pub(crate) fn owns(spec: &str) -> bool {
    matches!(spec, "to_context" | "DominantMethod" | "ChartDataModel")
}

/// Refuse a structurally impossible union arm before its nested model reader.
/// These are required, unaliased fields of the public declarations, rather
/// than discriminator values. Present nulls and all field values still reach
/// the existing reader; this check neither selects a model nor validates it.
fn require_fields(document: &Value, fields: &[&str]) -> Result<(), KerykeionError> {
    for field in fields {
        if document.get(*field).is_none() {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "missing field `{field}`"
            )));
        }
    }
    Ok(())
}

/// Admit plain scalar point fields through their actual canonical declaration.
/// The sign-number literal uses its own field hook; no field or angle is
/// normalized, and optional metadata retains existing null/required rules.
fn point(document: &Value) -> Result<String, KerykeionError> {
    let model: Box<kerykeion_core::foundation::models::ChartPoint> =
        model_document::numeric_fields(document)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    Ok(to_context(ContextValue::Point(&model)))
}
/// Run the canonical raw-value derivation before non-strict scalar decoding.
/// The existing opaque field declaration owns required types and literals.
fn lunar(document: &Value) -> Result<String, KerykeionError> {
    let prepared =
        kerykeion_core::foundation::models::LunarPhase::prepare_model_document(document.clone())?;
    let fields: kerykeion_core::foundation::models::LunarPhaseFields =
        model_document::numeric_fields(&prepared)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    let model = kerykeion_core::foundation::models::LunarPhase::from(fields);
    Ok(to_context(ContextValue::LunarPhase(&model)))
}
/// Decode canonical aspect scalars before the existing native context service.
/// The model owns required fields, speed defaults and the movement literal.
fn aspect(document: &Value) -> Result<String, KerykeionError> {
    let model: Box<kerykeion_core::analysis::aspects::Aspect> =
        model_document::numeric_fields(document)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    Ok(to_context(ContextValue::Aspect(&model)))
}
/// Decode one supplied single chart without replacing its canonical subject.
/// The same generic model schema owns analyses/defaults; a borrowed class view
/// reaches the existing section policy, with no placeholder subject or new XML.
fn single(document: &Value) -> Result<String, KerykeionError> {
    require_fields(document, &["subject"])?;
    if !matches!(
        document["chart_type"].as_str(),
        Some("Natal" | "Composite" | "SingleReturnChart")
    ) {
        return Err(KerykeionError::InvalidConfiguration(
            "invalid single-chart type".into(),
        ));
    }
    let chart = kerykeion_core::subjects::chart_data::chart_data_from_model_document(document)?;
    let kerykeion_core::subjects::chart_data::ChartData::CanonicalSingle(model) = chart else {
        return Err(KerykeionError::InvalidConfiguration(
            "invalid single-chart type".into(),
        ));
    };
    Ok(to_context(ContextValue::CanonicalSingleChartData(&model)))
}

/// Preserve the two distinct canonical subject unions of an admitted dual chart.
/// Required fields, nulls, optional analyses and empty-ring defaults remain in
/// the original schema. The shared natal reader owns ordinary Subject admission.
fn dual(document: &Value) -> Result<String, KerykeionError> {
    require_fields(document, &["first_subject", "second_subject"])?;
    if !matches!(
        document["chart_type"].as_str(),
        Some("Transit" | "Synastry" | "DualReturnChart" | "Progression")
    ) {
        return Err(KerykeionError::InvalidConfiguration(
            "invalid dual-chart type".into(),
        ));
    }
    let chart = kerykeion_core::subjects::chart_data::chart_data_from_model_document(document)?;
    let kerykeion_core::subjects::chart_data::ChartData::CanonicalDual(model) = chart else {
        return Err(KerykeionError::InvalidConfiguration(
            "invalid dual-chart type".into(),
        ));
    };
    Ok(to_context(ContextValue::CanonicalDualChartData(&model)))
}

/// Admit the element model's declared float totals and integer percentages.
/// All fields remain required; no percentage bounds or total normalization are
/// introduced. The same stored reader preserves arbitrary percentage integers.
fn element(document: &Value) -> Result<String, KerykeionError> {
    kerykeion_core::subjects::context::stored_distribution_to_context(
        "ElementDistributionModel",
        &kerykeion_core::foundation::json::Value::from_value(document.clone()),
    )
}

/// Admit the quality model through the same schema-directed scalar owner.
/// Required fields, malformed values and checked numeric limits retain the
/// existing errors; percentages retain exact integers through the live context kernel.
fn quality(document: &Value) -> Result<String, KerykeionError> {
    kerykeion_core::subjects::context::stored_distribution_to_context(
        "QualityDistributionModel",
        &kerykeion_core::foundation::json::Value::from_value(document.clone()),
    )
}
/// Read required moment labels/lists and nested declared aspect scalars.
/// Optional subjects retain their canonical model-document validation owner;
/// date strings are neither parsed nor reordered by this ingress.
fn moment(document: &Value) -> Result<String, KerykeionError> {
    let model: Box<kerykeion_core::techniques::transits::TransitMoment> =
        model_document::numeric_fields(document)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    Ok(to_context(ContextValue::TransitMoment(&model)))
}

/// Preserve the range's required moment list and optional subject/date fields.
/// Nested moments use their same declared fields and existing subject validator;
/// malformed/null required lists and checked numeric errors remain failures.
fn range(document: &Value) -> Result<String, KerykeionError> {
    let model: Box<kerykeion_core::techniques::transits::TransitsRange> =
        model_document::numeric_fields(document)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    Ok(to_context(ContextValue::TransitsRange(&model)))
}
/// Read the placement model's unbounded text and declared numeric fields.
/// Optional owner fields retain None defaults; required fields and malformed
/// values retain model errors. Numeric admission uses existing checked limits.
fn placement(document: &Value) -> Result<String, KerykeionError> {
    let model: Box<kerykeion_core::analysis::house_comparison::PointInHouse> =
        model_document::numeric_fields(document)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    Ok(to_context(ContextValue::PointInHouse(&model)))
}

/// Preserve required point lists and default-empty cusp lists in an overlay.
/// Nested placements use their actual declared scalar fields, without ordinal
/// bounds, string-enum restrictions or document-wide normalization.
fn comparison(document: &Value) -> Result<String, KerykeionError> {
    let model: Box<kerykeion_core::analysis::house_comparison::HouseComparison> =
        model_document::numeric_fields(document)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    Ok(to_context(ContextValue::HouseComparison(&model)))
}
/// Decode the existing overview and its nested declared scalar fields.
/// Sun instants use their canonical aware-datetime field reader; nullable
/// blocks, required fields, literals and the duration reader remain model-owned.
fn overview(document: &Value) -> Result<String, KerykeionError> {
    let model: Box<kerykeion_core::sky::moon_phase::MoonPhaseOverview> =
        model_document::numeric_fields(document)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    Ok(to_context(ContextValue::MoonPhaseOverview(&model)))
}
/// Read the declared solar-arc scalar fields before the existing context kernel.
/// String-valued names, required fields and empty-list defaults stay model-owned.
fn arc(document: &Value) -> Result<String, KerykeionError> {
    let model: Box<kerykeion_core::techniques::progressions::SolarArcResult> =
        model_document::numeric_fields(document)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    Ok(to_context(ContextValue::SolarArc(&model)))
}

/// Admit the dated subject declaration through its existing model owner.
/// Unlike the base/native unknown-sect representation, the public dated model
/// requires a non-null is_diurnal bool. Scalar decoding retains checked native
/// capacities; raw-cusp derivation and ordered validators remain owner-defined.
/// The complete model stays boxed through decoding, validation and rendering.
fn subject_model(
    document: &Value,
) -> Result<Box<kerykeion_core::foundation::models::Subject>, KerykeionError> {
    kerykeion_core::subjects::subject::dated_subject_from_model_document(document)
}

/// Render the admitted dated subject through the existing context service.
fn subject(document: &Value) -> Result<String, KerykeionError> {
    let model = subject_model(document)?;
    Ok(to_context(ContextValue::Subject(&model)))
}
/// Preserve embedded canonical parent handling in the existing composite reader.
fn composite(document: &Value) -> Result<String, KerykeionError> {
    require_fields(
        document,
        &["first_subject", "second_subject", "composite_chart_type"],
    )?;
    let kerykeion_core::subjects::chart_data::AnySubject::Composite(model) =
        kerykeion_core::subjects::chart_data::AnySubject::composite_from_model_document(document)?
    else {
        unreachable!("composite reader keeps its canonical owner")
    };
    Ok(to_context(ContextValue::Composite(&model)))
}
/// Preserve checked return metadata and original subject field aliases.
fn returned(document: &Value) -> Result<String, KerykeionError> {
    require_fields(document, &["return_type"])?;
    let kerykeion_core::subjects::chart_data::AnySubject::Return(model) =
        kerykeion_core::subjects::chart_data::AnySubject::return_from_model_document(document)?
    else {
        unreachable!("return reader keeps its canonical owner")
    };
    Ok(to_context(ContextValue::Return(&model)))
}

/// Try the sixteen file-backed model arms in the public annotation's order.
/// The planner currently parses file JSON before schema validation; its first
/// nominal model label is therefore not a validated type. Inline midpoint lists
/// remain the separate seventeenth arm, never a new file-loading convention.
/// A native integer capacity failure is retained only if every arm rejects;
/// it never prevents a later valid arm from accepting the document.
fn document_context(document: &Value) -> Result<String, KerykeionError> {
    use crate::call::cli_introspect::CliAnnotation;
    let parameters = crate::call::cli_annotations::function_specs("to_context")
        .ok_or_else(|| KerykeionError::InternalError("to_context metadata missing".into()))?;
    let annotation = &parameters
        .first()
        .ok_or_else(|| KerykeionError::InternalError("to_context model parameter missing".into()))?
        .annotation;
    let CliAnnotation::Union(arms) = annotation else {
        return Err(KerykeionError::InternalError(
            "to_context union metadata changed".into(),
        ));
    };
    let mut capacity_error = None;
    for arm in arms {
        let read: fn(&Value) -> Result<String, KerykeionError> = match arm {
            CliAnnotation::Subject => subject,
            CliAnnotation::Model(name) => match name.as_str() {
                "KerykeionPointModel" => point,
                "LunarPhaseModel" => lunar,
                "CompositeSubjectModel" => composite,
                "PlanetReturnModel" => returned,
                "AspectModel" => aspect,
                "SingleChartDataModel" => single,
                "DualChartDataModel" => dual,
                "ElementDistributionModel" => element,
                "QualityDistributionModel" => quality,
                "TransitMomentModel" => moment,
                "TransitsTimeRangeModel" => range,
                "PointInHouseModel" => placement,
                "HouseComparisonModel" => comparison,
                "MoonPhaseOverviewModel" => overview,
                "SolarArcSubjectModel" => arc,
                _ => {
                    return Err(KerykeionError::InternalError(format!(
                        "unmapped to_context model metadata: {name}"
                    )));
                }
            },
            CliAnnotation::List(_) => continue,
            _ => {
                return Err(KerykeionError::InternalError(
                    "unexpected to_context union arm".into(),
                ));
            }
        };
        match read(document) {
            Ok(text) => return Ok(text),
            Err(error) if model_document::is_integer_capacity(&error) => {
                capacity_error = Some(error);
            }
            Err(_) => {}
        }
    }
    if let Some(error) = capacity_error {
        return Err(error);
    }
    Err(KerykeionError::InvalidConfiguration(
        "to_context: model document fits none of its supported context models".into(),
    ))
}

/// Decode the planner's already parsed inline midpoint list without reparsing.
/// A generic empty list retains the public ambiguity error; the explicit
/// midpoints_to_context service remains separately able to represent emptiness.
fn midpoint_context(values: &[CoercedValue]) -> Result<String, KerykeionError> {
    if values.is_empty() {
        return Err(KerykeionError::InvalidConfiguration(
            "Cannot serialize an empty list: its element type is ambiguous. For an intentionally empty midpoints set call midpoints_to_context([]) directly.".into(),
        ));
    }
    let mut models = Vec::with_capacity(values.len());
    for value in values {
        let CoercedValue::Json(document) = value else {
            return Err(KerykeionError::InvalidConfiguration(
                "to_context: expected an inline list of midpoint models".into(),
            ));
        };
        models.push(
            model_document::numeric_fields::<kerykeion_core::analysis::midpoints::Midpoint>(
                document,
            )
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?,
        );
    }
    Ok(to_context(ContextValue::Midpoints(&models)))
}

/// Invoke the actual context service after its required input is admitted.
/// No backend, profile store, report union or selected renderer is acquired.
fn context(invoked: &crate::call::cli_call::InvokePlan) -> Result<String, KerykeionError> {
    match crate::call_kw(&invoked.kwargs, "model") {
        Some(CallArgValue::Param(CoercedValue::RawModelDocument { model, json })) => {
            if model_document::chart_model_kind(model).is_some() {
                kerykeion_core::subjects::context::stored_chart_to_context(model, json)
            } else if model == "MoonPhaseOverviewModel" {
                let overview =
                    kerykeion_core::sky::moon_phase::StoredMoonOverviewDocument::from_model_document(
                        json,
                    )?;
                kerykeion_core::subjects::context::stored_moon_overview_to_context(&overview)
            } else {
                kerykeion_core::subjects::context::stored_distribution_to_context(model, json)
            }
        }
        Some(CallArgValue::Param(CoercedValue::ModelDocument { json, .. })) => {
            document_context(json)
        }
        Some(CallArgValue::Param(CoercedValue::List(values))) => midpoint_context(values),
        None => Err(KerykeionError::InternalError(
            "to_context required model was not bound".into(),
        )),
        Some(_) => Err(KerykeionError::InvalidConfiguration(
            "to_context: expected a model JSON document or inline midpoint list".into(),
        )),
    }
}

/// Acquire one actual bare callable result before format/output admission.
/// Literal and union aliases are callable in typing metadata and refuse construction.
/// The standard constructor error is transported through the existing CLI role.
/// Python live invocation still calls its original current alias directly.
pub(crate) fn acquire(
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Acquired, Outcome> {
    crate::call_charts::call_required_arguments(invoked, false)
        .map_err(|error| crate::fail_with(&error, globals.traceback))?;
    let result = match invoked.spec.as_str() {
        "to_context" => context(invoked),
        "ChartDataModel" => Err(KerykeionError::InvalidType(
            "Cannot instantiate typing.Union".into(),
        )),
        "DominantMethod" => Err(KerykeionError::InvalidType(
            "Cannot instantiate typing.Literal".into(),
        )),
        _ => Err(KerykeionError::InternalError(
            "unsupported bare callable acquisition".into(),
        )),
    };
    let text = result.map_err(|error| crate::fail_with(&error, globals.traceback))?;
    Ok(text_result(text))
}

/// Pack only the completed string after context/model-reader frames return.
/// Unrelated payload enum temporaries never remain below schema projection.
fn text_result(text: String) -> Acquired {
    Acquired::without_backend(Product::plain(Model::Text(text)))
}
