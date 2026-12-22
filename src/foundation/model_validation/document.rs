//! Native Serde admission for stored model documents and scalar fields.
//!
//! Existing Rust declarations choose required fields, defaults and scalar types.
//! Numeric strings, booleans and integral floats use the shared checked scalar
//! reader. Stored presentation views serialize an admitted native model once;
//! no Pydantic schema walk or diagnostic replication is performed. Non-finite
//! values and integers beyond the native i64 domain return clear errors.

mod errors;
pub use errors::model_validation_schema_title;
pub(crate) use errors::{SubjectModel, validate_subject_fields_ordered};

use serde::Deserializer;
use serde::de::{self, DeserializeOwned, IntoDeserializer, Visitor};
use serde_json::{Error, Value};

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn chart_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
    single: bool,
) -> crate::foundation::error::Result<crate::subjects::chart_data::ChartData> {
    let chart = crate::subjects::chart_data::chart_data_from_model_document(document)?;
    let is_single = matches!(
        chart,
        crate::subjects::chart_data::ChartData::Single(_)
            | crate::subjects::chart_data::ChartData::CanonicalSingle(_)
    );
    if single != is_single {
        return Err(crate::KerykeionError::InvalidConfiguration(
            "chart document does not match selected declaration".into(),
        ));
    }
    Ok(chart)
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn point_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::foundation::models::ChartPoint> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn aspect_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::analysis::aspects::Aspect> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn lunar_from_ordered_model_document(
    _document: &Value,
    ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::foundation::models::LunarPhase> {
    let prepared_ordered =
        crate::foundation::model_validation::inputs::admission::lunar_ordered_document(
            ordered.clone(),
        )?;
    let prepared = prepared_ordered
        .value()
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))?;
    serde_json::from_value::<crate::foundation::models::LunarPhaseFields>(prepared)
        .map(crate::foundation::models::LunarPhase::from)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Select canonical distributions with existing stored presentation views.
/// This is declaration metadata, not a probe of input values or capacity.
pub fn distribution_model_kind(name: &str) -> Option<bool> {
    errors::distribution_model_kind(name)
}

/// Select a canonical single/dual stored-chart declaration.
/// The same field-table owner supplies the names and distinguishes both shapes.
pub fn chart_model_kind(name: &str) -> Option<bool> {
    errors::chart_model_kind(name)
}

/// Validate parsed model data using the existing native declaration.
///
/// Use the parsed value and its matching ordered field view. Recognized
/// declarations use their native model, field and capacity rules. Parsing,
/// reading files and mapping errors for display belong to the caller. The
/// input is borrowed, so no value is replaced or serialized. Declarations
/// without an owned reader remain the consuming model's responsibility.
///
/// # Errors
///
/// Returns the selected declaration's validation error or a model shape
/// error if a recognized declaration receives a non-object.
pub fn validate_ordered_model_document(
    model: &str,
    json: &Value,
    ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<()> {
    if model_validation_schema_title(model).is_some() && !json.is_object() {
        return Err(crate::KerykeionError::InvalidConfiguration(
            "model document must be an object".into(),
        ));
    }
    // Each subject declaration validates through its own existing owner.
    // Do not select a different overlapping class and then reject its label.
    match model {
        "KerykeionPointModel" => {
            point_from_ordered_model_document(json, ordered)?;
        }
        "AspectModel" => {
            aspect_from_ordered_model_document(json, ordered)?;
        }
        "MidpointModel" => {
            midpoint_from_ordered_model_document(json, ordered)?;
        }
        "PointInHouseModel" => {
            placement_from_ordered_model_document(json, ordered)?;
        }
        "TransitMomentModel" => {
            transit_moment_from_ordered_model_document(json, ordered)?;
        }
        "TransitsTimeRangeModel" => {
            transit_range_from_ordered_model_document(json, ordered)?;
        }
        "LunarPhaseModel" => {
            lunar_from_ordered_model_document(json, ordered)?;
        }
        "ElementDistributionModel" => {
            element_distribution_from_ordered_model_document(json, ordered)?;
        }
        "QualityDistributionModel" => {
            quality_distribution_from_ordered_model_document(json, ordered)?;
        }
        "ProfectionsModel" => {
            profections_from_ordered_model_document(json, ordered)?;
        }
        "FirdariaModel" => {
            firdaria_from_ordered_model_document(json, ordered)?;
        }
        "SolarPhaseThresholdsModel" => {
            solar_thresholds_from_ordered_model_document(json, ordered)?;
        }
        "HoraryIndicatorsModel" => {
            horary_from_ordered_model_document(json, ordered)?;
        }
        "HouseComparisonModel" => {
            house_comparison_from_ordered_model_document(json, ordered)?;
        }
        "SolarArcSubjectModel" => {
            solar_arc_from_ordered_model_document(json, ordered)?;
        }
        "DominantsModel" => {
            dominants_from_ordered_model_document(json, ordered)?;
        }
        "MutualReceptionsModel" => {
            mutual_receptions_from_ordered_model_document(json, ordered)?;
        }
        "ZodiacalReleasingModel" => {
            zodiacal_from_ordered_model_document(json, ordered)?;
        }
        "KerykeionSettingsModel" => {
            settings_from_ordered_model_document(json, ordered)?;
        }
        "MoonPhaseOverviewModel" => {
            moon_overview_from_ordered_model_document(json, ordered)?;
        }
        "AstrologicalSubjectModel" => {
            crate::subjects::subject::dated_subject_from_ordered_model_document(json, ordered)?;
        }
        "CompositeSubjectModel" => {
            crate::subjects::chart_data::AnySubject::composite_from_ordered_model_document(
                json,
                Some(ordered),
            )?;
        }
        "PlanetReturnModel" => {
            crate::subjects::chart_data::AnySubject::return_from_ordered_model_document(
                json,
                Some(ordered),
            )?;
        }
        _ => {}
    }
    // These two canonical chart declarations already have a shared reader.
    // Validate at coercion, where the original raw path and union-arm order
    // still exist, rather than replacing their failure with a callee message.
    if matches!(model, "SingleChartDataModel" | "DualChartDataModel") {
        let chart =
            chart_from_ordered_model_document(json, ordered, model == "SingleChartDataModel")?;
        let single = matches!(
            chart,
            crate::subjects::chart_data::ChartData::CanonicalSingle(_)
        );
        if single != (model == "SingleChartDataModel") {
            return Err(crate::KerykeionError::InvalidConfiguration(format!(
                "document does not validate as {model}"
            )));
        }
    }
    Ok(())
}

/// Identify declarations with an existing checked stored-document owner.
/// Selection precedes parsing/admission, never a typed failure or value probe.
pub fn raw_model_kind(name: &str) -> bool {
    distribution_model_kind(name).is_some()
        || chart_model_kind(name).is_some()
        || matches!(
            name,
            "ProfectionsModel"
                | "FirdariaModel"
                | "ZodiacalReleasingModel"
                | "HoraryIndicatorsModel"
                | "DominantsModel"
                | "MoonPhaseOverviewModel"
        )
}

/// Admit stored presentation data through the existing native model owner.
/// Defaults and scalar types remain declaration-owned. Native integers use the
/// checked i64 domain; no timeline, chart or astronomical observation is made.
///
/// # Errors
/// Returns a clear native schema, model-rule or checked-capacity error.
pub fn raw_model_document(
    name: &str,
    document: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::foundation::json::Value> {
    if chart_model_kind(name).is_some() {
        chart_from_raw_model_document(name, document)
    } else if name == "ProfectionsModel" {
        profections_from_raw_model_document(document)
    } else if name == "FirdariaModel" {
        firdaria_from_raw_model_document(document)
    } else if name == "ZodiacalReleasingModel" {
        zodiacal_from_raw_model_document(document)
    } else if name == "HoraryIndicatorsModel" {
        horary_from_raw_model_document(document)
    } else if name == "MoonPhaseOverviewModel" {
        moon_overview_from_raw_model_document(document)
    } else if name == "DominantsModel" {
        dominants_from_raw_model_document(document)
    } else {
        distribution_from_raw_model_document(name, document)
    }
}

/// Admit stored presentation data through the existing native model owner.
/// Defaults and scalar types remain declaration-owned. Native integers use the
/// checked i64 domain; no timeline, chart or astronomical observation is made.
///
/// # Errors
/// Returns a clear native schema, model-rule or checked-capacity error.
pub fn profections_from_raw_model_document(
    document: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::foundation::json::Value> {
    errors::prepare_profections_raw(document)
}

/// Admit stored presentation data through the existing native model owner.
/// Defaults and scalar types remain declaration-owned. Native integers use the
/// checked i64 domain; no timeline, chart or astronomical observation is made.
///
/// # Errors
/// Returns a clear native schema, model-rule or checked-capacity error.
pub fn zodiacal_from_raw_model_document(
    document: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::foundation::json::Value> {
    errors::prepare_zodiacal_raw(document)
}

/// Admit stored presentation data through the existing native model owner.
/// Defaults and scalar types remain declaration-owned. Native integers use the
/// checked i64 domain; no timeline, chart or astronomical observation is made.
///
/// # Errors
/// Returns a clear native schema, model-rule or checked-capacity error.
pub fn horary_from_raw_model_document(
    document: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::foundation::json::Value> {
    errors::prepare_horary_raw(document)
}

/// Admit stored presentation data through the existing native model owner.
/// Defaults and scalar types remain declaration-owned. Native integers use the
/// checked i64 domain; no timeline, chart or astronomical observation is made.
///
/// # Errors
/// Returns a clear native schema, model-rule or checked-capacity error.
pub fn dominants_from_raw_model_document(
    document: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::foundation::json::Value> {
    errors::prepare_dominants_raw(document)
}

/// Admit stored presentation data through the existing native model owner.
/// Defaults and scalar types remain declaration-owned. Native integers use the
/// checked i64 domain; no timeline, chart or astronomical observation is made.
///
/// # Errors
/// Returns a clear native schema, model-rule or checked-capacity error.
pub fn moon_overview_from_raw_model_document(
    document: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::foundation::json::Value> {
    errors::prepare_moon_overview_raw(document)
}

/// Admit stored presentation data through the existing native model owner.
/// Defaults and scalar types remain declaration-owned. Native integers use the
/// checked i64 domain; no timeline, chart or astronomical observation is made.
///
/// # Errors
/// Returns a clear native schema, model-rule or checked-capacity error.
pub fn firdaria_from_raw_model_document(
    document: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::foundation::json::Value> {
    errors::prepare_firdaria_raw(document)
}

/// Borrow a supplied chart field after complete Serde model admission.
/// Missing optional/list fields use the existing chart declaration's defaults.
///
/// # Errors
/// Returns an internal error for an absent required or unknown chart field.
pub fn chart_field<'a>(
    document: &'a crate::foundation::json::Value,
    field: &str,
    single: bool,
) -> crate::foundation::error::Result<std::borrow::Cow<'a, crate::foundation::json::Value>> {
    errors::chart_field(document, field, single)
}

/// Admit stored presentation data through the existing native model owner.
/// Defaults and scalar types remain declaration-owned. Native integers use the
/// checked i64 domain; no timeline, chart or astronomical observation is made.
///
/// # Errors
/// Returns a clear native schema, model-rule or checked-capacity error.
pub fn chart_from_raw_model_document(
    name: &str,
    document: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::foundation::json::Value> {
    let single = chart_model_kind(name).ok_or_else(|| {
        crate::KerykeionError::InvalidConfiguration(format!(
            "unsupported stored chart declaration: {name}"
        ))
    })?;
    errors::validate_chart_raw(document, single)?;
    let mut prepared = document.clone();
    if let crate::foundation::json::Value::Object(fields) = &mut prepared {
        for (field, elements) in [
            ("element_distribution", true),
            ("quality_distribution", false),
        ] {
            let (_, value) = fields
                .iter_mut()
                .find(|(key, _)| key == field)
                .ok_or_else(|| {
                    crate::KerykeionError::InternalError(
                        "admitted chart distribution disappeared".into(),
                    )
                })?;
            normalize_distribution(value, elements)?;
        }
        if !single
            && let Some((_, score)) = fields
                .iter_mut()
                .find(|(key, _)| key == "relationship_score")
            && !matches!(score, crate::foundation::json::Value::Null)
        {
            *score = errors::project_relationship_score_raw(score)?;
        }
    }
    Ok(prepared)
}

/// Admit stored presentation data through the existing native model owner.
/// Defaults and scalar types remain declaration-owned. Native integers use the
/// checked i64 domain; no timeline, chart or astronomical observation is made.
///
/// # Errors
/// Returns a clear native schema, model-rule or checked-capacity error.
pub fn distribution_from_raw_model_document(
    name: &str,
    document: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::foundation::json::Value> {
    let elements = distribution_model_kind(name).ok_or_else(|| {
        crate::KerykeionError::InvalidConfiguration(format!(
            "unsupported stored distribution declaration: {name}"
        ))
    })?;
    errors::validate_distribution_raw(document, elements)?;
    let mut prepared = document.clone();
    normalize_distribution(&mut prepared, elements)?;
    Ok(prepared)
}

/// Normalize only already admitted percentage nodes through the shared integer
/// owner. Direct and nested distributions use this same seven-field loop;
/// totals, unknown extras and the original diagnostic document stay untouched.
fn normalize_distribution(
    document: &mut crate::foundation::json::Value,
    elements: bool,
) -> crate::foundation::error::Result<()> {
    if let crate::foundation::json::Value::Object(fields) = document {
        for (_, field) in crate::subjects::context::model_fields::distribution_fields(elements) {
            let (_, value) = fields
                .iter_mut()
                .find(|(key, _)| key == field)
                .ok_or_else(|| {
                    crate::KerykeionError::InternalError(
                        "admitted distribution field disappeared".into(),
                    )
                })?;
            *value = crate::foundation::json::Value::Integer(metadata_integer(value).ok_or_else(
                || {
                    crate::KerykeionError::InternalError(
                        "admitted distribution integer changed".into(),
                    )
                },
            )?);
        }
    }
    Ok(())
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn element_distribution_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::subjects::chart_data::ElementDistribution> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn quality_distribution_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::subjects::chart_data::QualityDistribution> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn midpoint_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::analysis::midpoints::Midpoint> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn placement_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::analysis::house_comparison::PointInHouse> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn profections_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::techniques::profections::Profections> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn firdaria_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::techniques::firdaria::Firdaria> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn solar_thresholds_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::sky::phenomena::SolarPhaseThresholds> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn horary_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::analysis::horary::HoraryIndicators> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn transit_moment_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::techniques::transits::TransitMoment> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn transit_range_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::techniques::transits::TransitsRange> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn house_comparison_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::analysis::house_comparison::HouseComparison> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn solar_arc_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::techniques::progressions::SolarArcResult> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn dominants_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::analysis::dominants::Dominants> {
    serde_json::from_value(document.clone())
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn mutual_receptions_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::analysis::receptions::MutualReceptions> {
    serde_json::from_value(document.clone())
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn settings_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::configuration::chart_settings::KerykeionSettings> {
    serde_json::from_value(document.clone())
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn zodiacal_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::techniques::zodiacal_releasing::ZodiacalReleasing> {
    serde_json::from_value(document.clone())
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Read stored model data using its existing native declaration and rules.
/// Ordered input is accepted for caller compatibility; native admission returns
/// clear Serde/scalar errors rather than Pydantic diagnostic replicas.
/// No chart or ephemeris is calculated.
///
/// # Errors
/// Returns the selected declaration, model-rule or checked-capacity error.
pub(crate) fn moon_overview_from_ordered_model_document(
    document: &Value,
    _ordered: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<crate::sky::moon_phase::MoonPhaseOverview> {
    numeric_fields(document)
        .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Admit the shared object boundary and first required base-subject field.
///
/// The three canonical subject declarations inherit an object model whose first
/// field is required string `name`. Retain its field-admission failure before
/// class-specific required fields. This utility does not execute before-model
/// validators; their execution and error ordering remain a caller obligation.
/// Numeric values, metadata defaults and later fields stay with the actual
/// dated/composite/return readers and their existing validator policies.
/// No input is mutated, calculated or serialized through a second model.
///
/// # Errors
/// Returns neutral field-error data for a non-object root or missing/non-string
/// name. Every other field error remains with the selected model reader.
pub fn validate_base_subject_input(document: &Value) -> crate::foundation::error::Result<()> {
    let fields = document
        .as_object()
        .ok_or_else(|| crate::KerykeionError::ModelValidation {
            location: String::new(),
            message: "Input should be an object".into(),
        })?;
    let Some(name) = fields.get("name") else {
        return Err(crate::KerykeionError::ModelValidation {
            location: "name".into(),
            message: "Field required".into(),
        });
    };
    if !name.is_string() {
        return Err(crate::KerykeionError::ModelValidation {
            location: "name".into(),
            message: "Input should be a valid string".into(),
        });
    }
    Ok(())
}

/// Owned diagnostic for the checked signed-integer model capacity boundary.
const INTEGER_CAPACITY_MESSAGE: &str = "model integer outside native i64 capacity";

/// Recognize this decoder's checked signed-integer capacity refusal.
/// Only its exact owned InvalidConfiguration message matches; no prefix,
/// suffix or unrelated schema/validator error is accepted. Union consumers can
/// retain this refusal while continuing to try every later valid model arm.
pub fn is_integer_capacity(error: &crate::KerykeionError) -> bool {
    matches!(error, crate::KerykeionError::InvalidConfiguration(message)
        if message == INTEGER_CAPACITY_MESSAGE)
}

/// Parse the existing non-strict model boolean words without trimming.
/// Matching is ASCII case-insensitive. Unknown words, surrounding whitespace
/// and non-ASCII spellings return None without coercion or application calls.
pub fn boolean_text(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "0" | "off" | "f" | "false" | "n" | "no" => Some(false),
        "1" | "on" | "t" | "true" | "y" | "yes" => Some(true),
        _ => None,
    }
}

/// Decode an already parsed context document using its actual Serde fields.
/// Float strings trim Unicode outer whitespace, then use ASCII decimal syntax
/// with signs, exponents and digit-separated underscores. Integer strings retain
/// exact digits and admit only a zero decimal fraction, never exponent syntax.
/// Boolean fields reuse model words and admit only numeric zero/one; other
/// field types and enum payloads retain their existing Serde admission.
///
/// # Errors
/// Returns the existing Serde schema error for malformed, null or missing fields
/// and malformed numeric strings. Non-finite floats and integers beyond the
/// signed i64 domain return explicit checked errors, without rounding or clamps.
pub fn numeric_fields<T: DeserializeOwned>(document: &Value) -> Result<T, Error> {
    T::deserialize(NumericFields(document))
}

/// Decode one model field through its declared scalar type.
///
/// Point fields, auxiliary records and flattened metadata request their actual
/// numeric type through the same scalar reader. Serde flattening buffers input
/// before requesting a field type; re-entry retains the same grammar and capacity
/// errors. It parses raw input only; it neither serializes a live model nor
/// normalizes unrelated fields. Missing/default/null behavior remains owned by
/// the declaration and the selected field type.
///
/// # Errors
/// Propagates the same input, field and checked-capacity failures as [`numeric_fields`].
pub(crate) fn deserialize_numeric_field<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let raw = <Value as serde::Deserialize>::deserialize(deserializer)?;
    numeric_fields(&raw).map_err(de::Error::custom)
}

/// Read the canonical nested integer field before its shared group validator.
///
/// The subject declaration uses ordinary non-strict integers. Decode each entry
/// with the existing checked i64 reader, then run the same size/order/range/reuse
/// policy as live and typed subjects. Successful houses are 1..=12, so narrowing
/// to the existing u8 storage is lossless. Defaults and pre-model missing/null
/// cusp derivation remain with their original declaration and document owner.
///
/// # Errors
/// Propagates scalar, nested-shape and i64-capacity errors before group checks;
/// group failures keep the shared policy's first diagnostic. No chart is cast.
pub(crate) fn deserialize_house_groups<'de, D>(deserializer: D) -> Result<Vec<Vec<u8>>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = <Value as serde::Deserialize>::deserialize(deserializer)?;
    let groups: Vec<Vec<i64>> = numeric_fields(&raw).map_err(de::Error::custom)?;
    crate::foundation::model_validation::inputs::admission::check_groups(&groups).map_err(
        |error| match error {
            crate::KerykeionError::InvalidConfiguration(message) => de::Error::custom(message),
            error => de::Error::custom(error),
        },
    )?;
    groups
        .into_iter()
        .map(|group| {
            group
                .into_iter()
                .map(|house| u8::try_from(house).map_err(de::Error::custom))
                .collect()
        })
        .collect()
}

/// Canonical decimal string capacity, separate from existing integer nodes and
/// the JSON decoder's runtime policy. Signs, separators, outer whitespace,
/// leading zeroes and an admitted zero-only decimal suffix do not consume it.
const MODEL_INTEGER_STRING_MAX_SIGNIFICANT_DIGITS: usize = 4300;

/// Parse a non-strict model integer string without a floating-point conversion.
/// The existing checked integer owner validates signs and digit-separated
/// underscores. A decimal suffix must contain only zero digits, with that same
/// separator grammar; empty fractions, exponent syntax and Unicode digits fail.
/// Outer Unicode whitespace is removed before the ASCII content check. Valid
/// normalized strings exceeding the canonical significant-digit bound return
/// Capacity before integer construction; existing typed i64 checks stay separate.
fn normalized_model_integer(
    raw: &str,
) -> Result<String, crate::foundation::numbers::number_text::IntegerParseError> {
    use crate::foundation::numbers::number_text::{IntegerParseError, normalized_integer};
    let raw = raw.trim();
    if !raw.is_ascii() {
        return Err(IntegerParseError::Syntax);
    }
    let whole = if let Some((whole, fraction)) = raw.split_once('.') {
        if fraction.is_empty()
            || !fraction.bytes().all(|byte| matches!(byte, b'0' | b'_'))
            || normalized_integer(fraction).is_err()
        {
            return Err(IntegerParseError::Syntax);
        }
        whole
    } else {
        raw
    };
    let normalized = normalized_integer(whole)?;
    let magnitude = normalized.strip_prefix('-').unwrap_or(&normalized);
    if magnitude.trim_start_matches('0').len() > MODEL_INTEGER_STRING_MAX_SIGNIFICANT_DIGITS {
        return Err(IntegerParseError::Capacity);
    }
    Ok(normalized)
}

/// Project the same model integer grammar only at an actual typed i64 boundary.
fn integer_text(
    raw: &str,
) -> Result<i64, crate::foundation::numbers::number_text::IntegerParseError> {
    normalized_model_integer(raw)?
        .parse()
        .map_err(|_| crate::foundation::numbers::number_text::IntegerParseError::Capacity)
}

/// Read one actual declared floating field from lossless JSON.
/// Only a floating declaration projects a raw arbitrary integer to finite f64;
/// ordinary operands reuse NumericFields unchanged. Integer percentages never
/// enter this helper. Errors retain the existing field-reader category/message.
pub(crate) fn float_from_raw_model_field(
    value: &crate::foundation::json::Value,
) -> Result<f64, Error> {
    if matches!(value, crate::foundation::json::Value::Integer(_)) {
        return value
            .as_f64()
            .ok_or_else(|| de::Error::custom("non-finite model float fields are not supported"));
    }
    let typed = value
        .value()
        .map_err(|error| <Error as de::Error>::custom(error.to_string()))?;
    numeric_fields(&typed)
}

/// Admit a plain model integer without narrowing arbitrary decimal values.
/// Strings use the same ASCII/decimal-zero grammar as typed model fields. An
/// integral binary float converts from its exact binary value, never through a
/// short decimal spelling; malformed inputs return None and non-finite floats
/// retain the existing checked failure. Boolean zero/one admission is unchanged.
fn metadata_integer(
    value: &crate::foundation::json::Value,
) -> Option<bigdecimal::num_bigint::BigInt> {
    use crate::foundation::json::Value as Raw;
    use bigdecimal::{FromPrimitive, num_bigint::BigInt};
    match value {
        Raw::Integer(integer) => Some(integer.clone()),
        Raw::Bool(value) => Some(BigInt::from(u8::from(*value))),
        Raw::String(text) => normalized_model_integer(text)
            .ok()
            .and_then(|text| text.parse().ok()),
        Raw::Number(number) => {
            if let Some(value) = number.as_i64() {
                Some(BigInt::from(value))
            } else if let Some(value) = number.as_u64() {
                Some(BigInt::from(value))
            } else {
                number
                    .as_f64()
                    .filter(|value| value.fract() == 0.0)
                    .and_then(BigInt::from_f64)
            }
        }
        _ => None,
    }
}

/// Preserve a finite integral float's exact integer value before checked parsing.
/// Fixed zero precision prints the actual binary64 integer, rather than a short
/// round-trip decimal that may denote a different integer above 2^53. No numeric
/// cast, saturation or string-to-float conversion occurs.
fn integer_float(value: f64) -> Result<i64, Error> {
    if !value.is_finite() {
        return Err(de::Error::custom(
            "non-finite model integer fields are not supported",
        ));
    }
    if value.fract() != 0.0 {
        return Err(de::Error::custom("fractional model integer field"));
    }
    integer_text(&format!("{value:.0}")).map_err(|error| match error {
        crate::foundation::numbers::number_text::IntegerParseError::Capacity => integer_capacity(),
        crate::foundation::numbers::number_text::IntegerParseError::Syntax => {
            de::Error::custom("invalid model integer field")
        }
    })
}

/// Explicit standalone capacity refusal for a valid larger integer.
fn integer_capacity() -> Error {
    de::Error::custom(INTEGER_CAPACITY_MESSAGE)
}

/// Borrow one JSON value while the consuming schema selects its actual type.
struct NumericFields<'a>(&'a Value);

impl<'de> IntoDeserializer<'de, Error> for NumericFields<'de> {
    type Deserializer = Self;

    /// Keep the same borrowed value through a sequence or mapping child seed.
    fn into_deserializer(self) -> Self {
        self
    }
}

impl<'de> Deserializer<'de> for NumericFields<'de> {
    type Error = Error;

    /// Visit containers with the same typed child adapter; primitives stay raw.
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.0 {
            Value::Array(values) => {
                let mut input = de::value::SeqDeserializer::new(values.iter().map(NumericFields));
                let value = visitor.visit_seq(&mut input)?;
                input.end()?;
                Ok(value)
            }
            Value::Object(values) => {
                let mut input = de::value::MapDeserializer::new(
                    values
                        .iter()
                        .map(|(key, value)| (key.as_str(), NumericFields(value))),
                );
                let value = visitor.visit_map(&mut input)?;
                input.end()?;
                Ok(value)
            }
            value => value.deserialize_any(visitor),
        }
    }

    /// Convert only an actual float field, retaining the existing scalar parser.
    /// Trimming precedes the ASCII check: consumed Pydantic accepts Unicode outer
    /// whitespace but rejects Unicode digits. Non-finite strings stay refused.
    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.0 {
            Value::String(raw) => {
                let raw = raw.trim();
                if raw.is_ascii()
                    && let Some(value) =
                        crate::foundation::numbers::number_text::parse_py_float(raw)
                {
                    if !value.is_finite() {
                        return Err(de::Error::custom(
                            "non-finite model float fields are not supported",
                        ));
                    }
                    return visitor.visit_f64(value);
                }
                self.0.deserialize_f64(visitor)
            }
            Value::Bool(value) => visitor.visit_f64(if *value { 1.0 } else { 0.0 }),
            value => value.deserialize_f64(visitor),
        }
    }

    /// Convert only a declared signed integer using exact decimal digits.
    /// Boolean and finite integral float inputs follow the consumed model field;
    /// fractional values, malformed strings and capacity overflow stay errors.
    fn deserialize_i64<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.0 {
            Value::String(raw) => match integer_text(raw) {
                Ok(value) => visitor.visit_i64(value),
                Err(crate::foundation::numbers::number_text::IntegerParseError::Capacity) => {
                    Err(integer_capacity())
                }
                Err(crate::foundation::numbers::number_text::IntegerParseError::Syntax) => {
                    self.0.deserialize_i64(visitor)
                }
            },
            Value::Bool(value) => visitor.visit_i64(i64::from(*value)),
            Value::Number(value) if value.is_f64() => visitor.visit_i64(integer_float(
                value.as_f64().expect("JSON floating-point number"),
            )?),
            Value::Number(value) if value.as_i64().is_none() => Err(integer_capacity()),
            value => value.deserialize_i64(visitor),
        }
    }

    /// Admit only the schema-requested bool using the existing model grammar.
    /// String matching does not trim. Numeric zero/one convert without general
    /// truthiness; unknown words, other numbers and shapes keep Serde errors.
    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        let value = match self.0 {
            Value::String(raw) => boolean_text(raw),
            Value::Number(raw) => match raw.as_f64() {
                Some(0.0) => Some(false),
                Some(1.0) => Some(true),
                _ => None,
            },
            Value::Bool(value) => Some(*value),
            _ => None,
        };
        if let Some(value) = value {
            visitor.visit_bool(value)
        } else {
            self.0.deserialize_bool(visitor)
        }
    }

    /// Preserve null as None and retain typed decoding for a present child.
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.0.is_null() {
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    /// Unwrap only the schema's newtype wrapper, without changing its child.
    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    /// Preserve the existing enum reader, including its original variant data.
    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.0.deserialize_enum(name, variants, visitor)
    }

    serde::forward_to_deserialize_any! {
        i8 i16 i32 i128 u8 u16 u32 u64 u128 f32 char str string
        bytes byte_buf unit unit_struct seq tuple tuple_struct map struct
        identifier ignored_any
    }
}

#[cfg(test)]
mod tests {
    use super::numeric_fields;
    use crate::analysis::midpoints::Midpoint;
    use crate::techniques::progressions::SolarArcResult;
    use serde_json::{Value, json};

    /// Exercise the actual solar-arc field with consumed dependency boundaries.
    #[test]
    fn float_grammar_matches_consumed_dependency_boundaries() {
        for (raw, expected) in [
            ("0.0", 0.0_f64),
            ("+1.25", 1.25),
            ("-1.25", -1.25),
            ("-1.25e+2", -125.0),
            (" 1.25 ", 1.25),
            ("1_0.25", 10.25),
            ("\u{a0}1.25\u{a0}", 1.25),
            ("\u{2003}1.25\u{2003}", 1.25),
            ("\u{2028}1.25\u{2028}", 1.25),
            (".5", 0.5),
            ("1.", 1.0),
            ("1.e2", 100.0),
            ("-0.0", -0.0),
            ("-0e+2", -0.0),
        ] {
            let model: SolarArcResult = numeric_fields(&json!({
                "natal_name":"1.0", "target_iso_utc_datetime":"owned",
                "solar_arc":raw
            }))
            .expect(raw);
            assert_eq!(model.solar_arc.to_bits(), expected.to_bits(), "{raw:?}");
            assert_eq!(model.natal_name, "1.0");
            assert_eq!(model.target_iso_utc_datetime, "owned");
        }
        for (value, expected) in [
            (json!(true), 1.0_f64),
            (json!(false), 0.0),
            (json!(1), 1.0),
            (json!(1.25), 1.25),
        ] {
            let model: SolarArcResult = numeric_fields(&json!({
                "natal_name":"owned", "target_iso_utc_datetime":"owned", "solar_arc":value
            }))
            .expect("admitted scalar");
            assert_eq!(model.solar_arc.to_bits(), expected.to_bits());
        }
        for value in [
            json!("١.٥"),
            json!("1٢.5"),
            json!(""),
            json!("not-a-number"),
            json!("1e"),
            json!("1__0"),
            json!("\u{1c}1.25\u{1c}"),
            json!("\u{0}1.25"),
            json!("1.25\0"),
            Value::Null,
            json!([]),
            json!({}),
        ] {
            assert!(
                numeric_fields::<SolarArcResult>(&json!({
                    "natal_name":"owned", "target_iso_utc_datetime":"owned", "solar_arc":value
                }))
                .is_err(),
                "{value}"
            );
        }
        // These are accepted by Pydantic. The checked native profile instead
        // refuses non-finite values explicitly before model projection.
        for raw in ["NaN", "Infinity", "1e999"] {
            let error = numeric_fields::<SolarArcResult>(&json!({
                "natal_name":"owned", "target_iso_utc_datetime":"owned", "solar_arc":raw
            }))
            .unwrap_err();
            assert_eq!(
                error.to_string(),
                "non-finite model float fields are not supported"
            );
        }
    }

    /// Nested model float fields use the same schema while other types stay raw.
    #[test]
    fn nested_numeric_fields_preserve_non_float_and_required_admission() {
        let document = json!({
            "point_a":"0.0", "point_b":"Moon", "point_a_abs_pos":"0.0",
            "point_b_abs_pos":"20.0", "midpoint_abs_pos":"10.0", "midpoint_sign":"Ari",
            "midpoint_position":"10.0", "midpoint_modulus_90":"10.0",
            "aspects_to_midpoint":[{"point_name":"1.0", "point_abs_pos":"12.0",
                "aspect":"conjunction", "aspect_degrees":0, "orb":"2.0"}]
        });
        let model: Midpoint = numeric_fields(&document).expect("actual nested model");
        assert_eq!(model.point_a, "0.0");
        assert_eq!(model.aspects_to_midpoint[0].point_name, "1.0");
        assert_eq!(model.aspects_to_midpoint[0].point_abs_pos, 12.0);
        assert_eq!(model.aspects_to_midpoint[0].orb, 2.0);
        assert_eq!(
            serde_json::from_value::<Midpoint>(document.clone()).expect("direct nested model"),
            model
        );
        let serialized = serde_json::to_value(&model).expect("existing serializer");
        assert_eq!(serialized["point_a"], json!("0.0"));
        assert_eq!(serialized["point_a_abs_pos"], json!(0.0));
        assert_eq!(serialized["aspects_to_midpoint"][0]["orb"], json!(2.0));
        for pointer in [
            "/point_a",
            "/aspects_to_midpoint/0/aspect_degrees",
            "/aspects_to_midpoint",
        ] {
            let mut invalid = document.clone();
            *invalid.pointer_mut(pointer).unwrap() = match pointer {
                "/point_a" => json!(1),
                "/aspects_to_midpoint/0/aspect_degrees" => json!("not-an-integer"),
                _ => Value::Null,
            };
            assert!(numeric_fields::<Midpoint>(&invalid).is_err(), "{pointer}");
        }
        let mut missing = document;
        missing.as_object_mut().unwrap().remove("point_a_abs_pos");
        assert!(numeric_fields::<Midpoint>(&missing).is_err());
        // A tuple visitor may finish early; the input reader must reject extras.
        assert!(numeric_fields::<(String, String)>(&json!(["a", "b", "c"])).is_err());
    }

    /// Plain integer fields preserve the checked i64 domain and exact serialization.
    #[test]
    fn integer_fields_keep_consumed_coercion_and_full_i64_capacity() {
        let document = json!({
            "point_a":"0", "point_b":"Moon", "point_a_abs_pos":0.0,
            "point_b_abs_pos":20.0, "midpoint_abs_pos":10.0, "midpoint_sign":"Ari",
            "midpoint_position":10.0, "midpoint_modulus_90":10.0,
            "aspects_to_midpoint":[{"point_name":"1", "point_abs_pos":12.0,
                "aspect":"conjunction", "aspect_degrees":0, "orb":2.0}]
        });
        for (value, expected) in [
            (json!("+1"), 1_i64),
            (json!("\u{a0}1\u{2003}"), 1),
            (json!("1_0"), 10),
            (json!("1.0"), 1),
            (json!("-0.0"), 0),
            (json!("+1.000"), 1),
            (json!(true), 1),
            (json!(false), 0),
            (json!(1.0), 1),
            (json!(-0.0), 0),
            (json!(-2_147_483_649_i64), -2_147_483_649),
            (json!(2_147_483_648_i64), 2_147_483_648),
            (json!(i64::MIN), i64::MIN),
            (json!(i64::MAX), i64::MAX),
            (json!("-9223372036854775808"), i64::MIN),
            (json!("9223372036854775807"), i64::MAX),
            (json!("9223372036854775807.0"), i64::MAX),
            (
                json!(9_223_372_036_854_774_784.0),
                9_223_372_036_854_774_784,
            ),
        ] {
            let mut supplied = document.clone();
            supplied["aspects_to_midpoint"][0]["aspect_degrees"] = value;
            let model: Midpoint = numeric_fields(&supplied).expect("accepted integer field");
            assert_eq!(model.aspects_to_midpoint[0].aspect_degrees, expected);
            assert_eq!(model.point_a, "0");
            let encoded = serde_json::to_value(&model).unwrap();
            assert_eq!(
                encoded["aspects_to_midpoint"][0]["aspect_degrees"],
                json!(expected)
            );
        }
        for value in [
            json!("1__0"),
            json!("١٢"),
            json!("1٢"),
            json!("1.5"),
            json!("1e2"),
            json!("1.0e2"),
            json!("1e-1"),
            json!(".0"),
            json!("1."),
            json!("1\0"),
            json!(1.5),
            Value::Null,
            json!([]),
            json!({}),
        ] {
            let mut supplied = document.clone();
            supplied["aspects_to_midpoint"][0]["aspect_degrees"] = value;
            assert!(numeric_fields::<Midpoint>(&supplied).is_err());
        }
        // Larger exact Source integers receive the approved checked native error.
        for value in [
            json!("-9223372036854775809"),
            json!("9223372036854775808"),
            json!(9_223_372_036_854_775_808_u64),
            json!(9_223_372_036_854_775_808.0),
        ] {
            let mut supplied = document.clone();
            supplied["aspects_to_midpoint"][0]["aspect_degrees"] = value;
            let error = numeric_fields::<Midpoint>(&supplied).unwrap_err();
            assert_eq!(
                error.to_string(),
                "model integer outside native i64 capacity"
            );
        }
    }

    /// Actual Aspect fields retain defaults, raw names and full signed integers.
    #[test]
    fn aspect_fields_share_scalar_admission_and_exact_model_storage() {
        let document = json!({
            "p1_name":"0.0", "p1_owner":"First", "p1_abs_pos":"0.0",
            "p2_name":"Moon", "p2_owner":"Second", "p2_abs_pos":"1.0",
            "aspect":"conjunction", "orbit":"0.0", "aspect_degrees":"9223372036854775807.0",
            "diff":"1.0", "p1":"-9223372036854775808", "p2":"9223372036854775807",
            "aspect_movement":"Static"
        });
        let model: crate::analysis::aspects::Aspect = numeric_fields(&document).unwrap();
        assert_eq!(model.p1_name, "0.0");
        assert_eq!(model.aspect_degrees, i64::MAX);
        assert_eq!(model.p1, i64::MIN);
        assert_eq!(model.p2, i64::MAX);
        assert_eq!(model.p1_speed, 0.0);
        assert_eq!(model.p2_speed, 0.0);
        assert_eq!(
            model.aspect_movement,
            crate::analysis::aspects::AspectMovement::Static
        );
        let encoded = serde_json::to_value(&model).unwrap();
        assert_eq!(encoded["aspect_degrees"], json!(i64::MAX));
        assert_eq!(encoded["p1"], json!(i64::MIN));
        assert_eq!(encoded["p2"], json!(i64::MAX));
    }
}
