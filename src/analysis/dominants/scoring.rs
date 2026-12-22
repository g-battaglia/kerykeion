//! Typed scoring, ranking and assembly shared by every dominant strategy.

use super::{
    ALMUTEN_DAY_RULER_BONUS, ALMUTEN_HOUSE_PLACEMENT_POINTS, ALMUTEN_TIEBREAK_ORDER, ANGLE_NAMES,
    ANGLE_WEIGHTS, ANGULARITY_MAX_POINTS, ANGULARITY_ORB, ASC_SIGN_BONUS, ASPECT_BASE_POINTS,
    ASPECT_STRENGTH, ASPECT_TO_ANGLE_MULTIPLIER, BreakdownItem, CLASSICAL_PLANETS, Category,
    ChartPoint, DIGNITY_BONUS, DOMINANT_ASPECTS, DOMINANT_HOUSE_COUNT, DOMINANT_SIGN_COUNT,
    DominantBreakdownItem, DominantMethod, DominantScore, Dominants, DominantsConfig,
    EASTERN_HOUSES, ESSENTIAL_DIGNITY_POINTS, Element, HOUSE_CUSP_FIELDS, HouseName,
    PLANET_SPEED_TIER, PLANET_SPEED_TIER_DEFAULT, QUADRANT_NAMES, Quality, RULER_BONUS_ASC,
    RULER_BONUS_MC, RULER_BONUS_MOON_SIGN, RULER_BONUS_SUN_SIGN, Result, Sign, Subject, SyzygyInfo,
    WEEKDAY_RULERS, ZodiacPosition, angle_degrees, category_winner, element_name,
    modern_ruler_data, part_of_fortune_degree, quality_name, round_4, scoring_planets,
    subject_point, zodiac_breakdown,
};
use super::{ELEMENT_LOWER_TO_TITLE, POLARITY_BY_ELEMENT, QUALITY_LOWER_TO_TITLE};
use chrono::{Datelike, Weekday};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Dominant weights and lookup tables, with the built-in schools' defaults.
///
/// Longitudes and orbs are in degrees. Scores are application weights.
#[derive(Debug, Clone)]
pub struct DominantsSettings {
    /// Maximum angular separation contributing to angularity.
    pub angularity_orb: f64,
    /// Score at exact conjunction with the Ascendant.
    pub angularity_max_points: f64,
    /// Ordered angle names and their relative weights.
    pub angle_weights: Vec<(String, f64)>,
    /// Base scale of aspect contributions.
    pub aspect_base_points: f64,
    /// Multiplier for an aspect to a chart angle.
    pub aspect_to_angle_multiplier: f64,
    /// Aspect type weights keyed by exact angle.
    pub aspect_strength: HashMap<i32, f64>,
    /// Aspects admitted to the existing aspect engine.
    pub aspects: Vec<crate::analysis::aspects::ActiveAspectConfig>,
    /// Orb denominators keyed by aspect name.
    pub aspect_orbs: HashMap<String, f64>,
    /// Static body speed-tier weights.
    pub speed_tiers: HashMap<String, f64>,
    /// Tier used for a body absent from the table.
    pub default_speed_tier: f64,
    /// Mild dignity weights, including additive debilities.
    pub dignity_bonus: HashMap<String, f64>,
    /// Modern rulership table, in sign insertion order.
    pub modern_rulers: Vec<(String, Vec<String>)>,
    /// Ascendant, MC, Sun and Moon sign ruler bonuses.
    pub ruler_bonuses: [f64; 4],
    /// Number of dominant signs selected from positive scores.
    pub sign_count: usize,
    /// Number of dominant houses selected from positive scores.
    pub house_count: usize,
    /// Flat rising-sign contribution.
    pub asc_sign_bonus: f64,
    /// Element-to-polarity names.
    pub polarity: HashMap<String, String>,
    /// Lowercase distribution element names to public names.
    pub element_names: HashMap<String, String>,
    /// Lowercase distribution modality names to public names.
    pub quality_names: HashMap<String, String>,
    /// Candidate classical planets, in tally insertion order.
    pub classical_planets: Vec<String>,
    /// Final priority for equal Almuten totals and subtotals.
    pub almuten_order: Vec<String>,
    /// Essential dignity weights in tally order.
    pub essential_points: Vec<(String, f64)>,
    /// Optional accidental weights by house number.
    pub house_points: HashMap<u8, f64>,
    /// Planetary day rulers, Sunday first.
    pub weekday_rulers: Vec<String>,
    /// Optional planetary-day bonus.
    pub day_ruler_bonus: f64,
}

impl Default for DominantsSettings {
    fn default() -> Self {
        let pairs = |v: &[(&str, f64)]| {
            v.iter()
                .map(|(k, v)| (k.to_string(), *v))
                .collect::<HashMap<_, _>>()
        };
        Self {
            angularity_orb: ANGULARITY_ORB,
            angularity_max_points: ANGULARITY_MAX_POINTS,
            angle_weights: ANGLE_WEIGHTS
                .iter()
                .map(|(k, v)| (k.to_string(), *v))
                .collect(),
            aspect_base_points: ASPECT_BASE_POINTS,
            aspect_to_angle_multiplier: ASPECT_TO_ANGLE_MULTIPLIER,
            aspect_strength: ASPECT_STRENGTH.into_iter().collect(),
            aspects: DOMINANT_ASPECTS
                .iter()
                .map(|(name, orb)| crate::analysis::aspects::ActiveAspectConfig {
                    name: name.to_string(),
                    orb: *orb,
                })
                .collect(),
            aspect_orbs: pairs(&DOMINANT_ASPECTS),
            speed_tiers: pairs(&PLANET_SPEED_TIER),
            default_speed_tier: PLANET_SPEED_TIER_DEFAULT,
            dignity_bonus: pairs(&DIGNITY_BONUS),
            modern_rulers: Sign::ORDERED
                .into_iter()
                .map(|s| {
                    (
                        s.code().to_string(),
                        modern_ruler_data(s).iter().map(|p| p.to_string()).collect(),
                    )
                })
                .collect(),
            ruler_bonuses: [
                RULER_BONUS_ASC,
                RULER_BONUS_MC,
                RULER_BONUS_SUN_SIGN,
                RULER_BONUS_MOON_SIGN,
            ],
            sign_count: DOMINANT_SIGN_COUNT,
            house_count: DOMINANT_HOUSE_COUNT,
            asc_sign_bonus: ASC_SIGN_BONUS,
            polarity: POLARITY_BY_ELEMENT
                .into_iter()
                .map(|(a, b)| (a.into(), b.into()))
                .collect(),
            element_names: ELEMENT_LOWER_TO_TITLE
                .into_iter()
                .map(|(a, b)| (a.into(), b.into()))
                .collect(),
            quality_names: QUALITY_LOWER_TO_TITLE
                .into_iter()
                .map(|(a, b)| (a.into(), b.into()))
                .collect(),
            classical_planets: CLASSICAL_PLANETS.iter().map(|s| s.to_string()).collect(),
            almuten_order: ALMUTEN_TIEBREAK_ORDER
                .iter()
                .map(|s| s.to_string())
                .collect(),
            essential_points: ESSENTIAL_DIGNITY_POINTS
                .iter()
                .map(|(k, v)| (k.to_string(), *v))
                .collect(),
            house_points: ALMUTEN_HOUSE_PLACEMENT_POINTS.into_iter().collect(),
            weekday_rulers: WEEKDAY_RULERS.iter().map(|s| s.to_string()).collect(),
            day_ruler_bonus: ALMUTEN_DAY_RULER_BONUS,
        }
    }
}

fn score_error(message: impl Into<String>) -> crate::foundation::error::KerykeionError {
    crate::foundation::error::KerykeionError::InvalidConfiguration(message.into())
}
fn add(scores: &mut Vec<(String, f64)>, name: &str, value: f64) {
    if let Some((_, total)) = scores.iter_mut().find(|(key, _)| key == name) {
        *total += value;
    } else {
        scores.push((name.into(), value));
    }
}
fn value(scores: &[(String, f64)], name: &str) -> f64 {
    scores
        .iter()
        .find(|(key, _)| key == name)
        .map_or(0.0, |(_, v)| *v)
}
fn rulers<'a>(settings: &'a DominantsSettings, sign: &str) -> &'a [String] {
    settings
        .modern_rulers
        .iter()
        .find(|(key, _)| key == sign)
        .map_or(&[], |(_, v)| v.as_slice())
}
fn top(scores: &[(String, f64)], count: usize, positive: bool) -> HashSet<String> {
    let mut entries = scores
        .iter()
        .filter(|(_, v)| !positive || *v > 0.0)
        .collect::<Vec<_>>();
    entries.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    entries
        .into_iter()
        .take(count)
        .map(|(name, _)| name.clone())
        .collect()
}
fn category(scores: Vec<(String, f64)>, count: usize, positive: bool) -> Category {
    let dominant = top(&scores, count, positive);
    Category {
        scores,
        dominant,
        tiebreak_order: None,
    }
}
fn audit(
    breakdown: &mut Vec<BreakdownItem>,
    include: bool,
    category: &str,
    target: &str,
    rule: &str,
    points: f64,
    detail: Option<String>,
) {
    if include {
        breakdown.push(BreakdownItem {
            category: category.into(),
            target: target.into(),
            rule: rule.into(),
            points,
            detail,
        });
    }
}

pub(super) fn rank_category(category: &Category) -> Result<Vec<DominantScore>> {
    if category.scores.iter().any(|(_, score)| !score.is_finite()) {
        return Err(score_error("cannot convert float NaN to integer"));
    }
    let mut ordered = category.scores.iter().collect::<Vec<_>>();
    let order = category.tiebreak_order.as_deref().unwrap_or(&[]);
    let ranks = order
        .iter()
        .enumerate()
        .map(|(i, name)| (name, i))
        .collect::<HashMap<_, _>>();
    ordered.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                ranks
                    .get(&a.0)
                    .copied()
                    .unwrap_or(order.len())
                    .cmp(&ranks.get(&b.0).copied().unwrap_or(order.len()))
            })
            .then_with(|| a.0.cmp(&b.0))
    });
    let clamped = category
        .scores
        .iter()
        .map(|(name, score)| (name.as_str(), if *score > 0.0 { *score } else { 0.0 }))
        .collect::<Vec<_>>();
    let percentages = crate::subjects::chart_data::distribute_percentages_to_100(&clamped)?;
    ordered
        .into_iter()
        .enumerate()
        .map(|(index, (name, score))| {
            Ok(DominantScore {
                name: name.clone(),
                score: round_4(*score),
                percentage: percentages.get(name).copied().unwrap_or(0) as f64,
                rank: i64::try_from(index + 1)
                    .map_err(|_| score_error("dominant rank exceeds i64"))?,
                is_dominant: category.dominant.contains(name),
            })
        })
        .collect()
}

pub(super) fn build_model(
    name: &str,
    method: Option<DominantMethod>,
    categories: &HashMap<String, Category>,
    breakdown: &[BreakdownItem],
) -> Result<Dominants> {
    let mut ranked = HashMap::new();
    for name in [
        "planets",
        "signs",
        "elements",
        "qualities",
        "houses",
        "polarities",
        "hemispheres",
        "quadrants",
    ] {
        ranked.insert(
            name,
            categories
                .get(name)
                .map(rank_category)
                .transpose()?
                .unwrap_or_default(),
        );
    }
    let winner = |name: &str| category_winner(&ranked[name]);
    let dominant_sign = winner("signs");
    let dominant_element = winner("elements");
    let dominant_quality = winner("qualities");
    let dominant_house = winner("houses");
    if let Some(v) = &dominant_sign {
        serde_json::from_value::<Sign>(serde_json::Value::String(v.clone()))
            .map_err(|_| score_error(format!("Invalid dominant_sign literal: {v:?}")))?;
    }
    if let Some(v) = &dominant_element {
        serde_json::from_value::<Element>(serde_json::Value::String(v.clone()))
            .map_err(|_| score_error(format!("Invalid dominant_element literal: {v:?}")))?;
    }
    if let Some(v) = &dominant_quality {
        serde_json::from_value::<Quality>(serde_json::Value::String(v.clone()))
            .map_err(|_| score_error(format!("Invalid dominant_quality literal: {v:?}")))?;
    }
    if let Some(v) = &dominant_house {
        serde_json::from_value::<HouseName>(serde_json::Value::String(v.clone()))
            .map_err(|_| score_error(format!("Invalid dominant_house literal: {v:?}")))?;
    }
    let dominant_planet = winner("planets");
    let mut take = |name| ranked.remove(name).unwrap_or_default();
    Ok(Dominants {
        strategy_name: name.into(),
        method,
        planets: take("planets"),
        signs: take("signs"),
        elements: take("elements"),
        qualities: take("qualities"),
        houses: take("houses"),
        polarities: take("polarities"),
        hemispheres: take("hemispheres"),
        quadrants: take("quadrants"),
        dominant_planet,
        dominant_sign,
        dominant_element,
        dominant_quality,
        dominant_house,
        score_breakdown: breakdown
            .iter()
            .map(|b| DominantBreakdownItem {
                category: b.category.clone(),
                target: b.target.clone(),
                rule: b.rule.clone(),
                points: round_4(b.points),
                detail: b.detail.clone(),
            })
            .collect(),
    })
}
pub(super) fn build_json_categories(
    name: &str,
    method: Option<DominantMethod>,
    categories: &BTreeMap<String, serde_json::Value>,
    breakdown: &[BreakdownItem],
) -> Result<Dominants> {
    if let Some((_, value)) = categories.iter().find(|(name, _)| {
        [
            "planets",
            "signs",
            "elements",
            "qualities",
            "houses",
            "polarities",
            "hemispheres",
            "quadrants",
        ]
        .contains(&name.as_str())
    }) {
        let kind = match value {
            serde_json::Value::Null => "NoneType",
            serde_json::Value::Bool(_) => "bool",
            serde_json::Value::Number(n) => {
                if n.is_i64() || n.is_u64() {
                    "int"
                } else {
                    "float"
                }
            }
            serde_json::Value::String(_) => "str",
            serde_json::Value::Array(_) => "list",
            serde_json::Value::Object(_) => "dict",
        };
        return Err(crate::foundation::error::KerykeionError::InternalError(
            format!("'{kind}' object has no attribute 'scores'"),
        ));
    }
    build_model(name, method, &HashMap::new(), breakdown)
}
pub(super) fn modern_separation(a: f64, b: f64) -> f64 {
    let d = (a - b).abs() % 360.0;
    d.min(360.0 - d)
}
#[cfg(test)]
pub(super) fn modern_top(scores: &[(String, f64)], count: usize) -> HashSet<String> {
    top(scores, count, true)
}
#[cfg(test)]
pub(super) fn elemental_top(scores: &[(String, f64)], count: usize) -> HashSet<String> {
    top(scores, count, false)
}

fn angularity(
    planets: &[&ChartPoint],
    angles: &[Option<f64>; 4],
    settings: &DominantsSettings,
    breakdown: &mut Vec<BreakdownItem>,
    include: bool,
) -> HashMap<String, f64> {
    let mut scores = HashMap::new();
    for point in planets {
        let mut total = 0.0;
        for (index, name) in ANGLE_NAMES.iter().enumerate() {
            let Some(degree) = angles[index] else {
                continue;
            };
            let separation = modern_separation(point.abs_pos, degree);
            if separation > settings.angularity_orb {
                continue;
            }
            let falloff = (settings.angularity_orb - separation) / settings.angularity_orb;
            let weight = settings
                .angle_weights
                .iter()
                .find(|(key, _)| key == name)
                .map_or(0.0, |(_, v)| *v);
            let contribution = settings.angularity_max_points * weight * falloff;
            total += contribution;
            audit(
                breakdown,
                include && contribution > 0.0,
                "angularity",
                &point.name,
                &format!("near {name}"),
                contribution,
                Some(format!("orb {separation:.1}°")),
            );
        }
        scores.insert(point.name.clone(), total);
    }
    scores
}
#[cfg(test)]
pub(super) fn modern_angularity(
    planets: &[&ChartPoint],
    angles: &[Option<f64>; 4],
    breakdown: &mut Vec<BreakdownItem>,
    include: bool,
) -> HashMap<String, f64> {
    angularity(
        planets,
        angles,
        &DominantsSettings::default(),
        breakdown,
        include,
    )
}
fn dignity(
    subject: &Subject,
    planets: &[&ChartPoint],
    settings: &DominantsSettings,
    breakdown: &mut Vec<BreakdownItem>,
    include: bool,
) -> Result<HashMap<String, f64>> {
    let mut scores = HashMap::new();
    let day = crate::foundation::utilities::resolve_sect_is_diurnal(subject.is_diurnal);
    for point in planets {
        let result = crate::analysis::dignities::calculate_for_point(
            &point.name,
            point.sign,
            point.element,
            point.position,
            day,
        )?;
        let Some(label) = result.dignity else {
            scores.insert(point.name.clone(), 0.0);
            continue;
        };
        let mut components = Vec::new();
        if !["Detriment", "Fall"].contains(&label) {
            let v = *settings.dignity_bonus.get(label).unwrap_or(&0.0);
            if v != 0.0 {
                components.push((label, v));
            }
        }
        if crate::analysis::dignities::detriment_rulers(point.sign.code())
            .contains(&point.name.as_str())
        {
            components.push((
                "Detriment",
                *settings.dignity_bonus.get("Detriment").unwrap_or(&0.0),
            ));
        }
        if crate::analysis::dignities::fall_planet(point.sign.code()) == Some(point.name.as_str()) {
            components.push(("Fall", *settings.dignity_bonus.get("Fall").unwrap_or(&0.0)));
        }
        scores.insert(point.name.clone(), components.iter().map(|(_, v)| v).sum());
        for (label, v) in components {
            audit(
                breakdown,
                include,
                "dignity",
                &point.name,
                label,
                v,
                Some(point.sign.code().into()),
            );
        }
    }
    Ok(scores)
}
#[cfg(test)]
pub(super) fn modern_dignity(
    subject: &Subject,
    planets: &[&ChartPoint],
    breakdown: &mut Vec<BreakdownItem>,
    include: bool,
) -> Result<HashMap<String, f64>> {
    dignity(
        subject,
        planets,
        &DominantsSettings::default(),
        breakdown,
        include,
    )
}
fn rulership(
    subject: &Subject,
    names: &[String],
    settings: &DominantsSettings,
    breakdown: &mut Vec<BreakdownItem>,
    include: bool,
) -> HashMap<String, f64> {
    let mut scores = names
        .iter()
        .map(|n| (n.clone(), 0.0))
        .collect::<HashMap<_, _>>();
    let points = [
        subject.ascendant.as_ref(),
        subject.medium_coeli.as_ref(),
        subject.sun.as_ref(),
        subject.moon.as_ref(),
    ];
    for (i, point) in points.into_iter().enumerate() {
        let Some(point) = point else { continue };
        for ruler in rulers(settings, point.sign.code()) {
            if let Some(score) = scores.get_mut(ruler) {
                *score += settings.ruler_bonuses[i];
                audit(
                    breakdown,
                    include,
                    "rulership",
                    ruler,
                    [
                        "ruler of Ascendant",
                        "ruler of MC",
                        "ruler of Sun sign",
                        "ruler of Moon sign",
                    ][i],
                    settings.ruler_bonuses[i],
                    Some(point.sign.code().into()),
                );
            }
        }
    }
    scores
}
#[cfg(test)]
pub(super) fn modern_rulership(
    subject: &Subject,
    names: &[String],
    breakdown: &mut Vec<BreakdownItem>,
    include: bool,
) -> HashMap<String, f64> {
    rulership(
        subject,
        names,
        &DominantsSettings::default(),
        breakdown,
        include,
    )
}
fn activity(
    subject: &Subject,
    names: &[String],
    settings: &DominantsSettings,
    breakdown: &mut Vec<BreakdownItem>,
    include: bool,
) -> Result<HashMap<String, f64>> {
    let mut scores = names
        .iter()
        .map(|n| (n.clone(), 0.0))
        .collect::<HashMap<_, _>>();
    let mut requested = names.to_vec();
    requested.extend(ANGLE_NAMES.iter().map(|s| s.to_string()));
    let mut widened = subject.clone();
    for name in &requested {
        let p = name.parse()?;
        if !widened.active_points.contains(&p) {
            widened.active_points.push(p);
        }
    }
    let options = crate::analysis::aspects::AspectOptions {
        active_points: Some(requested.clone()),
        active_aspects: Some(settings.aspects.clone()),
        ..Default::default()
    };
    for aspect in crate::analysis::aspects::single_chart_aspects(&widened, &options)?.aspects {
        let weight = *settings
            .aspect_strength
            .get(
                &i32::try_from(aspect.aspect_degrees)
                    .map_err(|_| score_error("aspect angle exceeds i32"))?,
            )
            .unwrap_or(&0.0);
        let limit = *settings.aspect_orbs.get(&aspect.aspect).unwrap_or(&0.0);
        if weight <= 0.0 || limit == 0.0 {
            continue;
        }
        let orb = (1.0 - aspect.orbit.abs() / limit).max(0.0);
        if orb <= 0.0 {
            continue;
        }
        for (primary, partner) in [
            (&aspect.p1_name, &aspect.p2_name),
            (&aspect.p2_name, &aspect.p1_name),
        ] {
            if let Some(score) = scores.get_mut(primary) {
                let tier = |name: &str| {
                    *settings
                        .speed_tiers
                        .get(name)
                        .unwrap_or(&settings.default_speed_tier)
                };
                let pair = (tier(primary) + tier(partner)) / 2.0;
                let angle = if ANGLE_NAMES.contains(&partner.as_str()) {
                    settings.aspect_to_angle_multiplier
                } else {
                    1.0
                };
                let contribution = settings.aspect_base_points * weight * orb * pair * angle;
                *score += contribution;
                audit(
                    breakdown,
                    include && contribution > 0.0,
                    "aspect",
                    primary,
                    &format!("{} {partner}", aspect.aspect),
                    contribution,
                    Some(format!("orb {:.1}°", aspect.orbit.abs())),
                );
            }
        }
    }
    Ok(scores)
}
fn derived(
    subject: &Subject,
    planets: &[&ChartPoint],
    totals: &[(String, f64)],
    dominants: &HashSet<String>,
    settings: &DominantsSettings,
    houses: bool,
) -> Category {
    let mut scores = Vec::new();
    for point in planets {
        let total = value(totals, &point.name);
        if houses {
            if let Some(h) = point.house {
                add(&mut scores, h.as_str(), total)
            }
        } else if total > 0.0 {
            add(&mut scores, point.sign.code(), total)
        }
    }
    if houses {
        for field in HOUSE_CUSP_FIELDS {
            if let Some(cusp) = subject_point(subject, field) {
                for ruler in rulers(settings, cusp.sign.code()) {
                    if dominants.contains(ruler) {
                        add(&mut scores, &cusp.name, value(totals, ruler) * 0.5);
                    }
                }
            }
        }
    } else {
        if let Some(asc) = &subject.ascendant {
            add(&mut scores, asc.sign.code(), settings.asc_sign_bonus)
        }
        for planet in dominants {
            for (sign, rulers) in &settings.modern_rulers {
                for ruler in rulers {
                    if ruler == planet {
                        add(&mut scores, sign, value(totals, planet));
                    }
                }
            }
        }
    }
    category(
        scores,
        if houses {
            settings.house_count
        } else {
            settings.sign_count
        },
        true,
    )
}
#[cfg(test)]
pub(super) fn modern_derived(
    subject: &Subject,
    planets: &[&ChartPoint],
    totals: &[(String, f64)],
    dominants: &HashSet<String>,
    houses: bool,
) -> Category {
    derived(
        subject,
        planets,
        totals,
        dominants,
        &DominantsSettings::default(),
        houses,
    )
}
fn derived_category(
    planets: &[&ChartPoint],
    totals: &[(String, f64)],
    kind: u8,
    settings: &DominantsSettings,
) -> Category {
    let mut scores = match kind {
        2 => vec![("Yang".into(), 0.0), ("Yin".into(), 0.0)],
        3 => ["North", "South", "East", "West"]
            .into_iter()
            .map(|n| (n.into(), 0.0))
            .collect(),
        4 => QUADRANT_NAMES
            .into_iter()
            .map(|n| (n.into(), 0.0))
            .collect(),
        _ => Vec::new(),
    };
    for point in planets {
        let total = value(totals, &point.name);
        match kind {
            0 => add(&mut scores, element_name(point.element), total),
            1 => add(&mut scores, quality_name(point.quality), total),
            2 => {
                if let Some(name) = settings.polarity.get(element_name(point.element)) {
                    add(&mut scores, name, total)
                }
            }
            3 => {
                if let Some(h) = point.house {
                    let number = crate::foundation::utilities::get_house_number(h);
                    add(
                        &mut scores,
                        if number <= 6 { "North" } else { "South" },
                        total,
                    );
                    add(
                        &mut scores,
                        if EASTERN_HOUSES.contains(&number) {
                            "East"
                        } else {
                            "West"
                        },
                        total,
                    )
                }
            }
            4 => {
                if let Some(h) = point.house {
                    add(
                        &mut scores,
                        QUADRANT_NAMES[usize::from(
                            (crate::foundation::utilities::get_house_number(h) - 1) / 3,
                        )],
                        total,
                    )
                }
            }
            _ => {}
        }
    }
    if kind == 3 {
        let dominant = [
            if value(&scores, "North") >= value(&scores, "South") {
                "North"
            } else {
                "South"
            },
            if value(&scores, "East") >= value(&scores, "West") {
                "East"
            } else {
                "West"
            },
        ]
        .into_iter()
        .map(String::from)
        .collect();
        Category {
            scores,
            dominant,
            tiebreak_order: None,
        }
    } else {
        category(scores, 1, true)
    }
}
#[cfg(test)]
pub(super) fn modern_category(
    planets: &[&ChartPoint],
    totals: &[(String, f64)],
    kind: u8,
) -> Category {
    derived_category(planets, totals, kind, &DominantsSettings::default())
}

pub(super) fn modern_compute(subject: &Subject, config: &DominantsConfig) -> Result<Dominants> {
    modern_with(subject, config, &DominantsSettings::default())
}
pub(super) fn modern_with(
    subject: &Subject,
    config: &DominantsConfig,
    settings: &DominantsSettings,
) -> Result<Dominants> {
    let planets = scoring_planets(subject);
    let names = planets.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    let mut audit = Vec::new();
    let include = config.include_score_breakdown;
    let angularity = angularity(
        &planets,
        &angle_degrees(subject),
        settings,
        &mut audit,
        include,
    );
    let activity = activity(subject, &names, settings, &mut audit, include)?;
    let dignity = dignity(subject, &planets, settings, &mut audit, include)?;
    let rulership = rulership(subject, &names, settings, &mut audit, include);
    let totals = names
        .iter()
        .map(|name| {
            (
                name.clone(),
                angularity[name] + activity[name] + dignity[name] + rulership[name],
            )
        })
        .collect::<Vec<_>>();
    let dominant = top(&totals, config.dominant_planet_count, true);
    let mut categories = HashMap::new();
    categories.insert(
        "planets".into(),
        Category {
            scores: totals.clone(),
            dominant: dominant.clone(),
            tiebreak_order: None,
        },
    );
    categories.insert(
        "signs".into(),
        derived(subject, &planets, &totals, &dominant, settings, false),
    );
    categories.insert(
        "houses".into(),
        derived(subject, &planets, &totals, &dominant, settings, true),
    );
    for (kind, name) in [
        "elements",
        "qualities",
        "polarities",
        "hemispheres",
        "quadrants",
    ]
    .into_iter()
    .enumerate()
    {
        categories.insert(
            name.into(),
            derived_category(&planets, &totals, kind as u8, settings),
        );
    }
    build_model("modern", Some(DominantMethod::Modern), &categories, &audit)
}
pub(super) fn elemental_compute(subject: &Subject, config: &DominantsConfig) -> Result<Dominants> {
    elemental_with(subject, config, &DominantsSettings::default())
}
pub(super) fn elemental_with(
    subject: &Subject,
    config: &DominantsConfig,
    settings: &DominantsSettings,
) -> Result<Dominants> {
    let names = config.active_points.clone().unwrap_or_else(|| {
        subject
            .active_points
            .iter()
            .map(ToString::to_string)
            .collect()
    });
    let dist = |quality| {
        crate::subjects::chart_data::calculate_distribution_ordered(
            subject,
            &names,
            config.distribution_method,
            config.custom_weights.as_ref(),
            true,
            quality,
        )
    };
    let rename = |values: Vec<(String, f64)>, table: &HashMap<String, String>| {
        values
            .into_iter()
            .map(|(key, v)| {
                table
                    .get(&key)
                    .map(|name| (name.clone(), v))
                    .ok_or_else(|| score_error(format!("unknown distribution category: {key}")))
            })
            .collect::<Result<Vec<_>>>()
    };
    let elements = rename(dist(false), &settings.element_names)?;
    let qualities = rename(dist(true), &settings.quality_names)?;
    let mut polarities = vec![("Yang".into(), 0.0), ("Yin".into(), 0.0)];
    for (name, v) in &elements {
        if let Some(p) = settings.polarity.get(name) {
            add(&mut polarities, p, *v);
        }
    }
    let mut audit = Vec::new();
    if config.include_score_breakdown {
        for (label, scores) in [("element", &elements), ("quality", &qualities)] {
            for (name, v) in scores {
                audit.push(BreakdownItem::new(
                    label,
                    name,
                    match config.distribution_method {
                        crate::subjects::chart_data::DistributionMethod::Weighted => "weighted",
                        _ => "pure_count",
                    },
                    *v,
                ));
            }
        }
    }
    let categories = [
        ("elements", category(elements, 1, false)),
        ("qualities", category(qualities, 1, false)),
        ("polarities", category(polarities, 1, false)),
    ]
    .into_iter()
    .map(|(k, v)| (k.into(), v))
    .collect();
    build_model(
        "elemental",
        Some(DominantMethod::Elemental),
        &categories,
        &audit,
    )
}

/// Ordered dignity categories and their optional ruler names, without scoring.
type DignityHolders = Vec<(&'static str, Vec<Option<&'static str>>)>;

fn holders(position: &ZodiacPosition, sect: &str) -> Result<DignityHolders> {
    let sign = position.sign.code();
    let trip = crate::analysis::dignities::triplicity_rulers(element_name(position.element))
        .and_then(|r| match sect {
            "day" => Some(r.day),
            "night" => Some(r.night),
            "participating" => Some(r.participating),
            _ => None,
        });
    Ok(vec![
        (
            "Domicile",
            crate::analysis::dignities::domicile_rulers(sign)
                .iter()
                .map(|s| Some(*s))
                .collect(),
        ),
        (
            "Exaltation",
            vec![crate::analysis::dignities::exaltation(sign).0],
        ),
        ("Triplicity", vec![trip]),
        (
            "Term",
            vec![crate::analysis::dignities::term_ruler(
                sign,
                position.position,
            )?],
        ),
        (
            "Face",
            vec![crate::analysis::dignities::decan_ruler(
                sign,
                crate::analysis::dignities::decan_number(position.position),
            )],
        ),
    ])
}
#[cfg(test)]
pub(super) fn almuten_holders(
    position: &ZodiacPosition,
    sect: &str,
) -> Result<super::DignityHolders> {
    holders(position, sect)
}
fn places(subject: &Subject, syzygy: Option<&SyzygyInfo>) -> Result<Vec<(String, ZodiacPosition)>> {
    let mut result = Vec::new();
    for (name, degree) in [
        ("Sun", subject.sun.as_ref().map(|p| p.abs_pos)),
        ("Moon", subject.moon.as_ref().map(|p| p.abs_pos)),
        ("Ascendant", subject.ascendant.as_ref().map(|p| p.abs_pos)),
        ("Pars_Fortunae", part_of_fortune_degree(subject)),
        ("Syzygy", syzygy.map(|s| s.degree)),
    ] {
        if let Some(degree) = degree {
            result.push((name.into(), zodiac_breakdown(degree)?));
        }
    }
    Ok(result)
}
#[cfg(test)]
pub(super) fn almuten_places(
    subject: &Subject,
    syzygy: Option<&SyzygyInfo>,
) -> Result<Vec<(String, ZodiacPosition)>> {
    places(subject, syzygy)
}
fn weekday(subject: &Subject) -> Result<Option<usize>> {
    let date = if (1..=9999).contains(&subject.year) {
        i32::try_from(subject.year)
            .ok()
            .zip(u32::try_from(subject.month).ok())
            .zip(u32::try_from(subject.day).ok())
            .and_then(|((year, month), day)| chrono::NaiveDate::from_ymd_opt(year, month, day))
    } else {
        None
    };
    if let Some(date) = date {
        return Ok(Some(match date.weekday() {
            Weekday::Sun => 0,
            Weekday::Mon => 1,
            Weekday::Tue => 2,
            Weekday::Wed => 3,
            Weekday::Thu => 4,
            Weekday::Fri => 5,
            Weekday::Sat => 6,
        }));
    }
    let jd = subject.julian_day + 0.5;
    if !jd.is_finite() {
        return Err(score_error(if jd.is_nan() {
            "cannot convert float NaN to integer"
        } else {
            "cannot convert float infinity to integer"
        }));
    }
    if jd.trunc() < i64::MIN as f64 || jd.trunc() >= i64::MAX as f64 {
        return Err(score_error("birth Julian day integer exceeds i64"));
    }
    Ok(Some(((jd.trunc() as i64) + 1).rem_euclid(7) as usize))
}
#[cfg(test)]
pub(super) fn almuten_weekday(subject: &Subject) -> Result<Option<usize>> {
    weekday(subject)
}
fn accidental(
    subject: &Subject,
    scores: &mut HashMap<String, f64>,
    audit: &mut Vec<BreakdownItem>,
    include: bool,
    settings: &DominantsSettings,
) -> Result<()> {
    for planet in &settings.classical_planets {
        if let Some(point) = subject_point(subject, &planet.to_lowercase())
            && let Some(h) = point.house
            && let Some(points) = settings
                .house_points
                .get(&crate::foundation::utilities::get_house_number(h))
            && *points != 0.0
        {
            *scores
                .get_mut(planet)
                .ok_or_else(|| score_error(format!("unknown classical planet: {planet}")))? +=
                points;
            self::audit(
                audit,
                include,
                "accidental",
                planet,
                "house placement",
                *points,
                Some(h.as_str().into()),
            );
        }
    }
    if let Some(index) = weekday(subject)? {
        let planet = settings
            .weekday_rulers
            .get(index)
            .ok_or_else(|| score_error("weekday ruler is missing"))?;
        *scores
            .get_mut(planet)
            .ok_or_else(|| score_error("weekday ruler is not a classical planet"))? +=
            settings.day_ruler_bonus;
        self::audit(
            audit,
            include,
            "accidental",
            planet,
            "day ruler",
            settings.day_ruler_bonus,
            None,
        );
    }
    Ok(())
}
#[cfg(test)]
pub(super) fn almuten_accidental(
    subject: &Subject,
    scores: &mut HashMap<&str, f64>,
    audit: &mut Vec<BreakdownItem>,
    include: bool,
) -> Result<()> {
    let mut owned = scores.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    accidental(
        subject,
        &mut owned,
        audit,
        include,
        &DominantsSettings::default(),
    )?;
    for (key, v) in scores {
        *v = owned[*key];
    }
    Ok(())
}
fn ranking(
    totals: &HashMap<String, f64>,
    essential: &HashMap<String, f64>,
    major: &HashMap<String, u32>,
    settings: &DominantsSettings,
) -> Result<Vec<String>> {
    let mut planets = settings.classical_planets.clone();
    for planet in &planets {
        if !totals.contains_key(planet)
            || !essential.contains_key(planet)
            || !major.contains_key(planet)
        {
            return Err(score_error(format!("KeyError: {planet}")));
        }
    }
    planets.sort_by(|a, b| {
        totals[b]
            .total_cmp(&totals[a])
            .then_with(|| essential[b].total_cmp(&essential[a]))
            .then_with(|| major[b].cmp(&major[a]))
            .then_with(|| {
                settings
                    .almuten_order
                    .iter()
                    .position(|p| p == a)
                    .cmp(&settings.almuten_order.iter().position(|p| p == b))
            })
    });
    Ok(planets)
}
#[cfg(test)]
pub(super) fn almuten_ranking(
    totals: &HashMap<&str, f64>,
    essential: &HashMap<&str, f64>,
    major: &HashMap<&str, u32>,
) -> Result<Vec<&'static str>> {
    let own = |m: &HashMap<&str, f64>| m.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    let major = major.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    ranking(
        &own(totals),
        &own(essential),
        &major,
        &DominantsSettings::default(),
    )?
    .into_iter()
    .map(|n| {
        CLASSICAL_PLANETS
            .into_iter()
            .find(|p| *p == n)
            .ok_or_else(|| score_error("unknown classical planet"))
    })
    .collect()
}
fn placement(
    subject: &Subject,
    winner: &str,
    score: f64,
    categories: &mut HashMap<String, Category>,
) {
    if let Some(point) = subject_point(subject, &winner.to_lowercase()) {
        for (label, name) in [
            ("signs", Some(point.sign.code())),
            ("elements", Some(element_name(point.element))),
            ("qualities", Some(quality_name(point.quality))),
            ("houses", point.house.map(|h| h.as_str())),
        ] {
            if let Some(name) = name {
                categories.insert(
                    label.into(),
                    Category {
                        scores: vec![(name.into(), score)],
                        dominant: [name.into()].into(),
                        tiebreak_order: None,
                    },
                );
            }
        }
    }
}
#[cfg(test)]
pub(super) fn almuten_placement(
    subject: &Subject,
    winner: &str,
    score: f64,
    categories: &mut HashMap<String, Category>,
) -> Result<()> {
    placement(subject, winner, score, categories);
    Ok(())
}
pub(super) fn almuten_compute(
    subject: &Subject,
    config: &DominantsConfig,
    syzygy: Option<&SyzygyInfo>,
) -> Result<Dominants> {
    almuten_with(subject, config, syzygy, &DominantsSettings::default())
}
pub(super) fn almuten_with(
    subject: &Subject,
    config: &DominantsConfig,
    syzygy: Option<&SyzygyInfo>,
    settings: &DominantsSettings,
) -> Result<Dominants> {
    let init = || {
        settings
            .classical_planets
            .iter()
            .map(|p| (p.clone(), 0.0))
            .collect::<HashMap<_, _>>()
    };
    let mut essential = init();
    let mut accidental_scores = init();
    let mut major = settings
        .classical_planets
        .iter()
        .map(|p| (p.clone(), 0))
        .collect::<HashMap<_, u32>>();
    let mut audit = Vec::new();
    let sect = if crate::foundation::utilities::resolve_sect_is_diurnal(subject.is_diurnal) {
        "day"
    } else {
        "night"
    };
    for (place, position) in places(subject, syzygy)? {
        for (dignity, planets) in holders(&position, sect)? {
            let points = settings
                .essential_points
                .iter()
                .find(|(k, _)| k == dignity)
                .map_or(0.0, |(_, v)| *v);
            for planet in planets.into_iter().flatten() {
                *essential
                    .get_mut(planet)
                    .ok_or_else(|| score_error(format!("unknown dignity planet: {planet}")))? +=
                    points;
                if ["Domicile", "Exaltation"].contains(&dignity) {
                    *major
                        .get_mut(planet)
                        .ok_or_else(|| score_error("unknown major dignity planet"))? += 1;
                }
                self::audit(
                    &mut audit,
                    config.include_score_breakdown,
                    "place",
                    planet,
                    dignity,
                    points,
                    Some(format!(
                        "{place} @ {} {:.1}°",
                        position.sign.code(),
                        position.position
                    )),
                );
            }
        }
    }
    if config.include_accidental_dignities {
        accidental(
            subject,
            &mut accidental_scores,
            &mut audit,
            config.include_score_breakdown,
            settings,
        )?;
    }
    let totals = settings
        .classical_planets
        .iter()
        .map(|p| (p.clone(), essential[p] + accidental_scores[p]))
        .collect::<HashMap<_, _>>();
    let ranking = ranking(&totals, &essential, &major, settings)?;
    let winner = ranking
        .first()
        .ok_or_else(|| score_error("classical planet list is empty"))?;
    let mut categories = HashMap::new();
    categories.insert(
        "planets".into(),
        Category {
            scores: settings
                .classical_planets
                .iter()
                .map(|p| (p.clone(), totals[p]))
                .collect(),
            dominant: [winner.clone()].into(),
            tiebreak_order: Some(ranking.clone()),
        },
    );
    placement(subject, winner, totals[winner], &mut categories);
    build_model(
        "almuten_figuris",
        Some(DominantMethod::AlmutenFiguris),
        &categories,
        &audit,
    )
}
