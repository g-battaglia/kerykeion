//! Composite and relocated subjects.
//!
//! Sources at the pin: `kerykeion.composite_subject.factory`
//! (`CompositeSubjectFactory`, `composite_frame`,
//! `place_on_composite_frame`, `composite_house_cusps`,
//! `_davison_midpoint_components`, `_house_of`,
//! `_rings_admit_a_common_frame`) and `kerykeion.relocated_chart.factory`
//! (`RelocatedChartFactory.relocate`,
//! `_recompute_local_datetime_fields`), plus `kerykeion.utilities.core`
//! (`circular_mean`, `find_common_active_points`, `calculate_moon_phase`,
//! `ANGLE_CUSP_INDEX`, `normalize_longitude`, `validate_latitude`),
//! `kerykeion.schemas.models` (`CompositeSubjectModel`) and
//! `kerykeion.schemas.literals` (`CompositeChartType`,
//! `CompositeHouseFrame`, `CompositeHouseAnchor`).
//!
//! A *midpoint composite* averages two natal charts position by position
//! (pure circular mathematics, no backend call): each cusp keeps its own
//! house number and every point is the circular mean of the same point in
//! both parents, placed on a common frame hung from one held angle. A
//! *Davison composite* recasts a real natal chart at the time/space midpoint
//! through [`crate::subjects::subject::create_subject`]. A *relocated chart* keeps
//! every planetary position of a natal chart and recomputes only the
//! location-dependent fields (houses, angles, Vertex, Ascendant-derived
//! Arabic Parts, sect, local calendar fields) at a new observer.
//!
//! # Scope and explicit gaps
//!
//! Implemented here: midpoint and Davison composites and
//! relocation with the source validation errors, house-frame semantics,
//! gap-tolerant house reading and polar-fallback inheritance. Shared current-object
//! stages validate parents, assemble midpoint points and forward Davison enrichment
//! requests to the existing natal producer. Producer capability remains that
//! service's responsibility; no family is synthesized or silently dropped here.
//! Dignity re-evaluation on relocation sect flips remains separate. The fixed-star
//! channel travels on the Davison recast
//! (shared stars only) and keeps its positions on relocation (re-housed,
//! horizon geometry nulled), as does `active_midpoints` (re-housed against
//! the relocated cusps like the pin). `Composite` chart-data assembly runs
//! through [`crate::subjects::chart_data::create_composite_chart_data`]
//! over [`CompositeSubject`].
//!
//! # Units and conventions
//!
//! All longitudes are absolute ecliptic degrees in `[0, 360)`; geographic
//! longitude is east-positive in `[-180, 180)`; latitude is north-positive.
//! Composite points carry sign/position metadata but no speed, declination
//! or provenance — exactly like the source, which derives them from the
//! longitude alone.

/// Fixed scalar/sequence primitives for the same composite frame stages.
mod frame;
/// Borrowed native factory primitives consuming those same stages.
mod recast;

use std::collections::HashMap;

use chrono::{Datelike, Timelike};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::backend::{
    EphemerisBackend, HouseRequest, HouseService, ObserverService, PolarStrategy,
};
use crate::configuration::settings::{
    ARABIC_PARTS_ORDERED, ArabicPartFormula, OPPOSITE_PAIRS_ORDERED, arabic_part_day_formula,
    arabic_part_night_formula, arabic_parts,
};
use crate::foundation::angles::{
    angle_is_its_cusp, calculate_moon_phase, coincident_cusp_groups, cusps_are_a_house_division,
    house_spans, normalize_degree, normalize_longitude, planet_house, point_from_degree,
    validate_latitude,
};
use crate::foundation::enums::HouseName;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::{BaseSubject, ChartPoint, Subject};
use crate::foundation::points::{AstrologicalPoint, PointType};
use crate::foundation::systems::Perspective;
use crate::foundation::time::{julian_to_civil_julian, weekday_from_julian_day};
use crate::subjects::subject::preparation::planet_reader::ArabicPartFormulas;
use crate::subjects::subject::{
    BirthData, check_coincident_groups, create_subject, validate_ayanamsa_fields,
};

// ---------------------------------------------------------------------------
// Chart-type, anchor and frame literals
// ---------------------------------------------------------------------------

/// How a composite chart was built (source `CompositeChartType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CompositeChartType {
    /// Positions averaged point by point (pure circular means on a frame).
    Midpoint,
    /// Real natal chart recast at the time/space midpoint.
    Davison,
}

impl CompositeChartType {
    /// Source literal (`"Midpoint"`, `"Davison"`).
    pub fn as_str(self) -> &'static str {
        match self {
            CompositeChartType::Midpoint => "Midpoint",
            CompositeChartType::Davison => "Davison",
        }
    }
}

/// Which angle keeps its near midpoint when the cusp ring needs repair
/// (source `CompositeHouseAnchor`).
///
/// The anchor decides the frame *every* chart is placed on, not only the
/// ones whose ring needs repairing: of 431 composites needing no repair, 14
/// still had an angle moved by it, every one of them by exactly half a
/// circle. `None` (no anchor at all) is recorded
/// on Davison charts, which are cast as ordinary charts and never need one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompositeHouseAnchor {
    /// Hold the better-determined angle (the pair sitting closer together).
    ///
    /// The profession's default: Solar Fire calls it the "strongest"
    /// midpoint. Measured symmetrically — absolute difference first, so
    /// which subject was named first cannot decide anything (the signed
    /// difference modulo 360 returns 180.0 one way round and
    /// 179.99999999999997 the other for an exactly antipodal pair, which
    /// is enough to hold a different angle and turn the whole ring half a
    /// circle).
    Auto,
    /// Hold the Ascendant.
    Ascendant,
    /// Hold the Midheaven.
    Midheaven,
}

impl CompositeHouseAnchor {
    /// Source literal (`"auto"`, `"ascendant"`, `"midheaven"`).
    pub fn as_str(self) -> &'static str {
        match self {
            CompositeHouseAnchor::Auto => "auto",
            CompositeHouseAnchor::Ascendant => "ascendant",
            CompositeHouseAnchor::Midheaven => "midheaven",
        }
    }

    /// Parse a source literal; anything else is rejected loudly.
    ///
    /// The source refuses unknown anchors instead of falling back to
    /// `"auto"`: a misspelt anchor would otherwise hand back a house frame
    /// half a turn from the one asked for. The match is exact — including
    /// case, so `"Ascendant"` is refused rather than silently read as
    /// `"auto"` — because the branch that reads the anchor treats
    /// everything it does not recognise as `"auto"` upstream.
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "auto" => Ok(CompositeHouseAnchor::Auto),
            "ascendant" => Ok(CompositeHouseAnchor::Ascendant),
            "midheaven" => Ok(CompositeHouseAnchor::Midheaven),
            _ => Err(KerykeionError::UnknownValue {
                setting: "composite house anchor",
                value: value.to_owned(),
            }),
        }
    }
}

impl Serialize for CompositeHouseAnchor {
    /// Serializes with the source spelling (`"auto"`, ...).
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for CompositeHouseAnchor {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let value = String::deserialize(d)?;
        CompositeHouseAnchor::parse(&value).map_err(serde::de::Error::custom)
    }
}

/// What the twelve composite cusps turned out to be (source
/// `CompositeHouseFrame`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompositeHouseFrame {
    /// A frame was hung from the requested angle and the twelve cover the
    /// circle exactly once. The anchor was held.
    Anchored,
    /// No frame spans the two charts, so every position is its own near
    /// midpoint — but the twelve are still a house division.
    Midpoints,
    /// As `Midpoints`, and the twelve are NOT a house division: they leave
    /// gaps, and a longitude falling in one is named for the house whose
    /// cusp it last passed.
    Gapped,
}

impl CompositeHouseFrame {
    /// Source literal (`"anchored"`, `"midpoints"`, `"gapped"`).
    pub fn as_str(self) -> &'static str {
        match self {
            CompositeHouseFrame::Anchored => "anchored",
            CompositeHouseFrame::Midpoints => "midpoints",
            CompositeHouseFrame::Gapped => "gapped",
        }
    }

    /// Parse a source literal; anything else is rejected loudly.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::UnknownValue`] when `value` is not one of
    /// the three source spellings.
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "anchored" => Ok(CompositeHouseFrame::Anchored),
            "midpoints" => Ok(CompositeHouseFrame::Midpoints),
            "gapped" => Ok(CompositeHouseFrame::Gapped),
            _ => Err(KerykeionError::UnknownValue {
                setting: "composite house frame",
                value: value.to_owned(),
            }),
        }
    }
}

impl Serialize for CompositeHouseFrame {
    /// Serializes with the source spelling (`"anchored"`, ...).
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for CompositeHouseFrame {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let value = String::deserialize(d)?;
        CompositeHouseFrame::parse(&value).map_err(serde::de::Error::custom)
    }
}

// ---------------------------------------------------------------------------
// Circular means and the composite frame
// ---------------------------------------------------------------------------

/// Circular mean of two longitudes, in `[0, 360)`.
///
/// Canonical implementation: [`crate::foundation::utilities::circular_mean`], the port of
/// `circular_mean`. The vector mean handles the 0°/360° seam correctly
/// (350° and 10° meet at 0°, not 180°); exactly antipodal inputs (180°
/// apart, resultant below 1e-12) have no unique circular mean and resolve
/// deterministically to the plain average of the normalized positions,
/// `((a % 360) + (b % 360)) / 2 % 360` with Euclidean modulo.
///
/// ```rust
/// use kerykeion_core::subjects::composite::circular_mean;
/// assert!((circular_mean(350.0, 10.0) - 0.0).abs() < 1e-9);
/// assert!((circular_mean(10.0, 350.0) - 0.0).abs() < 1e-9);
/// ```
pub fn circular_mean(first: f64, second: f64) -> f64 {
    crate::foundation::utilities::circular_mean(first, second)
}

/// One composite frame: the two origins and their midpoint.
///
/// Port of the source `(first_origin, second_origin, origin_midpoint, step)`
/// tuple; `step` is always 1.0 upstream (both origins are single longitudes,
/// never strided rings), so it is folded out of the struct rather than
/// carried as a fourth field.
///
/// Every position is placed by measuring its arc from the held origin in
/// each chart and averaging the two. Halving an arc taken modulo 360 lands
/// on the near or the far midpoint according to how many times the pair
/// wrapped — and it is that count which carries one choice to everything
/// on the wheel, so the twelve cusps cover the circle exactly once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompositeFrame {
    /// Held origin in the first chart.
    pub first_origin: f64,
    /// Held origin in the second chart.
    pub second_origin: f64,
    /// Midpoint of the two origins.
    pub origin_midpoint: f64,
}

/// Place one position on a composite frame.
///
/// The arc from the held origin to the position, measured in each chart
/// (Euclidean modulo 360) and averaged, added to the origins' midpoint
/// and reduced with the Source floating remainder. Tiny negative remainders
/// can round to 360 rather than zero, preserving that observable boundary.
/// The result is a midpoint of the two positions; the frame decides which.
pub fn place_on_composite_frame(first: f64, second: f64, frame: &CompositeFrame) -> f64 {
    frame::place(first, second, frame)
}

/// Build the twelve composite cusps and the frame everything hangs from.
///
/// Each composite cusp is the midpoint of the two charts' cusps of the
/// SAME number and keeps that number: the tenth cusp is the midpoint of
/// the tenths. Taking the nearer midpoint for each of the twelve
/// independently breaks when the two charts' angles are nearly opposed
/// (the twelve arcs come to 1080° instead of 360° — about one couple in
/// eighteen at ordinary latitudes), so one **angle** is
/// held at its near midpoint and everything else follows from it. The
/// profession does the same: Solar Fire adjusts cusps "to be long-arc
/// midpoints instead of short-arc"; Kepler and Sirius "flip the houses 180
/// degrees if necessary", naming their two methods after the angle each
/// never flips.
///
/// It has to be the angle and not the cusp of the same number: under a
/// quadrant system they are one point and the distinction is idle, but
/// under whole-sign, equal, Morinus or meridian houses the first cusp is
/// not the Ascendant — anchoring on the cusp then makes the composite
/// Ascendant itself depend on the house system by exactly half a turn.
/// Anchored on the angle, both angles come out house-system-independent,
/// while the identity with the cusp survives wherever the parents had it.
///
/// Returns the angle frame, the twelve cusps in house order, and whether
/// the frame is coherent: `false` when no one frame spans the two charts'
/// houses (opposite-winding parents, or one parent inside the polar
/// circle whose own cusps are not ordered at all), in which case a
/// position placed on it does not belong to the ring returned beside it —
/// the plain near midpoints are then the honest answer.
pub fn composite_frame(
    first_cusps: &[f64; 12],
    second_cusps: &[f64; 12],
    first_angles: (f64, f64),
    second_angles: (f64, f64),
    anchor: CompositeHouseAnchor,
) -> (CompositeFrame, [f64; 12], bool) {
    frame::frame(
        first_cusps,
        second_cusps,
        first_angles,
        second_angles,
        anchor,
    )
}

/// The twelve composite cusps.
///
/// With the angles omitted the first and tenth cusps stand in for them,
/// which is exact under any quadrant system and the best available when a
/// caller has cusps and nothing else. The pin defaults `anchor` to
/// `"auto"`; Rust has no default arguments, so the caller passes the
/// anchor explicitly on every entry point (see [`CompositeHouseAnchor`]).
pub fn composite_house_cusps(
    first_cusps: &[f64; 12],
    second_cusps: &[f64; 12],
    anchor: CompositeHouseAnchor,
    first_angles: Option<(f64, f64)>,
    second_angles: Option<(f64, f64)>,
) -> [f64; 12] {
    composite_frame(
        first_cusps,
        second_cusps,
        first_angles.unwrap_or((first_cusps[0], first_cusps[9])),
        second_angles.unwrap_or((second_cusps[0], second_cusps[9])),
        anchor,
    )
    .1
}

/// Read a house for a longitude on a ring that may have gaps.
///
/// Port of the private `_house_of`: the shared [`planet_house`] reader
/// first — it rightly refuses a gapped ring on an ordinary chart, where
/// that condition is a bug worth stopping on. A composite is the one place
/// the condition is reachable by construction (two charts whose houses do
/// not run the same way average into twelve cusps that are not a
/// partition of the circle), so it is the one place that answers instead
/// of failing — with the house whose cusp the point last passed, which is
/// what a reader would say looking at the wheel — and says so out loud
/// with the pin's warning text, because a ring this shape is worth knowing
/// about.
#[cfg(test)]
fn house_of_with_gap_fallback(degree: f64, cusps: &[f64; 12]) -> HouseName {
    frame::house(degree, cusps)
}

// ---------------------------------------------------------------------------
// Composite subject model
// ---------------------------------------------------------------------------

/// A composite chart with one canonical base and its two actual natal parents.
///
/// Supplied optional place/instant metadata belongs to the same base as points,
/// houses and configuration. Model admission never calculates a Davison body,
/// borrows metadata from a parent or invents natal civil fields. Calculating
/// factories move their real result into this base; the kind and frame describe
/// how that result was produced.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompositeSubject {
    /// Actual inherited base fields, serialized inline without a second body.
    #[serde(flatten)]
    pub subject: Box<BaseSubject>,
    /// First actual natal parent.
    pub first_subject: Box<Subject>,
    /// Second actual natal parent.
    pub second_subject: Box<Subject>,
    /// How the chart was built.
    pub composite_chart_type: CompositeChartType,
    /// Held angle; absent on Davison and accepted legacy midpoint documents.
    pub house_anchor: Option<CompositeHouseAnchor>,
    /// Resulting cusp-frame provenance, paired with the optional anchor.
    pub house_frame: Option<CompositeHouseFrame>,
}

impl<'de> Deserialize<'de> for CompositeSubject {
    /// Decode raw input through the shared base and existing dated parent reader.
    ///
    /// Reading input Value preserves scalar type requests across the flattened
    /// base. Both parents retain their canonical validation and storage; supplied
    /// optional metadata is not parsed as a date or used to recast any chart.
    /// No live model is serialized or reconstructed through a second schema.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        use serde::de::Error;
        let raw = serde_json::Value::deserialize(deserializer)?;
        let subject: Box<BaseSubject> =
            crate::foundation::model_validation::document::numeric_fields(&raw)
                .map_err(D::Error::custom)?;
        let parent = |name| {
            let document = raw.get(name).ok_or_else(|| D::Error::missing_field(name))?;
            crate::subjects::subject::dated_subject_from_model_document(document)
                .map_err(D::Error::custom)
        };
        let first_subject = parent("first_subject")?;
        let second_subject = parent("second_subject")?;
        let kind = raw
            .get("composite_chart_type")
            .ok_or_else(|| D::Error::missing_field("composite_chart_type"))?;
        let composite_chart_type =
            CompositeChartType::deserialize(kind).map_err(D::Error::custom)?;
        let house_anchor = Option::<CompositeHouseAnchor>::deserialize(
            raw.get("house_anchor").unwrap_or(&serde_json::Value::Null),
        )
        .map_err(D::Error::custom)?;
        let house_frame = Option::<CompositeHouseFrame>::deserialize(
            raw.get("house_frame").unwrap_or(&serde_json::Value::Null),
        )
        .map_err(D::Error::custom)?;
        Ok(Self {
            subject,
            first_subject,
            second_subject,
            composite_chart_type,
            house_anchor,
            house_frame,
        })
    }
}

impl std::ops::Deref for CompositeSubject {
    type Target = BaseSubject;
    /// Borrow the single base owner, including its exact point/house slots.
    fn deref(&self) -> &Self::Target {
        &self.subject
    }
}

impl std::ops::DerefMut for CompositeSubject {
    /// Mutate the actual base; no copied point or metadata view is maintained.
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.subject
    }
}

impl CompositeSubject {
    /// Borrow a calculated point from its canonical base field.
    pub fn point(&self, point: AstrologicalPoint) -> Option<&ChartPoint> {
        self.subject.point(point)
    }

    /// Read the twelve actual cusp longitudes in house order, in degrees.
    pub fn cusp_longitudes(&self) -> [f64; 12] {
        self.subject.cusp_longitudes()
    }

    /// Absolute longitude in degrees of a calculated canonical point field.
    pub fn point_longitude(&self, point: AstrologicalPoint) -> Option<f64> {
        self.subject.point_longitude(point)
    }
}

// ---------------------------------------------------------------------------
// Composite model-document validation
// ---------------------------------------------------------------------------

/// Format an anchor/frame slot the pin's `{...!r}` way: the source
/// spelling in single quotes, or `None`.
///
/// The pin's anchor/frame literals are plain strings, so its refusal
/// texts read `house_anchor='ascendant', house_frame=None`.
fn format_frame_slot(slot: Option<&str>) -> String {
    match slot {
        Some(value) => format!("'{value}'"),
        None => "None".to_owned(),
    }
}

/// House anchor/frame invariant (source
/// `CompositeSubjectModel._davison_charts_carry_no_house_frame`).
///
/// A Davison chart is cast as an ordinary chart and records neither
/// provenance field; a midpoint chart records both or neither (an a86
/// payload carries neither and still validates). The factory always
/// builds both-set midpoint charts and neither-set Davison charts, so
/// the check bites only on hand-built or stored documents.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the pin's
/// `ValueError` sentence on the first failing arm.
pub fn check_composite_frame(composite: &CompositeSubject) -> Result<()> {
    check_composite_frame_fields(
        composite.composite_chart_type,
        composite.house_anchor,
        composite.house_frame,
    )
}

/// Check admitted composite provenance without constructing a complete model.
/// The existing public checker and stored-field diagnostics share these exact
/// typed operands and first-failure order. No house, parent or chart is computed.
///
/// # Errors
/// Returns the same canonical ValueError message for Davison provenance or a
/// one-sided midpoint pair; all valid combinations leave their fields unchanged.
pub(crate) fn check_composite_frame_fields(
    chart_type: CompositeChartType,
    house_anchor: Option<CompositeHouseAnchor>,
    house_frame: Option<CompositeHouseFrame>,
) -> Result<()> {
    let anchor = format_frame_slot(house_anchor.map(|anchor| anchor.as_str()));
    let frame = format_frame_slot(house_frame.map(|frame| frame.as_str()));
    if chart_type == CompositeChartType::Davison {
        if house_anchor.is_some() || house_frame.is_some() {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "A Davison composite has no house frame to record: it is cast as an ordinary chart. Got house_anchor={anchor}, house_frame={frame}."
            )));
        }
        return Ok(());
    }
    if house_anchor.is_none() != house_frame.is_none() {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "A midpoint composite records both its house anchor and what became of it, or neither — an a86 payload carries neither and still validates. Got house_anchor={anchor}, house_frame={frame}."
        )));
    }
    Ok(())
}

/// Run the pin's composite-model validators over an owned
/// [`CompositeSubject`].
///
/// Covers the inherited base arms (strict ayanamsa invariant,
/// coincident-group shape — `CompositeSubjectModel` extends
/// `AstrologicalBaseModel`) plus the Davison/midpoint frame invariant.
/// The inherited twelve named cusp fields remain in the canonical base; the
/// input reader derives legacy coincident groups before decoding those fields.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the pin's
/// `ValueError` sentence on the first failing invariant.
pub fn validate_composite_model(composite: CompositeSubject) -> Result<CompositeSubject> {
    check_composite_model(&composite)?;
    Ok(composite)
}

/// Validate borrowed frame/base fields without moving a complete model.
/// Group shape precedes ayanamsa and frame checks, exactly as for owned callers.
fn check_composite_model(composite: &CompositeSubject) -> Result<()> {
    check_coincident_groups(&composite.coincident_house_cusps)?;
    validate_ayanamsa_fields(
        composite.zodiac_type,
        composite.sidereal_mode,
        composite.custom_ayanamsa_t0,
        composite.custom_ayanamsa_ayan_t0,
    )?;
    check_composite_frame(composite)
}

/// Deserialize a user-supplied `CompositeSubjectModel` document.
///
/// Missing `house_anchor`/`house_frame` read as `None` (the pin defaults
/// both, so a86 midpoint payloads still validate); then the inherited
/// base validators and the frame invariant run. The `--param
/// composite_subject=` slot funnels through here.
///
/// # Errors
///
/// Returns ordered [`KerykeionError::ModelValidationErrors`] for canonical
/// field/model-rule failures. Native capacity and decoder failures retain their
/// existing carriers; parent locations and original after-rule inputs are kept.
pub fn composite_from_model_document(document: &serde_json::Value) -> Result<CompositeSubject> {
    composite_from_model_document_with(document, |prepared| {
        serde_json::from_value(prepared)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))
    })
}

/// Decode supplied composite fields using selected scalar admission and storage.
///
/// A flattened legacy cusp ring is derived before decoding. The existing group,
/// ayanamsa and composite-frame checks then inspect the borrowed decoded owner,
/// which is returned unchanged. No subject, point or house calculation runs.
///
/// # Errors
/// Propagates the existing derivation, decoder and ordered model-check errors.
/// Both actual parent fields use the existing dated subject admission owner.
pub fn composite_from_model_document_with<T: std::borrow::Borrow<CompositeSubject>>(
    document: &serde_json::Value,
    decode: impl FnOnce(serde_json::Value) -> Result<T>,
) -> Result<T> {
    composite_from_ordered_model_document_with(document, None, decode)
}

/// Retain optional ordered operands through the same composite admission stages.
/// The original before policy, decoder and post-decode guard run unchanged.
pub(crate) fn composite_from_ordered_model_document_with<
    T: std::borrow::Borrow<CompositeSubject>,
>(
    document: &serde_json::Value,
    ordered: Option<&crate::foundation::json::Value>,
    decode: impl FnOnce(serde_json::Value) -> Result<T>,
) -> Result<T> {
    let (prepared, prepared_ordered) =
        crate::subjects::subject::prepare_subject_model_document(document, ordered)?;
    crate::foundation::model_validation::document::validate_subject_fields_ordered(
        &prepared,
        document,
        crate::foundation::model_validation::document::SubjectModel::Composite,
        prepared_ordered.as_ref(),
        ordered,
    )?;
    let model = decode(prepared)?;
    check_composite_model(model.borrow())?;
    Ok(model)
}

// ---------------------------------------------------------------------------
// Composite factory
// ---------------------------------------------------------------------------

/// Copied public frame configuration of a composite factory.
/// Field names and units match the parents; no location or instant is invented.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompositeConfiguration {
    /// Tropical or sidereal longitude frame.
    pub zodiac_type: crate::foundation::enums::ZodiacType,
    /// Named sidereal model, when selected.
    pub sidereal_mode: Option<crate::foundation::systems::SiderealMode>,
    /// USER epoch in Julian days.
    pub custom_ayanamsa_t0: Option<f64>,
    /// USER ayanamsa at the epoch, in degrees.
    pub custom_ayanamsa_ayan_t0: Option<f64>,
    /// Requested house-system identifier.
    pub houses_system_identifier: crate::foundation::systems::HouseSystem,
    /// Public requested house-system name.
    pub houses_system_name: String,
    /// Planetary frame.
    pub perspective_type: Perspective,
    /// Canonical house names in public order.
    pub houses_names_list: Vec<HouseName>,
}
impl CompositeConfiguration {
    /// Copy a parent's admitted frame and house metadata without recalculation.
    /// Custom reference parameters and house-name order are retained unchanged;
    /// compatibility with another parent is checked by [`composite_settings`].
    pub fn from_subject<M>(subject: &crate::foundation::models::Subject<M>) -> Self {
        Self {
            zodiac_type: subject.zodiac_type,
            sidereal_mode: subject.sidereal_mode,
            custom_ayanamsa_t0: subject.custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0: subject.custom_ayanamsa_ayan_t0,
            houses_system_identifier: subject.houses_system_identifier,
            houses_system_name: subject.houses_system_name.clone(),
            perspective_type: subject.perspective_type,
            houses_names_list: subject.houses_names_list.clone(),
        }
    }
}

/// Validate the public factory anchor without defaulting an invalid request.
/// Unknown literals return the public Kerykeion factory diagnostic.
pub fn composite_factory_anchor(value: &str) -> Result<CompositeHouseAnchor> {
    CompositeHouseAnchor::parse(value).map_err(|_| KerykeionError::ApplicationError(format!(
        "'{value}' is not a valid composite house anchor! Available anchors are: ('auto', 'ascendant', 'midheaven')")))
}

/// Typed public data used by the factory's equality protocol.
/// Field-set bookkeeping does not distinguish canonical Pydantic values.
#[derive(PartialEq)]
pub struct CompositeFactoryIdentity {
    /// Canonical first-parent field values, excluding field-set bookkeeping.
    pub first: serde_json::Value,
    /// Canonical second-parent field values, retaining the public parent order.
    pub second: serde_json::Value,
    /// Effective composite chart name used by factory equality.
    pub name: String,
    /// Admitted public house-anchor spelling used by factory equality.
    pub anchor: String,
}

/// Required public point fields at the typed composite boundary.
/// Opposite primaries and the four axes are the same inputs consumed by the
/// single midpoint kernel. Davison also reads the ten enrichment indicators.
pub fn composite_point_inputs(
    active: &[AstrologicalPoint],
    davison: bool,
) -> Vec<AstrologicalPoint> {
    let mut points = active.to_vec();
    for (opposite, pair) in OPPOSITE_PAIRS_ORDERED {
        if (points.contains(&opposite) || points.contains(&pair.primary))
            && !points.contains(&pair.primary)
        {
            points.push(pair.primary);
        }
    }
    for point in [
        AstrologicalPoint::Ascendant,
        AstrologicalPoint::MediumCoeli,
        AstrologicalPoint::Descendant,
        AstrologicalPoint::ImumCoeli,
    ] {
        if !points.contains(&point) {
            points.push(point);
        }
    }
    if davison {
        for point in [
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
        ] {
            if !points.contains(&point) {
                points.push(point);
            }
        }
    }
    points
}

/// Captured public factory options consumed by one typed operation.
/// Longitudes in its parent models are degrees; no civil metadata is required
/// for midpoint construction, and no public parent is reconstructed.
pub struct CompositeRequest<'a> {
    /// Effective composite chart label, already defaulted or supplied by the caller.
    pub name: &'a str,
    /// Requested midpoint-house anchor; Davison charts do not use a house anchor.
    pub house_anchor: CompositeHouseAnchor,
    /// Common active points in the first parent's original selection order.
    pub active_points: &'a [AstrologicalPoint],
    /// Compatible parent frame and requested house metadata captured at entry.
    pub configuration: &'a CompositeConfiguration,
}

/// Only parent data consumed by midpoint geometry and fallback provenance.
/// Longitudes are ecliptic degrees; no civil metadata, sign labels, kinematics,
/// enrichment or point provenance participates in this longitude-only kernel.
/// This owned boundary value is request-local and never caches caller models.
#[derive(Debug, Clone)]
pub struct CompositeMidpointParent {
    /// Parent label used by effective-house mismatch diagnostics.
    pub name: String,
    /// House division selected by the existing fallback metadata policy.
    pub effective_house_system: crate::foundation::systems::HouseSystem,
    /// Actual selected division name, retaining the declared fallback spelling.
    pub effective_house_system_name: String,
    /// Twelve cusp longitudes in public house order, in degrees.
    pub cusp_longitudes: [f64; 12],
    /// Present requested point/angle longitudes in degrees.
    pub point_longitudes: Vec<(AstrologicalPoint, f64)>,
    /// Original matching provenance record for the midpoint output.
    pub main_house_fallback: Option<crate::foundation::models::PolarHouseFallback>,
}

impl CompositeMidpointParent {
    /// Project admitted declared parent data through the existing house policy.
    /// The first matching fallback owns both effective house metadata and the
    /// returned provenance. Empty/unparseable identifiers and absent names keep
    /// the declared system, as on a complete native subject. No houses, point
    /// positions, time values or other metadata are calculated here.
    pub fn from_declared(
        name: String,
        house_system: crate::foundation::systems::HouseSystem,
        house_system_name: String,
        cusp_longitudes: [f64; 12],
        point_longitudes: Vec<(AstrologicalPoint, f64)>,
        fallbacks: Vec<crate::foundation::models::PolarHouseFallback>,
    ) -> Self {
        let fallback =
            crate::foundation::models::house_defaults::first_matching(
                fallbacks.into_iter().map(Ok::<_, std::convert::Infallible>),
                |record| {
                    Ok(record.requested_house_system_identifier == house_system.code().to_string())
                },
            )
            .unwrap_or_else(|never| match never {});
        let selected_system = fallback
            .as_ref()
            .map(|record| record.used_house_system_identifier.as_str());
        let effective_house_system =
            crate::foundation::models::house_defaults::effective_text(selected_system)
                .and_then(|identifier| {
                    crate::foundation::systems::HouseSystem::parse(identifier).ok()
                })
                .unwrap_or(house_system);
        let selected_name = fallback
            .as_ref()
            .and_then(|record| record.used_house_system_name.as_deref());
        let effective_house_system_name =
            crate::foundation::models::house_defaults::effective_text(selected_name)
                .map_or(house_system_name, str::to_owned);
        Self {
            name,
            effective_house_system,
            effective_house_system_name,
            cusp_longitudes,
            point_longitudes,
            main_house_fallback: fallback,
        }
    }

    /// Project only the requested geometric inputs from a complete native model.
    /// The same minimal representation feeds the sole midpoint kernel for CLI
    /// callers and for the public binding; no replacement point is fabricated.
    pub fn from_subject<M>(
        subject: &crate::foundation::models::Subject<M>,
        active: &[AstrologicalPoint],
    ) -> Self {
        let points = composite_point_inputs(active, false)
            .into_iter()
            .filter_map(|point| subject.point_longitude(point).map(|value| (point, value)))
            .collect();
        Self::from_declared(
            subject.name.clone(),
            subject.houses_system_identifier,
            subject.houses_system_name.clone(),
            subject.cusp_longitudes(),
            points,
            subject.polar_house_fallbacks.clone(),
        )
    }

    fn point_longitude(&self, point: AstrologicalPoint) -> Option<f64> {
        self.point_longitudes
            .iter()
            .find(|(candidate, _)| *candidate == point)
            .map(|(_, value)| *value)
    }
}

/// Midpoint base and its actual cusp-frame provenance.
/// Parent ownership is attached by the calling product without cloning a
/// Python object or fabricating natal date/time fields.
pub struct CompositeMidpoint {
    /// Computed midpoint points and cusps, without invented natal time/place data.
    pub subject: BaseSubject,
    /// Resulting cusp-ring classification: anchored, individual midpoints or gapped.
    pub house_frame: CompositeHouseFrame,
}

/// The actual time/place fields consumed by a Davison recast.
/// Julian day is UT; latitude/longitude are decimal degrees.
pub struct DavisonLocation<'a> {
    /// Parent birth instant as a UT Julian day.
    pub julian_day: f64,
    /// Parent geographic latitude in north-positive decimal degrees.
    pub lat: f64,
    /// Parent geographic longitude in east-positive decimal degrees.
    pub lng: f64,
    /// Parent city label retained when composing the recast location name.
    pub city: &'a str,
    /// Parent nation label retained in the recast's descriptive location data.
    pub nation: &'a str,
}

/// Validate public parent settings and select common points in first-parent order.
/// Returns the requested/default chart name and points. Incompatible frames or
/// an empty intersection return the same application error as the public factory.
pub fn composite_settings(
    first_name: &str,
    first_active: &[AstrologicalPoint],
    first_config: &CompositeConfiguration,
    second_name: &str,
    second_active: &[AstrologicalPoint],
    second_config: &CompositeConfiguration,
    name: Option<&str>,
) -> Result<(String, Vec<AstrologicalPoint>)> {
    recast::settings(
        first_name,
        first_active,
        first_config,
        second_name,
        second_active,
        second_config,
        name,
    )
}

/// Assemble midpoint base data from admitted typed parent fields.
/// The same kernel serves native subjects and the Python boundary. It never
/// reads civil metadata or calculates astronomy; diagnostic failures propagate.
pub fn composite_midpoint<M>(
    first: &crate::foundation::models::Subject<M>,
    second: &crate::foundation::models::Subject<M>,
    request: CompositeRequest<'_>,
    sink: &mut dyn FnMut(CompositeDiagnostic) -> Result<()>,
) -> Result<CompositeMidpoint> {
    recast::midpoint_base(first, second, request, sink)
}

/// Assemble midpoint output from only its actual typed geometric inputs.
/// This calls the same kernel as [`composite_midpoint`]. Missing required
/// point longitudes, incompatible effective house systems and diagnostic sink
/// failures retain the existing application errors. No astronomy is performed.
pub fn composite_midpoint_from_inputs(
    first: &CompositeMidpointParent,
    second: &CompositeMidpointParent,
    request: CompositeRequest<'_>,
    sink: &mut dyn FnMut(CompositeDiagnostic) -> Result<()>,
) -> Result<CompositeMidpoint> {
    recast::midpoint_inputs(first, second, request, sink)
}

/// Select a Davison natal request using real parent time/place and a captured
/// calendar. Invalid custom ayanamsa requests and calendar/sink errors propagate
/// before the existing natal producer runs; no alternate ephemeris is selected.
pub fn composite_davison_request<M>(
    first: (&crate::foundation::models::Subject<M>, DavisonLocation<'_>),
    second: (&crate::foundation::models::Subject<M>, DavisonLocation<'_>),
    request: CompositeRequest<'_>,
    custom: Option<(f64, f64)>,
    calendar: &dyn crate::techniques::progressions::ProgressionCalendar,
    sink: &mut dyn FnMut(CompositeDiagnostic) -> Result<()>,
) -> Result<BirthData> {
    recast::davison_request(first, second, request, custom, calendar, sink)
}

/// Public logger category selected by the composite application kernel.
#[derive(Debug, Clone, Copy)]
pub enum CompositeDiagnosticLevel {
    /// Midpoint cusp-frame decision that does not prevent chart construction.
    Info,
    /// Recoverable cusp gaps, enrichment disagreement or unrepresentable civil dates.
    Warning,
}
/// An already decided application message; sinks do no chart computation.
#[derive(Debug, Clone)]
pub struct CompositeDiagnostic {
    /// Severity selected by the composite kernel at the diagnostic's origin.
    pub level: CompositeDiagnosticLevel,
    /// Public logging owner of this already selected diagnostic.
    pub logger: &'static str,
    /// Complete application message, ready to emit without formatting callbacks.
    pub message: String,
}

/// Build midpoint and Davison composite charts from two subjects.
///
/// Mirrors `CompositeSubjectFactory`: both subjects must share zodiac
/// type, sidereal mode (including `USER` definitions), house system
/// (identifier and name) and perspective, and share at least one active
/// point.
///
/// Identity semantics mirror the source dunders at the builder level:
/// `Clone` is `__copy__` (the anchor travels as an ordinary field),
/// derived `PartialEq` is `__eq__` (same parents, name and anchor — plus
/// `active_points`, which [`new`](Self::new) derives deterministically
/// from the parents, so it cannot distinguish factories the source calls
/// equal), and [`Display`](std::fmt::Display) is `__str__`/`__repr__`.
/// There is no `__hash__`: composite payloads contain `f64` fields, and
/// nothing keys maps or caches on composites.
#[derive(Debug, Clone, PartialEq)]
pub struct CompositeSubjectFactory<'a> {
    first_subject: &'a Subject,
    second_subject: &'a Subject,
    name: String,
    house_anchor: CompositeHouseAnchor,
    active_points: Vec<AstrologicalPoint>,
    configuration: CompositeConfiguration,
}

impl<'a> std::fmt::Display for CompositeSubjectFactory<'a> {
    /// Human-readable chart description, exactly like the source
    /// `__str__` (`Composite Chart Data for {name}`).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Composite Chart Data for {}", self.name)
    }
}

impl<'a> CompositeSubjectFactory<'a> {
    /// Validate two subjects for compositing.
    ///
    /// Mirrors `CompositeSubjectFactory.__init__`: the anchor is checked
    /// (anything but the three source spellings is refused, never silently
    /// `"auto"`), the common active points are taken in the first
    /// subject's order, and the name defaults to `"<first> and <second>
    /// Composite Chart"`. Non-subject inputs, which the source refuses
    /// with an explicit message when `active_points` is missing (e.g.
    /// `None` passed in), are unrepresentable here: the factory borrows
    /// two [`Subject`]s, so a non-subject cannot reach the constructor.
    /// Under a `USER` sidereal mode both subjects' custom-ayanamsa
    /// definitions travel, so the composite never lands in the
    /// self-inconsistent state (mode `USER`, fields absent) the model
    /// validator would reject.
    ///
    /// Fails loudly on incompatible settings or with no common active
    /// point (an empty intersection would otherwise diverge silently
    /// between the midpoint path, which yields an empty chart, and the
    /// Davison path, where an empty list reads as "no filter").
    pub fn new(
        first_subject: &'a Subject,
        second_subject: &'a Subject,
        chart_name: Option<&str>,
        house_anchor: CompositeHouseAnchor,
    ) -> Result<Self> {
        recast::initialize(first_subject, second_subject, chart_name, house_anchor)
    }

    /// Chart name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Requested house anchor.
    pub fn house_anchor(&self) -> CompositeHouseAnchor {
        self.house_anchor
    }

    /// Common active points in the first subject's order.
    pub fn active_points(&self) -> &[AstrologicalPoint] {
        &self.active_points
    }

    /// Build the midpoint composite chart.
    ///
    /// Planetary positions are circular means of the same point in both
    /// parents (the seam-safe vector mean: 350° and 10° meet at 0°); house
    /// cusps keep their own house number on the frame hung from the held
    /// angle (see [`composite_frame`]) — never re-sorted by longitude,
    /// which would file the averaged tenth cusp into a lower slot and swap
    /// the composite Midheaven with the Imum Coeli. Derived opposites
    /// (Descendant, south nodes, Priapus, ...) hang from their primary
    /// rather than being averaged on their own — two points half a circle
    /// apart are the same unordered pair as their own opposites, so a
    /// symmetric mean would hand both the same longitude. Only points the
    /// parents share are carried, and the recorded house system keeps the
    /// *request* (a substitution forced by one parent's latitude is a fact
    /// about that parent, visible through the inherited
    /// `polar_house_fallbacks`, not a preference the relationship adopted).
    /// The lunar phase is geocentric-only (`None` on other perspectives,
    /// and `None` when Sun or Moon is absent); the frame outcome is
    /// recorded as [`CompositeHouseFrame`].
    pub fn midpoint(&self) -> Result<CompositeSubject> {
        recast::midpoint(self)
    }

    /// Build midpoint data while delivering each existing public diagnostic.
    /// Sink failures abort once at that stage; no operation or callback is retried.
    pub fn midpoint_with_diagnostics(
        &self,
        sink: &mut dyn FnMut(CompositeDiagnostic) -> Result<()>,
    ) -> Result<CompositeSubject> {
        recast::midpoint_with_diagnostics(self, sink)
    }

    /// Build the Davison composite chart.
    ///
    /// The midpoint in **time** (mean Julian Day) and **space** (plain-mean
    /// latitude, `circular_mean(lng + 180) - 180` longitude composition) is
    /// computed, then a real natal chart is cast for that derived moment
    /// and location through `backend`. Unlike the midpoint composite, the
    /// Davison chart holds valid astronomical positions that actually
    /// occurred.
    ///
    /// The recast is filed as `Davison(<first-city>-<second-city>)` under
    /// the first parent's nation with `Etc/GMT`: the midpoint components
    /// are UTC civil fields, so no wall-time conversion must happen
    /// downstream (the source's reason for the same choice is that its
    /// calendar inverse returns UTC — converting again would double-count
    /// the offset).
    ///
    /// `custom_ayanamsa` carries the `USER` definition when the subjects
    /// use `sidereal_mode = "USER"`, where both halves are required
    /// together (like the source). Fixed stars and enrichment requests travel only
    /// when both parents carried them, through the same checked birth producer.
    /// Nakshatra ayanamsa definitions travel on agreement; explicit recast arguments
    /// retain precedence. Disagreement emits the Source warning and uses the birth
    /// producer's current default. Existing producer errors propagate unchanged;
    /// this wrapper neither implements astronomy nor supplies missing enrichments.
    pub fn davison<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        custom_ayanamsa: Option<(f64, f64)>,
    ) -> Result<CompositeSubject> {
        recast::davison(self, backend, custom_ayanamsa)
    }
}

/// Normalize a longitude into `[-180, 180)` (Davison space midpoint).
///
/// Values already in range pass through untouched (no modulo round-off);
/// this mirrors the source's inline `circular_mean(lng + 180) - 180`,
/// which lands in `[-180, 180)` by construction. The `+180` spelling is
/// unreachable through that composition and is folded to `-180`
/// defensively (same meridian, source-range spelling).
#[cfg(test)]
fn normalize_longitude_range(longitude: f64) -> f64 {
    if (-180.0..180.0).contains(&longitude) || longitude == 180.0 {
        if longitude == 180.0 {
            -180.0
        } else {
            longitude
        }
    } else {
        (longitude + 180.0).rem_euclid(360.0) - 180.0
    }
}

// ---------------------------------------------------------------------------
// Davison midpoint calendar decomposition
// ---------------------------------------------------------------------------

/// Decompose a Davison midpoint Julian Day into UTC birth components.
///
/// CE midpoints use the proleptic Gregorian calendar, matching the
/// datetimes used everywhere else in the crate. BCE midpoints instead
/// decompose the LMT-shifted instant in the Julian calendar — the exact
/// inverse of the BCE birth-data branch, which re-encodes year < 1
/// components in Julian and subtracts the longitude-LMT offset. Rounding
/// is to the nearest second with calendar-aware midnight carry, shared
/// with the event factories' timestamp formatting: `(hour * 3600 + 0.5)
/// .floor()` is the pin's `int(hour * 3600 + 0.5)` idiom, identical on
/// the non-negative hour fraction the calendar inverse returns. The BCE
/// probe reads the LMT-shifted instant in the Julian calendar, like the
/// pin's `revjul` probe; its two clamps cost at most a second (23:59:59,
/// keeping the BCE branch) and under ~2.5 days (the unrepresentable gap
/// before 1 CE Jan 1).
#[cfg(test)]
fn davison_midpoint_components(mid_jd: f64, mid_lng: f64) -> Result<(i32, i32, i32, i32, i32, u8)> {
    recast::davison_components(
        mid_jd,
        mid_lng,
        &crate::techniques::progressions::NativeProgressionCalendar,
        &mut |record| {
            log::warn!("{}", record.message);
            Ok(())
        },
    )
}

// ---------------------------------------------------------------------------
// Relocation
// ---------------------------------------------------------------------------

/// The four axial angles, skipped by the relocation house reassignment
/// (they are recomputed for the new location just above).
const RELOCATED_AXIAL_POINTS: [AstrologicalPoint; 4] = [
    AstrologicalPoint::Ascendant,
    AstrologicalPoint::MediumCoeli,
    AstrologicalPoint::Descendant,
    AstrologicalPoint::ImumCoeli,
];

/// Relocate a natal chart to a new geographic location.
///
/// Planetary positions stay exactly as in `subject`; houses, angles,
/// Vertex/Anti-Vertex and the Ascendant-derived Arabic Parts are
/// recomputed for (`new_lat`, `new_lng`) through the same house wrapper
/// the natal factory uses (same configured session, polar fallback
/// included). A sidereal Whole Sign ring is built from the sidereal
/// Ascendant by the backend itself, never approximated by rotating
/// tropical cusps (which would leave the first cusp between sign
/// boundaries and move houses even when relocating onto the birthplace).
/// Sect is recomputed for the new horizon at sea level, and
/// the local calendar fields follow `new_tz_str` (a BCE subject's local
/// fields are Local Mean Time, so they move with longitude alone).
///
/// The UTC moment never moves; the local calendar fields are recomputed
/// only for a new non-empty timezone, or for a BCE subject (empty counts
/// as absent, like the source's `or`). An empty `new_city` files the
/// houses call under the subject's own name, and the requested house
/// system stays put — a substitution belonged to one location, and
/// rendering reads the effective system instead.
///
/// Latitude and longitude are in degrees, with north and east positive.
/// An absent or empty `new_nation` keeps the natal country code. The returned
/// chart owns its points. Stored points, including fixed stars and active
/// midpoints, use the relocated houses. Local-space fields, Gauquelin sectors
/// and the Gauquelin cusp array are cleared. When the natal chart contains
/// essential dignity data, the dignity fields are recalculated for the new sect.
///
/// # Errors
///
/// * Topocentric charts fail: their positions embed the natal observer's
///   parallax and cannot be kept while coherently moving the observer.
/// * Latitude outside `[-90, 90]` fails. Longitude wraps into `[-180, 180)`.
/// * Local time conversion can fail for an invalid stored UTC instant,
///   an invalid or unavailable timezone, or an instant outside the
///   supported civil range.
pub fn relocate_subject<B: HouseService + ObserverService + ?Sized>(
    backend: &B,
    subject: &Subject,
    new_lat: f64,
    new_lng: f64,
    new_city: &str,
    new_nation: Option<&str>,
    new_tz_str: Option<&str>,
) -> Result<Subject> {
    relocate_subject_with_services(
        backend,
        subject,
        RelocationDestination {
            latitude: new_lat,
            longitude: new_lng,
            city: new_city,
            nation: new_nation,
            timezone: new_tz_str,
        },
        None,
        None,
        &mut |_| Ok(()),
    )
    .map(|outcome| outcome.subject)
}

/// Public relocation diagnostics already decided by the typed executor.
#[derive(Debug, Clone)]
pub enum RelocationDiagnostic {
    /// The requested house system required the recorded polar substitution.
    PolarFallback(crate::foundation::models::PolarHouseFallback),
    /// Horizon acquisition failed; the ordinary day-chart default was selected.
    AssumedDiurnal(String),
}

/// Projection metadata for a point constructed anew by relocation.
#[derive(Debug, Clone)]
pub struct RelocatedPointProjection {
    /// Canonical public point field, or a canonical house field.
    pub field: String,
    /// Lots retain their original five source-provenance fields, including nulls.
    pub retains_provenance: bool,
}

/// Completed relocation and its public point-construction field sets.
#[derive(Debug, Clone)]
pub struct RelocationOutcome {
    /// The independently owned relocated chart.
    pub subject: Subject,
    /// Points rebuilt from degree rather than copied from the original model.
    pub rebuilt_points: Vec<RelocatedPointProjection>,
}

/// Geographic destination and optional civil labels for relocating one subject.
#[derive(Clone, Copy, Debug)]
pub struct RelocationDestination<'a> {
    /// Latitude in degrees north.
    pub latitude: f64,
    /// Longitude in degrees east.
    pub longitude: f64,
    /// City label recorded for the relocated subject.
    pub city: &'a str,
    /// Optional nation label supplied for the destination.
    pub nation: Option<&'a str>,
    /// Optional destination timezone identifier.
    pub timezone: Option<&'a str>,
}

/// Reuse relocation with captured host configuration and an optional calendar.
///
/// Paths and the public calendar adapter are captured by the caller once. The
/// original house/sect kernels still own every calculation. Diagnostic delivery
/// occurs at the corresponding decision and can return its original error.
/// Default Core callers use the ordinary host paths and native Julian calendar.
///
/// # Errors
/// Preserves the relocation configuration, geometry, timezone and backend errors.
/// Caller-adapter errors and diagnostic-sink failures propagate without replay.
pub fn relocate_subject_with_services<B: HouseService + ObserverService + ?Sized>(
    backend: &B,
    subject: &Subject,
    destination: RelocationDestination<'_>,
    paths: Option<&crate::foundation::host_timezone::HostTimezonePaths>,
    calendar: Option<&dyn crate::foundation::time::birth_conversion::BceCalendar>,
    diagnostic: &mut dyn FnMut(RelocationDiagnostic) -> Result<()>,
) -> Result<RelocationOutcome> {
    relocate_subject_with_formulas(
        backend,
        subject,
        destination,
        paths,
        calendar,
        diagnostic,
        None,
    )
}

/// Relocate using the caller's ordered Lot definitions and formulas.
///
/// Latitude is in degrees north and longitude in degrees east. The result
/// includes the relocated chart and the names of points rebuilt from their
/// available prerequisites and the relocated sect.
///
/// # Errors
/// Topocentric charts and invalid locations are rejected. House, calendar,
/// formula and diagnostic callback failures propagate with their original cause.
pub fn relocate_subject_with_formulas<B: HouseService + ObserverService + ?Sized>(
    backend: &B,
    subject: &Subject,
    destination: RelocationDestination<'_>,
    paths: Option<&crate::foundation::host_timezone::HostTimezonePaths>,
    calendar: Option<&dyn crate::foundation::time::birth_conversion::BceCalendar>,
    diagnostic: &mut dyn FnMut(RelocationDiagnostic) -> Result<()>,
    formulas: Option<&dyn ArabicPartFormulas>,
) -> Result<RelocationOutcome> {
    let RelocationDestination {
        latitude: new_lat,
        longitude: new_lng,
        city: new_city,
        nation: new_nation,
        timezone: new_tz_str,
    } = destination;
    if subject.perspective_type == Perspective::Topocentric {
        return Err(KerykeionError::InvalidConfiguration(
            "Cannot relocate a Topocentric chart: its planetary positions embed the parallax of the natal observer, so a coherent relocation would require recomputing the planets for the new observer. Re-create the subject with the new coordinates (perspective_type='Topocentric') instead.".to_owned(),
        ));
    }

    // The real latitude persists (no polar clamping); quadrant systems
    // undefined inside the polar circle fall back at the houses call.
    let new_lat = validate_latitude(new_lat)?;
    let new_lng = normalize_longitude(new_lng);

    // Houses and the later sect read share only immutable date preparation.
    // Keep the owned guard across callbacks, without borrowing configuration or
    // opening a source-trace scope; user tracing retains its original lifetime.
    let _preparation = backend.begin_preparation_scope();

    // The relocated ring goes through the same configured session and the
    // same polar-safe wrapper as the natal factory — in particular a
    // sidereal Whole Sign ring is built from the sidereal Ascendant, never
    // approximated by rotating tropical cusps.
    let request = HouseRequest {
        julian_day: subject.julian_day,
        latitude: new_lat,
        longitude: new_lng,
        system: subject.houses_system_identifier,
        zodiac: subject.zodiac_type,
        sidereal: subject.sidereal_mode,
        custom_ayanamsa_t0: subject.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: subject.custom_ayanamsa_ayan_t0,
        perspective: subject.perspective_type,
        observer: None,
        context: if new_city.is_empty() {
            subject.name.clone()
        } else {
            new_city.to_owned()
        },
        polar_strategy: PolarStrategy::SubstituteSystem,
    };
    let ring = backend.houses(&request).map_err(|error| match error {
        error @ (KerykeionError::InvalidValue(_)
        | KerykeionError::MissingIndex(_)
        | KerykeionError::Callback(_)) => error,
        error => KerykeionError::RequiredCalculationFailed {
            point: "houses".to_owned(),
            julian_day: subject.julian_day,
            detail: error.to_string(),
        },
    })?;
    if let Some(fallback) = &ring.polar_fallback {
        diagnostic(RelocationDiagnostic::PolarFallback(fallback.clone()))?;
    }
    let houses_degree_ut: [f64; 12] = ring.cusps;
    let angle_houses: HashMap<String, HouseName> = ring
        .angle_houses
        .iter()
        .map(|(k, h)| (k.clone(), *h))
        .collect();

    let mut relocated = subject.clone();
    let mut rebuilt_points: Vec<RelocatedPointProjection> = HouseName::ORDERED
        .iter()
        .map(|house| RelocatedPointProjection {
            field: house.as_str().to_lowercase(),
            retains_provenance: false,
        })
        .collect();

    // House cusps (no speeds: the source rebuilds them from the longitude
    // alone, exactly like the midpoint composite does).
    let cusp_points: [ChartPoint; 12] = HouseName::ORDERED
        .iter()
        .enumerate()
        .map(|(i, house)| point_from_degree(ring.cusps[i], house.as_str(), PointType::House))
        .collect::<Result<Vec<_>>>()?
        .try_into()
        .expect("twelve cusps built");
    relocated.first_house = cusp_points[0].clone();
    relocated.second_house = cusp_points[1].clone();
    relocated.third_house = cusp_points[2].clone();
    relocated.fourth_house = cusp_points[3].clone();
    relocated.fifth_house = cusp_points[4].clone();
    relocated.sixth_house = cusp_points[5].clone();
    relocated.seventh_house = cusp_points[6].clone();
    relocated.eighth_house = cusp_points[7].clone();
    relocated.ninth_house = cusp_points[8].clone();
    relocated.tenth_house = cusp_points[9].clone();
    relocated.eleventh_house = cusp_points[10].clone();
    relocated.twelfth_house = cusp_points[11].clone();

    // Angles from the same ring geometry.
    let asc_deg = normalize_degree(ring.ascendant);
    let mc_deg = normalize_degree(ring.medium_coeli);
    let axis_degrees = [
        (AstrologicalPoint::Ascendant, asc_deg),
        (AstrologicalPoint::MediumCoeli, mc_deg),
        (
            AstrologicalPoint::Descendant,
            normalize_degree(asc_deg + 180.0),
        ),
        (
            AstrologicalPoint::ImumCoeli,
            normalize_degree(mc_deg + 180.0),
        ),
    ];
    for (field, degree) in axis_degrees {
        rebuilt_points.push(RelocatedPointProjection {
            field: field.key(),
            retains_provenance: false,
        });
        let mut point = point_from_degree(degree, field.as_str(), PointType::AstrologicalPoint)?;
        // Relocating towards a polar latitude is the common way to meet a
        // ring with cusps on top of each other: an angle gets the house it
        // opens rather than the earliest cusp sharing its longitude. The
        // Vertex has no such identity and reads as before.
        point.house = angle_houses
            .get(&field.key())
            .copied()
            .or_else(|| planet_house(degree, &houses_degree_ut).ok());
        point.retrograde = Some(false);
        if let Some(slot) = relocated.point_mut(field) {
            *slot = point;
        }
    }

    // Vertex / Anti-Vertex come from the same houses call (the Vertex is
    // house-system independent but location dependent).
    if subject.vertex.is_some() || subject.anti_vertex.is_some() {
        let vertex_deg = normalize_degree(ring.vertex);
        if subject.vertex.is_some() {
            let mut vertex = point_from_degree(vertex_deg, "Vertex", PointType::AstrologicalPoint)?;
            vertex.house = planet_house(vertex_deg, &houses_degree_ut).ok();
            vertex.retrograde = Some(false);
            relocated.vertex = Some(vertex);
            rebuilt_points.push(RelocatedPointProjection {
                field: "vertex".into(),
                retains_provenance: false,
            });
        }
        if subject.anti_vertex.is_some() {
            let anti_deg = normalize_degree(vertex_deg + 180.0);
            let mut anti =
                point_from_degree(anti_deg, "Anti_Vertex", PointType::AstrologicalPoint)?;
            anti.house = planet_house(anti_deg, &houses_degree_ut).ok();
            anti.retrograde = Some(false);
            relocated.anti_vertex = Some(anti);
            rebuilt_points.push(RelocatedPointProjection {
                field: "anti_vertex".into(),
                retains_provenance: false,
            });
        }
    }

    // Location-dependent enrichments were computed for the NATAL horizon:
    // null them rather than carrying stale values that silently describe
    // the wrong horizon.
    null_location_fields(&mut relocated);
    relocated.gauquelin_sector_cusps = None;

    // Any polar fallback the natal chart recorded describes the natal
    // location's house call, which was just replaced: overwrite rather
    // than append.
    relocated.polar_house_fallbacks = ring.polar_fallback.into_iter().collect();
    relocated.coincident_house_cusps = ring.coincident_cusps;
    // The requested system stays put so a further recast is not poisoned
    // by a substitution that belonged to one location; rendering reads
    // the effective system instead.

    relocated.city = new_city.to_owned();
    if let Some(nation) = new_nation
        && !nation.is_empty()
    {
        relocated.nation = nation.to_owned();
    }
    relocated.lat = new_lat;
    relocated.lng = new_lng;
    if let Some(tz) = new_tz_str.filter(|s| !s.is_empty()) {
        relocated.tz_str = tz.to_owned();
    }
    relocated.houses_names_list = HouseName::ORDERED.to_vec();

    // The UTC moment is unchanged; only its local representation moves. A
    // BCE subject has no named timezone (its local time IS Local Mean
    // Time), so a longitude change alone makes the stored local fields
    // stale — recompute them too. An empty timezone counts as absent
    // (the source's `new_tz_str or ...` gate).
    if new_tz_str.is_some_and(|s| !s.is_empty()) || subject.year < 1 {
        recompute_local_datetime_fields(
            &mut relocated,
            subject,
            new_lng,
            new_tz_str,
            paths,
            calendar,
        )?;
        relocated.day_of_week = if relocated.year < 1 {
            weekday_from_julian_day(subject.julian_day + new_lng / 15.0 / 24.0).to_owned()
        } else {
            crate::foundation::time::weekday_from_local_iso(
                &relocated.iso_formatted_local_datetime,
            )?
            .to_owned()
        };
    }

    // Sect follows the new horizon (sea level: the model carries no
    // observer altitude, and altitude only shifts sect by arcminutes near
    // sunrise/sunset).
    let is_diurnal = match backend.sun_altitude(subject.julian_day, new_lat, new_lng, 0.0) {
        Ok(sun) => sun.altitude >= 0.0,
        Err(cause) => {
            diagnostic(RelocationDiagnostic::AssumedDiurnal(cause.to_string()))?;
            true
        }
    };
    relocated.is_diurnal = Some(is_diurnal);
    refresh_relocated_dignities(&mut relocated, is_diurnal)?;

    // Ascendant-derived Arabic Parts with the relocated ASC and the
    // recomputed sect (planet positions are unchanged). Only Parts the
    // natal subject carried are recomputed; missing prerequisites skip
    // the Part. Provenance fields survive (relocation changes houses,
    // not primaries).
    rebuilt_points.extend(recompute_arabic_parts(
        &mut relocated,
        asc_deg,
        is_diurnal,
        &houses_degree_ut,
        formulas,
    )?);

    // Every non-axial stored point is re-housed against the relocated
    // cusps — not just active_points (derived opposites live outside the
    // default list and would otherwise keep their stale natal house).
    // House cusps are their own reference and must not be re-housed.
    for point in all_enumerated_points() {
        if RELOCATED_AXIAL_POINTS.contains(&point) {
            continue;
        }
        if let Some(slot) = relocated.point_mut(point) {
            let abs = slot.abs_pos;
            slot.house = planet_house(abs, &houses_degree_ut).ok();
        }
    }
    for star in &mut relocated.fixed_stars {
        star.house = planet_house(star.abs_pos, &houses_degree_ut).ok();
    }
    // Active midpoints are another list field outside active_points; like
    // the fixed stars above they keep their zodiacal position but must be
    // re-housed against the relocated cusps, else they keep a stale natal
    // house (visible in the report House column and the chart drawer).
    for mp in &mut relocated.active_midpoints {
        mp.house = planet_house(mp.abs_pos, &houses_degree_ut).ok();
    }

    Ok(RelocationOutcome {
        subject: relocated,
        rebuilt_points,
    })
}

/// Re-evaluate the same dignity fields when a relocated chart changes sect.
/// This is opt-in inherited data: an unenriched chart stays unenriched. The
/// existing typed dignity kernel supplies every value; no rule is duplicated.
fn refresh_relocated_dignities(subject: &mut Subject, is_diurnal: bool) -> Result<()> {
    if !all_enumerated_points().into_iter().any(|name| {
        subject
            .point(name)
            .is_some_and(|point| point.essential_dignity.is_some())
    }) {
        return Ok(());
    }
    for name in all_enumerated_points() {
        let Some(point) = subject.point_mut(name) else {
            continue;
        };
        let reading = crate::analysis::dignities::calculate_for_point(
            &point.name,
            point.sign,
            point.element,
            point.position,
            is_diurnal,
        )?;
        point.decan_number = reading.decan_number.map(i64::from);
        point.decan_ruler = reading.decan_ruler.map(str::to_owned);
        point.term_ruler = reading.term_ruler.map(str::to_owned);
        point.essential_dignity = reading.dignity.map(str::to_owned);
        point.dignity_score = reading.score.map(i64::from);
    }
    Ok(())
}

/// Reset horizon-dependent enrichments computed for another location.
fn null_location_fields(subject: &mut Subject) {
    for point in all_enumerated_points() {
        if let Some(slot) = subject.point_mut(point) {
            slot.azimuth = None;
            slot.altitude_above_horizon = None;
            slot.gauquelin_sector = None;
        }
    }
    for star in &mut subject.fixed_stars {
        star.azimuth = None;
        star.altitude_above_horizon = None;
        star.gauquelin_sector = None;
    }
}

/// Every point addressable through [`Subject::point_mut`].
fn all_enumerated_points() -> Vec<AstrologicalPoint> {
    vec![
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
        AstrologicalPoint::Ascendant,
        AstrologicalPoint::Descendant,
        AstrologicalPoint::MediumCoeli,
        AstrologicalPoint::ImumCoeli,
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
        AstrologicalPoint::ParsFortunae,
        AstrologicalPoint::ParsSpiritus,
        AstrologicalPoint::ParsAmoris,
        AstrologicalPoint::ParsFidei,
        AstrologicalPoint::Vertex,
        AstrologicalPoint::AntiVertex,
        AstrologicalPoint::MeanNorthLunarNode,
        AstrologicalPoint::TrueNorthLunarNode,
        AstrologicalPoint::MeanSouthLunarNode,
        AstrologicalPoint::TrueSouthLunarNode,
    ]
}

/// Quantize a longitude-derived Local Mean Time offset to whole seconds.
///
/// Mirrors the pin's `round(new_lng / 15.0 * 3600) / 3600.0`: Python's
/// `round()` is bankers (round-half-even), so an exact half-second tie goes
/// to the even second — the same quantization the BCE birth-data path
/// (`time.rs`) and `format_ancient_iso` apply. The recomputed local ISO
/// offset and the UT-derived instant then describe the identical time.
fn quantize_lmt_offset_hours(new_lng: f64) -> f64 {
    (new_lng / 15.0 * 3600.0).round_ties_even() / 3600.0
}

/// Recompute local fields only after the selected conversion succeeds.
///
/// BCE keeps the existing Julian-day/longitude-LMT branch. CE parses the stored
/// instant before selecting host TZif data and uses its plain timezone offset,
/// without observer-LMT substitution. Intermediate UTC and local years outside
/// 1..=9999 are refused before ISO or integer fields are assigned. Host selection honors
/// PYTHONTZPATH and never falls back to an embedded database.
fn recompute_local_datetime_fields(
    relocated: &mut Subject,
    original: &Subject,
    new_lng: f64,
    new_tz_str: Option<&str>,
    paths: Option<&crate::foundation::host_timezone::HostTimezonePaths>,
    calendar: Option<&dyn crate::foundation::time::birth_conversion::BceCalendar>,
) -> Result<()> {
    let year = original.year;
    let julian_day = original.julian_day;
    let iso_utc = original.iso_formatted_utc_datetime.as_str();
    if year < 1 {
        // Whole-second LMT offset, quantized with round-half-even like the
        // pin's `round()` (bankers) and the BCE birth-data path
        // (`time.rs`), so the recomputed local ISO offset and the
        // UT-derived instant describe the identical time.
        let lmt_offset_hours = quantize_lmt_offset_hours(new_lng);
        let jd_local = julian_day + lmt_offset_hours / 24.0;
        let (loc_year, loc_month, loc_day, loc_dec_hour) = match calendar {
            Some(calendar) => {
                let (year, month, day, hour) = calendar.reverse_julian(jd_local)?;
                (year, month, day, hour)
            }
            None => julian_to_civil_julian(jd_local),
        };
        let (field_year, field_month, field_day, field_hour, field_minute, field_seconds) =
            split_decimal_hour_with_carry(loc_year, loc_month, loc_day, loc_dec_hour);
        relocated.year = i64::from(field_year);
        relocated.month = i64::from(field_month);
        relocated.day = i64::from(field_day);
        relocated.hour = i64::from(field_hour);
        relocated.minute = i64::from(field_minute);
        relocated.iso_formatted_local_datetime = crate::foundation::angles::format_ancient_iso(
            field_year,
            field_month,
            field_day,
            f64::from(field_hour)
                + f64::from(field_minute) / 60.0
                + f64::from(field_seconds) / 3600.0,
            lmt_offset_hours,
        );
    } else {
        let tz_str = new_tz_str.expect("CE path is entered only with a new timezone");
        let local = relocation_datetime(iso_utc, tz_str, || {
            paths.cloned().unwrap_or_else(
                crate::foundation::host_timezone::HostTimezonePaths::from_environment,
            )
        })?;
        relocated.iso_formatted_local_datetime = relocation_iso(&local);
        relocated.year = i64::from(local.date_naive().year());
        relocated.month = i64::from(local.date_naive().month());
        relocated.day = i64::from(local.date_naive().day());
        relocated.hour = i64::from(local.time().hour());
        relocated.minute = i64::from(local.time().minute());
    }
    Ok(())
}

/// Convert one relocation instant using checked ISO primitives and host TZif.
///
/// The existing Python312 display grammar retains naive UTC and microsecond
/// offset precision; it is not a second parser. Parsing precedes path/key lookup,
/// which precedes UTC offset arithmetic. Both UTC and local years must fit
/// 1..=9999 even when a target offset could move an out-of-range UTC date back
/// into range. The selected reader supplies its plain civil offset, including
/// native LMT, without substituting observer longitude or assigning fields.
///
/// Missing/invalid keys retain the typed UnknownTimezone role; selected data
/// failures retain native diagnostics without a second path/database attempt.
/// Range errors retain the application class, input/key representations and
/// canonical date-bound detail. Exact ISO parser diagnostics and Python exception
/// cause objects remain outside this typed boundary. The private path service
/// permits owned controls without process environment mutation and is called once
/// after successful parsing.
fn relocation_datetime(
    iso_utc: &str,
    tz_str: &str,
    paths: impl FnOnce() -> crate::foundation::host_timezone::HostTimezonePaths,
) -> Result<chrono::DateTime<chrono::FixedOffset>> {
    let parsed = crate::foundation::time::parse_iso_display_moment(
        iso_utc,
        crate::foundation::time::IsoDisplayProfile::Python312,
    )?;
    let zone = paths().resolve(tz_str).map_err(|cause| match cause {
        crate::foundation::host_timezone::HostTimezoneError::NotFound(_)
        | crate::foundation::host_timezone::HostTimezoneError::InvalidKey(_) => {
            KerykeionError::UnknownTimezone(tz_str.to_owned())
        }
        cause => crate::foundation::time::iso_local::HostPreparationError::Data {
            key: tz_str.to_owned(),
            cause,
        }
        .into_kerykeion_error(),
    })?;
    let utc = parsed
        .civil
        .checked_sub_signed(chrono::Duration::microseconds(
            parsed.offset_microseconds.unwrap_or(0),
        ))
        .ok_or_else(|| relocation_range_error(iso_utc, tz_str))?
        .and_utc();
    if !(1..=9999).contains(&utc.year()) {
        return Err(relocation_range_error(iso_utc, tz_str));
    }
    let local = zone.civil_at(utc).map_err(|cause| {
        crate::foundation::time::iso_local::HostPreparationError::Data {
            key: tz_str.to_owned(),
            cause,
        }
        .into_kerykeion_error()
    })?;
    if !(1..=9999).contains(&local.datetime.year()) {
        return Err(relocation_range_error(iso_utc, tz_str));
    }
    Ok(local.datetime)
}

/// Project a checked native local-range refusal through the relocation message.
/// Original input/key representations are preserved; no Python exception or
/// frame is synthesized. The canonical detail identifies the checked date bound.
fn relocation_range_error(iso_utc: &str, tz_str: &str) -> KerykeionError {
    KerykeionError::ApplicationError(format!(
        "Relocating {} to timezone {} pushes the local wall time outside the representable date range: date value out of range.",
        crate::foundation::utilities::python_repr_str(iso_utc),
        crate::foundation::utilities::python_repr_str(tz_str),
    ))
}

/// Render checked local civil fields with Python's microsecond auto precision.
/// Nonzero fractions use six digits; exact signed TZif offsets retain seconds
/// when needed. No rounding, timezone lookup or datetime normalization occurs.
fn relocation_iso(local: &chrono::DateTime<chrono::FixedOffset>) -> String {
    use std::fmt::Write;
    let mut result = local.format("%Y-%m-%dT%H:%M:%S").to_string();
    let microseconds = local.nanosecond() / 1000;
    if microseconds != 0 {
        write!(&mut result, ".{microseconds:06}").expect("writing to a String cannot fail");
    }
    let offset = if local
        .offset()
        .local_minus_utc()
        .unsigned_abs()
        .is_multiple_of(60)
    {
        "%:z"
    } else {
        "%::z"
    };
    write!(&mut result, "{}", local.format(offset)).expect("writing to a String cannot fail");
    result
}

/// Split a decimal hour to integer h/m/s, carrying midnight rollover into
/// the next proleptic-Julian day — the shared helper behind both the BCE
/// birth-data path and relocation, so stored fields and ISO strings can
/// never drift apart at a second boundary.
fn split_decimal_hour_with_carry(
    year: i32,
    month: u8,
    day: u8,
    decimal_hour: f64,
) -> (i32, u8, u8, u8, u8, u8) {
    // Round-half-even like the pin's `round()` (bankers): an exact
    // half-second tie goes to the even second, matching the BCE
    // birth-data path (`format_ancient_iso`).
    let mut total_seconds = (decimal_hour * 3600.0).round_ties_even() as i64;
    let (mut y, mut m, mut d) = (year, month, day);
    if total_seconds >= 86_400 {
        total_seconds -= 86_400;
        (y, m, d) = next_proleptic_julian_day(y, m, d);
    }
    if total_seconds < 0 {
        total_seconds += 86_400;
        (y, m, d) = previous_proleptic_julian_day(y, m, d);
    }
    (
        y,
        m,
        d,
        (total_seconds / 3600) as u8,
        ((total_seconds % 3600) / 60) as u8,
        (total_seconds % 60) as u8,
    )
}

/// Calendar date one day after `(year, month, day)`.
///
/// Proleptic Julian-calendar rules (leap when `year % 4 == 0` in
/// astronomical numbering, where year 0 = 1 BCE), matching the Julian
/// calendar the BCE path decomposes in. Crossing year 0 → 1 is the
/// correct 1 BCE → 1 CE astronomical transition.
fn next_proleptic_julian_day(year: i32, month: u8, day: u8) -> (i32, u8, u8) {
    use crate::foundation::angles::days_in_proleptic_julian_month;
    let mut d = day + 1;
    let mut m = month;
    let mut y = year;
    if d > days_in_proleptic_julian_month(y, m) {
        d = 1;
        m += 1;
        if m > 12 {
            m = 1;
            y += 1;
        }
    }
    (y, m, d)
}

/// Calendar date one day before `(year, month, day)`.
///
/// Same proleptic Julian rules as [`next_proleptic_julian_day`]: only the
/// midnight-carry path underflows here (a decimal hour within half a
/// second of 00:00), so this is the mirror the split helper needs to
/// keep fields and ISO string from drifting apart at a day boundary.
fn previous_proleptic_julian_day(year: i32, month: u8, day: u8) -> (i32, u8, u8) {
    use crate::foundation::angles::days_in_proleptic_julian_month;
    if day > 1 {
        return (year, month, day - 1);
    }
    let (y, m) = if month > 1 {
        (year, month - 1)
    } else {
        (year - 1, 12)
    };
    (y, m, days_in_proleptic_julian_month(y, m))
}

/// Recompute the Ascendant-derived Arabic Parts for a relocated chart.
///
/// `asc_deg` is the relocated Ascendant; planet positions are unchanged.
/// Only Parts the subject already carries are recomputed, and a Part with
/// a missing prerequisite is skipped. Day/night variants reselect on the
/// recomputed sect.
fn recompute_arabic_parts(
    relocated: &mut Subject,
    asc_deg: f64,
    is_diurnal: bool,
    cusps: &[f64; 12],
    formulas: Option<&dyn ArabicPartFormulas>,
) -> Result<Vec<RelocatedPointProjection>> {
    let mut rebuilt_points = Vec::new();
    let parts = formulas.map_or(&[][..], ArabicPartFormulas::parts);
    let defaults = ARABIC_PARTS_ORDERED
        .iter()
        .map(|(part, (first, second, third, _))| (*part, vec![*first, *second, *third]));
    let configured = parts.iter().map(|part| (part.name, part.required.clone()));
    let definitions: Vec<_> = match formulas {
        Some(_) => configured.collect(),
        None => defaults.collect(),
    };
    let configs = arabic_parts();
    for (index, (part, required)) in definitions.into_iter().enumerate() {
        if relocated.point(part).is_none() {
            continue;
        }
        let positions: Option<Vec<_>> = required
            .into_iter()
            .map(|point| {
                if point == AstrologicalPoint::Ascendant {
                    Some(asc_deg)
                } else {
                    relocated.point(point).map(|slot| slot.abs_pos)
                }
            })
            .collect();
        let Some(positions) = positions else {
            continue;
        };
        let raw = if let Some(formulas) = formulas {
            formulas.formula(index, is_diurnal, &positions)?
        } else {
            let [a, b, c] = positions[..] else {
                unreachable!("built-in Lots have three prerequisites");
            };
            match configs[&part].3 {
                ArabicPartFormula::DayNight if !is_diurnal => arabic_part_night_formula(a, b, c),
                ArabicPartFormula::DayNight | ArabicPartFormula::Single => {
                    arabic_part_day_formula(a, b, c)
                }
            }
        };
        let mut degree = raw.rem_euclid(360.0);
        if degree >= 360.0 {
            degree = 0.0;
        }
        let mut rebuilt =
            match point_from_degree(degree, part.as_str(), PointType::AstrologicalPoint) {
                Ok(p) => p,
                Err(_) => continue,
            };
        rebuilt.house = planet_house(degree, cusps).ok();
        rebuilt.retrograde = Some(false);
        if let Some(prior) = relocated.point(part) {
            rebuilt.source = prior.source.clone();
            rebuilt.precision_class = prior.precision_class.clone();
            rebuilt.ephemeris_coverage_start_jd = prior.ephemeris_coverage_start_jd;
            rebuilt.ephemeris_coverage_end_jd = prior.ephemeris_coverage_end_jd;
            rebuilt.source_reviewed = prior.source_reviewed;
        }
        if let Some(slot) = relocated.point_mut(part) {
            *slot = rebuilt;
            rebuilt_points.push(RelocatedPointProjection {
                field: part.key(),
                retains_provenance: true,
            });
        }
    }
    Ok(rebuilt_points)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::time::julian_to_civil_gregorian;

    /// Own selected TZif files under controlled keys outside the checkout.
    struct RelocationTimezone {
        directory: std::path::PathBuf,
        file: std::path::PathBuf,
    }

    impl RelocationTimezone {
        /// Copy a real host file; unavailable fixture inputs are setup failures.
        fn new(source: &str, key: &str) -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let directory = std::env::temp_dir().join(format!(
                "kerykeion-relocation-zone-{}-{stamp}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let file = directory.join(key);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::copy(
                std::path::Path::new("/usr/share/zoneinfo").join(source),
                &file,
            )
            .unwrap();
            Self { directory, file }
        }

        /// Select only the owned input, without an ambient or embedded fallback.
        fn paths(&self) -> crate::foundation::host_timezone::HostTimezonePaths {
            crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
                self.directory.as_os_str(),
            ))
        }
    }

    impl Drop for RelocationTimezone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }

    /// Naive inputs are UTC; parsing precedes path lookup and concrete selected
    /// data failures cannot turn into key absence or a later-directory fallback.
    #[test]
    fn relocation_host_paths_preserve_parse_and_selected_data_error_order() {
        let calls = std::cell::Cell::new(0);
        let error = relocation_datetime("not-an-ISO", "Missing/Zone", || {
            calls.set(calls.get() + 1);
            crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
                std::ffi::OsStr::new(""),
            ))
        })
        .unwrap_err();
        assert!(matches!(error, KerykeionError::InvalidDateTime(_)));
        assert_eq!(calls.get(), 0);
        let empty = crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
            std::ffi::OsStr::new(""),
        ));
        assert!(matches!(
            relocation_datetime("2024-01-01T12:34:56", "Etc/UTC", || empty),
            Err(KerykeionError::UnknownTimezone(_))
        ));
        let corrupt = RelocationTimezone::new("Etc/UTC", "Etc/UTC");
        let fallback = RelocationTimezone::new("Etc/UTC", "Etc/UTC");
        std::fs::write(&corrupt.file, b"invalid selected TZif").unwrap();
        let mut paths = corrupt.paths();
        paths.directories.push(fallback.directory.clone());
        let expected = paths.resolve("Etc/UTC").unwrap_err().to_string();
        assert_eq!(
            relocation_datetime("2024-01-01T12:34:56Z", "Etc/UTC", || paths).unwrap_err(),
            KerykeionError::InvalidConfiguration(expected)
        );
    }

    /// The selected host file supplies plain CE offsets, including its original
    /// LMT record; relocation does not substitute the observer's longitude.
    #[test]
    fn relocation_host_projection_retains_subseconds_and_plain_lmt() {
        let zone = RelocationTimezone::new("Etc/GMT-2", "Etc/UTC");
        let calls = std::cell::Cell::new(0);
        for raw in ["2024-01-01T12:34:56.123456Z", "2024-01-01T12:34:56.123456"] {
            let local = relocation_datetime(raw, "Etc/UTC", || {
                calls.set(calls.get() + 1);
                zone.paths()
            })
            .unwrap();
            assert_eq!(local.offset().local_minus_utc(), 7200);
            assert_eq!((local.hour(), local.minute(), local.second()), (14, 34, 56));
            assert_eq!(local.nanosecond(), 123_456_000);
        }
        assert_eq!(calls.get(), 2);
        let historic = RelocationTimezone::new("America/New_York", "Relocation/Historic");
        let local = relocation_datetime("1850-01-01T04:30:00Z", "Relocation/Historic", || {
            historic.paths()
        })
        .unwrap();
        assert_eq!(local.offset().local_minus_utc(), -17_762);
        assert_eq!((local.year(), local.month(), local.day()), (1849, 12, 31));
        assert_eq!((local.hour(), local.minute(), local.second()), (23, 33, 58));
    }

    /// Both the intermediate UTC projection and final local date must fit the
    /// CE range; timezone key/data selection still precedes conversion overflow.
    #[test]
    fn relocation_host_projection_checks_both_civil_range_edges() {
        for (source, raw) in [
            ("Etc/GMT-2", "9999-12-31T23:30:00Z"),
            ("Etc/GMT+12", "0001-01-01T01:00:00Z"),
            ("Etc/GMT-2", "0001-01-01T00:30:00+01:00"),
            ("Etc/GMT+2", "9999-12-31T23:30:00-01:00"),
        ] {
            let zone = RelocationTimezone::new(source, "Etc/UTC");
            let calls = std::cell::Cell::new(0);
            let error = relocation_datetime(raw, "Etc/UTC", || {
                calls.set(calls.get() + 1);
                zone.paths()
            })
            .unwrap_err();
            assert!(matches!(error, KerykeionError::ApplicationError(_)));
            assert_eq!(
                error.to_string(),
                format!(
                    "Relocating '{raw}' to timezone 'Etc/UTC' pushes the local wall time outside the representable date range: date value out of range."
                )
            );
            assert_eq!(calls.get(), 1);
        }

        let raw = "0001-01-01T00:30:00+01:00";
        let missing = RelocationTimezone::new("Etc/UTC", "Etc/UTC");
        let error = relocation_datetime(raw, "Missing/Zone", || missing.paths()).unwrap_err();
        assert!(matches!(
            error,
            KerykeionError::UnknownTimezone(key) if key == "Missing/Zone"
        ));
        let corrupt = RelocationTimezone::new("Etc/UTC", "Etc/UTC");
        let fallback = RelocationTimezone::new("Etc/UTC", "Etc/UTC");
        std::fs::write(&corrupt.file, b"invalid selected TZif").unwrap();
        let mut paths = corrupt.paths();
        paths.directories.push(fallback.directory.clone());
        let expected = paths.resolve("Etc/UTC").unwrap_err().to_string();
        let error = relocation_datetime(raw, "Etc/UTC", || paths).unwrap_err();
        assert_eq!(error, KerykeionError::InvalidConfiguration(expected));
    }

    #[test]
    fn point_placement_preserves_source_float_modulo_at_negative_subnormal() {
        let frame = CompositeFrame {
            first_origin: 0.0,
            second_origin: 0.0,
            origin_midpoint: -f64::from_bits(1),
        };
        // Source floor remainder can round to the divisor; this operation
        // does not apply normalize_degree's separate upper-end folding rule.
        assert_eq!(place_on_composite_frame(0.0, 0.0, &frame), 360.0);
    }

    #[test]
    fn davison_checked_calendar_rejects_nonfinite_and_capacity_inputs() {
        for jd in [f64::NAN, f64::INFINITY, -f64::INFINITY, 1e100] {
            assert!(davison_midpoint_components(jd, 0.0).is_err());
        }
    }

    #[test]
    fn circular_mean_handles_the_seam() {
        assert!((circular_mean(350.0, 10.0) - 0.0).abs() < 1e-9);
        assert!((circular_mean(10.0, 350.0) - 0.0).abs() < 1e-9);
        assert!((circular_mean(90.0, 180.0) - 135.0).abs() < 1e-9);
    }

    #[test]
    fn circular_mean_antipodal_is_deterministic() {
        // The plain average of the normalized positions, either order.
        assert!((circular_mean(10.0, 190.0) - 100.0).abs() < 1e-9);
        assert!((circular_mean(190.0, 10.0) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn frame_preserves_cusp_numbering_on_ordinary_pair() {
        let first = [
            0.0, 30.0, 60.0, 90.0, 120.0, 150.0, 180.0, 210.0, 240.0, 270.0, 300.0, 330.0,
        ];
        let second = [
            10.0, 40.0, 70.0, 100.0, 130.0, 160.0, 190.0, 220.0, 250.0, 280.0, 310.0, 340.0,
        ];
        let (_, cusps, coherent) = composite_frame(
            &first,
            &second,
            (0.0, 270.0),
            (10.0, 280.0),
            CompositeHouseAnchor::Auto,
        );
        assert!(coherent);
        for (i, cusp) in cusps.iter().enumerate() {
            let want = circular_mean(first[i], second[i]);
            assert!(
                (cusp - want).abs() < 1e-9,
                "cusp {i}: got {cusp}, want {want}"
            );
        }
        assert!(cusps_are_a_house_division(&cusps));
    }

    #[test]
    fn opposed_angles_flip_the_ring_half_a_turn() {
        // Ascendants opposed: the repair holds one angle and moves the rest
        // to their far midpoints, keeping twelve houses covering 360°.
        let first = [
            0.0, 30.0, 60.0, 90.0, 120.0, 150.0, 180.0, 210.0, 240.0, 270.0, 300.0, 330.0,
        ];
        let second = [
            180.0, 210.0, 240.0, 270.0, 300.0, 330.0, 0.0, 30.0, 60.0, 90.0, 120.0, 150.0,
        ];
        let (_, cusps, coherent) = composite_frame(
            &first,
            &second,
            (0.0, 270.0),
            (180.0, 90.0),
            CompositeHouseAnchor::Auto,
        );
        assert!(coherent);
        assert!(cusps_are_a_house_division(&cusps));
    }

    #[test]
    fn gregorian_inverse_roundtrips_known_date() {
        // 2000-01-01 12:00 UTC = JD 2451545.0.
        let (y, m, d, h) = julian_to_civil_gregorian(2451545.0);
        assert_eq!((y, m, d), (2000, 1, 1));
        assert!((h - 12.0).abs() < 1e-9);
    }

    #[test]
    fn davison_components_match_ce_midpoint() {
        // JD 2451545.0 is 2000-01-01 12:00 UTC; longitude 0 → no LMT shift.
        let (y, mo, d, h, mi, s) = davison_midpoint_components(2451545.0, 0.0).unwrap();
        assert_eq!((y, mo, d, h, mi, s), (2000, 1, 1, 12, 0, 0));
    }

    #[test]
    fn davison_longitude_spelling_folds_plus_180() {
        // The source composition lands in [-180, 180) by construction; the
        // +180 spelling is defensive-only (same meridian, source spelling).
        assert_eq!(normalize_longitude_range(180.0), -180.0);
        assert_eq!(normalize_longitude_range(10.0), 10.0);
        assert_eq!(normalize_longitude_range(-180.0), -180.0);
    }

    #[test]
    fn anchor_parsing_rejects_unknown() {
        assert!(CompositeHouseAnchor::parse("Ascendant").is_err());
        assert_eq!(
            CompositeHouseAnchor::parse("ascendant").unwrap(),
            CompositeHouseAnchor::Ascendant
        );
    }

    #[test]
    fn bce_lmt_quantization_is_round_half_even() {
        // The pin's `round(new_lng / 15.0 * 3600)` is bankers: an exact
        // half-second tie goes to the even second. Both ties below are
        // float-exact (`lng / 15.0 * 3600.0` reproduces `k + 0.5`), so the
        // pre-fix `.round()` (half away from zero) gave 1 s / 121 s.
        assert_eq!(quantize_lmt_offset_hours(0.5 / 240.0), 0.0);
        assert_eq!(quantize_lmt_offset_hours(120.5 / 240.0), 120.0 / 3600.0);
        // Non-tie longitudes are unaffected: Rome (12.4964°E) quantizes to
        // the same whole second either way.
        assert_eq!(
            quantize_lmt_offset_hours(12.4964),
            (12.4964_f64 / 15.0 * 3600.0).round() / 3600.0
        );
    }

    #[test]
    fn bce_second_split_is_round_half_even() {
        // Mirrors the pin's `_split_decimal_hour_with_carry`
        // (`round(decimal_hour * 3600)`): exact half-second ties go to the
        // even second. Both products are float-exact, so the pre-fix
        // `.round()` gave 1 s / 3 s here.
        assert_eq!(
            split_decimal_hour_with_carry(0, 1, 1, 0.5 / 3600.0),
            (0, 1, 1, 0, 0, 0)
        );
        assert_eq!(
            split_decimal_hour_with_carry(0, 1, 1, 2.5 / 3600.0),
            (0, 1, 1, 0, 0, 2)
        );
    }

    #[test]
    fn gap_fallback_reads_last_passed_cusp() {
        // A degenerate ring (all cusps on one longitude) is not a division;
        // every longitude reads as the house of its (only) cusp.
        let cusps = [100.0; 12];
        assert_eq!(
            house_of_with_gap_fallback(200.0, &cusps),
            HouseName::FirstHouse
        );
    }
}
