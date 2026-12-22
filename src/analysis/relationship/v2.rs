//! Fixed Discepolo V2 profile, independent of ephemeris and display settings.
//!
//! Physical geometry stays binary64. Only scoring geometry is quantized:
//! floor the absolute difference, then wrap integer differences above 190°.
//! These explicit profile choices are not a scientific compatibility claim.

mod calculator;
mod models;
pub use calculator::score_positions;
pub use models::{
    AspectOrbs, DiscepoloPositions, PointAwards, ScoreContactV2, ScoreMetadataV2, ScoreV2Details,
};

/// A present V2 document must validate as V2; Serde's optional flatten must not
/// swallow a malformed extension and silently turn it into a legacy result.
pub(super) fn deserialize_details<'de, D: serde::Deserializer<'de>>(
    decoder: D,
) -> std::result::Result<Option<ScoreV2Details>, D::Error> {
    let raw = <crate::foundation::json::Value as serde::Deserialize>::deserialize(decoder)?;
    let crate::foundation::json::Value::Object(fields) = &raw else {
        return Err(serde::de::Error::custom(
            "relationship score fields must be a mapping",
        ));
    };
    let present = fields.iter().any(|(name, _)| {
        matches!(
            name.as_str(),
            "contacts"
                | "destiny_bonus_awarded"
                | "destiny_bonus_suppressed"
                | "metadata"
                | "positions"
                | "subject_names"
        )
    });
    if !present {
        return Ok(None);
    }
    // Decode only the extension, preserving nested dictionary order. The
    // workspace's float_roundtrip parser retains the original binary64 values;
    // this stored-model boundary never calculates or rounds a position.
    let encoded = serde_json::to_string(&raw).map_err(serde::de::Error::custom)?;
    serde_json::from_str(&encoded)
        .map(Some)
        .map_err(serde::de::Error::custom)
}

use super::{RelationshipScore, RelationshipScoreDescription};
use crate::{
    KerykeionError, Result,
    analysis::aspects::{AspectFrame, require_same_frame_values},
    foundation::models::{Subject, SubjectRef},
};

/// Check the two stored frames without requesting full natal charts.
///
/// # Errors
/// Rejects mismatched frames before enforcing the fixed Tropical, Apparent
/// Geocentric profile, in the same order as the subject factory.
pub fn require_score_frame(first: AspectFrame, second: AspectFrame) -> Result<()> {
    require_same_frame_values(first, second)?;
    if first.zodiac_type != crate::foundation::enums::ZodiacType::Tropical
        || first.perspective_type != crate::foundation::systems::Perspective::ApparentGeocentric
    {
        return Err(KerykeionError::InvalidConfiguration(
            "Discepolo v2 requires Tropical, Apparent Geocentric subjects.".into(),
        ));
    }
    Ok(())
}

/// Version of the relationship-scoring application rules.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScoreVersion {
    /// Legacy configurable synastry rules, explicitly requested.
    V1,
    /// Fixed eleven-pair profile; the product default.
    #[default]
    V2,
}
impl ScoreVersion {
    /// Parse the explicit public selector.
    ///
    /// # Errors
    /// Returns a configuration error unless `value` is exactly `v1` or `v2`.
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "v1" => Ok(Self::V1),
            "v2" => Ok(Self::V2),
            _ => Err(KerykeionError::InvalidConfiguration(format!(
                "Unknown relationship score version {value:?}; expected 'v1' or 'v2'."
            ))),
        }
    }
}

/// V2 factory owning snapshots of the two natal subjects.
///
/// Construction validates frames and all five longitudes once. Each getter
/// returns fresh owned data; later mutations cannot desynchronize the inputs.
#[derive(Debug, Clone)]
pub struct RelationshipScoreFactoryV2 {
    /// Independent natal snapshots in caller order.
    subjects: Box<[Subject; 2]>,
    /// Validated longitudes in degrees, in the same order as the snapshots.
    positions: [DiscepoloPositions; 2],
}
impl RelationshipScoreFactoryV2 {
    /// Capture the natal inputs without calling an ephemeris or aspect factory.
    ///
    /// # Arguments
    /// * `first` - First Tropical/Apparent Geocentric natal subject.
    /// * `second` - Second subject in the same frame, with all five points.
    ///
    /// # Returns
    /// An independent snapshot factory, preserving subject order.
    ///
    /// # Errors
    /// Refuses mixed/unsupported frames, absent points and invalid longitudes.
    pub fn new<'a>(
        first: impl Into<SubjectRef<'a>>,
        second: impl Into<SubjectRef<'a>>,
    ) -> Result<Self> {
        let (first, second) = (first.into(), second.into());
        require_score_frame(first.into(), second.into())?;
        let snapshot = |subject: SubjectRef<'a>| {
            subject.dated().ok_or_else(|| {
                KerykeionError::InvalidConfiguration(
                    "Discepolo v2 requires two AstrologicalSubjectModel instances.".into(),
                )
            })
        };
        let subjects = [snapshot(first)?, snapshot(second)?];
        let positions = [
            DiscepoloPositions::from_subject(first)?,
            DiscepoloPositions::from_subject(second)?,
        ];
        Ok(Self {
            subjects: Box::new(subjects.map(Subject::clone)),
            positions,
        })
    }

    /// Calculate the fixed score and clone its original subject snapshots.
    ///
    /// # Returns
    /// Ordered contacts/breakdown, unrounded physical values and explicit policy.
    ///
    /// # Errors
    /// Propagates invalid position errors; construction already checked them.
    pub fn get_relationship_score(&self) -> Result<RelationshipScore> {
        let mut result = self.score_fields()?;
        result.subjects = self.subjects.to_vec();
        Ok(result)
    }

    /// One-shot chart and CLI requests already own independent snapshots.
    /// Move them into the result rather than cloning both complete charts again.
    pub(crate) fn into_relationship_score(self) -> Result<RelationshipScore> {
        let mut result = self.score_fields()?;
        let subjects: Box<[Subject]> = self.subjects;
        result.subjects = subjects.into_vec();
        Ok(result)
    }

    /// Compute the common result before the caller moves or copies the subjects.
    fn score_fields(&self) -> Result<RelationshipScore> {
        score_positions(
            self.positions[0],
            self.positions[1],
            [&self.subjects[0].name, &self.subjects[1].name],
        )
    }

    /// Return a fresh copy of one subject snapshot, or `None` outside indices 0–1.
    pub fn subject(&self, index: usize) -> Option<Subject> {
        self.subjects.get(index).cloned()
    }
}

/// Select one version once, before any contact evaluation.
///
/// # Errors
/// Propagates the selected factory's documented frame/input failures.
pub fn score_subjects(
    first: &Subject,
    second: &Subject,
    version: ScoreVersion,
) -> Result<RelationshipScore> {
    match version {
        ScoreVersion::V1 => super::RelationshipScoreFactoryV1::new(first, second, true, None)?
            .get_relationship_score(),
        ScoreVersion::V2 => {
            RelationshipScoreFactoryV2::new(first, second)?.into_relationship_score()
        }
    }
}

/// Select the V2 description band from the final point total.
pub(super) fn description(score: i64) -> RelationshipScoreDescription {
    match score {
        ..5 => RelationshipScoreDescription::Minimal,
        5..10 => RelationshipScoreDescription::Medium,
        10..15 => RelationshipScoreDescription::Important,
        15..20 => RelationshipScoreDescription::VeryImportant,
        20..30 => RelationshipScoreDescription::Exceptional,
        _ => RelationshipScoreDescription::RareExceptional,
    }
}

#[cfg(test)]
mod tests {
    //! Verify profile selection, snapshot isolation and invalid inputs.
    use super::*;

    /// Load the same dated pair used by the chart-data fixtures.
    fn subjects() -> [Subject; 2] {
        [
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/validation/references/reference-chartdata/first_subject.json"
            )),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/validation/references/reference-chartdata/second_subject.json"
            )),
        ]
        .map(|value| serde_json::from_str(value).unwrap())
    }

    /// Extract the optional score from either dual-chart representation.
    fn chart_score(chart: crate::subjects::chart_data::ChartData) -> Option<RelationshipScore> {
        match chart {
            crate::subjects::chart_data::ChartData::Dual(chart) => chart.relationship_score,
            crate::subjects::chart_data::ChartData::CanonicalDual(chart) => {
                chart.relationship_score
            }
            _ => None,
        }
    }

    /// Both default entry points must emit the same V2 policy and score.
    #[test]
    fn unversioned_factory_and_chart_data_default_to_v2() {
        let [first, second] = subjects();
        let result = crate::analysis::relationship::RelationshipScoreFactory::new(&first, &second)
            .unwrap()
            .get_relationship_score()
            .unwrap();
        assert!(result.v2.is_some());
        assert_eq!(
            score_subjects(&first, &second, ScoreVersion::V2).unwrap(),
            result
        );
        let chart = crate::subjects::chart_data::create_synastry_chart_data(
            &first,
            &second,
            &crate::subjects::chart_data::ChartDataOptions::synastry_defaults(),
        )
        .unwrap();
        let stored = serde_json::to_value(&chart).unwrap();
        assert_eq!(chart_score(chart).as_ref(), Some(&result));
        assert_eq!(
            stored["Dual"]["relationship_score"]["metadata"]["algorithm"],
            "discepolo-score-v2"
        );
    }

    /// Explicit V1 results must round-trip without a V2 extension.
    #[test]
    fn explicit_v1_retains_legacy_shape_and_stored_documents() {
        let [first, second] = subjects();
        let result = score_subjects(&first, &second, ScoreVersion::V1).unwrap();
        assert!(result.v2.is_none());
        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json.as_object().unwrap().len(), 6);
        let restored: RelationshipScore = serde_json::from_value(json).unwrap();
        assert_eq!(restored, result);
        let options = crate::subjects::chart_data::ChartDataOptions {
            score_version: ScoreVersion::V1,
            ..crate::subjects::chart_data::ChartDataOptions::synastry_defaults()
        };
        let chart =
            crate::subjects::chart_data::create_synastry_chart_data(&first, &second, &options)
                .unwrap();
        assert_eq!(chart_score(chart), Some(result));
    }

    /// Mutating either input or a returned value cannot affect later scores.
    #[test]
    fn factory_snapshots_are_independent_of_callers_and_each_other() {
        let [mut first, second] = subjects();
        let factory = RelationshipScoreFactoryV2::new(&first, &second).unwrap();
        let original = factory.get_relationship_score().unwrap();
        first.sun.as_mut().unwrap().abs_pos = 0.0;
        let mut exposed = factory.subject(0).unwrap();
        exposed.sun.as_mut().unwrap().abs_pos = 0.0;
        let mut result = factory.get_relationship_score().unwrap();
        result.score_breakdown.clear();
        result.v2.as_mut().unwrap().positions[0]["Sun"] = 0.0;
        assert_eq!(factory.get_relationship_score().unwrap(), original);
        assert!(factory.subject(2).is_none());
    }

    /// Invalid inputs must fail rather than silently selecting another profile.
    #[test]
    fn unsupported_frames_and_points_fail_without_fallback() {
        let [first, mut second] = subjects();
        second.zodiac_type = crate::foundation::enums::ZodiacType::Sidereal;
        assert!(RelationshipScoreFactoryV2::new(&first, &second).is_err());
        second.zodiac_type = first.zodiac_type;
        second.moon = None;
        assert!(RelationshipScoreFactoryV2::new(&first, &second).is_err());
        let options = crate::subjects::chart_data::ChartDataOptions {
            include_relationship_score: false,
            ..crate::subjects::chart_data::ChartDataOptions::synastry_defaults()
        };
        assert!(
            chart_score(
                crate::subjects::chart_data::create_synastry_chart_data(&first, &second, &options)
                    .unwrap()
            )
            .is_none()
        );
        assert!(ScoreVersion::parse("v3").is_err());
    }
}
