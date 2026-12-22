//! Typed secondary progressions and solar arc directions.
//!
//! Sources at the pin: `kerykeion.secondary_progressions.factory`
//! (`SecondaryProgressionFactory`, `ProgressedPointModel`,
//! `ProgressedToNatalAspectModel`, `SecondaryProgressionsResultModel`,
//! `DAYS_PER_TROPICAL_YEAR`), `kerykeion.secondary_progressions.solar_arc`
//! (`SolarArcFactory`, `SolarArcSubjectModel`, directed-point/aspect models,
//! `_DIRECTABLE_FIELDS`, `_compute_arc`, `compute_directed_subject`) and
//! `kerykeion.predictive.utils` (`gather_active_points`,
//! `build_aspect_settings`, `PTOLEMAIC_ASPECTS`), plus
//! `kerykeion.settings.chart_defaults` (`DEFAULT_PREDICTIVE_POINTS`,
//! `DEFAULT_CHART_ASPECTS_SETTINGS`), `kerykeion.utilities.core`
//! (`normalize_degree`, `datetime_to_julian`, `ANGLE_CUSP_INDEX`,
//! `get_planet_house`, `angle_is_its_cusp`) and the orb helpers in
//! `kerykeion.aspects.orb_utils`.
//!
//! A *secondary progression* maps real lifetime onto ephemeris days at one
//! day per year: the chart cast for the natal location
//! `N = (target - birth) / 365.24219` days after birth represents the
//! native's life at `target`. The *solar arc* takes the forward difference
//! between the progressed and natal Sun and applies that single uniform
//! rotation to every natal point; it is symbolic (not an ephemeris
//! snapshot), so directed positions live in result models and in a cloned
//! subject, never in a recast chart.
//!
//! # Scope and explicit gaps
//!
//! Implemented here: all three public calculation paths (progression-date mapping,
//! progressed results with progressed-to-natal aspects, solar arc with
//! directed points/aspects and the directed subject), with the source
//! validation errors, Q2/daily-houses angles convention, tautological
//! self-conjunction guard and BCE calendar branches.
//!
//! Construction behavior and retained limitations:
//!
//! - The CE progressed recast uses the shared ISO-UTC subject constructor,
//!   preserving the natal zone and local display fields. BCE uses the
//!   existing Julian/LMT birth constructor.
//! - Gauquelin sectors, local-space (azimuth/altitude) enrichment and
//!   nutation words are re-run at the progressed moment whenever the natal
//!   subject carries them (ring presence / any populated azimuth / populated
//!   `nutation`), exactly like the source's inferred carry-over.
//! - `active_midpoints` on the directed subject are recomputed against the
//!   directed planets: each retained `A_B_Midpoint` name maps back to its
//!   `A_B` pair key (source `_midpoint_name_to_pair_key`) and the channel is
//!   rebuilt with the midpoint factory (source `compute_directed_subject`
//!   tail). An empty channel stays empty.
//! - There is no `settings_file` loader yet, so the recast takes
//!   every setting from the natal subject, exactly like the source's
//!   keyword bundle.
//!
//! # Units and conventions
//!
//! All longitudes are absolute ecliptic degrees in `[0, 360)`; Julian Days
//! are UT; the day-for-a-year scale is [`DAYS_PER_TROPICAL_YEAR`] mean
//! tropical years. Angles/houses of a progressed chart follow the source
//! "Q2 / daily houses" convention (real angles of the progressed instant,
//! sweeping ~360°/year of life), not the solar-arc-advanced MC other
//! software reports by default. Directed speeds are degrees per real-time
//! day (`progressed Sun speed / 365.24219`), shared by every directed point.

/// Typed subject recast, point/aspect and complete-result orchestration.
mod recast;
/// Typed solar-arc and directed-subject orchestration.
mod solar_arc;
/// Typed calendar admission and formatting.
mod target_dates;

pub use recast::{
    PreparedProgression, ProgressionJulianDays, ProgressionSettings, aspect_settings_with_settings,
    assemble_with_services, gather_with_settings, prepare_at_target, prepare_with_services,
    progression_name,
};
pub use solar_arc::{
    DirectedPointProjection, DirectedSubjectProjection, arc_from_subjects,
    directed_subject_projection_from_arc, result_with_services as solar_result_with_services,
    validate_arc_input,
};
pub use target_dates::{
    NativeCalendar as NativeProgressionCalendar, ProgressionCalendar,
    components_with_calendar as progression_components_with_calendar,
    label_with_calendar as progression_label_with_calendar,
    target_with_calendar as progression_target_with_calendar,
};

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::analysis::aspects::{
    AspectSetting, OrbAdjustmentStrategy, PointOrbAdjustment, has_aspect_keyed_adjustments,
    resolve_pair_orb_adjustment, resolve_pair_orb_adjustments_for_aspects,
    validate_point_orb_adjustments,
};
use crate::analysis::midpoints::MidpointFactory;
use crate::backend::EphemerisBackend;
use crate::configuration::settings::ANGLE_CUSP_INDEX;
use crate::foundation::angles::{angle_is_its_cusp, normalize_degree, planet_house};
use crate::foundation::enums::HouseName;
use crate::foundation::error::Result;
use crate::foundation::models::Subject;
use crate::foundation::points::AstrologicalPoint;
use crate::subjects::subject::create_subject;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Mean tropical year (epoch J2000) in days: the "year" unit of the
/// day-for-a-year method (source `DAYS_PER_TROPICAL_YEAR`).
///
/// One real-time year of life maps to one ephemeris day of motion from the
/// birth moment. The Julian 365.25 value the source used previously drifted
/// from reference calculators by up to ~3.5 minutes on long spans.
pub const DAYS_PER_TROPICAL_YEAR: f64 = 365.24219;

/// Tight orb (degrees) for progressed-to-natal and directed-to-natal aspect
/// detection (source default `aspect_orb = 3.0` on both `compute_full` and
/// `SolarArcFactory.compute`).
pub const DEFAULT_PREDICTIVE_ORB: f64 = 3.0;

/// Points directed/aspected when the caller passes no explicit list
/// (source `DEFAULT_PREDICTIVE_POINTS`).
///
/// Source order and composition: the ten classical/modern planets, then
/// `True_North_Lunar_Node`, `Chiron`, `Ascendant`, `Medium_Coeli`. The pin
/// tuple becomes a fixed-size array; callers needing ownership map each
/// entry to `String`.
pub const DEFAULT_PREDICTIVE_POINTS: [&str; 14] = [
    "Sun",
    "Moon",
    "Mercury",
    "Venus",
    "Mars",
    "Jupiter",
    "Saturn",
    "Uranus",
    "Neptune",
    "Pluto",
    "True_North_Lunar_Node",
    "Chiron",
    "Ascendant",
    "Medium_Coeli",
];

/// Ptolemaic aspects detected when the caller passes no whitelist
/// (source `PTOLEMAIC_ASPECTS`).
pub const PTOLEMAIC_ASPECTS: [&str; 5] =
    ["conjunction", "opposition", "trine", "sextile", "square"];

/// Natal-subject fields shifted forward by the solar arc when building a
/// directed subject (source `SolarArcFactory._DIRECTABLE_FIELDS`).
///
/// The four angles ARE directed (directed-angle contacts appear in the
/// aspect list, so the directed subject must place the angles where those
/// aspects point); only the house cusps stay on the natal frame.
const DIRECTABLE_FIELDS: [AstrologicalPoint; 53] = [
    AstrologicalPoint::Sun,
    AstrologicalPoint::Moon,
    AstrologicalPoint::Mercury,
    AstrologicalPoint::Venus,
    AstrologicalPoint::Mars,
    AstrologicalPoint::Jupiter,
    AstrologicalPoint::Saturn,
    AstrologicalPoint::Uranus,
    AstrologicalPoint::Neptune,
    AstrologicalPoint::Pluto,
    AstrologicalPoint::Chiron,
    AstrologicalPoint::Earth,
    AstrologicalPoint::Pholus,
    AstrologicalPoint::MeanLilith,
    AstrologicalPoint::TrueLilith,
    AstrologicalPoint::InterpolatedLilith,
    AstrologicalPoint::MeanPriapus,
    AstrologicalPoint::TruePriapus,
    AstrologicalPoint::InterpolatedPerigee,
    AstrologicalPoint::WhiteMoon,
    AstrologicalPoint::Ceres,
    AstrologicalPoint::Pallas,
    AstrologicalPoint::Juno,
    AstrologicalPoint::Vesta,
    AstrologicalPoint::Eris,
    AstrologicalPoint::Sedna,
    AstrologicalPoint::Haumea,
    AstrologicalPoint::Makemake,
    AstrologicalPoint::Ixion,
    AstrologicalPoint::Orcus,
    AstrologicalPoint::Quaoar,
    AstrologicalPoint::Cupido,
    AstrologicalPoint::Hades,
    AstrologicalPoint::Zeus,
    AstrologicalPoint::Kronos,
    AstrologicalPoint::Apollon,
    AstrologicalPoint::Admetos,
    AstrologicalPoint::Vulkanus,
    AstrologicalPoint::Poseidon,
    AstrologicalPoint::MeanNorthLunarNode,
    AstrologicalPoint::TrueNorthLunarNode,
    AstrologicalPoint::MeanSouthLunarNode,
    AstrologicalPoint::TrueSouthLunarNode,
    AstrologicalPoint::ParsFortunae,
    AstrologicalPoint::ParsSpiritus,
    AstrologicalPoint::ParsAmoris,
    AstrologicalPoint::ParsFidei,
    AstrologicalPoint::Vertex,
    AstrologicalPoint::AntiVertex,
    AstrologicalPoint::Ascendant,
    AstrologicalPoint::MediumCoeli,
    AstrologicalPoint::Descendant,
    AstrologicalPoint::ImumCoeli,
];

// ---------------------------------------------------------------------------
// Result models
// ---------------------------------------------------------------------------

/// A natal point next to its secondary-progressed position (source
/// `ProgressedPointModel`).
///
/// The per-point counterpart of the solar-arc `sign_changed` flag:
/// consumers highlighting progressed sign ingresses read the flag instead
/// of re-deriving it by comparing sign strings. Stored scalar fields reuse the
/// shared non-strict model reader; names and sign labels remain unnormalized
/// text, without applying calculated longitude domains to stored input.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressedPoint {
    /// Point name (`"Sun"`, `"Moon"`, ...).
    pub name: String,
    /// Natal longitude in `[0, 360)`.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub natal_abs_pos: f64,
    /// Progressed longitude in `[0, 360)`.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub progressed_abs_pos: f64,
    /// Natal sign code (`"Ari"` .. `"Pis"`).
    pub natal_sign: String,
    /// Progressed sign code.
    pub progressed_sign: String,
    /// True when the progressed position sits in a different sign.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub sign_changed: bool,
}

/// A progressed-to-natal aspect contact: the predictive timing signal
/// (source `ProgressedToNatalAspectModel`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressedToNatalAspect {
    /// Moving (progressed) point name.
    pub progressed_point: String,
    /// Receiving (natal) point name.
    pub natal_point: String,
    /// Progressed longitude in `[0, 360)`.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub progressed_abs_pos: f64,
    /// Natal longitude in `[0, 360)`.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub natal_abs_pos: f64,
    /// Aspect name (`"conjunction"`, ...).
    pub aspect: String,
    /// Exact aspect angle in degrees, retaining stored plain integers through i64.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub aspect_degrees: i64,
    /// Actual distance from exactness in degrees (never the orb window).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub orb: f64,
}

/// Full secondary-progressions result: progressed subject plus cross-aspects
/// (source `SecondaryProgressionsResultModel`). Stored subjects reuse the
/// canonical dated-subject reader, including its raw derivation and ordered
/// field/model validation. Omitted comparison lists retain empty defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SecondaryProgressionsResult {
    /// Natal subject name.
    pub natal_name: String,
    /// Target moment: the real-world date requested (ISO UTC).
    pub target_iso_utc_datetime: String,
    /// Ephemeris date: the actual date looked up in the ephemeris (e.g. for
    /// a subject born 1990-01-01 progressed to 2026, ~36 days after birth:
    /// 1990-02-06, the source docstring's own example).
    pub ephemeris_iso_utc_datetime: String,
    /// Progressed chart cast at the natal location.
    #[serde(deserialize_with = "progressed_subject_document")]
    pub progressed_subject: Subject,
    /// Natal-vs-progressed comparison per point, with ingress flags.
    #[serde(default)]
    pub progressed_points: Vec<ProgressedPoint>,
    /// Progressed-to-natal aspect contacts.
    #[serde(default)]
    pub progressed_to_natal_aspects: Vec<ProgressedToNatalAspect>,
}

/// A natal point after applying the solar-arc shift (source
/// `SolarArcDirectedPointModel`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolarArcDirectedPoint {
    /// Natal point name.
    pub name: String,
    /// Natal longitude in `[0, 360)`.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub natal_abs_pos: f64,
    /// Directed longitude in `[0, 360)` after the solar arc.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub directed_abs_pos: f64,
    /// Natal sign code.
    pub natal_sign: String,
    /// Directed sign code.
    pub directed_sign: String,
    /// Position within the directed sign in `[0, 30)`.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub directed_position: f64,
    /// True when the directed position sits in a different sign.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub sign_changed: bool,
}

/// A directed-to-natal aspect: the actionable solar-arc timing signal
/// (source `SolarArcDirectedAspectModel`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolarArcDirectedAspect {
    /// Moving (directed) point name.
    pub directed_point: String,
    /// Receiving (natal) point name.
    pub natal_point: String,
    /// Directed longitude in `[0, 360)`.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub directed_abs_pos: f64,
    /// Natal longitude in `[0, 360)`.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub natal_abs_pos: f64,
    /// Aspect name.
    pub aspect: String,
    /// Exact aspect angle in degrees, retaining caller model integers through i64.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub aspect_degrees: i64,
    /// Actual distance from exactness in degrees (never the orb window).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub orb: f64,
}

/// The full solar-arc result (source `SolarArcSubjectModel`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolarArcResult {
    /// Natal subject name.
    pub natal_name: String,
    /// Target moment (ISO UTC).
    pub target_iso_utc_datetime: String,
    /// Solar arc in degrees, forward, in `[0, 360)`.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub solar_arc: f64,
    /// Every directed point.
    /// An omitted JSON field defaults to an empty list; null remains invalid.
    #[serde(default)]
    pub directed_points: Vec<SolarArcDirectedPoint>,
    /// Directed-to-natal aspect contacts.
    /// An omitted JSON field defaults to an empty list; null remains invalid.
    #[serde(default)]
    pub directed_to_natal_aspects: Vec<SolarArcDirectedAspect>,
}

/// Decode the required progressed subject through its existing canonical owner.
/// The model remains boxed during dated-subject derivation/scalar/validator
/// stages, then moves into the unchanged public inline Subject field. Missing
/// fields, nulls and owned model errors remain Serde admission failures; no
/// chart is calculated and no containing progression is recursively decoded.
fn progressed_subject_document<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Subject, D::Error> {
    let document = serde_json::Value::deserialize(deserializer)?;
    crate::subjects::subject::dated_subject_from_model_document(&document)
        .map(|subject| *subject)
        .map_err(serde::de::Error::custom)
}

// ---------------------------------------------------------------------------
// Technique options
// ---------------------------------------------------------------------------

/// Options for progressed-to-natal aspect detection (source
/// `SecondaryProgressionFactory.compute_full` keywords).
///
/// Defaults (all explicit in [`ProgressionOptions::default`]): no point
/// override (→ [`DEFAULT_PREDICTIVE_POINTS`]), aspects on, `3.0`° orb, no
/// aspect whitelist (→ [`PTOLEMAIC_ASPECTS`]), flat orb, `max_explicit`
/// combination.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressionOptions {
    /// Points on the moving side (`None` → [`DEFAULT_PREDICTIVE_POINTS`];
    /// default `None`).
    pub active_points: Option<Vec<String>>,
    /// Whether to compute the cross-aspect list (default `true`).
    pub compute_aspects: bool,
    /// Base orb in degrees for cross-aspect detection (default
    /// [`DEFAULT_PREDICTIVE_ORB`], the source `3.0`).
    pub aspect_orb: f64,
    /// Aspect whitelist (`None` → [`PTOLEMAIC_ASPECTS`]; default `None`).
    pub aspects: Option<Vec<String>>,
    /// Per-point orb adjustment table (`None` = flat orb; default `None`).
    pub point_orb_adjustments: Option<HashMap<String, PointOrbAdjustment>>,
    /// How to combine the two points' adjustments (default `max_explicit`,
    /// i.e. [`OrbAdjustmentStrategy::MaxExplicit`]).
    pub point_orb_adjustment_strategy: OrbAdjustmentStrategy,
}

impl Default for ProgressionOptions {
    fn default() -> Self {
        ProgressionOptions {
            active_points: None,
            compute_aspects: true,
            aspect_orb: DEFAULT_PREDICTIVE_ORB,
            aspects: None,
            point_orb_adjustments: None,
            point_orb_adjustment_strategy: OrbAdjustmentStrategy::default(),
        }
    }
}

/// Options for directed-to-natal aspect detection (source
/// `SolarArcFactory.compute` keywords; same shapes as
/// [`ProgressionOptions`]).
///
/// Defaults (all explicit in [`SolarArcOptions::default`]): no point
/// override (→ [`DEFAULT_PREDICTIVE_POINTS`]), aspects on, `3.0`° orb, no
/// aspect whitelist (→ [`PTOLEMAIC_ASPECTS`]), flat orb, `max_explicit`
/// combination.
#[derive(Debug, Clone, PartialEq)]
pub struct SolarArcOptions {
    /// Names of the natal points to direct, the moving side: aspect
    /// detection checks these directed points against the natal subject's
    /// own `active_points` (`None` → [`DEFAULT_PREDICTIVE_POINTS`];
    /// default `None`).
    pub active_points: Option<Vec<String>>,
    /// Whether to compute the directed-to-natal aspect list (default `true`).
    pub compute_aspects: bool,
    /// Base orb in degrees for aspect detection (default
    /// [`DEFAULT_PREDICTIVE_ORB`], the source `3.0`).
    pub aspect_orb: f64,
    /// Aspect whitelist (`None` → [`PTOLEMAIC_ASPECTS`]; default `None`).
    pub aspects: Option<Vec<String>>,
    /// Per-point orb adjustment table (`None` = flat orb: solar arc uses a
    /// flat, tight orb regardless of which point is involved; default `None`).
    pub point_orb_adjustments: Option<HashMap<String, PointOrbAdjustment>>,
    /// How to combine the two points' adjustments when a table is supplied
    /// (default `max_explicit`, i.e. [`OrbAdjustmentStrategy::MaxExplicit`]).
    pub point_orb_adjustment_strategy: OrbAdjustmentStrategy,
}

impl Default for SolarArcOptions {
    /// ```rust
    /// use kerykeion_core::techniques::progressions::{SolarArcOptions, DEFAULT_PREDICTIVE_ORB};
    /// use kerykeion_core::analysis::aspects::OrbAdjustmentStrategy;
    /// let options = SolarArcOptions::default();
    /// assert_eq!(options.active_points, None);
    /// assert!(options.compute_aspects);
    /// assert_eq!(options.aspect_orb, DEFAULT_PREDICTIVE_ORB);
    /// assert_eq!(options.aspects, None);
    /// assert_eq!(options.point_orb_adjustments, None);
    /// assert_eq!(options.point_orb_adjustment_strategy, OrbAdjustmentStrategy::MaxExplicit);
    /// ```
    fn default() -> Self {
        SolarArcOptions {
            active_points: None,
            compute_aspects: true,
            aspect_orb: DEFAULT_PREDICTIVE_ORB,
            aspects: None,
            point_orb_adjustments: None,
            point_orb_adjustment_strategy: OrbAdjustmentStrategy::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Target conversion
// ---------------------------------------------------------------------------

/// Convert a progression/solar-arc target to Julian Day UT.
///
/// Exactly one of `target_iso_utc` (ISO-8601 UTC timestamp, e.g.
/// `"2026-04-25T00:00:00Z"`) or `target_year` (calendar year; the moment
/// used is January 1st at 00:00 UTC) must be given.
///
/// # Errors
///
/// * Both or neither target → [`crate::foundation::error::KerykeionError::InvalidConfiguration`]
///   (source `KerykeionException`, messages preserved).
/// * Unparseable timestamp, missing timezone or out-of-range year →
///   [`crate::foundation::error::KerykeionError::InvalidDateTime`] /
///   [`crate::foundation::error::KerykeionError::InvalidConfiguration`] with the source texts.
///
/// Standard ISO parsing uses the existing Python-3.14 grammar profile. Ancient
/// text uses the source regex data with Rust Unicode matching and ASCII integer
/// conversion; native fields are limited to i32 years and i64 integers. The
/// Python binding retains its interpreter's parser, Unicode and arbitrary ints.
pub fn target_to_jd(
    target_iso_utc_datetime: Option<&str>,
    target_year: Option<i32>,
) -> Result<f64> {
    target_dates::target(target_iso_utc_datetime, target_year)
}

/// January 1st 00:00 UTC of `target_year` as Julian Day UT.
///
/// Years before 1 CE use the Julian calendar (source `ephe.JUL_CAL`
/// branch); year 1 and later use the proleptic Gregorian calendar.
///
/// Total function: the source wraps its `julday` call in an
/// "Invalid `target_year`" guard, but the wrapped call only fails on
/// non-integer inputs the typed `i32` parameter cannot express, so there
/// is no reachable error arm to preserve.
pub fn target_year_to_jd(target_year: i32) -> f64 {
    target_dates::target(None, Some(target_year))
        .expect("i32 calendar year has a finite Julian Day")
}

/// Map a real-time target moment onto the progressed Julian Day scale
/// (source `_progressed_jd`).
///
/// One real-time tropical year of life maps to one ephemeris day of motion
/// from the birth moment: `progressed = birth + (target - birth) / 365.24219`.
///
/// ```rust
/// use kerykeion_core::techniques::progressions::{progressed_jd, DAYS_PER_TROPICAL_YEAR};
/// let natal = 2451545.0; // J2000
/// let target = natal + DAYS_PER_TROPICAL_YEAR; // one year of life later
/// assert!((progressed_jd(natal, target) - (natal + 1.0)).abs() < 1e-9);
/// ```
pub fn progressed_jd(natal_jd: f64, target_jd: f64) -> f64 {
    target_dates::progressed(natal_jd, target_jd)
}

/// Forward zodiacal difference `target - source` in `[0, 360)` (source
/// solar-arc `_forward_arc_diff`).
///
/// Through [`normalize_degree`], not a bare modulo: a hair-negative
/// difference answers exactly 360.0 under `% 360`, outside the promised
/// range.
pub fn forward_arc_diff(target: f64, source: f64) -> f64 {
    solar_arc::forward(target, source)
}

/// Whether a forward arc sits within `orb` of 0°/360° (source
/// `_is_near_zero_arc`): the tautological self-conjunction guard.
///
/// ```rust
/// use kerykeion_core::techniques::progressions::is_near_zero_arc;
/// assert!(is_near_zero_arc(0.5, 3.0));
/// assert!(is_near_zero_arc(359.5, 3.0));
/// assert!(!is_near_zero_arc(5.0, 3.0));
/// ```
pub fn is_near_zero_arc(arc: f64, orb: f64) -> bool {
    solar_arc::near_zero(arc, orb)
}

// ---------------------------------------------------------------------------
// Julian Day formatting
// ---------------------------------------------------------------------------

/// Format a Julian Day UT as a UTC ISO timestamp (source `_jd_to_utc_iso`).
///
/// CE instants render proleptic-Gregorian with microseconds
/// (`"2026-04-25T00:00:00.000000Z"`, extended `"+YYYYY-..."` past year
/// 9999); BCE instants render Julian-calendar fields with an extended-year
/// sign. Year 0 renders as `"0000"`, never `"-0000"`.
///
/// This mirrors the factory's own `_jd_to_utc_iso` (Julian BCE branch), not
/// the shared predictive `jd_to_iso_utc` helper, which stays proleptic
/// Gregorian for BCE to keep ISO event strings standards-conformant.
///
/// # Errors
///
/// Nonfinite days, dates outside the native i32 calendar representation and
/// invalid primitive fields return [`crate::foundation::error::KerykeionError::InvalidConfiguration`].
/// Floating calendar precision at extreme years is not scientific certification.
///
/// ```rust
/// use kerykeion_core::techniques::progressions::{jd_to_utc_iso, jd_to_date_label};
/// assert_eq!(jd_to_utc_iso(2451545.0).unwrap(), "2000-01-01T12:00:00.000000Z");
/// assert_eq!(jd_to_date_label(2451545.0).unwrap(), "2000-01-01");
/// ```
pub fn jd_to_utc_iso(jd: f64) -> Result<String> {
    target_dates::label(jd, true)
}

/// Format a target Julian Day as the calendar date label used in default
/// progressed-subject names (source `_jd_to_date_label`).
///
/// Uses Gregorian CE and Julian BCE fields, with ties-to-even whole seconds and
/// midnight carry before formatting. Nonfinite days or native calendar/integer
/// capacity failures return [`crate::foundation::error::KerykeionError::InvalidConfiguration`].
pub fn jd_to_date_label(jd: f64) -> Result<String> {
    target_dates::label(jd, false)
}

// ---------------------------------------------------------------------------
// Shared predictive helpers
// ---------------------------------------------------------------------------

/// Collect `(canonical name, longitude)` tuples for the requested points
/// (source predictive `gather_active_points`).
///
/// `None` selects [`DEFAULT_PREDICTIVE_POINTS`]. Points missing from the
/// subject (reduced `active_points`, heliocentric center body, ...) are
/// skipped; repeats collapse case-insensitively keeping the first; unknown
/// names are skipped, exactly like the source `getattr` miss.
///
/// The source's two `active_points` shape refusals (a single string instead
/// of a sequence, non-string entries) are unrepresentable here: the typed
/// `Option<&[String]>` parameter cannot spell either input.
pub fn gather_active_points(
    subject: &Subject,
    active_points: Option<&[String]>,
) -> Vec<(String, f64)> {
    recast::gather_with_settings(subject, active_points, &ProgressionSettings::default())
}

/// Materialise an aspect-settings list with a uniform orb override (source
/// predictive `build_aspect_settings`).
///
/// `None` selects [`PTOLEMAIC_ASPECTS`]; entries follow
/// `DEFAULT_CHART_ASPECTS_SETTINGS` order. Unknown names are ignored by the
/// shared table filter.
///
/// The source's single-string `aspect_filter` refusal is unrepresentable
/// here: the typed `Option<&[String]>` parameter cannot spell that input.
///
/// ```rust
/// use kerykeion_core::techniques::progressions::build_aspect_settings;
/// let settings = build_aspect_settings(3.0, None).expect("finite orb");
/// assert_eq!(settings.len(), 5);
/// assert_eq!(settings[0].name, "conjunction");
/// assert!(build_aspect_settings(f64::NAN, None).is_err());
/// ```
///
/// # Errors
///
/// [`crate::foundation::error::KerykeionError::InvalidConfiguration`] when `orb` is not a finite
/// non-negative number (source `KerykeionException`).
pub fn build_aspect_settings(
    orb: f64,
    aspect_filter: Option<&[String]>,
) -> Result<Vec<AspectSetting>> {
    recast::aspect_settings_with_settings(orb, aspect_filter, &ProgressionSettings::default())
}

// ---------------------------------------------------------------------------
// Secondary progressions
// ---------------------------------------------------------------------------

/// Natal-vs-progressed comparison per point (source `compute_full` tail).
///
/// Every point carried by BOTH subjects participates; the ingress flag is
/// computed here so no consumer re-derives it by comparing sign strings.
pub fn progressed_points(natal: &Subject, progressed: &Subject) -> Vec<ProgressedPoint> {
    recast::points(natal, progressed)
}

/// Progressed-to-natal cross-aspects between two built subjects (source
/// `compute_full` aspect loop).
///
/// `progressed_points` move against the natal subject's own
/// `active_points`; the closest qualifying aspect wins per pair (see
/// [`crate::analysis::aspects::get_aspect_from_two_points`]).
///
/// # Errors
///
/// Forwards orb-table validation and per-pair resolution failures
/// (non-finite deltas, `sum` overflow).
pub fn progressed_to_natal_aspects(
    natal: &Subject,
    progressed: &Subject,
    options: &ProgressionOptions,
) -> Result<Vec<ProgressedToNatalAspect>> {
    recast::aspects(natal, progressed, options)
}

/// Assemble the full result from two built subjects and their Julian Days
/// (source `compute_full` payload construction; no backend involved).
///
/// Pure counterpart of [`compute_secondary_full`]: conformance replays
/// reference progressed subjects through this function exactly.
pub fn secondary_full_from_subjects(
    natal: &Subject,
    progressed: Subject,
    target_jd: f64,
    progressed_jd_value: f64,
    options: &ProgressionOptions,
) -> Result<SecondaryProgressionsResult> {
    recast::assemble(natal, progressed, target_jd, progressed_jd_value, options)
}

/// Build the secondary-progressed chart for `natal` at the requested target
/// moment (source `SecondaryProgressionFactory.compute`).
///
/// All calculation settings (zodiac type, sidereal mode, house system,
/// perspective, altitude, active points, custom ayanamsa, dignities /
/// nakshatra / Gauquelin / local-space / nutation enrichment inferred from
/// the populated natal fields, fixed-star channel) are carried from the
/// natal subject, so the progressed chart stays consistent with it.
///
/// Two source guards have no Rust arm by construction: the missing-Julian-Day
/// and missing-longitude/latitude refusals (`Subject.julian_day/lng/lat`
/// are infallible `f64` fields, so a subject without them cannot exist).
///
/// # Errors
///
/// * Target selection failures (see [`target_to_jd`]).
/// * Backend recast failures (coverage, configuration) propagate from
///   [`create_subject`].
pub fn compute_progressed_subject<B: EphemerisBackend + ?Sized>(
    backend: &B,
    natal: &Subject,
    target_iso_utc_datetime: Option<&str>,
    target_year: Option<i32>,
    progressed_subject_name: Option<&str>,
) -> Result<Subject> {
    recast::compute(
        backend,
        natal,
        target_iso_utc_datetime,
        target_year,
        progressed_subject_name,
    )
}

/// Build the progressed chart with optional progressed-to-natal aspects
/// (source `SecondaryProgressionFactory.compute_full`).
///
/// Wraps [`compute_progressed_subject`] and adds the cross-chart aspect
/// detection; the progressed angles follow the same Q2/daily-houses
/// convention (progressed MC ≈ 360°/year).
///
/// The result carries two distinct timestamps: `target_iso_utc_datetime`
/// renders the requested target moment, `ephemeris_iso_utc_datetime`
/// renders the progressed (birth + life-in-days) moment actually looked up
/// in the ephemeris — the source `_jd_to_utc_iso` of each respective JD.
///
/// # Errors
///
/// See [`compute_progressed_subject`]; orb-table failures propagate from
/// [`progressed_to_natal_aspects`].
pub fn compute_secondary_full<B: EphemerisBackend + ?Sized>(
    backend: &B,
    natal: &Subject,
    target_iso_utc_datetime: Option<&str>,
    target_year: Option<i32>,
    progressed_subject_name: Option<&str>,
    options: &ProgressionOptions,
) -> Result<SecondaryProgressionsResult> {
    recast::full(
        backend,
        natal,
        target_iso_utc_datetime,
        target_year,
        progressed_subject_name,
        options,
    )
}

// ---------------------------------------------------------------------------
// Solar arc
// ---------------------------------------------------------------------------

/// Solar arc, target JD and progressed Sun speed at the progressed instant
/// (source `SolarArcFactory._compute_arc`).
///
/// # Errors
///
/// * Both/neither target → "Pass exactly one of ..." (the source
///   `_compute_arc` triple-check, which reports this text for both cases).
/// * Missing natal or progressed Sun → the source "missing the Sun"
///   messages.
pub fn compute_arc<B: EphemerisBackend + ?Sized>(
    backend: &B,
    natal: &Subject,
    target_iso_utc_datetime: Option<&str>,
    target_year: Option<i32>,
) -> Result<(f64, f64, Option<f64>)> {
    solar_arc::arc(backend, natal, target_iso_utc_datetime, target_year)
}

/// Direct every requested natal point forward by `arc` (source
/// `SolarArcFactory.compute` point loop; no backend involved).
///
/// Each directed longitude is `normalize_degree(natal + arc)` — the pin's
/// `_normalise_long` role: its input is a sum of non-negative quantities
/// (both operands already in `[0, 360)`), routed through the shared rule
/// rather than a bare modulo all the same. Raw finite negative inputs retain
/// their floor-selected natal sign before coordinate normalization.
///
/// # Panics
///
/// This compatibility signature cannot return a checked error. Nonfinite or
/// native integer-capacity failures panic explicitly; checked application
/// consumers use the same owner through [`try_directed_points`]. These invalid
/// domains are not a successful Source projection under the legacy shape.
pub fn directed_points(
    natal: &Subject,
    solar_arc: f64,
    active_points: Option<&[String]>,
) -> Vec<SolarArcDirectedPoint> {
    try_directed_points(natal, solar_arc, active_points)
        .expect("finite native directed-point inputs")
}

/// Checked directed-point projection through the shared raw sign/model stage.
///
/// Longitudes are degrees; coordinate normalization follows addition, while
/// natal signs use the raw floor quotient. Nonfinite/native integer capacity
/// fails explicitly instead of producing a plausible sign. No backend is used.
pub fn try_directed_points(
    natal: &Subject,
    solar_arc: f64,
    active_points: Option<&[String]>,
) -> Result<Vec<SolarArcDirectedPoint>> {
    solar_arc::points(natal, solar_arc, active_points)
}

/// Directed-to-natal cross-aspects for precomputed directed positions
/// (source `SolarArcFactory.compute` aspect loop, no backend involved).
///
/// The moving side is the caller-supplied directed list (drawn from
/// `options.active_points`); the receiving side is the natal subject's own
/// `active_points` — the same split the pin builds as `directed_sources`
/// vs `natal_targets`.
///
/// The tautological self-conjunction (a directed point against its own
/// natal position) is skipped with the SAME effective orb the detection
/// uses — a per-pair widening would otherwise let it slip past a guard
/// sized only to the base orb. The guard clamps the SUM like detection
/// does; for aspect-keyed tables the conjunction's own extra is resolved
/// directly (never read from the per-aspect map, which only covers enabled
/// aspects).
///
/// # Errors
///
/// Forwards orb-table validation and per-pair resolution failures.
pub fn directed_to_natal_aspects(
    natal: &Subject,
    directed: &[(String, f64)],
    solar_arc: f64,
    options: &SolarArcOptions,
) -> Result<Vec<SolarArcDirectedAspect>> {
    solar_arc::contacts(natal, directed, solar_arc, options)
}

/// Compute the solar arc and the directed-to-natal aspect picture from a
/// known progressed Sun (no backend involved).
///
/// Pure counterpart of [`compute_solar_arc`]: conformance replays reference
/// progressed-Sun positions through this function exactly.
pub fn solar_arc_from_progressed_sun(
    natal: &Subject,
    progressed_sun_abs_pos: f64,
    target_jd: f64,
    options: &SolarArcOptions,
) -> Result<SolarArcResult> {
    solar_arc::from_sun(natal, progressed_sun_abs_pos, target_jd, options)
}

/// Compute the solar arc and directed-to-natal aspect picture for a natal
/// subject at a target moment (source `SolarArcFactory.compute`).
///
/// The arc advances every directed point at ~1°/year (the Sun's mean rate),
/// preserving the natal inter-point geometry; house cusps and angles in
/// the natal subject stay untouched. The moving side comes from
/// `options.active_points`, the receiving side from the natal subject's own
/// `active_points`; the returned timestamp renders `target_jd` with the same
/// `_jd_to_utc_iso` formatter the secondary path uses.
///
/// # Errors
///
/// See [`compute_arc`]; orb-table failures propagate from
/// [`directed_to_natal_aspects`].
pub fn compute_solar_arc<B: EphemerisBackend + ?Sized>(
    backend: &B,
    natal: &Subject,
    target_iso_utc_datetime: Option<&str>,
    target_year: Option<i32>,
    options: &SolarArcOptions,
) -> Result<SolarArcResult> {
    solar_arc::compute(
        backend,
        natal,
        target_iso_utc_datetime,
        target_year,
        options,
    )
}

/// Shift a cloned natal subject forward by a known arc (no backend
/// involved).
///
/// Every directable field (the 53 source `_DIRECTABLE_FIELDS` entries) moves to
/// `normalize(long + arc)` with
/// recomputed sign/position/quality/element/emoji, a shared directed speed
/// (degrees per real-time day) and cleared motion classification. Stale
/// position-derived enrichments (essential dignity, decan/term rulers,
/// nakshatra fields, azimuth/altitude, Gauquelin sector) are nulled — after
/// the shift they would describe a longitude the point no longer occupies
/// (the same triple the relocation factory nulls when it moves a chart).
/// House cusps stay on the natal frame and each directed point is
/// re-housed against them; at a zero arc an angle still on its cusp keeps
/// that house instead of hiding behind coincident cusps. The clone is named
/// `"{natal} (directed)"` (source `f"{natal_subject.name} (directed)"`).
/// Active midpoints carried by the natal subject are recomputed against the
/// directed planets (source `compute_directed_subject` tail): each retained
/// `A_B_Midpoint` name is mapped back to its `A_B` pair key via
/// `midpoint_name_to_pair_key` and the whole channel is rebuilt with
/// [`MidpointFactory::compute_active_midpoint_points`] over the directed
/// clone, so the outer ring renders directed midpoint glyphs rather than
/// stale natal ones. An empty channel stays empty.
///
/// # Errors
///
/// Invalid rebuilt midpoint conversion or canonical point construction fails
/// explicitly; valid directed coordinates and all other stages are unchanged.
pub fn directed_subject_from_arc(
    natal: &Subject,
    solar_arc: f64,
    directed_speed: f64,
) -> Result<Subject> {
    solar_arc::directed_from_arc(natal, solar_arc, directed_speed)
}

/// Return a copy of `natal` with every directable point shifted forward by
/// the solar arc (source `SolarArcFactory.compute_directed_subject`).
///
/// The four angles ARE directed (consistent with [`compute_solar_arc`});
/// only the house cusps stay on the natal frame (inner ring = natal, outer
/// ring = directed, houses fixed). Directed speeds are degrees per
/// real-time day; one ephemeris day corresponds to one tropical year of
/// life, hence `directed_speed = progressed Sun speed / 365.24219`.
///
/// # Errors
///
/// Missing progressed-Sun speed fails (source `KerykeionException`); see
/// [`compute_arc`] for the remaining target/Sun errors.
pub fn compute_directed_subject<B: EphemerisBackend + ?Sized>(
    backend: &B,
    natal: &Subject,
    target_iso_utc_datetime: Option<&str>,
    target_year: Option<i32>,
) -> Result<Subject> {
    solar_arc::directed(backend, natal, target_iso_utc_datetime, target_year)
}

// ---------------------------------------------------------------------------
// Unit tests (backend-free)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::angles::{julian_day_from_utc, julian_day_julian_calendar};

    #[test]
    fn nonfinite_jd_has_no_successful_calendar_label() {
        assert!(jd_to_utc_iso(f64::NAN).is_err());
    }

    #[test]
    fn directed_natal_sign_uses_source_floor_before_modulo() {
        let mut natal: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-chartdata/first_subject.json"
        )))
        .unwrap();
        for position in [-1e-20, -f64::from_bits(1)] {
            natal.sun.as_mut().unwrap().abs_pos = position;
            let result = directed_points(&natal, 10.0, Some(&["Sun".into()]));
            assert_eq!(result[0].natal_sign, "Pis");
        }
    }

    #[test]
    fn checked_directed_points_refuses_nonfinite_and_native_integer_capacity() {
        let mut natal: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-chartdata/first_subject.json"
        )))
        .unwrap();
        for position in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300] {
            natal.sun.as_mut().unwrap().abs_pos = position;
            assert!(try_directed_points(&natal, 10.0, Some(&["Sun".into()])).is_err());
            assert!(
                solar_arc_from_progressed_sun(&natal, 12.0, 2451545.0, &SolarArcOptions::default())
                    .is_err()
            );
        }
    }

    #[test]
    #[should_panic(expected = "finite native directed-point inputs")]
    fn legacy_directed_points_has_no_successful_nonfinite_projection() {
        let mut natal: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-chartdata/first_subject.json"
        )))
        .unwrap();
        natal.sun.as_mut().unwrap().abs_pos = f64::NAN;
        let _ = directed_points(&natal, 10.0, Some(&["Sun".into()]));
    }

    #[test]
    fn tropical_year_constant() {
        assert_eq!(DAYS_PER_TROPICAL_YEAR, 365.24219);
    }

    #[test]
    fn progressed_jd_maps_years_to_days() {
        let natal = 2_449_000.0;
        let target = natal + 36.0 * DAYS_PER_TROPICAL_YEAR;
        assert!((progressed_jd(natal, target) - (natal + 36.0)).abs() < 1e-9);
        assert_eq!(progressed_jd(natal, natal), natal);
        // Pre-birth targets progress backwards.
        assert!(progressed_jd(natal, natal - DAYS_PER_TROPICAL_YEAR) < natal);
    }

    #[test]
    fn target_selection_errors_match_source() {
        let both = target_to_jd(Some("2026-01-01T00:00:00Z"), Some(2026)).unwrap_err();
        assert_eq!(
            both.to_string(),
            "Pass exactly one of `target_iso_utc_datetime` or `target_year`."
        );
        let neither = target_to_jd(None, None).unwrap_err();
        assert_eq!(
            neither.to_string(),
            "Pass one of `target_iso_utc_datetime` or `target_year`."
        );
    }

    #[test]
    fn target_year_branches_match_source() {
        assert_eq!(
            target_to_jd(None, Some(2026)).unwrap(),
            julian_day_from_utc(2026, 1, 1, 0, 0, 0, 0)
        );
        assert_eq!(
            target_to_jd(None, Some(0)).unwrap(),
            julian_day_julian_calendar(0, 1, 1, 0.0)
        );
        assert_eq!(
            target_to_jd(None, Some(-100)).unwrap(),
            julian_day_julian_calendar(-100, 1, 1, 0.0)
        );
        // Full typed input capacity reaches the shared calendar primitive,
        // without the old i32 year-adjustment intermediate overflow.
        for year in [i32::MIN, i32::MAX] {
            assert!(target_year_to_jd(year).is_finite());
            assert_eq!(
                target_to_jd(None, Some(year)).unwrap(),
                target_year_to_jd(year)
            );
        }
    }

    #[test]
    fn iso_zulu_matches_calendar_formula() {
        let jd = target_to_jd(Some("2026-04-25T00:00:00Z"), None).unwrap();
        assert_eq!(
            jd,
            julian_day_from_utc(2026, 4, 25, 0, 0, 0, 0),
            "a Zulu midnight is the UTC civil instant itself"
        );
    }

    #[test]
    fn iso_offset_shifts_to_utc() {
        let zulu = target_to_jd(Some("2026-04-25T12:00:00Z"), None).unwrap();
        let plus_two = target_to_jd(Some("2026-04-25T14:00:00+02:00"), None).unwrap();
        assert!(
            (zulu - plus_two).abs() < 1e-9,
            "14:00+02:00 is 12:00Z: {zulu} vs {plus_two}"
        );
        let compact = target_to_jd(Some("2026-04-25T14:00:00+0200"), None).unwrap();
        assert!((zulu - compact).abs() < 1e-9);
        let space = target_to_jd(Some("2026-04-25 12:00:00Z"), None).unwrap();
        assert!((zulu - space).abs() < 1e-9);
        let frac = target_to_jd(Some("2026-04-25T12:00:00.5Z"), None).unwrap();
        assert!((frac - zulu - 0.5 / 86_400.0).abs() < 1e-9);
    }

    #[test]
    fn iso_naive_and_garbage_errors_match_source() {
        let naive = target_to_jd(Some("2026-04-25T00:00:00"), None).unwrap_err();
        assert_eq!(
            naive.to_string(),
            "`target_iso_utc_datetime` must include `Z` or an explicit UTC offset."
        );
        let garbage = target_to_jd(Some("not-a-dateZ"), None).unwrap_err();
        assert_eq!(
            garbage.to_string(),
            "Invalid `target_iso_utc_datetime`: 'not-a-dateZ'"
        );
        let feb30 = target_to_jd(Some("2026-02-30T00:00:00Z"), None).unwrap_err();
        assert_eq!(
            feb30.to_string(),
            "Invalid `target_iso_utc_datetime`: '2026-02-30T00:00:00Z'"
        );
        let bad_offset = target_to_jd(Some("2026-04-25T00:00:00+25:00"), None).unwrap_err();
        assert_eq!(
            bad_offset.to_string(),
            "Invalid `target_iso_utc_datetime`: '2026-04-25T00:00:00+25:00'"
        );
    }

    #[test]
    fn iso_bce_extended_year() {
        let jd = target_to_jd(Some("-0500-03-21T12:00:00Z"), None).unwrap();
        assert_eq!(jd, julian_day_julian_calendar(-500, 3, 21, 12.0));
        // Year zero renders unsigned.
        assert!(jd_to_utc_iso(jd).unwrap().starts_with("-0500-03-21"));
        let year_zero = target_to_jd(Some("0000-01-01T00:00:00Z"), None).unwrap();
        assert_eq!(
            year_zero,
            julian_day_julian_calendar(0, 1, 1, 0.0),
            "year 0000 takes the Julian branch"
        );
        assert!(jd_to_utc_iso(year_zero).unwrap().starts_with("0000-01-01"));
        assert!(!jd_to_utc_iso(year_zero).unwrap().starts_with("-0000"));
    }

    #[test]
    fn utc_iso_round_trips_through_parser() {
        for jd in [2_451_545.0, 2_460_000.5, 2_462_000.123] {
            let text = jd_to_utc_iso(jd).unwrap();
            let back = target_to_jd(Some(text.as_str()), None).unwrap();
            assert!(
                (back - jd).abs() <= 0.6 / 86_400.0,
                "second-rounded round trip: {jd} -> {text} -> {back}"
            );
        }
    }

    #[test]
    fn date_label_uses_calendar_branches() {
        assert_eq!(
            jd_to_date_label(julian_day_from_utc(2026, 4, 25, 0, 0, 0, 0)).unwrap(),
            "2026-04-25"
        );
        assert_eq!(
            jd_to_date_label(julian_day_julian_calendar(-500, 3, 21, 12.0)).unwrap(),
            "-0500-03-21"
        );
    }

    #[test]
    fn forward_arc_wraps_without_360_leak() {
        assert_eq!(forward_arc_diff(10.0, 350.0), 20.0);
        assert_eq!(forward_arc_diff(350.0, 10.0), 340.0);
        assert_eq!(forward_arc_diff(100.0, 100.0), 0.0);
        // A hair-negative difference must answer 0, not 360.
        assert_eq!(forward_arc_diff(10.0, 10.0 + 1e-15), 0.0);
    }

    #[test]
    fn near_zero_arc_covers_both_edges() {
        assert!(is_near_zero_arc(0.5, 3.0));
        assert!(is_near_zero_arc(359.5, 3.0));
        assert!(!is_near_zero_arc(5.0, 3.0));
        assert!(!is_near_zero_arc(355.0, 3.0));
    }

    #[test]
    fn aspect_settings_default_to_ptolemaic_flat_orb() {
        let settings = build_aspect_settings(3.0, None).unwrap();
        let names: Vec<&str> = settings
            .iter()
            .map(|setting| setting.name.as_str())
            .collect();
        assert_eq!(
            names,
            vec!["conjunction", "sextile", "square", "trine", "opposition"]
        );
        assert!(settings.iter().all(|setting| setting.orb == 3.0));
        // Degrees follow DEFAULT_CHART_ASPECTS_SETTINGS order.
        let degrees: Vec<i32> = settings.iter().map(|setting| setting.degree).collect();
        assert_eq!(degrees, vec![0, 60, 90, 120, 180]);
    }

    #[test]
    fn aspect_settings_reject_bad_orb() {
        assert!(build_aspect_settings(f64::NAN, None).is_err());
        assert!(build_aspect_settings(-1.0, None).is_err());
        let filtered = build_aspect_settings(1.5, Some(&["trine".to_owned()])).unwrap();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].name, "trine");
    }
}
