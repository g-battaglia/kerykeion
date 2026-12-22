//! Lazy first-name selection shared by typed lists/chords and live generators.
//!
//! Selection stops at the first equal name even when its degree/color is None
//! or empty. Iteration, getter and comparison errors retain their current stage.

/// Advance to the first matching row, retaining it through the yielded value.
///
/// The current row stays alive until the next iterator step before replacement,
/// matching the source generator's local assignment. The caller retains the
/// returned row while suspended; exhaustion drops it before reporting no value.
pub fn first_named<V, E>(
    mut next: impl FnMut() -> Result<Option<V>, E>,
    mut matches: impl FnMut(&V) -> Result<bool, E>,
    mut value: impl FnMut(&V) -> Result<V, E>,
) -> Result<Option<(V, V)>, E> {
    let mut current = None;
    while let Some(row) = next()? {
        let row = &*current.insert(row);
        if matches(row)? {
            let selected = value(row)?;
            return Ok(current.take().map(|row| (row, selected)));
        }
    }
    drop(current);
    Ok(None)
}
