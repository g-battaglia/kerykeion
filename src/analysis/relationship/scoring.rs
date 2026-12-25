//! Typed Discepolo scoring over borrowed subjects and prepared synastry aspects.

use super::{
    RelationshipScore, RelationshipScoreAspect, RelationshipScoreDescription,
    RelationshipScoreFactoryV1, RelationshipScoreFields, RelationshipScoreModelFields,
    RelationshipScoreModelValidator, RelationshipSunInput, ScoreBody, ScoreBreakdownItem,
};
use crate::analysis::aspects::{ActiveAspectConfig, Aspect, AspectOptions, dual_chart_aspects_ref};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::SubjectRef;
use std::collections::HashSet;
use std::sync::LazyLock;

/// Scoring constants and ordered bands captured at the public call boundary.
#[derive(Debug, Clone)]
pub struct RelationshipScoreSettings {
    /// Points for Suns sharing the same sign quality.
    pub destiny_sign_points: i64,
    /// Inclusive high-precision orb threshold, in degrees.
    pub high_precision_orbit_threshold: f64,
    /// Points for a high-precision Sun-Sun major or Sun-Moon conjunction.
    pub major_points_high_precision: i64,
    /// Points for the same rules outside the high-precision threshold.
    pub major_points_standard: i64,
    /// Points for the remaining Sun-Sun or Sun-Moon rules.
    pub minor_points: i64,
    /// Points for a Sun-Ascendant aspect.
    pub sun_ascendant_points: i64,
    /// Points for a Moon-Ascendant aspect.
    pub moon_ascendant_points: i64,
    /// Points for a Venus-Mars aspect.
    pub venus_mars_points: i64,
    /// Accepted aspect names when major-only filtering is enabled.
    pub major_aspects: HashSet<String>,
    /// Ordered, half-open score bands. The first matching threshold wins.
    pub score_mapping: Vec<(String, f64)>,
}
impl Default for RelationshipScoreSettings {
    fn default() -> Self {
        Self {
            destiny_sign_points: i64::from(super::DESTINY_SIGN_POINTS),
            high_precision_orbit_threshold: super::HIGH_PRECISION_ORBIT_THRESHOLD,
            major_points_high_precision: i64::from(super::MAJOR_ASPECT_POINTS_HIGH_PRECISION),
            major_points_standard: i64::from(super::MAJOR_ASPECT_POINTS_STANDARD),
            minor_points: i64::from(super::MINOR_ASPECT_POINTS),
            sun_ascendant_points: i64::from(super::SUN_ASCENDANT_ASPECT_POINTS),
            moon_ascendant_points: i64::from(super::MOON_ASCENDANT_ASPECT_POINTS),
            venus_mars_points: i64::from(super::VENUS_MARS_ASPECT_POINTS),
            major_aspects: super::MAJOR_ASPECTS.into_iter().map(String::from).collect(),
            score_mapping: [
                ("Minimal", 5.0),
                ("Medium", 10.0),
                ("Important", 15.0),
                ("Very Important", 20.0),
                ("Exceptional", 30.0),
                ("Rare Exceptional", f64::INFINITY),
            ]
            .into_iter()
            .map(|(name, threshold)| (name.into(), threshold))
            .collect(),
        }
    }
}

/// Built-in scoring constants shared by every call that supplies none.
static BUILT_IN_SETTINGS: LazyLock<RelationshipScoreSettings> =
    LazyLock::new(RelationshipScoreSettings::default);

/// Typed logging arguments produced in scoring order, without formatting a log.
#[derive(Debug, Clone, Copy)]
pub enum RelationshipScoreEvent {
    /// A shared Sun quality contributed to the score.
    Destiny {
        /// Points added by this rule.
        points: i64,
        /// Accumulated score after this rule.
        total: i64,
    },
    /// An aspect contributed to the score.
    Aspect {
        /// Index of the completed score's contributing aspect.
        index: usize,
        /// Points added by this rule.
        points: i64,
        /// Accumulated score after this rule.
        total: i64,
        /// Number of contributing aspects after this rule.
        count: usize,
    },
}

pub(super) fn initialize<'a>(
    first: impl Into<SubjectRef<'a>>,
    second: impl Into<SubjectRef<'a>>,
    major: bool,
    axis: Option<f64>,
) -> Result<Vec<Aspect>> {
    let active = crate::configuration::settings::DISCEPOLO_SCORE_ACTIVE_ASPECTS
        .iter()
        .map(ActiveAspectConfig::from)
        .collect::<Vec<_>>();
    initialize_with_aspects(first, second, major, axis, &active)
}
pub(super) fn initialize_with_aspects<'a>(
    first: impl Into<SubjectRef<'a>>,
    second: impl Into<SubjectRef<'a>>,
    _major: bool,
    axis: Option<f64>,
    active: &[ActiveAspectConfig],
) -> Result<Vec<Aspect>> {
    let (first, second) = (first.into(), second.into());
    crate::analysis::aspects::require_same_frame(first, second)?;
    let options = AspectOptions {
        active_aspects: Some(active.to_vec()),
        axis_orb_limit: axis,
        ..AspectOptions::default()
    };
    Ok(dual_chart_aspects_ref(first, second, &options, true, true)?.aspects)
}

pub(super) fn initialize_with_diagnostics<'a>(
    first: impl Into<SubjectRef<'a>>,
    second: impl Into<SubjectRef<'a>>,
    axis: Option<f64>,
    active: &[ActiveAspectConfig],
    diagnostics: &dyn Fn(crate::analysis::aspects::AspectDiagnostic) -> Result<()>,
) -> Result<Vec<Aspect>> {
    let (first, second) = (first.into(), second.into());
    crate::analysis::aspects::require_same_frame(first, second)?;
    let options = AspectOptions {
        active_aspects: Some(active.to_vec()),
        axis_orb_limit: axis,
        ..Default::default()
    };
    Ok(
        crate::analysis::aspects::dual_chart_aspects_ref_with_diagnostics(
            first,
            second,
            &options,
            true,
            true,
            diagnostics,
        )?
        .aspects,
    )
}

/// Prepare the same synastry using captured typed settings and geometry.
pub(super) fn initialize_with_services<'a>(
    first: SubjectRef<'a>,
    second: SubjectRef<'a>,
    axis: Option<f64>,
    active: &[ActiveAspectConfig],
    settings: &crate::analysis::aspects::AspectRuntimeSettings,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
    diagnostics: &dyn Fn(crate::analysis::aspects::AspectDiagnostic) -> Result<()>,
) -> Result<Vec<Aspect>> {
    crate::analysis::aspects::require_same_frame(first, second)?;
    let options = AspectOptions {
        active_aspects: Some(active.to_vec()),
        axis_orb_limit: axis,
        ..Default::default()
    };
    let mut score_settings = settings.clone();
    // The score uses its own orb defaults. The chart's orb table applies to
    // the primary chart aspects.
    score_settings.orb_point_order = None;
    Ok(crate::analysis::aspects::dual_chart_aspects_with_settings(
        first,
        second,
        &options,
        crate::analysis::aspects::FixedAspectSubjects {
            first: true,
            second: true,
        },
        &score_settings,
        geometry,
        Some(diagnostics),
    )?
    .aspects)
}

fn failure(message: &str) -> KerykeionError {
    KerykeionError::InvalidConfiguration(message.into())
}
fn add(total: &mut i64, points: i64) -> Result<()> {
    *total = total
        .checked_add(points)
        .ok_or_else(|| failure("relationship score exceeds i64 capacity"))?;
    Ok(())
}
fn pair(aspect: &Aspect, first: &str, second: &str) -> bool {
    (aspect.p1_name == first && aspect.p2_name == second)
        || (aspect.p1_name == second && aspect.p2_name == first)
}
fn selected_rule(
    aspect: &Aspect,
    kind: u8,
    settings: &RelationshipScoreSettings,
) -> Option<(&'static str, String, i64)> {
    let sun_major = matches!(
        aspect.aspect.as_str(),
        "conjunction" | "opposition" | "square"
    );
    let selected = match kind {
        3 => pair(aspect, "Sun", "Sun") && sun_major,
        4 => pair(aspect, "Sun", "Moon") && aspect.aspect == "conjunction",
        5 => pair(aspect, "Sun", "Sun") && !sun_major,
        6 => pair(aspect, "Sun", "Moon") && aspect.aspect != "conjunction",
        7 => pair(aspect, "Sun", "Ascendant"),
        8 => pair(aspect, "Moon", "Ascendant"),
        9 => pair(aspect, "Venus", "Mars"),
        _ => false,
    };
    if !selected {
        return None;
    }
    let precise = aspect.orbit <= settings.high_precision_orbit_threshold;
    let precision = if precise {
        "high precision (≤2°)"
    } else {
        "standard"
    };
    let major_points = if precise {
        settings.major_points_high_precision
    } else {
        settings.major_points_standard
    };
    Some(match kind {
        3 => (
            "sun_sun_major",
            format!("Sun-Sun {} ({precision})", aspect.aspect),
            major_points,
        ),
        4 => (
            "sun_moon_conjunction",
            format!("Sun-Moon conjunction ({precision})"),
            major_points,
        ),
        5 => (
            "sun_sun_minor",
            format!("Sun-Sun {}", aspect.aspect),
            settings.minor_points,
        ),
        6 => (
            "sun_moon_other",
            format!("Sun-Moon {}", aspect.aspect),
            settings.minor_points,
        ),
        7 => (
            "sun_ascendant",
            format!("Sun-Ascendant {}", aspect.aspect),
            settings.sun_ascendant_points,
        ),
        8 => (
            "moon_ascendant",
            format!("Moon-Ascendant {}", aspect.aspect),
            settings.moon_ascendant_points,
        ),
        9 => (
            "venus_mars",
            format!("Venus-Mars {}", aspect.aspect),
            settings.venus_mars_points,
        ),
        _ => return None,
    })
}
fn append_rule(
    score: &mut i64,
    aspects: &mut Vec<RelationshipScoreAspect>,
    breakdown: &mut Vec<ScoreBreakdownItem>,
    aspect: &Aspect,
    kind: u8,
    only_major: bool,
    settings: &RelationshipScoreSettings,
) -> Result<Option<i64>> {
    let Some((rule, description, points)) = selected_rule(aspect, kind, settings) else {
        return Ok(None);
    };
    if only_major && !settings.major_aspects.contains(&aspect.aspect) {
        return Ok(None);
    }
    add(score, points)?;
    aspects.push(RelationshipScoreAspect {
        p1_name: aspect.p1_name.clone(),
        p2_name: aspect.p2_name.clone(),
        aspect: aspect.aspect.clone(),
        orbit: aspect.orbit,
    });
    breakdown.push(ScoreBreakdownItem {
        rule: rule.into(),
        description,
        points,
        details: Some(format!(
            "{}-{} {} (orbit: {:.2}°)",
            aspect.p1_name, aspect.p2_name, aspect.aspect, aspect.orbit
        )),
    });
    Ok(Some(points))
}
fn band<T>(score: i64, mut mapping: impl Iterator<Item = (T, f64)>, fallback: T) -> T {
    mapping
        .find(|(_, threshold)| (score as f64) < *threshold)
        .map_or(fallback, |(name, _)| name)
}
fn selected_description(score: i64, settings: &RelationshipScoreSettings) -> &str {
    band(
        score,
        settings
            .score_mapping
            .iter()
            .map(|(name, threshold)| (name.as_str(), *threshold)),
        "Minimal",
    )
}
pub(super) fn description(score: i32) -> RelationshipScoreDescription {
    use RelationshipScoreDescription::*;
    band(
        i64::from(score),
        [
            (Minimal, 5.0),
            (Medium, 10.0),
            (Important, 15.0),
            (VeryImportant, 20.0),
            (Exceptional, 30.0),
            (RareExceptional, f64::INFINITY),
        ]
        .into_iter(),
        Minimal,
    )
}
pub(super) fn score(factory: &RelationshipScoreFactoryV1<'_>) -> Result<RelationshipScore> {
    score_fields(
        factory.first_subject,
        factory.second_subject,
        factory.use_only_major_aspects,
        &factory.synastry_aspects,
    )
}
pub(super) fn score_fields<'a>(
    first: impl Into<SubjectRef<'a>>,
    second: impl Into<SubjectRef<'a>>,
    major: bool,
    aspects: &[Aspect],
) -> Result<RelationshipScore> {
    calculate(
        first.into(),
        second.into(),
        major,
        aspects,
        &BUILT_IN_SETTINGS,
        None,
        None,
    )
}
pub(super) fn score_with_settings<'a>(
    first: impl Into<SubjectRef<'a>>,
    second: impl Into<SubjectRef<'a>>,
    major: bool,
    aspects: &[Aspect],
    settings: &RelationshipScoreSettings,
    validate: Option<&RelationshipScoreModelValidator<'_>>,
) -> Result<(RelationshipScore, Vec<RelationshipScoreEvent>)> {
    let mut events = Vec::new();
    let result = calculate(
        first.into(),
        second.into(),
        major,
        aspects,
        settings,
        Some(&mut events),
        validate,
    )?;
    Ok((result, events))
}
impl ScoreBody {
    pub(super) fn for_model(
        self,
        settings: &RelationshipScoreSettings,
    ) -> RelationshipScoreModelFields<'_> {
        let score_description = selected_description(self.score_value, settings);
        RelationshipScoreModelFields {
            body: self,
            score_description,
        }
    }

    pub(super) fn describe(
        self,
        settings: &RelationshipScoreSettings,
        validate: Option<&RelationshipScoreModelValidator<'_>>,
    ) -> Result<RelationshipScoreFields> {
        let name = selected_description(self.score_value, settings);
        let score_description = match serde_json::from_value(serde_json::Value::String(name.into()))
        {
            Ok(description) => description,
            Err(error) => {
                if let Some(validate) = validate {
                    validate(&RelationshipScoreModelFields {
                        body: self,
                        score_description: name,
                    })?;
                }
                return Err(failure(&error.to_string()));
            }
        };
        Ok(RelationshipScoreFields {
            score_value: self.score_value,
            score_description,
            is_destiny_sign: self.is_destiny_sign,
            aspects: self.aspects,
            score_breakdown: self.score_breakdown,
        })
    }
}

pub(super) fn score_from_suns(
    first_sun: Option<RelationshipSunInput>,
    second_sun: Option<RelationshipSunInput>,
    major: bool,
    aspects: &[Aspect],
    settings: &RelationshipScoreSettings,
) -> Result<(ScoreBody, Vec<RelationshipScoreEvent>)> {
    let mut events = Vec::new();
    let fields = calculate_body(
        first_sun,
        second_sun,
        major,
        aspects,
        settings,
        Some(&mut events),
    )?;
    Ok((fields, events))
}
fn calculate(
    first: SubjectRef<'_>,
    second: SubjectRef<'_>,
    major: bool,
    source_aspects: &[Aspect],
    settings: &RelationshipScoreSettings,
    events: Option<&mut Vec<RelationshipScoreEvent>>,
    validate: Option<&RelationshipScoreModelValidator<'_>>,
) -> Result<RelationshipScore> {
    let fields = calculate_body(
        first
            .point(crate::foundation::points::AstrologicalPoint::Sun)
            .map(RelationshipSunInput::from),
        second
            .point(crate::foundation::points::AstrologicalPoint::Sun)
            .map(RelationshipSunInput::from),
        major,
        source_aspects,
        settings,
        events,
    )?;
    let (Some(first), Some(second)) = (first.dated(), second.dated()) else {
        return Err(failure(
            "relationship score subjects must be AstrologicalSubjectModel",
        ));
    };
    let fields = fields.describe(settings, validate)?;
    // A subject is several KiB inline: copy each one straight into the result.
    let mut subjects = Vec::with_capacity(2);
    subjects.extend([first, second].into_iter().cloned());
    Ok(fields.with_subjects(subjects))
}
fn calculate_body(
    first_sun: Option<RelationshipSunInput>,
    second_sun: Option<RelationshipSunInput>,
    major: bool,
    source_aspects: &[Aspect],
    settings: &RelationshipScoreSettings,
    mut events: Option<&mut Vec<RelationshipScoreEvent>>,
) -> Result<ScoreBody> {
    let (Some(first_sun), Some(second_sun)) = (first_sun, second_sun) else {
        return Err(failure(
            "RelationshipScoreFactory requires both subjects to include the Sun in their active_points.",
        ));
    };
    let (mut score, mut aspects, mut breakdown) = (0, Vec::new(), Vec::new());
    let destiny = first_sun.quality == second_sun.quality;
    if destiny {
        add(&mut score, settings.destiny_sign_points)?;
        breakdown.push(ScoreBreakdownItem {
            rule: "destiny_sign".into(),
            description: format!("Both Sun signs share {:?} quality", first_sun.quality),
            points: settings.destiny_sign_points,
            details: Some(format!(
                "{} - {}",
                first_sun.sign.code(),
                second_sun.sign.code()
            )),
        });
        if let Some(events) = &mut events {
            events.push(RelationshipScoreEvent::Destiny {
                points: settings.destiny_sign_points,
                total: score,
            });
        }
    }
    for aspect in source_aspects {
        for kind in [3, 4, 6, 5, 7, 8, 9] {
            if let Some(points) = append_rule(
                &mut score,
                &mut aspects,
                &mut breakdown,
                aspect,
                kind,
                major,
                settings,
            )? && let Some(events) = &mut events
            {
                events.push(RelationshipScoreEvent::Aspect {
                    index: aspects.len() - 1,
                    points,
                    total: score,
                    count: aspects.len(),
                });
            }
        }
    }
    Ok(ScoreBody {
        score_value: score,
        is_destiny_sign: destiny,
        aspects,
        score_breakdown: breakdown,
    })
}
#[cfg(test)]
pub(super) fn evaluate(state: &mut super::ScoringState<'_>, aspect: &Aspect, kind: u8) {
    let mut score = i64::from(*state.score_value);
    append_rule(
        &mut score,
        state.aspects,
        state.breakdown,
        aspect,
        kind,
        state.use_only_major_aspects,
        &BUILT_IN_SETTINGS,
    )
    .unwrap();
    *state.score_value = i32::try_from(score).unwrap();
}
