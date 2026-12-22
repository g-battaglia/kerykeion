//! Validate → measure → recognize → award → apply destiny policy → aggregate.
use super::models::{AspectOrbs, NAMES, PointAwards};
use super::{DiscepoloPositions, ScoreContactV2, ScoreMetadataV2, ScoreV2Details};
use crate::{
    Result,
    analysis::relationship::{RelationshipScore, RelationshipScoreAspect, ScoreBreakdownItem},
};

const ORBS: AspectOrbs = AspectOrbs {
    conjunction: 8.0,
    semi_sextile: 2.0,
    semi_square: 2.0,
    sextile: 3.0,
    square: 5.0,
    trine: 7.0,
    sesquiquadrate: 2.0,
    opposition: 8.0,
};
const AWARDS: PointAwards = PointAwards {
    luminary_aspect: 4,
    destiny_sign: 5,
    venus_mars: 4,
    special_standard: 8,
    special_tight: 11,
};
const TIGHT_ORB: i32 = 2;
const WRAP_THRESHOLD: i32 = 190;

/// Recognition order is deliberate; V2 does not use the general closest match.
const ASPECTS: [(&str, i32, f64); 8] = [
    ("conjunction", 0, ORBS.conjunction),
    ("semi-sextile", 30, ORBS.semi_sextile),
    ("semi-square", 45, ORBS.semi_square),
    ("sextile", 60, ORBS.sextile),
    ("square", 90, ORBS.square),
    ("trine", 120, ORBS.trine),
    ("sesquiquadrate", 135, ORBS.sesquiquadrate),
    ("opposition", 180, ORBS.opposition),
];

/// Recognize exactly one aspect, retaining unrounded physical geometry.
fn contact(first: f64, second: f64, one: usize, two: usize) -> Option<ScoreContactV2> {
    let raw = (first - second).abs();
    // Flooring the shortest arc instead would change boundary scores at 360°.
    // Finite canonical inputs prove this cast lies in 0..=359.
    #[allow(clippy::cast_possible_truncation)]
    let mut scoring = raw.floor() as i32;
    if scoring > WRAP_THRESHOLD {
        scoring = 360 - scoring;
    }
    let distance = raw.min(360.0 - raw);
    let &(name, angle, orb) = ASPECTS
        .iter()
        .find(|(_, angle, orb)| f64::from((scoring - angle).abs()) <= *orb)?;
    let scoring_orbit = f64::from((scoring - angle).abs());
    let (first_name, second_name) = (NAMES[one], NAMES[two]);
    let special_suns = (first_name, second_name) == ("Sun", "Sun") && matches!(angle, 90 | 180);
    let special_lights =
        matches!((first_name, second_name), ("Sun", "Moon") | ("Moon", "Sun")) && angle == 0;
    let (rule, points) = if special_suns || special_lights {
        (
            if special_suns {
                "sun_sun_major"
            } else {
                "sun_moon_conjunction"
            },
            if scoring_orbit <= f64::from(TIGHT_ORB) {
                AWARDS.special_tight
            } else {
                AWARDS.special_standard
            },
        )
    } else if matches!(
        (first_name, second_name),
        ("Venus", "Mars") | ("Mars", "Venus")
    ) {
        ("venus_mars", AWARDS.venus_mars)
    } else {
        ("luminary_aspect", AWARDS.luminary_aspect)
    };
    Some(ScoreContactV2 {
        p1_name: NAMES[one].into(),
        p2_name: NAMES[two].into(),
        aspect: name.into(),
        distance,
        orbit: (distance - f64::from(angle)).abs(),
        scoring_distance: scoring,
        scoring_orbit,
        orb_limit: orb,
        rule: rule.into(),
        points,
    })
}

/// Score five canonical longitudes per subject without I/O or ephemeris calls.
///
/// # Arguments
/// * `first` - Sun, Moon, Ascendant, Venus and Mars in `[0, 360)` degrees.
/// * `second` - The same five longitudes for subject B.
/// * `names` - A/B names retained verbatim as reproducibility metadata.
///
/// # Returns
/// Fresh common fields and V2 contacts/policy. `subjects` is empty for this pure
/// entry point. Physical distance/orbit remain unrounded; scoring values follow
/// the declared floor-before-wrap profile. No chart settings are consulted.
///
/// # Errors
/// Refuses a non-finite or noncanonical longitude instead of normalizing it.
///
/// # Examples
/// ```
/// use kerykeion_core::analysis::relationship::v2::{DiscepoloPositions, score_positions};
/// let a = DiscepoloPositions { sun: 10.0, moon: 53.0, ascendant: 101.0, venus: 203.0, mars: 254.0 };
/// let score = score_positions(a, a, ["A", "B"])?;
/// assert_eq!(score.score_value, score.score_breakdown.iter().map(|row| row.points).sum::<i64>());
/// assert_eq!(score.v2.as_ref().unwrap().metadata.evaluated_pairs, 11);
/// # Ok::<(), kerykeion_core::KerykeionError>(())
/// ```
pub fn score_positions(
    first: DiscepoloPositions,
    second: DiscepoloPositions,
    names: [&str; 2],
) -> Result<RelationshipScore> {
    first.validate()?;
    second.validate()?;
    let (a, b) = (first.values(), second.values());
    let mut contacts = Vec::with_capacity(11);
    for (one, &first) in a.iter().take(3).enumerate() {
        for (two, &second) in b.iter().take(3).enumerate() {
            if let Some(row) = contact(first, second, one, two) {
                contacts.push(row);
            }
        }
    }
    for (one, two) in [(3, 4), (4, 3)] {
        if let Some(row) = contact(a[one], b[two], one, two) {
            contacts.push(row);
        }
    }
    // Canonical solar positions make these integer sign indices 0..=11.
    let is_destiny_sign = (first.sun / 30.0).floor() % 3.0 == (second.sun / 30.0).floor() % 3.0;
    let suppressed = is_destiny_sign && contacts.iter().any(|row| row.rule == "sun_sun_major");
    let awarded = is_destiny_sign && !suppressed;
    let aspects = contacts
        .iter()
        .map(|row| RelationshipScoreAspect {
            p1_name: row.p1_name.clone(),
            p2_name: row.p2_name.clone(),
            aspect: row.aspect.clone(),
            orbit: row.orbit,
        })
        .collect();
    let mut score_breakdown: Vec<_> = contacts
        .iter()
        .map(|row| ScoreBreakdownItem {
            rule: row.rule.clone(),
            description: format!("{}-{} {}", row.p1_name, row.p2_name, row.aspect),
            points: row.points,
            details: Some(format!(
                "scoring_orbit={}; orbit={:.10}; direction=A->B",
                row.scoring_orbit, row.orbit
            )),
        })
        .collect();
    if awarded {
        score_breakdown.push(ScoreBreakdownItem {
            rule: "destiny_sign".into(),
            description: "Matching solar modality".into(),
            points: AWARDS.destiny_sign,
            details: None,
        });
    }
    // Eleven bounded contacts and at most one bonus cannot overflow i64.
    let score_value = score_breakdown.iter().map(|row| row.points).sum();
    Ok(RelationshipScore {
        score_value,
        score_description: super::description(score_value),
        is_destiny_sign,
        aspects,
        score_breakdown,
        subjects: Vec::new(),
        v2: Some(ScoreV2Details {
            contacts,
            destiny_bonus_awarded: awarded,
            destiny_bonus_suppressed: suppressed,
            positions: [first, second]
                .into_iter()
                .map(|input| {
                    NAMES
                        .into_iter()
                        .zip(input.values())
                        .map(|(name, value)| (name.to_owned(), value))
                        .collect()
                })
                .collect(),
            subject_names: names.into_iter().map(str::to_owned).collect(),
            metadata: metadata(),
        }),
    })
}

fn metadata() -> ScoreMetadataV2 {
    ScoreMetadataV2 {
        algorithm: super::models::defaults::algorithm(),
        aspect_orbs: ASPECTS
            .iter()
            .map(|(name, _, orb)| ((*name).to_owned(), *orb))
            .collect(),
        point_awards: indexmap::IndexMap::from([
            ("luminary_aspect".into(), AWARDS.luminary_aspect),
            ("destiny_sign".into(), AWARDS.destiny_sign),
            ("venus_mars".into(), AWARDS.venus_mars),
            ("special_standard".into(), AWARDS.special_standard),
            ("special_tight".into(), AWARDS.special_tight),
        ]),
        tight_orb: i64::from(TIGHT_ORB),
        quantization: super::models::defaults::quantization(),
        wrap_threshold: i64::from(WRAP_THRESHOLD),
        orb_boundary: super::models::defaults::orb_boundary(),
        special_awards: super::models::defaults::special_awards(),
        venus_mars_counting: super::models::defaults::venus_mars_counting(),
        evaluated_pairs: 11,
        zodiac_type: super::models::defaults::zodiac_type(),
        perspective_type: super::models::defaults::perspective_type(),
        reference_verified: false,
    }
}

#[cfg(test)]
mod tests;
