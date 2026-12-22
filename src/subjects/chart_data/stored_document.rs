//! One admitted stored-chart owner shared by context, reports and SVG views.
//!
//! The existing declaration collector and scalar/subject readers own admission
//! and defaults. This owner retains the admitted operands, including seven
//! percentage integers, without a floating-point conversion.

use super::{Angularity, AnySubject, ChartType, Stellium};
use crate::{
    analysis::{
        aspects::{ActiveAspectConfig, Aspect},
        house_comparison::HouseComparison,
        relationship::{RelationshipScoreView, StoredRelationshipScoreDocument},
    },
    foundation::{
        error::{KerykeionError, Result},
        json::Value,
        model_validation::document,
    },
};
use serde::de::DeserializeOwned;
use std::sync::Arc;

/// Already admitted stored chart with canonical subjects and lossless percentages.
/// Fields remain private so every instance has passed the same complete chart
/// declaration and actual typed child readers. No typed chart or substitute
/// distribution is constructed; factory-owned public i64 models are unchanged.
#[derive(Debug)]
pub struct StoredChartDocument {
    prepared: Arc<Value>,
    single: bool,
    chart_type: ChartType,
    first_subject: AnySubject,
    second_subject: Option<AnySubject>,
    aspects: Vec<Aspect>,
    active_points: Vec<String>,
    active_aspects: Vec<ActiveAspectConfig>,
    first_angularities: Vec<Angularity>,
    second_angularities: Vec<Angularity>,
    first_stelliums: Vec<Stellium>,
    second_stelliums: Vec<Stellium>,
    house_comparison: Option<HouseComparison>,
    relationship_score: Option<StoredRelationshipScoreDocument>,
    element_totals: [f64; 4],
    quality_totals: [f64; 3],
}

/// Project one actual non-distribution operand after shared admission/defaults.
/// No value is looked up by diagnostic location or substituted for capacity.
fn project(document: &Value, field: &str, single: bool) -> Result<serde_json::Value> {
    document::chart_field(document, field, single)?
        .value()
        .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Decode with the same scalar-directed reader used by typed stored charts.
fn decode<T: DeserializeOwned>(document: &Value, field: &str, single: bool) -> Result<T> {
    document::numeric_fields(&project(document, field, single)?)
        .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))
}

/// Borrow the required distribution proven by complete admission.
fn distribution(document: &Value, elements: bool) -> &Value {
    let Value::Object(fields) = document else {
        unreachable!("admitted chart object")
    };
    let name = if elements {
        "element_distribution"
    } else {
        "quality_distribution"
    };
    &fields
        .iter()
        .find(|(field, _)| field == name)
        .expect("admitted chart distribution")
        .1
}

/// Read only declared floating totals through their actual shared field reader.
/// Source-order arrays serve the existing SVG allocation operation; supplied
/// percentages remain distinct raw integer operands and are never recalculated.
fn totals<const N: usize>(document: &Value, elements: bool) -> Result<[f64; N]> {
    let Value::Object(fields) = distribution(document, elements) else {
        unreachable!("admitted distribution object")
    };
    let mut values = [0.0; N];
    for (slot, (field, _)) in
        values
            .iter_mut()
            .zip(crate::subjects::context::model_fields::distribution_fields(
                elements,
            ))
    {
        let value = &fields
            .iter()
            .find(|(name, _)| name == field)
            .expect("admitted distribution total")
            .1;
        *slot = document::float_from_raw_model_field(value)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    }
    Ok(values)
}

impl StoredChartDocument {
    /// Admit exactly the selected canonical chart and retain all supplied rings.
    /// Shared metadata owns class, fields, defaults and ordered failures; actual
    /// subject union readers retain composite/return provenance. Percentages
    /// admitted by the existing chart model's checked integer boundary remain
    /// exact BigInt nodes. Totals use their declared floating-point reader.
    /// No ephemeris, geometry or distribution calculation runs. A supplied
    /// relationship score is canonicalized through its existing typed
    /// declaration; its score and description band are not recalculated.
    ///
    /// # Errors
    /// Returns the original model diagnostics, including integer capacity errors,
    /// or checked child projection and decoder failures.
    pub fn from_model_document(name: &str, input: &Value) -> Result<Self> {
        let prepared = Arc::new(document::chart_from_raw_model_document(name, input)?);
        let single = document::chart_model_kind(name).ok_or_else(|| {
            KerykeionError::InternalError("admitted chart declaration disappeared".into())
        })?;
        let first_subject = AnySubject::from_model_document(
            &project(
                &prepared,
                if single { "subject" } else { "first_subject" },
                single,
            )?,
            true,
        )?;
        let second_subject = if single {
            None
        } else {
            Some(AnySubject::from_model_document(
                &project(&prepared, "second_subject", false)?,
                false,
            )?)
        };
        let first_angularities = decode(
            &prepared,
            if single {
                "angularities"
            } else {
                "first_subject_angularities"
            },
            single,
        )?;
        let first_stelliums = decode(
            &prepared,
            if single {
                "stelliums"
            } else {
                "first_subject_stelliums"
            },
            single,
        )?;
        let second_angularities = if single {
            Vec::new()
        } else {
            decode(&prepared, "second_subject_angularities", false)?
        };
        let second_stelliums = if single {
            Vec::new()
        } else {
            decode(&prepared, "second_subject_stelliums", false)?
        };
        Ok(Self {
            single,
            chart_type: decode(&prepared, "chart_type", single)?,
            first_subject,
            second_subject,
            aspects: decode(&prepared, "aspects", single)?,
            active_points: decode(&prepared, "active_points", single)?,
            active_aspects: decode(&prepared, "active_aspects", single)?,
            first_angularities,
            second_angularities,
            first_stelliums,
            second_stelliums,
            house_comparison: if single {
                None
            } else {
                decode(&prepared, "house_comparison", false)?
            },
            relationship_score: if single {
                None
            } else {
                match document::chart_field(&prepared, "relationship_score", false)?.as_ref() {
                    Value::Null => None,
                    score => Some(StoredRelationshipScoreDocument::from_prepared(
                        score.clone(),
                    )),
                }
            },
            element_totals: totals(&prepared, true)?,
            quality_totals: totals(&prepared, false)?,
            prepared,
        })
    }
    /// Whether the admitted nominal declaration is SingleChartDataModel.
    pub fn is_single(&self) -> bool {
        self.single
    }
    /// Borrow the admitted chart-kind literal, without inferring it from subjects.
    pub fn chart_type(&self) -> ChartType {
        self.chart_type
    }
    /// Borrow the actual primary dated, composite or return owner.
    pub fn first_subject(&self) -> &AnySubject {
        &self.first_subject
    }
    /// Borrow the actual secondary dated/return owner; single charts have none.
    pub fn second_subject(&self) -> Option<&AnySubject> {
        self.second_subject.as_ref()
    }
    /// Borrow supplied aspect rows in their original order and degree units.
    pub fn aspects(&self) -> &[Aspect] {
        &self.aspects
    }
    /// Borrow supplied active-point names without resolving a catalog.
    pub fn active_points(&self) -> &[String] {
        &self.active_points
    }
    /// Borrow admitted aspect configuration in original declaration order.
    pub fn active_aspects(&self) -> &[ActiveAspectConfig] {
        &self.active_aspects
    }
    /// Borrow exact elemental percentages and their original floating operands.
    pub fn elements(&self) -> &Value {
        distribution(&self.prepared, true)
    }
    /// Borrow exact modality percentages and their original floating operands.
    pub fn qualities(&self) -> &Value {
        distribution(&self.prepared, false)
    }
    /// Floating elemental totals in fire/earth/air/water order for actual allocation.
    pub fn element_totals(&self) -> [f64; 4] {
        self.element_totals
    }
    /// Floating modality totals in cardinal/fixed/mutable order for allocation.
    pub fn quality_totals(&self) -> [f64; 3] {
        self.quality_totals
    }
    /// Borrow single/primary supplied angularities; absent list factories are empty.
    pub fn first_angularities(&self) -> &[Angularity] {
        &self.first_angularities
    }
    /// Borrow secondary supplied angularities; single charts have an empty slice.
    pub fn second_angularities(&self) -> &[Angularity] {
        &self.second_angularities
    }
    /// Borrow single/primary supplied stelliums without recalculating concentrations.
    pub fn first_stelliums(&self) -> &[Stellium] {
        &self.first_stelliums
    }
    /// Borrow secondary supplied stelliums; single charts have an empty slice.
    pub fn second_stelliums(&self) -> &[Stellium] {
        &self.second_stelliums
    }
    /// Borrow the supplied optional dual house comparison; single charts have none.
    pub fn house_comparison(&self) -> Option<&HouseComparison> {
        self.house_comparison.as_ref()
    }
    /// Borrow the optional affinity score canonicalized during admission.
    /// This read performs no further conversion or scoring calculation.
    /// Single charts have no score.
    pub fn relationship_score(&self) -> Option<RelationshipScoreView<'_>> {
        self.relationship_score
            .as_ref()
            .map(RelationshipScoreView::Stored)
    }
}
