//! Foundation data models: points, subjects, warnings and lunar phase.
//!
//! Sources at the pinned source: `kerykeion.schemas.models`
//! (`KerykeionPointModel`, `AstrologicalBaseModel`,
//! `AstrologicalSubjectModel`, `EphemerisWarningModel`,
//! `PolarHouseFallbackModel`, `LunarPhaseModel`).
//!
//! JSON field names match the Python models exactly (all `snake_case`):
//! serialization round-trips against the same payloads. Optional fields
//! distinguish *absent* (`None` — point not requested or not computed) from
//! present, mirroring the source `Optional[...] = None` declarations.
//! Optional point fields omit `None` (the pin's `exclude_none=True` shape).
//! The optional location/instant fields in [`BaseMetadata`] preserve explicit
//! nulls; neither representation supplies a missing observation or location.
//! Required houses (`first_house` .. `twelfth_house`) are non-optional.

/// Canonical input admission for the sign-number literal.
pub(crate) mod point_sign_number;

/// Ordered fallback and effective-field policies shared with live model bindings.
pub mod house_defaults;

/// Shared current-name lookup over typed and borrowed canonical star records.
pub mod star_lookup;

/// Borrow the same dated/base point and configuration owners for native policy.
mod subject_ref;
pub use subject_ref::SubjectRef;

use serde::{Deserialize, Serialize};

use crate::foundation::enums::ZodiacType;
use crate::foundation::enums::{Element, HouseName, Quality, Sign};
use crate::foundation::points::{
    AstrologicalPoint, LunarPhaseEmoji, LunarPhaseName, LunarPhaseStage, MotionState, PointType,
};
use crate::foundation::systems::{HouseSystem, Perspective, SiderealMode};

/// A chart point: planet, angle, house cusp, Lot, star or midpoint.
///
/// Built from an absolute ecliptic longitude by
/// [`crate::foundation::angles::point_from_degree`]; enrichment (house placement,
/// retrograde flag, provenance) is applied by the subject factory.
/// Numeric JSON fields reuse shared non-strict scalar admission, with explicit
/// finite-float and signed-i64 capacity errors. Optional nulls remain absent;
/// required fields and nominal literals retain their declaration admission.
/// Optional integer metadata retains signed model values; the calculating
/// dignity/nakshatra services keep their own narrower result domains.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartPoint {
    /// Point name (`"Sun"`, `"Medium_Coeli"`, `"First_House"`, ...).
    pub name: String,
    /// Modal quality of the hosting sign.
    pub quality: Quality,
    /// Element of the hosting sign.
    pub element: Element,
    /// Hosting zodiac sign.
    pub sign: Sign,
    /// Zero-based sign-number literal (Aries = 0). Serde admits exactly
    /// the twelve canonical values, including equal boolean/integral-float input.
    #[serde(deserialize_with = "point_sign_number::deserialize")]
    pub sign_num: u8,
    /// Position within the sign in [0, 30) degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub position: f64,
    /// Absolute ecliptic longitude in [0, 360) degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub abs_pos: f64,
    /// Sign glyph.
    pub emoji: String,
    /// What kind of object this is.
    pub point_type: PointType,
    /// House containing the point, if placed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub house: Option<HouseName>,
    /// True when the ecliptic daily motion is negative.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub retrograde: Option<bool>,
    /// Daily motion in degrees/day along the ecliptic (negative = retrograde).
    /// Populated for planets, house cusps, and fixed stars.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub speed: Option<f64>,
    /// Motion classified against the mean daily motion (planets only,
    /// Earth-centered perspectives only).
    ///
    /// A station is named for the turn it makes: `stationary_retrograde`
    /// opens the retrograde phase, `stationary_direct` closes it, falling
    /// back to plain `stationary` when the direction of the turn cannot be
    /// resolved. Populated for the ten planets in Earth-centered
    /// perspectives; `None` elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_state: Option<MotionState>,
    /// Declination in degrees north (+)/south (−) of the celestial equator.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub declination: Option<f64>,
    /// Ecliptic latitude in degrees north (+)/south (−) of the ecliptic.
    ///
    /// The body's true distance off the ecliptic (the Sun sits near 0; the
    /// Moon reaches ±5°, Pluto ±17°). Populated for planets and bodies;
    /// feeds the local-space azimuth/altitude.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub ecliptic_latitude: Option<f64>,
    /// Apparent visual magnitude (fixed stars only; lower = brighter).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub magnitude: Option<f64>,
    /// Ephemeris or derivation source selected for this point (for example
    /// LEB, SPK, Skyfield, Analytical, Derived).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Machine-readable source class (`ephemeris`, `analytical`,
    /// `numerical-model`, `approximate`, `mixed`, `Derived`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub precision_class: Option<String>,
    /// First Julian Day covered by the selected source, when reported.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub ephemeris_coverage_start_jd: Option<f64>,
    /// Last Julian Day covered by the selected source, when reported.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub ephemeris_coverage_end_jd: Option<f64>,
    /// Whether the active source artifact passed the backend review gate.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub source_reviewed: Option<bool>,
    /// Nearest chart point for fixed-star discovery results (`None` for
    /// ordinary subject points; source `KerykeionPointModel.near_point`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub near_point: Option<String>,
    /// Orb from the nearest chart point in discovery results, degrees.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub orb: Option<f64>,
    /// Aspect name for discovery results (always `"conjunction"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect: Option<String>,
    /// Ecliptic longitude mirror for discovery consumers (equals `abs_pos`).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub longitude: Option<f64>,
    /// Ecliptic latitude mirror for discovery results (equals
    /// `ecliptic_latitude` when known).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub latitude: Option<f64>,
    /// Degree-within-sign mirror for discovery consumers (equals `position`).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub degree: Option<f64>,
    /// Gauquelin sector (1–36), when computed.
    ///
    /// Sectors run clockwise from the eastern horizon; sectors near 1 and
    /// 36 (the "plus zones") are traditionally read as the most powerful.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub gauquelin_sector: Option<f64>,
    /// Compass bearing in degrees (0 = South, 90 = West,
    /// 180 = North, 270 = East). Populated with the local-space calculation.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub azimuth: Option<f64>,
    /// Altitude above the horizon in degrees (positive = above, negative =
    /// below). Populated with the local-space calculation.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub altitude_above_horizon: Option<f64>,
    /// True when `|declination|` exceeds the true obliquity of the date.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_out_of_bounds: Option<bool>,
    /// Decan number (1–3) within the sign, each spanning 10 degrees, when
    /// dignities were computed.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub decan_number: Option<i64>,
    /// Ruling planet of the Chaldean decan, when dignities were computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decan_ruler: Option<String>,
    /// Ruling planet of the Egyptian term (bound), when computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term_ruler: Option<String>,
    /// Highest active essential dignity (`"Domicile"`, `"Exaltation"`,
    /// `"Detriment"`, `"Fall"`, `"Peregrine"`, ...), when computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub essential_dignity: Option<String>,
    /// Net Ptolemaic essential dignity score (−9 to +11), when computed.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub dignity_score: Option<i64>,
    /// Nakshatra (Vedic lunar mansion) name, e.g. `"Rohini"`, when computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nakshatra: Option<String>,
    /// Nakshatra number (1–27), when computed.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub nakshatra_number: Option<i64>,
    /// Pada (quarter) within the nakshatra (1–4), each spanning 3°20', when
    /// computed.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub nakshatra_pada: Option<i64>,
    /// Vimsottari Dasha lord of the nakshatra, when computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nakshatra_lord: Option<String>,
}

impl ChartPoint {
    /// Typed point name, if it is a member of [`AstrologicalPoint`].
    ///
    /// House cusps and catalog stars carry names outside that enumeration
    /// and return `None`.
    pub fn point_name(&self) -> Option<AstrologicalPoint> {
        self.name.parse().ok()
    }
}

/// A requested optional point omitted after source selection failed, or a
/// source fallback recorded while keeping the point.
///
/// Backend exception text stays in the log; the public record carries only
/// the stable `code` (`date_outside_ephemeris_coverage`,
/// `unsupported_by_backend`, `ephemeris_calculation_failed`, plus
/// `ephemeris_source_fallback` for served-but-not-requested data), the point
/// name, the backend body id and the requested Julian Day.
///
/// The `ephemeris_source_fallback` code is the non-silent-fallback record:
/// the point *is* present (it stays in `active_points`), but the backend
/// served a different source than requested. The human-readable `message` names both
/// the requested and the actual source.
///
/// Body-id convention for fallback records: real backend ids for positions,
/// `-1` for the fixed-star channel (the star request body id), `-2` for the
/// `houses` house-ring pseudo-point (house geometry has no single body id
/// and is not a member of `active_points`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EphemerisWarning {
    /// Machine-readable omission reason.
    pub code: String,
    /// Requested point name.
    pub point_name: String,
    /// Backend body identifier.
    /// Stored as plain model integer metadata; backend calls retain their own domain.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub body_id: i64,
    /// Requested Julian Day (UT).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub requested_jd: f64,
    /// Human-readable explanation (no backend internals).
    pub message: String,
    /// Coverage window start, when the backend reports one.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub coverage_start_jd: Option<f64>,
    /// Coverage window end, when the backend reports one.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub coverage_end_jd: Option<f64>,
}

/// A house system substituted because the requested one is undefined at the
/// observer's latitude.
///
/// Quadrant systems (Placidus, Koch, ...) divide the semi-diurnal arc of an
/// ecliptic degree; inside the polar circle some degrees never rise or set,
/// so the division does not exist. The chart is still cast: the default
/// strategy recomputes the *cusps* with Porphyry at the real latitude while
/// the angles (ASC/MC/DSC/IC/Vertex) stay exact — they are intersections of
/// the ecliptic with the horizon and meridian and do not depend on a house
/// system — and this record declares the trade.
/// `houses_system_identifier` on the subject keeps the request; the
/// [`Subject::effective_house_system`] accessors answer what the cusps came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolarHouseFallback {
    /// `"substitute_system"` or `"clamp_latitude"`.
    pub strategy: String,
    /// Requested system identifier (e.g. `"P"`).
    pub requested_house_system_identifier: String,
    /// Requested system name, when the backend reports one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_house_system_name: Option<String>,
    /// System actually used for the cusps (e.g. `"O"`).
    pub used_house_system_identifier: String,
    /// Used system name, when the backend reports one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_house_system_name: Option<String>,
    /// The real observer latitude, always preserved.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub latitude: f64,
    /// Latitude the successful call ran at (equal to `latitude` under
    /// `substitute_system`; the clamped polar limit under `clamp_latitude`).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub used_latitude: f64,
    /// Polar-circle threshold for the epoch's obliquity, when reported.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub threshold: Option<f64>,
    /// True obliquity used to derive the threshold, when reported.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub obliquity: Option<f64>,
    /// Which chart products changed (e.g. `["house_cusps"]`).
    #[serde(default)]
    pub affects: Vec<String>,
    /// Human-readable explanation of the substitution.
    pub message: String,
}

/// Lunar-phase summary attached to a subject.
///
/// Every field but `moon_phase` derives from `degrees_between_s_m` (the
/// anti-clockwise Moon − Sun separation) through windows centered on the
/// events they name; the 1–28 lunation day keeps its historical bin meaning
/// and is not the name's source.
///
/// Legacy documents without `major_phase`/`stage` derive them through the
/// shared before-validator policy before scalar conversion. Explicit phase
/// values remain required literals. Numeric fields reuse shared non-strict
/// admission with checked finite-float and signed-i64 capacity limits.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LunarPhase {
    /// Anti-clockwise Sun–Moon separation in degrees.
    pub degrees_between_s_m: f64,
    /// Caller-supplied model day. Factory values are 1–28; documents retain
    /// the Source declaration's signed integer without an added range rule.
    pub moon_phase: i64,
    /// Phase glyph.
    pub moon_emoji: LunarPhaseEmoji,
    /// Phase name from the event-centered windows.
    pub moon_phase_name: LunarPhaseName,
    /// Nearest of the four major phases.
    pub major_phase: LunarPhaseName,
    /// Waxing before the opposition, waning after it.
    pub stage: LunarPhaseStage,
}

/// Opaque canonical lunar fields after the shared before-validator stage.
///
/// Deserialize this existing declaration only after
/// [`LunarPhase::prepare_model_document`] for legacy documents. It retains the
/// six required field types and literal validation, without another model
/// schema or serializer. The two ordinary numeric fields reuse shared
/// non-strict scalar admission; this projection does not derive missing fields.
/// Failed field admission returns that deserializer's original error. Convert
/// the completed projection into [`LunarPhase`] without further computation.
#[derive(Deserialize)]
pub struct LunarPhaseFields {
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    degrees_between_s_m: f64,
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    moon_phase: i64,
    moon_emoji: LunarPhaseEmoji,
    moon_phase_name: LunarPhaseName,
    major_phase: LunarPhaseName,
    stage: LunarPhaseStage,
}
impl LunarPhase {
    /// Prepare an owned lunar document before any scalar field conversion.
    ///
    /// Reuse the canonical before-validator: numeric raw separation may fill
    /// absent major_phase/stage, while string and boolean inputs do not trigger
    /// derivation. Explicit values, including null, are never replaced. No
    /// scalar coercion, IO, backend calculation or field validation occurs here.
    /// Pass the result through [`LunarPhaseFields`] using the chosen decoder.
    ///
    /// # Errors
    /// Propagates the shared native derivation/owned-document errors unchanged.
    /// The decoder still owns required fields, literal checks and scalar limits.
    pub fn prepare_model_document(
        document: serde_json::Value,
    ) -> crate::foundation::error::Result<serde_json::Value> {
        crate::foundation::model_validation::inputs::admission::lunar_document(document)
    }
}
impl From<LunarPhaseFields> for LunarPhase {
    /// Pack the already admitted canonical fields without additional validation.
    fn from(fields: LunarPhaseFields) -> Self {
        Self {
            degrees_between_s_m: fields.degrees_between_s_m,
            moon_phase: fields.moon_phase,
            moon_emoji: fields.moon_emoji,
            moon_phase_name: fields.moon_phase_name,
            major_phase: fields.major_phase,
            stage: fields.stage,
        }
    }
}
impl<'de> Deserialize<'de> for LunarPhase {
    /// Apply legacy defaults first, then retain normal enum/field failures.
    /// No live model or provider is serialized through this owned JSON path.
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let document = serde_json::Value::deserialize(deserializer)?;
        let document =
            crate::foundation::model_validation::inputs::admission::lunar_document(document)
                .map_err(serde::de::Error::custom)?;
        let fields: LunarPhaseFields =
            serde_json::from_value(document).map_err(serde::de::Error::custom)?;
        Ok(Self {
            degrees_between_s_m: fields.degrees_between_s_m,
            moon_phase: fields.moon_phase,
            moon_emoji: fields.moon_emoji,
            moon_phase_name: fields.moon_phase_name,
            major_phase: fields.major_phase,
            stage: fields.stage,
        })
    }
}

/// Nutation and obliquity of the Earth's axis at the chart moment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NutationObliquity {
    /// True (apparent) obliquity of the ecliptic, degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub true_obliquity: f64,
    /// Mean obliquity (without nutation), degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub mean_obliquity: f64,
    /// Nutation in longitude (Δψ), degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub nutation_longitude: f64,
    /// Nutation in obliquity (Δε), degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub nutation_obliquity: f64,
}

/// Required location, instant and civil metadata of a natal/event subject.
///
/// Plain stored calendar integers are not normalized. Calculating services check
/// their own capacity and calendar domain. Missing/null required fields remain
/// errors; this type deliberately has no default instance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DatedMetadata {
    /// City name.
    pub city: String,
    /// Nation code.
    pub nation: String,
    /// Longitude in decimal degrees (east positive).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub lng: f64,
    /// Latitude in decimal degrees (north positive).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub lat: f64,
    /// IANA timezone key.
    pub tz_str: String,
    /// Local datetime in ISO 8601 format.
    pub iso_formatted_local_datetime: String,
    /// UTC datetime in ISO 8601 format.
    pub iso_formatted_utc_datetime: String,
    /// Julian Day (UT) of the chart moment.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub julian_day: f64,
    /// English weekday name (stable literal, never locale-dependent).
    pub day_of_week: String,
    /// Birth/event year metadata (astronomical numbering: 0 = 1 BCE).
    ///
    /// The five split calendar fields preserve plain signed model integers.
    /// Deserialization and display do not validate or normalize civil ranges;
    /// calculating services check their own input capacity and calendar domain.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub year: i64,
    /// Birth/event month metadata; calculated subjects normally use 1–12.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub month: i64,
    /// Birth/event day-of-month metadata.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub day: i64,
    /// Birth/event hour metadata; calculated subjects normally use 0–23.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub hour: i64,
    /// Birth/event minute metadata; calculated subjects normally use 0–59.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub minute: i64,
}

/// Optional location and instant metadata of the shared Source base model.
///
/// Omitted and explicit-null values stay absent. ISO strings remain nominal
/// text: admitting a model does not parse a time, resolve a place or calculate.
/// The five natal civil fields are not part of this type or its serialization.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BaseMetadata {
    /// City name.
    #[serde(default)]
    pub city: Option<String>,
    /// Nation code.
    #[serde(default)]
    pub nation: Option<String>,
    /// Longitude in decimal degrees (east positive).
    #[serde(default)]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub lng: Option<f64>,
    /// Latitude in decimal degrees (north positive).
    #[serde(default)]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub lat: Option<f64>,
    /// IANA timezone key.
    #[serde(default)]
    pub tz_str: Option<String>,
    /// Local datetime in ISO 8601 format.
    #[serde(default)]
    pub iso_formatted_local_datetime: Option<String>,
    /// UTC datetime in ISO 8601 format.
    #[serde(default)]
    pub iso_formatted_utc_datetime: Option<String>,
    /// Julian Day (UT) of the chart moment.
    #[serde(default)]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub julian_day: Option<f64>,
    /// English weekday name (stable literal, never locale-dependent).
    #[serde(default)]
    pub day_of_week: Option<String>,
}

impl From<DatedMetadata> for BaseMetadata {
    /// Move the actual location/instant into the optional base without defaults.
    /// Civil metadata is absent by declaration, rather than retained as extras.
    fn from(value: DatedMetadata) -> Self {
        Self {
            city: Some(value.city),
            nation: Some(value.nation),
            lng: Some(value.lng),
            lat: Some(value.lat),
            tz_str: Some(value.tz_str),
            iso_formatted_local_datetime: Some(value.iso_formatted_local_datetime),
            iso_formatted_utc_datetime: Some(value.iso_formatted_utc_datetime),
            julian_day: Some(value.julian_day),
            day_of_week: Some(value.day_of_week),
        }
    }
}

/// One shared point/configuration storage with its actual metadata shape.
///
/// The default metadata preserves the required natal/event declarations. Return
/// and composite models use [`BaseMetadata`] so absent place/time values remain
/// representable without storing natal civil fields.
/// All points, houses, lists and configuration fields have one owner and schema.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Subject<M = DatedMetadata> {
    /// Subject identifier or name.
    pub name: String,
    /// Actual dated or optional-base metadata; serialization keeps its fields inline.
    #[serde(flatten)]
    pub metadata: M,
    /// Observer altitude in meters, if given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub altitude: Option<f64>,
    /// Zodiac system.
    pub zodiac_type: ZodiacType,
    /// Sidereal mode (required when sidereal).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidereal_mode: Option<SiderealMode>,
    /// Requested house system identifier (single character).
    pub houses_system_identifier: HouseSystem,
    /// Human-readable requested house system name.
    pub houses_system_name: String,
    /// Calculation perspective.
    pub perspective_type: Perspective,
    /// Ayanamsa offset in degrees (`None` for tropical charts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ayanamsa_value: Option<f64>,
    /// Reference epoch (JD) of a `USER` ayanamsa definition, when cast.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_ayanamsa_t0: Option<f64>,
    /// Ayanamsa value at the `USER` reference epoch, when cast.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_ayanamsa_ayan_t0: Option<f64>,
    /// Ayanamsa used to rotate this chart's longitudes into the sidereal
    /// frame before deriving the nakshatras. Set only on a non-sidereal
    /// chart that computed them; on a sidereal chart the chart's own
    /// `sidereal_mode` / `ayanamsa_value` are the answer, and the legacy
    /// uncorrected behaviour records `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nakshatra_ayanamsa: Option<SiderealMode>,
    /// Offset in degrees actually subtracted from each point's longitude
    /// before deriving its nakshatra. `None` exactly when
    /// `nakshatra_ayanamsa` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nakshatra_ayanamsa_value: Option<f64>,
    /// Known day (`Some(true)`) or night (`Some(false)`) sect; unknown is `None`.
    ///
    /// Missing and JSON-null inputs preserve unknown sect. Computed subjects
    /// carry the executor's measured or explicitly warned decision. Readers and
    /// displays do not infer a horizon from coordinates, names or missing data;
    /// individual sect-dependent techniques apply their own documented policy.
    #[serde(default)]
    pub is_diurnal: Option<bool>,
    /// Planets and luminaries (populated per `active_points`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sun: Option<ChartPoint>,
    /// Moon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moon: Option<ChartPoint>,
    /// Mercury.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mercury: Option<ChartPoint>,
    /// Venus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub venus: Option<ChartPoint>,
    /// Mars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mars: Option<ChartPoint>,
    /// Jupiter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jupiter: Option<ChartPoint>,
    /// Saturn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saturn: Option<ChartPoint>,
    /// Uranus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uranus: Option<ChartPoint>,
    /// Neptune.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub neptune: Option<ChartPoint>,
    /// Pluto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pluto: Option<ChartPoint>,
    /// Ascendant (always stored; reported active only when requested).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ascendant: Option<ChartPoint>,
    /// Descendant (antipode of the Ascendant).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub descendant: Option<ChartPoint>,
    /// Medium Coeli (always stored; reported active only when requested).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub medium_coeli: Option<ChartPoint>,
    /// Imum Coeli (antipode of the MC).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imum_coeli: Option<ChartPoint>,
    /// Chiron.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chiron: Option<ChartPoint>,
    /// Earth (non-geocentric charts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub earth: Option<ChartPoint>,
    /// Pholus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pholus: Option<ChartPoint>,
    /// Mean Black Moon Lilith.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean_lilith: Option<ChartPoint>,
    /// True Black Moon Lilith.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub true_lilith: Option<ChartPoint>,
    /// Interpolated lunar apogee.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpolated_lilith: Option<ChartPoint>,
    /// Mean Priapus (antipode of mean Lilith).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean_priapus: Option<ChartPoint>,
    /// True Priapus (antipode of true Lilith).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub true_priapus: Option<ChartPoint>,
    /// Interpolated lunar perigee.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpolated_perigee: Option<ChartPoint>,
    /// White Moon / Selena (native backend calculation only, never derived).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub white_moon: Option<ChartPoint>,
    /// Ceres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceres: Option<ChartPoint>,
    /// Pallas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pallas: Option<ChartPoint>,
    /// Juno.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub juno: Option<ChartPoint>,
    /// Vesta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vesta: Option<ChartPoint>,
    /// Eris.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eris: Option<ChartPoint>,
    /// Sedna.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sedna: Option<ChartPoint>,
    /// Haumea.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haumea: Option<ChartPoint>,
    /// Makemake.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub makemake: Option<ChartPoint>,
    /// Ixion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ixion: Option<ChartPoint>,
    /// Orcus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orcus: Option<ChartPoint>,
    /// Quaoar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quaoar: Option<ChartPoint>,
    /// Uranian hypotheticals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cupido: Option<ChartPoint>,
    /// Uranian hypothetical Hades.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hades: Option<ChartPoint>,
    /// Uranian hypothetical Zeus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zeus: Option<ChartPoint>,
    /// Uranian hypothetical Kronos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kronos: Option<ChartPoint>,
    /// Uranian hypothetical Apollon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apollon: Option<ChartPoint>,
    /// Uranian hypothetical Admetos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admetos: Option<ChartPoint>,
    /// Uranian hypothetical Vulkanus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vulkanus: Option<ChartPoint>,
    /// Uranian hypothetical Poseidon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poseidon: Option<ChartPoint>,
    /// Catalog fixed stars (via `active_fixed_stars`).
    #[serde(default)]
    pub fixed_stars: Vec<ChartPoint>,
    /// Selected pairwise midpoint points, in the order supplied by the caller.
    ///
    /// Points produced by [`crate::analysis::midpoints::MidpointFactory::compute_active_midpoint_points`]
    /// represent the shorter-arc midpoint between two natal longitudes, measured
    /// in degrees in the subject's zodiac frame. Their names follow
    /// `A_B_Midpoint` and their [`ChartPoint::point_type`] is
    /// [`crate::foundation::points::PointType::Midpoint`]. Populate this channel after
    /// constructing the subject; storing the points does not calculate or
    /// update them.
    ///
    /// The channel defaults to an empty list when omitted from JSON, serializes
    /// as a list even when empty, and rejects an explicit JSON `null`.
    ///
    /// ```
    /// use kerykeion_core::{Subject, analysis::midpoints::MidpointFactory};
    ///
    /// fn select_midpoints(subject: &mut Subject) {
    ///     subject.active_midpoints = MidpointFactory::compute_active_midpoint_points(
    ///         subject, &["Sun_Moon".to_owned(), "Mercury_Venus".to_owned()],
    ///     ).expect("finite midpoint constituents");
    /// }
    /// ```
    #[serde(default)]
    pub active_midpoints: Vec<ChartPoint>,
    /// Part of Fortune.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pars_fortunae: Option<ChartPoint>,
    /// Part of Spirit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pars_spiritus: Option<ChartPoint>,
    /// Part of Love.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pars_amoris: Option<ChartPoint>,
    /// Part of Faith.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pars_fidei: Option<ChartPoint>,
    /// Vertex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertex: Option<ChartPoint>,
    /// Anti-Vertex (antipode of Vertex).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anti_vertex: Option<ChartPoint>,
    /// The twelve house cusps (always all present).
    pub first_house: ChartPoint,
    /// Second house cusp.
    pub second_house: ChartPoint,
    /// Third house cusp.
    pub third_house: ChartPoint,
    /// Fourth house cusp.
    pub fourth_house: ChartPoint,
    /// Fifth house cusp.
    pub fifth_house: ChartPoint,
    /// Sixth house cusp.
    pub sixth_house: ChartPoint,
    /// Seventh house cusp.
    pub seventh_house: ChartPoint,
    /// Eighth house cusp.
    pub eighth_house: ChartPoint,
    /// Ninth house cusp.
    pub ninth_house: ChartPoint,
    /// Tenth house cusp.
    pub tenth_house: ChartPoint,
    /// Eleventh house cusp.
    pub eleventh_house: ChartPoint,
    /// Twelfth house cusp.
    pub twelfth_house: ChartPoint,
    /// Mean north lunar node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean_north_lunar_node: Option<ChartPoint>,
    /// True north lunar node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub true_north_lunar_node: Option<ChartPoint>,
    /// Mean south lunar node (antipode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean_south_lunar_node: Option<ChartPoint>,
    /// True south lunar node (antipode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub true_south_lunar_node: Option<ChartPoint>,
    /// Ordered house names.
    pub houses_names_list: Vec<HouseName>,
    /// Points actually calculated (successes only, in calculation order).
    pub active_points: Vec<AstrologicalPoint>,
    /// Optional points omitted with structured reasons: no permitted source
    /// produced a value.
    #[serde(default)]
    pub ephemeris_warnings: Vec<EphemerisWarning>,
    /// House-system substitutions at this latitude (empty off polar circle).
    #[serde(default)]
    pub polar_house_fallbacks: Vec<PolarHouseFallback>,
    /// Groups of house numbers sharing a longitude (empty ordinarily).
    ///
    /// Cusps are reported as computed rather than repaired: some systems
    /// crowd cusps onto one longitude at extreme latitudes, and the group
    /// records when that has happened.
    #[serde(
        default,
        deserialize_with = "crate::foundation::model_validation::document::deserialize_house_groups"
    )]
    pub coincident_house_cusps: Vec<Vec<u8>>,
    /// Lunar-phase summary (needs Sun and Moon; geocentric only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lunar_phase: Option<LunarPhase>,
    /// 36 Gauquelin sector cusp longitudes, when computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gauquelin_sector_cusps: Option<Vec<f64>>,
    /// Nutation/obliquity at the chart moment, when computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nutation: Option<NutationObliquity>,
}

/// The canonical base shared by return and composite models.
/// Optional place/instant fields remain optional; no natal civil keys are stored.
pub type BaseSubject = Subject<BaseMetadata>;

impl<M> std::ops::Deref for Subject<M> {
    type Target = M;
    /// Borrow the actual metadata; the default Subject keeps direct field access.
    fn deref(&self) -> &M {
        &self.metadata
    }
}

impl<M> std::ops::DerefMut for Subject<M> {
    /// Mutate the actual metadata without maintaining a second representation.
    fn deref_mut(&mut self) -> &mut M {
        &mut self.metadata
    }
}

impl Subject {
    /// Consume a calculated subject into the Source base, preserving all fields.
    ///
    /// Actual place/instant values become Some and civil-only fields disappear.
    /// Points, lists and configuration move directly, with no model dump, clone,
    /// calculation or replacement location/time.
    pub fn into_base(self) -> BaseSubject {
        self.map_metadata(BaseMetadata::from)
    }
}

impl<M> Subject<M> {
    /// Move the shared fields unchanged while converting only owned metadata.
    ///
    /// The callback runs once on the original metadata. No serialization,
    /// validation or chart calculation occurs; its result is the sole new owner.
    pub fn map_metadata<N>(self, convert: impl FnOnce(M) -> N) -> Subject<N> {
        Subject {
            metadata: convert(self.metadata),
            name: self.name,
            altitude: self.altitude,
            zodiac_type: self.zodiac_type,
            sidereal_mode: self.sidereal_mode,
            houses_system_identifier: self.houses_system_identifier,
            houses_system_name: self.houses_system_name,
            perspective_type: self.perspective_type,
            ayanamsa_value: self.ayanamsa_value,
            custom_ayanamsa_t0: self.custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0: self.custom_ayanamsa_ayan_t0,
            nakshatra_ayanamsa: self.nakshatra_ayanamsa,
            nakshatra_ayanamsa_value: self.nakshatra_ayanamsa_value,
            is_diurnal: self.is_diurnal,
            sun: self.sun,
            moon: self.moon,
            mercury: self.mercury,
            venus: self.venus,
            mars: self.mars,
            jupiter: self.jupiter,
            saturn: self.saturn,
            uranus: self.uranus,
            neptune: self.neptune,
            pluto: self.pluto,
            ascendant: self.ascendant,
            descendant: self.descendant,
            medium_coeli: self.medium_coeli,
            imum_coeli: self.imum_coeli,
            chiron: self.chiron,
            earth: self.earth,
            pholus: self.pholus,
            mean_lilith: self.mean_lilith,
            true_lilith: self.true_lilith,
            interpolated_lilith: self.interpolated_lilith,
            mean_priapus: self.mean_priapus,
            true_priapus: self.true_priapus,
            interpolated_perigee: self.interpolated_perigee,
            white_moon: self.white_moon,
            ceres: self.ceres,
            pallas: self.pallas,
            juno: self.juno,
            vesta: self.vesta,
            eris: self.eris,
            sedna: self.sedna,
            haumea: self.haumea,
            makemake: self.makemake,
            ixion: self.ixion,
            orcus: self.orcus,
            quaoar: self.quaoar,
            cupido: self.cupido,
            hades: self.hades,
            zeus: self.zeus,
            kronos: self.kronos,
            apollon: self.apollon,
            admetos: self.admetos,
            vulkanus: self.vulkanus,
            poseidon: self.poseidon,
            fixed_stars: self.fixed_stars,
            active_midpoints: self.active_midpoints,
            pars_fortunae: self.pars_fortunae,
            pars_spiritus: self.pars_spiritus,
            pars_amoris: self.pars_amoris,
            pars_fidei: self.pars_fidei,
            vertex: self.vertex,
            anti_vertex: self.anti_vertex,
            first_house: self.first_house,
            second_house: self.second_house,
            third_house: self.third_house,
            fourth_house: self.fourth_house,
            fifth_house: self.fifth_house,
            sixth_house: self.sixth_house,
            seventh_house: self.seventh_house,
            eighth_house: self.eighth_house,
            ninth_house: self.ninth_house,
            tenth_house: self.tenth_house,
            eleventh_house: self.eleventh_house,
            twelfth_house: self.twelfth_house,
            mean_north_lunar_node: self.mean_north_lunar_node,
            true_north_lunar_node: self.true_north_lunar_node,
            mean_south_lunar_node: self.mean_south_lunar_node,
            true_south_lunar_node: self.true_south_lunar_node,
            houses_names_list: self.houses_names_list,
            active_points: self.active_points,
            ephemeris_warnings: self.ephemeris_warnings,
            polar_house_fallbacks: self.polar_house_fallbacks,
            coincident_house_cusps: self.coincident_house_cusps,
            lunar_phase: self.lunar_phase,
            gauquelin_sector_cusps: self.gauquelin_sector_cusps,
            nutation: self.nutation,
        }
    }
}

impl<M> Subject<M> {
    /// Identifier of the system the cusps were really computed with.
    ///
    /// Differs from the requested `houses_system_identifier` only inside
    /// the polar circle for systems undefined there. Rendering must read
    /// this, not the request. Selects the first matching fallback and parses
    /// its nonempty identifier; absent, empty or unparseable identifiers retain
    /// the requested enum. Reads stored metadata without recalculating houses.
    pub fn effective_house_system(&self) -> HouseSystem {
        let selected = self
            .main_house_fallback()
            .map(|fallback| fallback.used_house_system_identifier.as_str());
        house_defaults::effective_text(selected)
            .and_then(|identifier| HouseSystem::parse(identifier).ok())
            .unwrap_or(self.houses_system_identifier)
    }

    /// Name of the system the cusps were really computed with.
    ///
    /// Uses the first matching fallback's nonempty name, otherwise the stored
    /// requested name. This infallible metadata projection does not calculate
    /// houses or infer a name from an identifier.
    pub fn effective_house_system_name(&self) -> String {
        let selected = self
            .main_house_fallback()
            .and_then(|fallback| fallback.used_house_system_name.as_deref());
        house_defaults::effective_text(selected)
            .unwrap_or(&self.houses_system_name)
            .to_owned()
    }

    /// The fallback record describing these houses, if one exists.
    ///
    /// A chart can carry more than one record (main houses plus an
    /// ancillary Gauquelin ring); the main one is matched on the requested
    /// identifier.
    pub fn main_house_fallback(&self) -> Option<&PolarHouseFallback> {
        house_defaults::first_matching(
            self.polar_house_fallbacks
                .iter()
                .map(Ok::<_, std::convert::Infallible>),
            |record| {
                Ok(record.requested_house_system_identifier
                    == self.houses_system_identifier.code().to_string())
            },
        )
        .unwrap_or_else(|never| match never {})
    }

    /// Case-insensitive fixed-star lookup by catalog name or slug.
    ///
    /// Names are stripped with the shared Python whitespace boundary, including
    /// C0 separators U+001C through U+001F, and lowercased with Rust Unicode
    /// tables. ASCII spaces, dashes and underscores are interchangeable. Returns
    /// the first original borrowed record, or `None` when no name matches; no
    /// catalog or position is loaded. Unicode lowercase can differ from a Python
    /// interpreter using another data version.
    pub fn find_fixed_star(&self, name: &str) -> Option<&ChartPoint> {
        star_lookup::find_index(name, self.fixed_stars.iter().map(|star| star.name.as_str()))
            .map(|index| &self.fixed_stars[index])
    }

    /// Read the stored longitude in degrees in the subject's zodiac frame.
    ///
    /// Returns `None` when the requested scalar point is absent or stored in
    /// a different collection, such as a house cusp or a catalog star.
    pub fn point_longitude(&self, point: AstrologicalPoint) -> Option<f64> {
        self.point(point).map(|p| p.abs_pos)
    }

    /// Borrow the stored scalar point associated with a public point name.
    ///
    /// Returns `None` for an absent point. Read house positions from the
    /// subject's cusp fields and catalog stars with [`Self::find_fixed_star`].
    pub fn point(&self, point: AstrologicalPoint) -> Option<&ChartPoint> {
        match point {
            AstrologicalPoint::Sun => self.sun.as_ref(),
            AstrologicalPoint::Moon => self.moon.as_ref(),
            AstrologicalPoint::Mercury => self.mercury.as_ref(),
            AstrologicalPoint::Venus => self.venus.as_ref(),
            AstrologicalPoint::Mars => self.mars.as_ref(),
            AstrologicalPoint::Jupiter => self.jupiter.as_ref(),
            AstrologicalPoint::Saturn => self.saturn.as_ref(),
            AstrologicalPoint::Uranus => self.uranus.as_ref(),
            AstrologicalPoint::Neptune => self.neptune.as_ref(),
            AstrologicalPoint::Pluto => self.pluto.as_ref(),
            AstrologicalPoint::Ascendant => self.ascendant.as_ref(),
            AstrologicalPoint::Descendant => self.descendant.as_ref(),
            AstrologicalPoint::MediumCoeli => self.medium_coeli.as_ref(),
            AstrologicalPoint::ImumCoeli => self.imum_coeli.as_ref(),
            AstrologicalPoint::Chiron => self.chiron.as_ref(),
            AstrologicalPoint::Earth => self.earth.as_ref(),
            AstrologicalPoint::Pholus => self.pholus.as_ref(),
            AstrologicalPoint::MeanLilith => self.mean_lilith.as_ref(),
            AstrologicalPoint::TrueLilith => self.true_lilith.as_ref(),
            AstrologicalPoint::InterpolatedLilith => self.interpolated_lilith.as_ref(),
            AstrologicalPoint::MeanPriapus => self.mean_priapus.as_ref(),
            AstrologicalPoint::TruePriapus => self.true_priapus.as_ref(),
            AstrologicalPoint::InterpolatedPerigee => self.interpolated_perigee.as_ref(),
            AstrologicalPoint::WhiteMoon => self.white_moon.as_ref(),
            AstrologicalPoint::Ceres => self.ceres.as_ref(),
            AstrologicalPoint::Pallas => self.pallas.as_ref(),
            AstrologicalPoint::Juno => self.juno.as_ref(),
            AstrologicalPoint::Vesta => self.vesta.as_ref(),
            AstrologicalPoint::Eris => self.eris.as_ref(),
            AstrologicalPoint::Sedna => self.sedna.as_ref(),
            AstrologicalPoint::Haumea => self.haumea.as_ref(),
            AstrologicalPoint::Makemake => self.makemake.as_ref(),
            AstrologicalPoint::Ixion => self.ixion.as_ref(),
            AstrologicalPoint::Orcus => self.orcus.as_ref(),
            AstrologicalPoint::Quaoar => self.quaoar.as_ref(),
            AstrologicalPoint::Cupido => self.cupido.as_ref(),
            AstrologicalPoint::Hades => self.hades.as_ref(),
            AstrologicalPoint::Zeus => self.zeus.as_ref(),
            AstrologicalPoint::Kronos => self.kronos.as_ref(),
            AstrologicalPoint::Apollon => self.apollon.as_ref(),
            AstrologicalPoint::Admetos => self.admetos.as_ref(),
            AstrologicalPoint::Vulkanus => self.vulkanus.as_ref(),
            AstrologicalPoint::Poseidon => self.poseidon.as_ref(),
            AstrologicalPoint::ParsFortunae => self.pars_fortunae.as_ref(),
            AstrologicalPoint::ParsSpiritus => self.pars_spiritus.as_ref(),
            AstrologicalPoint::ParsAmoris => self.pars_amoris.as_ref(),
            AstrologicalPoint::ParsFidei => self.pars_fidei.as_ref(),
            AstrologicalPoint::Vertex => self.vertex.as_ref(),
            AstrologicalPoint::AntiVertex => self.anti_vertex.as_ref(),
            AstrologicalPoint::MeanNorthLunarNode => self.mean_north_lunar_node.as_ref(),
            AstrologicalPoint::TrueNorthLunarNode => self.true_north_lunar_node.as_ref(),
            AstrologicalPoint::MeanSouthLunarNode => self.mean_south_lunar_node.as_ref(),
            AstrologicalPoint::TrueSouthLunarNode => self.true_south_lunar_node.as_ref(),
            _ => None,
        }
    }

    /// Borrow the scalar record in [`Self::point`] mutably.
    ///
    /// Returns `None` for an absent scalar point. The borrow lets callers
    /// update that field in place. Callers own any corresponding changes to
    /// related fields, such as the sign and position within it.
    pub fn point_mut(&mut self, point: AstrologicalPoint) -> Option<&mut ChartPoint> {
        match point {
            AstrologicalPoint::Sun => self.sun.as_mut(),
            AstrologicalPoint::Moon => self.moon.as_mut(),
            AstrologicalPoint::Mercury => self.mercury.as_mut(),
            AstrologicalPoint::Venus => self.venus.as_mut(),
            AstrologicalPoint::Mars => self.mars.as_mut(),
            AstrologicalPoint::Jupiter => self.jupiter.as_mut(),
            AstrologicalPoint::Saturn => self.saturn.as_mut(),
            AstrologicalPoint::Uranus => self.uranus.as_mut(),
            AstrologicalPoint::Neptune => self.neptune.as_mut(),
            AstrologicalPoint::Pluto => self.pluto.as_mut(),
            AstrologicalPoint::Ascendant => self.ascendant.as_mut(),
            AstrologicalPoint::Descendant => self.descendant.as_mut(),
            AstrologicalPoint::MediumCoeli => self.medium_coeli.as_mut(),
            AstrologicalPoint::ImumCoeli => self.imum_coeli.as_mut(),
            AstrologicalPoint::Chiron => self.chiron.as_mut(),
            AstrologicalPoint::Earth => self.earth.as_mut(),
            AstrologicalPoint::Pholus => self.pholus.as_mut(),
            AstrologicalPoint::MeanLilith => self.mean_lilith.as_mut(),
            AstrologicalPoint::TrueLilith => self.true_lilith.as_mut(),
            AstrologicalPoint::InterpolatedLilith => self.interpolated_lilith.as_mut(),
            AstrologicalPoint::MeanPriapus => self.mean_priapus.as_mut(),
            AstrologicalPoint::TruePriapus => self.true_priapus.as_mut(),
            AstrologicalPoint::InterpolatedPerigee => self.interpolated_perigee.as_mut(),
            AstrologicalPoint::WhiteMoon => self.white_moon.as_mut(),
            AstrologicalPoint::Ceres => self.ceres.as_mut(),
            AstrologicalPoint::Pallas => self.pallas.as_mut(),
            AstrologicalPoint::Juno => self.juno.as_mut(),
            AstrologicalPoint::Vesta => self.vesta.as_mut(),
            AstrologicalPoint::Eris => self.eris.as_mut(),
            AstrologicalPoint::Sedna => self.sedna.as_mut(),
            AstrologicalPoint::Haumea => self.haumea.as_mut(),
            AstrologicalPoint::Makemake => self.makemake.as_mut(),
            AstrologicalPoint::Ixion => self.ixion.as_mut(),
            AstrologicalPoint::Orcus => self.orcus.as_mut(),
            AstrologicalPoint::Quaoar => self.quaoar.as_mut(),
            AstrologicalPoint::Cupido => self.cupido.as_mut(),
            AstrologicalPoint::Hades => self.hades.as_mut(),
            AstrologicalPoint::Zeus => self.zeus.as_mut(),
            AstrologicalPoint::Kronos => self.kronos.as_mut(),
            AstrologicalPoint::Apollon => self.apollon.as_mut(),
            AstrologicalPoint::Admetos => self.admetos.as_mut(),
            AstrologicalPoint::Vulkanus => self.vulkanus.as_mut(),
            AstrologicalPoint::Poseidon => self.poseidon.as_mut(),
            AstrologicalPoint::ParsFortunae => self.pars_fortunae.as_mut(),
            AstrologicalPoint::ParsSpiritus => self.pars_spiritus.as_mut(),
            AstrologicalPoint::ParsAmoris => self.pars_amoris.as_mut(),
            AstrologicalPoint::ParsFidei => self.pars_fidei.as_mut(),
            AstrologicalPoint::Vertex => self.vertex.as_mut(),
            AstrologicalPoint::AntiVertex => self.anti_vertex.as_mut(),
            AstrologicalPoint::MeanNorthLunarNode => self.mean_north_lunar_node.as_mut(),
            AstrologicalPoint::TrueNorthLunarNode => self.true_north_lunar_node.as_mut(),
            AstrologicalPoint::MeanSouthLunarNode => self.mean_south_lunar_node.as_mut(),
            AstrologicalPoint::TrueSouthLunarNode => self.true_south_lunar_node.as_mut(),
            _ => None,
        }
    }

    /// Return the twelve stored cusp longitudes in degrees, from first to twelfth.
    ///
    /// The values retain the subject's zodiac frame and any coincident cusps.
    pub fn cusp_longitudes(&self) -> [f64; 12] {
        [
            self.first_house.abs_pos,
            self.second_house.abs_pos,
            self.third_house.abs_pos,
            self.fourth_house.abs_pos,
            self.fifth_house.abs_pos,
            self.sixth_house.abs_pos,
            self.seventh_house.abs_pos,
            self.eighth_house.abs_pos,
            self.ninth_house.abs_pos,
            self.tenth_house.abs_pos,
            self.eleventh_house.abs_pos,
            self.twelfth_house.abs_pos,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::Subject;

    #[test]
    fn find_fixed_star_returns_first_borrowed_match_and_reads_mutations() {
        let mut subject: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-aspects/first_subject.json"
        )))
        .expect("approved stored subject fixture");
        let mut first = subject.sun.as_ref().expect("fixture Sun").clone();
        first.name = "Alpha Centauri".into();
        let mut second = first.clone();
        second.name = "ALPHA-CENTAURI".into();
        subject.fixed_stars = vec![first, second];

        for name in ["  aLpHa-cEnTaUrI  ", "alpha centauri", "ALPHA_CENTAURI"] {
            assert!(std::ptr::eq(
                subject.find_fixed_star(name).expect("normalized match"),
                &subject.fixed_stars[0],
            ));
        }
        for boundary in ['\u{2003}', '\u{85}', '\t', '\n'] {
            let query = format!("{boundary}alpha_centauri{boundary}");
            assert!(std::ptr::eq(
                subject
                    .find_fixed_star(&query)
                    .expect("normalized whitespace query"),
                &subject.fixed_stars[0],
            ));
            subject.fixed_stars[0].name = format!("{boundary}Alpha Centauri{boundary}");
            assert!(std::ptr::eq(
                subject.find_fixed_star("alpha centauri").unwrap(),
                &subject.fixed_stars[0],
            ));
            subject.fixed_stars[0].name = "Alpha Centauri".into();
        }
        assert!(subject.find_fixed_star("Alpha").is_none());
        assert!(subject.find_fixed_star("Alpha_Centaur").is_none());

        subject.fixed_stars[0].name = "Other".into();
        assert!(std::ptr::eq(
            subject.find_fixed_star("alpha centauri").unwrap(),
            &subject.fixed_stars[1],
        ));
        subject.fixed_stars.swap(0, 1);
        assert!(std::ptr::eq(
            subject.find_fixed_star("alpha centauri").unwrap(),
            &subject.fixed_stars[0],
        ));
        let mut replacement = subject.fixed_stars[0].clone();
        replacement.name = "Spica".into();
        subject.fixed_stars = vec![replacement];
        assert!(subject.find_fixed_star("alpha centauri").is_none());
        assert!(std::ptr::eq(
            subject.find_fixed_star("  SPICA ").unwrap(),
            &subject.fixed_stars[0],
        ));
        subject.fixed_stars.clear();
        assert!(subject.find_fixed_star("Spica").is_none());
    }
}
