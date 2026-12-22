//! Sky-command validations.
//!
//! This module ports the pure validation semantics the pinned
//! `kerykeion-cli` 6.0.3 `commands/sky.py` helpers enforce before touching
//! the factories or the profile store: the `--zodiac` / `--sidereal-mode`
//! handling of `_zodiac_kwargs` (over the real `normalize_zodiac_type` of
//! `kerykeion/utilities/core.py`), the place resolution of `_location`
//! (both the `require_tz` arities), the `--tz`-wins rule of `_profile_tz`,
//! the offset attachment of `_attach_tz_offset`, the wall-clock reading of
//! `_moment` (absolute instants converted into the place zone, DST
//! fall-back second readings refused), the `--from` / `--to` rule of
//! `_range_query`, the `voc` guards, the `eclipses` half-place guard, the
//! `phenomena` spec guard and the `occultations` guards. Every failure
//! message is byte-exact with the pinned `ValueError` text, carried as
//! [`KerykeionError::InvalidConfiguration`] (the typed analogue of invalid
//! CLI input).
//!
//! An absent flag is represented by `None`.
//!
//! Two documented adaptations:
//!
//! * Date parsing reuses [`crate::call::cli_handlers::parse_iso_dt`]: it covers
//!   the calendar-date forms the CLI consumes, so exotic
//!   `datetime.fromisoformat` successes the CLI never emits fail with the
//!   identical verbatim error text — error behavior is exact and only
//!   exotic success inputs differ.
//! * `_moment` with an offset-bearing input and an unknown zone name
//!   crashes upstream (`ZoneInfo` raises outside any `try`); here it is an
//!   [`KerykeionError::InvalidConfiguration`] naming the zone, consistent
//!   with [`attach_tz_offset`].
//!
//! Reference: `validation/references/reference-cli-sky/cases.json`, dumped by
//! `tools/reference/dump_cli_sky_reference.py` by running the real pinned functions
//! (stubbed `kerykeion_cli` / `kerykeion` imports, an AST-extracted
//! `normalize_zodiac_type`, queued stub subjects, real system `zoneinfo`,
//! no backend import).
//!
//! # Examples
//!
//! ```rust
//! use kerykeion_cli::call::cli_sky::{check_eclipses_place, normalize_zodiac_type};
//!
//! assert_eq!(normalize_zodiac_type("tropic").expect("legacy"), "Tropical");
//! assert!(check_eclipses_place(true, false).is_err());
//! ```

use chrono::{DateTime, Utc};

use crate::call::cli_handlers::{IsoMoment, parse_iso_dt};
use crate::call::cli_validation::py_repr;
use kerykeion_core::foundation::error::{KerykeionError, Result};

/// Shared raw/typed sky-place and profile-zone decisions.
pub mod place;

/// Shared zodiac keyword and unparsed range admission decisions.
pub mod query;

/// Shared current/typed timezone attachment and moment stages.
pub mod clock;

/// The factory kwargs `_zodiac_kwargs` assembles: only given flags travel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZodiacOptions {
    /// The normalised `zodiac_type` (`None` = flag not given).
    pub zodiac_type: Option<String>,
    /// The `sidereal_mode` verbatim (`None` = flag not given).
    pub sidereal_mode: Option<String>,
}

/// `--zodiac` / `--sidereal-mode` as factory kwargs.
///
/// A missing `--zodiac` leaves `zodiac_type` unset (the library default
/// decides); a missing mode leaves `sidereal_mode` unset, like the pinned
/// `_given` filter. A given mode travels verbatim even when `--zodiac` is
/// absent (the pin builds `_given(sidereal_mode=...)` first); the error text
/// is the sky wrapper's replacement of the library's own `not a valid zodiac
/// type` text (see [`normalize_zodiac_type`]).
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when `--zodiac` is neither Tropical (`tropic` accepted as legacy)
/// nor Sidereal (case-insensitive).
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::zodiac_kwargs;
///
/// let opts = zodiac_kwargs(Some("SIDEREAL"), Some("Lahiri")).expect("valid");
/// assert_eq!(
///     (opts.zodiac_type.as_deref(), opts.sidereal_mode.as_deref()),
///     (Some("Sidereal"), Some("Lahiri"))
/// );
/// assert!(zodiac_kwargs(Some("Mars"), None).is_err());
/// ```
pub fn zodiac_kwargs(zodiac: Option<&str>, sidereal_mode: Option<&str>) -> Result<ZodiacOptions> {
    query::typed_zodiac(zodiac, sidereal_mode)
}

/// Normalise a `--zodiac` value the way the library itself does.
///
/// Case-insensitive; `"tropic"` is the accepted legacy spelling of
/// `"Tropical"`. There is no surrounding-whitespace strip, like the pin
/// (`value.lower()` only). The pin raises this from `_zodiac_kwargs`, which
/// catches the library's own `ValueError` (`'<v>' is not a valid zodiac type
/// ...`) and replaces it, so this function emits the wrapper text directly
/// and the library text has no Rust counterpart.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text (`--zodiac must be Tropical or Sidereal`) for anything else.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::normalize_zodiac_type;
///
/// assert_eq!(normalize_zodiac_type("tropic").expect("legacy"), "Tropical");
/// assert_eq!(normalize_zodiac_type("SIDEREAL").expect("case"), "Sidereal");
/// assert!(normalize_zodiac_type(" tropical ").is_err());
/// ```
pub fn normalize_zodiac_type(value: &str) -> Result<&'static str> {
    kerykeion_core::foundation::utilities::normalize_zodiac_type(value)
        .map(|value| value.as_str())
        .map_err(|_| {
            KerykeionError::InvalidConfiguration("--zodiac must be Tropical or Sidereal".into())
        })
}

/// A stored profile's place fields (`None` = the profile lacks the field).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfilePlace<'a> {
    /// Latitude in degrees (`None` = absent).
    pub lat: Option<f64>,
    /// Longitude in degrees (`None` = absent).
    pub lng: Option<f64>,
    /// Timezone name (`None` = absent; borrowed so CLI callers can lend a
    /// stored profile's owned zone without copying it into a static).
    pub tz: Option<&'a str>,
}

/// A resolved command place: inline flags first, then the profile.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedPlace {
    /// Latitude in degrees.
    pub lat: f64,
    /// Longitude in degrees.
    pub lng: f64,
    /// Timezone name (`None` for the `require_tz = false` commands).
    pub tz: Option<String>,
}

/// A place from the inline flags first, then the profile.
///
/// A fully inline place never reads the profile (an explicit value wins);
/// otherwise the profile fills the gaps. `require_tz` serves the commands
/// that take no timezone (`eclipses`, `occultations`). Inputs arrive typed,
/// so the shared policy's float/str primitives preserve those typed values.
/// The wanted shapes are `--lat/--lng/--tz` (inline) and `lat/lng/tz`
/// (profile), each dropping `/tz` when `require_tz` is false.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when no profile is named and the inline flags are incomplete, or
/// when the profile lacks the wanted fields.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::{ProfilePlace, resolve_location};
///
/// let rome = ProfilePlace { lat: Some(41.9), lng: Some(12.5), tz: Some("Europe/Rome") };
/// let place = resolve_location(Some(&rome), None, None, None, "sun-times", true).expect("valid");
/// assert_eq!((place.lat, place.tz.as_deref()), (41.9, Some("Europe/Rome")));
/// assert!(resolve_location(None, Some(41.9), None, None, "sun-times", true).is_err());
/// ```
pub fn resolve_location(
    profile: Option<&ProfilePlace<'_>>,
    lat: Option<f64>,
    lng: Option<f64>,
    tz: Option<&str>,
    cmd: &str,
    require_tz: bool,
) -> Result<ResolvedPlace> {
    place::typed_location(profile, lat, lng, tz, cmd, require_tz)
}

/// `--tz` if given, else the profile's zone, else `None`.
///
/// An explicit `--tz` short-circuits the profile store (source order: the
/// profile is read only when `tz is None and profile`). Only `None` counts
/// as not given: an explicit empty string wins over the profile, like the
/// pin's `tz is None` test.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::profile_tz;
///
/// assert_eq!(profile_tz(Some("Europe/Rome"), Some("Asia/Tokyo")).as_deref(), Some("Asia/Tokyo"));
/// assert_eq!(profile_tz(Some("Europe/Rome"), None).as_deref(), Some("Europe/Rome"));
/// assert_eq!(profile_tz(None, None), None);
/// ```
#[must_use]
pub fn profile_tz(profile: Option<&str>, tz: Option<&str>) -> Option<String> {
    place::typed_zone(profile, tz)
}

/// Map missing/malformed keys to the existing command diagnostic; selected IO
/// and corrupt-data failures stay explicit backend failures with their cause text.
fn sky_zone_error(
    error: kerykeion_core::foundation::host_timezone::HostTimezoneError,
    cmd: &str,
    key: &str,
) -> KerykeionError {
    match error {
        kerykeion_core::foundation::host_timezone::HostTimezoneError::InvalidKey(_)
        | kerykeion_core::foundation::host_timezone::HostTimezoneError::NotFound(_) => {
            KerykeionError::InvalidConfiguration(format!(
                "{cmd}: unknown timezone {}",
                py_repr(key)
            ))
        }
        error => KerykeionError::BackendFailure(error.to_string()),
    }
}

/// A naive ISO bound with `tz`'s offset attached.
///
/// Offset-bearing inputs pass through untouched (`from_iso_range` reads
/// naive bounds as UTC, so only naive bounds need the attachment).
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when the bound is not ISO or when `tz` names no known zone
/// (`{cmd}: unknown timezone {tz!r}`). A malformed bound fails with the
/// [`parse_iso_dt`] text. A DST gap keeps the pre-transition offset (the
/// offset just before the wall clock), mirroring the pin's
/// `replace(tzinfo=..., fold=0)` reading.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::attach_tz_offset;
///
/// assert_eq!(
///     attach_tz_offset("2024-06-01", Some("Europe/Rome"), "voc").expect("valid"),
///     "2024-06-01T00:00:00+02:00"
/// );
/// assert!(attach_tz_offset("2024-01-15", Some("Mars/Nowhere"), "voc").is_err());
/// ```
pub fn attach_tz_offset(value: &str, tz: Option<&str>, cmd: &str) -> Result<String> {
    clock::typed_attach(value, tz, cmd)
}

/// Attach a naive bound using an explicit lazy host-path service.
///
/// The existing attachment policy parses only for a present zone and resolves
/// it only for naive input. Aware values and absent zones pass through without
/// reading paths. ISO fields, offset seconds and output formatting retain the
/// public attachment contract; no clock, replacement parser or embedded data
/// fallback is used. Original parse/key/TZif/offset failures retain their typed
/// error roles and the attachment policy's exception boundary.
pub fn attach_tz_offset_with_paths(
    value: &str,
    tz: Option<&str>,
    cmd: &str,
    paths: impl Fn() -> kerykeion_core::foundation::host_timezone::HostTimezonePaths,
) -> Result<String> {
    clock::typed_attach_with_paths(value, tz, cmd, paths)
}

/// `--from` as the naive wall-clock moment the factories take in `tz`.
///
/// An offset-bearing input is an absolute instant: it is converted into `tz`
/// first. Seconds survive (the factories read year-through-minute); the
/// passed-through aware form (no `tz`) keeps its offset. The pin's `Seconds
/// are truncated` happens at the command call (year-through-minute reads),
/// not in `_moment`: this function keeps seconds intact either way.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when `--from` is missing, when the value is not ISO, or when the
/// instant lands on the second reading of a DST fall-back in `tz`.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::sky_moment;
///
/// let moment = sky_moment(Some("2024-06-01T12:30:00+00:00"), "sun-times", Some("Europe/Rome"))
///     .expect("valid");
/// assert_eq!((moment.hour, moment.minute, moment.is_aware()), (14, 30, false));
/// assert!(sky_moment(None, "sun-times", Some("Europe/Rome")).is_err());
/// ```
pub fn sky_moment(value: Option<&str>, cmd: &str, tz: Option<&str>) -> Result<IsoMoment> {
    clock::typed_moment(value, cmd, tz)
}

/// Interpret the same ISO moment using an explicit lazy host-path service.
///
/// Parsing and aware-zone/fold decisions use the existing moment policy. The
/// service runs only when an aware input needs conversion to a nonempty zone;
/// naive inputs retain their fields without reading paths. Coordinates, units,
/// seconds and microseconds retain the public moment contract. No clock or
/// bundled timezone fallback is introduced. Parse, key, TZif, conversion and
/// second-fold errors retain the existing typed error roles and diagnostics.
pub fn sky_moment_with_paths(
    value: Option<&str>,
    cmd: &str,
    tz: Option<&str>,
    paths: impl Fn() -> kerykeion_core::foundation::host_timezone::HostTimezonePaths,
) -> Result<IsoMoment> {
    clock::typed_moment_with_paths(value, cmd, tz, paths)
}

/// The validated `--from` / `--to` bounds plus the shared search options.
///
/// The caller assembles command-specific filters such as planets and phases.
/// The shared options carry the zodiac type and sidereal mode.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when either bound is missing (`{cmd} needs --from and --to`) or when
/// `--zodiac` is unknown.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::range_query;
///
/// let query = range_query("lunations", Some("2024-01-01"), Some("2024-02-01"), Some("tropic"), Some("Lahiri"))
///     .expect("valid");
/// assert_eq!(query.zodiac_type.as_deref(), Some("Tropical"));
/// assert!(range_query("lunations", None, Some("2024-02-01"), None, None).is_err());
/// ```
pub fn range_query(
    cmd: &str,
    from: Option<&str>,
    to: Option<&str>,
    zodiac: Option<&str>,
    sidereal_mode: Option<&str>,
) -> Result<RangeQuery> {
    query::typed_range(cmd, from, to, zodiac, sidereal_mode)
}

/// The validated `--from` / `--to` bounds plus the shared search options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeQuery {
    /// The `--from` bound verbatim (factory-parsed downstream).
    pub start: String,
    /// The `--to` bound verbatim (factory-parsed downstream).
    pub end: String,
    /// The normalised `zodiac_type` (`None` = flag not given).
    pub zodiac_type: Option<String>,
    /// The `sidereal_mode` verbatim (`None` = flag not given).
    pub sidereal_mode: Option<String>,
}

/// The `voc` range arm: `--to` also needs `--from`.
///
/// # Errors
///
/// Returns the command's input error message when `--to` is given without `--from`.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::check_voc_range;
///
/// assert!(check_voc_range(false, true).is_err());
/// assert!(check_voc_range(true, true).is_ok());
/// ```
pub fn check_voc_range(has_from: bool, has_to: bool) -> std::result::Result<(), &'static str> {
    if has_to && !has_from {
        return Err("voc --to also needs --from");
    }
    Ok(())
}

/// The `voc` moment arm: a lone `--from` needs a timezone.
///
/// # Errors
///
/// Returns the command's input error message when neither `--tz` nor a profile timezone is available.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::check_voc_moment;
///
/// assert!(check_voc_moment(false).is_err());
/// assert!(check_voc_moment(true).is_ok());
/// ```
pub fn check_voc_moment(has_timezone: bool) -> std::result::Result<(), &'static str> {
    if !has_timezone {
        return Err("voc at a moment needs --tz (or -s a profile with a timezone)");
    }
    Ok(())
}

/// The `eclipses` place rule: a half-given place is a typo, not a global search.
///
/// # Errors
///
/// Returns the command's input error message when exactly one of `--lat` / `--lng` is given.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::check_eclipses_place;
///
/// assert!(check_eclipses_place(true, false).is_err());
/// assert!(check_eclipses_place(false, false).is_ok());
/// ```
pub fn check_eclipses_place(has_lat: bool, has_lng: bool) -> std::result::Result<(), &'static str> {
    if has_lat != has_lng {
        return Err("eclipses needs both --lat and --lng (or neither, for a global search).");
    }
    Ok(())
}

/// The `phenomena` spec guard: the moment comes from a stored subject.
///
/// # Errors
///
/// Returns the command's input error message when no profile is named.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::check_phenomena_spec;
///
/// assert!(check_phenomena_spec(false).is_err());
/// assert!(check_phenomena_spec(true).is_ok());
/// ```
pub fn check_phenomena_spec(has_profile: bool) -> std::result::Result<(), &'static str> {
    if !has_profile {
        return Err("phenomena needs -s <profile> for the moment to describe");
    }
    Ok(())
}

/// The `occultations` spec guard: the search starts from a stored moment.
///
/// # Errors
///
/// Returns the command's input error message when no profile is named.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::check_occultation_spec;
///
/// assert!(check_occultation_spec(false).is_err());
/// assert!(check_occultation_spec(true).is_ok());
/// ```
pub fn check_occultation_spec(has_profile: bool) -> std::result::Result<(), &'static str> {
    if !has_profile {
        return Err(
            "occultations needs -s <profile> to fix the moment to search from (use `subject save now-ish ...` for an arbitrary date).",
        );
    }
    Ok(())
}

/// The `occultations` target guard: the Moon occults; the body is required.
///
/// # Errors
///
/// Returns the command's input error message when no `--planet` is given.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::check_occultation_planet;
///
/// assert!(check_occultation_planet(false).is_err());
/// assert!(check_occultation_planet(true).is_ok());
/// ```
pub fn check_occultation_planet(has_planet: bool) -> std::result::Result<(), &'static str> {
    if !has_planet {
        return Err(
            "occultations needs --planet: the body being occulted by the Moon (e.g. Venus, Mars, Aldebaran).",
        );
    }
    Ok(())
}

/// The `occultations` place rule: both coordinates or neither.
///
/// # Errors
///
/// Returns the command's input error message when exactly one of `--lat` / `--lng` is given.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::check_occultation_place;
///
/// assert!(check_occultation_place(true, false).is_err());
/// assert!(check_occultation_place(false, false).is_ok());
/// ```
pub fn check_occultation_place(
    has_lat: bool,
    has_lng: bool,
) -> std::result::Result<(), &'static str> {
    if has_lat != has_lng {
        return Err("occultations needs both --lat and --lng (or neither).");
    }
    Ok(())
}

/// The `occultations` moment guard: the subject must carry a Julian day.
///
/// # Errors
///
/// Returns the command's input error message when the subject has no `julian_day`.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_sky::check_occultation_moment;
///
/// assert!(check_occultation_moment(false).is_err());
/// assert!(check_occultation_moment(true).is_ok());
/// ```
pub fn check_occultation_moment(has_julian_day: bool) -> std::result::Result<(), &'static str> {
    if !has_julian_day {
        return Err("the subject has no julian_day to search occultations from");
    }
    Ok(())
}

/// Seconds since the Unix epoch of an aware [`IsoMoment`].
fn utc_of(moment: IsoMoment, offset_minutes: i32) -> DateTime<Utc> {
    let days = days_from_civil(moment.year, moment.month, moment.day);
    let wall = days * 86_400
        + i64::from(moment.hour) * 3_600
        + i64::from(moment.minute) * 60
        + i64::from(moment.second);
    let epoch = wall - i64::from(offset_minutes) * 60;
    DateTime::from_timestamp(epoch, moment.micros * 1_000).expect("CLI moments are in range")
}

/// Days since the civil-epoch origin (Howard Hinnant's algorithm).
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let shifted_year = if month <= 2 {
        i64::from(year) - 1
    } else {
        i64::from(year)
    };
    let era = shifted_year.div_euclid(400);
    let yoe = (shifted_year - era * 400) as u64;
    let mp = (i64::from(month) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy as u64;
    era * 146_097 + doe as i64 - 719_468
}

/// The naive wall clock of an [`IsoMoment`] (offset ignored).
fn naive_of(moment: IsoMoment) -> chrono::NaiveDateTime {
    let date = chrono::NaiveDate::from_ymd_opt(moment.year, moment.month, moment.day)
        .expect("parse_iso_dt validates the calendar date");
    let time = chrono::NaiveTime::from_hms_micro_opt(
        moment.hour,
        moment.minute,
        moment.second,
        moment.micros,
    )
    .expect("parse_iso_dt validates the clock");
    chrono::NaiveDateTime::new(date, time)
}

/// Civil fields of a converted wall clock (micros carried from the input).
fn naive_fields(wall: chrono::NaiveDateTime, micros: u32) -> (i32, u32, u32, u32, u32, u32, u32) {
    use chrono::{Datelike, Timelike};
    (
        wall.year(),
        wall.month(),
        wall.day(),
        wall.hour(),
        wall.minute(),
        wall.second(),
        micros,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zodiac_normalisation_has_no_whitespace_strip() {
        assert_eq!(normalize_zodiac_type("tropic").expect("legacy"), "Tropical");
        assert!(normalize_zodiac_type(" tropical ").is_err());
    }

    #[test]
    fn inline_place_never_reads_the_profile() {
        let rome = ProfilePlace {
            lat: Some(41.9),
            lng: Some(12.5),
            tz: Some("Europe/Rome"),
        };
        let place = resolve_location(
            Some(&rome),
            Some(48.8),
            Some(2.3),
            Some("Europe/Paris"),
            "sun-times",
            true,
        )
        .expect("inline wins");
        assert_eq!(
            (place.lat, place.tz.as_deref()),
            (48.8, Some("Europe/Paris"))
        );
    }

    #[test]
    fn fold_first_reading_converts_but_second_refuses() {
        let first = sky_moment(
            Some("2024-10-27T02:30:00+02:00"),
            "sun-times",
            Some("Europe/Rome"),
        )
        .expect("first reading converts");
        assert_eq!((first.hour, first.minute, first.is_aware()), (2, 30, false));
        assert!(
            sky_moment(
                Some("2024-10-27T02:30:00+01:00"),
                "sun-times",
                Some("Europe/Rome")
            )
            .is_err()
        );
    }

    #[test]
    fn attach_keeps_aware_bounds_verbatim() {
        assert_eq!(
            attach_tz_offset("2024-01-15T10:30:00+01:00", Some("Europe/Rome"), "voc")
                .expect("aware passes through"),
            "2024-01-15T10:30:00+01:00"
        );
    }
}
