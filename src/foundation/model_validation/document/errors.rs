//! Serde admission for stored native model documents.
//!
//! Canonical Python declarations remain Pydantic models. Native file readers use
//! the existing Rust declarations and scalar adapters, with clear native errors;
//! they do not reproduce Pydantic's diagnostics, schema labels or field walk.
//! Subject before/after rules stay with their existing consuming readers.

use super::numeric_fields;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::json::Value as RawValue;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::borrow::Cow;

/// Select the existing subject declaration without changing its public reader.
#[derive(Clone, Copy)]
pub(crate) enum SubjectModel {
    /// Composite geometry and both parent models.
    Composite,
    /// Planetary return and optional base metadata.
    Return,
}

/// Name a supported native model without Pydantic's internal schema wrappers.
pub fn model_validation_schema_title(name: &str) -> Option<String> {
    const NAMES: &[&str] = &[
        "AstrologicalSubjectModel",
        "CompositeSubjectModel",
        "PlanetReturnModel",
        "KerykeionPointModel",
        "AspectModel",
        "MidpointModel",
        "PointInHouseModel",
        "TransitMomentModel",
        "TransitsTimeRangeModel",
        "LunarPhaseModel",
        "ElementDistributionModel",
        "QualityDistributionModel",
        "SolarPhaseThresholdsModel",
        "MoonPhaseOverviewModel",
        "HoraryIndicatorsModel",
        "DominantsModel",
        "MutualReceptionsModel",
        "KerykeionSettingsModel",
        "ProfectionsModel",
        "FirdariaModel",
        "HouseComparisonModel",
        "SolarArcSubjectModel",
        "ZodiacalReleasingModel",
        "SingleChartDataModel",
        "DualChartDataModel",
    ];
    NAMES.contains(&name).then(|| name.to_owned())
}

/// Validate fields only; caller-owned before and after policies remain intact.
pub(crate) fn validate_subject_fields_ordered(
    document: &Value,
    _original: &Value,
    model: SubjectModel,
    _ordered: Option<&RawValue>,
    _original_ordered: Option<&RawValue>,
) -> Result<()> {
    match model {
        SubjectModel::Composite => {
            admit::<crate::subjects::composite::CompositeSubject>(document).map(drop)
        }
        SubjectModel::Return => {
            admit::<crate::techniques::returns::ReturnSubject>(document).map(drop)
        }
    }
}

/// Decode through the existing declaration's requested scalar types.
fn admit<T: DeserializeOwned>(document: &Value) -> Result<T> {
    numeric_fields(document)
        .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Project supported native values after checked JSON capacity admission.
/// Integers use the stored-view scalar node; no arbitrary-precision domain is
/// promised for native model admission. Defaults come only from Serde fields.
fn prepare<T: DeserializeOwned + Serialize>(document: &RawValue) -> Result<RawValue> {
    let value = document
        .value()
        .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    let model: T = admit(&value)?;
    let value = serde_json::to_value(model)
        .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    Ok(stored_value(value))
}

/// Preserve integer primitives required by the existing immutable stored views.
fn stored_value(value: Value) -> RawValue {
    match value {
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                RawValue::Integer(value.into())
            } else if let Some(value) = number.as_u64() {
                RawValue::Integer(value.into())
            } else {
                RawValue::from_value(Value::Number(number))
            }
        }
        Value::Array(values) => RawValue::Array(values.into_iter().map(stored_value).collect()),
        Value::Object(values) => RawValue::Object(
            values
                .into_iter()
                .map(|(name, value)| (name, stored_value(value)))
                .collect(),
        ),
        value => RawValue::from_value(value),
    }
}

/// Identify only canonical distribution declarations.
pub(super) fn distribution_model_kind(name: &str) -> Option<bool> {
    match name {
        "ElementDistributionModel" => Some(true),
        "QualityDistributionModel" => Some(false),
        _ => None,
    }
}

/// Identify only canonical chart declarations.
pub(super) fn chart_model_kind(name: &str) -> Option<bool> {
    match name {
        "SingleChartDataModel" => Some(true),
        "DualChartDataModel" => Some(false),
        _ => None,
    }
}

/// Borrow a supplied chart field or a declaration-owned optional/list default.
/// Complete chart admission has already checked required fields. This accessor
/// performs no coercion, callback, calculation or diagnostic-schema walk.
pub(super) fn chart_field<'a>(
    document: &'a RawValue,
    name: &str,
    single: bool,
) -> Result<Cow<'a, RawValue>> {
    if let RawValue::Object(fields) = document
        && let Some((_, value)) = fields.iter().find(|(field, _)| field == name)
    {
        return Ok(Cow::Borrowed(value));
    }
    let list = if single {
        matches!(name, "angularities" | "stelliums")
    } else {
        matches!(
            name,
            "first_subject_angularities"
                | "second_subject_angularities"
                | "first_subject_stelliums"
                | "second_subject_stelliums"
        )
    };
    if list {
        return Ok(Cow::Owned(RawValue::Array(Vec::new())));
    }
    if !single && matches!(name, "house_comparison" | "relationship_score") {
        return Ok(Cow::Owned(RawValue::Null));
    }
    Err(KerykeionError::InternalError(format!(
        "admitted chart field missing: {name}"
    )))
}

/// Reuse the canonical chart reader and its existing subject/model rules.
pub(super) fn validate_chart_raw(document: &RawValue, single: bool) -> Result<()> {
    let value = document
        .value()
        .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    let chart = crate::subjects::chart_data::chart_data_from_model_document(&value)?;
    let is_single = matches!(
        chart,
        crate::subjects::chart_data::ChartData::Single(_)
            | crate::subjects::chart_data::ChartData::CanonicalSingle(_)
    );
    if is_single != single {
        return Err(KerykeionError::InvalidConfiguration(
            "chart document does not match selected declaration".into(),
        ));
    }
    Ok(())
}

/// Validate percentages/totals through their existing typed declaration.
pub(super) fn validate_distribution_raw(document: &RawValue, elements: bool) -> Result<()> {
    if elements {
        prepare::<crate::subjects::chart_data::ElementDistribution>(document).map(drop)
    } else {
        prepare::<crate::subjects::chart_data::QualityDistribution>(document).map(drop)
    }
}

/// Normalize only presentation data; no timeline or chart is calculated.
pub(super) fn prepare_profections_raw(document: &RawValue) -> Result<RawValue> {
    prepare::<crate::techniques::profections::Profections>(document)
}
/// Normalize stored releasing fields through their existing recursive declaration.
pub(super) fn prepare_zodiacal_raw(document: &RawValue) -> Result<RawValue> {
    prepare::<crate::techniques::zodiacal_releasing::ZodiacalReleasing>(document)
}
/// Normalize stored horary fields without selecting a significator.
pub(super) fn prepare_horary_raw(document: &RawValue) -> Result<RawValue> {
    prepare::<crate::analysis::horary::HoraryIndicators>(document)
}
/// Normalize stored dominant fields without invoking a strategy.
pub(super) fn prepare_dominants_raw(document: &RawValue) -> Result<RawValue> {
    prepare::<crate::analysis::dominants::Dominants>(document)
}
/// Normalize stored Moon data through the shared datetime and duration owners.
pub(super) fn prepare_moon_overview_raw(document: &RawValue) -> Result<RawValue> {
    // Stored CLI files use JSON-mode duration admission. The shared native
    // scalar reader also accepts bool for Python construction, so validate the
    // optional JSON field through its existing JSON entry point first.
    let value = document
        .value()
        .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    if let Some(duration) = value
        .pointer("/sun/day_length")
        .filter(|value| !value.is_null())
    {
        crate::foundation::utilities::iso_duration_opt::admit_json(duration)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    }
    prepare::<crate::sky::moon_phase::MoonPhaseOverview>(document)
}
/// Normalize supplied score metadata without scoring the subjects.
pub(super) fn project_relationship_score_raw(document: &RawValue) -> Result<RawValue> {
    prepare::<crate::analysis::relationship::RelationshipScore>(document)
}
/// Normalize stored firdaria fields without building a timeline.
pub(super) fn prepare_firdaria_raw(document: &RawValue) -> Result<RawValue> {
    prepare::<crate::techniques::firdaria::Firdaria>(document)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stored_moon_duration_uses_json_scalar_admission() {
        let document = |duration| {
            RawValue::from_value(json!({
                "timestamp": 0, "datestamp": "", "moon": {},
                "sun": {"day_length": duration}
            }))
        };
        for duration in [json!(0), json!(1), json!("PT1S"), Value::Null] {
            assert!(prepare_moon_overview_raw(&document(duration)).is_ok());
        }
        for duration in [json!(true), json!(false), json!({}), json!([])] {
            assert!(matches!(
                prepare_moon_overview_raw(&document(duration)),
                Err(KerykeionError::InvalidConfiguration(_))
            ));
        }
    }

    #[test]
    fn stored_models_keep_native_report_outputs_and_defaults() {
        use crate::reports::report::{ReportGenerator, ReportModel};
        let input = json!({"current": {"age": "3", "house": 4, "sign": "Can", "lord": "Moon", "year_start": "START", "year_end": "END"}});
        let typed: crate::techniques::profections::Profections = admit(&input).unwrap();
        let stored =
            crate::techniques::profections::StoredProfectionsDocument::from_model_document(
                &RawValue::from_value(input),
            )
            .unwrap();
        let expected = ReportGenerator::new(ReportModel::Profections(&typed), true, None)
            .generate_report(None, None)
            .unwrap();
        let actual = ReportGenerator::new(ReportModel::StoredProfections(&stored), true, None)
            .generate_report(None, None)
            .unwrap();
        assert_eq!(actual, expected);
        assert!(actual.contains("Moon"));
        let input = json!({"strategy_name": "manual"});
        let typed: crate::analysis::dominants::Dominants = admit(&input).unwrap();
        let stored = crate::analysis::dominants::StoredDominantsDocument::from_model_document(
            &RawValue::from_value(input),
        )
        .unwrap();
        assert_eq!(
            ReportGenerator::new(ReportModel::StoredDominants(&stored), true, None)
                .generate_report(None, None)
                .unwrap(),
            ReportGenerator::new(ReportModel::Dominants(&typed), true, None)
                .generate_report(None, None)
                .unwrap()
        );
        let input = json!({"querent": {"house": "1"}, "quesited": {"house": 7}});
        let typed: crate::analysis::horary::HoraryIndicators = admit(&input).unwrap();
        let stored = crate::analysis::horary::StoredHoraryDocument::from_model_document(
            &RawValue::from_value(input),
        )
        .unwrap();
        assert_eq!(
            ReportGenerator::new(ReportModel::StoredHorary(&stored), true, None)
                .generate_report(None, None)
                .unwrap(),
            ReportGenerator::new(ReportModel::Horary(&typed), true, None)
                .generate_report(None, None)
                .unwrap()
        );
    }

    #[test]
    fn malformed_and_oversized_stored_fields_return_clear_native_errors() {
        let missing = prepare_profections_raw(&RawValue::from_value(json!({}))).unwrap_err();
        assert!(
            matches!(missing, KerykeionError::InvalidConfiguration(message) if message.contains("current"))
        );
        let invalid = prepare_dominants_raw(&RawValue::from_value(
            json!({"strategy_name": "manual", "planets": false}),
        ))
        .unwrap_err();
        assert!(matches!(invalid, KerykeionError::InvalidConfiguration(_)));
        let wide = RawValue::Integer("999999999999999999999999999999999999".parse().unwrap());
        assert!(prepare::<i64>(&wide).is_err());
    }

    #[test]
    fn canonical_dated_documents_require_sect() {
        let mut document: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-report/subject_enriched.input.json"
        )))
        .unwrap();
        crate::subjects::subject::dated_subject_from_model_document(&document).unwrap();
        document.as_object_mut().unwrap().remove("is_diurnal");
        assert!(crate::subjects::subject::dated_subject_from_model_document(&document).is_err());
        document["is_diurnal"] = Value::Null;
        assert!(crate::subjects::subject::dated_subject_from_model_document(&document).is_err());
    }

    #[test]
    fn stored_moon_defaults_feed_the_existing_context_kernel() {
        let input =
            RawValue::from_value(json!({"timestamp": 0, "datestamp": "Manual", "moon": {}}));
        let stored =
            crate::sky::moon_phase::StoredMoonOverviewDocument::from_model_document(&input)
                .unwrap();
        let xml = crate::subjects::context::stored_moon_overview_to_context(&stored).unwrap();
        assert!(xml.contains("Manual"));
    }
}
