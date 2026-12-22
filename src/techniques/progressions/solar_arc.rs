//! Typed solar-arc projection over the shared progression recast and aspect owners.
use super::recast::{ProgressionSettings, aspect_settings_with_settings, gather_with_settings};
use super::target_dates::{NativeCalendar, ProgressionCalendar, invalid, label_with_calendar};
use super::{
    ANGLE_CUSP_INDEX, AstrologicalPoint, DAYS_PER_TROPICAL_YEAR, DIRECTABLE_FIELDS,
    EphemerisBackend, HashMap, HouseName, MidpointFactory, Result, SolarArcDirectedAspect,
    SolarArcDirectedPoint, SolarArcOptions, SolarArcResult, Subject, angle_is_its_cusp,
    compute_progressed_subject, has_aspect_keyed_adjustments, normalize_degree, planet_house,
    resolve_pair_orb_adjustment, resolve_pair_orb_adjustments_for_aspects, target_to_jd,
    validate_point_orb_adjustments,
};
use crate::foundation::enums::Sign;

pub(super) fn forward(target: f64, source: f64) -> f64 {
    normalize_degree(target - source)
}
pub(super) fn near_zero(arc: f64, orb: f64) -> bool {
    arc.min(360.0 - arc) <= orb
}
fn require_sun(natal: &Subject, iso: Option<&str>, year: Option<i32>) -> Result<()> {
    if natal.sun.is_none() {
        return Err(invalid(
            "Natal subject is missing the Sun — cannot compute solar arc.",
        ));
    }
    if iso.is_none() == year.is_none() {
        return Err(invalid(
            "Pass exactly one of `target_iso_utc_datetime` or `target_year`.",
        ));
    }
    Ok(())
}
/// Validate the solar-arc Sun and target selection before recasting a subject.
/// This shares the exact application errors with direct Core callers.
pub fn validate_arc_input(natal: &Subject, iso: Option<&str>, year: Option<i32>) -> Result<()> {
    require_sun(natal, iso, year)
}
/// Derive the forward arc and original speed from an already completed recast.
/// Both missing-Sun failures retain their public messages.
pub fn arc_from_subjects(natal: &Subject, progressed: &Subject) -> Result<(f64, Option<f64>)> {
    let natal = natal
        .sun
        .as_ref()
        .ok_or_else(|| invalid("Natal subject is missing the Sun — cannot compute solar arc."))?;
    let progressed = progressed.sun.as_ref().ok_or_else(|| {
        invalid("Progressed subject is missing the Sun — cannot compute solar arc.")
    })?;
    Ok((forward(progressed.abs_pos, natal.abs_pos), progressed.speed))
}
pub(super) fn arc<B: EphemerisBackend + ?Sized>(
    backend: &B,
    natal: &Subject,
    iso: Option<&str>,
    year: Option<i32>,
) -> Result<(f64, f64, Option<f64>)> {
    require_sun(natal, iso, year)?;
    let target = target_to_jd(iso, year)?;
    let progressed = compute_progressed_subject(backend, natal, iso, year, None)?;
    let (arc, speed) = arc_from_subjects(natal, &progressed)?;
    Ok((arc, target, speed))
}
fn sign_number(longitude: f64) -> Result<usize> {
    let floor = crate::foundation::numbers::float_floor_divide(longitude, 30.0);
    if !floor.is_finite() || !(-9223372036854775808.0..9223372036854775808.0).contains(&floor) {
        return Err(invalid("solar-arc sign exceeds native integer capacity"));
    }
    Ok((floor as i64).rem_euclid(12) as usize)
}
/// Project selected natal longitudes with the exact typed normalization owner.
pub fn points_with_settings(
    natal: &Subject,
    arc: f64,
    active: Option<&[String]>,
    settings: &ProgressionSettings,
) -> Result<Vec<SolarArcDirectedPoint>> {
    gather_with_settings(natal, active, settings)
        .into_iter()
        .map(|(name, natal)| {
            let directed = normalize_degree(natal + arc);
            let first = sign_number(natal)?;
            let second = sign_number(directed)?;
            Ok(SolarArcDirectedPoint {
                name,
                natal_abs_pos: natal,
                directed_abs_pos: directed,
                natal_sign: Sign::ORDERED[first].to_string(),
                directed_sign: Sign::ORDERED[second].to_string(),
                directed_position: directed - second as f64 * 30.0,
                sign_changed: first != second,
            })
        })
        .collect()
}
pub(super) fn points(
    natal: &Subject,
    arc: f64,
    active: Option<&[String]>,
) -> Result<Vec<SolarArcDirectedPoint>> {
    points_with_settings(natal, arc, active, &ProgressionSettings::default())
}
/// Detect directed contacts with the same orb resolution and geometry as aspects.
/// Same-name near-zero contacts are excluded using their conjunction adjustment.
pub fn contacts_with_services(
    natal: &Subject,
    points: &[(String, f64)],
    arc: f64,
    options: &SolarArcOptions,
    settings: &ProgressionSettings,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
) -> Result<Vec<SolarArcDirectedAspect>> {
    let names = natal
        .active_points
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    let receiving = gather_with_settings(natal, Some(&names), settings);
    let aspects =
        aspect_settings_with_settings(options.aspect_orb, options.aspects.as_deref(), settings)?;
    let keyed = has_aspect_keyed_adjustments(options.point_orb_adjustments.as_ref());
    let names = aspects.iter().map(|a| a.name.clone()).collect::<Vec<_>>();
    let mut result = Vec::new();
    for (name, position) in points {
        for (other, other_position) in &receiving {
            let strategy = options.point_orb_adjustment_strategy;
            let (extra, scalar) = if keyed {
                (
                    resolve_pair_orb_adjustments_for_aspects(
                        name,
                        other,
                        options.point_orb_adjustments.as_ref(),
                        strategy,
                        &names,
                    )?,
                    None,
                )
            } else {
                (
                    HashMap::new(),
                    Some(resolve_pair_orb_adjustment(
                        name,
                        other,
                        options.point_orb_adjustments.as_ref(),
                        strategy,
                        None,
                    )?),
                )
            };
            if name == other {
                let conjunction = match scalar {
                    Some(v) => v,
                    None => resolve_pair_orb_adjustment(
                        name,
                        other,
                        options.point_orb_adjustments.as_ref(),
                        strategy,
                        Some("conjunction"),
                    )?,
                };
                if near_zero(arc, (options.aspect_orb + conjunction).max(0.0)) {
                    continue;
                }
            }
            let hit = crate::analysis::aspects::get_aspect_with_geometry(
                &aspects,
                *position,
                *other_position,
                &extra,
                scalar,
                geometry,
            )?;
            if let Some(aspect) = hit.name.filter(|_| hit.verdict) {
                result.push(SolarArcDirectedAspect {
                    directed_point: name.clone(),
                    natal_point: other.clone(),
                    directed_abs_pos: *position,
                    natal_abs_pos: *other_position,
                    aspect,
                    aspect_degrees: i64::from(hit.aspect_degrees),
                    orb: hit.orbit,
                });
            }
        }
    }
    Ok(result)
}
pub(super) fn contacts(
    natal: &Subject,
    points: &[(String, f64)],
    arc: f64,
    options: &SolarArcOptions,
) -> Result<Vec<SolarArcDirectedAspect>> {
    validate_point_orb_adjustments(options.point_orb_adjustments.as_ref())?;
    contacts_with_services(
        natal,
        points,
        arc,
        options,
        &ProgressionSettings::default(),
        &|a, b| Ok(crate::analysis::aspects::difdeg2n(a, b)),
    )
}
/// Build the public result after a single recast, retaining captured settings/services.
pub fn result_with_services(
    natal: &Subject,
    arc: f64,
    target: f64,
    options: &SolarArcOptions,
    settings: &ProgressionSettings,
    calendar: &dyn ProgressionCalendar,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
) -> Result<SolarArcResult> {
    let directed = points_with_settings(natal, arc, options.active_points.as_deref(), settings)?;
    let positions = directed
        .iter()
        .map(|p| (p.name.clone(), p.directed_abs_pos))
        .collect::<Vec<_>>();
    let contacts = if options.compute_aspects {
        contacts_with_services(natal, &positions, arc, options, settings, geometry)?
    } else {
        Vec::new()
    };
    Ok(SolarArcResult {
        natal_name: natal.name.clone(),
        target_iso_utc_datetime: label_with_calendar(calendar, target, true)?,
        solar_arc: arc,
        directed_points: directed,
        directed_to_natal_aspects: contacts,
    })
}
pub(super) fn compute<B: EphemerisBackend + ?Sized>(
    backend: &B,
    natal: &Subject,
    iso: Option<&str>,
    year: Option<i32>,
    options: &SolarArcOptions,
) -> Result<SolarArcResult> {
    validate_point_orb_adjustments(options.point_orb_adjustments.as_ref())?;
    let (arc, target, _) = arc(backend, natal, iso, year)?;
    result_with_services(
        natal,
        arc,
        target,
        options,
        &ProgressionSettings::default(),
        &NativeCalendar,
        &|a, b| Ok(crate::analysis::aspects::difdeg2n(a, b)),
    )
}
pub(super) fn from_sun(
    natal: &Subject,
    sun: f64,
    target: f64,
    options: &SolarArcOptions,
) -> Result<SolarArcResult> {
    validate_point_orb_adjustments(options.point_orb_adjustments.as_ref())?;
    let natal_sun = natal
        .sun
        .as_ref()
        .ok_or_else(|| invalid("Natal subject is missing the Sun — cannot compute solar arc."))?;
    result_with_services(
        natal,
        forward(sun, natal_sun.abs_pos),
        target,
        options,
        &ProgressionSettings::default(),
        &NativeCalendar,
        &|a, b| Ok(crate::analysis::aspects::difdeg2n(a, b)),
    )
}
/// Shift a cloned subject, clearing only the position-derived enrichments.
/// House placement and midpoint rebuilding reuse their existing native kernels.
/// Typed changes needed to project a copied canonical public model.
pub struct DirectedPointProjection {
    /// Public point field written by the algorithm.
    pub point: AstrologicalPoint,
    /// Completed point, retaining all unmodified natal values.
    pub value: crate::foundation::models::ChartPoint,
    /// Whether the existing house owner successfully assigned a house.
    pub house_written: bool,
}
/// A directed subject and its exact declared output writes.
pub struct DirectedSubjectProjection {
    /// Completed native model used by Core callers.
    pub subject: Subject,
    /// Point writes in the original directable-field order.
    pub points: Vec<DirectedPointProjection>,
    /// Whether the existing midpoint channel was rebuilt.
    pub midpoints_written: bool,
}
/// Project the copied subject and the writes made by the same typed algorithm.
pub fn directed_subject_projection_from_arc(
    natal: &Subject,
    arc: f64,
    speed: f64,
) -> Result<DirectedSubjectProjection> {
    let mut directed = natal.clone();
    directed.name = format!("{} (directed)", natal.name);
    let houses = crate::analysis::dominants::house_cusps(&directed);
    let mut changes = Vec::new();
    for field in DIRECTABLE_FIELDS {
        let Some(point) = directed.point_mut(field) else {
            continue;
        };
        let mut house_written = false;
        let position = normalize_degree(point.abs_pos + arc);
        let index = sign_number(position)?;
        let zodiac = Sign::ORDERED[index].zodiac_sign();
        point.abs_pos = position;
        point.sign = zodiac.sign;
        point.sign_num = index as u8;
        point.position = position - index as f64 * 30.0;
        point.speed = Some(speed);
        point.retrograde = Some(speed < 0.0);
        point.motion_state = None;
        point.quality = zodiac.quality;
        point.element = zodiac.element;
        point.emoji = zodiac.emoji;
        point.essential_dignity = None;
        point.dignity_score = None;
        point.decan_number = None;
        point.decan_ruler = None;
        point.term_ruler = None;
        point.nakshatra = None;
        point.nakshatra_number = None;
        point.nakshatra_pada = None;
        point.nakshatra_lord = None;
        point.azimuth = None;
        point.altitude_above_horizon = None;
        point.gauquelin_sector = None;
        {
            let houses = &houses;
            let own = ANGLE_CUSP_INDEX
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&point.name))
                .map(|(_, index)| *index);
            if let Some(index) = own.filter(|index| angle_is_its_cusp(position, houses, *index)) {
                point.house = Some(HouseName::ORDERED[index]);
                house_written = true;
            } else if let Ok(house) = planet_house(position, houses) {
                point.house = Some(house);
                house_written = true;
            }
        }
        changes.push(DirectedPointProjection {
            point: field,
            value: point.clone(),
            house_written,
        });
    }
    let midpoints_written = !directed.active_midpoints.is_empty();
    if midpoints_written {
        let pairs = directed
            .active_midpoints
            .iter()
            .map(|point| {
                point
                    .name
                    .strip_suffix("_Midpoint")
                    .unwrap_or(&point.name)
                    .to_owned()
            })
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>();
        directed.active_midpoints =
            MidpointFactory::compute_active_midpoint_points(&directed, &pairs)?;
    }
    Ok(DirectedSubjectProjection {
        subject: directed,
        points: changes,
        midpoints_written,
    })
}
pub(super) fn directed_from_arc(natal: &Subject, arc: f64, speed: f64) -> Result<Subject> {
    Ok(directed_subject_projection_from_arc(natal, arc, speed)?.subject)
}
pub(super) fn directed<B: EphemerisBackend + ?Sized>(
    backend: &B,
    natal: &Subject,
    iso: Option<&str>,
    year: Option<i32>,
) -> Result<Subject> {
    let (arc, _, speed) = arc(backend, natal, iso, year)?;
    let speed = speed.ok_or_else(|| {
        invalid("Progressed Sun is missing speed — cannot compute directed motion.")
    })?;
    directed_from_arc(natal, arc, speed / DAYS_PER_TROPICAL_YEAR)
}
