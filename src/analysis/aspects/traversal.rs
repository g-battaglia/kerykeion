//! Typed aspect selection and traversal over canonical borrowed subjects.

use super::inputs::{PointRef, SubjectInputRef, setting_field};
use super::{
    AXIAL_POINTS, ActiveAspectConfig, Aspect, AspectDiagnostic, AspectDiagnosticArguments,
    AspectDiagnosticLevel, AspectMovement, AspectOptions, AspectSetting, AspectSubjectInput,
    BorrowedDualAspects, BorrowedSingleAspects, CHART_ASPECT_SETTINGS, DualChartAspects, HashMap,
    KerykeionError, Result, SingleChartAspects, Subject, SubjectRef, artifacts,
    default_active_aspects, difdeg2n, factory_settings, find_common_active_points, frames,
    has_aspect_keyed_adjustments, orb_adjustments, resolve_pair_orb_adjustment,
    resolve_pair_orb_adjustments_for_aspects, utilities,
};
use crate::configuration::chart_settings::{self, CelestialPointSetting};
use crate::foundation::models::ChartPoint;
use crate::foundation::points::AstrologicalPoint;
use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::LazyLock;

/// Mutable public chart settings captured at an aspect call boundary.
#[derive(Debug, Clone)]
pub struct RuntimeSettings {
    /// Ordered celestial settings, including caller IDs and names.
    pub celestial: Vec<CelestialPointSetting>,
    /// Ordered longitudinal definitions; their base orbs are replaced by active orbs.
    pub aspects: Vec<AspectSetting>,
    /// Default active names and orbs when no explicit list is supplied.
    pub active: Vec<ActiveAspectConfig>,
    /// Points treated as chart axes for static motion and relevance filtering.
    pub axes: Vec<String>,
    /// Same-chart unordered artifact pairs.
    pub artifacts: Vec<(String, String)>,
    /// Original orb table key order for validation diagnostics.
    pub orb_point_order: Option<Vec<String>>,
}
impl Default for RuntimeSettings {
    fn default() -> Self {
        Self {
            celestial: chart_settings::default_celestial_points_settings(),
            aspects: CHART_ASPECT_SETTINGS
                .iter()
                .map(|entry| AspectSetting {
                    degree: entry.degree,
                    name: entry.name.into(),
                    orb: 0.0,
                })
                .collect(),
            active: default_active_aspects(),
            axes: AXIAL_POINTS.iter().map(|name| (*name).into()).collect(),
            artifacts: artifacts::default_pairs()
                .map(|(one, two)| (one.into(), two.into()))
                .collect(),
            orb_point_order: None,
        }
    }
}

/// Built-in settings shared by every call that supplies none. No caller can
/// mutate them, so building the catalog table again would give the same value.
static BUILT_IN_SETTINGS: LazyLock<RuntimeSettings> = LazyLock::new(RuntimeSettings::default);

fn slug(name: &str) -> String {
    name.trim().to_lowercase().replace([' ', '-'], "_")
}

/// Select canonical points in settings order and report unresolved names once.
fn selected_points<'a>(
    subject: SubjectInputRef<'a>,
    requested: &[String],
    settings: &[CelestialPointSetting],
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<Vec<PointRef<'a>>> {
    let mut points = Vec::new();
    let mut resolved = HashSet::new();
    for setting in settings {
        if !requested.contains(&setting.name) {
            continue;
        }
        let regular = setting_field(&setting.name).and_then(|field| subject.point(field));
        let point = regular.or_else(|| {
            let key = slug(&setting.name);
            subject
                .fixed_stars()
                .rev()
                .find(|point| slug(point.name()) == key)
        });
        if let Some(point) = point {
            points.push(point);
            resolved.insert(setting.name.as_str());
        }
    }
    let mut logged = HashSet::new();
    for name in requested {
        if resolved.contains(name.as_str()) || !logged.insert(name.as_str()) {
            continue;
        }
        let lower = name.to_lowercase();
        let known = AstrologicalPoint::ALL_NAMES
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(&lower));
        factory_settings::emit(diagnostics, AspectDiagnostic { logger: "kerykeion.aspects.utils", level: if known { AspectDiagnosticLevel::Debug } else { AspectDiagnosticLevel::Warning },
            message: if known { "Requested active point %r is a known astrological point but is absent from this subject (disabled or not calculated); skipping it." } else { "Requested active point %r is not a recognized astrological point name; skipping it. Check for a typo." }.into(),
            arguments: AspectDiagnosticArguments::Name(name.clone()) })?;
    }
    Ok(points)
}

/// Select original stored points through the same minimal-input selection loop.
/// The returned references retain the actual subject's point identities.
pub fn select_points<'a>(
    subject: SubjectRef<'a>,
    requested: &[String],
    settings: &[CelestialPointSetting],
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<Vec<&'a ChartPoint>> {
    Ok(
        selected_points(subject.into(), requested, settings, diagnostics)?
            .into_iter()
            .map(|point| {
                point
                    .original()
                    .expect("stored selection retains its original point")
            })
            .collect(),
    )
}

fn stars(first: SubjectInputRef<'_>, second: Option<SubjectInputRef<'_>>) -> Vec<String> {
    let mut result = Vec::new();
    for subject in std::iter::once(first).chain(second) {
        for point in subject.fixed_stars() {
            if !point.name().is_empty()
                && (second.is_none() || !result.iter().any(|name| name == point.name()))
            {
                result.push(point.name().to_owned());
            }
        }
    }
    result
}
fn active(subject: SubjectInputRef<'_>) -> Vec<String> {
    subject
        .active_points()
        .iter()
        .map(|name| name.as_str().into())
        .collect()
}
/// Borrow the call's captured table when no catalog stars are supplied.
/// The owned branch retains the same builder, input IDs and append ordering;
/// neither branch changes or rereads the caller's mutable settings.
fn celestial<'a>(
    settings: &'a RuntimeSettings,
    stars: &[String],
) -> Cow<'a, [CelestialPointSetting]> {
    if stars.is_empty() {
        return Cow::Borrowed(&settings.celestial);
    }
    let mut result = settings.celestial.clone();
    result.extend(chart_settings::build_dynamic_fixed_star_settings(
        stars, &result,
    ));
    Cow::Owned(result)
}
fn artifact(settings: &RuntimeSettings, first: &str, second: &str) -> bool {
    settings
        .artifacts
        .iter()
        .any(|(one, two)| (one == first && two == second) || (one == second && two == first))
}
fn filtered_settings(
    settings: &RuntimeSettings,
    active: &[ActiveAspectConfig],
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<Vec<AspectSetting>> {
    factory_settings::update_rows(&settings.aspects, active, diagnostics)
}

/// Which subject longitudes are fixed when classifying aspect motion.
#[derive(Clone, Copy, Debug, Default)]
pub struct FixedAspectSubjects {
    /// Whether to hold the first subject fixed.
    pub first: bool,
    /// Whether to hold the second subject fixed.
    pub second: bool,
}

fn calculate<'a>(
    first: SubjectInputRef<'a>,
    second: Option<SubjectInputRef<'a>>,
    options: &AspectOptions,
    fixed: FixedAspectSubjects,
    settings: &RuntimeSettings,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<(Vec<Aspect>, Vec<String>, Vec<ActiveAspectConfig>)> {
    let FixedAspectSubjects {
        first: first_fixed,
        second: second_fixed,
    } = fixed;
    orb_adjustments::validate(
        options.point_orb_adjustments.as_ref(),
        settings.orb_point_order.as_deref(),
        diagnostics,
    )?;
    if let Some(second) = second
        && !options.allow_cross_frame
    {
        frames::same_frame_values(first.frame(), second.frame())?;
    }
    let star_names = stars(first, second);
    let celestial = celestial(settings, &star_names);
    let mut names = active(first);
    if let Some(second) = second {
        names.extend(
            first
                .fixed_stars()
                .filter(|point| !point.name().is_empty())
                .map(|point| point.name().to_owned()),
        );
        if let Some(wanted) = options.active_points.as_deref() {
            names = find_common_active_points(&names, wanted);
        }
        let mut second_names = active(second);
        second_names.extend(
            second
                .fixed_stars()
                .filter(|point| !point.name().is_empty())
                .map(|point| point.name().to_owned()),
        );
        names = find_common_active_points(&second_names, &names);
        for name in &star_names {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
    } else {
        for name in &star_names {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        if let Some(wanted) = options.active_points.as_ref() {
            let mut wanted = wanted.clone();
            for name in &star_names {
                if !wanted.contains(name) {
                    wanted.push(name.clone());
                }
            }
            names = find_common_active_points(&names, &wanted);
        }
    }
    let first_points = selected_points(first, &names, &celestial, diagnostics)?;
    let second_points = if let Some(second) = second {
        Some(selected_points(second, &names, &celestial, diagnostics)?)
    } else {
        None
    };
    let requested = options
        .active_aspects
        .as_deref()
        .unwrap_or(&settings.active);
    let filtered = filtered_settings(settings, requested, diagnostics)?;
    let ids: HashMap<_, _> = celestial
        .iter()
        .map(|point| (point.name.as_str(), point.id))
        .collect();
    let aspect_keyed = has_aspect_keyed_adjustments(options.point_orb_adjustments.as_ref());
    let filtered_names: Vec<String> = if aspect_keyed {
        filtered.iter().map(|entry| entry.name.clone()).collect()
    } else {
        Vec::new()
    };
    // A pair without a table entry on either side always resolves to zero.
    let adjusted = |point: &PointRef<'_>| {
        options
            .point_orb_adjustments
            .as_ref()
            .is_some_and(|table| table.contains_key(point.name()))
    };
    let others = second_points.as_deref().unwrap_or(&first_points);
    let others_adjusted: Vec<bool> = others.iter().map(adjusted).collect();
    let mut aspects = Vec::new();
    for (i, one) in first_points.iter().enumerate() {
        let one_adjusted = adjusted(one);
        let first_star = star_names.iter().any(|name| name == one.name());
        for (two, two_adjusted) in others
            .iter()
            .zip(&others_adjusted)
            .skip(if second.is_some() { 0 } else { i + 1 })
        {
            if second.is_none() && artifact(settings, one.name(), two.name()) {
                continue;
            }
            if first_star && star_names.iter().any(|name| name == two.name()) {
                continue;
            }
            let strategy = options.orb_strategy;
            let hit = if !one_adjusted && !*two_adjusted {
                utilities::geometry::hit(
                    geometry(one.abs_pos(), two.abs_pos())?.abs(),
                    &filtered,
                    |_| 0.0,
                )
            } else if aspect_keyed {
                let deltas = resolve_pair_orb_adjustments_for_aspects(
                    one.name(),
                    two.name(),
                    options.point_orb_adjustments.as_ref(),
                    strategy,
                    &filtered_names,
                )?;
                utilities::geometry::hit(
                    geometry(one.abs_pos(), two.abs_pos())?.abs(),
                    &filtered,
                    |name| deltas.get(name).copied().unwrap_or(0.0),
                )
            } else {
                let delta = resolve_pair_orb_adjustment(
                    one.name(),
                    two.name(),
                    options.point_orb_adjustments.as_ref(),
                    strategy,
                    None,
                )?;
                utilities::geometry::hit(
                    geometry(one.abs_pos(), two.abs_pos())?.abs(),
                    &filtered,
                    |_| delta,
                )
            };
            let Some(name) = hit.name else { continue };
            let first_speed = if second.is_some() && first_fixed {
                0.0
            } else {
                one.speed().filter(|value| *value != 0.0).unwrap_or(0.0)
            };
            let second_speed = if second.is_some() && second_fixed {
                0.0
            } else {
                two.speed().filter(|value| *value != 0.0).unwrap_or(0.0)
            };
            let movement = if settings.axes.iter().any(|name| name == one.name())
                && settings.axes.iter().any(|name| name == two.name())
            {
                AspectMovement::Static
            } else {
                utilities::geometry::movement_with_geometry(
                    one.abs_pos(),
                    two.abs_pos(),
                    f64::from(hit.aspect_degrees),
                    Some(first_speed),
                    Some(second_speed),
                    geometry,
                )?
            };
            aspects.push(Aspect {
                p1_name: one.name().to_owned(),
                p1_owner: first.name().into(),
                p1_abs_pos: one.abs_pos(),
                p2_name: two.name().to_owned(),
                p2_owner: second.unwrap_or(first).name().into(),
                p2_abs_pos: two.abs_pos(),
                aspect: name,
                orbit: hit.orbit,
                aspect_degrees: i64::from(hit.aspect_degrees),
                diff: hit.diff,
                p1: ids.get(one.name()).copied().unwrap_or(0),
                p2: ids.get(two.name()).copied().unwrap_or(0),
                p1_speed: first_speed,
                p2_speed: second_speed,
                aspect_movement: movement,
            });
        }
    }
    let aspects = factory_settings::filter_with_axes(
        aspects,
        options.axis_orb_limit,
        &settings.axes,
        diagnostics,
    )?;
    let computed = requested
        .iter()
        .filter(|entry| settings.aspects.iter().any(|base| base.name == entry.name))
        .cloned()
        .collect();
    Ok((aspects, names, computed))
}

/// Calculate one chart using captured typed public settings and geometry.
pub fn single_with_settings<'a>(
    subject: SubjectRef<'a>,
    options: &AspectOptions,
    settings: &RuntimeSettings,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<SingleChartAspects<SubjectRef<'a>>> {
    let (aspects, active_points, active_aspects) = calculate(
        subject.into(),
        None,
        options,
        FixedAspectSubjects::default(),
        settings,
        geometry,
        diagnostics,
    )?;
    Ok(SingleChartAspects {
        subject,
        aspects,
        active_points,
        active_aspects,
    })
}
/// Calculate two charts using captured typed public settings and geometry.
pub fn dual_with_settings<'a>(
    first: SubjectRef<'a>,
    second: SubjectRef<'a>,
    options: &AspectOptions,
    fixed: FixedAspectSubjects,
    settings: &RuntimeSettings,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<DualChartAspects<SubjectRef<'a>, SubjectRef<'a>>> {
    let (aspects, active_points, active_aspects) = calculate(
        first.into(),
        Some(second.into()),
        options,
        fixed,
        settings,
        geometry,
        diagnostics,
    )?;
    Ok(DualChartAspects {
        first_subject: first,
        second_subject: second,
        aspects,
        active_points,
        active_aspects,
    })
}

/// Calculate one chart from a typed boundary snapshot without subject metadata.
/// The result borrows the same input; the caller retains its original public
/// subject owner. Units, ordering and errors match [`single_with_settings`].
pub fn single_input_with_settings<'a>(
    subject: &'a AspectSubjectInput,
    options: &AspectOptions,
    settings: &RuntimeSettings,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<SingleChartAspects<&'a AspectSubjectInput>> {
    let (aspects, active_points, active_aspects) = calculate(
        subject.into(),
        None,
        options,
        FixedAspectSubjects::default(),
        settings,
        geometry,
        diagnostics,
    )?;
    Ok(SingleChartAspects {
        subject,
        aspects,
        active_points,
        active_aspects,
    })
}

/// Calculate two charts through the same pair kernel over minimal typed values.
/// Fixed flags, frame errors and callback behavior match [`dual_with_settings`].
pub fn dual_inputs_with_settings<'a>(
    first: &'a AspectSubjectInput,
    second: &'a AspectSubjectInput,
    options: &AspectOptions,
    fixed: FixedAspectSubjects,
    settings: &RuntimeSettings,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<DualChartAspects<&'a AspectSubjectInput, &'a AspectSubjectInput>> {
    let (aspects, active_points, active_aspects) = calculate(
        first.into(),
        Some(second.into()),
        options,
        fixed,
        settings,
        geometry,
        diagnostics,
    )?;
    Ok(DualChartAspects {
        first_subject: first,
        second_subject: second,
        aspects,
        active_points,
        active_aspects,
    })
}

pub(super) fn single_ref<'a>(
    subject: SubjectRef<'a>,
    options: &AspectOptions,
) -> Result<BorrowedSingleAspects<'a>> {
    single_with_settings(
        subject,
        options,
        &BUILT_IN_SETTINGS,
        &|one, two| Ok(difdeg2n(one, two)),
        None,
    )
}
/// Calculate one chart with `active_points` in place of the subject's own list.
pub(super) fn single_tracking(
    subject: SubjectRef<'_>,
    active_points: &[AstrologicalPoint],
    options: &AspectOptions,
) -> Result<Vec<Aspect>> {
    let (aspects, _, _) = calculate(
        SubjectInputRef::Tracking {
            subject,
            active_points,
        },
        None,
        options,
        FixedAspectSubjects::default(),
        &BUILT_IN_SETTINGS,
        &|one, two| Ok(difdeg2n(one, two)),
        None,
    )?;
    Ok(aspects)
}
pub(super) fn dual_ref<'a>(
    first: SubjectRef<'a>,
    second: SubjectRef<'a>,
    options: &AspectOptions,
    first_fixed: bool,
    second_fixed: bool,
) -> Result<BorrowedDualAspects<'a>> {
    dual_with_settings(
        first,
        second,
        options,
        FixedAspectSubjects {
            first: first_fixed,
            second: second_fixed,
        },
        &BUILT_IN_SETTINGS,
        &|one, two| Ok(difdeg2n(one, two)),
        None,
    )
}
pub(super) fn dual_ref_with_diagnostics<'a>(
    first: SubjectRef<'a>,
    second: SubjectRef<'a>,
    options: &AspectOptions,
    first_fixed: bool,
    second_fixed: bool,
    diagnostics: &dyn Fn(AspectDiagnostic) -> Result<()>,
) -> Result<BorrowedDualAspects<'a>> {
    dual_with_settings(
        first,
        second,
        options,
        FixedAspectSubjects {
            first: first_fixed,
            second: second_fixed,
        },
        &BUILT_IN_SETTINGS,
        &|one, two| Ok(difdeg2n(one, two)),
        Some(diagnostics),
    )
}
pub(super) fn single(subject: &Subject, options: &AspectOptions) -> Result<SingleChartAspects> {
    let result = single_ref(subject.into(), options)?;
    Ok(SingleChartAspects {
        subject: subject.clone(),
        aspects: result.aspects,
        active_points: result.active_points,
        active_aspects: result.active_aspects,
    })
}
pub(super) fn dual(
    first: &Subject,
    second: &Subject,
    options: &AspectOptions,
    first_fixed: bool,
    second_fixed: bool,
) -> Result<DualChartAspects> {
    let result = dual_ref(
        first.into(),
        second.into(),
        options,
        first_fixed,
        second_fixed,
    )?;
    Ok(DualChartAspects {
        first_subject: first.clone(),
        second_subject: second.clone(),
        aspects: result.aspects,
        active_points: result.active_points,
        active_aspects: result.active_aspects,
    })
}
pub(super) fn single_alias(
    subject: &Subject,
    options: &AspectOptions,
) -> Result<SingleChartAspects> {
    single(subject, options)
}
pub(super) fn dual_alias(
    first: &Subject,
    second: &Subject,
    options: &AspectOptions,
) -> Result<DualChartAspects> {
    dual(first, second, options, false, false)
}

/// Calculate stored declinations without ephemeris work or frame restrictions.
fn declination_calculate<'a>(
    first: SubjectInputRef<'a>,
    second: Option<SubjectInputRef<'a>>,
    wanted: Option<&[String]>,
    orb: f64,
    settings: &RuntimeSettings,
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<Vec<Aspect>> {
    if !orb.is_finite() || orb < 0.0 {
        return Err(KerykeionError::InvalidConfiguration(
            "orb must be a finite non-negative number".into(),
        ));
    }
    let stars = stars(first, second);
    let celestial = celestial(settings, &stars);
    let choose = |subject: SubjectInputRef<'_>| {
        let mut names = active(subject);
        if let Some(wanted) = wanted {
            names = find_common_active_points(&names, wanted)
        };
        for name in &stars {
            if !names.contains(name) {
                names.push(name.clone())
            }
        }
        names
    };
    let points_a = selected_points(first, &choose(first), &celestial, diagnostics)?;
    let points_b = if let Some(second) = second {
        selected_points(second, &choose(second), &celestial, diagnostics)?
    } else {
        points_a.clone()
    };
    let ids: HashMap<_, _> = celestial
        .iter()
        .map(|point| (point.name.as_str(), point.id))
        .collect();
    let mut result = Vec::new();
    for (i, one) in points_a.iter().enumerate() {
        for two in points_b
            .iter()
            .skip(if second.is_some() { 0 } else { i + 1 })
        {
            let (Some(dec_a), Some(dec_b)) = (one.declination(), two.declination()) else {
                continue;
            };
            if second.is_none() && artifact(settings, one.name(), two.name()) {
                continue;
            }
            if stars.iter().any(|name| name == one.name())
                && stars.iter().any(|name| name == two.name())
            {
                continue;
            }
            let same = (dec_a >= 0.0) == (dec_b >= 0.0);
            let parallel = (dec_a - dec_b).abs();
            let contra = (dec_a + dec_b).abs();
            let (name, diff) = if same && parallel <= orb {
                ("parallel", parallel)
            } else if !same && contra <= orb {
                ("contra-parallel", contra)
            } else {
                continue;
            };
            let rounded = crate::foundation::numbers::round_half_even(diff, 6);
            result.push(Aspect {
                p1_name: one.name().to_owned(),
                p1_owner: first.name().into(),
                p1_abs_pos: one.abs_pos(),
                p2_name: two.name().to_owned(),
                p2_owner: second.unwrap_or(first).name().into(),
                p2_abs_pos: two.abs_pos(),
                aspect: name.into(),
                orbit: rounded,
                aspect_degrees: 0,
                diff: rounded,
                p1: ids.get(one.name()).copied().unwrap_or(0),
                p2: ids.get(two.name()).copied().unwrap_or(0),
                p1_speed: 0.0,
                p2_speed: 0.0,
                aspect_movement: AspectMovement::Static,
            });
        }
    }
    Ok(result)
}
/// Calculate stored declinations through the common minimal-input pair loop.
pub fn declination_with_settings<'a>(
    first: SubjectRef<'a>,
    second: Option<SubjectRef<'a>>,
    wanted: Option<&[String]>,
    orb: f64,
    settings: &RuntimeSettings,
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<Vec<Aspect>> {
    declination_calculate(
        first.into(),
        second.map(Into::into),
        wanted,
        orb,
        settings,
        diagnostics,
    )
}

/// Calculate stored declinations from only the consumed boundary values.
/// Units, ordering and errors match [`declination_with_settings`].
pub fn declination_inputs_with_settings<'a>(
    first: &'a AspectSubjectInput,
    second: Option<&'a AspectSubjectInput>,
    wanted: Option<&[String]>,
    orb: f64,
    settings: &RuntimeSettings,
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<Vec<Aspect>> {
    declination_calculate(
        first.into(),
        second.map(Into::into),
        wanted,
        orb,
        settings,
        diagnostics,
    )
}

pub(super) fn single_declination(
    subject: &Subject,
    wanted: Option<&[String]>,
    orb: f64,
) -> Result<Vec<Aspect>> {
    declination_with_settings(
        subject.into(),
        None,
        wanted,
        orb,
        &BUILT_IN_SETTINGS,
        None,
    )
}
pub(super) fn dual_declination(
    first: &Subject,
    second: &Subject,
    wanted: Option<&[String]>,
    orb: f64,
) -> Result<Vec<Aspect>> {
    declination_with_settings(
        first.into(),
        Some(second.into()),
        wanted,
        orb,
        &BUILT_IN_SETTINGS,
        None,
    )
}

#[cfg(test)]
mod celestial_tests {
    use super::*;

    #[test]
    fn absent_stars_borrow_the_captured_custom_table() {
        let mut settings = RuntimeSettings::default();
        settings.celestial.swap(0, 1);
        settings.celestial[0].id = 4321;
        settings.celestial[0].label = "Caller label".into();
        let result = celestial(&settings, &[]);
        assert!(std::ptr::eq(result.as_ptr(), settings.celestial.as_ptr()));
        assert_eq!(result.as_ref(), settings.celestial);
    }

    #[test]
    fn star_entries_preserve_custom_order_duplicates_and_input_ids() {
        let mut settings = RuntimeSettings::default();
        settings.celestial.swap(0, 1);
        settings.celestial[0].id = 4321;
        let original = settings.celestial.clone();
        let stars = ["Sun", "Sirius", "Sirius", "名前_Star"].map(str::to_owned);
        let result = celestial(&settings, &stars);
        assert_eq!(&result[..original.len()], original);
        assert_eq!(
            result[original.len()..]
                .iter()
                .map(|setting| { (setting.id, setting.name.as_str(), setting.label.as_str()) })
                .collect::<Vec<_>>(),
            [
                (1001, "Sirius", "Sirius"),
                (1002, "Sirius", "Sirius"),
                (1003, "名前_Star", "名前 Star")
            ]
        );
        assert_eq!(settings.celestial, original);
    }
}
