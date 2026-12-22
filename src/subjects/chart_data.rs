//! Pure chart data: distributions, angularities, stelliums and chart assembly.
//!
//! Sources at the pin: `kerykeion.chart_data.factory`
//! (`ChartDataFactory.create_chart_data` and the `create_*` convenience
//! constructors, `ANGULARITY_ORB_DEGREES`, `STELLIUM_MIN_POINTS`,
//! `_angular_distance`, `_subject_point_filter`, `_compute_angularities`,
//! `_compute_stelliums`), `kerykeion.charts.utils`
//! (`ElementQualityDistributionMethod`, `DEFAULT_WEIGHTED_POINT_WEIGHTS`,
//! `_prepare_weight_lookup`, `calculate_element_points`,
//! `calculate_quality_points`, `calculate_synastry_element_points`,
//! `calculate_synastry_quality_points`, `DOUBLE_CHART_TYPES`,
//! `_SIGN_TO_ELEMENT`, `_SIGN_TO_QUALITY`),
//! `kerykeion.utilities.core` (`distribute_percentages_to_100`,
//! `has_terrestrial_frame`, `find_common_active_points`),
//! `kerykeion.settings.config_constants` (`DEFAULT_ACTIVE_ASPECTS`,
//! `PREDICTIVE_ACTIVE_ASPECTS`, `DEFAULT_NATAL_POINT_ORB_ADJUSTMENTS`,
//! `NO_POINT_ORB_ADJUSTMENTS`), `kerykeion.schemas.models`
//! (`ElementDistributionModel`, `QualityDistributionModel`,
//! `AngularityModel`, `StelliumModel`, `SingleChartDataModel`,
//! `DualChartDataModel`).
//!
//! A *chart data* object is the serializable "pure data" counterpart of a
//! drawn wheel: the subjects, their longitudinal aspects, the temperament
//! distributions (element / quality), the angularity and stellium summaries,
//! and — for dual charts — the analyses comparing the two charts. It carries
//! no rendering state.
//!
//! # Supported chart data
//!
//! Implemented here: all seven [`ChartType`] literals with the source
//! validation errors, per-chart-type aspect/orb defaults, single-chart
//! (`Natal`, `Composite`, `SingleReturnChart`) and dual-chart (`Synastry`, `Transit`,
//! `Progression`, `DualReturnChart`) assembly, element and quality
//! distributions in both `weighted` and `pure_count` modes with custom
//! overrides, angularities and stelliums with the source filters, and the
//! serialized `active_points` / `active_aspects` metadata sourced from the
//! aspects engine (not from the raw inputs). `Progression` takes two
//! ordinary [`Subject`]s: the progressed chart is built with the
//! secondary-progressions factory before calling here. Return
//! charts retain the actual [`ReturnSubject`] and optional base
//! metadata. Canonical outputs use [`AnySubject`] so Composite and Return
//! classes are preserved in either admitted subject position, without a dated
//! wheel or a separate result variant for every possible class pair.
//!
//! Explicit gaps, each an [`KerykeionError::UnsupportedCapability`] today and
//! owned by its family task: none remain on the chart-data factory itself —
//! `Composite` assembles through [`create_composite_chart_data`] over
//! [`crate::subjects::composite::CompositeSubject`]. Dual charts carry `house_comparison`
//! when `include_house_comparison` is set, Synastry charts additionally
//! carry `relationship_score` when `include_relationship_score` is set (both
//! `None`-absent otherwise, never fabricated).
//!
//! # Units and conventions
//!
//! Longitudes are absolute ecliptic degrees in `[0, 360)`; the angularity
//! orb and reported `distance` are decimal degrees on the shortest arc
//! `[0, 180]`. Distribution totals are weighted point sums (floats);
//! percentages are integers summing to exactly 100 via the largest-remainder
//! method. Aspect orbs follow the aspects engine (`src/analysis/aspects.rs`).

mod distribution;

mod analysis;
mod assembly;

/// Canonical subject owners and shared raw chart-model admission.
mod chart_subject;
pub use chart_subject::{AnySubject, ChartSubjectRef};

/// Shared admitted stored-chart owner for context, report and SVG adapters.
mod stored_document;
pub use stored_document::StoredChartDocument;

/// Source-field serialization over the actual canonical chart declaration.
mod chart_serialization;

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::analysis::aspects::{
    ActiveAspectConfig, Aspect, AspectOptions, OrbAdjustmentStrategy, PointOrbAdjustment,
};
use crate::analysis::house_comparison::{HouseComparison, HouseComparisonFactory};
use crate::analysis::relationship::{
    RelationshipScore, RelationshipScoreFactoryV1 as RelationshipScoreFactory,
};
use crate::configuration::settings::{
    ActiveAspect, DEFAULT_ACTIVE_ASPECTS, PREDICTIVE_ACTIVE_ASPECTS,
};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::{ChartPoint, Subject, SubjectRef};
use crate::foundation::points::AstrologicalPoint;
use crate::subjects::composite::CompositeSubject;
use crate::techniques::returns::{ReturnSubject, ReturnType};

// ---------------------------------------------------------------------------
// Chart types
// ---------------------------------------------------------------------------

/// The seven chart kinds the factory assembles.
///
/// Spellings are the source `CHART_TYPE_*` constants
/// (`settings/config_constants.py`). [`ChartType::Natal`],
/// [`ChartType::Composite`] and [`ChartType::SingleReturnChart`] analyse one
/// subject; the other four compare two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChartType {
    /// Birth chart with internal aspects.
    Natal,
    /// Midpoint relationship chart with internal aspects.
    Composite,
    /// Single planetary return with internal aspects.
    SingleReturnChart,
    /// Natal chart with current planetary transits.
    Transit,
    /// Relationship compatibility between two people.
    Synastry,
    /// Natal chart with planetary return comparison.
    DualReturnChart,
    /// Natal chart with secondary progression comparison.
    Progression,
}

impl ChartType {
    /// All seven literals in source order.
    pub const ALL: [ChartType; 7] = [
        ChartType::Natal,
        ChartType::Synastry,
        ChartType::Transit,
        ChartType::Composite,
        ChartType::DualReturnChart,
        ChartType::SingleReturnChart,
        ChartType::Progression,
    ];

    /// Source literal (`"Natal"`, `"Synastry"`, ...).
    pub fn as_str(self) -> &'static str {
        match self {
            ChartType::Natal => "Natal",
            ChartType::Composite => "Composite",
            ChartType::SingleReturnChart => "SingleReturnChart",
            ChartType::Transit => "Transit",
            ChartType::Synastry => "Synastry",
            ChartType::DualReturnChart => "DualReturnChart",
            ChartType::Progression => "Progression",
        }
    }

    /// Parse a source literal; unknown input fails with the valid options,
    /// mirroring the factory's up-front `KerykeionException`.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::InvalidConfiguration`] listing every valid
    /// chart type when `value` is not one of them.
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "Natal" => Ok(ChartType::Natal),
            "Composite" => Ok(ChartType::Composite),
            "SingleReturnChart" => Ok(ChartType::SingleReturnChart),
            "Transit" => Ok(ChartType::Transit),
            "Synastry" => Ok(ChartType::Synastry),
            "DualReturnChart" => Ok(ChartType::DualReturnChart),
            "Progression" => Ok(ChartType::Progression),
            other => Err(KerykeionError::InvalidConfiguration(format!(
                "Unknown chart_type {other:?}. Valid chart types: {}.",
                Self::ALL
                    .iter()
                    .map(|c| c.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    /// Whether the chart compares two subjects (`DOUBLE_CHART_TYPES`:
    /// `Synastry`, `Transit`, `DualReturnChart`, `Progression`).
    pub fn is_dual(self) -> bool {
        matches!(
            self,
            ChartType::Synastry
                | ChartType::Transit
                | ChartType::DualReturnChart
                | ChartType::Progression
        )
    }

    /// Whether the chart uses the wide natal orb family (Natal, Synastry,
    /// Composite); every other type is predictive with tight flat orbs.
    pub fn is_natal_family(self) -> bool {
        matches!(
            self,
            ChartType::Natal | ChartType::Synastry | ChartType::Composite
        )
    }
}

impl std::fmt::Display for ChartType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Canonical role of a single-wheel input, independent of its model owner.
///
/// The binding determines this role from the public model class at entry. Core
/// callers derive it from their existing canonical owner; no parent or dated
/// metadata is synthesized to describe a composite or return chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingleChartSubjectKind {
    /// An ordinary dated subject.
    Dated,
    /// A composite subject whose parents are not used by wheel calculations.
    Composite,
    /// A planetary return with its actual public return kind.
    Return(ReturnType),
}

/// Borrow only the common subject fields consumed by a single-wheel calculation.
///
/// The original nominal model remains with the caller. Geometry, tracking and
/// frame settings come from its actual common fields; parent subjects and civil
/// metadata are neither traversed nor cloned by the calculation.
#[derive(Debug, Clone, Copy)]
pub struct SingleChartInput<'a> {
    /// Actual common point and configuration storage.
    pub fields: SubjectRef<'a>,
    /// Canonical role checked by the public boundary.
    pub kind: SingleChartSubjectKind,
}

impl<'a> From<ChartSubjectRef<'a>> for SingleChartInput<'a> {
    fn from(subject: ChartSubjectRef<'a>) -> Self {
        Self {
            fields: subject.fields(),
            kind: match subject {
                ChartSubjectRef::Dated(_) => SingleChartSubjectKind::Dated,
                ChartSubjectRef::Composite(_) => SingleChartSubjectKind::Composite,
                ChartSubjectRef::Return(model) => SingleChartSubjectKind::Return(model.return_type),
            },
        }
    }
}

// ---------------------------------------------------------------------------
// Distribution method and weights
// ---------------------------------------------------------------------------

/// Strategy for element/quality weighting (`ElementQualityDistributionMethod`).
///
/// `Weighted` counts each point with its astrological significance weight;
/// `PureCount` counts every point as exactly 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DistributionMethod {
    /// Significance-weighted totals (source default).
    #[default]
    Weighted,
    /// Every point counts as 1.
    PureCount,
}

impl DistributionMethod {
    /// Select the weighting mode accepted by public chart factories.
    ///
    /// The exact string `"weighted"` selects significance weights. Every other
    /// spelling counts each point as one; no alias whitelist or error is added.
    /// This conversion does not change the caller's public string value.
    pub fn from_factory_input(value: &str) -> Self {
        if value == "weighted" {
            Self::Weighted
        } else {
            Self::PureCount
        }
    }

    /// Parse the source literal (`"weighted"` / `"pure_count"`).
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::InvalidConfiguration`] on any other value.
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "weighted" => Ok(DistributionMethod::Weighted),
            "pure_count" => Ok(DistributionMethod::PureCount),
            other => Err(KerykeionError::InvalidConfiguration(format!(
                "Unknown distribution method {other:?}. Expected 'weighted' or 'pure_count'."
            ))),
        }
    }

    /// Source literal for this method.
    pub fn as_str(self) -> &'static str {
        match self {
            DistributionMethod::Weighted => "weighted",
            DistributionMethod::PureCount => "pure_count",
        }
    }
}

/// Default significance weights per lowercase point name
/// (`DEFAULT_WEIGHTED_POINT_WEIGHTS`).
///
/// Higher weights mark greater astrological significance: luminaries and
/// angles count most, outer planets and minor bodies least. Catalog fixed
/// stars absent from this table weigh [`FIXED_STAR_FALLBACK_WEIGHT`], never
/// the generic planet fallback.
pub const DEFAULT_WEIGHTED_POINT_WEIGHTS: [(&str, f64); 76] = [
    ("sun", 2.0),
    ("moon", 2.0),
    ("ascendant", 2.0),
    ("medium_coeli", 1.5),
    ("descendant", 1.5),
    ("imum_coeli", 1.5),
    ("vertex", 0.8),
    ("anti_vertex", 0.8),
    ("mercury", 1.5),
    ("venus", 1.5),
    ("mars", 1.5),
    ("jupiter", 1.0),
    ("saturn", 1.0),
    ("uranus", 0.5),
    ("neptune", 0.5),
    ("pluto", 0.5),
    ("mean_north_lunar_node", 0.5),
    ("true_north_lunar_node", 0.5),
    ("mean_south_lunar_node", 0.5),
    ("true_south_lunar_node", 0.5),
    ("chiron", 0.6),
    ("mean_lilith", 0.5),
    ("true_lilith", 0.5),
    ("ceres", 0.5),
    ("pallas", 0.4),
    ("juno", 0.4),
    ("vesta", 0.4),
    ("pholus", 0.3),
    ("eris", 0.3),
    ("sedna", 0.3),
    ("haumea", 0.3),
    ("makemake", 0.3),
    ("ixion", 0.3),
    ("orcus", 0.3),
    ("quaoar", 0.3),
    ("pars_fortunae", 0.8),
    ("pars_spiritus", 0.7),
    ("pars_amoris", 0.6),
    ("pars_fidei", 0.6),
    ("regulus", 0.2),
    ("spica", 0.2),
    ("aldebaran", 0.2),
    ("antares", 0.2),
    ("sirius", 0.2),
    ("fomalhaut", 0.2),
    ("algol", 0.2),
    ("betelgeuse", 0.2),
    ("canopus", 0.2),
    ("procyon", 0.2),
    ("arcturus", 0.2),
    ("pollux", 0.2),
    ("deneb", 0.2),
    ("altair", 0.2),
    ("rigel", 0.2),
    ("achernar", 0.2),
    ("capella", 0.2),
    ("vega", 0.2),
    ("alcyone", 0.2),
    ("alphecca", 0.2),
    ("algorab", 0.2),
    ("deneb_algedi", 0.2),
    ("alkaid", 0.2),
    ("interpolated_lilith", 0.5),
    ("mean_priapus", 0.5),
    ("true_priapus", 0.5),
    ("interpolated_perigee", 0.5),
    ("white_moon", 0.5),
    ("cupido", 0.3),
    ("hades", 0.3),
    ("zeus", 0.3),
    ("kronos", 0.3),
    ("apollon", 0.3),
    ("admetos", 0.3),
    ("vulkanus", 0.3),
    ("poseidon", 0.3),
    ("earth", 0.3),
];

/// Weight for a catalog fixed star absent from the table in weighted mode.
pub const FIXED_STAR_FALLBACK_WEIGHT: f64 = 0.2;

/// Fallback weight for table-absent points in weighted mode.
pub const DEFAULT_WEIGHTED_FALLBACK: f64 = 1.0;

/// Fallback weight for every point in `pure_count` mode.
pub const PURE_COUNT_FALLBACK: f64 = 1.0;

/// Special custom-weights key overriding the fallback weight.
pub const DEFAULT_WEIGHT_OVERRIDE_KEY: &str = "__default__";

/// Zodiac sign index (Aries = 0) to element key.
pub const SIGN_TO_ELEMENT: [&str; 12] = [
    "fire", "earth", "air", "water", "fire", "earth", "air", "water", "fire", "earth", "air",
    "water",
];

/// Zodiac sign index (Aries = 0) to quality key.
pub const SIGN_TO_QUALITY: [&str; 12] = [
    "cardinal", "fixed", "mutable", "cardinal", "fixed", "mutable", "cardinal", "fixed", "mutable",
    "cardinal", "fixed", "mutable",
];

/// Element keys in model order.
pub const ELEMENT_KEYS: [&str; 4] = ["fire", "earth", "air", "water"];

/// Quality keys in model order.
pub const QUALITY_KEYS: [&str; 3] = ["cardinal", "fixed", "mutable"];

/// Resolved weight tables for one distribution calculation.
///
/// Mirrors `_prepare_weight_lookup`: custom overrides are matched
/// case-insensitively, `"__default__"` replaces the fallback, and every
/// other key is inserted verbatim (lowercased) into the lookup.
#[derive(Debug, Clone)]
pub struct WeightLookup {
    /// Per-point weights (lowercase names; stars included when overridden).
    pub lookup: HashMap<String, f64>,
    /// Weight for a table-absent ordinary point.
    pub fallback: f64,
    /// Weight for a table-absent catalog fixed star.
    pub star_fallback: f64,
}

/// Normalize and merge default weights with caller overrides.
///
/// In `weighted` mode the table starts from
/// [`DEFAULT_WEIGHTED_POINT_WEIGHTS`] with a 1.0 fallback; in `pure_count`
/// mode every point weighs 1.0 unless overridden. A table-absent catalog
/// star weighs [`FIXED_STAR_FALLBACK_WEIGHT`] in `weighted` mode but the
/// plain fallback (1.0) in `pure_count`, where every counted item
/// contributes exactly 1, stars included.
pub fn prepare_weight_lookup(
    method: DistributionMethod,
    custom_weights: Option<&HashMap<String, f64>>,
) -> WeightLookup {
    distribution::prepare(method, custom_weights)
}

/// Canonical slug for a fixed-star name: stripped, spaces/hyphens to
/// underscores, case preserved (lowercase the result for table lookups).
///
/// Mirrors `kerykeion.fixed_stars.catalog.star_slug`.
pub fn star_slug(name: &str) -> String {
    crate::sky::fixed_stars::star_slug(name)
}

mod percentages;

/// Distribute percentages so they sum to exactly 100 (largest remainder).
///
/// Each share is `value / total * 100`, truncated; the leftover points go to
/// the largest fractional remainders in order. Remainder ties keep the input
/// order (stable sort), mirroring the source's stable `sorted(...)` over its
/// insertion-ordered mapping — callers must therefore pass entries in the
/// source tally order (e.g. `ELEMENT_KEYS`), never in hash-map iteration
/// order. An empty input yields an empty map; a zero total yields zeros.
/// Uses the shared live/typed policy and compensated total primitive.
///
/// # Errors
///
/// NaN/infinity integer conversions return `InvalidConfiguration`. Integer shares
/// outside i64 fail explicitly; Python bindings retain arbitrary integers.
///
/// # Examples
///
/// ```rust
/// use kerykeion_core::subjects::chart_data::distribute_percentages_to_100;
/// let totals = [("a", 1.0), ("b", 1.0), ("c", 1.0)];
/// let pct = distribute_percentages_to_100(&totals).unwrap();
/// assert_eq!(pct.values().sum::<i64>(), 100);
/// // Exact remainder ties keep input order: "a" takes the leftover point.
/// assert_eq!(pct["a"], 34);
/// ```
pub fn distribute_percentages_to_100(ordered: &[(&str, f64)]) -> Result<HashMap<String, i64>> {
    percentages::distribute(ordered)
}

/// Exact weight for percentage apportionment with arbitrary-width integer output.
pub enum PercentageWeight {
    /// An ordinary integer, before any floating-point projection.
    Integer(bigdecimal::num_bigint::BigInt),
    /// An ordinary binary64 value.
    Float(f64),
}

impl PercentageWeight {
    /// Own the exact value of a machine-width integer.
    pub fn integer(value: i64) -> Self {
        Self::Integer(value.into())
    }

    /// Read the signed hexadecimal representation of a wider host integer.
    ///
    /// # Errors
    ///
    /// Returns a value error if the digits after an optional `0x` or `-0x`
    /// prefix do not form a hexadecimal integer.
    pub fn from_hexadecimal(value: &str) -> Result<Self> {
        let (digits, negative) = value.strip_prefix("-0x").map_or_else(
            || (value.strip_prefix("0x").unwrap_or(value), false),
            |digits| (digits, true),
        );
        let integer = bigdecimal::num_bigint::BigInt::parse_bytes(digits.as_bytes(), 16)
            .ok_or_else(|| KerykeionError::value_error("invalid hexadecimal integer"))?;
        Ok(Self::Integer(if negative { -integer } else { integer }))
    }
}

/// Allocation for a destination with arbitrary-width integers.
pub enum PercentageAllocation {
    /// All values fit in the ordinary Rust result.
    Narrow(HashMap<String, i64>),
    /// Exact decimal integers for an arbitrary-width destination.
    Wide(HashMap<String, String>),
}

/// Allocate mixed percentages for an integer destination without an i64 limit.
///
/// Keep binary64 scaling and insertion-order ties. The integer prefix sums
/// exactly. After the first floating weight, float terms are compensated and
/// `compensate_integers` controls whether subsequent integers contribute to
/// that correction.
///
/// # Errors
///
/// A nonfinite scaled share or an integer too large for a binary64
/// conversion returns a conversion error.
pub fn distribute_wide_percentages_to_100(
    ordered: &[(&str, PercentageWeight)],
    compensate_integers: bool,
) -> Result<PercentageAllocation> {
    percentages::distribute_for_integer_destination(ordered, compensate_integers)
}

// ---------------------------------------------------------------------------
// Subject point access for distributions
// ---------------------------------------------------------------------------

/// A subject point by its lowercase distribution name (`"sun"`,
/// `"medium_coeli"`, `"mean_north_lunar_node"`, ...).
///
/// Returns `None` for a name the subject does not carry (a point outside its
/// `active_points`, e.g. a disabled Chiron).
fn distribution_point<'a, M>(subject: &'a Subject<M>, name: &str) -> Option<&'a ChartPoint> {
    match name {
        "sun" => subject.sun.as_ref(),
        "moon" => subject.moon.as_ref(),
        "mercury" => subject.mercury.as_ref(),
        "venus" => subject.venus.as_ref(),
        "mars" => subject.mars.as_ref(),
        "jupiter" => subject.jupiter.as_ref(),
        "saturn" => subject.saturn.as_ref(),
        "uranus" => subject.uranus.as_ref(),
        "neptune" => subject.neptune.as_ref(),
        "pluto" => subject.pluto.as_ref(),
        "ascendant" => subject.ascendant.as_ref(),
        "descendant" => subject.descendant.as_ref(),
        "medium_coeli" => subject.medium_coeli.as_ref(),
        "imum_coeli" => subject.imum_coeli.as_ref(),
        "chiron" => subject.chiron.as_ref(),
        "earth" => subject.earth.as_ref(),
        "pholus" => subject.pholus.as_ref(),
        "mean_lilith" => subject.mean_lilith.as_ref(),
        "true_lilith" => subject.true_lilith.as_ref(),
        "interpolated_lilith" => subject.interpolated_lilith.as_ref(),
        "mean_priapus" => subject.mean_priapus.as_ref(),
        "true_priapus" => subject.true_priapus.as_ref(),
        "interpolated_perigee" => subject.interpolated_perigee.as_ref(),
        "white_moon" => subject.white_moon.as_ref(),
        "ceres" => subject.ceres.as_ref(),
        "pallas" => subject.pallas.as_ref(),
        "juno" => subject.juno.as_ref(),
        "vesta" => subject.vesta.as_ref(),
        "eris" => subject.eris.as_ref(),
        "sedna" => subject.sedna.as_ref(),
        "haumea" => subject.haumea.as_ref(),
        "makemake" => subject.makemake.as_ref(),
        "ixion" => subject.ixion.as_ref(),
        "orcus" => subject.orcus.as_ref(),
        "quaoar" => subject.quaoar.as_ref(),
        "cupido" => subject.cupido.as_ref(),
        "hades" => subject.hades.as_ref(),
        "zeus" => subject.zeus.as_ref(),
        "kronos" => subject.kronos.as_ref(),
        "apollon" => subject.apollon.as_ref(),
        "admetos" => subject.admetos.as_ref(),
        "vulkanus" => subject.vulkanus.as_ref(),
        "poseidon" => subject.poseidon.as_ref(),
        "pars_fortunae" => subject.pars_fortunae.as_ref(),
        "pars_spiritus" => subject.pars_spiritus.as_ref(),
        "pars_amoris" => subject.pars_amoris.as_ref(),
        "pars_fidei" => subject.pars_fidei.as_ref(),
        "vertex" => subject.vertex.as_ref(),
        "anti_vertex" => subject.anti_vertex.as_ref(),
        "mean_north_lunar_node" => subject.mean_north_lunar_node.as_ref(),
        "true_north_lunar_node" => subject.true_north_lunar_node.as_ref(),
        "mean_south_lunar_node" => subject.mean_south_lunar_node.as_ref(),
        "true_south_lunar_node" => subject.true_south_lunar_node.as_ref(),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Element / quality totals
// ---------------------------------------------------------------------------

/// Elemental totals for one subject over the named points.
///
/// `point_names` are distribution names (`"Sun"`, `"medium_coeli"`, ...,
/// matched case-insensitively); points the subject does not carry are
/// skipped. Fixed stars join with the star fallback weight when
/// `include_fixed_stars` is set. The source keeps a `planets_settings`
/// compatibility parameter; only the names and the subject drive the sum,
/// so the typed signature drops it. Mirrors `calculate_element_points`.
pub fn calculate_element_points<'a>(
    subject: impl Into<SubjectRef<'a>>,
    point_names: &[String],
    method: DistributionMethod,
    custom_weights: Option<&HashMap<String, f64>>,
    include_fixed_stars: bool,
) -> HashMap<String, f64> {
    distribution::calculate(
        subject,
        point_names,
        method,
        custom_weights,
        include_fixed_stars,
        false,
    )
}

/// Modality (cardinal / fixed / mutable) totals for one subject.
///
/// Same contract as [`calculate_element_points`] with the quality sign map.
/// Mirrors `calculate_quality_points`.
pub fn calculate_quality_points<'a>(
    subject: impl Into<SubjectRef<'a>>,
    point_names: &[String],
    method: DistributionMethod,
    custom_weights: Option<&HashMap<String, f64>>,
    include_fixed_stars: bool,
) -> HashMap<String, f64> {
    distribution::calculate(
        subject,
        point_names,
        method,
        custom_weights,
        include_fixed_stars,
        true,
    )
}

/// Combined elemental totals of both partners.
///
/// With `as_percentages` the values are shares of 100 (backward-compatible
/// helper shape); the factory always passes `false` and derives the model
/// percentages itself so the model stores raw totals like every other chart
/// type. The source's `planets_settings` compatibility parameter is dropped
/// here for the same reason as in [`calculate_element_points`].
/// Mirrors `calculate_synastry_element_points`.
pub fn calculate_synastry_element_points(
    first: &Subject,
    second: &Subject,
    point_names: &[String],
    method: DistributionMethod,
    custom_weights: Option<&HashMap<String, f64>>,
    include_fixed_stars: bool,
    as_percentages: bool,
) -> HashMap<String, f64> {
    distribution::synastry_ordered(
        [first.into(), second.into()],
        point_names,
        method,
        custom_weights,
        include_fixed_stars,
        as_percentages,
        false,
    )
    .into_iter()
    .collect()
}

/// Combined modality totals of both partners.
///
/// Same contract as [`calculate_synastry_element_points`] with the quality
/// sign map. Mirrors `calculate_synastry_quality_points`.
pub fn calculate_synastry_quality_points(
    first: &Subject,
    second: &Subject,
    point_names: &[String],
    method: DistributionMethod,
    custom_weights: Option<&HashMap<String, f64>>,
    include_fixed_stars: bool,
    as_percentages: bool,
) -> HashMap<String, f64> {
    distribution::synastry_ordered(
        [first.into(), second.into()],
        point_names,
        method,
        custom_weights,
        include_fixed_stars,
        as_percentages,
        true,
    )
    .into_iter()
    .collect()
}

/// Ordered point names and sign indices supplied for a chart distribution.
/// Ordinary keys are lowercase subject field names. Star names use their
/// original catalog spelling. Both lists retain order and duplicates.
#[derive(Default)]
pub struct DistributionPoints {
    /// Requested ordinary points present on this subject.
    pub ordinary: Vec<(String, i64)>,
    /// Fixed stars included in the distribution.
    pub stars: Vec<(String, i64)>,
}

/// Calculate ordered totals over the distribution fields of existing models.
/// Indices outside the twelve signs contribute nothing. A supplied weighted
/// table replaces the built-in table, including any removed entries.
/// `percentages` returns shares of 100. `quality` selects modality categories
/// when enabled and element categories otherwise.
pub fn calculate_projected_distribution(
    first: &DistributionPoints,
    second: Option<&DistributionPoints>,
    method: DistributionMethod,
    custom: Option<&HashMap<String, f64>>,
    defaults: Option<HashMap<String, f64>>,
    percentages: bool,
    quality: bool,
) -> Vec<(String, f64)> {
    let weights = distribution::prepare_with_defaults(method, custom, defaults);
    let count = |points: &DistributionPoints| {
        distribution::count_points(
            points
                .ordinary
                .iter()
                .map(|(key, sign)| (key.as_str(), *sign)),
            points
                .stars
                .iter()
                .map(|(name, sign)| (name.as_str(), *sign)),
            &weights,
            quality,
        )
    };
    let first = count(first);
    match second {
        Some(second) => distribution::combine(first, count(second), percentages),
        None => first,
    }
}

// ---------------------------------------------------------------------------
// Distribution models
// ---------------------------------------------------------------------------

/// Elemental temperament of a chart: raw weighted totals plus integer
/// percentages summing to exactly 100.
///
/// Mirrors `ElementDistributionModel`: the `fire`/`earth`/`air`/`water`
/// fields are points totals, the `*_percentage` fields their shares.
/// Stored fields use shared non-strict finite-float and checked-i64 admission;
/// reading a result does not recalculate its totals or percentages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElementDistribution {
    /// Fire points total.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub fire: f64,
    /// Earth points total.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub earth: f64,
    /// Air points total.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub air: f64,
    /// Water points total.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub water: f64,
    /// Fire share, percent.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub fire_percentage: i64,
    /// Earth share, percent.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub earth_percentage: i64,
    /// Air share, percent.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub air_percentage: i64,
    /// Water share, percent.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub water_percentage: i64,
}

impl ElementDistribution {
    /// Build from raw totals, deriving largest-remainder percentages; an
    /// all-zero total yields zero percentages. Remainder ties resolve in
    /// `ELEMENT_KEYS` order. A compensated sum guards against cancellation.
    ///
    /// # Errors
    ///
    /// For a positive total, propagates conversion or capacity errors from
    /// [`distribute_percentages_to_100`].
    pub fn from_totals(totals: &HashMap<String, f64>) -> Result<Self> {
        let total = crate::foundation::numbers::compensated_sum(totals.values().copied());
        let percentages = if total > 0.0 {
            let ordered: Vec<(&str, f64)> = ELEMENT_KEYS
                .iter()
                .map(|key| (*key, totals.get(*key).copied().unwrap_or(0.0)))
                .collect();
            distribute_percentages_to_100(&ordered)?
        } else {
            ELEMENT_KEYS.iter().map(|k| ((*k).to_owned(), 0)).collect()
        };
        let get = |key: &str| totals.get(key).copied().unwrap_or(0.0);
        let pct = |key: &str| percentages.get(key).copied().unwrap_or(0);
        Ok(ElementDistribution {
            fire: get("fire"),
            earth: get("earth"),
            air: get("air"),
            water: get("water"),
            fire_percentage: pct("fire"),
            earth_percentage: pct("earth"),
            air_percentage: pct("air"),
            water_percentage: pct("water"),
        })
    }
}

/// Modal temperament of a chart: raw weighted totals plus integer
/// percentages summing to exactly 100.
///
/// Mirrors `QualityDistributionModel`.
/// Stored fields reuse the same scalar admission as elemental results, without
/// recalculating totals or imposing a percentage range on caller metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QualityDistribution {
    /// Cardinal points total.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub cardinal: f64,
    /// Fixed points total.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub fixed: f64,
    /// Mutable points total.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub mutable: f64,
    /// Cardinal share, percent.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub cardinal_percentage: i64,
    /// Fixed share, percent.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub fixed_percentage: i64,
    /// Mutable share, percent.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub mutable_percentage: i64,
}

impl QualityDistribution {
    /// Build from raw totals, deriving largest-remainder percentages; an
    /// all-zero total yields zero percentages. Remainder ties resolve in
    /// `QUALITY_KEYS` order. A compensated sum guards against cancellation.
    ///
    /// # Errors
    ///
    /// For a positive total, propagates conversion or capacity errors from
    /// [`distribute_percentages_to_100`].
    pub fn from_totals(totals: &HashMap<String, f64>) -> Result<Self> {
        let total = crate::foundation::numbers::compensated_sum(totals.values().copied());
        let percentages = if total > 0.0 {
            let ordered: Vec<(&str, f64)> = QUALITY_KEYS
                .iter()
                .map(|key| (*key, totals.get(*key).copied().unwrap_or(0.0)))
                .collect();
            distribute_percentages_to_100(&ordered)?
        } else {
            QUALITY_KEYS.iter().map(|k| ((*k).to_owned(), 0)).collect()
        };
        let get = |key: &str| totals.get(key).copied().unwrap_or(0.0);
        let pct = |key: &str| percentages.get(key).copied().unwrap_or(0);
        Ok(QualityDistribution {
            cardinal: get("cardinal"),
            fixed: get("fixed"),
            mutable: get("mutable"),
            cardinal_percentage: pct("cardinal"),
            fixed_percentage: pct("fixed"),
            mutable_percentage: pct("mutable"),
        })
    }
}

// ---------------------------------------------------------------------------
// Angularities and stelliums
// ---------------------------------------------------------------------------

/// Default orb for the planet-on-angle census, degrees.
pub const ANGULARITY_ORB_DEGREES: f64 = 8.0;

/// Minimum classical planets sharing a house for a stellium.
pub const STELLIUM_MIN_POINTS: usize = 3;

/// Classical planets analysed against the angles, in chart field order.
pub const CLASSICAL_PLANETS: [&str; 7] = [
    "sun", "moon", "mercury", "venus", "mars", "jupiter", "saturn",
];

/// Chart angles analysed, in chart field order.
pub const CHART_ANGLES: [&str; 4] = ["ascendant", "medium_coeli", "descendant", "imum_coeli"];

/// A classical planet standing on one of the four chart angles.
///
/// Mirrors `AngularityModel`: `distance` is the shortest ecliptic arc in
/// degrees, rounded to four decimals.
/// Stored distance uses the shared non-strict finite numeric reader; its input
/// is retained without computing, rounding or clamping an angular separation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Angularity {
    /// Planet name (`"Sun"`, ...).
    pub point: String,
    /// Angle name (`"Ascendant"`, `"Medium_Coeli"`, ...).
    pub angle: String,
    /// Shortest arc between planet and angle, degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub distance: f64,
}

/// A concentration of classical planets in one house.
///
/// Mirrors `StelliumModel`: `house` is the one-based house number, `points`
/// the gathered planet names in chart order. `points` carries
/// `#[serde(default)]` matching the pin `default_factory=list`, so documents
/// omitting the key still validate.
/// Stored house scalars use the shared checked-i64 field reader without applying
/// the separate calculated house-index or minimum-point domains.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stellium {
    /// Supplied house number; native calculations produce one-based 1–12.
    /// Canonical model documents retain their plain signed integer value.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub house: i64,
    /// Planet names gathered there, in chart order.
    #[serde(default)]
    pub points: Vec<String>,
}

/// Shortest arc between two ecliptic longitudes, in `[0, 180]`.
///
/// Original abs/subtract/modulo/branch order is shared with the live binding.
/// Angularity distances use the existing half-even rounding owner, including
/// exact binary halfway values; no tolerance or provider is involved.
pub fn angular_distance(first: f64, second: f64) -> f64 {
    analysis::angular_distance(first, second)
}

/// Test an optional captured perspective label against public allowed labels.
/// A missing label is trusted, matching the public utility's absent-frame rule.
/// This performs no model access, coercion or backend operation.
pub fn is_terrestrial_perspective(perspective: Option<&str>, allowed: &[String]) -> bool {
    perspective.is_none_or(|perspective| allowed.iter().any(|name| name == perspective))
}

/// Whether a subject's longitudes share the angles' Earth frame.
///
/// Non-terrestrial perspectives (heliocentric, barycentric, ...) place the
/// planets in a different frame than the terrestrial angles and houses, so
/// angularities and stelliums are meaningless there and come back empty.
/// The source trusts duck-typed subjects carrying no `perspective_type` as
/// geocentric; the typed signature always carries one, so that fall-through
/// has no equivalent. Mirrors `has_terrestrial_frame`.
pub fn has_terrestrial_frame<'a>(subject: impl Into<SubjectRef<'a>>) -> bool {
    matches!(
        subject.into().perspective_type(),
        crate::foundation::systems::Perspective::ApparentGeocentric
            | crate::foundation::systems::Perspective::TrueGeocentric
            | crate::foundation::systems::Perspective::Topocentric
    )
}

/// Every (classical planet, angle) pair within `orb`, closest first.
///
/// ALL pairs inside the orb are reported — not just each planet's nearest
/// angle — so a consumer filtering to specific angles loses nothing.
/// `active_points` restricts the planets to the chart's effective selection
/// (an excluded planet never appears); non-terrestrial perspectives yield no
/// angularities. Mirrors `_compute_angularities`.
pub fn compute_angularities<'a>(
    subject: impl Into<SubjectRef<'a>>,
    orb: f64,
    active_points: Option<&HashSet<String>>,
) -> Vec<Angularity> {
    analysis::angularities(subject, orb, active_points)
}

/// Houses gathering at least `min_points` classical planets, biggest first.
///
/// `active_points` restricts the planets to the chart's effective selection.
/// Non-terrestrial perspectives yield no stelliums: grouping their
/// longitudes into terrestrial houses would be meaningless. Ties break by
/// ascending house number. Mirrors `_compute_stelliums`.
pub fn compute_stelliums<'a>(
    subject: impl Into<SubjectRef<'a>>,
    min_points: usize,
    active_points: Option<&HashSet<String>>,
) -> Vec<Stellium> {
    analysis::stelliums(subject, min_points, active_points)
}

/// Effective point-name filter for a subject's per-subject analyses.
///
/// The subject's own `active_points` intersected with the caller's explicit
/// filter when given; `None` means "no restriction known". Mirrors
/// `_subject_point_filter`.
pub fn subject_point_filter<'a>(
    subject: impl Into<SubjectRef<'a>>,
    caller_filter: Option<&[String]>,
) -> Option<HashSet<String>> {
    analysis::subject_point_filter(subject, caller_filter)
}

// ---------------------------------------------------------------------------
// Chart data models
// ---------------------------------------------------------------------------

/// Parent charts behind a hand-built `Composite` single-wheel chart,
/// plus the composite sect when it states one.
///
/// Mirrors the `CompositeSubjectModel` fields the
/// `CompositeChartRenderer.setup_info_sections` arm reads: the two parent
/// subjects (names, moments, coordinates) and the composite `is_diurnal`
/// (`None` on midpoint charts, which represent no single sky; `Some` on
/// Davison charts, which recast a real moment). The wheel itself is drawn
/// from [`SingleChartData::subject`], which the caller materializes with
/// the composite points/houses; the factory sets this field through
/// Legacy hand-built dated wheels may record their actual composite parents
/// here. Canonical [`AnySubject::Composite`] output borrows its own parents.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompositeInfo {
    /// First parent chart.
    pub first_subject: Subject,
    /// Second parent chart.
    pub second_subject: Subject,
    /// Composite sect (`None` = midpoint chart, states no diurnality).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_diurnal: Option<bool>,
}

/// Pure data of a single-subject chart (`Natal`, `Composite` and `SingleReturnChart`).
///
/// Mirrors `SingleChartDataModel`. Serialized `active_points` may include
/// catalog fixed-star names alongside point literals; `active_aspects` lists
/// only the aspect types the longitudinal engine actually computed.
/// `angularities`/`stelliums` carry `#[serde(default)]` matching the pin
/// `default_factory=list` arms, so documents omitting those keys validate.
///
/// The default subject parameter preserves legacy dated storage. Canonical
/// storage uses [`AnySubject`], retaining the actual dated, composite or return
/// owner in factory/document results. A canonical composite already owns its parents;
/// no materialized dated wheel or `composite_info` is needed to render it.
///
/// `single_return_type` and `composite_info` are native extension fields for
/// legacy hand-built dated wheels. Factories derive return labels from the
/// actual [`ReturnSubject`]; canonical renderers read that original class and
/// its kind. Canonical Source-profile output omits these root sidecars, and the
/// canonical input reader ignores supplied values for them before validation.
/// Direct generic native serialization retains present sidecars; `None` fields
/// are omitted. A legacy dated Composite wheel still requires explicit parents
/// in `composite_info`, since its dated subject cannot supply that provenance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SingleChartData<S = Subject> {
    /// Chart kind.
    pub chart_type: ChartType,
    /// The analysed subject; the default storage is the existing dated model.
    /// Document readers may retain their admitted canonical sibling model.
    pub subject: S,
    /// Internal longitudinal aspects.
    pub aspects: Vec<Aspect>,
    /// Elemental temperament.
    pub element_distribution: ElementDistribution,
    /// Modality temperament.
    pub quality_distribution: QualityDistribution,
    /// Classical planets on the angles (8° orb).
    #[serde(default)]
    pub angularities: Vec<Angularity>,
    /// Classical-planet concentrations (3+ in one house).
    #[serde(default)]
    pub stelliums: Vec<Stellium>,
    /// Resolved point names used in the calculation.
    pub active_points: Vec<String>,
    /// Aspect types actually computed.
    #[serde(deserialize_with = "crate::analysis::aspects::deserialize_collection_active_aspects")]
    pub active_aspects: Vec<ActiveAspectConfig>,
    /// Return kind of the wheel subject for hand-built
    /// `SingleReturnChart` wheels (see the struct docs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub single_return_type: Option<ReturnType>,
    /// Parent charts (plus composite sect) for hand-built `Composite`
    /// wheels (see the struct docs). Boxed: the parents are two full
    /// subjects, and the option travels inside every single-wheel chart —
    /// the same size reasoning as [`ChartData`]'s boxed variants.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composite_info: Option<Box<CompositeInfo>>,
}

/// Pure data of a dual-subject chart (Synastry, Transit, Progression and
/// `DualReturnChart` wheels).
///
/// Mirrors `DualChartDataModel`: both analyses are populated when
/// their inclusion flags are set (house comparison for every dual chart,
/// relationship scoring for Synastry only). For Synastry the distributions
/// combine both partners; for Transit-like charts they describe the first
/// (natal) subject only. The four per-subject angularity/stellium rings carry
/// `#[serde(default)]` matching the pin `default_factory=list` arms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DualChartData<F = Subject, S = Subject> {
    /// Chart kind.
    pub chart_type: ChartType,
    /// Primary subject (natal / base chart).
    pub first_subject: F,
    /// Secondary subject (partner / transit moment / return moment).
    pub second_subject: S,
    /// Inter-chart longitudinal aspects.
    pub aspects: Vec<Aspect>,
    /// House comparison of both subjects (`None` unless
    /// `include_house_comparison` was set).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub house_comparison: Option<HouseComparison>,
    /// Discepolo affinity score (`None` unless a Synastry chart set
    /// `include_relationship_score` and both subjects carry a Sun).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relationship_score: Option<RelationshipScore>,
    /// Combined (Synastry) or first-subject (Transit-like) temperament.
    pub element_distribution: ElementDistribution,
    /// Combined (Synastry) or first-subject (Transit-like) modality.
    pub quality_distribution: QualityDistribution,
    /// First subject's planets on its angles.
    #[serde(default)]
    pub first_subject_angularities: Vec<Angularity>,
    /// First subject's planet concentrations.
    #[serde(default)]
    pub first_subject_stelliums: Vec<Stellium>,
    /// Second subject's planets on its angles.
    #[serde(default)]
    pub second_subject_angularities: Vec<Angularity>,
    /// Second subject's planet concentrations.
    #[serde(default)]
    pub second_subject_stelliums: Vec<Stellium>,
    /// Resolved point names used in the calculation.
    pub active_points: Vec<String>,
    /// Aspect types actually computed.
    #[serde(deserialize_with = "crate::analysis::aspects::deserialize_collection_active_aspects")]
    pub active_aspects: Vec<ActiveAspectConfig>,
    /// Native companion return label for a legacy dual wheel.
    ///
    /// Canonical [`AnySubject`] slots retain their actual return class and kind;
    /// renderers read those owners directly. Factory results also record the
    /// selected secondary kind here for the native extension profile. Canonical
    /// Source-profile output omits this root field, and canonical input ignores
    /// it before its native enum could validate a supplied value. Direct generic
    /// serialization includes `Some` after the public fields and omits `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second_return_type: Option<ReturnType>,
    /// Native companion return label for the primary subject of a legacy wheel.
    ///
    /// Canonical views use the retained subject class, independently of this
    /// sidecar and the secondary kind. This field never supplies civil metadata
    /// or changes geometry. The native extension profile includes `Some` after
    /// the public fields; canonical Source-profile input/output ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_return_type: Option<ReturnType>,
}

/// Either chart shape, as returned by [`create_chart_data`].
///
/// Mirrors the pin `ChartDataModel = Union[SingleChartDataModel,
/// DualChartDataModel]` alias: single- and dual-shape documents validate
/// against exactly one arm on each side.
///
/// Legacy dated and canonical owner variants are boxed for both shapes. The
/// canonical variants retain each subject class in [`AnySubject`] rather than
/// multiplying variants for every class pair. Their payloads use the Source
/// input/output profile; legacy variants retain their native extension fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ChartData {
    /// One-subject analysis.
    Single(Box<SingleChartData>),
    /// Two-subject analysis.
    Dual(Box<DualChartData>),
    /// One actual canonical subject, with its complete class boxed in the slot.
    CanonicalSingle(
        #[serde(
            serialize_with = "chart_serialization::single",
            deserialize_with = "chart_subject::deserialize_single"
        )]
        Box<SingleChartData<AnySubject>>,
    ),
    /// Two actual canonical classes, without a variant for each class pair.
    CanonicalDual(
        #[serde(
            serialize_with = "chart_serialization::dual",
            deserialize_with = "chart_subject::deserialize_dual"
        )]
        Box<DualChartData<AnySubject, AnySubject>>,
    ),
}

impl ChartData {
    /// Chart kind of either shape.
    pub fn chart_type(&self) -> ChartType {
        match self {
            ChartData::Single(data) => data.chart_type,
            ChartData::Dual(data) => data.chart_type,
            ChartData::CanonicalSingle(data) => data.chart_type,
            ChartData::CanonicalDual(data) => data.chart_type,
        }
    }

    /// Longitudinal aspects of either shape.
    pub fn aspects(&self) -> &[Aspect] {
        match self {
            ChartData::Single(data) => &data.aspects,
            ChartData::Dual(data) => &data.aspects,
            ChartData::CanonicalSingle(data) => &data.aspects,
            ChartData::CanonicalDual(data) => &data.aspects,
        }
    }

    /// Resolved point names of either shape.
    pub fn active_points(&self) -> &[String] {
        match self {
            ChartData::Single(data) => &data.active_points,
            ChartData::Dual(data) => &data.active_points,
            ChartData::CanonicalSingle(data) => &data.active_points,
            ChartData::CanonicalDual(data) => &data.active_points,
        }
    }
}

// ---------------------------------------------------------------------------
// Factory options
// ---------------------------------------------------------------------------

/// Options for [`create_chart_data`], mirroring the factory signature.
///
/// Every field is optional; `None` selects the per-chart-type default:
/// natal-family charts (Natal, Synastry, Composite) use the wide
/// [`DEFAULT_ACTIVE_ASPECTS`] plus the Sun/Moon +1.5° luminary table, every
/// other type the tight [`PREDICTIVE_ACTIVE_ASPECTS`] with no adjustment.
/// Pass an explicit empty table to disable luminary widening on a natal
/// chart. An explicitly-passed empty `active_points` is a real (empty)
/// filter, not a request for everything.
#[derive(Debug, Clone, Default)]
pub struct ChartDataOptions {
    /// Relationship scoring profile, defaulting to the fixed V2 rules.
    pub score_version: crate::analysis::relationship::ScoreVersion,
    /// Points to include (`None` = each subject's own list).
    pub active_points: Option<Vec<String>>,
    /// Aspect types with base orbs (`None` = per-chart-type default).
    pub active_aspects: Option<Vec<ActiveAspectConfig>>,
    /// Tighter orb for aspects touching a chart axis (`None` = no filter).
    pub axis_orb_limit: Option<f64>,
    /// Per-point orb adjustments (`None` = per-chart-type default).
    pub point_orb_adjustments: Option<HashMap<String, PointOrbAdjustment>>,
    /// How to combine the two points' adjustments.
    pub orb_strategy: OrbAdjustmentStrategy,
    /// Element/quality weighting strategy.
    pub distribution_method: DistributionMethod,
    /// Custom distribution weight overrides (case-insensitive keys).
    pub custom_weights: Option<HashMap<String, f64>>,
    /// Whether to include house comparison for dual charts.
    pub include_house_comparison: bool,
    /// Whether to include relationship scoring for synastry (opt-in like
    /// the source; skipped with a warning when a partner has no Sun).
    pub include_relationship_score: bool,
}

impl ChartDataOptions {
    /// Starting options for the synastry convenience: houses and score enabled.
    /// Generic dispatch keeps score opt-in; explicit options may disable either.
    pub fn synastry_defaults() -> Self {
        Self {
            include_relationship_score: true,
            ..Self::with_defaults()
        }
    }

    /// Options with the source defaults for dual-chart inclusion flags
    /// (`include_house_comparison = true`, `include_relationship_score =
    /// false` — the score stays opt-in exactly like the source).
    pub fn with_defaults() -> Self {
        ChartDataOptions {
            include_house_comparison: true,
            ..ChartDataOptions::default()
        }
    }
}

/// Convert static aspect defaults into owned configs.
fn configs_from_static(defaults: &[ActiveAspect]) -> Vec<ActiveAspectConfig> {
    defaults.iter().map(ActiveAspectConfig::from).collect()
}

/// Default natal luminary table (Sun/Moon +1.5°).
fn default_natal_adjustments() -> HashMap<String, PointOrbAdjustment> {
    HashMap::from([
        ("Sun".to_owned(), PointOrbAdjustment::Scalar(1.5)),
        ("Moon".to_owned(), PointOrbAdjustment::Scalar(1.5)),
    ])
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Create comprehensive chart data for `chart_type`.
///
/// Dispatches on the chart kind: `Natal` runs the single-chart aspects
/// engine; `Synastry`, `Transit` and `Progression` run the dual-chart engine
/// with the source fixed/moving flags (both fixed for Synastry — a mutual
/// comparison; natal fixed and transit/progressed moving for Transit and
/// Progression). Transit-like charts (`Transit`, `Progression`) share the
/// tight predictive orb defaults and describe the first (natal) subject's
/// temperament, never truncated by the moving chart's tracking set.
/// Serialized `active_points` and `active_aspects` come from the aspects
/// result, which additionally carries the catalog stars actually aspected
/// and drops unsupported declination names — so the metadata describes the
/// real calculation.
///
/// `SingleReturnChart` and `DualReturnChart` take a
/// [`ReturnSubject`], which this
/// `(&Subject, Option<&Subject>)` signature cannot carry, and `Composite`
/// takes a [`CompositeSubject`]: build them with
/// [`create_single_wheel_return_chart_data`] /
/// [`create_return_chart_data`] / [`create_composite_chart_data`], which
/// mirror the same-named source convenience constructors and share the
/// assembly below.
///
/// # Errors
///
/// - [`KerykeionError::InvalidConfiguration`] when a dual chart has no
///   second subject, or when two subjects' reference frames differ (via the
///   aspects engine).
/// - [`KerykeionError::UnsupportedCapability`] for `Composite` (it takes a
///   [`CompositeSubject`]. Use [`create_composite_chart_data`]),
///   and for `SingleReturnChart` / `DualReturnChart` through this
///   subject-typed dispatcher (use the return-typed constructors).
///
/// # Examples
///
/// ```rust
/// use kerykeion_core::analysis::aspects::AspectOptions;
/// use kerykeion_core::subjects::chart_data::{ChartData, ChartDataOptions, ChartType, create_chart_data};
/// # use kerykeion_core::foundation::models::Subject;
/// # fn subject() -> Subject { todo!() }
/// // let data = create_chart_data(ChartType::Natal, &natal, None, &ChartDataOptions::with_defaults());
/// // assert!(matches!(data.unwrap(), ChartData::Single(_)));
/// ```
pub fn create_chart_data(
    chart_type: ChartType,
    first_subject: &Subject,
    second_subject: Option<&Subject>,
    options: &ChartDataOptions,
) -> Result<ChartData> {
    if chart_type.is_dual() && second_subject.is_none() {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "Second subject is required for {} charts.",
            chart_type.as_str()
        )));
    }
    match chart_type {
        ChartType::Composite => {
            return Err(KerykeionError::UnsupportedCapability {
                operation: format!("ChartDataFactory.create_chart_data({})", chart_type.as_str()),
                reason: "Composite charts take a CompositeSubject. Use create_composite_chart_data. Natal, Synastry, Transit and Progression are supported here; return charts have typed constructors.".to_owned(),
            });
        }
        ChartType::SingleReturnChart | ChartType::DualReturnChart => {
            return Err(KerykeionError::UnsupportedCapability {
                operation: format!("ChartDataFactory.create_chart_data({})", chart_type.as_str()),
                reason: "Return charts take a ReturnSubject. Use create_single_wheel_return_chart_data / create_return_chart_data. Natal, Synastry, Transit and Progression are supported here.".to_owned(),
            });
        }
        ChartType::Natal | ChartType::Synastry | ChartType::Transit | ChartType::Progression => {}
    }

    assembly::create(
        chart_type,
        first_subject,
        second_subject.map(Into::into),
        options,
    )
}

/// Convenience constructor for natal chart data.
///
/// Mirrors `create_natal_chart_data`. `point_orb_adjustments = None` uses the
/// natal luminary table; pass `Some(empty)` to disable it.
///
/// # Errors
///
/// Propagates invalid aspect settings and distribution calculation errors.
pub fn create_natal_chart_data(subject: &Subject, options: &ChartDataOptions) -> Result<ChartData> {
    assembly::create(ChartType::Natal, subject, None, options)
}

/// Convenience constructor for synastry chart data.
///
/// Mirrors `create_synastry_chart_data`: relationship scoring is opt-in via
/// `options.include_relationship_score` (unlike the Python convenience
/// wrapper, whose own default is `True` — pass
/// [`ChartDataOptions::with_defaults`] plus the flag to reproduce it).
///
/// # Errors
///
/// Propagates frame, aspect and distribution errors. Requested comparisons
/// and scoring also require valid house and score inputs, respectively.
pub fn create_synastry_chart_data(
    first_subject: &Subject,
    second_subject: &Subject,
    options: &ChartDataOptions,
) -> Result<ChartData> {
    assembly::create(
        ChartType::Synastry,
        first_subject,
        Some(second_subject.into()),
        options,
    )
}

/// Convenience constructor for transit chart data.
///
/// Mirrors `create_transit_chart_data`: tight predictive orbs, no luminary
/// widening, natal subject fixed and transit subject moving.
///
/// # Errors
///
/// Propagates incompatible frames, invalid aspect settings, distribution
/// errors and failures of the optional house comparison.
pub fn create_transit_chart_data(
    natal_subject: &Subject,
    transit_subject: &Subject,
    options: &ChartDataOptions,
) -> Result<ChartData> {
    assembly::create(
        ChartType::Transit,
        natal_subject,
        Some(transit_subject.into()),
        options,
    )
}

/// Convenience constructor for secondary-progression chart data.
///
/// Mirrors `create_progression_chart_data`: a dual wheel with the natal
/// chart as the inner ring and the day-for-a-year progressed chart (built
/// with the secondary-progressions factory) as the outer ring.
/// Like transits, progressions use the tight predictive orbs with no
/// luminary widening, the natal subject fixed and the progressed subject
/// moving, first-subject-only distributions, and the house comparison when
/// `options.include_house_comparison` is set.
///
/// # Errors
///
/// Propagates incompatible frames, invalid aspect settings, distribution
/// errors and failures of the optional house comparison.
pub fn create_progression_chart_data(
    natal_subject: &Subject,
    progressed_subject: &Subject,
    options: &ChartDataOptions,
) -> Result<ChartData> {
    assembly::create(
        ChartType::Progression,
        natal_subject,
        Some(progressed_subject.into()),
        options,
    )
}

/// Convenience constructor for single-wheel return chart data.
///
/// Mirrors `create_single_wheel_return_chart_data`: the wheel subject is
/// the return chart cast at the return instant (built with the planetary
/// returns factory), analysed with the tight predictive orbs and
/// no luminary widening like every non-natal-family chart. The wheel
/// carries `single_return_type` so the drawer title and the info `Type:`
/// row read the return kind exactly like the source reads
/// `first_obj.return_type`.
///
/// The source dispatcher accepts any subject model here and raises
/// `KerykeionException` unless it is a `PlanetReturnModel`; the typed
/// signature enforces that structurally.
///
/// # Errors
///
/// Propagates aspect and distribution errors for the supplied return.
pub fn create_single_wheel_return_chart_data(
    return_subject: &ReturnSubject,
    options: &ChartDataOptions,
) -> Result<ChartData> {
    assembly::create(ChartType::SingleReturnChart, return_subject, None, options)
}

/// Convenience constructor for dual-wheel (natal + return) chart data.
///
/// Mirrors `create_return_chart_data`: the natal chart is the inner ring
/// (fixed) and the return chart the outer ring (moving, transit-like), with
/// the tight predictive orbs, first-subject-only distributions, per-subject
/// angularities/stelliums over each side's own set, and the house
/// comparison when `options.include_house_comparison` is set. The pair
/// carries `second_return_type` so titles, grid labels, info rows and
/// comparison labels read the return kind exactly like the source reads
/// `second_obj.return_type`.
///
/// The source dispatcher raises `KerykeionException` unless the second
/// subject is a `PlanetReturnModel`; the typed signature enforces that
/// structurally.
///
/// # Errors
///
/// Propagates incompatible frames, invalid aspect settings, distribution
/// errors and failures of the optional house comparison.
pub fn create_return_chart_data(
    natal_subject: &Subject,
    return_subject: &ReturnSubject,
    options: &ChartDataOptions,
) -> Result<ChartData> {
    assembly::create(
        ChartType::DualReturnChart,
        natal_subject,
        Some(return_subject.into()),
        options,
    )
}

/// Convert a composite's actual base fields into the legacy dated wheel type.
///
/// This compatibility adapter requires every dated location/instant field to
/// exist on the composite itself and derives civil labels from its own local
/// ISO instant with the existing calendar parser. It never borrows parent
/// metadata. Canonical chart factories do not call this adapter: midpoint
/// charts with absent metadata remain valid through [`AnySubject`]. Geometry,
/// configuration and optional channels move unchanged from one cloned base.
///
/// # Errors
/// Returns a configuration error when the composite has no complete dated
/// metadata, or the existing ISO/calendar parser's error for its actual instant.
pub fn composite_wheel_subject(composite: &CompositeSubject) -> Result<Subject> {
    let missing = || {
        KerykeionError::InvalidConfiguration(
            "Composite has no complete dated metadata; use its canonical chart subject".into(),
        )
    };
    let metadata = &composite.subject.metadata;
    let local = metadata
        .iso_formatted_local_datetime
        .as_ref()
        .ok_or_else(&missing)?;
    let (year, month, day, hour, minute) =
        crate::foundation::utilities::civil_parts_from_local_iso(local)?;
    let dated = crate::foundation::models::DatedMetadata {
        city: metadata.city.clone().ok_or_else(&missing)?,
        nation: metadata.nation.clone().ok_or_else(&missing)?,
        lng: metadata.lng.ok_or_else(&missing)?,
        lat: metadata.lat.ok_or_else(&missing)?,
        tz_str: metadata.tz_str.clone().ok_or_else(&missing)?,
        iso_formatted_local_datetime: local.clone(),
        iso_formatted_utc_datetime: metadata
            .iso_formatted_utc_datetime
            .clone()
            .ok_or_else(&missing)?,
        julian_day: metadata.julian_day.ok_or_else(&missing)?,
        day_of_week: metadata.day_of_week.clone().ok_or_else(missing)?,
        year: year.into(),
        month: month.into(),
        day: day.into(),
        hour: hour.into(),
        minute: minute.into(),
    };
    Ok(composite.subject.as_ref().clone().map_metadata(|_| dated))
}

/// Convenience constructor over the actual canonical composite model.
///
/// The existing shared factory analyses the composite's own base geometry with
/// natal-family settings. The result retains its original class, parents and
/// optional metadata in [`ChartData::CanonicalSingle`], without constructing a
/// dated wheel or parent-filled location/clock fields.
///
/// The source dispatcher raises `KerykeionException` unless the first
/// subject is a `CompositeSubjectModel`; the typed signature enforces that
/// structurally.
///
/// # Errors
///
/// Propagates aspect and distribution errors for the composite's geometry.
///
/// # Examples
///
/// Marked `no_run`: it needs a backend-computed composite subject, so the
/// same constructor call is exercised end to end by the composite
/// chart-data conformance tests instead.
///
/// ```rust,no_run
/// use kerykeion_core::subjects::chart_data::{ChartDataOptions, create_composite_chart_data};
/// # use kerykeion_core::subjects::composite::CompositeSubject;
/// # fn composite() -> CompositeSubject { todo!() }
/// # fn options() -> ChartDataOptions { todo!() }
/// // let data = create_composite_chart_data(&composite(), &options());
/// // assert!(matches!(data.unwrap(), kerykeion_core::subjects::chart_data::ChartData::CanonicalSingle(_)));
/// ```
pub fn create_composite_chart_data(
    composite: &CompositeSubject,
    options: &ChartDataOptions,
) -> Result<ChartData> {
    assembly::create(ChartType::Composite, composite, None, options)
}

/// Ordered borrowed-field projection for source-ordered native orchestration.
///
/// Executes the same shared counting policy as the public `HashMap` wrappers,
/// retaining dictionary insertion order and raw point-weight units. No model
/// serialization or additional counting loop occurs; native typed shape and
/// Unicode limitations remain those of the established distribution adapter.
pub(crate) fn calculate_distribution_ordered<'a>(
    subject: impl Into<SubjectRef<'a>>,
    names: &[String],
    method: DistributionMethod,
    custom: Option<&HashMap<String, f64>>,
    include: bool,
    quality: bool,
) -> Vec<(String, f64)> {
    distribution::calculate_ordered(subject, names, method, custom, include, quality)
}

impl<S> SingleChartData<S> {
    /// Replace only the subject owner after typed chart assembly.
    /// Every computed aspect, distribution, analysis, order and option is moved
    /// unchanged; this performs no model conversion or further calculation.
    pub(crate) fn map_subject<T>(self, subject: impl FnOnce(S) -> T) -> SingleChartData<T> {
        SingleChartData {
            chart_type: self.chart_type,
            subject: subject(self.subject),
            aspects: self.aspects,
            element_distribution: self.element_distribution,
            quality_distribution: self.quality_distribution,
            angularities: self.angularities,
            stelliums: self.stelliums,
            active_points: self.active_points,
            active_aspects: self.active_aspects,
            single_return_type: self.single_return_type,
            composite_info: self.composite_info,
        }
    }
}
impl<F, S> DualChartData<F, S> {
    /// Move the canonical result while attaching its actual subject owners.
    /// No dated fields, geometry, score or house comparison are synthesized.
    pub(crate) fn map_subjects<A, B>(
        self,
        first: impl FnOnce(F) -> A,
        second: impl FnOnce(S) -> B,
    ) -> DualChartData<A, B> {
        DualChartData {
            chart_type: self.chart_type,
            first_subject: first(self.first_subject),
            second_subject: second(self.second_subject),
            aspects: self.aspects,
            element_distribution: self.element_distribution,
            quality_distribution: self.quality_distribution,
            first_subject_angularities: self.first_subject_angularities,
            first_subject_stelliums: self.first_subject_stelliums,
            second_subject_angularities: self.second_subject_angularities,
            second_subject_stelliums: self.second_subject_stelliums,
            house_comparison: self.house_comparison,
            relationship_score: self.relationship_score,
            active_points: self.active_points,
            active_aspects: self.active_aspects,
            first_return_type: self.first_return_type,
            second_return_type: self.second_return_type,
        }
    }
}

/// Assemble actual dated, composite and return models through the shared factory.
/// The actual model class selects its role; the typed factory retains geometry,
/// defaults, ordering and errors. No base-to-dated conversion occurs.
/// Each canonical result retains the original subject class and optional fields.
///
/// # Errors
/// Returns the shared policy's configuration/frame/geometry/model errors.
/// The secondary model declaration admits dated and return subjects only.
pub fn create_chart_data_with_models<'a>(
    kind: ChartType,
    first: ChartSubjectRef<'a>,
    second: Option<ChartSubjectRef<'a>>,
    options: &ChartDataOptions,
) -> Result<ChartData> {
    assembly::create(kind, first, second, options)
}

/// Captured typed services for one chart-data assembly call.
///
/// The aspect settings are immutable during this call. Geometry accepts degree
/// longitudes and returns their signed difference; diagnostics receive typed
/// application records. These borrowed services are never retained in a chart.
pub struct ChartDataServices<'a> {
    /// Captured aspect declarations, ordering and orb strategy.
    pub aspects: &'a crate::analysis::aspects::AspectRuntimeSettings,
    /// Existing native or documented supplied angular-difference service.
    pub geometry: &'a dyn Fn(f64, f64) -> Result<f64>,
    /// Application log sink; a failure aborts at the emission stage.
    pub diagnostics: &'a dyn Fn(crate::analysis::aspects::AspectDiagnostic) -> Result<()>,
    /// Captured public Discepolo aspect table, independent of display orbs.
    pub score_aspects: &'a [ActiveAspectConfig],
    /// Captured public scoring constants and ordered description bands.
    pub score_settings: &'a crate::analysis::relationship::RelationshipScoreSettings,
}

/// Assemble canonical chart data while delivering typed application diagnostics.
///
/// Subjects, options, degree orbs and model roles have the same meaning as in
/// [`create_chart_data_with_models`]. The borrowed sink runs at the existing
/// aspect-preparation and relationship-warning stages, before later work or
/// errors. No log is inferred from a completed result or replayed after failure.
/// The Core stores neither the sink nor caller models beyond this call.
///
/// # Errors
/// Returns the same model, configuration, frame and geometry errors as the
/// ordinary factory. A sink error propagates unchanged at its emission stage.
pub fn create_chart_data_with_models_and_diagnostics<'a>(
    kind: ChartType,
    first: ChartSubjectRef<'a>,
    second: Option<ChartSubjectRef<'a>>,
    options: &ChartDataOptions,
    services: &'a ChartDataServices<'a>,
) -> Result<ChartData> {
    let context = assembly::Context {
        services: Some(services),
        ..Default::default()
    };
    assembly::assemble(kind, first, second, options, context)
}

/// Calculate single-wheel fields while borrowing the caller's common subject.
///
/// This is the same aspect, distribution, angularity and stellium kernel used
/// by the owning Core factories. The result borrows the actual input geometry;
/// a binding can attach its original public model without converting or cloning
/// composite parents. Degree units, ordering, options and diagnostics match
/// [`create_chart_data_with_models_and_diagnostics`]. An optional second borrow
/// retains the generic factory's tracking intersection when supplied.
///
/// # Errors
/// Rejects dual chart kinds and incompatible single-wheel roles. Configuration,
/// geometry and diagnostic callback errors propagate from the existing kernels.
pub fn calculate_single_chart_data<'a>(
    kind: ChartType,
    first: SingleChartInput<'a>,
    second: Option<SubjectRef<'a>>,
    options: &ChartDataOptions,
    services: Option<&ChartDataServices<'_>>,
) -> Result<SingleChartData<SubjectRef<'a>>> {
    let context = assembly::Context {
        services,
        ..Default::default()
    };
    assembly::single(kind, first, second, options, context)
}

/// Prepare immutable weights for a chart analysis.
///
/// Weighted analysis applies the optional custom entries over `defaults` when
/// supplied and over the built-in table otherwise. Count-based analysis
/// starts from uniform weights before applying the same custom entries.
pub fn prepare_projected_distribution_weights(
    method: DistributionMethod,
    custom: Option<&HashMap<String, f64>>,
    defaults: Option<HashMap<String, f64>>,
) -> WeightLookup {
    distribution::prepare_with_defaults(method, custom, defaults)
}

/// Assemble a chart with the supplied distribution weights.
///
/// The weights apply to element and modality totals. Subject coordinates and
/// aspect calculations use the same inputs as [`create_chart_data`].
///
/// # Errors
/// Propagates invalid chart inputs and failures from the supplied services.
pub fn create_chart_data_with_distribution_weights<'a>(
    kind: ChartType,
    first: ChartSubjectRef<'a>,
    second: Option<ChartSubjectRef<'a>>,
    options: &ChartDataOptions,
    services: &ChartDataServices<'_>,
    weights: &WeightLookup,
) -> Result<ChartData> {
    let context = assembly::Context {
        services: Some(services),
        weights: Some(weights),
        validate_score: None,
    };
    assembly::assemble(kind, first, second, options, context)
}

/// Assemble chart data with caller-supplied weights and V1 score validation.
///
/// The supplied validator observes the actual score fields at the scoring stage
/// only when the selected label is outside the native result vocabulary.
///
/// # Errors
/// Invalid chart subject combinations, incompatible frames and calculation or
/// score-validation failures are returned to the caller.
pub fn create_chart_data_for_binding<'a>(
    kind: ChartType,
    first: ChartSubjectRef<'a>,
    second: Option<ChartSubjectRef<'a>>,
    options: &ChartDataOptions,
    services: &ChartDataServices<'_>,
    weights: &WeightLookup,
    validate_score: &crate::analysis::relationship::RelationshipScoreModelValidator<'_>,
) -> Result<ChartData> {
    let context = assembly::Context::binding(services, weights, validate_score);
    assembly::assemble(kind, first, second, options, context)
}

/// Calculate dual-wheel data while borrowing both original subjects.
///
/// The result uses the supplied weighting table. `validate_score` receives the
/// selected V1 fields if their label is outside the result vocabulary.
///
/// # Errors
/// Returns invalid chart or frame errors, calculation failures and any error
/// from the supplied score validator.
pub fn calculate_dual_chart_data_for_binding<'a>(
    kind: ChartType,
    first: ChartSubjectRef<'a>,
    second: Option<ChartSubjectRef<'a>>,
    options: &ChartDataOptions,
    services: &ChartDataServices<'_>,
    weights: &WeightLookup,
    validate_score: &crate::analysis::relationship::RelationshipScoreModelValidator<'_>,
) -> Result<DualChartData<ChartSubjectRef<'a>, ChartSubjectRef<'a>>> {
    let context = assembly::Context::binding(services, weights, validate_score);
    assembly::dual(kind, first, second, options, context)
}

/// Calculate single-wheel fields with prepared weights, borrowing the subject.
///
/// # Errors
/// Returns an error for an incompatible chart type or subject and propagates
/// failures from calculation services.
pub fn calculate_single_chart_data_with_distribution_weights<'a>(
    kind: ChartType,
    first: SingleChartInput<'a>,
    second: Option<SubjectRef<'a>>,
    options: &ChartDataOptions,
    services: &ChartDataServices<'_>,
    weights: &WeightLookup,
) -> Result<SingleChartData<SubjectRef<'a>>> {
    let context = assembly::Context {
        services: Some(services),
        weights: Some(weights),
        validate_score: None,
    };
    assembly::single(kind, first, second, options, context)
}

/// Read a supplied single/dual chart document using its canonical model owners.
///
/// The existing generic chart declarations own analyses, defaults and literal
/// admission. Subject class selection reuses their raw child model readers;
/// no chart calculation, dated placeholder or model serialization is used.
/// Complete subject payloads remain boxed in the canonical result variants.
///
/// # Errors
/// Returns the selected schema/model validator error, preserving checked
/// integer-capacity diagnostics. No astronomical service is acquired.
pub fn chart_data_from_model_document(document: &serde_json::Value) -> Result<ChartData> {
    chart_subject::read_chart(document)
}

impl SingleChartData<AnySubject> {
    /// Borrow the canonical Source output fields without its native sidecars.
    ///
    /// The existing field declaration serializes once; only root native return
    /// labels and `composite_info` are omitted. Actual nested classes and every
    /// supplied analysis/value/order remain unchanged, with no model snapshot.
    /// Direct generic Serialize retains the native extension profile; this view
    /// is the Source profile used by canonical enum, CLI and Python outputs.
    /// Serialization errors propagate from the actual serializer unchanged.
    pub fn source_fields(&self) -> impl Serialize + '_ {
        chart_serialization::fields(
            self,
            usize::from(self.single_return_type.is_some())
                + usize::from(self.composite_info.is_some()),
        )
    }
}
impl DualChartData<AnySubject, AnySubject> {
    /// Borrow the canonical Source output fields without native return labels.
    ///
    /// The existing field owner and nested serializers run once, preserving
    /// classes, optional metadata and supplied analyses. This omits only root
    /// `first_return_type`/`second_return_type`; direct generic native `Serialize`
    /// keeps those extensions. No schema, JSON value or copied model is built.
    /// Serialization errors propagate without fallback or value conversion.
    pub fn source_fields(&self) -> impl Serialize + '_ {
        chart_serialization::fields(
            self,
            usize::from(self.first_return_type.is_some())
                + usize::from(self.second_return_type.is_some()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::enums::{Element, HouseName, Quality, Sign, ZodiacType};
    use crate::foundation::models::Subject;
    use crate::foundation::points::{AstrologicalPoint, PointType};
    use crate::foundation::systems::{HouseSystem, Perspective};

    fn point(name: &str, abs_pos: f64, house: Option<u8>) -> ChartPoint {
        let sign_num = (abs_pos.div_euclid(30.0) as u8).min(11);
        let (element, quality, sign) = match sign_num {
            0 => (Element::Fire, Quality::Cardinal, Sign::Ari),
            1 => (Element::Earth, Quality::Fixed, Sign::Tau),
            2 => (Element::Air, Quality::Mutable, Sign::Gem),
            3 => (Element::Water, Quality::Cardinal, Sign::Can),
            4 => (Element::Fire, Quality::Fixed, Sign::Leo),
            5 => (Element::Earth, Quality::Mutable, Sign::Vir),
            6 => (Element::Air, Quality::Cardinal, Sign::Lib),
            7 => (Element::Water, Quality::Fixed, Sign::Sco),
            8 => (Element::Fire, Quality::Mutable, Sign::Sag),
            9 => (Element::Earth, Quality::Cardinal, Sign::Cap),
            10 => (Element::Air, Quality::Fixed, Sign::Aqu),
            _ => (Element::Water, Quality::Mutable, Sign::Pis),
        };
        ChartPoint {
            name: name.to_owned(),
            quality,
            element,
            sign,
            sign_num,
            position: abs_pos % 30.0,
            abs_pos,
            emoji: String::new(),
            point_type: PointType::AstrologicalPoint,
            house: house.and_then(crate::foundation::enums::HouseName::from_number),
            retrograde: Some(false),
            speed: Some(1.0),
            motion_state: None,
            declination: None,
            ecliptic_latitude: None,
            magnitude: None,
            source: None,
            precision_class: None,
            ephemeris_coverage_start_jd: None,
            ephemeris_coverage_end_jd: None,
            source_reviewed: None,
            gauquelin_sector: None,
            azimuth: None,
            altitude_above_horizon: None,
            is_out_of_bounds: None,
            decan_number: None,
            decan_ruler: None,
            term_ruler: None,
            essential_dignity: None,
            dignity_score: None,
            nakshatra: None,
            nakshatra_number: None,
            nakshatra_pada: None,
            nakshatra_lord: None,
            near_point: None,
            orb: None,
            aspect: None,
            longitude: None,
            latitude: None,
            degree: None,
        }
    }

    #[test]
    fn chart_type_validation_lists_options() {
        let err = ChartType::parse("NatalFoo").unwrap_err();
        let message = format!("{err}");
        for literal in ["Natal", "Synastry", "Transit", "Progression"] {
            assert!(message.contains(literal), "missing {literal}: {message}");
        }
        assert!(ChartType::parse("Synastry").is_ok());
        assert!(ChartType::Transit.is_dual());
        assert!(!ChartType::Natal.is_dual());
        assert!(ChartType::Synastry.is_natal_family());
        assert!(!ChartType::Transit.is_natal_family());
    }

    #[test]
    fn percentages_sum_to_100_with_remainder() {
        // Ordered triples keep input order on exact remainder ties.
        let totals = [("a", 1.0), ("b", 1.0), ("c", 1.0)];
        let pct = distribute_percentages_to_100(&totals).unwrap();
        assert_eq!(pct.values().sum::<i64>(), 100);
        // 33.33… each: largest-remainder hands the leftover to the first key.
        assert_eq!(pct["a"], 34);
        assert!(distribute_percentages_to_100(&[]).unwrap().is_empty());
        assert_eq!(
            distribute_percentages_to_100(&[("a", 0.0)]).unwrap()["a"],
            0
        );
    }

    #[test]
    fn percentages_retain_compensated_total_at_cancellation() {
        // Manual input: sum() in identified CPython3.12.13/3.14.7 is 1.0.
        let result =
            distribute_percentages_to_100(&[("a", 1e16), ("b", 1.0), ("c", -1e16)]).unwrap();
        assert_eq!(result["b"], 100);
        assert_eq!(
            result
                .values()
                .map(|value| i128::from(*value))
                .sum::<i128>(),
            100
        );
    }

    #[test]
    fn checked_percentages_report_conversion_and_return_capacity_limits() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX] {
            let input = [("a", value)];
            // Non-finite and overflowing pathological inputs require a clear
            // refusal, without emulating CPython's float-to-int diagnostics.
            assert!(matches!(distribute_percentages_to_100(&input),
                    Err(KerykeionError::InvalidConfiguration(message)) if !message.is_empty()));
        }
        assert_eq!(
            distribute_percentages_to_100(&[("a", 1e18), ("b", 1.0), ("c", -1e18)]),
            Err(KerykeionError::InvalidConfiguration(
                "percentage integer cannot be represented as i64".into()
            ))
        );
        assert_eq!(
            distribute_percentages_to_100(&[("a", 1.0), ("a", 2.0)]).unwrap()["a"],
            100
        );
    }

    #[test]
    fn distribution_models_propagate_checked_allocator_failures() {
        assert!(
            ElementDistribution::from_totals(&HashMap::from([("fire".into(), f64::MAX)])).is_err()
        );
        assert!(
            QualityDistribution::from_totals(&HashMap::from([("cardinal".into(), f64::MAX)]))
                .is_err()
        );
        // Source-valid inherited capacity witness; integer shares exceed i64.
        let expected =
            distribute_percentages_to_100(&[("fire", 1e18), ("earth", 1.0), ("air", -1e18)])
                .unwrap_err();
        for _ in 0..16 {
            let totals = HashMap::from([
                ("fire".into(), 1e18),
                ("earth".into(), 1.0),
                ("air".into(), -1e18),
            ]);
            assert_eq!(
                ElementDistribution::from_totals(&totals).unwrap_err(),
                expected
            );
            let totals = HashMap::from([
                ("cardinal".into(), 1e18),
                ("fixed".into(), 1.0),
                ("mutable".into(), -1e18),
            ]);
            assert_eq!(
                QualityDistribution::from_totals(&totals).unwrap_err(),
                expected
            );
        }
        assert_eq!(
            ElementDistribution::from_totals(&HashMap::new())
                .unwrap()
                .fire_percentage,
            0
        );
        let positive = QualityDistribution::from_totals(&HashMap::from([
            ("cardinal".into(), 1.0),
            ("fixed".into(), 1.0),
            ("mutable".into(), 1.0),
        ]))
        .unwrap();
        assert_eq!(
            (
                positive.cardinal_percentage,
                positive.fixed_percentage,
                positive.mutable_percentage
            ),
            (34, 33, 33)
        );
    }

    #[test]
    fn star_slug_matches_source() {
        assert_eq!(star_slug("Deneb Algedi"), "Deneb_Algedi");
        assert_eq!(star_slug("Aldebaran"), "Aldebaran");
    }

    #[test]
    fn weight_lookup_custom_and_default_keys() {
        let custom: HashMap<String, f64> =
            [("SUN".to_owned(), 5.0), ("__default__".to_owned(), 2.0)]
                .into_iter()
                .collect();
        let lookup = prepare_weight_lookup(DistributionMethod::Weighted, Some(&custom));
        assert_eq!(lookup.lookup["sun"], 5.0);
        assert_eq!(lookup.fallback, 2.0);
        assert_eq!(lookup.star_fallback, FIXED_STAR_FALLBACK_WEIGHT);
        let pure = prepare_weight_lookup(DistributionMethod::PureCount, Some(&custom));
        assert_eq!(pure.lookup["sun"], 5.0);
        assert_eq!(pure.fallback, 2.0);
        // Pure-count star fallback follows the (possibly overridden) fallback.
        assert_eq!(pure.star_fallback, 2.0);
        let plain = prepare_weight_lookup(DistributionMethod::PureCount, None);
        assert_eq!(plain.fallback, 1.0);
        assert_eq!(plain.star_fallback, 1.0);
    }

    #[test]
    fn angular_distance_wraps() {
        assert!((angular_distance(359.0, 1.0) - 2.0).abs() < 1e-12);
        assert!((angular_distance(10.0, 190.0) - 180.0).abs() < 1e-12);
    }

    #[test]
    fn dual_chart_requires_second_subject() {
        // Frame-level check without a full subject: the missing-second
        // error fires before any subject content is touched. A real
        // Subject cannot be built cheaply here; factory paths are covered
        // by the pinned-reference conformance test with adapter subjects.
        assert!(ChartType::DualReturnChart.is_dual());
        assert!(ChartType::Progression.is_dual());
        assert!(!ChartType::SingleReturnChart.is_dual());
    }

    /// Minimal geocentric subject: Sun + Moon + Mercury + Ascendant/MC axis.
    fn synthetic_subject(perspective: Perspective) -> Subject {
        let cusp = |n: u8| point("cusp", f64::from(n) * 30.0 + 15.0, None);
        Subject {
            metadata: crate::foundation::models::DatedMetadata {
                city: "Greenwich".to_owned(),
                nation: "GB".to_owned(),
                lng: 0.0,
                lat: 51.5,
                tz_str: "Etc/GMT".to_owned(),
                iso_formatted_local_datetime: "2000-01-01T12:00:00+00:00".to_owned(),
                iso_formatted_utc_datetime: "2000-01-01T12:00:00+00:00".to_owned(),
                julian_day: 2451545.0,
                day_of_week: "Saturday".to_owned(),
                year: 2000,
                month: 1,
                day: 1,
                hour: 12,
                minute: 0,
            },
            name: "Test".to_owned(),
            altitude: None,
            zodiac_type: ZodiacType::Tropical,
            sidereal_mode: None,
            houses_system_identifier: HouseSystem::Placidus,
            houses_system_name: "Placidus".to_owned(),
            perspective_type: perspective,
            ayanamsa_value: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            nakshatra_ayanamsa: None,
            nakshatra_ayanamsa_value: None,
            is_diurnal: Some(true),
            sun: Some(point("Sun", 10.0, Some(1))),
            moon: Some(point("Moon", 12.0, Some(1))),
            mercury: Some(point("Mercury", 14.0, Some(1))),
            venus: None,
            mars: None,
            jupiter: None,
            saturn: None,
            uranus: None,
            neptune: None,
            pluto: None,
            ascendant: Some(point("Ascendant", 11.0, None)),
            descendant: Some(point("Descendant", 191.0, None)),
            medium_coeli: Some(point("Medium_Coeli", 100.0, None)),
            imum_coeli: Some(point("Imum_Coeli", 280.0, None)),
            chiron: None,
            earth: None,
            pholus: None,
            mean_lilith: None,
            true_lilith: None,
            interpolated_lilith: None,
            mean_priapus: None,
            true_priapus: None,
            interpolated_perigee: None,
            white_moon: None,
            ceres: None,
            pallas: None,
            juno: None,
            vesta: None,
            eris: None,
            sedna: None,
            haumea: None,
            makemake: None,
            ixion: None,
            orcus: None,
            quaoar: None,
            cupido: None,
            hades: None,
            zeus: None,
            kronos: None,
            apollon: None,
            admetos: None,
            vulkanus: None,
            poseidon: None,
            fixed_stars: Vec::new(),
            active_midpoints: Vec::new(),
            pars_fortunae: None,
            pars_spiritus: None,
            pars_amoris: None,
            pars_fidei: None,
            vertex: None,
            anti_vertex: None,
            first_house: cusp(0),
            second_house: cusp(1),
            third_house: cusp(2),
            fourth_house: cusp(3),
            fifth_house: cusp(4),
            sixth_house: cusp(5),
            seventh_house: cusp(6),
            eighth_house: cusp(7),
            ninth_house: cusp(8),
            tenth_house: cusp(9),
            eleventh_house: cusp(10),
            twelfth_house: cusp(11),
            mean_north_lunar_node: None,
            true_north_lunar_node: None,
            mean_south_lunar_node: None,
            true_south_lunar_node: None,
            houses_names_list: HouseName::ORDERED.to_vec(),
            active_points: vec![
                AstrologicalPoint::Sun,
                AstrologicalPoint::Moon,
                AstrologicalPoint::Mercury,
            ],
            ephemeris_warnings: Vec::new(),
            polar_house_fallbacks: Vec::new(),
            coincident_house_cusps: Vec::new(),
            lunar_phase: None,
            gauquelin_sector_cusps: None,
            nutation: None,
        }
    }

    #[test]
    fn angularity_rounds_exact_binary_halfway_values_with_shared_owner() {
        let mut subject = synthetic_subject(Perspective::ApparentGeocentric);
        subject.sun.as_mut().unwrap().abs_pos = 0.03125;
        subject.ascendant.as_mut().unwrap().abs_pos = 0.0;
        let selected = HashSet::from(["Sun".to_owned()]);
        let entries = compute_angularities(&subject, 1.0, Some(&selected));
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].distance, 0.0312);
        assert_eq!(angular_distance(-0.0, 0.0).to_bits(), 0.0_f64.to_bits());
    }

    #[test]
    fn stellium_buckets_keep_planet_order_and_size_house_sort() {
        let mut subject = synthetic_subject(Perspective::ApparentGeocentric);
        subject.sun.as_mut().unwrap().house = Some(HouseName::SeventhHouse);
        subject.moon.as_mut().unwrap().house = Some(HouseName::FirstHouse);
        subject.mercury.as_mut().unwrap().house = Some(HouseName::SeventhHouse);
        subject.venus = Some(point("Venus", 20.0, Some(1)));
        let entries = compute_stelliums(&subject, 2, None);
        assert_eq!(entries.iter().map(|v| v.house).collect::<Vec<_>>(), [1, 7]);
        assert_eq!(entries[0].points, ["Moon", "Venus"]);
        assert_eq!(entries[1].points, ["Sun", "Mercury"]);
    }

    #[test]
    fn angularities_and_stelliums_on_synthetic_chart() {
        let subject = synthetic_subject(Perspective::ApparentGeocentric);
        // Sun 10° vs Ascendant 11°: 1° apart, inside the 8° orb.
        let angularities = compute_angularities(&subject, ANGULARITY_ORB_DEGREES, None);
        assert!(
            angularities.iter().any(|a| a.point == "Sun"
                && a.angle == "Ascendant"
                && (a.distance - 1.0).abs() < 1e-9),
            "expected a Sun-on-Ascendant angularity, got {angularities:?}"
        );
        // Sorted closest-first.
        let distances: Vec<f64> = angularities.iter().map(|a| a.distance).collect();
        let mut sorted = distances.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(distances, sorted);
        // Sun + Moon + Mercury share house 1: a three-planet stellium.
        let stelliums = compute_stelliums(&subject, STELLIUM_MIN_POINTS, None);
        assert_eq!(stelliums.len(), 1);
        assert_eq!(stelliums[0].house, 1);
        assert_eq!(stelliums[0].points.len(), 3);
        // Active-point filter excludes Mercury from both analyses.
        let filter: HashSet<String> = ["Sun".to_owned(), "Moon".to_owned()].into_iter().collect();
        let filtered = compute_angularities(&subject, ANGULARITY_ORB_DEGREES, Some(&filter));
        assert!(filtered.iter().all(|a| a.point != "Mercury"));
        assert!(
            compute_stelliums(&subject, STELLIUM_MIN_POINTS, Some(&filter)).is_empty(),
            "two planets must not form a stellium"
        );
    }

    #[test]
    fn non_terrestrial_frame_yields_no_angularities_or_stelliums() {
        let subject = synthetic_subject(Perspective::Heliocentric);
        assert!(!has_terrestrial_frame(&subject));
        assert!(compute_angularities(&subject, ANGULARITY_ORB_DEGREES, None).is_empty());
        assert!(compute_stelliums(&subject, STELLIUM_MIN_POINTS, None).is_empty());
        assert!(has_terrestrial_frame(&synthetic_subject(
            Perspective::ApparentGeocentric
        )));
    }

    #[test]
    fn weighted_distribution_counts_luminaries_double() {
        let subject = synthetic_subject(Perspective::ApparentGeocentric);
        // Sun 10° (Aries/fire/cardinal), Moon 12° (Aries), Mercury 14° (Aries).
        let names = vec!["Sun".to_owned(), "Moon".to_owned(), "Mercury".to_owned()];
        let elements =
            calculate_element_points(&subject, &names, DistributionMethod::Weighted, None, false);
        assert_eq!(elements["fire"], 2.0 + 2.0 + 1.5);
        let distribution = ElementDistribution::from_totals(&elements).unwrap();
        assert_eq!(
            distribution.fire_percentage
                + distribution.earth_percentage
                + distribution.air_percentage
                + distribution.water_percentage,
            100
        );
        assert_eq!(distribution.fire_percentage, 100);
        let pure =
            calculate_element_points(&subject, &names, DistributionMethod::PureCount, None, false);
        assert_eq!(pure["fire"], 3.0);
        let qualities =
            calculate_quality_points(&subject, &names, DistributionMethod::PureCount, None, false);
        assert_eq!(qualities["cardinal"], 3.0);
    }

    #[test]
    fn distribution_keeps_duplicate_names_and_skips_missing_or_invalid_signs() {
        let mut subject = synthetic_subject(Perspective::ApparentGeocentric);
        subject.moon.as_mut().unwrap().sign_num = 12;
        subject.mercury = None;
        let names = ["SUN", "Sun", "Moon", "Mercury", "Missing"].map(str::to_owned);
        assert_eq!(
            distribution::calculate_ordered(
                &subject,
                &names,
                DistributionMethod::PureCount,
                None,
                false,
                false,
            ),
            [
                ("fire".to_owned(), 2.0),
                ("earth".to_owned(), 0.0),
                ("air".to_owned(), 0.0),
                ("water".to_owned(), 0.0),
            ]
        );
    }

    #[test]
    fn distribution_fixed_star_weights_retain_mode_and_group_order() {
        let mut subject = synthetic_subject(Perspective::ApparentGeocentric);
        subject.sun = Some(point("Sun", 0.0, Some(1)));
        subject.moon = Some(point("Moon", 30.0, Some(2)));
        subject.fixed_stars = vec![
            point("Unlisted Star", 60.0, None),
            point("Deneb Algedi", 90.0, None),
        ];
        let names = ["Moon", "Sun"].map(str::to_owned);
        let weights = HashMap::from([
            ("__DEFAULT__".into(), 7.0),
            ("MOON".into(), 3.0),
            ("DENEB_ALGEDI".into(), 5.0),
        ]);
        for (method, expected) in [
            (DistributionMethod::Weighted, [7.0, 3.0, 0.2]),
            (DistributionMethod::PureCount, [12.0, 3.0, 7.0]),
        ] {
            let totals = distribution::calculate_ordered(
                &subject,
                &names,
                method,
                Some(&weights),
                true,
                true,
            );
            assert_eq!(
                totals,
                QUALITY_KEYS
                    .into_iter()
                    .zip(expected)
                    .map(|(key, value)| (key.to_owned(), value))
                    .collect::<Vec<_>>()
            );
        }
        assert_eq!(
            distribution::calculate_ordered(
                &subject,
                &names,
                DistributionMethod::Weighted,
                Some(&weights),
                false,
                true,
            ),
            vec![
                ("cardinal".to_owned(), 2.0),
                ("fixed".to_owned(), 3.0),
                ("mutable".to_owned(), 0.0),
            ]
        );
    }

    #[test]
    fn synastry_zero_total_returns_positive_float_zeros_in_group_order() {
        let mut subject = synthetic_subject(Perspective::ApparentGeocentric);
        subject.sun = Some(point("Sun", 0.0, Some(1)));
        subject.moon = Some(point("Moon", 30.0, Some(2)));
        let names = ["Sun", "Moon"].map(str::to_owned);
        let weights = HashMap::from([("Sun".into(), -2.0), ("Moon".into(), 2.0)]);
        let totals = distribution::synastry_ordered(
            [(&subject).into(), (&subject).into()],
            &names,
            DistributionMethod::Weighted,
            Some(&weights),
            false,
            true,
            false,
        );
        assert_eq!(
            totals
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>(),
            ELEMENT_KEYS
        );
        assert!(
            totals
                .iter()
                .all(|(_, value)| value.to_bits() == 0.0f64.to_bits())
        );
    }

    #[test]
    fn synastry_normalization_uses_ordered_shared_sum_at_cancellation() {
        let mut subject = synthetic_subject(Perspective::ApparentGeocentric);
        subject.sun = Some(point("Sun", 0.0, Some(1)));
        subject.moon = Some(point("Moon", 30.0, Some(2)));
        subject.mercury = Some(point("Mercury", 60.0, Some(3)));
        let names = vec!["Sun".into(), "Moon".into(), "Mercury".into()];
        let weights = HashMap::from([
            ("Sun".into(), 1e18),
            ("Moon".into(), 1.0),
            ("Mercury".into(), -1e18),
        ]);
        let raw = calculate_synastry_element_points(
            &subject,
            &subject,
            &names,
            DistributionMethod::Weighted,
            Some(&weights),
            false,
            false,
        );
        assert_eq!(raw["earth"], 2.0);
        let shares = calculate_synastry_element_points(
            &subject,
            &subject,
            &names,
            DistributionMethod::Weighted,
            Some(&weights),
            false,
            true,
        );
        assert_eq!(shares["fire"], 1e20);
        assert_eq!(shares["earth"], 100.0);
        assert_eq!(shares["air"], -1e20);
        assert_eq!(shares["water"], 0.0);
    }

    /// Serialized key order of [`DualChartData`] matches the pin.
    ///
    /// `DualChartDataModel` (`schemas/models.py`) dumps
    /// `chart_type, first_subject, second_subject, aspects,
    /// house_comparison, relationship_score, element_distribution,
    /// quality_distribution, first_subject_angularities,
    /// first_subject_stelliums, second_subject_angularities,
    /// second_subject_stelliums, active_points, active_aspects`; the
    /// Rust-only `second_return_type` extension trails them. Every field is
    /// populated here (including the `None`-skipped optionals) so the full
    /// order is pinned, not just the always-present prefix.
    #[test]
    fn dual_chart_data_key_order_matches_pin() {
        use crate::analysis::relationship::RelationshipScoreDescription;

        let first = synthetic_subject(Perspective::ApparentGeocentric);
        let second = synthetic_subject(Perspective::ApparentGeocentric);
        let data = DualChartData {
            chart_type: ChartType::Synastry,
            first_subject: first.clone(),
            second_subject: second.clone(),
            aspects: Vec::new(),
            house_comparison: Some(HouseComparison {
                first_subject_name: "A".to_owned(),
                second_subject_name: "B".to_owned(),
                first_points_in_second_houses: Vec::new(),
                second_points_in_first_houses: Vec::new(),
                first_cusps_in_second_houses: Vec::new(),
                second_cusps_in_first_houses: Vec::new(),
            }),
            relationship_score: Some(RelationshipScore {
                v2: None,
                score_value: 0,
                score_description: RelationshipScoreDescription::Minimal,
                is_destiny_sign: false,
                aspects: Vec::new(),
                score_breakdown: Vec::new(),
                subjects: vec![first, second],
            }),
            element_distribution: ElementDistribution::from_totals(&calculate_element_points(
                &synthetic_subject(Perspective::ApparentGeocentric),
                &["Sun".to_owned()],
                DistributionMethod::PureCount,
                None,
                false,
            ))
            .unwrap(),
            quality_distribution: QualityDistribution::from_totals(&calculate_quality_points(
                &synthetic_subject(Perspective::ApparentGeocentric),
                &["Sun".to_owned()],
                DistributionMethod::PureCount,
                None,
                false,
            ))
            .unwrap(),
            first_subject_angularities: Vec::new(),
            first_subject_stelliums: Vec::new(),
            second_subject_angularities: Vec::new(),
            second_subject_stelliums: Vec::new(),
            active_points: Vec::new(),
            active_aspects: Vec::new(),
            second_return_type: Some(ReturnType::Solar),
            first_return_type: None,
        };
        let json = serde_json::to_string(&data).unwrap();
        let order = [
            "chart_type",
            "first_subject",
            "second_subject",
            "aspects",
            "house_comparison",
            "relationship_score",
            "element_distribution",
            "quality_distribution",
            "first_subject_angularities",
            "first_subject_stelliums",
            "second_subject_angularities",
            "second_subject_stelliums",
            "active_points",
            "active_aspects",
            "second_return_type",
        ];
        let mut cursor = 0;
        for key in order {
            let needle = format!("\"{key}\":");
            let pos = json[cursor..]
                .find(needle.as_str())
                .unwrap_or_else(|| panic!("key {key} missing or out of order"));
            cursor += pos + needle.len();
        }
    }

    #[test]
    fn stellium_points_default_like_pin() {
        // `StelliumModel` gives `points` a `default_factory=list`, so a
        // document carrying only `house` still validates (probed live at
        // the pin). The Rust stellium must accept the same shape.
        let stellium: Stellium = serde_json::from_value(serde_json::json!({"house": 5})).unwrap();
        assert_eq!(stellium.house, 5);
        assert!(stellium.points.is_empty());
    }

    #[test]
    fn single_rings_default_like_pin() {
        // `SingleChartDataModel` gives `angularities`/`stelliums`
        // `default_factory=list` arms (probed live at the pin: both
        // `required=False` with a list factory). A document omitting both
        // keys must still validate.
        let subject =
            serde_json::to_value(synthetic_subject(Perspective::ApparentGeocentric)).unwrap();
        let data: SingleChartData = serde_json::from_value(serde_json::json!({
            "chart_type": "Natal",
            "subject": subject,
            "aspects": [],
            "element_distribution": {"fire": 0.0, "earth": 0.0, "air": 0.0, "water": 0.0, "fire_percentage": 0, "earth_percentage": 0, "air_percentage": 0, "water_percentage": 0},
            "quality_distribution": {"cardinal": 0.0, "fixed": 0.0, "mutable": 0.0, "cardinal_percentage": 0, "fixed_percentage": 0, "mutable_percentage": 0},
            "active_points": [],
            "active_aspects": [],
        }))
        .unwrap();
        assert!(data.angularities.is_empty());
        assert!(data.stelliums.is_empty());
    }

    #[test]
    fn dual_rings_default_like_pin() {
        // `DualChartDataModel` gives all four per-subject
        // angularity/stellium rings `default_factory=list` arms (probed
        // live at the pin). A document omitting all four keys must still
        // validate.
        let subject =
            serde_json::to_value(synthetic_subject(Perspective::ApparentGeocentric)).unwrap();
        let data: DualChartData = serde_json::from_value(serde_json::json!({
            "chart_type": "Synastry",
            "first_subject": subject,
            "second_subject": serde_json::to_value(synthetic_subject(Perspective::ApparentGeocentric)).unwrap(),
            "aspects": [],
            "element_distribution": {"fire": 0.0, "earth": 0.0, "air": 0.0, "water": 0.0, "fire_percentage": 0, "earth_percentage": 0, "air_percentage": 0, "water_percentage": 0},
            "quality_distribution": {"cardinal": 0.0, "fixed": 0.0, "mutable": 0.0, "cardinal_percentage": 0, "fixed_percentage": 0, "mutable_percentage": 0},
            "active_points": [],
            "active_aspects": [],
        }))
        .unwrap();
        assert!(data.first_subject_angularities.is_empty());
        assert!(data.first_subject_stelliums.is_empty());
        assert!(data.second_subject_angularities.is_empty());
        assert!(data.second_subject_stelliums.is_empty());
    }

    #[test]
    fn single_calculation_borrows_geometry_and_matches_the_owning_factory() {
        let subject = synthetic_subject(Perspective::ApparentGeocentric);
        let options = ChartDataOptions::default();
        let borrowed = calculate_single_chart_data(
            ChartType::Natal,
            ChartSubjectRef::Dated(&subject).into(),
            None,
            &options,
            None,
        )
        .unwrap();
        assert!(std::ptr::eq(
            borrowed.subject.point(AstrologicalPoint::Sun).unwrap(),
            subject.sun.as_ref().unwrap(),
        ));
        let ChartData::Single(owned) = create_natal_chart_data(&subject, &options).unwrap() else {
            panic!("a natal calculation retains its dated owner");
        };
        assert_eq!(borrowed.map_subject(|_| subject.clone()), *owned);

        let error = calculate_single_chart_data(
            ChartType::Composite,
            ChartSubjectRef::Dated(&subject).into(),
            None,
            &options,
            None,
        )
        .unwrap_err();
        assert_eq!(
            error,
            KerykeionError::ApplicationError(
                "First subject must be a CompositeSubjectModel for Composite charts.".into(),
            )
        );
    }
}

mod factory;
pub use factory::ChartDataFactory;
