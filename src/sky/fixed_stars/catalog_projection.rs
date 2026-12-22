//! Typed catalog projection, text normalization and ordered lookup kernels.

/// Derive text fields before constructing one metadata record.
/// Caller types and raw optional values remain unchanged. Slug precedes
/// constellation; construction runs only after both derivations succeed.
/// Typed and live clients supply their current string/model primitives.
pub fn project_metadata<N: ?Sized, H, D, M, S, C, R, E>(
    name: &N,
    hip: &H,
    nomenclature: &D,
    magnitude: &M,
    slug: impl FnOnce(&N) -> Result<S, E>,
    constellation: impl FnOnce(&D) -> Result<C, E>,
    make: impl FnOnce(&N, S, &H, &D, &M, C) -> Result<R, E>,
) -> Result<R, E> {
    let slug = slug(name)?;
    let constellation = constellation(nomenclature)?;
    make(name, slug, hip, nomenclature, magnitude, constellation)
}

/// Apply the canonical strip and two ordered replacement services.
/// Case is retained; caller methods and their original failures remain live.
pub fn slug<V, E>(
    name: &V,
    strip: impl FnOnce(&V) -> Result<V, E>,
    mut replace: impl FnMut(&V, &str, &str) -> Result<V, E>,
) -> Result<V, E> {
    let value = strip(name)?;
    let value = replace(&value, " ", "_")?;
    replace(&value, "-", "_")
}

/// Resolve a nomenclature suffix through caller character/object services.
/// Length decisions, trailing uppercase component and candidate order match the
/// source; matches are tested again for truth after lookup. No bytes, catalog
/// data, metadata construction or backend service are inferred here.
pub fn constellation<V, M, E>(
    value: &V,
    present: impl FnOnce(&V) -> Result<bool, E>,
    short: impl FnOnce(&V) -> Result<bool, E>,
    mut slice: impl FnMut(&V, i64, Option<i64>) -> Result<V, E>,
    component: impl FnOnce(&V) -> Result<bool, E>,
    mut lookup: impl FnMut(&V) -> Result<M, E>,
    mut truth: impl FnMut(&M) -> Result<bool, E>,
) -> Result<Option<M>, E> {
    if !present(value)? || short(value)? {
        return Ok(None);
    }
    let mut candidates = vec![slice(value, -3, None)?];
    if component(value)? {
        candidates.push(slice(value, -4, Some(-1))?);
    }
    for suffix in candidates {
        let found = lookup(&suffix)?;
        if truth(&found)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

/// Find the first catalog record matching its slug or, only then, its name.
/// Iterator errors and field/predicate failures stop at the original stage.
/// Raw records survive unchanged; no copying, sorting, cache or normalization
/// is hidden in the search loop.
pub fn find_first<R, E>(
    records: impl IntoIterator<Item = Result<R, E>>,
    mut slug_matches: impl FnMut(&R) -> Result<bool, E>,
    mut name_matches: impl FnMut(&R) -> Result<bool, E>,
) -> Result<Option<R>, E> {
    for record in records {
        let record = record?;
        if slug_matches(&record)? || name_matches(&record)? {
            return Ok(Some(record));
        }
    }
    Ok(None)
}

/// Slice immutable UTF-8 text by character indices, without byte-boundary risk.
/// Negative start/stop indices count from the end; bounds clamp like string
/// slicing. This infallible primitive performs no suffix selection or lookup.
pub(super) fn character_slice(value: &str, start: i64, stop: Option<i64>) -> String {
    let chars: Vec<_> = value.chars().collect();
    let length = chars.len() as i64;
    let index = |n: i64| if n < 0 { (length + n).max(0) } else { n.min(length) } as usize;
    let start = index(start);
    let stop = stop.map_or(chars.len(), index).max(start);
    chars[start..stop].iter().collect()
}

/// Build slug and name sets in source order using supplied field primitives.
/// Stored slug separators/whitespace remain unchanged; only lower is applied.
/// Input collection is captured once, and the name pass starts after slug
/// construction completes. Errors propagate without starting the second pass.
pub fn lookup_sets<C: ?Sized, S, E>(
    catalog: &C,
    mut build: impl FnMut(&C, &'static str) -> Result<S, E>,
) -> Result<(S, S), E> {
    let slugs = build(catalog, "slug")?;
    let names = build(catalog, "name")?;
    Ok((slugs, names))
}

/// Check the canonical slug first and only inspect a name after a miss.
/// Query conversion/membership failures propagate at their original stage.
pub fn known_name<N: ?Sized, E>(
    name: &N,
    slug_match: impl FnOnce(&N) -> Result<bool, E>,
    name_match: impl FnOnce(&N) -> Result<bool, E>,
) -> Result<bool, E> {
    if slug_match(name)? {
        Ok(true)
    } else {
        name_match(name)
    }
}

#[cfg(test)]
mod tests {
    use super::{find_first, project_metadata};
    use std::cell::RefCell;
    #[test]
    fn slug_match_short_circuits_name_and_later_iterator_failure() {
        let effects = RefCell::new(Vec::new());
        let result = find_first(
            [Ok(1), Ok(2), Err("later failure")],
            |n| {
                effects.borrow_mut().push(("slug", *n));
                Ok(*n == 2)
            },
            |n| {
                effects.borrow_mut().push(("name", *n));
                Ok(false)
            },
        );
        assert_eq!(result, Ok(Some(2)));
        assert_eq!(*effects.borrow(), [("slug", 1), ("name", 1), ("slug", 2)]);
    }
    #[test]
    fn metadata_projection_derives_in_order_and_preserves_optional_fields() {
        let effects = RefCell::new(Vec::new());
        let result = project_metadata(
            "name",
            &None::<i32>,
            &Some("alLeo"),
            &None::<f64>,
            |name| {
                effects.borrow_mut().push("slug");
                Ok::<_, &str>(name.to_owned())
            },
            |nomenclature| {
                effects.borrow_mut().push("constellation");
                Ok(*nomenclature)
            },
            |name, slug, hip, nomenclature, magnitude, constellation| {
                effects.borrow_mut().push("model");
                Ok((
                    name.to_owned(),
                    slug,
                    *hip,
                    *nomenclature,
                    *magnitude,
                    constellation,
                ))
            },
        );
        assert_eq!(*effects.borrow(), ["slug", "constellation", "model"]);
        assert_eq!(
            result,
            Ok((
                "name".into(),
                "name".into(),
                None,
                Some("alLeo"),
                None,
                Some("alLeo")
            ))
        );
    }
}
