//! Direct typed midpoint geometry, point selection and result assembly.
use super::{Midpoint, MidpointAspect, shorter_arc_midpoint};
use crate::{
    analysis::aspects::{AspectSetting, difdeg2n, get_aspect_with_geometry},
    foundation::{
        angles::{normalize_degree, planet_house_from_cusps, point_from_degree},
        enums::Sign,
        error::{KerykeionError, Result},
        models::{ChartPoint, Subject},
        points::PointType,
    },
};
use std::collections::{HashMap, HashSet};

/// Public predictive defaults and midpoint display configuration captured at entry.
#[derive(Clone, Debug)]
pub struct MidpointSettings {
    /// Ordered default point names for the complete pair table.
    pub predictive_points: Vec<String>,
    /// Ordered aspect names and angles before the uniform orb override.
    pub aspects: Vec<AspectSetting>,
    /// Sign display codes in zero-based zodiac order.
    pub signs: Vec<String>,
    /// Ordered public subject field names used to collect house cusps.
    pub house_fields: Vec<String>,
}
impl Default for MidpointSettings {
    fn default() -> Self {
        Self {
            predictive_points: crate::techniques::progressions::DEFAULT_PREDICTIVE_POINTS
                .map(str::to_owned)
                .to_vec(),
            aspects: crate::techniques::progressions::ProgressionSettings::default()
                .aspect_settings,
            signs: Sign::ORDERED.map(|sign| sign.code().to_owned()).to_vec(),
            house_fields: crate::analysis::dominants::HOUSE_CUSP_FIELDS
                .map(str::to_owned)
                .to_vec(),
        }
    }
}
/// An application log emitted while resolving requested midpoint names.
#[derive(Clone, Copy, Debug)]
pub enum MidpointDiagnostic<'a> {
    /// Neither greedy split resolved both point names.
    UnknownPair {
        /// Original requested pair label that could not resolve both point names.
        pair: &'a str,
        /// Number of available active point names considered by the resolver.
        available: usize,
    },
    /// The unordered pair was already emitted.
    DuplicatePair {
        /// Requested label for the already emitted unordered pair.
        pair: &'a str,
    },
}
fn diagnostic(event: MidpointDiagnostic<'_>) -> Result<()> {
    match event {
        MidpointDiagnostic::UnknownPair { pair, available } => {
            log::warn!(target:"kerykeion.midpoints.factory", "Skipping midpoint pair {}: could not split it into two point names that both resolve in subject.active_points ({} available)", crate::foundation::utilities::python_repr_str(pair), available)
        }
        MidpointDiagnostic::DuplicatePair { pair } => {
            log::debug!(target:"kerykeion.midpoints.factory", "Skipping duplicate midpoint pair {}: already emitted", crate::foundation::utilities::python_repr_str(pair))
        }
    }
    Ok(())
}
fn sign_index(longitude: f64) -> Result<(usize, f64)> {
    let normalized = normalize_degree(longitude);
    if !normalized.is_finite() {
        return Err(KerykeionError::InvalidConfiguration(
            "cannot convert float NaN to integer".into(),
        ));
    }
    Ok((((normalized / 30.0).floor() as usize) % 12, normalized))
}
pub(super) fn sign(longitude: f64) -> Result<(String, f64)> {
    let (index, normalized) = sign_index(longitude)?;
    Ok((
        Sign::ORDERED[index].code().into(),
        normalized - index as f64 * 30.0,
    ))
}
pub(super) fn compute(
    subject: &Subject,
    active: Option<&[String]>,
    enabled: bool,
    orb: f64,
    filter: Option<&[String]>,
) -> Result<Vec<Midpoint>> {
    compute_with_settings(
        subject,
        active,
        enabled,
        orb,
        filter,
        &MidpointSettings::default(),
        &|one, two| Ok(difdeg2n(one, two)),
    )
}
/// Compute ordered pairs through captured public settings and angular geometry.
/// The geometry service receives midpoint/third-point longitudes in degrees.
/// Empty/singleton point sets return before optional orb validation. Geometry,
/// settings and nonfinite midpoint errors stop without partial results.
pub fn compute_with_settings<M>(
    subject: &Subject<M>,
    active: Option<&[String]>,
    enabled: bool,
    orb: f64,
    filter: Option<&[String]>,
    settings: &MidpointSettings,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
) -> Result<Vec<Midpoint>> {
    let points = crate::techniques::predictive::gather_active_points_with_settings(
        subject,
        active,
        &settings.predictive_points,
    );
    compute_points(&points, enabled, orb, filter, settings, geometry)
}
/// Finish a captured ordered point collection using the same pair algorithm.
/// This separates typed boundary admission from optional aspect-filter admission;
/// no point or public subject is read again after a geometry callback.
pub fn compute_points(
    points: &[(String, f64)],
    enabled: bool,
    orb: f64,
    filter: Option<&[String]>,
    settings: &MidpointSettings,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
) -> Result<Vec<Midpoint>> {
    if points.len() < 2 {
        return Ok(Vec::new());
    }
    let aspects = if enabled {
        crate::techniques::predictive::build_aspect_settings_with_settings(
            orb,
            filter,
            &settings.aspects,
        )?
    } else {
        Vec::new()
    };
    let mut result = Vec::with_capacity(points.len() * (points.len() - 1) / 2);
    for (i, (name_a, pos_a)) in points.iter().enumerate() {
        for (name_b, pos_b) in &points[i + 1..] {
            let midpoint = shorter_arc_midpoint(*pos_a, *pos_b);
            let (index, normalized) = sign_index(midpoint)?;
            let code = settings.signs.get(index).ok_or_else(|| {
                KerykeionError::InvalidConfiguration(
                    "midpoint sign table must contain twelve entries".into(),
                )
            })?;
            let mut activations = Vec::new();
            if enabled {
                for (name, pos) in points {
                    if name == name_a || name == name_b {
                        continue;
                    }
                    let hit = get_aspect_with_geometry(
                        &aspects,
                        midpoint,
                        *pos,
                        &HashMap::new(),
                        Some(0.0),
                        geometry,
                    )?;
                    if hit.verdict {
                        activations.push(MidpointAspect {
                            point_name: name.clone(),
                            point_abs_pos: *pos,
                            aspect: hit.name.ok_or_else(|| {
                                KerykeionError::InvalidConfiguration(
                                    "matched midpoint aspect is missing its name".into(),
                                )
                            })?,
                            aspect_degrees: i64::from(hit.aspect_degrees),
                            orb: hit.orbit,
                        });
                    }
                }
            }
            result.push(Midpoint {
                point_a: name_a.clone(),
                point_b: name_b.clone(),
                point_a_abs_pos: *pos_a,
                point_b_abs_pos: *pos_b,
                midpoint_abs_pos: midpoint,
                midpoint_sign: code.clone(),
                midpoint_position: normalized - index as f64 * 30.0,
                midpoint_modulus_90: midpoint % 90.0,
                aspects_to_midpoint: activations,
            });
        }
    }
    Ok(result)
}
pub(super) fn active(subject: &Subject, pairs: &[String]) -> Result<Vec<ChartPoint>> {
    active_with_settings(subject, pairs, &MidpointSettings::default(), &diagnostic)
}
/// Materialize the first spelling of each resolved unordered midpoint pair.
/// Names with underscores use the first successful split; duplicate actual point
/// names retain their last longitude. Only the house helper's ordinary value
/// failures omit a house; all geometry, construction and sink errors propagate.
pub fn active_with_settings<M>(
    subject: &Subject<M>,
    pairs: &[String],
    settings: &MidpointSettings,
    sink: &dyn Fn(MidpointDiagnostic<'_>) -> Result<()>,
) -> Result<Vec<ChartPoint>> {
    if pairs.is_empty() {
        return Ok(Vec::new());
    }
    let active = subject
        .active_points
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    let gathered = crate::techniques::predictive::gather_active_points_with_settings(
        subject,
        Some(&active),
        &settings.predictive_points,
    )
    .into_iter()
    .collect::<HashMap<_, _>>();
    let houses = settings
        .house_fields
        .iter()
        .filter_map(|name| {
            crate::analysis::dominants::subject_point(subject, name).map(|point| point.abs_pos)
        })
        .collect::<Vec<_>>();
    let mut emitted = HashSet::new();
    let mut result = Vec::new();
    for raw in pairs {
        let names = raw.match_indices('_').find_map(|(index, _)| {
            let (one, two) = (&raw[..index], &raw[index + 1..]);
            (gathered.contains_key(one) && gathered.contains_key(two)).then_some((one, two))
        });
        let Some((one, two)) = names else {
            sink(MidpointDiagnostic::UnknownPair {
                pair: raw,
                available: gathered.len(),
            })?;
            continue;
        };
        let key = if one <= two { (one, two) } else { (two, one) };
        if !emitted.insert(key) {
            sink(MidpointDiagnostic::DuplicatePair { pair: raw })?;
            continue;
        }
        let midpoint = shorter_arc_midpoint(gathered[one], gathered[two]);
        let (index, _) = sign_index(midpoint)?;
        let mut point = point_from_degree(
            midpoint,
            &format!("{one}_{two}_Midpoint"),
            PointType::Midpoint,
        )?;
        point.position = midpoint - index as f64 * 30.0;
        point.retrograde = Some(false);
        if houses.len() == 12 {
            point.house = match planet_house_from_cusps(midpoint, &houses) {
                Ok(house) => Some(house),
                Err(
                    KerykeionError::InvalidConfiguration(_) | KerykeionError::BackendFailure(_),
                ) => None,
                Err(error) => return Err(error),
            };
        }
        result.push(point);
    }
    Ok(result)
}
