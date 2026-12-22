//! Dominants calculator: dominant planet, sign, element, modality, house.
//!
//! Sources at the pinned source: `kerykeion.dominants` (`__init__`, `base`,
//! `data`, `factory`, `utils`, `strategies/modern`, `strategies/elemental`,
//! `strategies/almuten_figuris`) and the `DominantsModel` family in
//! `kerykeion.schemas.models`.
//!
//! A *dominant* is the strongest planet, sign, element, modality, house (and,
//! for the modern school, polarity, hemisphere and quadrant) of a chart under
//! one of several interchangeable astrological schools. Three built-in schools
//! are provided behind the shared [`DominantStrategy`] contract, and callers
//! can plug in a custom school by implementing that trait — no registration
//! step is required:
//!
//! - [`DominantMethod::Modern`]: modern weighted method (Astrotheme-style).
//! - [`DominantMethod::AlmutenFiguris`]: traditional Almuten Figuris / Lord
//!   of the Geniture.
//! - [`DominantMethod::Elemental`]: simple elemental and modal balance.
//!
//! Every school returns the same fixed, school-agnostic [`Dominants`] shape:
//! each category is always present, ranked strongest-first with integer
//! percentages summing to 100; a school that does not compute a category
//! leaves its list empty and the matching `dominant_*` winner `None`.
//!
//! The scoring rules are astrological application logic, not astronomical
//! claims: weights and thresholds are ported verbatim from the source tables
//! so results agree with the Python product, without endorsing any
//! predictive validity.
//!
//! # Backend use
//!
//! The modern and elemental schools are pure functions of an already-cast
//! [`Subject`] (the modern school reuses the
//! [`crate::analysis::aspects`] engine on the subject's own longitudes). Only the
//! Almuten Figuris needs live ephemeris data beyond the subject — the
//! prenatal syzygy — and it takes that as an explicit input (see
//! [`prenatal_syzygy`]): pass its output for source parity, or `None` to run
//! the tally over the remaining hylegiacal places, exactly as the source does
//! when its own syzygy search fails.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as DeError};

use crate::backend::{EphemerisBackend, PositionService};
use crate::foundation::enums::{Element, HouseName, Quality, Sign, ZodiacType};
#[cfg(test)]
use crate::foundation::error::KerykeionError;
use crate::foundation::error::Result;
use crate::foundation::models::{ChartPoint, Subject};
use crate::subjects::chart_data::DistributionMethod;
use crate::subjects::subject::{BirthData, create_subject};

mod subject_fields;
mod zodiac_geometry;
pub(crate) use subject_fields::{HOUSES as HOUSE_CUSP_FIELDS, subject_point};
mod scoring;
pub use scoring::DominantsSettings;
mod methods;
mod prenatal_lunation;
/// Existing birth convenience protocol used by other analysis families.
mod strategy;

mod stored;
pub use stored::StoredDominantsDocument;

// ---------------------------------------------------------------------------
// Method vocabulary
// ---------------------------------------------------------------------------

/// Built-in dominant-calculation school.
///
/// Selects one of the three citable astrological schools; a custom school
/// can be supplied instead as a [`DominantStrategy`] implementation (see
/// [`DominantSelection`]), in which case the result reports `method = None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DominantMethod {
    /// Modern weighted method (Astrotheme-style).
    Modern,
    /// Traditional Almuten Figuris / Lord of the Geniture.
    AlmutenFiguris,
    /// Simple elemental and modal balance.
    Elemental,
}

impl DominantMethod {
    /// Source literal for this method (`"modern"`, `"almuten_figuris"`,
    /// `"elemental"`).
    pub fn as_str(self) -> &'static str {
        match self {
            DominantMethod::Modern => "modern",
            DominantMethod::AlmutenFiguris => "almuten_figuris",
            DominantMethod::Elemental => "elemental",
        }
    }

    /// Parse a source method literal.
    ///
    /// # Errors
    ///
    /// Returns [`crate::foundation::error::KerykeionError::InvalidConfiguration`] naming the valid
    /// built-in methods for any other value, mirroring the source factory's
    /// unknown-method error.
    /// Unknown-method diagnostics use the shared native string-repr Unicode
    /// profile. The live Python registry retains its interpreter repr service.
    pub fn parse(value: &str) -> Result<Self> {
        methods::parse(value)
    }

    /// Names of the built-in methods in sorted order.
    pub fn available() -> [&'static str; 3] {
        methods::available()
    }
}

impl Serialize for DominantMethod {
    /// Serializes with the source literal (`"modern"`, ...).
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for DominantMethod {
    /// Parses the source literal; rejects unknown methods.
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let value = String::deserialize(d)?;
        DominantMethod::parse(&value).map_err(D::Error::custom)
    }
}

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

/// Tunable options passed by the factory into a strategy's computation.
///
/// Bundling the knobs in one object keeps the strategy contract stable as
/// options are added: new fields here never change the `compute` signature.
/// Mirrors `DominantsConfig` in `kerykeion.dominants.base`.
#[derive(Debug, Clone, PartialEq)]
pub struct DominantsConfig {
    /// Explicit subset of point names to consider. When `None`, each school
    /// uses its natural default set. An explicit empty list is a valid
    /// restriction meaning "no points" (matching the source aspects
    /// convention) — it does not fall back to the whole chart.
    pub active_points: Option<Vec<String>>,
    /// `"weighted"` (default) or `"pure_count"` tally for the
    /// element/modality counts (elemental school).
    pub distribution_method: DistributionMethod,
    /// Per-point weight overrides for the element/modality tally
    /// (case-insensitive point names; `"__default__"` overrides the
    /// fallback weight).
    pub custom_weights: Option<HashMap<String, f64>>,
    /// When `true`, the Almuten Figuris adds its optional
    /// accidental-dignity layer (house placement, weekday ruler).
    pub include_accidental_dignities: bool,
    /// When `true`, strategies populate [`Dominants::score_breakdown`]
    /// with a per-rule audit trail.
    pub include_score_breakdown: bool,
    /// How many top planets are flagged as dominant (modern school).
    pub dominant_planet_count: usize,
}

impl Default for DominantsConfig {
    /// Use the same source field defaults as the explicit constructor.
    /// In particular, the dominant planet count is three, not integer zero.
    fn default() -> Self {
        Self::new()
    }
}

impl DominantsConfig {
    /// Default configuration: weighted tally, no accidental dignities, no
    /// breakdown, three dominant planets. Mirrors the source field defaults
    /// (`dominant_planet_count` defaults to `DOMINANT_PLANET_COUNT = 3`).
    pub fn new() -> Self {
        DominantsConfig {
            active_points: None,
            distribution_method: DistributionMethod::Weighted,
            custom_weights: None,
            include_accidental_dignities: false,
            include_score_breakdown: false,
            dominant_planet_count: DOMINANT_PLANET_COUNT,
        }
    }
}

// ---------------------------------------------------------------------------
// Public result models
// ---------------------------------------------------------------------------

/// A single ranked entry within one dominant category.
///
/// Every category (planets, signs, elements, qualities, houses, polarities,
/// hemispheres, quadrants) is a list of these, ordered strongest-first. The
/// representation is identical for every school so consumers can render any
/// category uniformly. Scores are school-specific strengths, comparable only
/// within the same category of the same result. Mirrors
/// `DominantScoreModel` in `kerykeion.schemas.models`.
///
/// All five fields are required when reading stored JSON. Numeric and boolean
/// scalars use the shared non-strict field reader; non-finite scores and ranks
/// outside signed i64 capacity fail explicitly. Stored ranks are metadata,
/// independent of the positive one-based ranks produced by calculation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DominantScore {
    /// Item identifier within its category: a planet/point name (`"Sun"`),
    /// a sign code (`"Ari"`), an element (`"Fire"`), a modality
    /// (`"Cardinal"`), a house (`"First_House"`), a polarity (`"Yang"` /
    /// `"Yin"`), a hemisphere (`"North"` / `"South"` / `"East"` / `"West"`)
    /// or a quadrant (`"First_Quadrant"`).
    pub name: String,
    /// Raw school-specific strength, rounded to 4 decimals.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub score: f64,
    /// Share of the category total; a category's values sum to 100.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub percentage: f64,
    /// 1-based position within the category (`1` = most dominant). Ties are
    /// broken deterministically by each school.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub rank: i64,
    /// `true` when the entry qualifies as a dominant of its category
    /// (within the top-N and/or above the school's threshold).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_dominant: bool,
}

/// One transparency line explaining how a score was accumulated.
///
/// Populated only when the caller asks for it
/// (`include_score_breakdown = true`); lets a user audit *why* a planet or
/// sign scored as it did. For the Almuten Figuris these also carry the
/// per-place / per-dignity detail (`category = "place"`). Mirrors
/// `DominantBreakdownItemModel` in `kerykeion.schemas.models`.
///
/// Category, target, rule and points are required in stored JSON. Points use
/// the shared non-strict finite numeric reader; detail alone defaults to None.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DominantBreakdownItem {
    /// Scoring dimension (`"angularity"`, `"aspect"`, `"dignity"`,
    /// `"rulership"`, `"place"`, `"accidental"`, `"element"`, `"quality"`).
    pub category: String,
    /// Item the points were awarded to (e.g. a planet name).
    pub target: String,
    /// Specific rule that fired (e.g. `"conjunction Ascendant"`,
    /// `"Domicile"`, `"ruler of MC"`).
    pub rule: String,
    /// Signed points contributed by this rule, rounded to 4 decimals.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub points: f64,
    /// Optional human-readable context (e.g. `"orb 1.2°"`, `"Sun place"`).
    #[serde(default)]
    pub detail: Option<String>,
}

/// Result of a dominants calculation, in a fixed, school-agnostic shape.
///
/// Every category is always present so the public type is stable: a school
/// that does not compute a category leaves its list empty and the matching
/// `dominant_*` winner `None`. Winners carry the same spellings as the
/// category entries (`"Ari"`, `"Fire"`, `"Cardinal"`, `"First_House"`).
/// Mirrors `DominantsModel` in `kerykeion.schemas.models`; JSON field names
/// match the source model exactly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dominants {
    /// Human-readable name of the strategy that produced the result
    /// (`"modern"`, `"almuten_figuris"`, `"elemental"`, or a custom
    /// strategy's name).
    ///
    /// Required, like the pinned `DominantsModel.strategy_name`: a document
    /// without it is not a dominants model (this keeps model-document
    /// dispatch from misreading any JSON object as dominants).
    pub strategy_name: String,
    /// Built-in method identifier, or `None` for a custom strategy.
    #[serde(default)]
    pub method: Option<DominantMethod>,
    /// Ranked planetary/point dominants.
    #[serde(default)]
    pub planets: Vec<DominantScore>,
    /// Ranked sign dominants.
    #[serde(default)]
    pub signs: Vec<DominantScore>,
    /// Ranked element dominants (Fire/Earth/Air/Water).
    #[serde(default)]
    pub elements: Vec<DominantScore>,
    /// Ranked modality dominants (Cardinal/Fixed/Mutable).
    #[serde(default)]
    pub qualities: Vec<DominantScore>,
    /// Ranked house dominants.
    #[serde(default)]
    pub houses: Vec<DominantScore>,
    /// Ranked polarity dominants (Yang/Yin).
    #[serde(default)]
    pub polarities: Vec<DominantScore>,
    /// Ranked hemisphere dominants (North/South/East/West).
    #[serde(default)]
    pub hemispheres: Vec<DominantScore>,
    /// Ranked quadrant dominants.
    #[serde(default)]
    pub quadrants: Vec<DominantScore>,
    /// Convenience winner of `planets` (or `None`).
    #[serde(default)]
    pub dominant_planet: Option<String>,
    /// Convenience winner of `signs` (or `None`).
    #[serde(default, deserialize_with = "deserialize_optional_winner::<_, Sign>")]
    pub dominant_sign: Option<String>,
    /// Convenience winner of `elements` (or `None`).
    #[serde(
        default,
        deserialize_with = "deserialize_optional_winner::<_, Element>"
    )]
    pub dominant_element: Option<String>,
    /// Convenience winner of `qualities` (or `None`).
    #[serde(
        default,
        deserialize_with = "deserialize_optional_winner::<_, Quality>"
    )]
    pub dominant_quality: Option<String>,
    /// Convenience winner of `houses` (or `None`).
    #[serde(
        default,
        deserialize_with = "deserialize_optional_winner::<_, HouseName>"
    )]
    pub dominant_house: Option<String>,
    /// Optional audit trail of how the scores were earned.
    #[serde(default)]
    pub score_breakdown: Vec<DominantBreakdownItem>,
}

/// Check a nullable winner through its existing closed-vocabulary decoder.
/// Present strings retain their exact storage and spelling, without conversion
/// or normalization. The declaration separately owns omitted defaults; explicit
/// null remains None and ordinary string/type failures remain Serde-owned.
///
/// # Errors
/// Returns the selected sign, element, quality or house decoder's field error
/// for an unknown label, without introducing a second vocabulary or calculation.
fn deserialize_optional_winner<'de, D, T>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = Option::<String>::deserialize(deserializer)?;
    if let Some(value) = &value {
        T::deserialize(serde::de::value::StrDeserializer::<D::Error>::new(value))?;
    }
    Ok(value)
}

// ---------------------------------------------------------------------------
// Strategy contract
// ---------------------------------------------------------------------------

/// Structural contract for a dominant-calculation school.
///
/// Any type implementing `name` and `compute` is a valid strategy, so users
/// can plug in their own school without subclassing anything. The built-in
/// schools additionally expose typed entry points that take backend-backed
/// inputs (the prenatal syzygy); those inputs are resolved by the caller
/// (see [`prenatal_syzygy`]) and stay out of this minimal contract, exactly
/// as the source protocol's `compute(subject, config)` takes no ephemeris
/// handle. Mirrors `DominantStrategy` in `kerykeion.dominants.base`.
pub trait DominantStrategy {
    /// Human-readable identifier of the school, copied into
    /// [`Dominants::strategy_name`].
    fn name(&self) -> &str;

    /// Compute the dominants of an already-calculated chart under `config`.
    ///
    /// # Errors
    ///
    /// Returns [`crate::foundation::error::KerykeionError`] when required chart data is missing or an
    /// option is unusable.
    fn compute(&self, subject: &Subject, config: &DominantsConfig) -> Result<Dominants>;
}

/// Which school the factory runs: a built-in method or a custom strategy.
///
/// Mirrors the source factory's `strategy` parameter, which accepts either a
/// `DominantMethod` name or a `DominantStrategy` object. The source's
/// invalid-object rejection (a `KerykeionException` for a value that is
/// neither a known name nor a strategy) has no runtime counterpart here: the
/// enum makes such a value unrepresentable, and unknown names fail in
/// [`DominantMethod::parse`] with the source's valid-methods error.
pub enum DominantSelection<'a> {
    /// One of the three built-in schools.
    Method(DominantMethod),
    /// A user-supplied school (no registration required).
    Custom(&'a dyn DominantStrategy),
}

// ---------------------------------------------------------------------------
// Shared scoring machinery (the source `BaseDominantStrategy`)
// ---------------------------------------------------------------------------

/// Raw scores for one dominant category, before ranking.
///
/// Strategies produce these; [`rank_category`] turns them into the ordered
/// public entries. Scores keep insertion order (a vector, not a map) because
/// the percentage normalization breaks exact remainder ties by tally order,
/// exactly like the source's stable sort over its insertion-ordered
/// mappings. Mirrors `Category` in `kerykeion.dominants.base`.
#[derive(Debug, Clone, Default)]
pub struct Category {
    /// Item name to raw score (e.g. `[("Sun", 12.4)]`), in tally order.
    pub scores: Vec<(String, f64)>,
    /// Names flagged as dominant for this category.
    pub dominant: HashSet<String>,
    /// Optional priority order for breaking equal-score ties. When set,
    /// ties break by position in this sequence instead of alphabetically,
    /// so the ranked list's rank 1 agrees with a school that picks its
    /// winner by the same order (e.g. the Almuten Figuris' traditional
    /// Saturn-to-Moon order). Names absent from the sequence sort after
    /// those present, then alphabetically.
    pub tiebreak_order: Option<Vec<String>>,
}

/// A single audit line for `score_breakdown`.
///
/// Plain value object so strategies never touch the public models directly;
/// [`build_model`] converts these. Mirrors `BreakdownItem` in
/// `kerykeion.dominants.base`.
#[derive(Debug, Clone, PartialEq)]
pub struct BreakdownItem {
    /// Scoring dimension the item belongs to.
    pub category: String,
    /// Item the points were awarded to.
    pub target: String,
    /// Specific rule that fired.
    pub rule: String,
    /// Signed points contributed.
    pub points: f64,
    /// Optional human-readable context.
    pub detail: Option<String>,
}

impl BreakdownItem {
    /// Build an audit line with no detail context.
    pub fn new(category: &str, target: &str, rule: &str, points: f64) -> Self {
        BreakdownItem {
            category: category.to_owned(),
            target: target.to_owned(),
            rule: rule.to_owned(),
            points,
            detail: None,
        }
    }

    /// Build an audit line with detail context.
    pub fn with_detail(
        category: &str,
        target: &str,
        rule: &str,
        points: f64,
        detail: String,
    ) -> Self {
        BreakdownItem {
            category: category.to_owned(),
            target: target.to_owned(),
            rule: rule.to_owned(),
            points,
            detail: Some(detail),
        }
    }
}

/// Round exact binary64 score values to four decimal places.
///
/// Delegates to the shared exact decimal half-even owner, retaining signed
/// zero and nonfinite bits. No scaled-binary halfway approximation is used.
fn round_4(value: f64) -> f64 {
    crate::foundation::numbers::round_half_even(value, 4)
}

/// Rank raw scores through the shared source stages and percentage owner.
///
/// Borrows canonical scores, rounds to four decimal places, then orders by
/// score and the category tie-break before assigning integer percentages.
/// Negative scores do not contribute to the percentage total.
///
/// # Errors
///
/// Returns conversion errors for nonfinite percentage intermediates and an
/// explicit capacity error when an integer share cannot be represented as i64.
pub fn rank_category(category: &Category) -> Result<Vec<DominantScore>> {
    scoring::rank_category(category)
}

/// Name of the category winner: the highest-ranked dominant-flagged entry.
///
/// Falls back to the top-ranked entry when a school flags none, and to
/// `None` for an empty category. Mirrors `BaseDominantStrategy._winner`.
pub fn category_winner(items: &[DominantScore]) -> Option<String> {
    subject_fields::category_winner(items)
}

/// Assemble Dominants through shared ranking, winner and constructor stages.
///
/// Borrows categories in source order, fills absent categories with empty lists
/// and rounds audit points to four decimal places. Validates sign, element,
/// quality and house winners using their canonical literal declarations.
///
/// # Errors
///
/// Propagates percentage conversion/capacity errors and returns the first invalid
/// winner literal as InvalidConfiguration. Python bindings retain the current
/// canonical constructor and its raw validation errors.
pub fn build_model(
    strategy_name: &str,
    method: Option<DominantMethod>,
    categories: &HashMap<String, Category>,
    breakdown: &[BreakdownItem],
) -> Result<Dominants> {
    scoring::build_model(strategy_name, method, categories, breakdown)
}

/// Assemble with plain JSON category values through the shared base policy.
///
/// Source CLI mapping coercion does not instantiate Category dataclasses.
/// Missing recognized keys use Category defaults; unknown keys are ignored,
/// and present values retain their JSON types at the original attribute read.
/// The caller supplies the parsed mapping. Existing typed audit points are
/// rounded by the shared owner, with no score/unit conversion or calculation.
///
/// # Errors and limitations
///
/// A present JSON category fails its scores attribute read with the original
/// type/message, projected as InternalError by the native boundary. Checked
/// construction errors propagate. Interpreter traceback transport and arbitrary
/// integer distinctions lost by a caller's JSON representation remain unclosed;
/// this API does not claim broader source CLI coercion or error parity.
pub fn build_model_from_json_categories(
    strategy_name: &str,
    method: Option<DominantMethod>,
    categories: &std::collections::BTreeMap<String, serde_json::Value>,
    breakdown: &[BreakdownItem],
) -> Result<Dominants> {
    scoring::build_json_categories(strategy_name, method, categories, breakdown)
}

// ---------------------------------------------------------------------------
// Reference tables (source `kerykeion.dominants.data`)
// ---------------------------------------------------------------------------

/// How many top-scoring planets are flagged as dominant (modern school).
pub const DOMINANT_PLANET_COUNT: usize = 3;
/// How many top entries are flagged dominant in the sign category.
pub const DOMINANT_SIGN_COUNT: usize = 3;
/// How many top entries are flagged dominant in the house category.
pub const DOMINANT_HOUSE_COUNT: usize = 3;
/// Flat weight added to the Ascendant's own sign when deriving dominant
/// signs, so the rising sign is always prominent.
pub const ASC_SIGN_BONUS: f64 = 3.0;
/// Maximum orb (degrees) within which a planet counts as angular.
pub const ANGULARITY_ORB: f64 = 15.0;
/// Points for a planet exactly conjunct the Ascendant (strongest angle).
pub const ANGULARITY_MAX_POINTS: f64 = 4.0;
/// Base scale applied to every aspect contribution.
pub const ASPECT_BASE_POINTS: f64 = 3.0;
/// Extra multiplier when one body of an aspect is a chart angle.
pub const ASPECT_TO_ANGLE_MULTIPLIER: f64 = 1.5;
/// Rulership bonuses: Ascendant ruler, MC ruler, Sun-sign ruler,
/// Moon-sign ruler, in decreasing importance.
pub const RULER_BONUS_ASC: f64 = 3.0;
/// See [`RULER_BONUS_ASC`].
pub const RULER_BONUS_MC: f64 = 2.0;
/// See [`RULER_BONUS_ASC`].
pub const RULER_BONUS_SUN_SIGN: f64 = 1.5;
/// See [`RULER_BONUS_ASC`].
pub const RULER_BONUS_MOON_SIGN: f64 = 1.0;
/// Optional Almuten bonus for the planet ruling the weekday of birth.
pub const ALMUTEN_DAY_RULER_BONUS: f64 = 7.0;

/// The seven classical planets in luminary-first order (the dignity-tally
/// candidate set; matches `dignity_data.DIGNITY_PLANETS` membership).
pub const CLASSICAL_PLANETS: [&str; 7] = [
    "Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn",
];

/// The seven classical planets in slowest-first order: the Almuten's final,
/// deterministic tie-break order (earlier wins a tie).
pub const ALMUTEN_TIEBREAK_ORDER: [&str; 7] = [
    "Saturn", "Jupiter", "Mars", "Sun", "Venus", "Mercury", "Moon",
];

/// Planetary ruler of each weekday, 0 = Sunday … 6 = Saturday.
pub const WEEKDAY_RULERS: [&str; 7] = [
    "Sun", "Moon", "Mars", "Mercury", "Jupiter", "Venus", "Saturn",
];

/// Relative strength of each of the four angles, Asc > MC > Desc > IC.
pub const ANGLE_WEIGHTS: [(&str, f64); 4] = [
    ("Ascendant", 1.00),
    ("Medium_Coeli", 0.80),
    ("Descendant", 0.60),
    ("Imum_Coeli", 0.50),
];

/// The four chart angles in engine order.
pub const ANGLE_NAMES: [&str; 4] = ["Ascendant", "Medium_Coeli", "Descendant", "Imum_Coeli"];

/// Strength of each aspect type, keyed by exact degree. Conjunction is
/// strongest, then the soft/hard majors, then the minors.
pub const ASPECT_STRENGTH: [(i32, f64); 11] = [
    (0, 1.00),
    (180, 0.85),
    (120, 0.85),
    (90, 0.60),
    (60, 0.50),
    (150, 0.30),
    (45, 0.20),
    (135, 0.20),
    (30, 0.15),
    (72, 0.15),
    (144, 0.15),
];

/// Active aspects (name + orb) fed to the single-chart engine for the modern
/// method. Orbs are deliberately generous — overall *activity* is measured,
/// not chart aspects — and each orb is also the orb-exactitude denominator.
pub const DOMINANT_ASPECTS: [(&str, f64); 11] = [
    ("conjunction", 10.0),
    ("opposition", 10.0),
    ("trine", 8.0),
    ("square", 8.0),
    ("sextile", 6.0),
    ("quincunx", 3.0),
    ("semi-sextile", 2.0),
    ("semi-square", 2.0),
    ("sesquiquadrate", 2.0),
    ("quintile", 2.0),
    ("biquintile", 2.0),
];

/// Static "speed tier" of each body: fast bodies carry more weight than slow
/// ones, so a generational Neptune-Pluto aspect counts far less than a
/// personal Moon-Mars one. A doctrinal weight on the body's nature, NOT the
/// chart's instantaneous speed (speed/retrogradation are deliberately
/// excluded from the modern scoring).
pub const PLANET_SPEED_TIER: [(&str, f64); 17] = [
    ("Moon", 1.00),
    ("Mercury", 0.90),
    ("Venus", 0.90),
    ("Sun", 0.90),
    ("Mars", 0.80),
    ("Jupiter", 0.60),
    ("Saturn", 0.55),
    ("Uranus", 0.35),
    ("Neptune", 0.30),
    ("Pluto", 0.30),
    ("Ascendant", 0.90),
    ("Medium_Coeli", 0.90),
    ("Descendant", 0.90),
    ("Imum_Coeli", 0.90),
    ("Mean_North_Lunar_Node", 0.40),
    ("True_North_Lunar_Node", 0.40),
    ("Chiron", 0.40),
];

/// Fallback speed tier for any body not listed above.
pub const PLANET_SPEED_TIER_DEFAULT: f64 = 0.30;

/// Mild essential-dignity bonus/penalty by label (modern school). The
/// planet's HIGHEST dignity supplies the bonus while detriment/fall
/// penalties apply ADDITIVELY on top, so a minor dignity never masks a
/// debility. Deliberately small so dignity never distorts the result.
pub const DIGNITY_BONUS: [(&str, f64); 8] = [
    ("Domicile", 1.00),
    ("Exaltation", 0.75),
    ("Triplicity", 0.40),
    ("Term", 0.25),
    ("Face", 0.15),
    ("Peregrine", 0.00),
    ("Detriment", -1.00),
    ("Fall", -0.75),
];

/// Ptolemaic essential-dignity points tallied over the hylegiacal places
/// (Almuten Figuris core).
pub const ESSENTIAL_DIGNITY_POINTS: [(&str, f64); 5] = [
    ("Domicile", 5.0),
    ("Exaltation", 4.0),
    ("Triplicity", 3.0),
    ("Term", 2.0),
    ("Face", 1.0),
];

/// Optional accidental-dignity points by house of residence (a common
/// traditional scheme; only with `include_accidental_dignities`).
pub const ALMUTEN_HOUSE_PLACEMENT_POINTS: [(u8, f64); 12] = [
    (1, 12.0),
    (10, 11.0),
    (7, 10.0),
    (4, 9.0),
    (11, 8.0),
    (5, 7.0),
    (2, 6.0),
    (9, 5.0),
    (8, 4.0),
    (3, 3.0),
    (12, 2.0),
    (6, 1.0),
];

/// Element names and their traditional polarities, in public table order.
pub const POLARITY_BY_ELEMENT: [(&str, &str); 4] = [
    ("Fire", "Yang"),
    ("Air", "Yang"),
    ("Earth", "Yin"),
    ("Water", "Yin"),
];

/// Lowercase distribution keys and their public element names.
pub const ELEMENT_LOWER_TO_TITLE: [(&str, &str); 4] = [
    ("fire", "Fire"),
    ("earth", "Earth"),
    ("air", "Air"),
    ("water", "Water"),
];

/// Lowercase distribution keys and their public modality names.
pub const QUALITY_LOWER_TO_TITLE: [(&str, &str); 3] = [
    ("cardinal", "Cardinal"),
    ("fixed", "Fixed"),
    ("mutable", "Mutable"),
];

/// House numbers in the eastern (Ascendant-side) half of the chart.
pub const EASTERN_HOUSES: [u8; 6] = [10, 11, 12, 1, 2, 3];

/// Quadrant names by 1-based quadrant index (houses 1-3, 4-6, 7-9, 10-12).
pub const QUADRANT_NAMES: [&str; 4] = [
    "First_Quadrant",
    "Second_Quadrant",
    "Third_Quadrant",
    "Fourth_Quadrant",
];

/// Sign to modern ruling planet(s). Differs from the traditional dignity
/// table only for Scorpio (Pluto), Aquarius (Uranus) and Pisces (Neptune);
/// kept separate so the traditional table is never polluted.
pub fn modern_rulers(sign: Sign) -> &'static [&'static str] {
    subject_fields::sign_ruler(sign)
}

/// Existing immutable modern-rulership data, without list/lookup policy.
fn modern_ruler_data(sign: Sign) -> &'static [&'static str] {
    match sign {
        Sign::Ari => &["Mars"],
        Sign::Tau => &["Venus"],
        Sign::Gem => &["Mercury"],
        Sign::Can => &["Moon"],
        Sign::Leo => &["Sun"],
        Sign::Vir => &["Mercury"],
        Sign::Lib => &["Venus"],
        Sign::Sco => &["Pluto"],
        Sign::Sag => &["Jupiter"],
        Sign::Cap => &["Saturn"],
        Sign::Aqu => &["Uranus"],
        Sign::Pis => &["Neptune"],
    }
}

/// Source spelling of an element for category names (`"Fire"`, ...).
fn element_name(element: Element) -> &'static str {
    match element {
        Element::Fire => "Fire",
        Element::Earth => "Earth",
        Element::Air => "Air",
        Element::Water => "Water",
    }
}

/// Source spelling of a modality for category names (`"Cardinal"`, ...).
fn quality_name(quality: Quality) -> &'static str {
    match quality {
        Quality::Cardinal => "Cardinal",
        Quality::Fixed => "Fixed",
        Quality::Mutable => "Mutable",
    }
}

// ---------------------------------------------------------------------------
// Pure domain helpers (source `kerykeion.dominants.utils`)
// ---------------------------------------------------------------------------

/// Zodiacal breakdown of an absolute ecliptic longitude.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZodiacPosition {
    /// Three-letter sign.
    pub sign: Sign,
    /// Sign index 0-11 (Aries = 0).
    pub sign_num: u8,
    /// Degree within the sign (0-30).
    pub position: f64,
    /// Element of the sign.
    pub element: Element,
    /// Modality of the sign.
    pub quality: Quality,
}

/// Break an ecliptic longitude in decimal degrees into a zodiac placement.
///
/// Uses the shared live/typed geometry policy. Finite inputs normalize to
/// [0, 360), folding the tiny-negative 360 edge, with no ephemeris calculation.
///
/// # Errors
///
/// NaN and infinity fail at integer conversion with InvalidConfiguration and
/// the source diagnostic; no saturated sign index or fallback placement is used.
pub fn zodiac_breakdown(degree: f64) -> Result<ZodiacPosition> {
    zodiac_geometry::zodiac_breakdown(degree)
}

/// Absolute longitudes of the four chart angles, `None` when the angle is
/// absent (e.g. a chart without a known birth time). Mirrors `angle_degrees`.
pub fn angle_degrees(subject: &Subject) -> [Option<f64>; 4] {
    subject_fields::angle_degrees(subject)
}

/// The ten planets present on the subject (Sun … Pluto), in canonical order.
///
/// Points not calculated for the chart are skipped. Mirrors
/// `scoring_planets` in `kerykeion.dominants.utils`.
pub fn scoring_planets(subject: &Subject) -> Vec<&ChartPoint> {
    subject_fields::scoring_planets(subject)
}

/// Required house cusp longitudes in decimal degrees, in first-to-twelfth order.
///
/// Reads existing native chart points through the shared reader without any
/// normalization, astronomy or optional-cusp fallback. Native Subject requires
/// its twelve house fields; the live protocol retains missing-field errors.
pub fn house_cusps(subject: &Subject) -> [f64; 12] {
    subject_fields::house_cusps(subject)
}

/// Invert immutable modern rulerships in first-appearance planet/sign order.
///
/// Lists retain repeated occurrences if the supplied protocol exposes them.
/// This typed convenience uses the existing modern data; custom live/native
/// tables are supported by the shared utility protocol without serialization.
pub fn rulers_inverse() -> Vec<(&'static str, Vec<Sign>)> {
    subject_fields::rulers_inverse()
}

/// Read an explicit modern-rulership table without changing its ordering.
/// Unknown signs return an empty list. Repeated rulers are retained.
pub fn sign_rulers_from_table(sign: &str, table: &[(String, Vec<String>)]) -> Vec<String> {
    table
        .iter()
        .find(|(key, _)| key == sign)
        .map_or_else(Vec::new, |(_, rulers)| rulers.clone())
}

/// Select present scoring-point indices in canonical Sun-to-Pluto order.
/// The boundary retains the original public point owners for projection.
pub fn scoring_point_indices(present: &[bool; 10]) -> Vec<usize> {
    present
        .iter()
        .enumerate()
        .filter_map(|(index, present)| present.then_some(index))
        .collect()
}

/// Locate a sign in an explicit insertion-ordered rulership table.
/// The boundary can retain the selected public list owner without re-reading it.
pub fn sign_ruler_index(sign: &str, names: &[String]) -> Option<usize> {
    names.iter().position(|name| name == sign)
}

/// Invert a captured rulership table in first-appearance planet/sign order.
/// The result retains repeated occurrences rather than imposing set semantics.
pub fn invert_rulers(table: &[(String, Vec<String>)]) -> Vec<(String, Vec<String>)> {
    let mut result: Vec<(String, Vec<String>)> = Vec::new();
    for (sign, rulers) in table {
        for ruler in rulers {
            if let Some((_, signs)) = result.iter_mut().find(|(name, _)| name == ruler) {
                signs.push(sign.clone());
            } else {
                result.push((ruler.clone(), vec![sign.clone()]));
            }
        }
    }
    result
}

/// Part of Fortune longitude in the subject's zodiac.
///
/// Prefers the subject's own `pars_fortunae` when present (consistent with
/// the rest of the chart, including sidereal frames); otherwise derives it
/// from the sect-sensitive lot formula — `Asc + Moon − Sun` by day,
/// `Asc + Sun − Moon` by night. Returns `None` when Ascendant/Sun/Moon are
/// unavailable. Mirrors `part_of_fortune_degree`.
pub fn part_of_fortune_degree<M>(subject: &Subject<M>) -> Option<f64> {
    zodiac_geometry::part_of_fortune_degree(subject)
}

/// Convert a raw tropical longitude into the subject's zodiac frame.
///
/// A sidereal chart measures signs from a precessed origin, so the chart's
/// ayanamsa is subtracted to align a raw longitude with the sign boundaries
/// the subject uses. Mirrors `to_subject_zodiac`.
pub fn to_subject_zodiac(tropical_degree: f64, subject: &Subject) -> f64 {
    zodiac_geometry::to_subject_zodiac(tropical_degree, subject)
}

/// Smallest separation between two ecliptic longitudes (0-180°).
#[cfg(test)]
fn angular_separation(first: f64, second: f64) -> f64 {
    scoring::modern_separation(first, second)
}

/// The `count` highest-scoring keys; keys with a non-positive score are
/// never flagged dominant, so an empty or all-zero category yields no
/// dominants. Deterministic tie-break by name. Mirrors the modern school's
/// `_top_keys`.
#[cfg(test)]
fn top_keys_positive(scores: &[(String, f64)], count: usize) -> HashSet<String> {
    scoring::modern_top(scores, count)
}

/// The `count` highest-scoring keys with a deterministic name tie-break and
/// no positivity filter. Mirrors the elemental school's `_top_keys`.
#[cfg(test)]
fn top_keys_any(scores: &[(String, f64)], count: usize) -> HashSet<String> {
    scoring::elemental_top(scores, count)
}

// ---------------------------------------------------------------------------
// Prenatal syzygy (source `prenatal_syzygy` in `kerykeion.dominants.utils`)
// ---------------------------------------------------------------------------

/// Which preceding lunation is the prenatal syzygy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyzygyKind {
    /// Preceding New Moon (birth chart is waxing).
    New,
    /// Preceding Full Moon (birth chart is waning).
    Full,
}

impl SyzygyKind {
    /// Source spelling (`"New"` / `"Full"`).
    pub fn as_str(self) -> &'static str {
        match self {
            SyzygyKind::New => "New",
            SyzygyKind::Full => "Full",
        }
    }
}

/// The prenatal syzygy: the New or Full Moon immediately before birth.
///
/// `degree` is already expressed in the subject's zodiac (tropical or
/// sidereal). Mirrors `SyzygyInfo` in `kerykeion.dominants.utils`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SyzygyInfo {
    /// Absolute ecliptic longitude of the syzygy in the subject's zodiac.
    pub degree: f64,
    /// Whether the preceding syzygy was a New or a Full Moon.
    pub kind: SyzygyKind,
    /// Julian Day (UT) of the syzygy.
    pub julian_day: f64,
}

/// Compute the prenatal syzygy — the New or Full Moon just before birth.
///
/// The most recent of the preceding New Moon and Full Moon is the syzygy:
/// a waxing chart (elongation below 180°) was most recently preceded by a
/// New Moon, otherwise by a Full Moon. The estimate from the mean daily
/// elongation is refined by bisection over a tight ±3-day bracket, where
/// the elongation is monotonic (60 iterations, stopping below 1e-7 day),
/// because a plain bracketless search over a wide window is unreliable on
/// the sawtooth elongation.
///
/// The significant degree follows tradition: for a New Moon it is the
/// conjunction degree (the Sun's longitude, equal to the Moon's); for a
/// Full Moon it is the longitude of the luminary *above the horizon* at
/// birth — the Sun for a day chart, the Moon for a night chart. The result
/// is expressed in the subject's own zodiac so sign lookups stay consistent
/// for sidereal charts.
///
/// All provider failures, including refinement reads, return None: the place
/// is optional. The shared native policy performs the original estimate,
/// session/error boundary and final selection; the typed adapter supplies the
/// explicit neutral backend instead of process-global Python state.
///
/// Units: input/output longitudes in degrees, Julian Day in days (UT). The
/// typed Subject has a required birth JD and fixed model/service declarations;
/// arbitrary live callback errors remain available through the generic policy.
pub fn prenatal_syzygy<B: PositionService + ?Sized>(
    backend: &B,
    subject: &Subject,
) -> Option<SyzygyInfo> {
    prenatal_lunation::prenatal(backend, subject)
}

/// Refine the same optional place through a captured typed Sun/Moon reader.
///
/// The reader accepts UT Julian days and returns tropical longitudes in
/// degrees. This is the documented ephemeris extension boundary; estimate,
/// bisection, sect and zodiac conversion remain in the native algorithm.
///
/// # Errors
///
/// Propagates the original reader error to the caller's optional-place/logging
/// boundary without substituting another backend.
pub fn prenatal_syzygy_with_reader(
    subject: &Subject,
    read: impl FnMut(f64) -> Result<(f64, f64)>,
) -> Result<SyzygyInfo> {
    prenatal_lunation::search(
        subject.julian_day,
        subject.is_diurnal,
        subject.zodiac_type,
        subject.ayanamsa_value,
        read,
    )
}

/// Refine the same prenatal place from captured scalar subject fields.
///
/// The birth instant is UT Julian days; the optional ayanamsa is degrees.
/// The reader supplies tropical Sun/Moon longitudes in degrees. Bindings use
/// this entry to read each required public field only once.
///
/// # Errors
///
/// Preserves the reader's error without selecting a replacement provider.
pub fn prenatal_syzygy_from_fields(
    birth_jd: f64,
    is_diurnal: Option<bool>,
    zodiac: ZodiacType,
    ayanamsa: Option<f64>,
    read: impl FnMut(f64) -> Result<(f64, f64)>,
) -> Result<SyzygyInfo> {
    prenatal_lunation::search(birth_jd, is_diurnal, zodiac, ayanamsa, read)
}

/// Refine the prenatal syzygy using the configured backend's tropical Sun
/// and Moon longitudes, in that order at each UT Julian day.
///
/// Preserves the speed-enabled request used by the public ephemeris seam.
/// Applies the supplied ayanamsa in degrees only to the final longitude.
///
/// # Errors
///
/// Returns the first position failure so the caller can report the optional
/// place as absent through its own diagnostics.
pub fn prenatal_syzygy_with_backend<B: PositionService + ?Sized>(
    backend: &B,
    birth_jd: f64,
    is_diurnal: Option<bool>,
    zodiac: ZodiacType,
    ayanamsa: Option<f64>,
) -> Result<SyzygyInfo> {
    prenatal_lunation::search_with_backend(backend, birth_jd, is_diurnal, zodiac, ayanamsa)
}

// ---------------------------------------------------------------------------
// Elemental school
// ---------------------------------------------------------------------------

/// Dominant element and modality by weighted (or pure) count.
///
/// Tallies the chart's points per element (Fire/Earth/Air/Water) and per
/// modality (Cardinal/Fixed/Mutable), then takes the heaviest of each. The
/// counting is delegated to the library's existing
/// [`crate::subjects::chart_data::calculate_element_points`] / [`crate::subjects::chart_data::calculate_quality_points`] so the
/// numbers match the element/quality distributions shown elsewhere (charts,
/// reports), including the `"weighted"` vs `"pure_count"` methods and
/// per-point weight overrides. Populates the `elements`, `qualities` and
/// `polarities` categories; every other category stays empty.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::analysis::dominants::{DominantsConfig, DominantMethod, DominantsFactory, DominantSelection};
/// use kerykeion_core::foundation::models::Subject;
///
/// # fn run(subject: &Subject) -> kerykeion_core::Result<()> {
/// let dominants = DominantsFactory::from_subject(
///     subject,
///     DominantSelection::Method(DominantMethod::Elemental),
///     &DominantsConfig::new(),
///     None,
/// )?;
/// assert!(dominants.dominant_element.is_some());
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct ElementalBalanceStrategy;

impl ElementalBalanceStrategy {
    /// School identifier.
    pub const NAME: &'static str = "elemental";

    /// Tally raw point weights by element/modality and select their heaviest names.
    ///
    /// Borrows current subject/config fields through the shared Elemental policy,
    /// then the existing counting, negative/name sorting, ranking and canonical
    /// model owners. Explicit empty point lists remain empty restrictions; raw
    /// point-weight units are retained before shared percentages/rounding.
    /// Checked percentage capacity/nonfinite and canonical literal failures
    /// propagate as existing native Result errors. Legacy infallible projections
    /// and arbitrary live Python protocols are not implied by this typed API.
    pub fn compute_with(&self, subject: &Subject, config: &DominantsConfig) -> Result<Dominants> {
        scoring::elemental_compute(subject, config)
    }
}

impl DominantStrategy for ElementalBalanceStrategy {
    /// School identifier (`"elemental"`).
    fn name(&self) -> &str {
        Self::NAME
    }

    /// See [`ElementalBalanceStrategy::compute_with`].
    fn compute(&self, subject: &Subject, config: &DominantsConfig) -> Result<Dominants> {
        self.compute_with(subject, config)
    }
}

// ---------------------------------------------------------------------------
// Almuten Figuris school
// ---------------------------------------------------------------------------

/// The traditional Lord of the Geniture.
///
/// For each of the five *hylegiacal places* — the degrees of the Sun, the
/// Moon, the Ascendant, the Part of Fortune and the prenatal Syzygy — every
/// classical planet earns Ptolemaic essential-dignity points (Domicile 5,
/// Exaltation 4, Triplicity 3 by sect, Term 2, Face 1); the highest total
/// wins. An optional accidental-dignity layer (house placement, weekday
/// ruler) can be added on request. Populates the `planets` category (all
/// seven classical planets) and, for convenience, the winner's sign /
/// element / modality / house as single-entry categories; modern points and
/// the polarity/hemisphere/quadrant categories stay empty.
///
/// Note: the technique is traditionally **tropical**. For a sidereal subject
/// the dignities are tallied on the sidereal signs the points fall in:
/// internally consistent and deterministic, but departing from classical
/// practice.
///
/// Reference: the kerykeion.net "The Almuten Figuris" write-up; the dignity
/// tables themselves are reused verbatim from [`crate::analysis::dignities`], so this
/// school stays consistent with the rest of the library's traditional
/// astrology.
#[derive(Debug, Clone, Copy, Default)]
pub struct AlmutenFigurisStrategy;

impl AlmutenFigurisStrategy {
    /// School identifier.
    pub const NAME: &'static str = "almuten_figuris";

    /// Tally essential (and optionally accidental) dignities and rank planets.
    ///
    /// `syzygy` is the chart's prenatal syzygy (see [`prenatal_syzygy`]);
    /// pass `None` when it is unavailable — the tally then runs over the
    /// remaining places, as the source does when its own syzygy search
    /// fails. Every other place comes from the subject itself.
    pub fn compute_with(
        &self,
        subject: &Subject,
        config: &DominantsConfig,
        syzygy: Option<&SyzygyInfo>,
    ) -> Result<Dominants> {
        scoring::almuten_compute(subject, config, syzygy)
    }
}

impl DominantStrategy for AlmutenFigurisStrategy {
    /// School identifier (`"almuten_figuris"`).
    fn name(&self) -> &str {
        Self::NAME
    }

    /// Runs the tally without the Syzygy place; prefer
    /// [`AlmutenFigurisStrategy::compute_with`] with [`prenatal_syzygy`]
    /// output for source parity.
    fn compute(&self, subject: &Subject, config: &DominantsConfig) -> Result<Dominants> {
        self.compute_with(subject, config, None)
    }
}

/// Available hylegiacal places as (name, zodiac position).
///
/// Places whose point is absent (no Ascendant, no resolvable syzygy) are
/// omitted, so the tally runs over whatever is available. Decimal-degree
/// placements are checked in source Sun/Moon/Ascendant/Fortune/Syzygy order;
/// a nonfinite longitude fails integer conversion instead of becoming Aries.
#[cfg(test)]
fn collect_places(
    subject: &Subject,
    syzygy: Option<&SyzygyInfo>,
) -> Result<Vec<(String, ZodiacPosition)>> {
    scoring::almuten_places(subject, syzygy)
}

/// Ordered five-dignity canonical ruler lists, with absent rulers as None.
#[cfg(test)]
type DignityHolders = Vec<(&'static str, Vec<Option<&'static str>>)>;

/// Which planet holds each essential dignity at one degree.
///
/// Returns dignity name to holding planet(s); unknown holders surface as
/// `None` entries the tally skips (e.g. Taurus has no exaltation). Current sect
/// keys use shared table lookup; inherited nonfinite term floor failures propagate
/// through this checked Result to the existing consumer. No legacy saturation.
#[cfg(test)]
fn dignity_holders(position: &ZodiacPosition, sect: &str) -> Result<DignityHolders> {
    scoring::almuten_holders(position, sect)
}

/// Add the optional accidental-dignity layer in place: points for the house
/// each classical planet occupies, plus a bonus for the planet ruling the
/// weekday of birth.
///
/// The weekday follows the LOCAL civil date at the birthplace, not the UT
/// date (the UT-based Julian Day flips the weekday at UT midnight). The JD
/// method remains as a fallback for charts whose local date fields cannot
/// form a civil date (e.g. BCE years). Deliberate simplification, ported
/// from the source: the day boundary is civil midnight, not local sunrise
/// as in the strict planetary-day tradition.
#[cfg(test)]
fn add_accidental_dignities(
    subject: &Subject,
    accidental: &mut HashMap<&str, f64>,
    breakdown: &mut Vec<BreakdownItem>,
    include_breakdown: bool,
) -> Result<()> {
    scoring::almuten_accidental(subject, accidental, breakdown, include_breakdown)
}

/// Checked weekday projection used by focused tests of the shared policy.
///
/// Production accidental scoring invokes the same weekday owner while retaining
/// its local date/JD operands through bonus/audit completion. This projection
/// has no second calendar/fallback algorithm; nonfinite int failures propagate.
#[cfg(test)]
fn birth_weekday_index(subject: &Subject) -> Result<Option<usize>> {
    scoring::almuten_weekday(subject)
}

/// All planets in Almuten order (winner first).
///
/// Tie-break order: higher total, then higher essential-only subtotal, then
/// more rulership-grade dignities (domicile/exaltation), then the
/// traditional planetary order (Saturn to Moon). The full ordering (not just
/// the winner) is returned so the ranked `planets` category breaks
/// equal-total ties by this same key, keeping rank 1 == the Almuten. The shared
/// owner eagerly reads all key components and propagates checked missing-key
/// errors through the existing Result consumer.
#[cfg(test)]
fn resolve_ranking(
    totals: &HashMap<&str, f64>,
    essential: &HashMap<&str, f64>,
    major_count: &HashMap<&str, u32>,
) -> Result<Vec<&'static str>> {
    scoring::almuten_ranking(totals, essential, major_count)
}

/// Populate sign/element/quality/house categories from the winner's point.
///
/// Lets the convenience `dominant_sign` / `dominant_element` /
/// `dominant_quality` / `dominant_house` fields reflect where the Almuten
/// sits, without claiming a full ranking the technique does not produce. Uses
/// the existing full subject-point catalog and shared constructor/read policy;
/// compatible Result consumers propagate any canonical primitive failure.
#[cfg(test)]
fn fill_winner_placement(
    subject: &Subject,
    winner: &str,
    winner_score: f64,
    categories: &mut HashMap<String, Category>,
) -> Result<()> {
    scoring::almuten_placement(subject, winner, winner_score, categories)
}

// ---------------------------------------------------------------------------
// Modern school
// ---------------------------------------------------------------------------

/// Modern weighted dominants (Astrotheme-style).
///
/// Each planet accumulates a strength score from four parameters, and the
/// chart's dominant signs, houses, elements, modes, polarity, hemispheres
/// and quadrants are then derived from those planetary scores:
///
/// 1. **Angularity** — proximity to the four angles (Asc > MC > Desc > IC),
///    within a 15° orb, fading linearly to zero at the edge.
/// 2. **Aspect activity** — every aspect the planet makes, weighted by
///    aspect type, orb exactitude (tighter = stronger) and a static speed
///    tier; aspects to an angle are emphasised.
/// 3. **Essential dignity** — a deliberately mild bonus for the planet's
///    highest dignity, with detriment/fall penalties applied additively so
///    a minor dignity never masks a debility.
/// 4. **Rulership** — a bonus for ruling the Ascendant (largest), the MC,
///    the Sun sign and the Moon sign.
///
/// Speed and retrogradation are deliberately **excluded**, as in the
/// documented method. The exact point values the method is calibrated from
/// are proprietary; the constants here are the source's transparent,
/// tunable approximation of the documented behaviour.
#[derive(Debug, Clone, Copy, Default)]
pub struct ModernDominantStrategy;

impl ModernDominantStrategy {
    /// School identifier.
    pub const NAME: &'static str = "modern";

    /// Score current planets and derive all categories through shared orchestration.
    ///
    /// Angularity/activity/dignity/rulership precede left-associated totals and
    /// ordered category assembly; scoring units and canonical model fields are
    /// unchanged. Existing aspect, checked dignity, percentage and literal
    /// errors propagate via Result. Typed HashSet iteration retains its legacy
    /// representation; equivalence to arbitrary Python hash seeds is not claimed.
    pub fn compute_with(&self, subject: &Subject, config: &DominantsConfig) -> Result<Dominants> {
        scoring::modern_compute(subject, config)
    }
}

impl DominantStrategy for ModernDominantStrategy {
    /// School identifier (`"modern"`).
    fn name(&self) -> &str {
        Self::NAME
    }

    /// See [`ModernDominantStrategy::compute_with`].
    fn compute(&self, subject: &Subject, config: &DominantsConfig) -> Result<Dominants> {
        self.compute_with(subject, config)
    }
}

/// Score each planet by its proximity to the four angles.
///
/// The contribution from an angle is [`ANGULARITY_MAX_POINTS`] scaled by the
/// angle's weight and by a linear orb falloff (full strength at exact
/// conjunction, zero at [`ANGULARITY_ORB`]); contributions from all angles
/// sum.
#[cfg(test)]
fn angularity_scores(
    planets: &[&ChartPoint],
    angles: &[Option<f64>; 4],
    breakdown: &mut Vec<BreakdownItem>,
    include_breakdown: bool,
) -> HashMap<String, f64> {
    scoring::modern_angularity(planets, angles, breakdown, include_breakdown)
}

/// Apply a small bonus/penalty for each planet's essential dignity.
///
/// The planet's *highest* dignity supplies the bonus, and the detriment/fall
/// penalties apply additively on top, straight from the dignity tables.
/// Dignities and debilities are independent, so a minor dignity never masks
/// a debility: Mars at 28° Libra sits in its own Egyptian term AND in
/// detriment, scoring 0.25 − 1.00 = −0.75.
#[cfg(test)]
fn dignity_scores(
    subject: &Subject,
    planets: &[&ChartPoint],
    breakdown: &mut Vec<BreakdownItem>,
    include_breakdown: bool,
) -> Result<HashMap<String, f64>> {
    scoring::modern_dignity(subject, planets, breakdown, include_breakdown)
}

/// Bonus the rulers of the Ascendant, MC, Sun sign and Moon sign (modern
/// rulerships), in decreasing importance.
#[cfg(test)]
fn rulership_scores(
    subject: &Subject,
    planet_names: &[String],
    breakdown: &mut Vec<BreakdownItem>,
    include_breakdown: bool,
) -> HashMap<String, f64> {
    scoring::modern_rulership(subject, planet_names, breakdown, include_breakdown)
}

/// Derive dominant signs from occupancy, the Ascendant, and rulership.
///
/// A sign accrues weight from the scores of the planets occupying it, a flat
/// bonus for the rising sign, and the scores of the dominant planets that
/// rule it (modern rulerships).
#[cfg(test)]
fn sign_category(
    subject: &Subject,
    planets: &[&ChartPoint],
    totals: &[(String, f64)],
    dominant_planets: &HashSet<String>,
) -> Category {
    scoring::modern_derived(subject, planets, totals, dominant_planets, false)
}

/// Score-weighted element tally (each planet's element gains its score).
#[cfg(test)]
fn element_category(planets: &[&ChartPoint], totals: &[(String, f64)]) -> Category {
    scoring::modern_category(planets, totals, 0)
}

/// Score-weighted modality tally (each planet's modality gains its score).
#[cfg(test)]
fn quality_category(planets: &[&ChartPoint], totals: &[(String, f64)]) -> Category {
    scoring::modern_category(planets, totals, 1)
}

/// Yang (Fire+Air) vs Yin (Earth+Water), score-weighted.
#[cfg(test)]
fn polarity_category(planets: &[&ChartPoint], totals: &[(String, f64)]) -> Category {
    scoring::modern_category(planets, totals, 2)
}

/// North/South (below/above horizon) and East/West, score-weighted.
///
/// Houses 1-6 are the Northern (below-horizon) hemisphere and 7-12 the
/// Southern; houses 10-3 are the Eastern (Ascendant-side) hemisphere and 4-9
/// the Western. The winner of each independent axis is flagged dominant.
#[cfg(test)]
fn hemisphere_category(planets: &[&ChartPoint], totals: &[(String, f64)]) -> Category {
    scoring::modern_category(planets, totals, 3)
}

/// Score-weighted distribution across the four quadrants (houses 1-3, …).
#[cfg(test)]
fn quadrant_category(planets: &[&ChartPoint], totals: &[(String, f64)]) -> Category {
    scoring::modern_category(planets, totals, 4)
}

// ---------------------------------------------------------------------------
// Dominants factory (source `kerykeion.dominants.factory`)
// ---------------------------------------------------------------------------

/// Compute the dominants of a chart with a built-in or custom school.
///
/// The one entry point users touch. It resolves which school runs — a
/// built-in method selected by [`DominantSelection::Method`] or a
/// user-supplied [`DominantStrategy`] — and returns a [`Dominants`].
///
/// Built-in schools are stateless values; a custom school needs no
/// registration:
///
/// ```rust
/// use kerykeion_core::analysis::dominants::{DominantStrategy, DominantsConfig, DominantsFactory, DominantSelection};
/// use kerykeion_core::foundation::models::Subject;
///
/// struct MySchool;
///
/// impl DominantStrategy for MySchool {
///     fn name(&self) -> &str { "my_school" }
///
///     fn compute(
///         &self,
///         _subject: &Subject,
///         _config: &DominantsConfig,
///     ) -> kerykeion_core::Result<kerykeion_core::analysis::dominants::Dominants> {
///         Ok(kerykeion_core::analysis::dominants::build_model(
///             "my_school",
///             None,
///             &std::collections::HashMap::new(),
///             &[],
///         ).unwrap())
///     }
/// }
///
/// # fn run(subject: &Subject) -> kerykeion_core::Result<()> {
/// let result = DominantsFactory::from_subject(
///     subject,
///     DominantSelection::Custom(&MySchool),
///     &DominantsConfig::new(),
///     None,
/// )?;
/// assert_eq!(result.strategy_name, "my_school");
/// assert_eq!(result.method, None);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct DominantsFactory;

impl DominantsFactory {
    /// Compute the dominants of an already-calculated subject.
    ///
    /// `syzygy` feeds the Almuten Figuris' fifth hylegiacal place: pass the
    /// output of [`prenatal_syzygy`] for source parity, or `None` to run the
    /// tally over the remaining places (the other schools ignore it, as do
    /// custom strategies, whose contract takes no syzygy).
    ///
    /// # Errors
    ///
    /// Propagates the strategy's errors (missing chart data, unusable
    /// options, aspect-engine failures).
    pub fn from_subject(
        subject: &Subject,
        strategy: DominantSelection<'_>,
        config: &DominantsConfig,
        syzygy: Option<&SyzygyInfo>,
    ) -> Result<Dominants> {
        strategy::from_subject(subject, strategy, config, syzygy)
    }

    /// Compute with one captured set of public application weights.
    ///
    /// The subject, configuration and optional prenatal place are already
    /// typed. Mutable settings are captured by the caller before this entry.
    /// All scoring, ranking and model validation stays in the same kernels.
    ///
    /// # Errors
    ///
    /// Returns the same checked scoring, aspect and model errors as
    /// [`Self::from_subject`]. No partial result is returned.
    pub fn from_subject_with_settings(
        subject: &Subject,
        method: DominantMethod,
        config: &DominantsConfig,
        syzygy: Option<&SyzygyInfo>,
        settings: &DominantsSettings,
    ) -> Result<Dominants> {
        match method {
            DominantMethod::Modern => scoring::modern_with(subject, config, settings),
            DominantMethod::Elemental => scoring::elemental_with(subject, config, settings),
            DominantMethod::AlmutenFiguris => {
                scoring::almuten_with(subject, config, syzygy, settings)
            }
        }
    }

    /// Build a subject from birth data, then compute its dominants.
    ///
    /// A thin convenience over [`DominantsFactory::from_subject`]: the birth
    /// data is cast through `backend`, the prenatal syzygy is resolved with
    /// the same backend, and the chosen school runs over the result. Custom
    /// strategies run without the syzygy, per their contract.
    ///
    /// Birth-data options that the source factory forwards as subject
    /// keywords (`city`, `nation`, `online`, `zodiac_type`, ...) travel here
    /// inside `data` (see [`BirthData`]).
    ///
    /// # Errors
    ///
    /// Propagates subject-creation failures (unknown timezone, invalid
    /// coordinates, required ephemeris failures) and strategy errors. A
    /// backend that cannot serve Sun/Moon at the birth instant does not fail
    /// here: the Almuten then tallies the remaining places.
    pub fn from_birth_data<B: EphemerisBackend + ?Sized>(
        backend: &B,
        data: &BirthData,
        strategy: DominantSelection<'_>,
        config: &DominantsConfig,
    ) -> Result<Dominants> {
        let subject = create_subject(backend, data)?;
        let syzygy = if matches!(
            &strategy,
            DominantSelection::Method(DominantMethod::AlmutenFiguris)
        ) {
            prenatal_syzygy(backend, &subject)
        } else {
            None
        };
        Self::from_subject(&subject, strategy, config, syzygy.as_ref())
    }

    /// Names of the built-in methods in sorted order.
    pub fn available_methods() -> [&'static str; 3] {
        DominantMethod::available()
    }
}

// ---------------------------------------------------------------------------
// Unit tests (focused, backend-independent)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configuration_default_uses_source_planet_count() {
        assert_eq!(DominantsConfig::default(), DominantsConfig::new());
        assert_eq!(
            DominantsConfig::default().dominant_planet_count,
            DOMINANT_PLANET_COUNT
        );
    }

    fn category_of(pairs: &[(&str, f64)], dominant: &[&str]) -> Category {
        Category {
            scores: pairs.iter().map(|(n, v)| (n.to_string(), *v)).collect(),
            dominant: dominant.iter().map(|n| n.to_string()).collect(),
            tiebreak_order: None,
        }
    }

    #[test]
    fn rank_orders_by_score_then_name() {
        let ranked = rank_category(&category_of(
            &[("Mars", 5.0), ("Sun", 8.0), ("Moon", 5.0)],
            &["Sun"],
        ))
        .unwrap();
        assert_eq!(ranked[0].name, "Sun");
        // Equal scores break alphabetically: "Mars" before "Moon".
        assert_eq!(ranked[1].name, "Mars");
        assert_eq!(ranked[2].name, "Moon");
        assert_eq!((ranked[0].rank, ranked[1].rank, ranked[2].rank), (1, 2, 3));
        assert!(ranked[0].is_dominant);
        assert!(!ranked[1].is_dominant);
    }

    #[test]
    fn rank_percentages_sum_to_100_and_ignore_negatives() {
        let ranked = rank_category(&category_of(
            &[("Sun", 3.0), ("Moon", 1.0), ("Mars", -5.0)],
            &["Sun"],
        ))
        .unwrap();
        let total: f64 = ranked.iter().map(|entry| entry.percentage).sum();
        assert!((total - 100.0).abs() < 1e-9);
        // 3:1 split over the non-negative part: 75 / 25 / 0.
        let by_name: HashMap<&str, f64> = ranked
            .iter()
            .map(|entry| (entry.name.as_str(), entry.percentage))
            .collect();
        assert_eq!(
            (by_name["Sun"], by_name["Moon"], by_name["Mars"]),
            (75.0, 25.0, 0.0)
        );
        // Scores round to 4 decimals.
        assert_eq!(ranked[0].score, 3.0);
    }

    #[test]
    fn rank_empty_category_yields_no_entries() {
        assert!(rank_category(&Category::default()).unwrap().is_empty());
    }

    #[test]
    fn rank_honours_explicit_tiebreak_order() {
        let category = Category {
            scores: vec![("Moon".to_owned(), 10.0), ("Saturn".to_owned(), 10.0)],
            dominant: HashSet::from(["Saturn".to_owned()]),
            tiebreak_order: Some(
                ALMUTEN_TIEBREAK_ORDER
                    .iter()
                    .map(|p| p.to_string())
                    .collect(),
            ),
        };
        let ranked = rank_category(&category).unwrap();
        // Saturn precedes Moon in the traditional order despite the alphabet.
        assert_eq!(ranked[0].name, "Saturn");
        assert_eq!(ranked[1].name, "Moon");
    }

    #[test]
    fn winner_prefers_dominant_flag_then_top_rank() {
        let flagged =
            rank_category(&category_of(&[("Sun", 1.0), ("Moon", 9.0)], &["Sun"])).unwrap();
        assert_eq!(category_winner(&flagged).as_deref(), Some("Sun"));
        let unflagged = rank_category(&category_of(&[("Sun", 1.0), ("Moon", 9.0)], &[])).unwrap();
        assert_eq!(category_winner(&unflagged).as_deref(), Some("Moon"));
        assert_eq!(category_winner(&[]), None);
    }

    #[test]
    fn zodiac_breakdown_wraps_and_folds_360_edge() {
        let wrapped = zodiac_breakdown(-0.5).unwrap();
        assert_eq!((wrapped.sign, wrapped.sign_num), (Sign::Pis, 11));
        assert_eq!(zodiac_breakdown(360.0).unwrap().sign_num, 0);
        let interior = zodiac_breakdown(100.0).unwrap();
        assert_eq!(
            (
                interior.sign,
                interior.position,
                interior.element,
                interior.quality
            ),
            (Sign::Can, 10.0, Element::Water, Quality::Cardinal)
        );
    }

    #[test]
    fn checked_geometry_preserves_edges_and_reports_nonfinite_conversion() {
        for degree in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                zodiac_breakdown(degree),
                Err(KerykeionError::InvalidConfiguration(
                    "cannot convert float NaN to integer".into()
                ))
            );
        }
        for degree in [-0.0, -360.0, -1e-15] {
            let position = zodiac_breakdown(degree).unwrap();
            assert_eq!(position.position.to_bits(), 0.0_f64.to_bits());
            assert_eq!(position.sign_num, 0);
        }
        assert_eq!(zodiac_breakdown(30.0_f64.next_down()).unwrap().sign_num, 0);
        assert_eq!(zodiac_breakdown(30.0).unwrap().sign_num, 1);
        assert_eq!(
            zodiac_breakdown(360.0_f64.next_down()).unwrap().sign_num,
            11
        );
    }

    #[test]
    fn shared_geometry_fortune_and_frame_keep_source_zero_and_nonfinite_results() {
        let mut subject = subject_with_date(1990, 1, 1, 2_447_892.5);
        subject.ascendant = Some(subject.first_house.clone());
        subject.sun = Some(subject.first_house.clone());
        subject.moon = Some(subject.first_house.clone());
        subject.ascendant.as_mut().unwrap().abs_pos = -0.0;
        for sect in [Some(true), Some(false), None] {
            subject.is_diurnal = sect;
            assert_eq!(
                part_of_fortune_degree(&subject).unwrap().to_bits(),
                0.0_f64.to_bits()
            );
        }
        subject.pars_fortunae = Some(subject.first_house.clone());
        subject.pars_fortunae.as_mut().unwrap().abs_pos = -0.0;
        assert_eq!(
            part_of_fortune_degree(&subject).unwrap().to_bits(),
            (-0.0_f64).to_bits()
        );
        subject.pars_fortunae = None;
        subject.moon.as_mut().unwrap().abs_pos = f64::INFINITY;
        assert!(part_of_fortune_degree(&subject).unwrap().is_nan());
        subject.zodiac_type = ZodiacType::Sidereal;
        for offset in [None, Some(0.0), Some(-0.0)] {
            subject.ayanamsa_value = offset;
            assert_eq!(
                to_subject_zodiac(-0.0, &subject).to_bits(),
                0.0_f64.to_bits()
            );
            assert_eq!(to_subject_zodiac(-1e-15, &subject), 360.0);
        }
        subject.ayanamsa_value = Some(24.0);
        assert_eq!(to_subject_zodiac(10.0, &subject), 346.0);
        assert!(to_subject_zodiac(f64::INFINITY, &subject).is_nan());
    }

    #[test]
    fn almuten_result_consumer_propagates_checked_invalid_placement() {
        let mut subject = subject_with_date(1990, 1, 1, 2_447_892.5);
        subject.sun = Some(subject.first_house.clone());
        subject.sun.as_mut().unwrap().abs_pos = f64::NAN;
        assert_eq!(
            AlmutenFigurisStrategy.compute_with(&subject, &DominantsConfig::default(), None),
            Err(KerykeionError::InvalidConfiguration(
                "cannot convert float NaN to integer".into()
            ))
        );
    }

    #[test]
    fn weekday_checked_nonfinite_jd_propagates_int_error() {
        let mut subject = subject_with_date(0, 1, 1, 0.0);
        subject.julian_day = f64::NAN;
        assert_eq!(
            birth_weekday_index(&subject),
            Err(KerykeionError::InvalidConfiguration(
                "cannot convert float NaN to integer".into()
            ))
        );
        subject.julian_day = f64::INFINITY;
        assert_eq!(
            birth_weekday_index(&subject),
            Err(KerykeionError::InvalidConfiguration(
                "cannot convert float infinity to integer".into()
            ))
        );
        assert_eq!(
            AlmutenFigurisStrategy.compute_with(
                &subject,
                &DominantsConfig {
                    include_accidental_dignities: true,
                    ..Default::default()
                },
                None,
            ),
            Err(KerykeionError::InvalidConfiguration(
                "cannot convert float infinity to integer".into()
            ))
        );
    }

    #[test]
    fn angular_separation_spans_the_seam() {
        assert!((angular_separation(359.0, 1.0) - 2.0).abs() < 1e-12);
        assert!((angular_separation(10.0, 190.0) - 180.0).abs() < 1e-12);
    }

    #[test]
    fn modern_top_keys_reject_non_positive_scores() {
        let scores: Vec<(String, f64)> = vec![("Sun".to_owned(), 0.0), ("Moon".to_owned(), -2.0)];
        assert!(top_keys_positive(&scores, 3).is_empty());
        // The elemental variant flags the heaviest entry regardless.
        assert_eq!(top_keys_any(&scores, 1), HashSet::from(["Sun".to_owned()]));
    }

    #[test]
    fn almuten_collector_shared_order_explicit_syzygy_and_checked_failure() {
        let mut subject = subject_with_date(2000, 1, 1, 2_451_544.5);
        let mut point = subject.first_house.clone();
        point.abs_pos = 12.0;
        subject.sun = Some(point.clone());
        point.abs_pos = 48.0;
        subject.moon = Some(point.clone());
        point.abs_pos = 93.0;
        subject.ascendant = Some(point.clone());
        point.abs_pos = 150.0;
        subject.pars_fortunae = Some(point);
        let syzygy = SyzygyInfo {
            degree: 210.0,
            kind: SyzygyKind::Full,
            julian_day: 2_451_530.0,
        };
        let places = collect_places(&subject, Some(&syzygy)).unwrap();
        assert_eq!(
            places
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["Sun", "Moon", "Ascendant", "Pars_Fortunae", "Syzygy"]
        );
        assert_eq!(places[0].1.sign, Sign::Ari);
        assert_eq!(places[4].1.sign, Sign::Sco);
        assert_eq!(collect_places(&subject, None).unwrap().len(), 4);
        subject.sun.as_mut().unwrap().abs_pos = f64::NAN;
        assert_eq!(
            collect_places(&subject, Some(&syzygy)),
            Err(KerykeionError::InvalidConfiguration(
                "cannot convert float NaN to integer".into()
            ))
        );
        assert!(
            AlmutenFigurisStrategy
                .compute_with(&subject, &DominantsConfig::default(), Some(&syzygy))
                .is_err()
        );
    }

    #[test]
    fn almuten_compute_shared_flow_keeps_explicit_syzygy_and_source_categories() {
        let mut subject = subject_with_date(2000, 1, 1, 2451544.5);
        let config = DominantsConfig::default();
        let empty = AlmutenFigurisStrategy
            .compute_with(&subject, &config, None)
            .unwrap();
        assert_eq!(empty.planets.len(), CLASSICAL_PLANETS.len());
        assert_eq!(empty.dominant_planet.as_deref(), Some("Saturn"));
        let syzygy = SyzygyInfo {
            degree: 15.0,
            julian_day: 2451544.0,
            kind: SyzygyKind::New,
        };
        for diurnal in [Some(false), Some(true), None] {
            for zodiac in [ZodiacType::Tropical, ZodiacType::Sidereal] {
                subject.is_diurnal = diurnal;
                subject.zodiac_type = zodiac;
                for audit in [false, true] {
                    let result = AlmutenFigurisStrategy
                        .compute_with(
                            &subject,
                            &DominantsConfig {
                                include_score_breakdown: audit,
                                ..Default::default()
                            },
                            Some(&syzygy),
                        )
                        .unwrap();
                    let winner = if diurnal == Some(false) {
                        "Mars"
                    } else {
                        "Sun"
                    };
                    assert_eq!(result.dominant_planet.as_deref(), Some(winner));
                    assert_eq!(result.planets[0].name, winner);
                    assert_eq!(result.score_breakdown.len(), if audit { 5 } else { 0 });
                    assert!(result.signs.is_empty());
                    assert!(result.houses.is_empty());
                }
            }
        }
    }

    #[test]
    fn shared_factory_preserves_custom_borrows_and_checked_errors() {
        struct Custom<'a> {
            subject: &'a Subject,
            config: &'a DominantsConfig,
            calls: std::cell::Cell<usize>,
        }
        impl DominantStrategy for Custom<'_> {
            fn name(&self) -> &str {
                "custom"
            }
            fn compute(&self, subject: &Subject, config: &DominantsConfig) -> Result<Dominants> {
                assert!(std::ptr::eq(subject, self.subject));
                assert!(std::ptr::eq(config, self.config));
                let calls = self.calls.get();
                self.calls.set(calls + 1);
                if calls != 0 {
                    return Err(KerykeionError::InvalidConfiguration(
                        "caller failure".into(),
                    ));
                }
                build_model("custom", None, &HashMap::new(), &[])
            }
        }
        let subject = subject_with_date(2000, 1, 1, 2451544.5);
        let config = DominantsConfig::new();
        let strategy = Custom {
            subject: &subject,
            config: &config,
            calls: std::cell::Cell::new(0),
        };
        let result = DominantsFactory::from_subject(
            &subject,
            DominantSelection::Custom(&strategy),
            &config,
            None,
        )
        .unwrap();
        assert_eq!(result.strategy_name, "custom");
        assert!(matches!(DominantsFactory::from_subject(
            &subject, DominantSelection::Custom(&strategy), &config, None,
        ), Err(KerykeionError::InvalidConfiguration(message)) if message == "caller failure"));
        assert_eq!(strategy.calls.get(), 2);
        for method in [
            DominantMethod::Modern,
            DominantMethod::AlmutenFiguris,
            DominantMethod::Elemental,
        ] {
            let result = DominantsFactory::from_subject(
                &subject,
                DominantSelection::Method(method),
                &config,
                None,
            )
            .unwrap();
            assert_eq!(result.method, Some(method));
        }
    }

    #[test]
    fn almuten_accidental_shared_adapter_updates_borrowed_targets() {
        let mut subject = subject_with_date(2000, 1, 1, 2451544.5);
        let mut sun = subject.first_house.clone();
        sun.name = "Sun".into();
        sun.house = Some(crate::foundation::enums::HouseName::FirstHouse);
        subject.sun = Some(sun);
        let mut scores = CLASSICAL_PLANETS.iter().map(|name| (*name, 0.0)).collect();
        let mut audit = Vec::new();
        add_accidental_dignities(&subject, &mut scores, &mut audit, true).unwrap();
        assert!(scores["Sun"] > 0.0);
        assert!(!audit.is_empty());
    }

    #[test]
    fn almuten_ranking_uses_full_tiebreak_chain() {
        let totals: HashMap<&str, f64> =
            HashMap::from([("Saturn", 10.0), ("Jupiter", 10.0), ("Moon", 3.0)]);
        let essential: HashMap<&str, f64> =
            HashMap::from([("Saturn", 8.0), ("Jupiter", 8.0), ("Moon", 3.0)]);
        let major: HashMap<&str, u32> = HashMap::from([("Saturn", 1), ("Jupiter", 1), ("Moon", 0)]);
        let mut full_totals = totals.clone();
        let mut full_essential = essential.clone();
        let mut full_major = major.clone();
        for planet in CLASSICAL_PLANETS {
            full_totals.entry(planet).or_insert(0.0);
            full_essential.entry(planet).or_insert(0.0);
            full_major.entry(planet).or_insert(0);
        }
        let ranking = resolve_ranking(&full_totals, &full_essential, &full_major).unwrap();
        // Tied on total, essential and majors: Saturn wins by traditional order.
        assert_eq!(&ranking[..3], ["Saturn", "Jupiter", "Moon"]);
    }

    #[test]
    fn almuten_winner_placement_uses_existing_subject_point_catalog() {
        let mut subject = subject_with_date(2000, 1, 1, 2_451_544.5);
        subject.uranus = Some(subject.first_house.clone());
        let mut categories = HashMap::new();
        fill_winner_placement(&subject, "Uranus", 3.0, &mut categories).unwrap();
        assert_eq!(categories["signs"].scores[0].1, 3.0);
        let previous = categories.len();
        fill_winner_placement(&subject, "bogus", 5.0, &mut categories).unwrap();
        assert_eq!(categories.len(), previous);
        assert_eq!(categories["signs"].scores[0].1, 3.0);
    }

    #[test]
    fn almuten_ranking_eagerly_checks_components_before_comparison() {
        let totals = CLASSICAL_PLANETS
            .iter()
            .enumerate()
            .map(|(index, planet)| (*planet, index as f64))
            .collect();
        let major = CLASSICAL_PLANETS
            .iter()
            .map(|planet| (*planet, 0))
            .collect();
        assert_eq!(
            resolve_ranking(&totals, &HashMap::new(), &major),
            Err(KerykeionError::InvalidConfiguration("KeyError: Sun".into()))
        );
    }

    #[test]
    fn weekday_prefers_civil_date_with_jd_fallback() {
        // 1990-01-01 was a Monday -> index 1.
        let subject = subject_with_date(1990, 1, 1, 2_446_000.0);
        assert_eq!(birth_weekday_index(&subject).unwrap(), Some(1));
        // Year 0 cannot form a civil date: JD 1_721_060.5 + 0.5 -> int 1721061;
        // (1721061 + 1) % 7 == 0 (Sunday), matching Python's fallback.
        let ancient = subject_with_date(0, 1, 1, 1_721_060.5);
        assert_eq!(birth_weekday_index(&ancient).unwrap(), Some(0));
    }

    #[test]
    fn weekday_outside_native_integer_capacity_is_a_checked_error() {
        let subject = subject_with_date(0, 1, 1, 1e100);
        assert!(birth_weekday_index(&subject).is_err());
    }

    #[test]
    fn dominant_method_parses_and_rejects() {
        assert_eq!(DominantMethod::parse("modern"), Ok(DominantMethod::Modern));
        assert_eq!(
            DominantMethod::parse("almuten_figuris"),
            Ok(DominantMethod::AlmutenFiguris)
        );
        assert_eq!(
            DominantMethod::parse("elemental"),
            Ok(DominantMethod::Elemental)
        );
        assert!(DominantMethod::parse("vedic").is_err());
        assert_eq!(
            DominantsFactory::available_methods(),
            ["almuten_figuris", "elemental", "modern"]
        );
    }

    #[test]
    fn dominant_method_shared_source_ascii_diagnostic() {
        for (input, representation) in [
            ("bad", "'bad'"),
            ("it's", "\"it's\""),
            ("line\n\t", "'line\\n\\t'"),
        ] {
            assert_eq!(
                DominantMethod::parse(input),
                Err(KerykeionError::InvalidConfiguration(format!(
                    "Unknown dominant method {representation}. Valid built-in methods: almuten_figuris, elemental, modern. Alternatively pass a custom DominantStrategy instance."
                )))
            );
        }
    }

    #[test]
    fn dominant_method_non_ascii_printability_uses_shared_diagnostic() {
        assert_eq!(
            DominantMethod::parse("\u{ad}"),
            Err(KerykeionError::InvalidConfiguration(
                "Unknown dominant method '\\xad'. Valid built-in methods: almuten_figuris, elemental, modern. Alternatively pass a custom DominantStrategy instance.".into()
            ))
        );
    }

    #[test]
    fn round_4_matches_half_even_cases() {
        assert_eq!(round_4(3.0), 3.0);
        assert_eq!(round_4(1.23455), 1.2346);
        assert_eq!(round_4(-0.75), -0.75);
        // Manual binary64 decimal-boundary witnesses against identified Python.
        assert_eq!(round_4(1.23445), 1.2345);
        assert_eq!(round_4(1.11115), 1.1112);
        assert_eq!(round_4(-0.0).to_bits(), (-0.0_f64).to_bits());
    }

    #[test]
    fn shared_build_rounds_audits_orders_fields_and_propagates_checked_errors() {
        let categories =
            HashMap::from([("planets".into(), category_of(&[("Sun", 1.23445)], &["Sun"]))]);
        let breakdown = [BreakdownItem::new("planets", "Sun", "manual", 1.23445)];
        let model = build_model("custom", None, &categories, &breakdown).unwrap();
        assert_eq!(model.strategy_name, "custom");
        assert_eq!(model.planets[0].score, 1.2345);
        assert_eq!(model.score_breakdown[0].points, 1.2345);
        assert_eq!(model.dominant_planet.as_deref(), Some("Sun"));
        assert!(model.signs.is_empty());
        let invalid = HashMap::from([(
            "planets".into(),
            category_of(&[("Sun", f64::INFINITY)], &[]),
        )]);
        assert_eq!(
            build_model("custom", None, &invalid, &[]),
            Err(KerykeionError::InvalidConfiguration(
                "cannot convert float NaN to integer".into()
            ))
        );
    }

    #[test]
    fn model_literal_domains_reject_invalid_winners() {
        for (category, field) in [
            ("signs", "dominant_sign"),
            ("elements", "dominant_element"),
            ("qualities", "dominant_quality"),
            ("houses", "dominant_house"),
        ] {
            let categories =
                HashMap::from([(category.into(), category_of(&[("bogus", 1.0)], &["bogus"]))]);
            assert_eq!(
                build_model("custom", None, &categories, &[]),
                Err(KerykeionError::InvalidConfiguration(format!(
                    "Invalid {field} literal: \"bogus\""
                )))
            );
        }
    }

    #[test]
    fn elemental_compute_shared_counting_base_and_canonical_audit_order() {
        let mut subject = subject_with_date(2000, 1, 1, 2451544.5);
        let sun: ChartPoint = serde_json::from_value(point_json("Sun", 0.0)).unwrap();
        let mut moon = sun.clone();
        moon.name = "Moon".into();
        moon.sign_num = 1;
        subject.sun = Some(sun);
        subject.moon = Some(moon);
        let config = DominantsConfig {
            active_points: Some(vec!["Sun".into(), "Moon".into()]),
            include_score_breakdown: true,
            ..DominantsConfig::new()
        };
        let result = ElementalBalanceStrategy
            .compute_with(&subject, &config)
            .unwrap();
        assert_eq!(result.strategy_name, "elemental");
        assert_eq!(
            result
                .elements
                .iter()
                .map(|value| (value.name.as_str(), value.score, value.percentage))
                .collect::<Vec<_>>(),
            vec![
                ("Earth", 2.0, 50.0),
                ("Fire", 2.0, 50.0),
                ("Air", 0.0, 0.0),
                ("Water", 0.0, 0.0)
            ]
        );
        assert_eq!(
            result
                .score_breakdown
                .iter()
                .map(|value| (value.category.as_str(), value.target.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("element", "Fire"),
                ("element", "Earth"),
                ("element", "Air"),
                ("element", "Water"),
                ("quality", "Cardinal"),
                ("quality", "Fixed"),
                ("quality", "Mutable")
            ]
        );
        let empty = ElementalBalanceStrategy
            .compute_with(
                &subject,
                &DominantsConfig {
                    active_points: Some(vec![]),
                    ..DominantsConfig::new()
                },
            )
            .unwrap();
        assert_eq!(empty.dominant_element.as_deref(), Some("Air"));
        assert!(empty.elements.iter().all(|score| score.score == 0.0));
        let invalid = ElementalBalanceStrategy.compute_with(
            &subject,
            &DominantsConfig {
                custom_weights: Some(HashMap::from([("Sun".into(), f64::INFINITY)])),
                ..config
            },
        );
        assert!(invalid.is_err()); // checked D38 owner, no infallible-domain approval.
    }

    #[test]
    fn modern_derived_categories_share_positive_selection_and_point_policies() {
        let mut sun: ChartPoint = serde_json::from_value(point_json("Sun", 0.0)).unwrap();
        sun.house = Some(crate::foundation::enums::HouseName::FirstHouse);
        let mut moon = sun.clone();
        moon.name = "Moon".into();
        moon.element = Element::Water;
        moon.quality = Quality::Mutable;
        moon.house = Some(crate::foundation::enums::HouseName::SeventhHouse);
        let planets = [&sun, &moon];
        let totals = vec![("Sun".into(), 2.0), ("Moon".into(), 1.0)];
        let elements = element_category(&planets, &totals);
        assert_eq!(
            elements.scores,
            vec![("Fire".into(), 2.0), ("Water".into(), 1.0)]
        );
        assert_eq!(elements.dominant, HashSet::from(["Fire".into()]));
        assert_eq!(
            quality_category(&planets, &totals).scores,
            vec![("Cardinal".into(), 2.0), ("Mutable".into(), 1.0)]
        );
        assert_eq!(
            polarity_category(&planets, &totals).scores,
            vec![("Yang".into(), 2.0), ("Yin".into(), 1.0)]
        );
        assert_eq!(
            hemisphere_category(&planets, &totals).dominant,
            HashSet::from(["North".into(), "East".into()])
        );
        assert_eq!(
            quadrant_category(&planets, &totals).dominant,
            HashSet::from(["First_Quadrant".into()])
        );
        assert_eq!(
            top_keys_positive(
                &[
                    ("nan".into(), f64::NAN),
                    ("zero".into(), -0.0),
                    ("negative".into(), -1.0),
                    ("positive".into(), 1.0)
                ],
                usize::MAX
            ),
            HashSet::from(["positive".into()])
        );
        assert_eq!(
            hemisphere_category(&[], &[]).dominant,
            HashSet::from(["North".into(), "East".into()])
        );
    }

    #[test]
    fn modern_sign_category_uses_supplied_dominant_iteration_not_point_subset() {
        let mut subject = subject_with_date(1990, 1, 1, 2_447_892.5);
        subject.ascendant = None;
        let dominants = HashSet::from(["Mars".to_owned(), "Pluto".to_owned()]);
        let names = dominants.iter().cloned().collect::<Vec<_>>();
        let mut points = names
            .iter()
            .rev()
            .map(|name| {
                let mut point: ChartPoint = serde_json::from_value(point_json(name, 0.0)).unwrap();
                point.sign = Sign::Pis;
                point
            })
            .collect::<Vec<_>>();
        let points = points.iter_mut().map(|point| &*point).collect::<Vec<_>>();
        let category = sign_category(
            &subject,
            &points,
            &[("Mars".into(), 1.0), ("Pluto".into(), 2.0)],
            &dominants,
        );
        let mut expected = vec!["Pis"];
        expected.extend(
            names
                .iter()
                .map(|name| if name == "Mars" { "Ari" } else { "Sco" }),
        );
        assert_eq!(
            category
                .scores
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            expected
        );
        let category = sign_category(
            &subject,
            &[],
            &[("Neptune".into(), 3.0)],
            &HashSet::from(["Neptune".into()]),
        );
        assert_eq!(category.scores, vec![("Pis".into(), 3.0)]);
    }

    #[test]
    fn modern_scoring_shared_angularity_boundaries_and_audit_order() {
        let sun: ChartPoint = serde_json::from_value(point_json("Sun", 0.0)).unwrap();
        let moon: ChartPoint = serde_json::from_value(point_json("Moon", 15.0)).unwrap();
        let mut audit = vec![BreakdownItem::new("existing", "Sun", "kept", 1.0)];
        let scores = angularity_scores(
            &[&sun, &moon],
            &[Some(0.0), Some(15.0), None, Some(180.0)],
            &mut audit,
            true,
        );
        assert_eq!(scores["Sun"], ANGULARITY_MAX_POINTS);
        assert_eq!(scores["Moon"], ANGULARITY_MAX_POINTS * 0.80);
        assert_eq!(audit.len(), 3);
        assert_eq!(audit[1].target, "Sun");
        assert_eq!(audit[1].rule, "near Ascendant");
        assert_eq!(audit[1].detail.as_deref(), Some("orb 0.0°"));
        assert_eq!(audit[2].target, "Moon");
        assert_eq!(audit[2].rule, "near Medium_Coeli");
        assert_eq!(angular_separation(-0.0, 0.0).to_bits(), 0.0_f64.to_bits());
        assert!(angular_separation(f64::NAN, 0.0).is_nan());
        assert!(angular_separation(f64::INFINITY, 0.0).is_nan());
        let mut nonfinite = sun.clone();
        nonfinite.abs_pos = f64::NAN;
        let mut audit = Vec::new();
        let scores = angularity_scores(
            &[&nonfinite],
            &[Some(0.0), None, None, None],
            &mut audit,
            true,
        );
        assert!(scores["Sun"].is_nan());
        assert!(audit.is_empty());

        let mut subject = subject_with_date(2000, 1, 1, 2_451_544.5);
        subject.sun = Some(sun);
        subject.ascendant = Some(serde_json::from_value(point_json("Ascendant", 0.0)).unwrap());
        let config = DominantsConfig {
            include_score_breakdown: true,
            ..DominantsConfig::default()
        };
        for maximum in [7.25, 31.0, 0.0] {
            let settings = DominantsSettings {
                angularity_max_points: maximum,
                angle_weights: vec![("Ascendant".into(), 1.0)],
                ..DominantsSettings::default()
            };
            let report = DominantsFactory::from_subject_with_settings(
                &subject,
                DominantMethod::Modern,
                &config,
                None,
                &settings,
            )
            .unwrap();
            let contribution = report.score_breakdown.iter().find(|item| {
                item.category == "angularity"
                    && item.target == "Sun"
                    && item.rule == "near Ascendant"
            });
            let expected = (maximum > 0.0).then_some(maximum);
            assert_eq!(contribution.map(|item| item.points), expected);
        }
    }

    #[test]
    fn modern_dignity_shared_checked_terms_and_ordered_audits() {
        let subject = subject_with_date(1990, 1, 1, 2_447_892.5);
        let mut mars: ChartPoint = serde_json::from_value(point_json("Mars", 208.0)).unwrap();
        mars.sign = Sign::Lib;
        mars.element = Element::Air;
        mars.position = 28.0;
        let mut audit = vec![BreakdownItem::new("existing", "Sun", "kept", 1.0)];
        let scores = dignity_scores(&subject, &[&mars], &mut audit, true).unwrap();
        assert_eq!(scores["Mars"], -0.75);
        assert_eq!(audit.len(), 3);
        assert_eq!(audit[1].rule, "Term");
        assert_eq!(audit[1].points, 0.25);
        assert_eq!(audit[2].rule, "Detriment");
        assert_eq!(audit[2].points, -1.0);
        assert_eq!(audit[2].detail.as_deref(), Some("Lib"));
        mars.position = f64::NAN;
        assert_eq!(
            dignity_scores(&subject, &[&mars], &mut Vec::new(), false)
                .unwrap_err()
                .to_string(),
            "cannot convert float NaN to integer"
        );
        mars.name = "Uranus".into();
        assert_eq!(
            dignity_scores(&subject, &[&mars], &mut Vec::new(), false).unwrap()["Uranus"],
            0.0
        );
    }

    #[test]
    fn modern_scoring_shared_rulership_accumulates_current_canonical_signs() {
        let mut subject = subject_with_date(1990, 1, 1, 2_447_892.5);
        subject.ascendant = Some(subject.first_house.clone());
        subject.medium_coeli = Some(subject.first_house.clone());
        subject.medium_coeli.as_mut().unwrap().sign = Sign::Pis;
        subject.sun = Some(subject.first_house.clone());
        subject.sun.as_mut().unwrap().sign = Sign::Aqu;
        let mut audit = Vec::new();
        let scores = rulership_scores(
            &subject,
            &[
                "Mars".into(),
                "Neptune".into(),
                "Uranus".into(),
                "Mars".into(),
            ],
            &mut audit,
            true,
        );
        assert_eq!(scores["Mars"], RULER_BONUS_ASC);
        assert_eq!(scores["Neptune"], RULER_BONUS_MC);
        assert_eq!(scores["Uranus"], RULER_BONUS_SUN_SIGN);
        assert_eq!(
            audit
                .iter()
                .map(|item| item.rule.as_str())
                .collect::<Vec<_>>(),
            vec!["ruler of Ascendant", "ruler of MC", "ruler of Sun sign"]
        );
        assert_eq!(audit[2].detail.as_deref(), Some("Aqu"));
        subject.ascendant.as_mut().unwrap().sign = Sign::Pis;
        let scores = rulership_scores(&subject, &["Neptune".into()], &mut Vec::new(), false);
        assert_eq!(scores["Neptune"], RULER_BONUS_ASC + RULER_BONUS_MC);
    }

    #[test]
    fn almuten_holders_use_current_triplicity_key_without_night_fallback() {
        let position = zodiac_breakdown(0.0).unwrap();
        assert_eq!(
            dignity_holders(&position, "participating").unwrap()[2].1,
            vec![Some("Saturn")]
        );
        assert_eq!(
            dignity_holders(&position, "unknown").unwrap()[2].1,
            vec![None]
        );
        let mut invalid = position;
        invalid.position = f64::NAN;
        assert_eq!(
            dignity_holders(&invalid, "day").unwrap_err(),
            KerykeionError::InvalidConfiguration("cannot convert float NaN to integer".into())
        );
    }

    #[test]
    fn modern_compute_shared_orchestration_keeps_model_and_checked_dignity() {
        let mut subject = subject_with_date(2000, 1, 1, 2_451_544.5);
        let empty = ModernDominantStrategy
            .compute_with(&subject, &DominantsConfig::default())
            .unwrap();
        assert_eq!(empty.strategy_name, "modern");
        assert_eq!(empty.method, Some(DominantMethod::Modern));
        assert!(empty.planets.is_empty());
        assert!(empty.score_breakdown.is_empty());
        let mut mars = subject.first_house.clone();
        mars.name = "Mars".into();
        mars.position = f64::NAN;
        mars.abs_pos = 0.0;
        subject.mars = Some(mars);
        assert_eq!(
            ModernDominantStrategy
                .compute_with(&subject, &DominantsConfig::default())
                .unwrap_err(),
            KerykeionError::InvalidConfiguration("cannot convert float NaN to integer".into())
        );
    }

    /// Minimal subject carrying only date fields for weekday tests.
    fn subject_with_date(year: i32, month: u8, day: u8, julian_day: f64) -> Subject {
        let json = serde_json::json!({
            "name": "T", "city": "C", "nation": "N", "lng": 0.0, "lat": 0.0,
            "tz_str": "UTC",
            "iso_formatted_local_datetime": "1990-01-01T00:00:00",
            "iso_formatted_utc_datetime": "1990-01-01T00:00:00",
            "julian_day": julian_day, "day_of_week": "Monday",
            "zodiac_type": "Tropical",
            "houses_system_identifier": "P", "houses_system_name": "Placidus",
            "perspective_type": "Apparent Geocentric",
            "year": year, "month": month, "day": day,
            "hour": 0, "minute": 0, "is_diurnal": true,
            "first_house": point_json("First_House", 0.0),
            "second_house": point_json("Second_House", 30.0),
            "third_house": point_json("Third_House", 60.0),
            "fourth_house": point_json("Fourth_House", 90.0),
            "fifth_house": point_json("Fifth_House", 120.0),
            "sixth_house": point_json("Sixth_House", 150.0),
            "seventh_house": point_json("Seventh_House", 180.0),
            "eighth_house": point_json("Eighth_House", 210.0),
            "ninth_house": point_json("Ninth_House", 240.0),
            "tenth_house": point_json("Tenth_House", 270.0),
            "eleventh_house": point_json("Eleventh_House", 300.0),
            "twelfth_house": point_json("Twelfth_House", 330.0),
            "houses_names_list": [],
            "active_points": [],
        });
        serde_json::from_value(json).expect("test subject deserializes")
    }

    fn point_json(name: &str, abs_pos: f64) -> serde_json::Value {
        serde_json::json!({
            "name": name, "quality": "Cardinal", "element": "Fire",
            "sign": "Ari", "sign_num": 0, "position": 0.0,
            "abs_pos": abs_pos, "emoji": "♈", "point_type": "House",
        })
    }
}
