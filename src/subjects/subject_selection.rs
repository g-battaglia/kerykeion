//! Typed perspective declarations and ordered selection exclusions.

/// Apply one ordered exclusion pass over caller-specific collection primitives.
///
/// Collect dropped values, warn before recollecting survivors, then refuse an
/// emptied selection. Predicate/iterator/logger errors propagate at their source
/// stage. A warning can mutate the collections used by the second pass.
pub fn exclude<C, E>(
    mut points: C,
    mut collect: impl FnMut(&C, bool) -> Result<C, E>,
    mut truth: impl FnMut(&C) -> Result<bool, E>,
    mut warning: impl FnMut(&C) -> Result<(), E>,
    mut emptied: impl FnMut(&C) -> E,
) -> Result<C, E> {
    let dropped = collect(&points, true)?;
    if truth(&dropped)? {
        warning(&dropped)?;
        let remaining = collect(&points, false)?;
        if !truth(&remaining)? {
            return Err(emptied(&dropped));
        }
        points = remaining;
    }
    Ok(points)
}

/// Center point names for a captured canonical perspective spelling.
///
/// This uses the existing Perspective owner; absent or unknown spellings have
/// no center, as do barycentric frames. Names are returned in declaration order
/// and this service performs no ephemeris work or configuration discovery.
pub fn perspective_center_names(perspective: Option<&str>) -> Vec<&'static str> {
    perspective
        .and_then(|value| crate::foundation::systems::Perspective::parse(value).ok())
        .and_then(crate::foundation::systems::Perspective::center_point)
        .map(|point| point.as_str())
        .into_iter()
        .collect()
}

/// Native IDs of geocentric-only bodies from the canonical public point table.
///
/// Preserve the standard planet declaration's order and exclude synthetic south
/// nodes/points without an SDK body. This immutable declaration has no backend
/// state, namespace reads, IO or caller callbacks.
pub fn native_geocentric_body_ids() -> Vec<i32> {
    crate::configuration::settings::STANDARD_PLANETS_ORDERED
        .iter()
        .filter(|(point, _)| crate::configuration::settings::GEOCENTRIC_ONLY_POINTS.contains(point))
        .map(|(_, id)| *id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typed_centers_and_geocentric_ids_keep_canonical_declarations() {
        assert_eq!(
            perspective_center_names(Some("Apparent Geocentric")),
            ["Earth"]
        );
        assert_eq!(perspective_center_names(Some("Heliocentric")), ["Sun"]);
        assert_eq!(perspective_center_names(Some("Selenocentric")), ["Moon"]);
        assert!(perspective_center_names(Some("Barycentric")).is_empty());
        assert!(perspective_center_names(None).is_empty());
        assert!(perspective_center_names(Some("unknown")).is_empty());
        assert_eq!(native_geocentric_body_ids(), [10, 11, 12, 13, 21, 22]);
    }
}
