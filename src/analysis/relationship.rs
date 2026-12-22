//! Relationship (synastry affinity) scoring with the Ciro Discepolo method.
//!
//! V2 is the unversioned default; [`RelationshipScoreFactoryV1`] retains the
//! original configurable rules described below. [`v2`] documents the fixed profile.
//!
//! V1 pinned source: `kerykeion/relationship_score/factory.py`
//! (`RelationshipScoreFactory`) and `kerykeion/schemas/models.py`
//! (`RelationshipScoreAspectModel`, `ScoreBreakdownItemModel`,
//! `RelationshipScoreModel`, `RelationshipScoreDescription`).
//!
//! The score weighs synastry aspects between two natal charts with a fixed
//! orb set ([`crate::configuration::settings::DISCEPOLO_SCORE_ACTIVE_ASPECTS`]) — it must
//! not drift when chart-display default orbs change. Both subjects are
//! treated as fixed (`first_subject_is_fixed = second_subject_is_fixed =
//! true`), so every contributing aspect reports `Static` movement; no
//! per-point orb widening applies (the aspects entry point used here applies
//! none by default, unlike natal chart-data output).
//!
//! The method is an astrological application rule, not a scientific claim
//! about compatibility. Scores are integers; the description bands are
//! half-open (`score < threshold` wins, checked in ascending order).
//!
//! JSON field names match the Python models exactly (`snake_case`), and the
//! `details` strings keep the source formatting (`orbit: 1.50°`, two
//! decimals).
//!
//! Reference (cited by the pinned module docstring): the Ciro Discepolo
//! method, `http://www.cirodiscepolo.it/Articoli/Discepoloele.htm`.

use serde::{Deserialize, Serialize};

use crate::analysis::aspects::Aspect;
use crate::foundation::error::Result;
use crate::foundation::models::{Subject, SubjectRef};

// ---------------------------------------------------------------------------
// Scoring constants (source module level)
// ---------------------------------------------------------------------------

mod scoring;
mod stored;
pub use scoring::{RelationshipScoreEvent, RelationshipScoreSettings};
pub use stored::{RelationshipScoreView, StoredRelationshipScoreDocument};

/// Fixed, versioned Discepolo V2 inputs, policy and pure scoring.
pub mod v2;
pub use v2::{
    RelationshipScoreFactoryV2, RelationshipScoreFactoryV2 as RelationshipScoreFactory,
    ScoreVersion, score_subjects,
};

/// Points for a shared Sun-sign quality ("destiny sign").
pub const DESTINY_SIGN_POINTS: i32 = 5;
/// Orb at or below which a major Sun aspect counts as high precision.
pub const HIGH_PRECISION_ORBIT_THRESHOLD: f64 = 2.0;
/// Points for a Sun-Sun major / Sun-Moon conjunction aspect at high precision.
pub const MAJOR_ASPECT_POINTS_HIGH_PRECISION: i32 = 11;
/// Points for a Sun-Sun major / Sun-Moon conjunction aspect at standard orb.
pub const MAJOR_ASPECT_POINTS_STANDARD: i32 = 8;
/// Points for any other scoring aspect.
pub const MINOR_ASPECT_POINTS: i32 = 4;
/// Points for a Sun-Ascendant aspect.
pub const SUN_ASCENDANT_ASPECT_POINTS: i32 = 4;
/// Points for a Moon-Ascendant aspect.
pub const MOON_ASCENDANT_ASPECT_POINTS: i32 = 4;
/// Points for a Venus-Mars aspect.
pub const VENUS_MARS_ASPECT_POINTS: i32 = 4;

/// Aspect names honoured when `use_only_major_aspects` is set.
pub const MAJOR_ASPECTS: [&str; 5] = ["conjunction", "opposition", "square", "trine", "sextile"];

// ---------------------------------------------------------------------------
// Models
// ---------------------------------------------------------------------------

/// Categorical description of a relationship score.
///
/// Serialized with the exact source spellings (`"Very Important"`,
/// `"Rare Exceptional"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RelationshipScoreDescription {
    /// Score below 5.
    Minimal,
    /// Score from 5 below 10.
    Medium,
    /// Score from 10 below 15.
    Important,
    /// Score from 15 below 20.
    #[serde(rename = "Very Important")]
    VeryImportant,
    /// Score from 20 below 30.
    Exceptional,
    /// Score 30 and above.
    #[serde(rename = "Rare Exceptional")]
    RareExceptional,
}

impl RelationshipScoreDescription {
    /// Source literal for this band.
    pub fn as_str(self) -> &'static str {
        match self {
            RelationshipScoreDescription::Minimal => "Minimal",
            RelationshipScoreDescription::Medium => "Medium",
            RelationshipScoreDescription::Important => "Important",
            RelationshipScoreDescription::VeryImportant => "Very Important",
            RelationshipScoreDescription::Exceptional => "Exceptional",
            RelationshipScoreDescription::RareExceptional => "Rare Exceptional",
        }
    }

    /// Map a numerical score to its band (half-open thresholds, ascending).
    pub fn from_score(score: i32) -> Self {
        scoring::description(score)
    }
}

impl std::fmt::Display for RelationshipScoreDescription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One synastry aspect contributing to the score.
///
/// Mirrors `RelationshipScoreAspectModel`: endpoint names, aspect name and
/// orb only. Stored orb scalars use the shared non-strict finite numeric reader;
/// reading the model does not identify an aspect or calculate its deviation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelationshipScoreAspect {
    /// Name of the first point (e.g. `"Sun"`).
    pub p1_name: String,
    /// Name of the second point (e.g. `"Moon"`).
    pub p2_name: String,
    /// Aspect name (e.g. `"conjunction"`).
    pub aspect: String,
    /// Deviation from exactness in degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub orbit: f64,
}

/// One scored rule with its points and human-readable explanation.
///
/// Mirrors `ScoreBreakdownItemModel`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoreBreakdownItem {
    /// Rule identifier (e.g. `"destiny_sign"`, `"sun_sun_major"`).
    pub rule: String,
    /// Human-readable description of the rule.
    pub description: String,
    /// Recorded points for this rule, retained as signed i64 metadata. Stored
    /// scalar admission does not rerun a rule or constrain its contribution.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub points: i64,
    /// Optional details (e.g. `"Sun-Moon conjunction (orbit: 1.50°)"`
    /// context or `"Leo - Aqu"` signs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
}

/// Compatibility score with breakdown and contributing aspects.
///
/// Mirrors `RelationshipScoreModel`. `subjects` carries both input subjects
/// in order. Stored score and destiny scalars use the shared checked field
/// reader. Their description remains the supplied literal, without recomputing
/// a score band; the calculation uses checked signed i64 accumulation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelationshipScore {
    /// Recorded signed score, without a stored-result range clamp.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub score_value: i64,
    /// Categorical description of the score.
    pub score_description: RelationshipScoreDescription,
    /// Whether both Suns share their sign quality.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_destiny_sign: bool,
    /// Aspects that contributed points, in evaluation order.
    pub aspects: Vec<RelationshipScoreAspect>,
    /// Per-rule point breakdown, in evaluation order.
    #[serde(default)]
    pub score_breakdown: Vec<ScoreBreakdownItem>,
    /// Recorded subjects, in supplied order. Model admission does not impose
    /// the separate factory's two-subject cardinality on stored metadata.
    pub subjects: Vec<Subject>,
    /// V2 contacts and reproducibility policy; absent for legacy V1.
    #[serde(flatten, deserialize_with = "v2::deserialize_details")]
    pub v2: Option<v2::ScoreV2Details>,
}

/// Current stored Sun components consumed by destiny-sign scoring.
/// This is calculation input, without a partial point or subject model.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct RelationshipSunInput {
    /// Original sign quality, compared without deriving it from longitude.
    pub quality: crate::foundation::enums::Quality,
    /// Original sign, used in the destiny-sign breakdown label.
    pub sign: crate::foundation::enums::Sign,
}
impl From<&crate::foundation::models::ChartPoint> for RelationshipSunInput {
    fn from(point: &crate::foundation::models::ChartPoint) -> Self {
        Self {
            quality: point.quality,
            sign: point.sign,
        }
    }
}

/// Computed score fields before attaching the consumer's original subjects.
/// Native callers can retain public model references without converting or
/// cloning subject trees that are not used by the scoring calculation.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RelationshipScoreFields {
    /// Checked signed score after all contributions.
    pub score_value: i64,
    /// Selected public description band.
    pub score_description: RelationshipScoreDescription,
    /// Whether both current stored Sun qualities match.
    pub is_destiny_sign: bool,
    /// Contributing aspects in their original evaluation order.
    pub aspects: Vec<RelationshipScoreAspect>,
    /// Contributing rules in their original evaluation order.
    pub score_breakdown: Vec<ScoreBreakdownItem>,
}
impl RelationshipScoreFields {
    fn with_subjects(self, subjects: Vec<Subject>) -> RelationshipScore {
        RelationshipScore {
            v2: None,
            score_value: self.score_value,
            score_description: self.score_description,
            is_destiny_sign: self.is_destiny_sign,
            aspects: self.aspects,
            score_breakdown: self.score_breakdown,
            subjects,
        }
    }
}

#[derive(Debug, Serialize)]
struct ScoreBody {
    score_value: i64,
    is_destiny_sign: bool,
    aspects: Vec<RelationshipScoreAspect>,
    score_breakdown: Vec<ScoreBreakdownItem>,
}

/// V1 relationship score and the label selected by the configured scoring bands.
#[derive(Debug, Serialize)]
pub struct RelationshipScoreModelFields<'a> {
    #[serde(flatten)]
    body: ScoreBody,
    /// Selected band text before the binding's model validates its literals.
    pub score_description: &'a str,
}

/// Binding-owned validation of the actual selected V1 description and fields.
pub type RelationshipScoreModelValidator<'a> =
    dyn Fn(&RelationshipScoreModelFields<'_>) -> Result<()> + 'a;

impl RelationshipScoreModelFields<'_> {
    /// Accumulated points after all signed contributions.
    pub fn score_value(&self) -> i64 {
        self.body.score_value
    }

    /// Whether the two current Sun qualities match.
    pub fn is_destiny_sign(&self) -> bool {
        self.body.is_destiny_sign
    }

    /// Contributing aspects in original scoring order.
    pub fn aspects(&self) -> &[RelationshipScoreAspect] {
        &self.body.aspects
    }
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Constructor-time scoring inputs, detached from the factory's subject borrows.
/// Synastry aspects and the major-aspect flag move without recalculation. Getters
/// receive the original subjects so current Sun/model fields remain observable;
/// this type is useful when a consumer retains those subjects in owned handles.
#[derive(Debug)]
pub struct PreparedRelationshipScore {
    use_only_major_aspects: bool,
    synastry_aspects: Vec<Aspect>,
}
impl PreparedRelationshipScore {
    /// Score retained constructor-time aspects using only current Sun components.
    /// Returns the same score fields and ordered logging events as complete
    /// subjects, leaving subject attachment to the consumer. Missing Sun, score
    /// capacity and description-band failures use the same checked kernel.
    pub fn score_from_suns(
        &self,
        first_sun: Option<RelationshipSunInput>,
        second_sun: Option<RelationshipSunInput>,
        use_only_major_aspects: bool,
        settings: &RelationshipScoreSettings,
    ) -> Result<(RelationshipScoreFields, Vec<RelationshipScoreEvent>)> {
        let (score, events) = scoring::score_from_suns(
            first_sun,
            second_sun,
            use_only_major_aspects,
            &self.synastry_aspects,
            settings,
        )?;
        Ok((score.describe(settings, None)?, events))
    }

    /// Score the same prepared inputs and retain the selected band text for
    /// validation by the caller.
    ///
    /// Returns score fields and diagnostic records in scoring order.
    ///
    /// # Errors
    /// Missing Sun inputs or a score outside the integer range cause failure
    /// before the description is selected.
    pub fn score_from_suns_for_model<'a>(
        &self,
        first_sun: Option<RelationshipSunInput>,
        second_sun: Option<RelationshipSunInput>,
        use_only_major_aspects: bool,
        settings: &'a RelationshipScoreSettings,
    ) -> Result<(
        RelationshipScoreModelFields<'a>,
        Vec<RelationshipScoreEvent>,
    )> {
        let (body, events) = scoring::score_from_suns(
            first_sun,
            second_sun,
            use_only_major_aspects,
            &self.synastry_aspects,
            settings,
        )?;
        Ok((body.for_model(settings), events))
    }

    /// Score retained aspects with current public flags and captured settings.
    ///
    /// Returns typed logging arguments in rule order beside the completed score.
    /// Missing Sun, invalid description literals and score capacity failures are
    /// checked. This method does not recompute aspects or emit log records.
    pub fn score_with_settings<'a>(
        &self,
        first_subject: impl Into<SubjectRef<'a>>,
        second_subject: impl Into<SubjectRef<'a>>,
        use_only_major_aspects: bool,
        settings: &RelationshipScoreSettings,
    ) -> Result<(RelationshipScore, Vec<RelationshipScoreEvent>)> {
        scoring::score_with_settings(
            first_subject,
            second_subject,
            use_only_major_aspects,
            &self.synastry_aspects,
            settings,
            None,
        )
    }

    /// Score the retained constructor-time aspects against the original subjects.
    /// Uses the same checked reset/rule/model owner as the borrowed factory getter,
    /// without recomputing synastry. Supply the subjects used by the constructor;
    /// their current model fields are read at scoring time, as in the source.
    /// Missing Sun or an i64 score-capacity failure returns a checked error.
    pub fn score<'a>(
        &self,
        first_subject: impl Into<SubjectRef<'a>>,
        second_subject: impl Into<SubjectRef<'a>>,
    ) -> Result<RelationshipScore> {
        scoring::score_fields(
            first_subject,
            second_subject,
            self.use_only_major_aspects,
            &self.synastry_aspects,
        )
    }
}

/// Calculates relationship scores between two subjects.
///
/// Port of `RelationshipScoreFactoryV1`. The synastry aspects are computed
/// eagerly in [`RelationshipScoreFactoryV1::new`] (both subjects fixed, the
/// Discepolo orb set, the caller's `axis_orb_limit`); scoring itself is
/// stateless so [`RelationshipScoreFactoryV1::get_relationship_score`] is
/// re-entrant like the source method, which resets its accumulators on every
/// call.
///
/// # Errors
///
/// - [`crate::foundation::error::KerykeionError::InvalidConfiguration`] from [`new`](Self::new) when
///   the two subjects do not share their reference frame (zodiac,
///   perspective, sidereal mode) — mixed frames would score meaningless
///   cross-frame longitudes.
/// - [`crate::foundation::error::KerykeionError::InvalidConfiguration`] from [`new`](Self::new) when
///   `axis_orb_limit` is provided but is not a finite, positive number
///   (checked by the shared axis filter with the source message).
/// - [`crate::foundation::error::KerykeionError::InvalidConfiguration`] from
///   [`get_relationship_score`](Self::get_relationship_score) when either
///   subject has no Sun (e.g. a non-geocentric perspective excludes the
///   center body); the score is a geocentric technique defined on the Suns.
///
/// # Examples
///
/// Marked `no_run`: it needs two backend-computed subjects, so the same
/// factory call is exercised end to end by the relationship-score
/// conformance tests instead.
///
/// ```rust,no_run
/// use kerykeion_core::foundation::models::Subject;
/// use kerykeion_core::analysis::relationship::RelationshipScoreFactoryV1;
/// # fn subjects() -> (Subject, Subject) { todo!() }
/// let (first, second) = subjects();
/// let factory = RelationshipScoreFactoryV1::new(&first, &second, true, None).unwrap();
/// let score = factory.get_relationship_score().unwrap();
/// assert!(!score.aspects.is_empty() || score.score_value >= 0);
/// ```
#[derive(Debug)]
pub struct RelationshipScoreFactoryV1<'a> {
    first_subject: SubjectRef<'a>,
    second_subject: SubjectRef<'a>,
    use_only_major_aspects: bool,
    synastry_aspects: Vec<Aspect>,
}

/// Captured aspect services for preparing a V1 relationship score.
pub struct RelationshipAspectServices<'a> {
    /// Runtime definitions and point settings used during traversal.
    pub settings: &'a crate::analysis::aspects::AspectRuntimeSettings,
    /// Signed angular difference for a pair of longitudes in degrees.
    pub geometry: &'a dyn Fn(f64, f64) -> Result<f64>,
    /// Sink for aspect preparation diagnostics and original callback errors.
    pub diagnostics: &'a dyn Fn(crate::analysis::aspects::AspectDiagnostic) -> Result<()>,
}

impl<'a> RelationshipScoreFactoryV1<'a> {
    /// Build the factory and compute the underlying synastry aspects.
    ///
    /// `use_only_major_aspects` filters scoring to conjunction, opposition,
    /// square, trine and sextile (default `true`); `axis_orb_limit` is the
    /// optional tighter orb for aspects touching a chart axis (`None`
    /// disables the filter; any other value must be finite and positive).
    pub fn new(
        first_subject: impl Into<SubjectRef<'a>>,
        second_subject: impl Into<SubjectRef<'a>>,
        use_only_major_aspects: bool,
        axis_orb_limit: Option<f64>,
    ) -> Result<Self> {
        let first_subject = first_subject.into();
        let second_subject = second_subject.into();
        let aspects = scoring::initialize(
            first_subject,
            second_subject,
            use_only_major_aspects,
            axis_orb_limit,
        )?;
        Ok(Self {
            first_subject,
            second_subject,
            use_only_major_aspects,
            synastry_aspects: aspects,
        })
    }

    /// Prepare synastry with an explicit captured aspect table.
    ///
    /// The table uses degree orbs and the same fixed-subject aspect kernel as
    /// [`Self::new`]. Frame and orb-validation errors propagate unchanged.
    pub fn with_active_aspects(
        first_subject: impl Into<SubjectRef<'a>>,
        second_subject: impl Into<SubjectRef<'a>>,
        use_only_major_aspects: bool,
        axis_orb_limit: Option<f64>,
        active_aspects: &[crate::analysis::aspects::ActiveAspectConfig],
    ) -> Result<Self> {
        let first_subject = first_subject.into();
        let second_subject = second_subject.into();
        let synastry_aspects = scoring::initialize_with_aspects(
            first_subject,
            second_subject,
            use_only_major_aspects,
            axis_orb_limit,
            active_aspects,
        )?;
        Ok(Self {
            first_subject,
            second_subject,
            use_only_major_aspects,
            synastry_aspects,
        })
    }

    /// Prepare the same fixed-subject synastry while projecting application logs.
    ///
    /// The sink receives typed format arguments at their normal calculation
    /// stages. Its error propagates unchanged, including before an invalid
    /// axis-limit refusal. No logging service or Python value is held by Core.
    pub fn with_active_aspects_and_diagnostics(
        first_subject: impl Into<SubjectRef<'a>>,
        second_subject: impl Into<SubjectRef<'a>>,
        use_only_major_aspects: bool,
        axis_orb_limit: Option<f64>,
        active_aspects: &[crate::analysis::aspects::ActiveAspectConfig],
        diagnostics: &dyn Fn(crate::analysis::aspects::AspectDiagnostic) -> Result<()>,
    ) -> Result<Self> {
        let first_subject = first_subject.into();
        let second_subject = second_subject.into();
        let synastry_aspects = scoring::initialize_with_diagnostics(
            first_subject,
            second_subject,
            axis_orb_limit,
            active_aspects,
            diagnostics,
        )?;
        Ok(Self {
            first_subject,
            second_subject,
            use_only_major_aspects,
            synastry_aspects,
        })
    }

    /// Prepare the same score with captured typed aspect settings and geometry.
    ///
    /// The captured Discepolo orb table stays independent of chart-display orbs;
    /// fixed-subject flags and frame checks remain those of [`Self::new`].
    /// Geometry takes degree longitudes and returns their signed
    /// angular difference. The borrowed services are used only during this call;
    /// no runtime or foreign-language object is stored by the factory.
    ///
    /// # Errors
    /// Returns the same frame, orb and model failures, or an unchanged geometry
    /// or diagnostic-sink failure at its actual preparation stage.
    pub fn with_aspect_services(
        first_subject: impl Into<SubjectRef<'a>>,
        second_subject: impl Into<SubjectRef<'a>>,
        use_only_major_aspects: bool,
        axis_orb_limit: Option<f64>,
        active_aspects: &[crate::analysis::aspects::ActiveAspectConfig],
        services: RelationshipAspectServices<'_>,
    ) -> Result<Self> {
        let first_subject = first_subject.into();
        let second_subject = second_subject.into();
        let synastry_aspects = scoring::initialize_with_services(
            first_subject,
            second_subject,
            axis_orb_limit,
            active_aspects,
            services.settings,
            services.geometry,
            services.diagnostics,
        )?;
        Ok(Self {
            first_subject,
            second_subject,
            use_only_major_aspects,
            synastry_aspects,
        })
    }

    /// Score prepared aspects using captured public constants and score bands.
    ///
    /// This uses the same typed rule owner as the ordinary getter, without
    /// recalculating aspects. Subjects stay borrowed and contribution ordering,
    /// degree thresholds, description validation and checked score limits remain
    /// unchanged. Invalid settings or missing Sun return the same rule errors.
    pub fn get_relationship_score_with_settings(
        &self,
        settings: &RelationshipScoreSettings,
    ) -> Result<RelationshipScore> {
        self.score_with_model_validation(settings, None)
    }

    pub(crate) fn score_with_model_validation(
        &self,
        settings: &RelationshipScoreSettings,
        validate: Option<&RelationshipScoreModelValidator<'_>>,
    ) -> Result<RelationshipScore> {
        scoring::score_with_settings(
            self.first_subject,
            self.second_subject,
            self.use_only_major_aspects,
            &self.synastry_aspects,
            settings,
            validate,
        )
        .map(|(score, _)| score)
    }

    /// The synastry aspects the score is built on (both subjects fixed).
    pub fn synastry_aspects(&self) -> &[Aspect] {
        &self.synastry_aspects
    }

    /// Move already-computed aspects and configuration out of the subject borrows.
    /// Performs no scoring, synastry calculation, model cloning or validation.
    /// The consumer must retain the original subjects for the later checked getter.
    pub fn into_prepared(self) -> PreparedRelationshipScore {
        PreparedRelationshipScore {
            use_only_major_aspects: self.use_only_major_aspects,
            synastry_aspects: self.synastry_aspects,
        }
    }

    /// Calculate the complete relationship score.
    ///
    /// Evaluation order mirrors the source: destiny sign first, then every
    /// synastry aspect through the seven rule evaluators (Sun-Sun major,
    /// Sun-Moon conjunction, Sun-Moon other, Sun-Sun minor, Sun-Ascendant,
    /// Moon-Ascendant, Venus-Mars). Each aspect contributes at most once:
    /// the first four rules partition Sun-Sun / Sun-Moon pairs by aspect
    /// kind, and the last three cover disjoint point pairs. Pairs with no
    /// rule (for example Moon-Moon) score nothing, exactly like the source.
    /// Missing Sun fails before scoring. Scores use checked i64 addition and
    /// return an explicit capacity error when that representation is exceeded.
    pub fn get_relationship_score(&self) -> Result<RelationshipScore> {
        scoring::score(self)
    }
}

/// Focused test accumulation over the same typed scoring rules.
#[cfg(test)]
struct ScoringState<'s> {
    use_only_major_aspects: bool,
    score_value: &'s mut i32,
    aspects: &'s mut Vec<RelationshipScoreAspect>,
    breakdown: &'s mut Vec<ScoreBreakdownItem>,
}

/// Focused rule entry using the typed scoring owner.
#[cfg(test)]
fn evaluate_sun_sun_main_aspect(state: &mut ScoringState<'_>, aspect: &Aspect) {
    scoring::evaluate(state, aspect, 3);
}

/// Focused rule entry using the typed scoring owner.
#[cfg(test)]
fn evaluate_sun_moon_conjunction(state: &mut ScoringState<'_>, aspect: &Aspect) {
    scoring::evaluate(state, aspect, 4);
}

/// Focused rule entry using the typed scoring owner.
#[cfg(test)]
fn evaluate_sun_moon_other_aspects(state: &mut ScoringState<'_>, aspect: &Aspect) {
    scoring::evaluate(state, aspect, 6);
}

/// Focused rule entry using the typed scoring owner.
#[cfg(test)]
fn evaluate_venus_mars_aspect(state: &mut ScoringState<'_>, aspect: &Aspect) {
    scoring::evaluate(state, aspect, 9);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_aspect(p1: &str, p2: &str, aspect: &str, orbit: f64) -> Aspect {
        Aspect {
            p1_name: p1.to_owned(),
            p1_owner: "A".to_owned(),
            p1_abs_pos: 0.0,
            p2_name: p2.to_owned(),
            p2_owner: "B".to_owned(),
            p2_abs_pos: 0.0,
            aspect: aspect.to_owned(),
            orbit,
            aspect_degrees: 0,
            diff: orbit,
            p1: 0,
            p2: 1,
            p1_speed: 0.0,
            p2_speed: 0.0,
            aspect_movement: crate::analysis::aspects::AspectMovement::Static,
        }
    }

    #[test]
    fn compact_suns_share_prepared_scoring_fields_events_and_errors() {
        let mut first: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-chartdata/first_subject.json"
        )))
        .unwrap();
        let mut second = first.clone();
        let prepared = RelationshipScoreFactoryV1::new(&first, &second, true, None)
            .unwrap()
            .into_prepared();
        let settings = RelationshipScoreSettings {
            destiny_sign_points: 9,
            ..RelationshipScoreSettings::default()
        };
        for quality in [
            crate::foundation::enums::Quality::Cardinal,
            crate::foundation::enums::Quality::Fixed,
        ] {
            first.sun.as_mut().unwrap().quality = quality;
            second.sun.as_mut().unwrap().quality = crate::foundation::enums::Quality::Fixed;
            for major in [false, true] {
                let (stored, stored_events) = prepared
                    .score_with_settings(&first, &second, major, &settings)
                    .unwrap();
                let (fields, input_events) = prepared
                    .score_from_suns(
                        first.sun.as_ref().map(RelationshipSunInput::from),
                        second.sun.as_ref().map(RelationshipSunInput::from),
                        major,
                        &settings,
                    )
                    .unwrap();
                assert_eq!(fields.with_subjects(stored.subjects.clone()), stored);
                assert_eq!(format!("{input_events:?}"), format!("{stored_events:?}"));
            }
        }
        first.sun = None;
        let stored = prepared
            .score_with_settings(&first, &second, true, &settings)
            .unwrap_err()
            .to_string();
        let input = prepared
            .score_from_suns(
                None,
                second.sun.as_ref().map(RelationshipSunInput::from),
                true,
                &settings,
            )
            .unwrap_err()
            .to_string();
        assert_eq!(input, stored);
    }

    #[test]
    fn description_bands_are_half_open() {
        let cases = [
            (0, RelationshipScoreDescription::Minimal),
            (4, RelationshipScoreDescription::Minimal),
            (5, RelationshipScoreDescription::Medium),
            (9, RelationshipScoreDescription::Medium),
            (10, RelationshipScoreDescription::Important),
            (14, RelationshipScoreDescription::Important),
            (15, RelationshipScoreDescription::VeryImportant),
            (19, RelationshipScoreDescription::VeryImportant),
            (20, RelationshipScoreDescription::Exceptional),
            (29, RelationshipScoreDescription::Exceptional),
            (30, RelationshipScoreDescription::RareExceptional),
            (99, RelationshipScoreDescription::RareExceptional),
        ];
        for (score, want) in cases {
            assert_eq!(
                RelationshipScoreDescription::from_score(score),
                want,
                "score {score}"
            );
            assert_eq!(
                want.as_str(),
                serde_json::to_value(want).unwrap().as_str().unwrap()
            );
        }
    }

    #[test]
    fn major_filter_drops_minor_scoring_aspects() {
        // A Sun-Moon semi-sextile scores 4 points with minors enabled and
        // nothing with the default major-only filter.
        let aspect = test_aspect("Sun", "Moon", "semi-sextile", 1.0);
        let mut score = 0;
        let mut aspects = Vec::new();
        let mut breakdown = Vec::new();
        let mut all = ScoringState {
            use_only_major_aspects: false,
            score_value: &mut score,
            aspects: &mut aspects,
            breakdown: &mut breakdown,
        };
        evaluate_sun_moon_other_aspects(&mut all, &aspect);
        assert_eq!(score, MINOR_ASPECT_POINTS);
        assert_eq!(aspects.len(), 1);

        let mut score = 0;
        let mut aspects = Vec::new();
        let mut breakdown = Vec::new();
        let mut majors = ScoringState {
            use_only_major_aspects: true,
            score_value: &mut score,
            aspects: &mut aspects,
            breakdown: &mut breakdown,
        };
        evaluate_sun_moon_other_aspects(&mut majors, &aspect);
        assert_eq!(score, 0);
        assert!(aspects.is_empty());
    }

    #[test]
    fn high_precision_threshold_is_inclusive() {
        // Orb exactly 2° still counts as high precision (source uses `<=`).
        for (orbit, want) in [(2.0, 11), (2.0001, 8)] {
            let aspect = test_aspect("Sun", "Sun", "conjunction", orbit);
            let mut score = 0;
            let mut aspects = Vec::new();
            let mut breakdown = Vec::new();
            let mut state = ScoringState {
                use_only_major_aspects: true,
                score_value: &mut score,
                aspects: &mut aspects,
                breakdown: &mut breakdown,
            };
            evaluate_sun_sun_main_aspect(&mut state, &aspect);
            assert_eq!(score, want, "orbit {orbit}");
        }
    }

    #[test]
    fn details_format_matches_source() {
        let aspect = test_aspect("Sun", "Moon", "conjunction", 1.5);
        let mut score = 0;
        let mut aspects = Vec::new();
        let mut breakdown = Vec::new();
        let mut state = ScoringState {
            use_only_major_aspects: true,
            score_value: &mut score,
            aspects: &mut aspects,
            breakdown: &mut breakdown,
        };
        evaluate_sun_moon_conjunction(&mut state, &aspect);
        assert_eq!(
            breakdown[0].details.as_deref(),
            Some("Sun-Moon conjunction (orbit: 1.50°)")
        );
        assert_eq!(breakdown[0].rule, "sun_moon_conjunction");
        assert_eq!(aspects[0].p1_name, "Sun");
        assert_eq!(aspects[0].orbit, 1.5);
    }

    #[test]
    fn point_pair_order_does_not_matter() {
        // Venus-Mars and Mars-Venus both score.
        for (p1, p2) in [("Venus", "Mars"), ("Mars", "Venus")] {
            let aspect = test_aspect(p1, p2, "trine", 3.0);
            let mut score = 0;
            let mut aspects = Vec::new();
            let mut breakdown = Vec::new();
            let mut state = ScoringState {
                use_only_major_aspects: true,
                score_value: &mut score,
                aspects: &mut aspects,
                breakdown: &mut breakdown,
            };
            evaluate_venus_mars_aspect(&mut state, &aspect);
            assert_eq!(score, VENUS_MARS_ASPECT_POINTS, "{p1}-{p2}");
        }
    }

    #[test]
    fn borrowed_factory_runs_all_rules_in_source_order_and_reenters() {
        let mut first: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-chartdata/first_subject.json"
        )))
        .unwrap();
        first.sun.as_mut().unwrap().quality = crate::foundation::enums::Quality::Fixed;
        let second = first.clone();
        let factory = RelationshipScoreFactoryV1 {
            first_subject: (&first).into(),
            second_subject: (&second).into(),
            use_only_major_aspects: false,
            synastry_aspects: vec![
                test_aspect("Sun", "Sun", "square", 2.0),
                test_aspect("Moon", "Sun", "conjunction", 2.0001),
                test_aspect("Sun", "Moon", "semi-sextile", 1.0),
                test_aspect("Sun", "Sun", "trine", 1.0),
                test_aspect("Sun", "Ascendant", "trine", 1.0),
                test_aspect("Moon", "Ascendant", "trine", 1.0),
                test_aspect("Mars", "Venus", "trine", 1.0),
            ],
        };
        let result = factory.get_relationship_score().unwrap();
        assert_eq!(result.score_value, 44);
        assert_eq!(
            result.score_description,
            RelationshipScoreDescription::RareExceptional
        );
        assert_eq!(result.aspects.len(), 7);
        assert_eq!(
            result
                .score_breakdown
                .iter()
                .map(|row| row.rule.as_str())
                .collect::<Vec<_>>(),
            [
                "destiny_sign",
                "sun_sun_major",
                "sun_moon_conjunction",
                "sun_moon_other",
                "sun_sun_minor",
                "sun_ascendant",
                "moon_ascendant",
                "venus_mars"
            ]
        );
        assert_eq!(
            serde_json::to_value(&result).unwrap(),
            serde_json::to_value(factory.get_relationship_score().unwrap()).unwrap()
        );
        let mut sunless = first.clone();
        sunless.sun = None;
        let missing = RelationshipScoreFactoryV1 {
            first_subject: (&sunless).into(),
            ..factory
        };
        assert!(
            missing
                .get_relationship_score()
                .unwrap_err()
                .to_string()
                .contains("requires both subjects to include the Sun")
        );
    }

    #[test]
    fn prepared_handoff_moves_aspects_and_reads_current_subjects() {
        let mut first: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-chartdata/first_subject.json"
        )))
        .unwrap();
        let second = first.clone();
        let factory = RelationshipScoreFactoryV1 {
            first_subject: (&first).into(),
            second_subject: (&second).into(),
            use_only_major_aspects: false,
            synastry_aspects: vec![test_aspect("Sun", "Sun", "trine", 1.0)],
        };
        let before = factory.get_relationship_score().unwrap();
        let allocation = factory.synastry_aspects.as_ptr();
        let prepared = factory.into_prepared();
        assert_eq!(allocation, prepared.synastry_aspects.as_ptr());
        assert_eq!(before, prepared.score(&first, &second).unwrap());
        // The move releases subject borrows; the getter still reads current fields.
        first.sun = None;
        assert!(
            prepared
                .score(&first, &second)
                .unwrap_err()
                .to_string()
                .contains("requires both subjects to include the Sun")
        );
    }

    #[test]
    fn captured_settings_and_events_share_the_typed_score() {
        let first: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-chartdata/first_subject.json"
        )))
        .unwrap();
        let second = first.clone();
        let prepared = PreparedRelationshipScore {
            use_only_major_aspects: false,
            synastry_aspects: vec![test_aspect("Sun", "Sun", "square", 2.0)],
        };
        let mut settings = RelationshipScoreSettings {
            destiny_sign_points: 9,
            major_points_high_precision: 13,
            score_mapping: vec![("Medium".into(), f64::INFINITY)],
            ..RelationshipScoreSettings::default()
        };
        let (score, events) = prepared
            .score_with_settings(&first, &second, true, &settings)
            .unwrap();
        assert_eq!(score.score_value, 22);
        assert_eq!(
            score.score_description,
            RelationshipScoreDescription::Medium
        );
        assert!(matches!(
            events.as_slice(),
            [
                RelationshipScoreEvent::Destiny {
                    points: 9,
                    total: 9
                },
                RelationshipScoreEvent::Aspect {
                    index: 0,
                    points: 13,
                    total: 22,
                    count: 1
                },
            ]
        ));
        settings.major_aspects.clear();
        assert_eq!(
            prepared
                .score_with_settings(&first, &second, true, &settings)
                .unwrap()
                .0
                .score_value,
            9
        );
    }

    #[test]
    fn typed_preparation_diagnostics_preserve_stage_and_callback_error() {
        let subject: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-chartdata/first_subject.json"
        )))
        .unwrap();
        let active = vec![crate::analysis::aspects::ActiveAspectConfig {
            name: "conjunction".into(),
            orb: 8.0,
        }];
        let events = std::cell::RefCell::new(Vec::new());
        let sink = |event: crate::analysis::aspects::AspectDiagnostic| {
            events.borrow_mut().push(event);
            Ok(())
        };
        let error = RelationshipScoreFactoryV1::with_active_aspects_and_diagnostics(
            &subject,
            &subject,
            true,
            Some(0.0),
            &active,
            &sink,
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("axis_orb_limit must be a positive number")
        );
        let records = events.borrow();
        let relevance = records.last().unwrap();
        assert_eq!(relevance.logger, "kerykeion.aspects.factory");
        assert_eq!(
            relevance.message,
            "Calculating relevant aspects by filtering orbs..."
        );
        drop(records);
        let stop = |_event| {
            Err(crate::KerykeionError::ApplicationError(
                "owned diagnostic callback".into(),
            ))
        };
        assert!(
            matches!(RelationshipScoreFactoryV1::with_active_aspects_and_diagnostics(
            &subject, &subject, true, Some(0.0), &active, &stop,
        ), Err(crate::KerykeionError::ApplicationError(message)) if message == "owned diagnostic callback")
        );
    }

    #[test]
    fn score_models_serialize_with_source_field_names() {
        // Field names must stay `snake_case` exactly like the Python models.
        let aspect = RelationshipScoreAspect {
            p1_name: "Sun".to_owned(),
            p2_name: "Moon".to_owned(),
            aspect: "conjunction".to_owned(),
            orbit: 1.5,
        };
        let value = serde_json::to_value(&aspect).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "p1_name": "Sun",
                "p2_name": "Moon",
                "aspect": "conjunction",
                "orbit": 1.5,
            })
        );
        let item = ScoreBreakdownItem {
            rule: "destiny_sign".to_owned(),
            description: "Both Sun signs share Fixed quality".to_owned(),
            points: 5,
            details: None,
        };
        let value = serde_json::to_value(&item).unwrap();
        assert_eq!(value["rule"], "destiny_sign");
        assert_eq!(value["points"], 5);
        assert!(value.get("details").is_none(), "None details are omitted");
    }
}
