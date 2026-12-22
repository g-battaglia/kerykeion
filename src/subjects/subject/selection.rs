//! Point selection, perspective filtering and fixed-star redirects.
use crate::configuration::settings::{DEFAULT_ACTIVE_POINTS, GEOCENTRIC_ONLY_POINTS};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::Perspective;
use log::warn;

/// Admit explicit public point names before subject calculation.
///
/// Valid names retain their order and duplicates, including legacy star aliases
/// handled by selection. All unknown names are reported together, in input
/// order, using the public factory diagnostic. An empty list is left to the
/// existing selection policy; this function performs no backend work.
pub fn birth_active_points(names: Vec<String>) -> Result<Vec<AstrologicalPoint>> {
    let (points, unknown) = split_point_names(names);
    reject_unknown_points(&unknown)?;
    Ok(points)
}

fn split_point_names(names: Vec<String>) -> (Vec<AstrologicalPoint>, Vec<String>) {
    let mut points = Vec::with_capacity(names.len());
    let mut unknown = Vec::new();
    for name in names {
        match name.parse() {
            Ok(point) => points.push(point),
            Err(_) => unknown.push(crate::foundation::utilities::python_repr_str(&name)),
        }
    }
    (points, unknown)
}

fn reject_unknown_points(unknown: &[String]) -> Result<()> {
    if !unknown.is_empty() {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "Unknown active_points [{}]: not valid astrological points (and not fixed star names, which are redirected to active_fixed_stars). Check the AstrologicalPoint literal in kerykeion.schemas.literals for valid names.",
            unknown.join(", ")
        )));
    }
    Ok(())
}

/// The resolved point and star inputs of a public birth call.
///
/// Selection warnings run once, before configuration and civil preparation.
/// Pass the result to [`super::prepare_subject_birth_with_selection`] to
/// preserve that order without repeating selection.
pub struct BirthPointSelection {
    pub(super) active_points: Vec<AstrologicalPoint>,
    pub(super) fixed_stars: Vec<String>,
    perspective: Option<Perspective>,
}

impl BirthPointSelection {
    /// Resolve public names, using defaults when the point list is absent.
    ///
    /// An unrecognized perspective has no center and removes geocentric-only
    /// points before its name is validated. The warning uses the supplied
    /// spelling. `catalog_contains` checks immutable star names and slugs
    /// without acquiring positions. Legacy aliases also remain accepted.
    /// Empty selections, unknown names and warning failures propagate.
    pub fn from_names(
        names: Option<Vec<String>>,
        perspective: &str,
        fixed_stars: Option<Vec<String>>,
        catalog_contains: impl Fn(&str) -> bool,
        warning: &mut dyn FnMut(&str) -> Result<()>,
    ) -> Result<Self> {
        let mut unknown = Vec::new();
        let mut redirected = Vec::new();
        let points = if let Some(names) = names {
            let mut points = Vec::with_capacity(names.len());
            for name in names {
                match name.parse::<AstrologicalPoint>() {
                    Ok(point) if point.is_legacy_star_alias() => redirected.push(name),
                    Ok(point) => points.push(point),
                    Err(_) if catalog_contains(&name) => redirected.push(name),
                    Err(_) => unknown.push(crate::foundation::utilities::python_repr_str(&name)),
                }
            }
            points
        } else {
            DEFAULT_ACTIVE_POINTS.to_vec()
        };
        let mut fixed_stars = fixed_stars.unwrap_or_default();
        let parsed_perspective = Perspective::parse(perspective).ok();
        let active_points = resolve_points(
            points,
            redirected,
            &unknown,
            parsed_perspective,
            perspective,
            &mut fixed_stars,
            warning,
        )?;
        Ok(Self {
            active_points,
            fixed_stars,
            perspective: parsed_perspective,
        })
    }

    /// Whether selection retained any explicit or redirected star names.
    pub fn has_fixed_stars(&self) -> bool {
        !self.fixed_stars.is_empty()
    }

    /// The recognized perspective, if any, used for the point selection.
    pub fn perspective(&self) -> Option<Perspective> {
        self.perspective
    }
}

// ---------------------------------------------------------------------------
// Active-point resolution
// ---------------------------------------------------------------------------

/// Resolve and validate the requested point list.
///
/// * `None` → [`DEFAULT_ACTIVE_POINTS`]; an explicit empty list raises
///   (empty would silently mean "no filter" downstream and compute a full
///   chart).
/// * Legacy fixed-star aliases (exactly the 23 v5.12 names — see
///   [`AstrologicalPoint::is_legacy_star_alias`]) are redirected to
///   `active_fixed_stars` with a warning; a list emptied by the redirect
///   raises.
/// * Unknown names raise (they would otherwise vanish from the chart).
/// * The perspective's center body (Earth/Sun/center planet) is dropped
///   with a warning — its position from itself is the origin, not a point.
///   Barycentric drops nothing (no single center body, like the pin's
///   empty-list arm).
/// * Geocentric-only points (nodes, Lilith/apogee variants) are dropped
///   with a warning outside Earth-centered perspectives.
///
/// Passes run in this order — empty, star redirect, center body,
/// geocentric-only — so the first refusal matches the pin's `from_birth_data`
/// sequence.
pub(super) fn resolve_active_points(
    requested: Option<Vec<AstrologicalPoint>>,
    perspective: Perspective,
    active_fixed_stars: &mut Vec<String>,
) -> Result<Vec<AstrologicalPoint>> {
    resolve_active_points_observing(requested, perspective, active_fixed_stars, &mut |message| {
        warn!(target: "kerykeion_core::subjects::subject", "{message}");
        Ok(())
    })
}

/// Apply the same selection policy with a language facade's warning sink.
pub(super) fn resolve_active_points_observing(
    requested: Option<Vec<AstrologicalPoint>>,
    perspective: Perspective,
    active_fixed_stars: &mut Vec<String>,
    warning: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<Vec<AstrologicalPoint>> {
    let mut points = requested.unwrap_or_else(|| DEFAULT_ACTIVE_POINTS.to_vec());
    let mut redirected = Vec::new();
    points.retain(|point| {
        if point.is_legacy_star_alias() {
            redirected.push(point.as_str().to_owned());
            false
        } else {
            true
        }
    });
    resolve_points(
        points,
        redirected,
        &[],
        Some(perspective),
        perspective.as_str(),
        active_fixed_stars,
        warning,
    )
}

fn resolve_points(
    mut points: Vec<AstrologicalPoint>,
    redirected: Vec<String>,
    unknown: &[String],
    perspective: Option<Perspective>,
    perspective_name: &str,
    active_fixed_stars: &mut Vec<String>,
    warning: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<Vec<AstrologicalPoint>> {
    if points.is_empty() && unknown.is_empty() && redirected.is_empty() {
        return Err(KerykeionError::EmptyActivePoints(
            "active_points is an empty list. Pass None (or omit it) to use DEFAULT_ACTIVE_POINTS, or list at least one point to calculate.".to_owned(),
        ));
    }

    if !redirected.is_empty() {
        let names = format!(
            "[{}]",
            redirected
                .iter()
                .map(|name| crate::foundation::utilities::python_repr_str(name))
                .collect::<Vec<_>>()
                .join(", ")
        );
        warning(&format!(
            "active_points no longer accepts fixed star names {names}; redirecting them to active_fixed_stars. Pass stars via the active_fixed_stars parameter instead."
        ))?;
        if points.is_empty() && unknown.is_empty() {
            return Err(KerykeionError::EmptyActivePoints(format!(
                "active_points contained only fixed star names {names}, which are redirected to active_fixed_stars, leaving no regular points. Include at least one regular point, or pass the stars via active_fixed_stars and omit active_points."
            )));
        }
        for name in redirected {
            if !active_fixed_stars.contains(&name) {
                active_fixed_stars.push(name);
            }
        }
    }

    reject_unknown_points(unknown)?;
    let perspective_label = || crate::foundation::utilities::python_repr_str(perspective_name);
    if let Some(center) = perspective.and_then(Perspective::center_point) {
        points = crate::subjects::subject_selection::exclude(
            points,
            |points, drop| {
                Ok(points
                    .iter()
                    .copied()
                    .filter(|point| (*point == center) == drop)
                    .collect::<Vec<_>>())
            },
            |points| Ok(!points.is_empty()),
            |dropped| {
                warning(&format!(
                    "Excluding {} from active_points: it is the center body of the {} perspective and has no position as seen from itself.",
                    point_names(dropped),
                    perspective_label()
                ))
            },
            |dropped| {
                KerykeionError::EmptyActivePoints(format!(
                    "active_points contained only {}, the center body of the {} perspective, which has no position as seen from itself. Include at least one other point or omit active_points.",
                    point_names(dropped),
                    perspective_label()
                ))
            },
        )?;
    }
    if !perspective.is_some_and(Perspective::is_earth_centred) {
        points = crate::subjects::subject_selection::exclude(
            points,
            |points, drop| {
                Ok(points
                    .iter()
                    .copied()
                    .filter(|point| GEOCENTRIC_ONLY_POINTS.contains(point) == drop)
                    .collect::<Vec<_>>())
            },
            |points| Ok(!points.is_empty()),
            |dropped| {
                warning(&format!(
                    "Excluding {} from active_points: geocentric-only points (lunar nodes, Lilith/apogee variants) have no meaning in the {} perspective.",
                    point_names(dropped),
                    perspective_label()
                ))
            },
            |dropped| {
                KerykeionError::EmptyActivePoints(format!(
                    "active_points contained only {}, which are geocentric-only points with no meaning in the {} perspective. Include at least one other point or omit active_points.",
                    point_names(dropped),
                    perspective_label()
                ))
            },
        )?;
    }

    Ok(points)
}

/// Canonical point spellings have no quotes or escapes in their declaration.
fn point_names(points: &[AstrologicalPoint]) -> String {
    format!(
        "[{}]",
        points
            .iter()
            .map(|point| format!("'{}'", point.as_str()))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
