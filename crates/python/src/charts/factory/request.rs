//! Admit one chart request and convert its configuration in public error order.

use std::collections::HashSet;

use kerykeion_core::KerykeionError;
use kerykeion_core::analysis::aspects::{ActiveAspectConfig, AspectRuntimeSettings};
use kerykeion_core::analysis::relationship::{RelationshipScoreSettings, ScoreVersion};
use kerykeion_core::subjects::chart_data::{
    self, ChartDataOptions, ChartType, DistributionMethod, WeightLookup,
};
use pyo3::prelude::*;
use pyo3::pybacked::PyBackedStr;
use pyo3::types::PyMapping;
use pythonize::depythonize;

use crate::convert::{core_error, extract_model};

/// All facade arguments except the trailing version must be present, even when null.
pub(super) const KEYS: &[&str] = &[
    "chart_type",
    "first_subject",
    "second_subject",
    "active_points",
    "active_aspects",
    "include_house_comparison",
    "include_relationship_score",
    "axis_orb_limit",
    "point_orb_adjustments",
    "point_orb_adjustment_strategy",
    "distribution_method",
    "custom_distribution_weights",
    "default_distribution_weights",
    "score_active",
    "score_settings_input",
    "score_version",
];

/// The general factory and all seven convenience methods supply the same fields.
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
pub(super) struct ChartRequest<'py> {
    /// Public chart literal; parsed before reading subject geometry.
    chart_type: PyBackedStr,
    /// Original primary model, including any composite parents.
    pub(super) first_subject: Bound<'py, PyAny>,
    /// Optional partner; Core validates its role for the selected chart.
    pub(super) second_subject: Option<Bound<'py, PyAny>>,
    /// Ordered tracking filter; omission and an empty list are distinct.
    active_points: Option<Vec<String>>,
    /// Aspect definitions for display, independent of the relationship score.
    active_aspects: Option<Bound<'py, PyAny>>,
    /// Request house overlays when supported by the selected roles.
    include_house_comparison: bool,
    /// Request relationship analysis for synastry.
    include_relationship_score: bool,
    /// Positive maximum axis orb in degrees, or no limit.
    axis_orb_limit: Option<f64>,
    /// Per-point or per-aspect adjustments, in degrees.
    point_orb_adjustments: Option<Bound<'py, PyAny>>,
    /// Rule for combining the two points' adjustments.
    point_orb_adjustment_strategy: PyBackedStr,
    /// Weighted or count-based distribution selection.
    distribution_method: PyBackedStr,
    /// Optional entries overriding distribution defaults.
    custom_distribution_weights: Option<Bound<'py, PyMapping>>,
    /// Current public table, read only for weighted distributions.
    default_distribution_weights: Bound<'py, PyMapping>,
    /// Legacy aspect declarations, not interpreted for V2.
    score_active: Bound<'py, PyAny>,
    /// Legacy scoring constants and bands, not interpreted for V2.
    score_settings_input: Bound<'py, PyAny>,
    /// Convenience routes without a score selector use the native V2 default.
    #[pyo3(default = String::from("v2"))]
    score_version: String,
}

/// Converted settings plus the original Python owners needed at projection time.
pub(super) struct Prepared<'py> {
    /// Original first subject, never reconstructed from serialized geometry.
    pub(super) first: Bound<'py, PyAny>,
    /// Original partner, if supplied.
    pub(super) second: Option<Bound<'py, PyAny>>,
    /// Calculation choices and normalized adjustment table.
    pub(super) options: ChartDataOptions,
    /// Point order retained from the adjustment mapping.
    pub(super) runtime: AspectRuntimeSettings,
    /// Prepared distribution weights, including the caller's overrides.
    pub(super) weights: WeightLookup,
    /// Legacy aspect table awaiting geometry service capture.
    score_active: Bound<'py, PyAny>,
    /// Legacy policy awaiting geometry service capture.
    score_settings_input: Bound<'py, PyAny>,
}

impl<'py> ChartRequest<'py> {
    /// Parse the chart type while preserving Python quoting in invalid-input messages.
    pub(super) fn kind(&self, py: Python<'py>) -> PyResult<ChartType> {
        let name = self.chart_type.as_str();
        ChartType::parse(name).map_err(|error| match error {
            KerykeionError::InvalidConfiguration(_) => core_error(
                py,
                KerykeionError::ApplicationError(format!(
                    "Unknown chart_type {}. Valid chart types: {}.",
                    kerykeion_core::foundation::utilities::python_repr_str(name),
                    ChartType::ALL
                        .iter()
                        .map(|kind| kind.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            ),
            error => core_error(py, error),
        })
    }

    /// Convert orbs, distribution settings and score version after subject admission.
    pub(super) fn prepare(self, py: Python<'py>) -> PyResult<Prepared<'py>> {
        let table = self
            .point_orb_adjustments
            .unwrap_or_else(|| py.None().into_bound(py));
        let (adjustments, point_order) = crate::orb_adjustments::table(&table)?;
        let runtime = AspectRuntimeSettings {
            orb_point_order: Some(point_order),
            ..AspectRuntimeSettings::default()
        };
        let distribution_method =
            DistributionMethod::from_factory_input(self.distribution_method.as_str());
        let custom_weights = self
            .custom_distribution_weights
            .as_ref()
            .map(|mapping| crate::charts::distribution_weights(mapping, true))
            .transpose()?;
        let defaults = (distribution_method == DistributionMethod::Weighted)
            .then(|| crate::charts::distribution_weights(&self.default_distribution_weights, false))
            .transpose()?;
        let weights = chart_data::prepare_projected_distribution_weights(
            distribution_method,
            custom_weights.as_ref(),
            defaults,
        );
        let options = ChartDataOptions {
            score_version: ScoreVersion::parse(&self.score_version)
                .map_err(|error| core_error(py, error))?,
            active_points: self.active_points,
            active_aspects: self
                .active_aspects
                .as_ref()
                .map(depythonize::<Vec<ActiveAspectConfig>>)
                .transpose()?,
            include_house_comparison: self.include_house_comparison,
            include_relationship_score: self.include_relationship_score,
            axis_orb_limit: self.axis_orb_limit,
            point_orb_adjustments: adjustments,
            orb_strategy: crate::orb_adjustments::strategy(
                self.point_orb_adjustment_strategy.as_str(),
            )?,
            distribution_method,
            custom_weights,
        };
        Ok(Prepared {
            first: self.first_subject,
            second: self.second_subject,
            runtime,
            weights,
            options,
            score_active: self.score_active,
            score_settings_input: self.score_settings_input,
        })
    }
}

/// Positional transport of the legacy scalar and table declarations.
type ScoreSettingsInput = (
    i64,
    f64,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    HashSet<String>,
    Vec<(String, f64)>,
);

impl Prepared<'_> {
    /// Read the V1 configuration only after capturing the geometry callback.
    pub(super) fn scoring(&self) -> PyResult<(Vec<ActiveAspectConfig>, RelationshipScoreSettings)> {
        if self.options.score_version != ScoreVersion::V1 {
            return Ok((Vec::new(), RelationshipScoreSettings::default()));
        }
        let active = extract_model(&self.score_active)?;
        let (
            destiny_sign_points,
            high_precision_orbit_threshold,
            major_points_high_precision,
            major_points_standard,
            minor_points,
            sun_ascendant_points,
            moon_ascendant_points,
            venus_mars_points,
            major_aspects,
            score_mapping,
        ) = self.score_settings_input.extract::<ScoreSettingsInput>()?;
        Ok((
            active,
            RelationshipScoreSettings {
                destiny_sign_points,
                high_precision_orbit_threshold,
                major_points_high_precision,
                major_points_standard,
                minor_points,
                sun_ascendant_points,
                moon_ascendant_points,
                venus_mars_points,
                major_aspects,
                score_mapping,
            },
        ))
    }
}
