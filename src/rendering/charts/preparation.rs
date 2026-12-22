//! Typed point selection over already converted optional point references.

/// Shared direct-attribute, fixed-star and midpoint precedence.
///
/// Direct values are retained even when falsy. Only a truthy fixed-star fallback
/// suppresses the midpoint lookup; callbacks are lazy and errors remain exact.
pub(super) fn choose_point<V, E>(
    direct: Option<V>,
    star: impl FnOnce() -> Result<Option<V>, E>,
    midpoint: impl FnOnce() -> Result<Option<V>, E>,
    truth: impl FnOnce(&V) -> Result<bool, E>,
) -> Result<Option<V>, E> {
    if direct.is_some() {
        return Ok(direct);
    }
    if let Some(star) = star()?
        && truth(&star)?
    {
        return Ok(Some(star));
    }
    midpoint()
}

#[cfg(test)]
mod tests {
    use super::choose_point;

    #[test]
    fn direct_falsy_point_suppresses_both_fallbacks() {
        let value = choose_point(
            Some(false),
            || -> Result<Option<bool>, ()> { panic!("star") },
            || panic!("midpoint"),
            |_| panic!("truth"),
        );
        assert_eq!(value, Ok(Some(false)));
    }

    #[test]
    fn falsy_star_falls_through_to_current_midpoint() {
        assert_eq!(
            choose_point(
                None,
                || Ok::<_, ()>(Some(false)),
                || Ok(Some(true)),
                |v| Ok(*v)
            ),
            Ok(Some(true))
        );
    }

    #[test]
    fn failed_star_truth_preserves_error_and_short_circuit() {
        assert_eq!(
            choose_point(
                None,
                || Ok(Some(true)),
                || panic!("midpoint"),
                |_| Err("truth")
            ),
            Err("truth")
        );
    }
}
