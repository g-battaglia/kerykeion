//! Typed inputs and auditable result policy for the fixed V2 profile.
use crate::{
    KerykeionError, Result,
    foundation::{models::SubjectRef, points::AstrologicalPoint},
};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Five absolute tropical longitudes in decimal degrees, in required-point order.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DiscepoloPositions {
    /// Solar longitude in `[0, 360)` degrees.
    #[serde(rename = "Sun")]
    pub sun: f64,
    /// Lunar longitude in `[0, 360)` degrees.
    #[serde(rename = "Moon")]
    pub moon: f64,
    /// Ascendant longitude in `[0, 360)` degrees.
    #[serde(rename = "Ascendant")]
    pub ascendant: f64,
    /// Venus longitude in `[0, 360)` degrees.
    #[serde(rename = "Venus")]
    pub venus: f64,
    /// Mars longitude in `[0, 360)` degrees.
    #[serde(rename = "Mars")]
    pub mars: f64,
}
impl DiscepoloPositions {
    /// Return decimal degrees in the order used by the contact table.
    pub(super) fn values(self) -> [f64; 5] {
        [self.sun, self.moon, self.ascendant, self.venus, self.mars]
    }

    /// Check all five longitudes in scoring order without calculating a score.
    ///
    /// # Errors
    /// Returns an invalid-configuration error for the first nonfinite value or
    /// longitude outside `[0, 360)` degrees. Values are never wrapped.
    pub fn validate(self) -> Result<()> {
        for (name, value) in NAMES.into_iter().zip(self.values()) {
            if !value.is_finite() || !(0.0..360.0).contains(&value) {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "Invalid {name} longitude: {value}; expected finite degrees in [0, 360)."
                )));
            }
        }
        Ok(())
    }

    /// Validate stored longitudes against the subject's active-point selection.
    /// A retained coordinate is insufficient when the caller disabled that point.
    ///
    /// # Errors
    /// Reports the first inactive point, then any nonfinite or out-of-range
    /// longitude (decimal degrees in `[0, 360)`).
    pub fn validate_for_subject(self, active: &[AstrologicalPoint]) -> Result<()> {
        for point in REQUIRED {
            if !active.contains(&point) {
                return Err(missing_point(point));
            }
        }
        self.validate()
    }

    /// Read all active points before reporting any invalid longitude.
    pub(super) fn from_subject(subject: SubjectRef<'_>) -> Result<Self> {
        let mut values = [0.0; REQUIRED.len()];
        for (value, point) in values.iter_mut().zip(REQUIRED) {
            *value = subject
                .point(point)
                .filter(|_| subject.active_points().contains(&point))
                .ok_or_else(|| missing_point(point))?
                .abs_pos;
        }
        let [sun, moon, ascendant, venus, mars] = values;
        let result = Self {
            sun,
            moon,
            ascendant,
            venus,
            mars,
        };
        result.validate()?;
        Ok(result)
    }
}

/// Report the same configuration error for absent and disabled points.
fn missing_point(point: AstrologicalPoint) -> KerykeionError {
    KerykeionError::InvalidConfiguration(format!(
        "Discepolo v2 requires {point} in both subjects' active_points."
    ))
}

/// Required points in validation and contact-table order.
const REQUIRED: [AstrologicalPoint; 5] = [
    AstrologicalPoint::Sun,
    AstrologicalPoint::Moon,
    AstrologicalPoint::Ascendant,
    AstrologicalPoint::Venus,
    AstrologicalPoint::Mars,
];
/// Public mapping keys in the same order as [`REQUIRED`].
pub(super) const NAMES: [&str; 5] = ["Sun", "Moon", "Ascendant", "Venus", "Mars"];

/// One contributing A-to-B contact, with separate physical/scoring geometry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoreContactV2 {
    /// Point in the first subject.
    pub p1_name: String,
    /// Point in the second subject.
    pub p2_name: String,
    /// First qualifying aspect in fixed profile order.
    pub aspect: String,
    /// Unrounded shortest physical separation, degrees.
    pub distance: f64,
    /// Unrounded physical residual from the exact aspect angle, degrees.
    pub orbit: f64,
    /// Absolute difference floored before the profile's >190° wrap.
    pub scoring_distance: i32,
    /// Scoring residual used for recognition and point awards, degrees.
    pub scoring_orbit: f64,
    /// Inclusive fixed recognition tolerance, degrees.
    pub orb_limit: f64,
    /// Explicit award rule; special awards replace the generic award.
    pub rule: String,
    /// Points awarded once to this pair.
    pub points: i64,
}

/// Fixed aspect tolerances in recognition order, all in decimal degrees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AspectOrbs {
    /// Conjunction tolerance.
    pub conjunction: f64,
    /// Semi-sextile tolerance.
    #[serde(rename = "semi-sextile")]
    pub semi_sextile: f64,
    /// Semi-square tolerance.
    #[serde(rename = "semi-square")]
    pub semi_square: f64,
    /// Sextile tolerance, independent of display settings.
    pub sextile: f64,
    /// Square tolerance.
    pub square: f64,
    /// Trine tolerance.
    pub trine: f64,
    /// Sesquiquadrate tolerance.
    pub sesquiquadrate: f64,
    /// Opposition tolerance.
    pub opposition: f64,
}
/// Point awards published alongside each reproducible V2 result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointAwards {
    /// Ordinary luminary award.
    pub luminary_aspect: i64,
    /// Matching solar modality bonus.
    pub destiny_sign: i64,
    /// Award for each Venus/Mars direction.
    pub venus_mars: i64,
    /// Special award outside the tight scoring orb.
    pub special_standard: i64,
    /// Special award within the tight scoring orb.
    pub special_tight: i64,
}
/// Complete policy metadata; reference verification is independent of port tests.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoreMetadataV2 {
    /// Stable algorithm identifier.
    #[serde(default = "defaults::algorithm")]
    pub algorithm: String,
    /// Recorded orb table in insertion order; calculation emits its fixed profile.
    pub aspect_orbs: IndexMap<String, f64>,
    /// Recorded signed award table; admission never applies it as configuration.
    pub point_awards: IndexMap<String, i64>,
    /// Inclusive tight residual threshold in degrees.
    pub tight_orb: i64,
    /// Explicit floor-before-wrap rule identifier.
    #[serde(default = "defaults::quantization")]
    pub quantization: String,
    /// Integer differences strictly above this degree value wrap.
    pub wrap_threshold: i64,
    /// Inclusive orb-boundary convention.
    #[serde(default = "defaults::orb_boundary")]
    pub orb_boundary: String,
    /// Special awards replace the ordinary award.
    #[serde(default = "defaults::special_awards")]
    pub special_awards: String,
    /// Each Venus/Mars direction is independently scored.
    #[serde(default = "defaults::venus_mars_counting")]
    pub venus_mars_counting: String,
    /// Nine luminary pairs plus two Venus/Mars directions, including misses.
    pub evaluated_pairs: i64,
    /// Tropical zodiac required by this profile.
    #[serde(default = "defaults::zodiac_type")]
    pub zodiac_type: String,
    /// Apparent geocentric perspective required by this profile.
    #[serde(default = "defaults::perspective_type")]
    pub perspective_type: String,
    /// False until independent published reference-output verification exists.
    #[serde(default)]
    pub reference_verified: bool,
}

/// Extra V2 fields flattened beside the six common relationship-score fields.
/// Absent on legacy V1 documents; admission never recomputes their scores.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoreV2Details {
    /// Contributing contacts, in nine-luminary then Venus/Mars direction order.
    #[serde(default)]
    pub contacts: Vec<ScoreContactV2>,
    /// Whether the matching solar modality actually earned its five points.
    pub destiny_bonus_awarded: bool,
    /// Whether a special Sun/Sun award withheld a matching-modality bonus.
    pub destiny_bonus_suppressed: bool,
    /// Explicit fixed recognition, rounding and award policy.
    pub metadata: ScoreMetadataV2,
    /// Recorded longitude maps in supplied order. Calculation emits two complete
    /// five-point maps; stored-result admission does not rerun that validation.
    pub positions: Vec<IndexMap<String, f64>>,
    /// Recorded names, without imposing factory cardinality on stored metadata.
    pub subject_names: Vec<String>,
}

/// Canonical stored-model defaults, also used when emitting factory metadata.
pub(super) mod defaults {
    /// Identify the scoring profile independently of the library release.
    pub(in crate::analysis::relationship::v2) fn algorithm() -> String {
        "discepolo-score-v2".into()
    }
    /// Describe when the scoring distance loses its fractional degrees.
    pub(in crate::analysis::relationship::v2) fn quantization() -> String {
        "floor_absolute_difference_before_wrap".into()
    }
    /// Specify that a contact at exactly the orb limit qualifies.
    pub(in crate::analysis::relationship::v2) fn orb_boundary() -> String {
        "inclusive".into()
    }
    /// Specify that a special award replaces the generic contribution.
    pub(in crate::analysis::relationship::v2) fn special_awards() -> String {
        "replace_generic_award".into()
    }
    /// Identify the two directions of a Venus–Mars contact as separate awards.
    pub(in crate::analysis::relationship::v2) fn venus_mars_counting() -> String {
        "per_direction".into()
    }
    /// Return the only zodiac supported by the V2 profile.
    pub(in crate::analysis::relationship::v2) fn zodiac_type() -> String {
        "Tropical".into()
    }
    /// Return the required apparent geocentric perspective.
    pub(in crate::analysis::relationship::v2) fn perspective_type() -> String {
        "Apparent Geocentric".into()
    }
}

#[cfg(test)]
mod subject_positions_tests {
    //! Check the public mapping keys and active-point admission policy.
    use super::*;

    /// Keep diagnostic names, stored position keys and contact indices aligned.
    #[test]
    fn public_keys_follow_the_required_point_order() {
        assert_eq!(NAMES, REQUIRED.map(AstrologicalPoint::as_str));
    }

    /// A position left on a model must not override its active-point list.
    #[test]
    fn stored_longitude_cannot_supply_an_inactive_required_point() {
        let mut subject: crate::Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-aspects/first_subject.json",
        )))
        .expect("a stored reference subject");
        assert!(subject.sun.is_some());
        subject
            .active_points
            .retain(|point| *point != AstrologicalPoint::Sun);
        let error = DiscepoloPositions::from_subject((&subject).into()).unwrap_err();
        assert_eq!(
            error.to_string(),
            "Discepolo v2 requires Sun in both subjects' active_points."
        );
    }
}
