//! Typed CSS substitution pass loop.

/// Execute the shared pass state machine over a supplied finite pass iterator.
///
/// Each step returns `None` for a search miss/fixed point, or the changed value.
/// Iterator and step failures propagate. Exhaustion alone signals the warning,
/// including an empty custom iterator, as Python's `for ... else` does.
pub fn passes<V, E>(
    mut value: V,
    mut next: impl FnMut() -> Result<bool, E>,
    mut step: impl FnMut(&V) -> Result<Option<V>, E>,
) -> Result<(V, bool), E> {
    while next()? {
        match step(&value)? {
            Some(changed) => value = changed,
            None => return Ok((value, false)),
        }
    }
    Ok((value, true))
}
