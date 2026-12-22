//! Shared ordered house-fallback selection and effective-field policy.

/// Return the first matching record through a lazy fallible predicate.
/// Iteration and predicate errors stop at their original stage; no snapshot,
/// mutation, house calculation or coercion is performed.
///
/// ```
/// use kerykeion_core::foundation::models::house_defaults::first_matching;
/// let records = [Ok(1), Ok(2), Err("unread later record")];
/// assert_eq!(first_matching(records, |n| Ok(*n == 2)), Ok(Some(2)));
/// ```
pub fn first_matching<R, E>(
    records: impl IntoIterator<Item = Result<R, E>>,
    mut matches: impl FnMut(&R) -> Result<bool, E>,
) -> Result<Option<R>, E> {
    for record in records {
        let record = record?;
        if matches(&record)? {
            return Ok(Some(record));
        }
    }
    Ok(None)
}

/// Choose an effective field only when a record and a truthy value exist.
/// The value is read separately for truth and return, preserving live rereads.
/// Caller failures propagate; typed APIs may project their established domain.
pub fn effective<R, E>(
    present: bool,
    truth: impl FnOnce() -> Result<bool, E>,
    selected: impl FnOnce() -> Result<R, E>,
    requested: impl FnOnce() -> Result<R, E>,
) -> Result<R, E> {
    if present && truth()? {
        selected()
    } else {
        requested()
    }
}

/// Index of the first fallback whose requested identifier describes this ring.
/// Only declared identifier strings are compared; no chart geometry is calculated.
pub fn matching_index(identifiers: &[String], requested: &str) -> Option<usize> {
    match first_matching(
        identifiers
            .iter()
            .enumerate()
            .map(Ok::<_, std::convert::Infallible>),
        |(_, identifier)| Ok(identifier.as_str() == requested),
    ) {
        Ok(record) => record.map(|(index, _)| index),
        Err(error) => match error {},
    }
}

/// Select a nonempty supplied field, leaving absence for the boundary's fallback read.
/// This shares the typed subject accessor's effective-field decision.
pub fn effective_text(selected: Option<&str>) -> Option<&str> {
    match effective(
        selected.is_some(),
        || Ok::<_, std::convert::Infallible>(selected.is_some_and(|value| !value.is_empty())),
        || Ok(selected),
        || Ok(None),
    ) {
        Ok(value) => value,
        Err(error) => match error {},
    }
}

#[cfg(test)]
mod tests {
    use super::{effective, first_matching};
    use std::cell::RefCell;

    #[test]
    fn selected_record_does_not_consume_later_iterator_failure() {
        let rows = [Ok(1), Ok(2), Err("later failure")];
        assert_eq!(first_matching(rows, |value| Ok(*value == 2)), Ok(Some(2)));
        assert_eq!(
            first_matching([Err::<i32, _>("first failure")], |_| Ok(true)),
            Err("first failure")
        );
    }

    #[test]
    fn effective_field_runs_only_the_source_truth_and_selected_branch() {
        for (present, truth, expected) in [
            (true, true, "selected"),
            (true, false, "requested"),
            (false, true, "requested"),
        ] {
            let calls = RefCell::new(Vec::new());
            let result = effective(
                present,
                || {
                    calls.borrow_mut().push("truth");
                    Ok::<_, ()>(truth)
                },
                || {
                    calls.borrow_mut().push("selected");
                    Ok("selected")
                },
                || {
                    calls.borrow_mut().push("requested");
                    Ok("requested")
                },
            )
            .unwrap();
            assert_eq!(result, expected);
            assert_eq!(
                *calls.borrow(),
                if present {
                    vec!["truth", expected]
                } else {
                    vec!["requested"]
                }
            );
        }
    }
}
