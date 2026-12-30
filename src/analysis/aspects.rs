//! Longitudinal and declination aspects within one chart or between two charts.
//!
//! Sources at the pinned source: `kerykeion.aspects.factory`
//! (`AspectsFactory.single_chart_aspects` / `dual_chart_aspects` and the
//! declination variants), `kerykeion.aspects.utils`
//! (`get_aspect_from_two_points`, `get_active_points_list`,
//! `calculate_aspect_movement`), `kerykeion.aspects.orb_utils`
//! (per-point orb adjustments), `kerykeion.settings.config_constants`
//! (aspect defaults, `AXIAL_POINTS`), `kerykeion.settings.chart_defaults`
//! (aspect/point settings) and `kerykeion.utilities.core`
//! (`find_common_active_points`, `require_same_frame`).
//!
//! An *aspect* is an angular relationship between two ecliptic longitudes,
//! measured as the shortest separation on the circle (`[0, 180]`). A pair
//! forms the aspect when `|separation - aspect_degrees| <= orb`, where `orb`
//! is the aspect base orb widened by an optional per-point adjustment (the
//! classic Sun/Moon +1.5° luminary rule). The reported `orbit` is always the
//! actual distance from exactness, never the tolerance window.
//!
//! Units are decimal degrees; positions are absolute ecliptic longitudes in
//! `[0, 360)`; speeds are degrees/day (negative = retrograde). Declination
//! aspects (`parallel` / `contra-parallel`) compare equatorial declinations
//! instead and always report static movement with zero speeds.
//!
//! # Entry points
//!
//! - [`single_chart_aspects`] / [`dual_chart_aspects`]: longitudinal aspects.
//! - [`single_chart_declination_aspects`] /
//!   [`dual_chart_declination_aspects`]: parallels and contra-parallels.
//!
//! ```rust
//! use std::collections::HashMap;
//! use kerykeion_core::analysis::aspects::{get_aspect_with_scalar_orb, update_aspect_settings,
//!     CHART_ASPECT_SETTINGS, default_active_aspects};
//! let settings = update_aspect_settings(&CHART_ASPECT_SETTINGS, &default_active_aspects());
//! let hit = get_aspect_with_scalar_orb(&settings, 10.0, 190.0, 0.0);
//! assert!(hit.verdict);
//! assert_eq!(hit.name.as_deref(), Some("opposition"));
//! ```

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Shared same-chart artifact declarations and current import-time construction.
pub mod artifacts;

/// Source-compatible orb rules over live caller mapping and numeric protocols.
pub mod orb_adjustments;

/// Live aspect geometry, movement and point selection over neutral protocols.
pub mod utilities;

mod factory_settings;

mod inputs;
pub use inputs::{
    AspectFrame, AspectPointField, AspectPointInput, AspectSubjectInput,
    input_fields as aspect_input_fields,
};

mod frames;

mod traversal;

/// Captured public settings and typed aspect execution services.
pub use traversal::{
    FixedAspectSubjects, RuntimeSettings as AspectRuntimeSettings,
    declination_inputs_with_settings as declination_aspects_from_inputs,
    declination_with_settings as declination_aspects_with_settings,
    dual_inputs_with_settings as dual_chart_aspects_from_inputs,
    dual_with_settings as dual_chart_aspects_with_settings,
    select_points as select_active_aspect_points,
    single_input_with_settings as single_chart_aspects_from_input,
    single_with_settings as single_chart_aspects_with_settings,
};

/// Shared deprecated-alias warning/capture policy over current public owners.
pub mod aliases;

#[cfg(test)]
mod longitudinal_shared_tests;

#[cfg(test)]
mod declination_shared_tests;

use crate::configuration::settings::{ALL_ACTIVE_ASPECTS, ActiveAspect, DEFAULT_ACTIVE_ASPECTS};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::{Subject, SubjectRef};

/// Construct an ordinary ValueError from an aspect rule, preserving its nominal category.
fn value_error(message: String) -> KerykeionError {
    KerykeionError::value_error(message)
}

// ---------------------------------------------------------------------------
// Aspect tables
// ---------------------------------------------------------------------------

/// Longitudinal aspect setting: exact angle and base orb, both in degrees.
///
/// Mirrors one entry of `DEFAULT_CHART_ASPECTS_SETTINGS` combined with the
/// caller-selected orb override (see [`update_aspect_settings`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AspectSetting {
    /// Exact aspect angle in degrees (0, 30, 45, 60, 72, 90, 120, 135, ...).
    pub degree: i32,
    /// Source aspect name (`"conjunction"`, `"square"`, ...).
    pub name: String,
    /// Effective orb in degrees after applying the caller's override.
    pub orb: f64,
}

/// Base longitudinal chart-aspect settings at the pin.
///
/// Eleven entries (five majors + six minors) with placeholder orbs; the real
/// orb always comes from the caller's `active_aspects` via
/// [`update_aspect_settings`]. Order is the source settings order and decides
/// ties (closest qualifying aspect wins, first on ties).
pub const CHART_ASPECT_SETTINGS: [AspectSettingDef; 11] = [
    AspectSettingDef {
        degree: 0,
        name: "conjunction",
    },
    AspectSettingDef {
        degree: 30,
        name: "semi-sextile",
    },
    AspectSettingDef {
        degree: 45,
        name: "semi-square",
    },
    AspectSettingDef {
        degree: 60,
        name: "sextile",
    },
    AspectSettingDef {
        degree: 72,
        name: "quintile",
    },
    AspectSettingDef {
        degree: 90,
        name: "square",
    },
    AspectSettingDef {
        degree: 120,
        name: "trine",
    },
    AspectSettingDef {
        degree: 135,
        name: "sesquiquadrate",
    },
    AspectSettingDef {
        degree: 144,
        name: "biquintile",
    },
    AspectSettingDef {
        degree: 150,
        name: "quincunx",
    },
    AspectSettingDef {
        degree: 180,
        name: "opposition",
    },
];

/// Static aspect definition (angle + name); the orb is supplied per call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AspectSettingDef {
    /// Exact aspect angle in degrees.
    pub degree: i32,
    /// Source aspect name.
    pub name: &'static str,
}

/// The four axial cusps whose aspects take a tighter orb when requested.
pub const AXIAL_POINTS: [&str; 4] = ["Ascendant", "Medium_Coeli", "Descendant", "Imum_Coeli"];

/// Point identifier used for `p1`/`p2` in [`Aspect`].
///
/// Mirrors `DEFAULT_CELESTIAL_POINTS_SETTINGS` ids at the pin; catalog fixed
/// stars (dynamic settings from id 1000) resolve to `0` here when the name is
/// unknown, exactly like the source lookup default.
pub const CELESTIAL_POINT_IDS: [(&str, i32); 53] = [
    ("Sun", 0),
    ("Moon", 1),
    ("Mercury", 2),
    ("Venus", 3),
    ("Mars", 4),
    ("Jupiter", 5),
    ("Saturn", 6),
    ("Uranus", 7),
    ("Neptune", 8),
    ("Pluto", 9),
    ("Mean_North_Lunar_Node", 10),
    ("True_North_Lunar_Node", 11),
    ("Chiron", 12),
    ("Ascendant", 13),
    ("Medium_Coeli", 14),
    ("Descendant", 15),
    ("Imum_Coeli", 16),
    ("Mean_Lilith", 17),
    ("Mean_South_Lunar_Node", 18),
    ("True_South_Lunar_Node", 19),
    ("True_Lilith", 20),
    ("Earth", 21),
    ("Pholus", 22),
    ("Ceres", 23),
    ("Pallas", 24),
    ("Juno", 25),
    ("Vesta", 26),
    ("Eris", 27),
    ("Sedna", 28),
    ("Haumea", 29),
    ("Makemake", 30),
    ("Ixion", 31),
    ("Orcus", 32),
    ("Quaoar", 33),
    ("Pars_Fortunae", 36),
    ("Pars_Spiritus", 37),
    ("Pars_Amoris", 38),
    ("Pars_Fidei", 39),
    ("Vertex", 40),
    ("Anti_Vertex", 41),
    ("Interpolated_Lilith", 63),
    ("Mean_Priapus", 64),
    ("True_Priapus", 65),
    ("Interpolated_Perigee", 74),
    ("White_Moon", 75),
    ("Cupido", 66),
    ("Hades", 67),
    ("Zeus", 68),
    ("Kronos", 69),
    ("Apollon", 70),
    ("Admetos", 71),
    ("Vulkanus", 72),
    ("Poseidon", 73),
];

/// Numeric point id for an aspect endpoint; `0` when the name is unknown
/// (catalog fixed stars and any future dynamic point).
pub fn planet_id(name: &str) -> i32 {
    utilities::geometry::planet_id(name)
}

/// Look up the first matching captured setting, rejecting an absent public name.
/// IDs are signed metadata. The order and spelling are supplied by the caller.
pub fn lookup_aspect_point_id(settings: &[(String, i64)], name: &str) -> Result<i64> {
    settings
        .iter()
        .find(|(candidate, _)| candidate == name)
        .map(|(_, id)| *id)
        .ok_or_else(|| {
            KerykeionError::InvalidConfiguration(format!("Planet {name} not found in the settings"))
        })
}

// ---------------------------------------------------------------------------
// Aspect models
// ---------------------------------------------------------------------------

/// Whether the orb is closing, opening, or unchanging.
///
/// `Applying` = the separation is moving toward exactness; `Separating` =
/// away from it; `Static` = no resolvable relative motion (see
/// [`calculate_aspect_movement`]). Serialized with the exact source spellings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AspectMovement {
    /// Orb is decreasing.
    Applying,
    /// Orb is increasing.
    Separating,
    /// No resolvable relative motion.
    Static,
}

impl AspectMovement {
    /// Source literal (`"Applying"`, `"Separating"`, `"Static"`).
    pub fn as_str(self) -> &'static str {
        match self {
            AspectMovement::Applying => "Applying",
            AspectMovement::Separating => "Separating",
            AspectMovement::Static => "Static",
        }
    }
}

/// An angular relationship between two chart points.
///
/// Field names and shapes mirror `AspectModel`: the two endpoint names,
/// owners and absolute positions, the aspect name, the orb (deviation from
/// exactness), the exact aspect angle, the wrapped separation (`diff`), the
/// numeric point ids, both speeds and the movement verdict.
/// Ordinary numeric JSON fields reuse shared non-strict admission with checked
/// finite-float and signed-i64 capacity limits. Missing speeds retain zero;
/// required fields, text and movement literals keep their declaration rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Aspect {
    /// Name of the first point (e.g. `"Sun"`).
    pub p1_name: String,
    /// Owner/chart of the first point.
    pub p1_owner: String,
    /// Absolute longitude of the first point, degrees in `[0, 360)`.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub p1_abs_pos: f64,
    /// Name of the second point.
    pub p2_name: String,
    /// Owner/chart of the second point.
    pub p2_owner: String,
    /// Absolute longitude of the second point, degrees in `[0, 360)`.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub p2_abs_pos: f64,
    /// Aspect name (e.g. `"conjunction"`, `"parallel"`).
    pub aspect: String,
    /// Deviation from exactness in degrees (always `>= 0`).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub orbit: f64,
    /// Exact aspect angle in degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub aspect_degrees: i64,
    /// Wrapped angular separation in `[0, 180]`.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub diff: f64,
    /// Numeric id of the first point.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub p1: i64,
    /// Numeric id of the second point.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub p2: i64,
    /// Daily motion of the first point, degrees/day (source default `0.0`).
    #[serde(
        default,
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub p1_speed: f64,
    /// Daily motion of the second point, degrees/day (source default `0.0`).
    #[serde(
        default,
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub p2_speed: f64,
    /// Whether the orb is closing, opening, or static.
    pub aspect_movement: AspectMovement,
}

/// Configured aspect type with its base orb, both serialized.
///
/// Owned mirror of [`ActiveAspect`] (whose `name` is `&'static str` and
/// cannot deserialize); converts losslessly in both directions for the
/// static names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveAspectConfig {
    /// Aspect name (e.g. `"conjunction"`).
    pub name: String,
    /// Base orb in degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub orb: f64,
}

impl From<&ActiveAspect> for ActiveAspectConfig {
    fn from(value: &ActiveAspect) -> Self {
        ActiveAspectConfig {
            name: value.name.to_owned(),
            orb: value.orb,
        }
    }
}

/// Owned JSON admission of one canonical collection's ActiveAspect TypedDict.
/// The broad configuration and factory input remains ActiveAspectConfig; only
/// collection deserialization validates its name against the existing catalog.
struct CollectionActiveAspect(ActiveAspectConfig);

impl<'de> Deserialize<'de> for CollectionActiveAspect {
    /// Read one object and validate its required name before its orb, regardless
    /// of input key order. Names use the exact existing catalog without case or
    /// whitespace normalization. The original configuration reader then owns
    /// required/null scalar errors and ignores extra fields. This owned native
    /// reader reports the first failure, not Pydantic's aggregate error list;
    /// it runs no factory, callback, calculation or document-wide normalization.
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        use serde::de::Error as _;

        let fields = serde_json::Map::<String, serde_json::Value>::deserialize(deserializer)?;
        let name = fields
            .get("name")
            .ok_or_else(|| D::Error::missing_field("name"))?;
        let name = String::deserialize(name).map_err(D::Error::custom)?;
        if !is_known_aspect_name(&name) {
            return Err(D::Error::custom(format!(
                "active_aspects.name: invalid AspectName literal {name:?}"
            )));
        }
        ActiveAspectConfig::deserialize(serde_json::Value::Object(fields))
            .map(Self)
            .map_err(D::Error::custom)
    }
}

/// Admit canonical collection entries in list order and retain their existing
/// public configuration storage. Missing/null list handling remains declaration
/// owned; original entry/name/orb failures stop before the next entry is read.
pub(crate) fn deserialize_collection_active_aspects<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<ActiveAspectConfig>, D::Error> {
    let entries = Vec::<CollectionActiveAspect>::deserialize(deserializer)?;
    Ok(entries.into_iter().map(|entry| entry.0).collect())
}

/// All longitudinal aspects within a single chart.
///
/// Mirrors `SingleChartAspectsModel`: the subject, the filtered aspects, the
/// resolved point list and the actually-computed aspect list (declination
/// names and unknown names are dropped, see [`computed_active_aspects`]).
/// The default subject storage preserves the dated API; internal borrowed
/// calculations retain the actual common-field owner in this same result
/// without fabricating required dated metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SingleChartAspects<S = Subject> {
    /// The chart the aspects were calculated for.
    pub subject: S,
    /// Filtered aspects.
    pub aspects: Vec<Aspect>,
    /// Resolved point names used in the calculation.
    pub active_points: Vec<String>,
    /// Aspect types actually computed by the longitudinal engine.
    #[serde(deserialize_with = "deserialize_collection_active_aspects")]
    pub active_aspects: Vec<ActiveAspectConfig>,
}

/// All longitudinal aspects between two charts.
///
/// Mirrors `DualChartAspectsModel`. Cross-chart pairs are never artifact
/// pairs: opposite-point geometry only repeats within one chart.
/// Generic subject storage retains the canonical sibling owners without
/// manufacturing dated fields; existing dated storage remains the default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DualChartAspects<F = Subject, S = Subject> {
    /// First chart.
    pub first_subject: F,
    /// Second chart.
    pub second_subject: S,
    /// Filtered aspects from the first chart's points to the second's.
    pub aspects: Vec<Aspect>,
    /// Resolved point names used in the calculation.
    pub active_points: Vec<String>,
    /// Aspect types actually computed by the longitudinal engine.
    #[serde(deserialize_with = "deserialize_collection_active_aspects")]
    pub active_aspects: Vec<ActiveAspectConfig>,
}

// ---------------------------------------------------------------------------
// Circular difference
// ---------------------------------------------------------------------------

/// Signed shortest difference `first - second`, normalized to `[-180, 180)`.
///
/// Retains the consumed native scalar geometry's arithmetic order in a neutral
/// core primitive: `difdeg2n(359, 1) == -2`, so `abs` gives the `[0, 180]`
/// separation the orb windows compare against. Inputs and output are decimal
/// degrees; nonfinite differences propagate NaN rather than plausible positions.
///
/// The two-step shape is load-bearing, not stylistic. The backend first
/// canonicalizes a truncated remainder whose absolute value is strictly below
/// `1e-13` to positive zero, then folds into `[0, 360)` and only
/// then subtracts 360° past 180° — two roundings, not one. A single
/// truncated remainder agrees on exactly representable values but deviates
/// by a few ulps otherwise (observed: `-88.82928483127344` answers
/// `-88.82928483127341`), which reads as tens of ulps on small orbs. The
/// canonicalization is part of scalar evaluation, not a conformance tolerance;
/// both signs of tiny remainders become zero before wrapping. Exact `180.0`
/// maps to `-180.0`. No ephemeris data or vendor state is accessed.
pub fn difdeg2n(first: f64, second: f64) -> f64 {
    let mut d = (first - second) % 360.0;
    if d.is_nan() {
        return d;
    }
    if d.abs() < 1e-13 {
        d = 0.0;
    }
    if d < 0.0 {
        d += 360.0;
    }
    if d >= 180.0 {
        d -= 360.0;
    }
    // Normalize -0.0 to 0.0 so exact aspects report a clean zero orb.
    if d == 0.0 { 0.0 } else { d }
}

/// Shortest angular separation of two longitudes, in `[0, 180]`.
pub fn separation(first: f64, second: f64) -> f64 {
    difdeg2n(first, second).abs()
}

// ---------------------------------------------------------------------------
// Orb adjustments
// ---------------------------------------------------------------------------

/// How to combine the two points' orb adjustments.
///
/// - `MaxExplicit`: widest configured adjustment wins (reproduces the classic
///   "if either point is a luminary, use the luminary orb" rule). Default.
/// - `MinExplicit`: tightest configured adjustment wins.
/// - `Sum`: adjustments of both configured points are added together.
/// - `None_`: adjustments are disabled (always resolves to `0.0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OrbAdjustmentStrategy {
    /// Widest configured adjustment wins.
    #[default]
    MaxExplicit,
    /// Tightest configured adjustment wins.
    MinExplicit,
    /// Both adjustments are added.
    Sum,
    /// Adjustments disabled.
    None_,
}

impl OrbAdjustmentStrategy {
    /// Parse the source strategy literal (`"max_explicit"`, ...).
    ///
    /// Fails fast on a misspelling rather than silently returning `0.0`,
    /// which would quietly disable the orb adjustment.
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "max_explicit" => Ok(OrbAdjustmentStrategy::MaxExplicit),
            "min_explicit" => Ok(OrbAdjustmentStrategy::MinExplicit),
            "sum" => Ok(OrbAdjustmentStrategy::Sum),
            "none" => Ok(OrbAdjustmentStrategy::None_),
            other => Err(value_error(format!(
                "Unknown orb adjustment strategy: {}. Expected one of: 'max_explicit', 'min_explicit', 'sum', 'none'.",
                crate::foundation::utilities::python_repr_str(other)
            ))),
        }
    }

    /// Source literal for this strategy.
    pub fn as_str(self) -> &'static str {
        match self {
            OrbAdjustmentStrategy::MaxExplicit => "max_explicit",
            OrbAdjustmentStrategy::MinExplicit => "min_explicit",
            OrbAdjustmentStrategy::Sum => "sum",
            OrbAdjustmentStrategy::None_ => "none",
        }
    }
}

/// One point's entry in an orb-adjustment table.
///
/// Either a single additive delta applied to every aspect's base orb, or a
/// mapping of aspect name to delta with the optional `"*"` key acting as the
/// default for unlisted aspects. `number` and `{"*": number}` are equivalent.
#[derive(Debug, Clone, PartialEq)]
pub enum PointOrbAdjustment {
    /// Single delta for every aspect.
    Scalar(f64),
    /// Per-aspect deltas with optional `"*"` default.
    PerAspect(HashMap<String, f64>),
    /// Per-aspect deltas retaining caller mapping order for validation and warnings.
    OrderedPerAspect(Vec<(String, f64)>),
}

/// Wildcard key supplying the default delta for unlisted aspects.
pub const ASPECT_ORB_WILDCARD: &str = "*";

/// Validate a whole per-point orb-adjustment table once, up front.
///
/// Unknown aspect names in a mapping log a warning rather than raising —
/// consistent with how unknown `active_aspects` names are treated — since
/// the key may belong to an aspect set this configuration does not enable.
/// Non-string keys cannot occur in a typed map; non-finite values raise.
pub fn validate_point_orb_adjustments(
    table: Option<&HashMap<String, PointOrbAdjustment>>,
) -> Result<()> {
    orb_adjustments::validate(table, None, None)
}

/// Whether an aspect name belongs to the closed source catalog
/// (longitudinal aspects plus `parallel` / `contra-parallel`).
pub fn is_known_aspect_name(name: &str) -> bool {
    matches!(
        name,
        "conjunction"
            | "semi-sextile"
            | "semi-square"
            | "sextile"
            | "quintile"
            | "square"
            | "trine"
            | "sesquiquadrate"
            | "biquintile"
            | "quincunx"
            | "opposition"
            | "parallel"
            | "contra-parallel"
    )
}

/// Whether any table entry varies by aspect (is a mapping).
///
/// Callers use this once per calculation to decide between the scalar fast
/// path (one resolve per pair) and the per-aspect path (one resolve per pair
/// per aspect in play).
pub fn has_aspect_keyed_adjustments(table: Option<&HashMap<String, PointOrbAdjustment>>) -> bool {
    orb_adjustments::has_aspects(table)
}

/// Resolve one point's table entry for a specific aspect.
///
/// Returns `None` when the point is unconfigured for this aspect (missing
/// point, aspect absent from a mapping without `"*"`, or empty mapping).
/// `None` is deliberately distinct from `0.0`: with `{"Pluto": -2.0}` the
/// pair `(Pluto, Saturn)` resolves to `-2.0`, not `max(-2.0, 0.0) == 0.0`.
/// With `aspect_name = None` (no aspect context) aspect-keyed mappings fall
/// back to their `"*"` entry only.
pub fn lookup_point_adjustment(
    adjustment: Option<&PointOrbAdjustment>,
    aspect_name: Option<&str>,
) -> Option<f64> {
    orb_adjustments::lookup(adjustment, aspect_name)
}

/// Resolve the additive orb adjustment for a pair of points.
///
/// `0.0` when neither point in the pair is configured (for this aspect).
/// The `sum` strategy raises when two individually finite deltas overflow to
/// a non-finite combined value. Max/min ties keep the second value; falsey
/// positive/negative zero sum operands become positive zero before addition.
/// Typed and live callers execute the same validation and combination kernel.
pub fn resolve_pair_orb_adjustment(
    first_name: &str,
    second_name: &str,
    table: Option<&HashMap<String, PointOrbAdjustment>>,
    strategy: OrbAdjustmentStrategy,
    aspect_name: Option<&str>,
) -> Result<f64> {
    orb_adjustments::resolve_pair(first_name, second_name, table, strategy, aspect_name)
}

/// Resolve a pair's adjustment for each named aspect.
///
/// Returns a plain `{aspect_name: delta}` map — the `"*"` wildcard and the
/// combination strategy are fully collapsed here, so the result feeds
/// directly into [`get_aspect_from_two_points`] as a per-aspect `extra_orb`.
/// An empty aspect list still runs one scalar resolve (discarded) so the
/// strategy validation and wildcard-value checks keep the scalar path's
/// whole contract.
pub fn resolve_pair_orb_adjustments_for_aspects(
    first_name: &str,
    second_name: &str,
    table: Option<&HashMap<String, PointOrbAdjustment>>,
    strategy: OrbAdjustmentStrategy,
    aspect_names: &[String],
) -> Result<HashMap<String, f64>> {
    orb_adjustments::resolve_aspects(first_name, second_name, table, strategy, aspect_names)
}

/// Build the default natal luminary table (`Sun`/`Moon` +1.5°).
///
/// Mirrors `DEFAULT_NATAL_POINT_ORB_ADJUSTMENTS` from
/// `kerykeion.settings.config_constants`.
pub fn default_natal_point_orb_adjustments() -> HashMap<String, PointOrbAdjustment> {
    HashMap::from([
        ("Sun".to_owned(), PointOrbAdjustment::Scalar(1.5)),
        ("Moon".to_owned(), PointOrbAdjustment::Scalar(1.5)),
    ])
}

#[cfg(test)]
mod shared_orb_policy_tests {
    use super::*;

    #[test]
    fn typed_max_min_ties_keep_second_signed_zero_like_live_source() {
        let table = HashMap::from([
            ("A".into(), PointOrbAdjustment::Scalar(0.0)),
            ("B".into(), PointOrbAdjustment::Scalar(-0.0)),
        ]);
        for strategy in [
            OrbAdjustmentStrategy::MaxExplicit,
            OrbAdjustmentStrategy::MinExplicit,
        ] {
            assert_eq!(
                resolve_pair_orb_adjustment("A", "B", Some(&table), strategy, None)
                    .unwrap()
                    .to_bits(),
                (-0.0_f64).to_bits()
            );
        }
    }

    #[test]
    fn typed_sum_falsey_zeroes_use_positive_zero_like_live_source() {
        let table = HashMap::from([
            ("A".into(), PointOrbAdjustment::Scalar(-0.0)),
            ("B".into(), PointOrbAdjustment::Scalar(-0.0)),
        ]);
        assert_eq!(
            resolve_pair_orb_adjustment("A", "B", Some(&table), OrbAdjustmentStrategy::Sum, None)
                .unwrap()
                .to_bits(),
            0.0_f64.to_bits()
        );
    }
}

// ---------------------------------------------------------------------------
// Core longitudinal verdict
// ---------------------------------------------------------------------------

/// Outcome of testing one point pair against every active aspect setting.
#[derive(Debug, Clone, PartialEq)]
pub struct AspectHit {
    /// Whether any active aspect matched within its (adjusted) orb.
    pub verdict: bool,
    /// Name of the closest qualifying aspect, if any.
    pub name: Option<String>,
    /// Actual distance from exactness, never the tolerance window.
    pub orbit: f64,
    /// Same value as `orbit` (kept for source field parity).
    pub distance: f64,
    /// Exact angle of the matched aspect (0 when none matched).
    pub aspect_degrees: i32,
    /// Wrapped separation of the two points, in `[0, 180]`.
    pub diff: f64,
}

/// Test two longitudes against the active aspect settings.
///
/// Picks the *closest* qualifying aspect, not the first: with user-supplied
/// overlapping orbs the settings order could otherwise label a separation
/// with a wider aspect whose window merely contains it. Ties keep the first
/// (settings order); default orbs never overlap. The effective orb is
/// clamped to `>= 0.0`; the reported `orbit`/`diff` always measure the
/// actual distance from exactness — `extra_orb` only widens which aspects
/// qualify. Aspects absent from `extra_orb` get `0.0` (callers collapse any
/// `"*"` wildcard before building the map).
///
/// ```
/// use kerykeion_core::analysis::aspects::{AspectSetting, get_aspect_from_two_points};
/// use std::collections::HashMap;
/// let settings = [AspectSetting { name: "sextile".into(), degree: 60, orb: 2.0 }];
/// let hit = get_aspect_from_two_points(&settings, 0.0, 61.0, &HashMap::new());
/// assert_eq!(hit.name.as_deref(), Some("sextile"));
/// assert_eq!(hit.orbit, 1.0);
/// ```
pub fn get_aspect_from_two_points(
    settings: &[AspectSetting],
    point_one: f64,
    point_two: f64,
    extra_orb: &HashMap<String, f64>,
) -> AspectHit {
    utilities::geometry::from_points(settings, point_one, point_two, extra_orb)
}

/// Scalar-orb convenience wrapper: one delta for every aspect.
///
/// Mirrors the source `extra_orb: float = 0.0` call shape; the map path
/// above is what the engine uses after collapsing `"*"` wildcards.
pub fn get_aspect_with_scalar_orb(
    settings: &[AspectSetting],
    point_one: f64,
    point_two: f64,
    extra_orb: f64,
) -> AspectHit {
    utilities::geometry::scalar_points(settings, point_one, point_two, extra_orb)
}

/// Test captured typed settings through a documented ephemeris geometry adapter.
/// Inputs and orb deltas are decimal degrees. The callback returns the signed
/// shortest difference; its original error stops before any result is created.
pub fn get_aspect_with_geometry(
    settings: &[AspectSetting],
    first: f64,
    second: f64,
    extra: &HashMap<String, f64>,
    scalar_extra: Option<f64>,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
) -> Result<AspectHit> {
    let distance = geometry(first, second)?.abs();
    Ok(utilities::geometry::hit(distance, settings, |name| {
        scalar_extra.unwrap_or_else(|| extra.get(name).copied().unwrap_or(0.0))
    }))
}

/// Classify movement through one captured typed geometry callback.
/// Positions are decimal degrees and speeds are degrees per day. Missing speed,
/// invalid position/angle, and callback failures retain the ordinary checked error.
pub fn calculate_aspect_movement_with_geometry(
    first: f64,
    second: f64,
    aspect: f64,
    first_speed: Option<f64>,
    second_speed: Option<f64>,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
) -> Result<AspectMovement> {
    utilities::geometry::movement_with_geometry(
        first,
        second,
        aspect,
        first_speed,
        second_speed,
        geometry,
    )
}

// ---------------------------------------------------------------------------
// Aspect movement
// ---------------------------------------------------------------------------

/// Precision below which two speeds count as co-moving (degrees/day).
pub const MOVEMENT_SPEED_EPSILON: f64 = 1e-9;
/// Precision below which an orb change counts as no change (degrees).
pub const MOVEMENT_ORB_EPSILON: f64 = 1e-6;
/// Lookahead step for numerical differentiation (days, ≈ 1.44 minutes).
pub const MOVEMENT_DT_DAYS: f64 = 0.001;

/// Determine whether an aspect orb is closing, opening, or static.
///
/// Uses a lookahead: project both positions forward by a small time step,
/// recompute the orb (deviation from the exact aspect), and compare. Handles
/// retrograde motion (negative speeds), 0°/360° boundary crossings and
/// aspects above 180° (normalized, since separations never exceed 180°).
/// Returns `Static` when the relative speed is effectively zero or the orb
/// change is below [`MOVEMENT_ORB_EPSILON`].
///
/// The step is capped so the *relative* motion cannot exceed the current
/// orb: with a fixed step, fast movers (axes carry synthetic speeds of
/// ~280–360°/day) overshoot past exactness within `DT` and an applying
/// aspect reads as separating. The 1e-3° floor keeps the orb change from
/// collapsing to zero for an aspect already exact within float noise.
///
/// # Errors
///
/// Fails when either speed is missing (`None`), when a position is outside
/// `[0, 360)`, or when the aspect angle is negative — all caller mistakes.
///
/// ```
/// use kerykeion_core::analysis::aspects::{AspectMovement, calculate_aspect_movement};
/// assert_eq!(calculate_aspect_movement(0.0, 60.1, 60.0, Some(1.0), Some(0.0))?,
///            AspectMovement::Applying);
/// # Ok::<(), kerykeion_core::KerykeionError>(())
/// ```
pub fn calculate_aspect_movement(
    point_one_abs_pos: f64,
    point_two_abs_pos: f64,
    aspect_degrees: f64,
    point_one_speed: Option<f64>,
    point_two_speed: Option<f64>,
) -> Result<AspectMovement> {
    utilities::geometry::movement(
        point_one_abs_pos,
        point_two_abs_pos,
        aspect_degrees,
        point_one_speed,
        point_two_speed,
    )
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Points common to both lists, preserving the first list's order.
///
/// Port of `find_common_active_points`: pure set intersection plus order —
/// the dual chart's `active_points` read in the same order as a single
/// chart's instead of alphabetically. Duplicates collapse to one entry.
pub fn find_common_active_points(first: &[String], second: &[String]) -> Vec<String> {
    frames::common(first, second)
}

/// Reject two subjects whose astrological reference frame differs.
///
/// Aspects between two charts are only meaningful when both are cast in the
/// same frame. Mirrors `require_same_frame`: compares `zodiac_type`,
/// `perspective_type` and — only for sidereal charts — `sidereal_mode` plus
/// the custom ayanamsa epoch/offset when the mode is `USER`. The house
/// system is NOT compared: it is irrelevant to inter-chart aspects.
pub fn require_same_frame<'a>(
    first: impl Into<SubjectRef<'a>>,
    second: impl Into<SubjectRef<'a>>,
) -> Result<()> {
    frames::same_frame(first, second)
}

/// Reject incompatible captured frame values using the subject compatibility
/// rule. Geometry-only consumers need no complete or fabricated subject model.
/// Returns the same zodiac, perspective, sidereal-mode or USER-offset error.
pub fn require_same_frame_values(first: AspectFrame, second: AspectFrame) -> Result<()> {
    frames::same_frame_values(first, second)
}

/// Base settings with the caller-selected orbs applied.
///
/// Only aspects present in `active` survive, in base-settings order; the
/// first orb wins when `active` repeats a name. Unknown names (including
/// `parallel` / `contra-parallel`, which the longitudinal engine never
/// computes) are ignored with a warning — dropping them here keeps the
/// serialized `active_aspects` an honest description of the result.
pub fn update_aspect_settings(
    base: &[AspectSettingDef],
    active: &[ActiveAspectConfig],
) -> Vec<AspectSetting> {
    factory_settings::update(base, active)
}

/// Aspect types the longitudinal engine actually computes.
///
/// Declination aspects and names without a settings entry are silently
/// ignored by the calculation; dropping them here keeps the serialized
/// `active_aspects` honest.
pub fn computed_active_aspects(active: &[ActiveAspectConfig]) -> Vec<ActiveAspectConfig> {
    factory_settings::computed(active)
}

/// Filter aspects involving a chart axis to a tighter orb.
///
/// When `axis_orb_limit` is `None` every aspect is kept. Otherwise an aspect
/// touching an axis (`Ascendant`, `Medium_Coeli`, `Descendant`,
/// `Imum_Coeli`) is kept only while `|orbit| < limit`; the angles are
/// time-sensitive points, so the tighter orb applies uniformly to
/// single-chart and dual-chart aspects.
pub fn filter_relevant_aspects(
    all: Vec<Aspect>,
    axis_orb_limit: Option<f64>,
) -> Result<Vec<Aspect>> {
    factory_settings::filter(all, axis_orb_limit)
}

/// Severity of an application diagnostic emitted during typed aspect preparation.
#[derive(Debug, Clone, Copy)]
pub enum AspectDiagnosticLevel {
    /// A requested known point was absent or relevance filtering began.
    Debug,
    /// An unknown point or unsupported aspect name was ignored.
    Warning,
}
/// Typed interpolation arguments for a diagnostic, without Python values.
#[derive(Debug, Clone)]
pub enum AspectDiagnosticArguments {
    /// A fixed message with no interpolation.
    None,
    /// One point name, formatted with repr by the logging service.
    Name(String),
    /// Ordered aspect names, formatted as a list by the logging service.
    Names(Vec<String>),
}
/// A Kerykeion log record emitted at its actual typed preparation stage.
#[derive(Debug, Clone)]
pub struct AspectDiagnostic {
    /// Public logger name.
    pub logger: &'static str,
    /// Severity of this record.
    pub level: AspectDiagnosticLevel,
    /// Logging format string.
    pub message: String,
    /// Typed arguments, retained separately from the format string.
    pub arguments: AspectDiagnosticArguments,
}

/// Whether a same-chart pair is a configuration artifact, never an aspect.
///
/// Geometrically locked opposites (each derived point sits at primary +
/// 180° by construction: ASC/DSC, MC/IC, Vertex/Anti-Vertex, node axes,
/// Lilith/Priapus — a permanent 0.0-orb opposition) and mean×true lunar
/// node combinations (permanently within ~1.75°: a standing conjunction or
/// opposition when both variants are active). Cross-chart pairs stay
/// meaningful and are never skipped.
pub fn is_single_chart_artifact(first: &str, second: &str) -> bool {
    artifacts::contains(first, second)
}

// ---------------------------------------------------------------------------
// Subject point access
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Options
// ---------------------------------------------------------------------------

/// Options shared by the longitudinal aspect entry points.
#[derive(Debug, Clone, Default)]
pub struct AspectOptions {
    /// Restrict the calculation to these points (intersected with the
    /// subject's own active points; fixed stars always participate).
    pub active_points: Option<Vec<String>>,
    /// Aspect types with base orbs (defaults to [`DEFAULT_ACTIVE_ASPECTS`]).
    pub active_aspects: Option<Vec<ActiveAspectConfig>>,
    /// Tighter orb for aspects touching a chart axis (`None` = no filter).
    pub axis_orb_limit: Option<f64>,
    /// Per-point orb adjustments (`None` = no widening).
    pub point_orb_adjustments: Option<HashMap<String, PointOrbAdjustment>>,
    /// How to combine the two points' adjustments.
    pub orb_strategy: OrbAdjustmentStrategy,
    /// Skip the same-frame precondition and compare longitudes directly.
    ///
    /// The source transit factory only *warns* on a natal/ephemeris frame
    /// mismatch and still computes cross-frame aspects; every other caller
    /// keeps this at `false` (the default) and gets the strict
    /// [`require_same_frame`] error instead.
    pub allow_cross_frame: bool,
}

/// Convert the static source defaults into owned configs.
pub fn default_active_aspects() -> Vec<ActiveAspectConfig> {
    DEFAULT_ACTIVE_ASPECTS
        .iter()
        .map(ActiveAspectConfig::from)
        .collect()
}

/// Convert the full (major + minor) source aspect list into owned configs.
pub fn all_active_aspects() -> Vec<ActiveAspectConfig> {
    ALL_ACTIVE_ASPECTS
        .iter()
        .map(ActiveAspectConfig::from)
        .collect()
}

// ---------------------------------------------------------------------------
// Longitudinal aspects
// ---------------------------------------------------------------------------

/// Calculate all longitudinal aspects within a single chart.
///
/// Skips same-chart artifact pairs (geometrically locked opposites and
/// mean×true node combinations) and star–star pairs (mutually static stars
/// aspect every chart identically). Pairs of chart axes report `Static`
/// movement: there is no meaningful dynamic motion between two house
/// systems. Applies NO per-point orb widening by default — pass the natal
/// table explicitly to reproduce chart-data output.
pub fn single_chart_aspects(
    subject: &Subject,
    options: &AspectOptions,
) -> Result<SingleChartAspects> {
    traversal::single(subject, options)
}

/// Calculate all longitudinal aspects between two charts.
///
/// Both charts must share the reference frame (see [`require_same_frame`])
/// unless `options.allow_cross_frame` is set (the transit factory's
/// warn-and-compute contract).
/// `active_points` intersects each side's own list; catalog stars from
/// either subject always participate (star–star pairs skipped). With
/// `first_fixed` / `second_fixed` the corresponding speeds report `0.0`
/// (transit-style fixed natal side) before the axis–axis static branch, so
/// a fixed chart's axes do not leak synthetic ~360°/day cusp speeds.
pub fn dual_chart_aspects(
    first: &Subject,
    second: &Subject,
    options: &AspectOptions,
    first_fixed: bool,
    second_fixed: bool,
) -> Result<DualChartAspects> {
    traversal::dual(first, second, options, first_fixed, second_fixed)
}

// ---------------------------------------------------------------------------
// Declination aspects
// ---------------------------------------------------------------------------

/// Calculate declination aspects within a single chart.
///
/// Two points form a `parallel` when their declinations agree within `orb`
/// (same sign); a `contra-parallel` when they are opposite in sign but equal
/// in magnitude within `orb` (`orb = 1.0` is the source default).
/// Near-zero declinations cannot report both: the
/// same-sign branch wins. Same-chart artifact pairs and star–star pairs are
/// skipped, exactly like the longitudinal path. Points without a declination
/// are skipped; `aspect_degrees` is `0`, speeds are `0.0`, movement is
/// `Static`, and `orbit`/`diff` round to six decimals like the source.
pub fn single_chart_declination_aspects(
    subject: &Subject,
    wanted: Option<&[String]>,
    orb: f64,
) -> Result<Vec<Aspect>> {
    traversal::single_declination(subject, wanted, orb)
}

/// Calculate declination aspects between two charts.
///
/// Same `parallel` / `contra-parallel` rules as
/// [`single_chart_declination_aspects`] (`orb = 1.0` is the source default;
/// must be finite and non-negative). The `wanted` restriction is intersected
/// with each subject's own active points (the longitudinal
/// [`dual_chart_aspects`] contract); catalog stars from either subject always
/// participate and star–star pairs are skipped. Points without a declination
/// are skipped; every hit reports `aspect_degrees = 0`, zero speeds and
/// `Static` movement with `orbit`/`diff` rounded to six decimals.
pub fn dual_chart_declination_aspects(
    first: &Subject,
    second: &Subject,
    wanted: Option<&[String]>,
    orb: f64,
) -> Result<Vec<Aspect>> {
    traversal::dual_declination(first, second, wanted, orb)
}

// ---------------------------------------------------------------------------
// Deprecated aliases (source `AspectsFactory.natal_aspects` /
// `synastry_aspects`, kept for compatibility)
// ---------------------------------------------------------------------------

/// Deprecated alias of [`single_chart_aspects`].
///
/// Port of `AspectsFactory.natal_aspects` (`kerykeion/aspects/factory.py` at
/// the pin): calculates every longitudinal aspect within one chart, with the
/// same artifact-pair skips, orb policy and axis filter as
/// [`single_chart_aspects`]. The narrower source signature is preserved —
/// there are no per-point orb-adjustment or strategy parameters here; to
/// reproduce `ChartDataFactory` natal output pass the natal adjustments
/// through [`single_chart_aspects`] instead.
///
/// Deprecation is documentation-level on this side: the pin emits a runtime
/// `DeprecationWarning` pointing at `single_chart_aspects` (removal announced
/// for kerykeion 7.0.0); the Rust port keeps the alias callable with identical
/// numerical behavior but surfaces the deprecation here, not on stderr.
///
/// # Errors
///
/// Returns [`KerykeionError`] when the axis filter is not a finite positive
/// number (via the shared axis check) or an orb-adjustment table is invalid
/// (unreachable with the default `None` table, kept for parity with the
/// delegated path).
pub fn natal_aspects(
    subject: &Subject,
    active_points: Option<&[String]>,
    active_aspects: Option<Vec<ActiveAspectConfig>>,
    axis_orb_limit: Option<f64>,
) -> Result<SingleChartAspects> {
    traversal::single_alias(
        subject,
        &AspectOptions {
            active_points: active_points.map(|names| names.to_vec()),
            active_aspects,
            axis_orb_limit,
            ..AspectOptions::default()
        },
    )
}

/// Deprecated alias of [`dual_chart_aspects`].
///
/// Port of `AspectsFactory.synastry_aspects` (`kerykeion/aspects/factory.py`
/// at the pin): calculates every longitudinal aspect between two charts, with
/// the same point-intersection contract, orb policy and axis filter as
/// [`dual_chart_aspects`]. The narrower source signature is preserved — both
/// charts are treated as moving (`first_subject_is_fixed` /
/// `second_subject_is_fixed` stay `false`) and there are no per-point
/// orb-adjustment or strategy parameters.
///
/// Deprecation is documentation-level on this side, like [`natal_aspects`]:
/// the pin emits a runtime `DeprecationWarning` pointing at
/// `dual_chart_aspects` (removal announced for kerykeion 7.0.0).
///
/// # Errors
///
/// Returns [`KerykeionError`] when the two charts mix reference frames or the
/// axis filter is not a finite positive number.
pub fn synastry_aspects(
    first: &Subject,
    second: &Subject,
    active_points: Option<&[String]>,
    active_aspects: Option<Vec<ActiveAspectConfig>>,
    axis_orb_limit: Option<f64>,
) -> Result<DualChartAspects> {
    traversal::dual_alias(
        first,
        second,
        &AspectOptions {
            active_points: active_points.map(|names| names.to_vec()),
            active_aspects,
            axis_orb_limit,
            ..AspectOptions::default()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_aspect_rule_has_no_provider_failure() {
        use std::error::Error;

        let error = value_error("invalid aspect rule".to_owned());
        assert_eq!(error, KerykeionError::value_error("invalid aspect rule"));
        assert_eq!(
            error.kind(),
            crate::foundation::error::ErrorKind::InvalidValue
        );
        assert_eq!(error.to_string(), "invalid aspect rule");
        assert!(error.source().is_none());
    }

    fn settings_with_defaults() -> Vec<AspectSetting> {
        update_aspect_settings(&CHART_ASPECT_SETTINGS, &default_active_aspects())
    }

    #[test]
    fn closest_aspect_wins_on_overlap() {
        let settings = vec![
            AspectSetting {
                degree: 0,
                name: "conjunction".to_owned(),
                orb: 10.0,
            },
            AspectSetting {
                degree: 60,
                name: "sextile".to_owned(),
                orb: 10.0,
            },
        ];
        // 58° from 0 is 2° off sextile, 58° off conjunction: sextile wins.
        let hit = get_aspect_with_scalar_orb(&settings, 0.0, 58.0, 0.0);
        assert!(hit.verdict);
        assert_eq!(hit.name.as_deref(), Some("sextile"));
    }

    #[test]
    fn difdeg2n_reproduces_backend_rounding() {
        // Bit-exact against the progression backend probes:
        // the fold into [0, 360) rounds before the 180° subtraction, so
        // inexact differences answer a few ulps away from a bare remainder.
        assert_eq!(
            difdeg2n(136.57390451568827, 225.4031893469617).to_bits(),
            (-88.82928483127341f64).to_bits()
        );
        assert_eq!(difdeg2n(0.0, 180.0), -180.0);
        assert_eq!(difdeg2n(180.0, 0.0), -180.0);
        assert_eq!(difdeg2n(359.0, 1.0), -2.0);
        assert_eq!(difdeg2n(1.0, 359.0), 2.0);
        assert_eq!(difdeg2n(360.0, 0.0), 0.0);
        assert_eq!(difdeg2n(0.0, 1e-15), 0.0);
        assert_eq!(difdeg2n(1e-15, 0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(difdeg2n(10.0, 10.0), 0.0);
        assert!(difdeg2n(10.0, 10.0).is_sign_positive());
    }

    #[test]
    fn signed_geometry_canonicalizes_near_zero_before_wrapping() {
        // The consumed scalar geometry contract canonicalizes the truncated
        // remainder before wrapping; this is not an acceptance tolerance.
        assert_eq!(difdeg2n(1e-15, 0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(difdeg2n(0.0, 1e-15).to_bits(), 0.0_f64.to_bits());
        let threshold = 1e-13_f64;
        let below = f64::from_bits(threshold.to_bits() - 1);
        assert_eq!(difdeg2n(below, 0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(difdeg2n(threshold, 0.0).to_bits(), threshold.to_bits());
        assert_eq!(difdeg2n(-0.0, 0.0).to_bits(), 0.0_f64.to_bits());
        assert!(difdeg2n(f64::NAN, 0.0).is_nan());
        assert!(difdeg2n(f64::INFINITY, 0.0).is_nan());
    }

    #[test]
    fn negative_wrap_boundary() {
        let settings = settings_with_defaults();
        // 359° vs 1°: 2° separation, inside the 6° conjunction orb.
        let hit = get_aspect_with_scalar_orb(&settings, 359.0, 1.0, 0.0);
        assert!(hit.verdict);
        assert_eq!(hit.name.as_deref(), Some("conjunction"));
        assert!((hit.orbit - 2.0).abs() < 1e-9);
        assert!((hit.diff - 2.0).abs() < 1e-9);
    }

    #[test]
    fn exact_orb_boundary_included() {
        let settings = settings_with_defaults();
        let hit = get_aspect_with_scalar_orb(&settings, 0.0, 6.0, 0.0);
        assert!(hit.verdict);
        assert_eq!(hit.name.as_deref(), Some("conjunction"));
        let outside = get_aspect_with_scalar_orb(&settings, 0.0, 6.000_001, 0.0);
        assert!(!outside.verdict);
    }

    #[test]
    fn orb_adjustment_max_explicit() {
        let mut table = HashMap::new();
        table.insert("Pluto".to_owned(), PointOrbAdjustment::Scalar(-2.0));
        let delta = resolve_pair_orb_adjustment(
            "Pluto",
            "Saturn",
            Some(&table),
            OrbAdjustmentStrategy::MaxExplicit,
            None,
        )
        .unwrap();
        assert_eq!(delta, -2.0);
    }

    #[test]
    fn wildcard_and_aspect_keyed_paths() {
        let mut inner = HashMap::new();
        inner.insert("*".to_owned(), 1.5);
        inner.insert("conjunction".to_owned(), 3.0);
        let mut table = HashMap::new();
        table.insert("Sun".to_owned(), PointOrbAdjustment::PerAspect(inner));
        assert!(has_aspect_keyed_adjustments(Some(&table)));
        let conj = resolve_pair_orb_adjustment(
            "Sun",
            "Mars",
            Some(&table),
            OrbAdjustmentStrategy::MaxExplicit,
            Some("conjunction"),
        )
        .unwrap();
        assert_eq!(conj, 3.0);
        let trine = resolve_pair_orb_adjustment(
            "Sun",
            "Mars",
            Some(&table),
            OrbAdjustmentStrategy::MaxExplicit,
            Some("trine"),
        )
        .unwrap();
        assert_eq!(trine, 1.5);
        // No wildcard: unlisted aspects are unconfigured, not 0.0-diluted.
        let mut inner2 = HashMap::new();
        inner2.insert("conjunction".to_owned(), -3.0);
        let mut table2 = HashMap::new();
        table2.insert(
            "Ascendant".to_owned(),
            PointOrbAdjustment::PerAspect(inner2),
        );
        let trine2 = resolve_pair_orb_adjustment(
            "Ascendant",
            "Mars",
            Some(&table2),
            OrbAdjustmentStrategy::MaxExplicit,
            Some("trine"),
        )
        .unwrap();
        assert_eq!(trine2, 0.0);
    }

    #[test]
    fn movement_applying_separating_static() {
        // Sun (1°/day) chasing Moon from behind: applying.
        let applying = calculate_aspect_movement(10.0, 12.0, 0.0, Some(2.0), Some(1.0)).unwrap();
        assert_eq!(applying, AspectMovement::Applying);
        let separating = calculate_aspect_movement(10.0, 12.0, 0.0, Some(1.0), Some(2.0)).unwrap();
        assert_eq!(separating, AspectMovement::Separating);
        let co_moving = calculate_aspect_movement(10.0, 12.0, 0.0, Some(1.0), Some(1.0)).unwrap();
        assert_eq!(co_moving, AspectMovement::Static);
    }

    #[test]
    fn movement_rejects_missing_speeds() {
        assert!(calculate_aspect_movement(10.0, 12.0, 0.0, None, Some(1.0)).is_err());
    }

    #[test]
    fn axis_filter_keeps_only_tight() {
        let aspects = vec![
            Aspect {
                p1_name: "Sun".to_owned(),
                p1_owner: "A".to_owned(),
                p1_abs_pos: 0.0,
                p2_name: "Ascendant".to_owned(),
                p2_owner: "A".to_owned(),
                p2_abs_pos: 3.0,
                aspect: "conjunction".to_owned(),
                orbit: 3.0,
                aspect_degrees: 0,
                diff: 3.0,
                p1: 0,
                p2: 13,
                p1_speed: 1.0,
                p2_speed: 0.0,
                aspect_movement: AspectMovement::Separating,
            },
            Aspect {
                p1_name: "Sun".to_owned(),
                p1_owner: "A".to_owned(),
                p1_abs_pos: 0.0,
                p2_name: "Moon".to_owned(),
                p2_owner: "A".to_owned(),
                p2_abs_pos: 3.0,
                aspect: "conjunction".to_owned(),
                orbit: 3.0,
                aspect_degrees: 0,
                diff: 3.0,
                p1: 0,
                p2: 1,
                p1_speed: 1.0,
                p2_speed: 13.0,
                aspect_movement: AspectMovement::Separating,
            },
        ];
        let filtered = filter_relevant_aspects(aspects, Some(2.0)).unwrap();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].p2_name, "Moon");
        assert!(filter_relevant_aspects(vec![], Some(0.0)).is_err());
    }

    #[test]
    fn artifact_pairs_classified() {
        assert!(is_single_chart_artifact("Ascendant", "Descendant"));
        assert!(is_single_chart_artifact(
            "Mean_North_Lunar_Node",
            "True_North_Lunar_Node"
        ));
        assert!(!is_single_chart_artifact("Sun", "Moon"));
    }

    #[test]
    fn unknown_aspects_dropped_from_computed() {
        let active = vec![
            ActiveAspectConfig {
                name: "conjunction".to_owned(),
                orb: 6.0,
            },
            ActiveAspectConfig {
                name: "parallel".to_owned(),
                orb: 1.0,
            },
            ActiveAspectConfig {
                name: "mystery".to_owned(),
                orb: 5.0,
            },
        ];
        let computed = computed_active_aspects(&active);
        assert_eq!(computed.len(), 1);
        assert_eq!(computed[0].name, "conjunction");
    }

    #[test]
    fn skipped_point_classification_matches_pin() {
        // Retain the old classifier inputs as catalog data assertions. The shared
        // utilities::active_points service now owns every classification decision.
        let known = crate::foundation::points::AstrologicalPoint::ALL_NAMES
            .iter()
            .map(|name| name.to_lowercase())
            .collect::<Vec<_>>();
        assert_eq!(known.len(), 76);
        for name in ["Sunn", "Sun-Moon", ""] {
            assert!(!known.iter().any(|known| known == &name.to_lowercase()));
        }
        for name in [
            "Chiron",
            "Regulus",
            "Pars_Fortunae",
            "sun",
            "MEAN_NORTH_LUNAR_NODE",
        ] {
            assert!(known.iter().any(|known| known == &name.to_lowercase()));
        }
        for name in known {
            assert_eq!(name, name.to_lowercase());
        }
    }
}

/// Canonical single-chart result retaining original common-field borrows.
pub(crate) type BorrowedSingleAspects<'a> = SingleChartAspects<SubjectRef<'a>>;
/// Canonical dual-chart result retaining both original common-field owners.
pub(crate) type BorrowedDualAspects<'a> = DualChartAspects<SubjectRef<'a>, SubjectRef<'a>>;
/// Calculate the existing single-chart policy without manufacturing dated data.
/// Orbs, selection, ordering and checked errors remain owned by that policy.
pub(crate) fn single_chart_aspects_ref<'a>(
    subject: SubjectRef<'a>,
    options: &AspectOptions,
) -> Result<BorrowedSingleAspects<'a>> {
    traversal::single_ref(subject, options)
}
/// Calculate one chart's aspects over `active_points` instead of the subject's
/// own tracked list, without copying the subject.
pub(crate) fn single_chart_aspects_tracking(
    subject: SubjectRef<'_>,
    active_points: &[crate::foundation::points::AstrologicalPoint],
    options: &AspectOptions,
) -> Result<Vec<Aspect>> {
    traversal::single_tracking(subject, active_points, options)
}
/// Compare original owners with the same fixed/moving flags and error policy.
/// No metadata conversion, model dump or copied subject is performed.
pub(crate) fn dual_chart_aspects_ref<'a>(
    first: SubjectRef<'a>,
    second: SubjectRef<'a>,
    options: &AspectOptions,
    first_fixed: bool,
    second_fixed: bool,
) -> Result<BorrowedDualAspects<'a>> {
    traversal::dual_ref(first, second, options, first_fixed, second_fixed)
}

/// Run the same borrowed dual kernel with a typed, fallible diagnostic sink.
/// A sink error aborts at its original application-log stage.
pub(crate) fn dual_chart_aspects_ref_with_diagnostics<'a>(
    first: SubjectRef<'a>,
    second: SubjectRef<'a>,
    options: &AspectOptions,
    first_fixed: bool,
    second_fixed: bool,
    diagnostics: &dyn Fn(AspectDiagnostic) -> Result<()>,
) -> Result<BorrowedDualAspects<'a>> {
    traversal::dual_ref_with_diagnostics(
        first,
        second,
        options,
        first_fixed,
        second_fixed,
        diagnostics,
    )
}

/// Classify movement while retaining already-converted public diagnostic labels.
/// Labels describe the two positions and aspect angle only; all validation,
/// arithmetic and geometry are owned by the same typed movement kernel.
pub fn calculate_aspect_movement_with_geometry_labels(
    first: f64,
    second: f64,
    aspect: f64,
    first_speed: Option<f64>,
    second_speed: Option<f64>,
    labels: [&str; 3],
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
) -> Result<AspectMovement> {
    utilities::geometry::movement_with_labels(
        first,
        second,
        aspect,
        first_speed,
        second_speed,
        Some(labels),
        geometry,
    )
}
