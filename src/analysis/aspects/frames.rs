//! Typed ordered intersection and common reference-frame checks.

/// Prefix of a zodiac mismatch.
const ZODIAC_PREFIX: &str = "Both subjects must share the same zodiac_type to be compared (got ";
/// Shared mismatch separator.
const AND: &str = " and ";
/// Suffix of a zodiac mismatch.
const ZODIAC_SUFFIX: &str = "); a Tropical chart and a Sidereal chart measure longitudes from different zero points, so their aspects would be meaningless.";
/// Prefix of a perspective mismatch.
const PERSPECTIVE_PREFIX: &str =
    "Both subjects must share the same perspective_type to be compared (got ";
/// Prefix of a sidereal-mode mismatch.
const MODE_PREFIX: &str = "Both subjects must share the same sidereal_mode to be compared (got ";
/// Shared perspective/mode suffix.
const PERIOD_SUFFIX: &str = ").";
/// Original custom-ayanamsa mismatch text.
const CUSTOM_ERROR: &str =
    "Both subjects must share the same custom ayanamsa (t0 and offset) to be compared.";
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::SubjectRef;
use std::collections::HashSet;

pub(super) fn common(first: &[String], second: &[String]) -> Vec<String> {
    let second: HashSet<_> = second.iter().collect();
    let mut seen = HashSet::new();
    first
        .iter()
        .filter(|name| second.contains(name) && seen.insert(*name))
        .cloned()
        .collect()
}
fn mismatch(prefix: &str, first: &str, second: &str, suffix: &str) -> KerykeionError {
    KerykeionError::InvalidConfiguration(format!(
        "{prefix}{}{and}{}{suffix}",
        crate::foundation::utilities::python_repr_str(first),
        crate::foundation::utilities::python_repr_str(second),
        and = AND
    ))
}
pub(super) fn same_frame<'a>(
    first: impl Into<SubjectRef<'a>>,
    second: impl Into<SubjectRef<'a>>,
) -> Result<()> {
    let first: SubjectRef<'a> = first.into();
    let second: SubjectRef<'a> = second.into();
    same_frame_values(first.into(), second.into())
}

pub(super) fn same_frame_values(
    first: super::inputs::AspectFrame,
    second: super::inputs::AspectFrame,
) -> Result<()> {
    if first.zodiac_type != second.zodiac_type {
        return Err(mismatch(
            ZODIAC_PREFIX,
            &first.zodiac_type.to_string(),
            &second.zodiac_type.to_string(),
            ZODIAC_SUFFIX,
        ));
    }
    if first.perspective_type != second.perspective_type {
        return Err(mismatch(
            PERSPECTIVE_PREFIX,
            &first.perspective_type.to_string(),
            &second.perspective_type.to_string(),
            PERIOD_SUFFIX,
        ));
    }
    if first.zodiac_type == crate::foundation::enums::ZodiacType::Sidereal {
        let one = first.sidereal_mode;
        let two = second.sidereal_mode;
        if one != two {
            let repr = |value: Option<crate::foundation::systems::SiderealMode>| {
                value.map_or_else(
                    || "None".into(),
                    |value| crate::foundation::utilities::python_repr_str(&value.to_string()),
                )
            };
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{}{}{}{}{}",
                MODE_PREFIX,
                repr(one),
                AND,
                repr(two),
                PERIOD_SUFFIX
            )));
        }
        if one.is_some_and(|mode| mode.to_string() == "USER")
            && (first.custom_ayanamsa_t0 != second.custom_ayanamsa_t0
                || first.custom_ayanamsa_ayan_t0 != second.custom_ayanamsa_ayan_t0)
        {
            return Err(KerykeionError::InvalidConfiguration(CUSTOM_ERROR.into()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::enums::ZodiacType;
    use crate::foundation::models::Subject;

    /// Borrow the existing pinned synthetic subject input; no backend runs.
    fn subject() -> Subject {
        serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-aspects/first_subject.json"
        )))
        .expect("existing synthetic subject fixture")
    }

    #[test]
    fn common_names_follow_first_order_and_collapse_duplicates() {
        let first = ["Moon", "Sun", "Moon"].map(str::to_owned);
        let second = ["Sun", "Moon"].map(str::to_owned);
        assert_eq!(common(&first, &second), ["Moon", "Sun"]);
    }

    #[test]
    fn native_frame_error_uses_source_cached_value_representation() {
        let first = subject();
        let mut second = first.clone();
        second.zodiac_type = ZodiacType::Sidereal;
        let Err(KerykeionError::InvalidConfiguration(message)) = same_frame(&first, &second) else {
            panic!("incompatible native frames must be refused");
        };
        assert_eq!(
            message,
            format!(
                "{}'Tropical'{}'Sidereal'{}",
                ZODIAC_PREFIX, AND, ZODIAC_SUFFIX
            )
        );
    }
}
