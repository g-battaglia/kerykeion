//! Technique-command validations.
//!
//! This module ports the pure validation semantics the pinned
//! `kerykeion-cli` 6.0.3 `commands/technique.py` handlers enforce after
//! resolving the stored subject but before touching the factories: the `zr`
//! `--levels` range, the `directions` aspect-angle allowlist (over the real
//! [`ASPECT_ANGLES`]), the `acg` `--lat-range` parse, the `heliacal`
//! moment/place guards, the `relocate` place guard and the `solar-arc`
//! target guard. Every failure message is byte-exact with the pinned
//! `ValueError` text, carried as [`KerykeionError::InvalidConfiguration`]
//! (the typed analogue of invalid CLI input).
//!
//! An absent flag is represented by `None`.
//!
//! Reference: `validation/references/reference-cli-technique/cases.json`, dumped by
//! `tools/reference/dump_cli_technique_reference.py` by running the real pinned
//! handlers (stubbed `kerykeion_cli` / `kerykeion` imports, an
//! AST-extracted `ASPECT_ANGLES`, queued stub subjects, no backend import).
//!
//! # Examples
//!
//! ```rust
//! use kerykeion_cli::call::cli_technique::{check_relocate_place, check_zr_levels};
//!
//! assert!(check_zr_levels(Some(2)).is_ok());
//! assert!(check_zr_levels(Some(5)).is_err());
//! assert!(check_relocate_place(true).is_ok());
//! ```

use crate::call::cli_validation::py_repr;
use kerykeion_core::foundation::error::{KerykeionError, Result};
use kerykeion_core::foundation::numbers::number_text::parse_py_float;
use kerykeion_core::techniques::primary_directions::ASPECT_ANGLES;

/// CPython `repr` of a `list[str]`, for the byte-exact `directions` error.
///
/// Elements render with [`py_repr`], joined with `", "` inside brackets —
/// the source interpolates the invalid-name list directly (`{invalid}`).
fn py_repr_list(names: &[&str]) -> String {
    let mut out = String::from("[");
    for (index, name) in names.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        out.push_str(&py_repr(name));
    }
    out.push(']');
    out
}

/// A `zr` `--levels` value is in the source range `1–4`.
///
/// `None` ("flag not given") passes through; anything outside the range
/// fails like the pin (`if levels is not None and not 1 <= levels <= 4`).
///
/// # Errors
///
/// Returns the command's input error message (`--levels must be between 1 and 4`) for out-of-range values.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_technique::check_zr_levels;
///
/// assert_eq!(check_zr_levels(None).expect("unset"), None);
/// assert_eq!(check_zr_levels(Some(4)).expect("valid"), Some(4));
/// assert!(check_zr_levels(Some(0)).is_err());
/// ```
pub fn check_zr_levels(levels: Option<i64>) -> std::result::Result<Option<i64>, &'static str> {
    if levels.is_some_and(|levels| !(1..=4).contains(&levels)) {
        return Err("--levels must be between 1 and 4");
    }
    Ok(levels)
}

/// `directions` `--aspects` against the library's own angle table.
///
/// `None` ("flag not given") and the empty list pass through; every other
/// name must be a key of [`ASPECT_ANGLES`]. The valid names are listed in
/// code-point order (`sorted(valid)`), and the offenders keep input order,
/// like the pin. The table is read live on every call (the pin builds its
/// `set(...)` from the factory each time too), so a new angle ships without
/// touching this function. Names arrive here only after
/// [`crate::call::cli_handlers::aspect_names`] has refused any `:orb` suffix
/// (the pin's `_aspect_names(..., "primary directions")` arm), so this
/// guard checks bare names only.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text (`--aspects must be one of ...; got [...]`) for unknown names.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_technique::check_directions_aspects;
///
/// let valid = ["conjunction".to_owned(), "trine".to_owned()];
/// assert!(check_directions_aspects(Some(&valid)).is_ok());
/// let invalid = ["mars".to_owned()];
/// assert!(check_directions_aspects(Some(&invalid)).is_err());
/// ```
pub fn check_directions_aspects(chosen: Option<&[String]>) -> Result<()> {
    let Some(names) = chosen else {
        return Ok(());
    };
    let invalid: Vec<&str> = names
        .iter()
        .filter(|name| {
            !ASPECT_ANGLES
                .iter()
                .any(|(known, _)| *known == name.as_str())
        })
        .map(String::as_str)
        .collect();
    if invalid.is_empty() {
        return Ok(());
    }
    let mut valid: Vec<&str> = ASPECT_ANGLES.iter().map(|(name, _)| *name).collect();
    valid.sort_unstable();
    Err(KerykeionError::InvalidConfiguration(format!(
        "--aspects must be one of {}; got {}.",
        valid.join(", "),
        py_repr_list(&invalid)
    )))
}

/// An `acg` `--lat-range` of `"min,max"` to its latitude band.
///
/// An absent flag leaves the factory default in effect. The two edges use
/// the same decimal text grammar as other CLI numbers, including surrounding
/// whitespace and interior digit separators.
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text (`--lat-range needs 'min,max', got {lat_range!r}`) for any
/// malformed range.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_technique::parse_acg_lat_range;
///
/// assert_eq!(parse_acg_lat_range(Some("10,20")).expect("valid"), Some((10.0, 20.0)));
/// assert_eq!(parse_acg_lat_range(None).expect("unset"), None);
/// assert!(parse_acg_lat_range(Some("10")).is_err());
/// ```
pub fn parse_acg_lat_range(lat_range: Option<&str>) -> Result<Option<(f64, f64)>> {
    let Some(raw) = lat_range else {
        return Ok(None);
    };
    let invalid = || {
        KerykeionError::InvalidConfiguration(format!(
            "--lat-range needs 'min,max', got {}",
            py_repr(raw)
        ))
    };
    let mut edges = raw.split(',');
    let (Some(first), Some(second), None) = (edges.next(), edges.next(), edges.next()) else {
        return Err(invalid());
    };
    let lo = parse_py_float(first).ok_or_else(&invalid)?;
    let hi = parse_py_float(second).ok_or_else(invalid)?;
    Ok(Some((lo, hi)))
}

/// A `heliacal` subject carries the Julian day to search from.
///
/// # Errors
///
/// Returns the command's input error message (`the subject has no julian_day to search heliacal events from`)
/// when the subject has no Julian day.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_technique::check_heliacal_moment;
///
/// assert!(check_heliacal_moment(true).is_ok());
/// assert!(check_heliacal_moment(false).is_err());
/// ```
pub fn check_heliacal_moment(has_julian_day: bool) -> std::result::Result<(), &'static str> {
    if !has_julian_day {
        return Err("the subject has no julian_day to search heliacal events from");
    }
    Ok(())
}

/// A `heliacal` subject carries the birthplace to search at.
///
/// # Errors
///
/// Returns the command's input error message (`heliacal search needs the subject's lat/lng`) when either
/// coordinate is missing.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_technique::check_heliacal_place;
///
/// assert!(check_heliacal_place(true).is_ok());
/// assert!(check_heliacal_place(false).is_err());
/// ```
pub fn check_heliacal_place(has_coordinates: bool) -> std::result::Result<(), &'static str> {
    if !has_coordinates {
        return Err("heliacal search needs the subject's lat/lng");
    }
    Ok(())
}

/// A `relocate` names the new place with both coordinates.
///
/// # Errors
///
/// Returns the command's input error message (`relocate needs --new-lat and --new-lng`) when either coordinate
/// was not given.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_technique::check_relocate_place;
///
/// assert!(check_relocate_place(true).is_ok());
/// assert!(check_relocate_place(false).is_err());
/// ```
pub fn check_relocate_place(has_coordinates: bool) -> std::result::Result<(), &'static str> {
    if !has_coordinates {
        return Err("relocate needs --new-lat and --new-lng");
    }
    Ok(())
}

/// A `solar-arc` names a target year or an ISO moment (or both).
///
/// # Errors
///
/// Returns the command's input error message (`solar-arc needs --target-year or --target-iso`) when neither
/// target was given.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_technique::check_solar_arc_targets;
///
/// assert!(check_solar_arc_targets(true).is_ok());
/// assert!(check_solar_arc_targets(true).is_ok());
/// assert!(check_solar_arc_targets(false).is_err());
/// ```
pub fn check_solar_arc_targets(has_target: bool) -> std::result::Result<(), &'static str> {
    if !has_target {
        return Err("solar-arc needs --target-year or --target-iso");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zr_levels_boundary_values() {
        assert_eq!(check_zr_levels(Some(1)).expect("low"), Some(1));
        assert_eq!(check_zr_levels(Some(4)).expect("high"), Some(4));
        assert!(check_zr_levels(Some(0)).is_err());
        assert!(check_zr_levels(Some(5)).is_err());
    }

    #[test]
    fn directions_empty_list_passes_like_none() {
        assert!(check_directions_aspects(None).is_ok());
        assert!(check_directions_aspects(Some(&[])).is_ok());
    }

    #[test]
    fn lat_range_trims_edges_and_keeps_special_floats() {
        assert_eq!(
            parse_acg_lat_range(Some(" 10 , 20 ")).expect("spaced"),
            Some((10.0, 20.0))
        );
        let band = parse_acg_lat_range(Some("nan,inf"))
            .expect("special")
            .expect("band");
        assert!(band.0.is_nan() && band.1.is_infinite());
        assert!(parse_acg_lat_range(Some("1,2,3")).is_err());
        assert!(parse_acg_lat_range(Some("10,")).is_err());
    }

    #[test]
    fn heliacal_and_relocate_place_arms() {
        assert!(check_heliacal_place(false).is_err());
        assert!(check_relocate_place(false).is_err());
    }
}
