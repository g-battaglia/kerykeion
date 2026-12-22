//! Analysis-command validations.
//!
//! This module ports the pure validation semantics the pinned
//! `kerykeion-cli` 6.0.3 `commands/analysis.py` handlers enforce after
//! resolving the stored subjects but before touching the factories: the
//! `aspects` declination/ecliptic exclusions and axis-orb rule, the
//! `dominants` method allowlist (validated against what the library itself
//! reports, like the pin) and `--custom-weights` shape, and the
//! `relationship-score` `use_only_major_aspects` mapping. Every failure
//! message is byte-exact with the pinned `ValueError` text, carried as
//! [`KerykeionError::InvalidConfiguration`] (the typed analogue of invalid
//! CLI input).
//!
//! An absent flag is represented by `None`.
//!
//! The shared lossless JSON decoder now supplies the same default grammar,
//! extended-number admission and JSON syntax messages used by standalone
//! settings/analysis consumers. The public serde-map result is a separate
//! checked projection: extended floats, arbitrary integers and surrogate strings
//! must remain explicit capacity failures rather than null/coerced values.
//! Method resolution retains its legacy first-match behavior for duplicate
//! case-insensitive names; current command orchestration uses its shared
//! last-value mapping owner instead.
//!
//! Reference: `validation/references/reference-cli-analysis/cases.json`, dumped by
//! `tools/reference/dump_cli_analysis_reference.py` by running the real pinned
//! handlers (stubbed `kerykeion_cli` / `kerykeion` imports, an
//! AST-extracted `DominantsFactory.available_methods`, queued stub
//! subjects, no backend import).
//!
//! # Examples
//!
//! ```rust
//! use kerykeion_cli::call::cli_analysis::{check_axis_orb_limit, resolve_use_only_major};
//!
//! assert!(check_axis_orb_limit(Some(0.0)).is_err());
//! assert_eq!(resolve_use_only_major(Some(true)), Some(false));
//! ```

use crate::call::cli_validation::py_repr;
use kerykeion_core::analysis::dominants::DominantsFactory;
use kerykeion_core::foundation::error::{KerykeionError, Result};

/// Shared declination exclusion suffix for typed and live command validation.
pub const DECLINATION_SUFFIX: &str =
    " does not apply to declination aspects; they use a single --orb and have no per-aspect table.";
/// Shared refusal when an ecliptic command receives a declination-only orb.
pub const ECLIPTIC_ORB_ERROR: &str = "--orb applies to --declinations; for ecliptic aspects give the orb per aspect, e.g. --aspects trine:6.";
/// Shared nonpositive axis-orb diagnostic; NaN retains the original comparison.
pub const AXIS_ORB_ERROR: &str = "--axis-orb-limit must be a positive number.";
/// Shared custom-weight object refusal after JSON decoding.
pub const WEIGHTS_OBJECT_ERROR: &str =
    "--custom-weights must be a JSON object, e.g. '{\"Sun\": 1.5}'.";

/// The `aspects --declinations` exclusions: no per-aspect table there.
///
/// With declinations the CLI rejects `--aspects` and `--axis-orb-limit` in
/// source order (the first rejected flag names the error, so giving both
/// names `--aspects`); a single `--orb` is the only orb those aspects take.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text (`{flag} does not apply to declination aspects; they use a single
/// --orb and have no per-aspect table.`) when either flag was given.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_analysis::check_declination_exclusions;
///
/// assert!(check_declination_exclusions(Some(&["trine".to_owned()]), None).is_err());
/// assert!(check_declination_exclusions(None, None).is_ok());
/// ```
pub fn check_declination_exclusions(
    aspect_list: Option<&[String]>,
    axis_orb_limit: Option<f64>,
) -> Result<()> {
    let rejected = if aspect_list.is_some() {
        Some("--aspects")
    } else if axis_orb_limit.is_some() {
        Some("--axis-orb-limit")
    } else {
        None
    };
    if let Some(flag) = rejected {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "{flag}{DECLINATION_SUFFIX}"
        )));
    }
    Ok(())
}

/// Ecliptic `aspects` take no single `--orb`.
///
/// That flag belongs to `--declinations`; ecliptic orbs travel per aspect
/// (`--aspects trine:6`).
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when `--orb` was given.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_analysis::check_ecliptic_orb;
///
/// assert!(check_ecliptic_orb(Some(1.0)).is_err());
/// assert!(check_ecliptic_orb(None).is_ok());
/// ```
pub fn check_ecliptic_orb(orb: Option<f64>) -> Result<()> {
    if orb.is_some() {
        return Err(KerykeionError::InvalidConfiguration(
            ECLIPTIC_ORB_ERROR.to_owned(),
        ));
    }
    Ok(())
}

/// An `aspects` `--axis-orb-limit` is positive.
///
/// This pins the refusal the pin's `aspects` handler raises before the
/// factory call; the `relationship-score` command passes its own
/// `--axis-orb-limit` straight to the factory. The `call` chart-data path
/// also uses this check.
/// `None` ("flag not given") passes through; the source raises invalid input
/// (exit 4), not a library error, for non-positive values.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text (`--axis-orb-limit must be a positive number.`) for zero or
/// negative values.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_analysis::check_axis_orb_limit;
///
/// assert_eq!(check_axis_orb_limit(Some(2.0)).expect("valid"), Some(2.0));
/// assert!(check_axis_orb_limit(Some(0.0)).is_err());
/// ```
pub fn check_axis_orb_limit(value: Option<f64>) -> Result<Option<f64>> {
    if value.is_some_and(|limit| limit <= 0.0) {
        return Err(KerykeionError::InvalidConfiguration(
            AXIS_ORB_ERROR.to_owned(),
        ));
    }
    Ok(value)
}

/// A `dominants --method` against the methods the library reports.
///
/// `None` ("flag not given") passes through, leaving the library default to
/// decide. Matching strips surrounding whitespace and folds case, like the
/// pin (`method.strip().lower()`); the returned name is the canonical
/// library spelling from [`DominantsFactory::available_methods`], so a new
/// strategy works the day it ships without touching this function. When two
/// reported names differ only by case the first spelling wins here while the
/// pin's `{name.lower(): name}` comprehension keeps the last (documented
/// adaptation above; the shipped table has no such duplicates).
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text (`--method must be one of ..., got {method!r}`) for unknown names.
/// The rendered value is the as-given flag text (no strip/lower applied),
/// mirrored here with the crate's CPython-`repr` helper over the raw input.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_analysis::resolve_dominants_method;
///
/// assert_eq!(resolve_dominants_method(Some("MODERN")).expect("valid"), Some("modern"));
/// assert!(resolve_dominants_method(Some("vedic")).is_err());
/// ```
pub fn resolve_dominants_method(method: Option<&str>) -> Result<Option<&'static str>> {
    let Some(raw) = method else {
        return Ok(None);
    };
    let available = DominantsFactory::available_methods();
    let key = raw.trim().to_lowercase();
    for name in available {
        if name.to_lowercase() == key {
            return Ok(Some(name));
        }
    }
    Err(KerykeionError::InvalidConfiguration(format!(
        "--method must be one of {}, got {}",
        available.join(", "),
        py_repr(raw)
    )))
}

/// A `dominants --custom-weights` JSON object.
///
/// `None` ("flag not given") passes through; anything else must decode to a
/// JSON object (numbers keyed by point name, e.g. `'{"Sun": 1.5}'`).
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] for JSON syntax errors,
/// non-object values, or values that cannot be represented without loss by the
/// public serde-map return type. Syntax diagnostics use the decoder's message;
/// recursion/integer limits propagate separately, without a JSON syntax label.
/// Extended numbers are decoded first, so top-level NaN/Infinity reach the same
/// object-admission error as the default Python decoder.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_analysis::parse_custom_weights;
///
/// let weights = parse_custom_weights(Some(r#"{"Sun": 1.5}"#)).expect("valid").expect("object");
/// assert_eq!(weights["Sun"], 1.5);
/// assert!(parse_custom_weights(Some("[1, 2]")).is_err());
/// ```
pub fn parse_custom_weights(
    raw: Option<&str>,
) -> Result<Option<serde_json::Map<String, serde_json::Value>>> {
    let Some(text) = raw else {
        return Ok(None);
    };
    let value = decode_weight_object(text)?;
    let projected = value
        .value()
        .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    let serde_json::Value::Object(map) = projected else {
        unreachable!("object projection")
    };
    Ok(Some(map))
}

pub(crate) fn decode_weight_object(text: &str) -> Result<kerykeion_core::foundation::json::Value> {
    use kerykeion_core::foundation::json::{Value, decode};
    let value = decode(text).map_err(|error| {
        KerykeionError::InvalidConfiguration(format!(
            "--custom-weights is not valid JSON ({error}); expected an object like '{{\"Sun\": 1.5}}'."
        ))
    })?;
    if matches!(value, Value::Object(_)) {
        return Ok(value);
    }
    Err(KerykeionError::InvalidConfiguration(
        WEIGHTS_OBJECT_ERROR.to_owned(),
    ))
}

/// The `relationship-score --all-aspects` flag as the library parameter.
///
/// `None` ("flag not given") stays `None` (the library default decides);
/// otherwise the factory's `use_only_major_aspects` is the negation — asking
/// for all aspects disables the majors-only restriction.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_analysis::resolve_use_only_major;
///
/// assert_eq!(resolve_use_only_major(None), None);
/// assert_eq!(resolve_use_only_major(Some(false)), Some(true));
/// ```
#[must_use]
pub const fn resolve_use_only_major(all_aspects: Option<bool>) -> Option<bool> {
    match all_aspects {
        None => None,
        Some(all) => Some(!all),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declination_exclusions_name_first_rejected_flag() {
        let aspects = ["trine".to_owned()];
        let err =
            check_declination_exclusions(Some(&aspects), Some(2.0)).expect_err("both rejected");
        assert!(
            matches!(err, KerykeionError::InvalidConfiguration(text) if text.starts_with("--aspects"))
        );
        assert!(check_declination_exclusions(None, Some(2.0)).is_err());
    }

    #[test]
    fn dominants_method_matches_like_the_pin() {
        assert_eq!(
            resolve_dominants_method(Some(" elemental ")).expect("spaced"),
            Some("elemental")
        );
        assert_eq!(resolve_dominants_method(None).expect("unset"), None);
        assert!(resolve_dominants_method(Some("")).is_err());
    }

    #[test]
    fn custom_weights_accepts_objects_only() {
        let weights = parse_custom_weights(Some(r#"{"Sun": 1.5, "Moon": 2}"#))
            .expect("valid")
            .expect("object");
        assert_eq!(weights.len(), 2);
        assert!(parse_custom_weights(Some("1.5")).is_err());
        assert!(parse_custom_weights(None).expect("unset").is_none());
        let err = parse_custom_weights(Some("not-json")).expect_err("invalid JSON");
        match err {
            KerykeionError::InvalidConfiguration(text) => {
                assert!(text.starts_with("--custom-weights is not valid JSON ("));
                assert!(text.ends_with("); expected an object like '{\"Sun\": 1.5}'."));
            }
            other => panic!("expected InvalidConfiguration, got {other:?}"),
        }
        for special in ["NaN", "Infinity", "-Infinity"] {
            let error = parse_custom_weights(Some(special)).unwrap_err();
            assert!(
                matches!(error, KerykeionError::InvalidConfiguration(ref message)
                if message.starts_with("--custom-weights is not valid JSON ("))
            );
        }
    }

    #[test]
    fn use_only_major_negates_when_given() {
        assert_eq!(resolve_use_only_major(Some(true)), Some(false));
        assert_eq!(resolve_use_only_major(Some(false)), Some(true));
    }
}
