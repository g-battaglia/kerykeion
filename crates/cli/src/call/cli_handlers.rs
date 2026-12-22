//! Per-command handler validations.
//!
//! This module ports the pure validation semantics the pinned
//! `kerykeion-cli` 6.0.3 command handlers enforce before touching the
//! subject factory, the profile store or the network: the shared parsing
//! helpers of `commands/_shared.py` (`_split_csv`, `_parse_dt`, `_choose`,
//! `_parse_aspects` / `_aspect_names` / `_active_aspects`), the
//! stored-subject spec guard, the chart-handler guards of `commands/charts.py`
//! (`_relocation`, the transit `--to-date` / `--to-time` pairing, the return
//! `--year` / `--type` / location guards, the progression `--target-year`
//! guard), the subject `save` store-name guard of `commands/subject.py`, the
//! series range validation (`_series`) and the `transits` flag exclusions of
//! `commands/series.py`, the subject-scope constructor (`_subject_from`) and
//! the `_given` filter of `commands/_shared.py`, and the series sampling
//! shape (`_sampling_kwargs`) with the ceiling-refusal mapping (`_sampled`)
//! of `commands/series.py`. Every failure message is byte-exact with the
//! pinned `ValueError` text, carried as [`KerykeionError::InvalidConfiguration`]
//! (the typed analogue of invalid CLI input). The two non-`ValueError` arms keep their own variants:
//! the `_subject_from` scope assertion ([`KerykeionError::InternalError`],
//! the pin's `AssertionError`) and the ceiling refusal
//! ([`KerykeionError::SamplingLimit`], the pin's `SamplingLimitError`).
//!
//! An absent flag is represented by `None`.
//!
//! Further documented adaptations, beyond the two above:
//!
//! * The ceiling-refusal parser covers the ASCII `\w`/`\d` grammar of the
//!   pinned `_CEILING_MESSAGE` regex; non-ASCII word characters or digits
//!   (which the factory never emits — its units and counts are ASCII) fall
//!   to the verbatim re-raise arm instead of the ceiling wording, and counts
//!   past `u64::MAX` do the same instead of wrapping.
//! * A mistyped scope value (a string where the pin's `argparse` plumbing
//!   guarantees a number) fails as [`KerykeionError::InvalidConfiguration`]
//!   naming the flag; the pin's unvalidating dataclass would carry the value
//!   into the merge instead. Unreachable through the real parser; both arms
//!   stay exit 4.
//!
//! Reference: `validation/references/reference-cli-handlers/cases.json`, dumped by
//! `tools/reference/dump_cli_handlers_reference.py` by running the real pinned
//! functions (stubbed `kerykeion_cli` / `kerykeion` imports, an
//! AST-extracted `ALL_ACTIVE_ASPECTS`, no backend import), and
//! `validation/references/reference-cli-series/cases.json`, dumped by
//! `tools/reference/dump_cli_subject_sampling_reference.py` (real pinned
//! `subject_resolver` / `errors`, stubbed options/warnings/rendering, a
//! script-stubbed `EphemerisDataFactory`, no backend import).
//!
//! Two documented adaptations:
//!
//! * [`parse_iso_dt`] covers the calendar-date forms the CLI consumes
//!   (`YYYY-MM-DD`, optionally followed by `T`/`t`/space `HH:MM[:SS[.ffffff]]`
//!   and a `Z`/`±HH[:][MM]` offset, including the midnight `24:00` rollover).
//!   Exotic `datetime.fromisoformat` successes the CLI never emits (week
//!   dates, comma fractions, hex/underscore float spellings for orbs) fail
//!   here with the identical verbatim error text, so error behavior is exact
//!   and only exotic success inputs differ.
//! * Orb parsing uses the decimal `f64` grammar; exotic Python `float`
//!   spellings fall to the same verbatim error arm.
//! * The pin's falsy `or`-defaults read an explicit empty string as missing:
//!   `return_type or "Solar"` and `step_type or "days"`. Here an explicit
//!   empty string fails with the pinned choice text.
//!
//! # Examples
//!
//! ```rust
//! use kerykeion_cli::call::cli_handlers::{check_transit_moment, resolve_return_type};
//!
//! assert!(check_transit_moment(Some("2024-01-01"), None).is_err());
//! assert_eq!(resolve_return_type(Some("lunar")).expect("valid"), "Lunar");
//! ```

use std::collections::HashMap;

use crate::call::cli_validation::{SubjectFlags, py_repr};
use kerykeion_core::configuration::settings::ALL_ACTIVE_ASPECTS;
use kerykeion_core::foundation::error::{KerykeionError, Result};

/// The return-chart types the pinned `return_chart` handler accepts, in source order.
pub const RETURN_TYPES: [&str; 2] = ["Solar", "Lunar"];
/// The series sampling steps the pinned `_series` helper accepts, in source order.
pub const STEP_TYPES: [&str; 3] = ["days", "hours", "minutes"];

/// Flatten a repeatable option whose items may also carry comma-separated tokens.
///
/// `None` stays `None` ("flag not given"); items split on commas with
/// surrounding whitespace dropped, and an all-blank list reads as `None`
/// like the pin (`out or None`).
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::split_csv;
///
/// assert_eq!(
///     split_csv(Some(&[" Sun , Moon ".to_owned(), "Mars".to_owned()])).expect("list"),
///     ["Sun", "Moon", "Mars"].map(str::to_owned)
/// );
/// assert_eq!(split_csv(Some(&[" , ".to_owned()])), None);
/// ```
#[must_use]
pub fn split_csv(values: Option<&[String]>) -> Option<Vec<String>> {
    let items = values?;
    let out: Vec<String> = items
        .iter()
        .flat_map(|item| item.split(','))
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    if out.is_empty() { None } else { Some(out) }
}

/// A parsed ISO date or datetime: calendar components plus an optional
/// UTC offset in minutes (`None` = naive, "flag form" of the pin).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IsoMoment {
    /// Proleptic Gregorian year (`1–9999`, like `datetime`).
    pub year: i32,
    /// Month (`1–12`).
    pub month: u32,
    /// Day of month (calendar-validated).
    pub day: u32,
    /// Hour (`0–23`; the input `24:00` rolls into the next day).
    pub hour: u32,
    /// Minute (`0–59`).
    pub minute: u32,
    /// Second (`0–59`).
    pub second: u32,
    /// Microseconds (`0–999_999`).
    pub micros: u32,
    /// UTC offset in minutes (`None` = naive).
    pub offset_minutes: Option<i32>,
}

impl IsoMoment {
    /// Whether the input carried a UTC offset.
    #[must_use]
    pub const fn is_aware(self) -> bool {
        self.offset_minutes.is_some()
    }

    /// The `datetime.isoformat()` echo the pinned `_series` mismatch error embeds.
    ///
    /// Date-only inputs echo at midnight; nonzero microseconds print as six
    /// digits; a `Z` input echoes as `+00:00`, like CPython.
    #[must_use]
    pub fn isoformat(self) -> String {
        let mut out = format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        );
        if self.micros != 0 {
            out.push_str(&format!(".{:06}", self.micros));
        }
        if let Some(offset) = self.offset_minutes {
            let sign = if offset < 0 { '-' } else { '+' };
            let abs = offset.unsigned_abs();
            out.push_str(&format!("{sign}{:02}:{:02}", abs / 60, abs % 60));
        }
        out
    }

    /// Seconds since the Unix epoch, in UTC for aware moments and in
    /// wall-clock for naive ones (never mixed by the callers).
    fn sort_key(self) -> (i64, u32) {
        let days = days_from_civil(self.year, self.month, self.day);
        let wall = days * 86_400
            + i64::from(self.hour) * 3_600
            + i64::from(self.minute) * 60
            + i64::from(self.second);
        let shifted = match self.offset_minutes {
            Some(offset) => wall - i64::from(offset) * 60,
            None => wall,
        };
        (shifted, self.micros)
    }
}

/// Days since the civil-epoch origin (Howard Hinnant's algorithm), for
/// [`IsoMoment`] ordering across month/year boundaries.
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

/// Whether `year` is a leap year in the proleptic Gregorian calendar.
const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Days in `month` of `year` (`None` for a month outside `1–12`).
fn days_in_month(year: i32, month: u32) -> Option<u32> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
        4 | 6 | 9 | 11 => Some(30),
        2 => Some(if is_leap_year(year) { 29 } else { 28 }),
        _ => None,
    }
}

/// ASCII digits only (the CLI grammar is ASCII-only, like the resolver port).
fn is_ascii_digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
}

/// Parse an ISO date or datetime, with a usable error otherwise.
///
/// Accepted: `YYYY-MM-DD` (exactly four year digits, calendar-validated),
/// optionally followed by a `T`/`t`/space separator and
/// `HH:MM[:SS[.ffffff]]` with a `Z`/`±HH[:][MM]` offset. An hour of `24`
/// with zero minutes/seconds/micros rolls into the next day, like
/// `datetime.fromisoformat`.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when any shape or range check fails.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::parse_iso_dt;
///
/// let moment = parse_iso_dt("2024-01-15T10:30").expect("valid");
/// assert_eq!((moment.year, moment.month, moment.day), (2024, 1, 15));
/// assert_eq!(parse_iso_dt("2024-01-15T24:00").expect("rollover").day, 16);
/// assert!(parse_iso_dt("not-a-date").is_err());
/// ```
pub fn parse_iso_dt(value: &str) -> Result<IsoMoment> {
    let invalid = || {
        KerykeionError::InvalidConfiguration(format!(
            "expected an ISO date or datetime (YYYY-MM-DD or YYYY-MM-DDThh:mm), got {}",
            py_repr(value)
        ))
    };
    let (date_part, time_part) = split_dt(value).ok_or_else(&invalid)?;
    let (year, month, day) = parse_date_part(date_part).ok_or_else(&invalid)?;
    if time_part.is_none() {
        if !(1..=9999).contains(&year) {
            return Err(invalid());
        }
        if days_in_month(year, month).is_none_or(|len| day == 0 || day > len) {
            return Err(invalid());
        }
        return Ok(IsoMoment {
            year,
            month,
            day,
            hour: 0,
            minute: 0,
            second: 0,
            micros: 0,
            offset_minutes: None,
        });
    }
    let time_text = time_part.expect("time follows the separator");
    let (clock, offset) = split_offset(time_text).ok_or_else(&invalid)?;
    let (hour, minute, second, micros) = parse_clock(clock).ok_or_else(&invalid)?;
    let offset_minutes = match offset {
        None => None,
        Some(text) => Some(parse_offset(text).ok_or_else(&invalid)?),
    };
    if !(1..=9999).contains(&year) {
        return Err(invalid());
    }
    if days_in_month(year, month).is_none_or(|len| day == 0 || day > len) {
        return Err(invalid());
    }
    if hour == 24 {
        if minute != 0 || second != 0 || micros != 0 {
            return Err(invalid());
        }
        let (year, month, day) = next_day(year, month, day);
        return Ok(IsoMoment {
            year,
            month,
            day,
            hour: 0,
            minute: 0,
            second: 0,
            micros: 0,
            offset_minutes,
        });
    }
    Ok(IsoMoment {
        year,
        month,
        day,
        hour,
        minute,
        second,
        micros,
        offset_minutes,
    })
}

/// Split `value` into its date head and optional time tail at the first
/// `T`/`t`/space separator.
fn split_dt(value: &str) -> Option<(&str, Option<&str>)> {
    let bytes = value.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'T' || *byte == b't' || *byte == b' ' {
            return Some((&value[..index], Some(&value[index + 1..])));
        }
    }
    Some((value, None))
}

/// `YYYY-MM-DD` with exactly four year digits and two month/day digits.
fn parse_date_part(text: &str) -> Option<(i32, u32, u32)> {
    let mut parts = text.split('-');
    let (year_s, month_s, day_s) = match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(y), Some(m), Some(d), None) => (y, m, d),
        _ => return None,
    };
    if year_s.len() != 4 || !is_ascii_digits(year_s) {
        return None;
    }
    if month_s.len() != 2 || !is_ascii_digits(month_s) {
        return None;
    }
    if day_s.len() != 2 || !is_ascii_digits(day_s) {
        return None;
    }
    Some((
        year_s.parse().ok()?,
        month_s.parse().ok()?,
        day_s.parse().ok()?,
    ))
}

/// Split a time tail into its clock head and optional offset tail.
///
/// The offset starts at the last `+`/`-` past the clock (past index 2 so a
/// leading sign can never be mistaken), or at a trailing `Z`/`z`.
fn split_offset(text: &str) -> Option<(&str, Option<&str>)> {
    if let Some(stripped) = text.strip_suffix(['Z', 'z']) {
        return Some((stripped, Some("Z")));
    }
    let bytes = text.as_bytes();
    let mut mark: Option<usize> = None;
    for (index, byte) in bytes.iter().enumerate().skip(3) {
        if *byte == b'+' || *byte == b'-' {
            mark = Some(index);
        }
    }
    match mark {
        Some(index) => Some((&text[..index], Some(&text[index..]))),
        None => Some((text, None)),
    }
}

/// `HH:MM[:SS[.ffffff]]` with a `.` fraction of up to six digits.
fn parse_clock(text: &str) -> Option<(u32, u32, u32, u32)> {
    let (head, fraction) = match text.split_once('.') {
        Some((head, fraction)) => (head, Some(fraction)),
        None => (text, None),
    };
    let mut parts = head.split(':');
    let (hour_s, minute_s, second_s) =
        match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some(h), Some(m), None, None) => (h, m, "00"),
            (Some(h), Some(m), Some(s), None) => (h, m, s),
            _ => return None,
        };
    if hour_s.len() != 2 || !is_ascii_digits(hour_s) {
        return None;
    }
    if minute_s.len() != 2 || !is_ascii_digits(minute_s) {
        return None;
    }
    if second_s.len() != 2 || !is_ascii_digits(second_s) {
        return None;
    }
    let hour: u32 = hour_s.parse().ok()?;
    let minute: u32 = minute_s.parse().ok()?;
    let second: u32 = second_s.parse().ok()?;
    if hour > 24 || minute > 59 || second > 59 {
        return None;
    }
    let micros = match fraction {
        None => 0,
        Some(digits) => {
            if digits.is_empty() || digits.len() > 6 || !is_ascii_digits(digits) {
                return None;
            }
            let scale = 10_u32.pow(6 - digits.len() as u32);
            digits.parse::<u32>().ok()? * scale
        }
    };
    Some((hour, minute, second, micros))
}

/// A `Z`/`±HH[:][MM]` offset tail to minutes east of UTC.
fn parse_offset(text: &str) -> Option<i32> {
    if text == "Z" {
        return Some(0);
    }
    let digits = text.strip_prefix(['+', '-'])?;
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let (hour_s, minute_s) = match digits.split_once(':') {
        Some((h, m)) => (h, m),
        None if digits.len() == 2 || digits.len() == 4 => digits.split_at(2),
        None => return None,
    };
    if hour_s.len() != 2 || !is_ascii_digits(hour_s) {
        return None;
    }
    if minute_s.len() != 2 || !is_ascii_digits(minute_s) {
        return None;
    }
    let hours: i32 = hour_s.parse().ok()?;
    let minutes: i32 = minute_s.parse().ok()?;
    if hours > 23 || minutes > 59 {
        return None;
    }
    Some(sign * (hours * 60 + minutes))
}

/// The calendar day after (`year`, `month`, `day`); the caller validated the input date.
fn next_day(year: i32, month: u32, day: u32) -> (i32, u32, u32) {
    let length = days_in_month(year, month).expect("validated calendar date");
    if day < length {
        (year, month, day + 1)
    } else if month < 12 {
        (year, month + 1, 1)
    } else {
        (year + 1, 1, 1)
    }
}

/// Validate an enum-style flag case-insensitively, returning the canonical form.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text (`--{label} must be {a} or {b}, got {value!r}`) for unknown values.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::choose;
///
/// assert_eq!(choose(Some("SPIRIT"), &["fortune", "spirit"], "lot").expect("valid"), Some("spirit".to_owned()));
/// assert_eq!(choose(None, &["fortune", "spirit"], "lot").expect("valid"), None);
/// ```
pub fn choose(value: Option<&str>, allowed: &[&str], label: &str) -> Result<Option<String>> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let key = raw.trim().to_lowercase();
    for choice in allowed {
        if choice.to_lowercase() == key {
            return Ok(Some((*choice).to_owned()));
        }
    }
    Err(KerykeionError::InvalidConfiguration(format!(
        "--{label} must be {}, got {}",
        allowed.join(" or "),
        py_repr(raw)
    )))
}

/// One `--aspects` token: a name with an optional `:orb` suffix.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedAspect {
    /// The aspect name as typed (stripped, verbatim otherwise).
    pub name: String,
    /// The `:orb` suffix in degrees (`None` = not given).
    pub orb: Option<f64>,
}

/// An `--aspects` token list resolved against the library defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveAspectParam {
    /// The aspect name as typed.
    pub name: String,
    /// The explicit orb, or the library default for the name.
    pub orb: f64,
}

/// `name` / `name:orb` tokens to `(name, orb)` pairs.
///
/// A plain name feeds the factories that take no per-aspect orb (mundane,
/// solar arc, primary directions); the `:orb` suffix feeds `AspectsFactory`,
/// and [`aspect_names`] refuses it by name for the first shape.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text for an empty aspect name or a non-numeric orb.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::parse_aspects;
///
/// let parsed = parse_aspects(Some(&["trine:6".to_owned()])).expect("valid").expect("list");
/// assert_eq!((parsed[0].name.as_str(), parsed[0].orb), ("trine", Some(6.0)));
/// ```
pub fn parse_aspects(values: Option<&[String]>) -> Result<Option<Vec<ParsedAspect>>> {
    let Some(tokens) = split_csv(values) else {
        return Ok(None);
    };
    let mut parsed = Vec::with_capacity(tokens.len());
    for token in &tokens {
        let (name, separator, raw_orb) = match token.split_once(':') {
            Some((name, orb)) => (name, true, orb),
            None => (token.as_str(), false, ""),
        };
        if name.trim().is_empty() {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "--aspects: empty aspect name in {}",
                py_repr(token)
            )));
        }
        if !separator {
            parsed.push(ParsedAspect {
                name: name.trim().to_owned(),
                orb: None,
            });
            continue;
        }
        match raw_orb.trim().parse::<f64>() {
            Ok(orb) => parsed.push(ParsedAspect {
                name: name.trim().to_owned(),
                orb: Some(orb),
            }),
            Err(_) => {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "--aspects: {} is not a number for the orb of {} (use e.g. 'trine:6')",
                    py_repr(raw_orb.trim()),
                    py_repr(name.trim())
                )));
            }
        }
    }
    if parsed.is_empty() {
        return Ok(None);
    }
    Ok(Some(parsed))
}

/// Aspect names only, for the factories that take no per-aspect orb.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text naming `context` (e.g. `"solar arc"`) when any token carries `:orb`.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::{aspect_names, parse_aspects};
///
/// let parsed = parse_aspects(Some(&["trine:6".to_owned()])).expect("valid");
/// assert!(aspect_names(parsed.as_deref(), "solar arc").is_err());
/// ```
pub fn aspect_names(parsed: Option<&[ParsedAspect]>, context: &str) -> Result<Option<Vec<String>>> {
    let Some(items) = parsed else {
        return Ok(None);
    };
    if let Some(offender) = items.iter().find(|item| item.orb.is_some()) {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "--aspects: {context} takes aspect names without an orb; drop the ':orb' from {}.",
            py_repr(&offender.name)
        )));
    }
    Ok(Some(items.iter().map(|item| item.name.clone()).collect()))
}

/// `ActiveAspect` records; an omitted orb takes the library's own default.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text (naming the valid aspects in code-point order) for an unknown name
/// without an explicit orb.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::{active_aspects, parse_aspects};
///
/// let parsed = parse_aspects(Some(&["trine".to_owned()])).expect("valid");
/// let active = active_aspects(parsed.as_deref()).expect("valid").expect("list");
/// assert_eq!((active[0].name.as_str(), active[0].orb), ("trine", 6.0));
/// ```
pub fn active_aspects(parsed: Option<&[ParsedAspect]>) -> Result<Option<Vec<ActiveAspectParam>>> {
    let Some(items) = parsed else {
        return Ok(None);
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if let Some(orb) = item.orb {
            out.push(ActiveAspectParam {
                name: item.name.clone(),
                orb,
            });
            continue;
        }
        match ALL_ACTIVE_ASPECTS
            .iter()
            .find(|entry| entry.name == item.name)
        {
            Some(default) => out.push(ActiveAspectParam {
                name: item.name.clone(),
                orb: default.orb,
            }),
            None => {
                let mut names: Vec<&str> =
                    ALL_ACTIVE_ASPECTS.iter().map(|entry| entry.name).collect();
                names.sort_unstable();
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "--aspects: unknown aspect {}; choose from {} (or give an explicit orb, 'name:6').",
                    py_repr(&item.name),
                    names.join(", ")
                )));
            }
        }
    }
    Ok(Some(out))
}

/// The stored subject a command names with `-s` (or `-S`), or a usable error.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text (`{cmd} needs {flag} <profile>`) when `spec` is missing or empty.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::check_stored_subject_spec;
///
/// assert!(check_stored_subject_spec(None, "synastry", "-s").is_err());
/// assert!(check_stored_subject_spec(Some("natal"), "synastry", "-s").is_ok());
/// ```
pub fn check_stored_subject_spec(spec: Option<&str>, cmd: &str, flag: &str) -> Result<()> {
    if spec.is_none_or(str::is_empty) {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "{cmd} needs {flag} <profile>"
        )));
    }
    Ok(())
}

/// Validate the relocated-place flags `transit` and `return` share.
///
/// Coordinates come as a whole group: the natal timezone standing in for a
/// new latitude/longitude would localise the moment in the wrong zone — a
/// multi-hour error in the houses, with no warning. A city geocodes, so it
/// excludes coordinates and cannot be honoured offline. Returns whether
/// coordinates were given (a city alone reads as `false`: it geocodes its
/// own place downstream).
///
/// # Errors
///
/// Returns the command's input error message with the verbatim pinned
/// text (interpolating `cmd`, `"transit"` or `"return"`) for a partial
/// coordinate group, a city mixed with coordinates, or a city offline.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::check_relocation;
///
/// assert_eq!(check_relocation([true, true, true], false, false, "transit").expect("valid"), true);
/// assert!(check_relocation([true, false, false], false, false, "transit").is_err());
/// ```
pub fn check_relocation(
    coordinates: [bool; 3],
    city: bool,
    offline: bool,
    cmd: &str,
) -> std::result::Result<bool, String> {
    let given = coordinates.into_iter().filter(|present| *present).count();
    if given > 0 && given < 3 {
        return Err(format!(
            "a relocated {cmd} needs --lat, --lng and --tz together (or none, to use the natal birthplace); the natal timezone does not match new coordinates."
        ));
    }
    if city && given > 0 {
        return Err(
            "pass either --city or --lat/--lng/--tz, not both: mixing them silently picks one place and drops the other."
                .to_owned(),
        );
    }
    if city && offline {
        return Err(format!(
            "--city cannot be resolved with --offline; drop it (geocoding needs the network) or pass --lat/--lng/--tz for an offline relocated {cmd}."
        ));
    }
    Ok(given > 0)
}

/// The transit `--to-date` / `--to-time` pairing: both or neither.
///
/// # Errors
///
/// Returns the command's input error message
/// text when exactly one is given.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::check_transit_moment;
///
/// assert!(check_transit_moment(Some("2024-06-01"), Some("10:30")).is_ok());
/// assert!(check_transit_moment(Some("2024-06-01"), None).is_err());
/// ```
pub fn check_transit_moment(
    to_date: Option<&str>,
    to_time: Option<&str>,
) -> std::result::Result<(), &'static str> {
    if to_time.is_none() != to_date.is_none() {
        return Err(
            "--to-date and --to-time go together (omit both to transit the current moment).",
        );
    }
    Ok(())
}

/// A return `--type` to its canonical form (`None` means the `Solar` default).
///
/// An explicit empty string returns the choice error. The pinned Python
/// expression `return_type or "Solar"` defaults an empty string to `Solar`.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text for anything but `Solar` / `Lunar` (case-insensitive).
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::resolve_return_type;
///
/// assert_eq!(resolve_return_type(None).expect("default"), "Solar");
/// assert!(resolve_return_type(Some("Mars")).is_err());
/// ```
pub fn resolve_return_type(value: Option<&str>) -> Result<&'static str> {
    let Some(raw) = value else {
        return Ok("Solar");
    };
    for canonical in RETURN_TYPES {
        if canonical.to_lowercase() == raw.trim().to_lowercase() {
            return Ok(canonical);
        }
    }
    Err(KerykeionError::InvalidConfiguration(format!(
        "--type must be {}, got {}",
        RETURN_TYPES.join(" or "),
        py_repr(raw)
    )))
}

/// A return `--year` is required.
///
/// # Errors
///
/// Returns the command's input error message
/// text when no year was given.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::check_return_year;
///
/// assert_eq!(check_return_year(Some(2024)).expect("given"), 2024);
/// assert!(check_return_year(None).is_err());
/// ```
pub fn check_return_year(year: Option<i64>) -> std::result::Result<i64, &'static str> {
    year.ok_or("return needs --year")
}

/// The resolved return-chart place: a city geocodes on its own, otherwise the
/// (relocated or natal) coordinate triple must be complete.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when a coordinate triple without a city is incomplete.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::check_return_place;
///
/// assert!(check_return_place(true, None, None, None).is_ok());
/// assert!(check_return_place(false, Some(41.9), Some(12.5), Some("Europe/Rome")).is_ok());
/// assert!(check_return_place(false, None, None, None).is_err());
/// ```
pub fn check_return_place(
    has_city: bool,
    lat: Option<f64>,
    lng: Option<f64>,
    tz: Option<&str>,
) -> Result<()> {
    if !has_city && (lat.is_none() || lng.is_none() || tz.is_none()) {
        return Err(KerykeionError::InvalidConfiguration(
            "return needs the return-chart location: pass --lat/--lng/--tz (or -s a profile with coordinates), or --city (geocoded).".to_owned(),
        ));
    }
    Ok(())
}

/// A progression `--target-year` is required.
///
/// # Errors
///
/// Returns the command's input error message
/// text when no target year was given.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::check_progression_target;
///
/// assert_eq!(check_progression_target(Some(2030)).expect("given"), 2030);
/// assert!(check_progression_target(None).is_err());
/// ```
pub fn check_progression_target(
    target_year: Option<i64>,
) -> std::result::Result<i64, &'static str> {
    target_year.ok_or("progression needs --target-year")
}

/// A subject `save` store name must not end in `.json`.
///
/// The store adds `.json` itself, and `-s` resolves a `.json` spec as a file
/// path, so such a profile would never load back. The check is
/// case-sensitive, like the pin (`"X.JSON"` passes the guard).
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text for a `.json`-suffixed name.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::check_profile_store_name;
///
/// assert!(check_profile_store_name("natal").is_ok());
/// assert!(check_profile_store_name("natal.json").is_err());
/// ```
pub fn check_profile_store_name(store_name: &str) -> Result<()> {
    if store_name.ends_with(".json") {
        return Err(KerykeionError::InvalidConfiguration(
            PROFILE_JSON_NAME_REFUSAL.to_owned(),
        ));
    }
    Ok(())
}

/// Source refusal shared by stored-profile and live command admission.
pub const PROFILE_JSON_NAME_REFUSAL: &str = "profile names cannot end in '.json': -s resolves a .json spec as a file path, so the stored profile would never load back. Drop the suffix (the store adds its own).";

/// The validated series range and sampling of `ephemeris` / `transits`.
///
/// Range order and offset-awareness are checked even under `--no-limit`
/// (that flag only lifts the sampling ceiling downstream). A missing `step`
/// reads as `1`; the pin spells it as `1 if step is None else step` rather
/// than `step or 1`, so an explicit `--step 0` fails instead of silently
/// becoming `1`.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when `--from` / `--to` is missing, the ISO forms mix awareness, the
/// range is inverted, the step type is unknown, or the step is not positive.
/// A malformed bound fails with the [`parse_iso_dt`] text.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::{StepType, series_range};
///
/// let (start, end, step_type, step) =
///     series_range("ephemeris", Some("2024-01-01"), Some("2024-02-01"), None, None).expect("valid");
/// assert_eq!((step_type, step), (StepType::Days, 1));
/// assert!(series_range("ephemeris", Some("2024-02-01"), Some("2024-01-01"), None, None).is_err());
/// ```
pub fn series_range(
    cmd: &str,
    from: Option<&str>,
    to: Option<&str>,
    step_type: Option<&str>,
    step: Option<i64>,
) -> Result<(IsoMoment, IsoMoment, StepType, i64)> {
    let (Some(from_raw), Some(to_raw)) = (from, to) else {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "{cmd} needs --from and --to"
        )));
    };
    let start = parse_iso_dt(from_raw)?;
    let end = parse_iso_dt(to_raw)?;
    if start.is_aware() != end.is_aware() {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "--from and --to must use the same ISO form (both offset-aware or both naive); got {} and {}.",
            py_repr(&start.isoformat()),
            py_repr(&end.isoformat())
        )));
    }
    if end.sort_key() < start.sort_key() {
        return Err(KerykeionError::InvalidConfiguration(
            "--to must not precede --from.".to_owned(),
        ));
    }
    let step_name = step_type.unwrap_or("days");
    let kind = StepType::parse(step_name).ok_or_else(|| {
        KerykeionError::InvalidConfiguration(format!(
            "--step-type must be {}, got {}",
            STEP_TYPES.join(" or "),
            py_repr(step_name)
        ))
    })?;
    let count = step.unwrap_or(1);
    if count <= 0 {
        return Err(KerykeionError::InvalidConfiguration(
            "--step must be a positive integer.".to_owned(),
        ));
    }
    Ok((start, end, kind, count))
}

/// The series sampling step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepType {
    /// Calendar days.
    Days,
    /// Hours.
    Hours,
    /// Minutes.
    Minutes,
}

impl StepType {
    /// The CLI spelling the pinned `StepType` literal carries.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            StepType::Days => "days",
            StepType::Hours => "hours",
            StepType::Minutes => "minutes",
        }
    }

    /// Parse a `--step-type` value exactly (the pin compares against the
    /// literal members with no case folding).
    #[must_use]
    pub const fn parse(value: &str) -> Option<Self> {
        match value.as_bytes() {
            b"days" => Some(StepType::Days),
            b"hours" => Some(StepType::Hours),
            b"minutes" => Some(StepType::Minutes),
            _ => None,
        }
    }
}

/// The `transits` flag exclusions: `--refine` sharpens exact moments and
/// requires `--events`; `--include-subjects` applies to transit moments and
/// cannot be combined with `--events`; `--calculate-dignities` on transits
/// requires `--include-subjects`.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text for the first violated exclusion in source order.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::check_transits_flags;
///
/// assert!(check_transits_flags(false, false, false, false).is_ok());
/// assert!(check_transits_flags(true, false, false, false).is_err());
/// ```
pub fn check_transits_flags(
    refine: bool,
    events_given: bool,
    include_subjects: bool,
    calculate_dignities: bool,
) -> Result<()> {
    let values = [refine, events_given, include_subjects, calculate_dignities];
    for (first, second, negate, message) in TRANSIT_FLAG_RULES {
        if values[first] && values[second] != negate {
            return Err(KerykeionError::InvalidConfiguration(message.to_owned()));
        }
    }
    Ok(())
}

/// Ordered transit exclusions: first operand, second operand, negation, message.
/// Indices address refine/events/include_subjects/calculate_dignities. Both typed
/// and live consumers preserve short-circuit order; these rules perform no IO.
pub const TRANSIT_FLAG_RULES: [(usize, usize, bool, &str); 3] = [
    (
        0,
        1,
        true,
        "--refine sharpens exact moments and requires --events.",
    ),
    (
        2,
        1,
        false,
        "--include-subjects applies to transit moments and cannot be combined with --events.",
    ),
    (
        3,
        2,
        true,
        "--calculate-dignities on transits requires --include-subjects.",
    ),
];

/// The subject-flag names every command signature must expose, in pinned order.
///
/// The pin reads a command's `locals()` for exactly these 22 names
/// (`_SUBJECT_FLAGS` in `commands/_shared.py`); overrides passed alongside
/// may additionally carry the flag-less [`SubjectFlags`] fields in
/// [`SUBJECT_OVERRIDE_FIELDS`]. Extra scope entries are ignored, like the
/// pin's fixed 22-name pick.
pub const SUBJECT_FLAGS: [&str; 22] = [
    "name",
    "date",
    "time",
    "seconds",
    "iso_utc",
    "lat",
    "lng",
    "tz",
    "city",
    "nation",
    "online",
    "offline",
    "altitude",
    "zodiac",
    "sidereal_mode",
    "houses",
    "perspective",
    "points",
    "fixed_stars",
    "with_flags",
    "without_flags",
    "set_flags",
];

/// Override-only subject fields: no dedicated CLI flag carries them, but
/// `_subject_from` accepts them as overrides. The `now` chart shape passes
/// `mode_override="current"` with the date/time fields nulled; the recipe
/// and `--set` paths carry the custom-ayanamsa pair.
pub const SUBJECT_OVERRIDE_FIELDS: [&str; 3] = [
    "custom_ayanamsa_t0",
    "custom_ayanamsa_ayan_t0",
    "mode_override",
];

/// One subject-flag value as a command scope carries it.
///
/// `argparse` already typed every flag, so each position holds its own
/// shape. [`SubjectScopeValue::Unset`] is a present-but-`None` flag ("not
/// given"), distinct from a flag absent from the scope entirely (which fails
/// the assertion in [`subject_from_scope`]).
#[derive(Debug, Clone, PartialEq)]
pub enum SubjectScopeValue {
    /// Present with `None`: the flag was not given.
    Unset,
    /// A string flag (`--name`, `--tz`, ...).
    Text(String),
    /// An integer flag (`--seconds`).
    Integer(i64),
    /// A decimal flag (`--lat`, `--lng`, `--altitude`, ...).
    Number(f64),
    /// A boolean flag (`--online`, `--offline`).
    Flag(bool),
    /// A repeatable flag (`--with`, `--without`, `--set`).
    Items(Vec<String>),
}

/// Build the [`SubjectFlags`] for a command from its scope plus overrides.
///
/// `scope` is the command's `locals()` (flag name → typed value);
/// `overrides` replaces scope entries, exactly like the pin's
/// `{**scope-pick, **overrides}` merge: commands use it both for flag-less
/// fields and to null exposed date/time flags in the `now` shape.
/// Repeatable flags left unset (`None`) become empty lists. Fields the pin's
/// `SubjectFlags` defaults (`custom_ayanamsa_*`, `mode_override`) stay
/// default unless overridden.
///
/// # Errors
///
/// * [`KerykeionError::InternalError`] with the verbatim pinned text when a
///   [`SUBJECT_FLAGS`] name sits in neither map (the pin's `AssertionError`;
///   missing names join in table order).
/// * [`KerykeionError::InvalidConfiguration`] with the verbatim CPython
///   `TypeError` text for an override key outside [`SUBJECT_FLAGS`] plus
///   [`SUBJECT_OVERRIDE_FIELDS`], or naming the flag for a mistyped scope
///   value (a defensive arm: the real parser guarantees the types). With
///   several unknown override keys the first name in sorted order is
///   reported; the pin reports the first in call order instead (proven on
///   the pin's `SubjectFlags`; unreachable through the real commands, whose
///   overrides are hardcoded). Likewise a present-but-wrong-typed repeatable
///   fails here where the pin's `given[name] or []` would coerce any falsy
///   value to `[]`.
///
/// # Examples
///
/// ```rust
/// use std::collections::HashMap;
/// use kerykeion_cli::call::cli_handlers::{SubjectScopeValue, subject_from_scope};
///
/// let mut scope = HashMap::new();
/// for name in ["name", "date", "time", "seconds", "iso_utc", "lat", "lng", "tz",
///     "city", "nation", "online", "offline", "altitude", "zodiac",
///     "sidereal_mode", "houses", "perspective", "points", "fixed_stars",
///     "with_flags", "without_flags", "set_flags"] {
///     scope.insert(name.to_owned(), SubjectScopeValue::Unset);
/// }
/// scope.insert("name".to_owned(), SubjectScopeValue::Text("Ada".into()));
/// let flags = subject_from_scope(&scope, &HashMap::new()).expect("complete scope");
/// assert_eq!(flags.name.as_deref(), Some("Ada"));
/// assert!(flags.with_flags.is_empty());
/// ```
///
/// ```rust
/// use std::collections::HashMap;
/// use kerykeion_cli::call::cli_handlers::{SUBJECT_FLAGS, SubjectScopeValue, subject_from_scope};
///
/// // Several unknown override keys: the first in sorted order is reported.
/// let scope: HashMap<String, SubjectScopeValue> = SUBJECT_FLAGS
///     .iter()
///     .map(|name| ((*name).to_owned(), SubjectScopeValue::Unset))
///     .collect();
/// let mut overrides = HashMap::new();
/// overrides.insert("zzz".to_owned(), SubjectScopeValue::Integer(1));
/// overrides.insert("aaa".to_owned(), SubjectScopeValue::Integer(2));
/// let err = subject_from_scope(&scope, &overrides).expect_err("unknown keys");
/// assert_eq!(
///     err.to_string(),
///     "SubjectFlags.__init__() got an unexpected keyword argument 'aaa'"
/// );
/// ```
pub fn subject_from_scope(
    scope: &HashMap<String, SubjectScopeValue>,
    overrides: &HashMap<String, SubjectScopeValue>,
) -> Result<SubjectFlags> {
    let missing: Vec<&str> = SUBJECT_FLAGS
        .iter()
        .copied()
        .filter(|name| !scope.contains_key(*name) && !overrides.contains_key(*name))
        .collect();
    if !missing.is_empty() {
        return Err(KerykeionError::InternalError(format!(
            "subject flags absent from the command signature: {}",
            missing.join(", ")
        )));
    }
    let mut unknown: Vec<&String> = overrides
        .keys()
        .filter(|name| {
            !SUBJECT_FLAGS.contains(&name.as_str())
                && !SUBJECT_OVERRIDE_FIELDS.contains(&name.as_str())
        })
        .collect();
    unknown.sort_unstable();
    if let Some(name) = unknown.first() {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "SubjectFlags.__init__() got an unexpected keyword argument {}",
            py_repr(name)
        )));
    }

    fn merged<'a>(
        name: &str,
        scope: &'a HashMap<String, SubjectScopeValue>,
        overrides: &'a HashMap<String, SubjectScopeValue>,
    ) -> &'a SubjectScopeValue {
        overrides
            .get(name)
            .or_else(|| scope.get(name))
            .unwrap_or(&SubjectScopeValue::Unset)
    }

    fn text(name: &str, value: &SubjectScopeValue) -> Result<Option<String>> {
        match value {
            SubjectScopeValue::Unset => Ok(None),
            SubjectScopeValue::Text(text) => Ok(Some(text.clone())),
            _ => Err(KerykeionError::InvalidConfiguration(format!(
                "subject flag {} expects a string",
                py_repr(name)
            ))),
        }
    }

    fn integer(name: &str, value: &SubjectScopeValue) -> Result<Option<i64>> {
        match value {
            SubjectScopeValue::Unset => Ok(None),
            SubjectScopeValue::Integer(value) => Ok(Some(*value)),
            _ => Err(KerykeionError::InvalidConfiguration(format!(
                "subject flag {} expects an integer",
                py_repr(name)
            ))),
        }
    }

    fn number(name: &str, value: &SubjectScopeValue) -> Result<Option<f64>> {
        match value {
            SubjectScopeValue::Unset => Ok(None),
            SubjectScopeValue::Number(value) => Ok(Some(*value)),
            _ => Err(KerykeionError::InvalidConfiguration(format!(
                "subject flag {} expects a number",
                py_repr(name)
            ))),
        }
    }

    fn flag(name: &str, value: &SubjectScopeValue) -> Result<Option<bool>> {
        match value {
            SubjectScopeValue::Unset => Ok(None),
            SubjectScopeValue::Flag(value) => Ok(Some(*value)),
            _ => Err(KerykeionError::InvalidConfiguration(format!(
                "subject flag {} expects a boolean",
                py_repr(name)
            ))),
        }
    }

    /// Repeatable options arrive as `None`: `given[name] or []`.
    fn items(name: &str, value: &SubjectScopeValue) -> Result<Vec<String>> {
        match value {
            SubjectScopeValue::Unset => Ok(Vec::new()),
            SubjectScopeValue::Items(values) => Ok(values.clone()),
            _ => Err(KerykeionError::InvalidConfiguration(format!(
                "subject flag {} expects a list",
                py_repr(name)
            ))),
        }
    }

    Ok(SubjectFlags {
        name: text("name", merged("name", scope, overrides))?,
        date: text("date", merged("date", scope, overrides))?,
        time: text("time", merged("time", scope, overrides))?,
        seconds: integer("seconds", merged("seconds", scope, overrides))?,
        iso_utc: text("iso_utc", merged("iso_utc", scope, overrides))?,
        lat: number("lat", merged("lat", scope, overrides))?,
        lng: number("lng", merged("lng", scope, overrides))?,
        tz: text("tz", merged("tz", scope, overrides))?,
        city: text("city", merged("city", scope, overrides))?,
        nation: text("nation", merged("nation", scope, overrides))?,
        online: flag("online", merged("online", scope, overrides))?,
        offline: flag("offline", merged("offline", scope, overrides))?,
        altitude: number("altitude", merged("altitude", scope, overrides))?,
        zodiac: text("zodiac", merged("zodiac", scope, overrides))?,
        sidereal_mode: text("sidereal_mode", merged("sidereal_mode", scope, overrides))?,
        houses: text("houses", merged("houses", scope, overrides))?,
        perspective: text("perspective", merged("perspective", scope, overrides))?,
        custom_ayanamsa_t0: number(
            "custom_ayanamsa_t0",
            merged("custom_ayanamsa_t0", scope, overrides),
        )?,
        custom_ayanamsa_ayan_t0: number(
            "custom_ayanamsa_ayan_t0",
            merged("custom_ayanamsa_ayan_t0", scope, overrides),
        )?,
        points: text("points", merged("points", scope, overrides))?,
        fixed_stars: text("fixed_stars", merged("fixed_stars", scope, overrides))?,
        with_flags: items("with_flags", merged("with_flags", scope, overrides))?,
        without_flags: items("without_flags", merged("without_flags", scope, overrides))?,
        set_flags: items("set_flags", merged("set_flags", scope, overrides))?,
        mode_override: text("mode_override", merged("mode_override", scope, overrides))?,
    })
}

/// Keep the flags actually given, dropping the unset ones.
///
/// The pin's `_given(**flags)` filters `None` so the library default
/// decides; every other value — including falsy ones like `0`, `""` or
/// `False` — is forwarded. Pair order is preserved.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::{SubjectScopeValue, given_flags};
///
/// let kept = given_flags(&[
///     ("lat", SubjectScopeValue::Number(41.9)),
///     ("lng", SubjectScopeValue::Unset),
/// ]);
/// assert_eq!(
///     kept,
///     vec![("lat".to_owned(), SubjectScopeValue::Number(41.9))]
/// );
/// ```
pub fn given_flags(flags: &[(&str, SubjectScopeValue)]) -> Vec<(String, SubjectScopeValue)> {
    flags
        .iter()
        .filter(|(_, value)| !matches!(value, SubjectScopeValue::Unset))
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect()
}

/// The series sampling a `_sampled` call carries: the validated step plus
/// whether `--no-limit` lifts the ceiling.
///
/// The pin's `_sampling_kwargs` returns `{"step_type", "step"}` under the
/// default ceiling and additionally forwards `max_days`/`max_hours`/
/// `max_minutes` as explicit `None` under `--no-limit`; [`SamplingKwargs`]
/// keeps the same observable choice as [`SamplingKwargs::lift_ceiling`], and
/// [`SamplingKwargs::ceiling_overrides`] replays the forwarded keys for the
/// later factory wiring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SamplingKwargs {
    /// The validated sampling step (`days` / `hours` / `minutes`).
    pub step_type: StepType,
    /// The validated stride (`1` when `--step` was omitted).
    pub step: i64,
    /// Whether `--no-limit` lifts the sampling ceiling.
    pub lift_ceiling: bool,
}

impl SamplingKwargs {
    /// The ceiling overrides forwarded to the factory: empty under the
    /// default ceiling; one explicit-`None` entry per ceiling key under
    /// `--no-limit`, in the pin's `update` order (`max_days`, `max_hours`,
    /// `max_minutes`).
    #[must_use]
    pub fn ceiling_overrides(&self) -> Vec<(&'static str, Option<u64>)> {
        if self.lift_ceiling {
            vec![
                ("max_days", None),
                ("max_hours", None),
                ("max_minutes", None),
            ]
        } else {
            Vec::new()
        }
    }
}

/// Build the series sampling shape: always the validated step, plus the
/// ceiling lift exactly when `no_limit` holds (the pin tests the flag's
/// truthiness; an absent `--no-limit` reaches this function as `false`).
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::{StepType, sampling_kwargs};
///
/// let kept = sampling_kwargs(StepType::Days, 1, false);
/// assert!(kept.ceiling_overrides().is_empty());
/// let lifted = sampling_kwargs(StepType::Hours, 6, true);
/// assert_eq!(lifted.ceiling_overrides().len(), 3);
/// ```
pub fn sampling_kwargs(step_type: StepType, step: i64, no_limit: bool) -> SamplingKwargs {
    SamplingKwargs {
        step_type,
        step,
        lift_ceiling: no_limit,
    }
}

/// A parsed sampling-ceiling refusal: `Too many <unit>: <requested> >
/// <ceiling>`, the shape `EphemerisDataFactory` raises when a series
/// exceeds its ceiling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CeilingRefusal {
    /// The sampled unit (`days`, `hours`, `minutes`).
    pub unit: String,
    /// The requested sample count.
    pub requested: u64,
    /// The ceiling that refused it.
    pub ceiling: u64,
}

fn split_ascii_digits(text: &str) -> Option<(&str, &str)> {
    let len = text.bytes().take_while(u8::is_ascii_digit).count();
    if len == 0 {
        return None;
    }
    Some(text.split_at(len))
}

/// Parse a factory ceiling refusal, anchored at the message start.
///
/// Like the pin's `_CEILING_MESSAGE.match`, trailing text past the ceiling
/// count is ignored; a non-matching message yields `None` so the caller can
/// re-raise it unchanged. Only the ASCII `\w`/`\d` grammar is covered (see
/// the module docs).
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::parse_ceiling_refusal;
///
/// let refusal = parse_ceiling_refusal("Too many days: 800 > 730")
///     .expect("ceiling refusal");
/// assert_eq!(refusal.unit, "days");
/// assert_eq!((refusal.requested, refusal.ceiling), (800, 730));
/// assert!(parse_ceiling_refusal("boom").is_none());
/// ```
pub fn parse_ceiling_refusal(message: &str) -> Option<CeilingRefusal> {
    let rest = message.strip_prefix("Too many ")?;
    let unit_len = rest
        .bytes()
        .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        .count();
    let (unit, rest) = rest.split_at(unit_len);
    if unit.is_empty() {
        return None;
    }
    let rest = rest.strip_prefix(": ")?;
    let (requested_digits, rest) = split_ascii_digits(rest)?;
    let rest = rest.strip_prefix(" > ")?;
    let (ceiling_digits, _) = split_ascii_digits(rest)?;
    Some(CeilingRefusal {
        unit: unit.to_owned(),
        requested: requested_digits.parse::<u64>().ok()?,
        ceiling: ceiling_digits.parse::<u64>().ok()?,
    })
}

/// Format an integer with `,` thousands separators, like Python's `f"{n:,}"`.
///
/// The comma goes before every digit whose distance from the leading group
/// is a positive multiple of three; positions inside the leading group
/// (where `index < first`) never take one. The subtraction is checked so
/// short leading groups (2-, 5-, 8-digit counts) cannot underflow.
fn format_thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    let first = digits.len() % 3;
    for (index, byte) in digits.bytes().enumerate() {
        if index != 0
            && index
                .checked_sub(first)
                .is_some_and(|distance| distance.is_multiple_of(3))
        {
            out.push(',');
        }
        out.push(char::from(byte));
    }
    out
}

/// The `SamplingLimitError` wording for a parsed ceiling refusal.
///
/// Byte-exact with the pin: the requested and ceiling counts carry `,`
/// thousands separators, followed by the narrow/step/`--no-limit` remedy.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::{CeilingRefusal, ceiling_limit_message};
///
/// let message = ceiling_limit_message(&CeilingRefusal {
///     unit: "minutes".to_owned(),
///     requested: 525_601,
///     ceiling: 525_600,
/// });
/// assert!(message.starts_with(
///     "the series would hold 525,601 minutes of ephemeris data; the ceiling is 525,600."
/// ));
/// ```
pub fn ceiling_limit_message(refusal: &CeilingRefusal) -> String {
    format!(
        "the series would hold {} {} of ephemeris data; the ceiling is {}. \
         Narrow the date range, increase --step, or pass --no-limit to override (at your own risk).",
        format_thousands(refusal.requested),
        refusal.unit,
        format_thousands(refusal.ceiling),
    )
}

/// Route a factory `ValueError` message through the `_sampled` mapping.
///
/// Ceiling refusals become [`KerykeionError::SamplingLimit`] with the
/// verbatim remedy wording (no chained cause, like the pin's `from None`);
/// any other message is returned unchanged as
/// [`KerykeionError::InvalidConfiguration`] (the typed analogue of the
/// pin's bare re-raise, still a `ValueError` upstream and exit 4
/// downstream). A non-`ValueError` failure propagates past `_sampled`
/// untouched in the pin. The factory caller handles those failures.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_handlers::map_sampled_error;
/// use kerykeion_core::foundation::error::KerykeionError;
///
/// assert!(matches!(
///     map_sampled_error("Too many days: 800 > 730"),
///     KerykeionError::SamplingLimit(_)
/// ));
/// assert_eq!(
///     map_sampled_error("boom").to_string(),
///     "boom",
/// );
/// ```
pub fn map_sampled_error(factory_message: &str) -> KerykeionError {
    match parse_ceiling_refusal(factory_message) {
        Some(refusal) => KerykeionError::SamplingLimit(ceiling_limit_message(&refusal)),
        None => KerykeionError::InvalidConfiguration(factory_message.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midnight_rollover_crosses_month_and_year() {
        let jan_end = parse_iso_dt("2024-01-31T24:00").expect("rollover");
        assert_eq!((jan_end.year, jan_end.month, jan_end.day), (2024, 2, 1));
        let year_end = parse_iso_dt("2024-12-31T24:00:00").expect("rollover");
        assert_eq!((year_end.year, year_end.month, year_end.day), (2025, 1, 1));
        assert!(parse_iso_dt("2024-01-15T24:01").is_err());
    }

    #[test]
    fn isoformat_echo_matches_python_forms() {
        let naive = parse_iso_dt("2024-01-15").expect("date");
        assert_eq!(naive.isoformat(), "2024-01-15T00:00:00");
        let aware = parse_iso_dt("2024-01-15T10:30Z").expect("aware");
        assert_eq!(aware.isoformat(), "2024-01-15T10:30:00+00:00");
        let frac = parse_iso_dt("2024-01-15 10:30:45.123").expect("fraction");
        assert_eq!(frac.isoformat(), "2024-01-15T10:30:45.123000");
    }

    #[test]
    fn aware_ordering_compares_instants() {
        // Wall clocks read 01:00 > 00:00, but the instants order the other
        // way (23:00Z < 24:00Z), so the range is valid only under UTC order.
        assert!(
            series_range(
                "ephemeris",
                Some("2024-01-01T01:00+02:00"),
                Some("2024-01-01T00:00+00:00"),
                None,
                None,
            )
            .is_ok()
        );
        assert!(
            series_range(
                "ephemeris",
                Some("2024-01-01T02:00+02:00"),
                Some("2024-01-01T00:30+01:00"),
                None,
                None,
            )
            .is_err()
        );
    }

    #[test]
    fn step_zero_fails_instead_of_becoming_one() {
        let err = series_range(
            "ephemeris",
            Some("2024-01-01"),
            Some("2024-02-01"),
            Some("days"),
            Some(0),
        )
        .expect_err("step 0 fails");
        assert!(matches!(err, KerykeionError::InvalidConfiguration(_)));
    }

    #[test]
    fn subject_scope_missing_flags_report_in_table_order() {
        let scope: HashMap<String, SubjectScopeValue> = HashMap::new();
        let err = subject_from_scope(&scope, &HashMap::new()).expect_err("empty scope");
        assert_eq!(
            err.to_string(),
            format!(
                "subject flags absent from the command signature: {}",
                SUBJECT_FLAGS.join(", ")
            )
        );
        assert!(matches!(err, KerykeionError::InternalError(_)));
        assert!(!err.is_user_error());
    }

    #[test]
    fn subject_scope_override_satisfies_presence() {
        let mut scope: HashMap<String, SubjectScopeValue> = SUBJECT_FLAGS
            .iter()
            .map(|name| ((*name).to_owned(), SubjectScopeValue::Unset))
            .collect();
        scope.remove("tz");
        let mut overrides = HashMap::new();
        overrides.insert("tz".to_owned(), SubjectScopeValue::Text("UTC".into()));
        let flags = subject_from_scope(&scope, &overrides).expect("override counts");
        assert_eq!(flags.tz.as_deref(), Some("UTC"));
    }

    #[test]
    fn subject_scope_unknown_override_reuses_cpython_text() {
        let scope: HashMap<String, SubjectScopeValue> = SUBJECT_FLAGS
            .iter()
            .map(|name| ((*name).to_owned(), SubjectScopeValue::Unset))
            .collect();
        let mut overrides = HashMap::new();
        overrides.insert("bogus".to_owned(), SubjectScopeValue::Integer(1));
        let err = subject_from_scope(&scope, &overrides).expect_err("unknown key");
        assert_eq!(
            err.to_string(),
            "SubjectFlags.__init__() got an unexpected keyword argument 'bogus'"
        );
        assert!(matches!(err, KerykeionError::InvalidConfiguration(_)));
    }

    #[test]
    fn subject_scope_mode_override_is_legal() {
        let scope: HashMap<String, SubjectScopeValue> = SUBJECT_FLAGS
            .iter()
            .map(|name| ((*name).to_owned(), SubjectScopeValue::Unset))
            .collect();
        let mut overrides = HashMap::new();
        overrides.insert(
            "mode_override".to_owned(),
            SubjectScopeValue::Text("current".into()),
        );
        let flags = subject_from_scope(&scope, &overrides).expect("now shape");
        assert_eq!(flags.mode_override.as_deref(), Some("current"));
    }

    #[test]
    fn subject_scope_mistyped_value_names_the_flag() {
        let mut scope: HashMap<String, SubjectScopeValue> = SUBJECT_FLAGS
            .iter()
            .map(|name| ((*name).to_owned(), SubjectScopeValue::Unset))
            .collect();
        scope.insert("lat".to_owned(), SubjectScopeValue::Text("north".into()));
        let err = subject_from_scope(&scope, &HashMap::new()).expect_err("mistyped lat");
        assert_eq!(err.to_string(), "subject flag 'lat' expects a number");
    }

    #[test]
    fn given_flags_keeps_falsy_given_values() {
        let kept = given_flags(&[
            ("lat", SubjectScopeValue::Number(41.9)),
            ("lng", SubjectScopeValue::Unset),
            ("name", SubjectScopeValue::Text(String::new())),
            ("online", SubjectScopeValue::Flag(false)),
        ]);
        assert_eq!(
            kept,
            vec![
                ("lat".to_owned(), SubjectScopeValue::Number(41.9)),
                ("name".to_owned(), SubjectScopeValue::Text(String::new())),
                ("online".to_owned(), SubjectScopeValue::Flag(false)),
            ]
        );
    }

    #[test]
    fn ceiling_parser_rejects_partial_shapes() {
        assert!(parse_ceiling_refusal("Too many : 1 > 2").is_none());
        assert!(parse_ceiling_refusal("Too many days : 800 > 730").is_none());
        assert!(parse_ceiling_refusal("Too many days: -5 > 730").is_none());
        assert!(parse_ceiling_refusal("Too many days: 800>730").is_none());
        assert!(parse_ceiling_refusal("too many days: 800 > 730").is_none());
    }

    #[test]
    fn ceiling_parser_ignores_trailing_text() {
        let refusal =
            parse_ceiling_refusal("Too many hours: 9000 > 8760 (extra)").expect("prefix match");
        assert_eq!(refusal.unit, "hours");
        assert_eq!((refusal.requested, refusal.ceiling), (9000, 8760));
    }

    #[test]
    fn thousands_grouping_matches_python_format() {
        assert_eq!(
            ceiling_limit_message(&CeilingRefusal {
                unit: "days".to_owned(),
                requested: 800,
                ceiling: 730,
            }),
            "the series would hold 800 days of ephemeris data; the ceiling is 730. \
             Narrow the date range, increase --step, or pass --no-limit to override (at your own risk)."
        );
        assert!(
            ceiling_limit_message(&CeilingRefusal {
                unit: "minutes".to_owned(),
                requested: 1_234_567,
                ceiling: 525_600,
            })
            .starts_with("the series would hold 1,234,567 minutes")
        );
        // Every digit width through 9 digits, byte-exact with Python
        // `f"{n:,}"`. The 2-/5-/8-digit widths used to underflow the
        // `index - first` subtraction and panic the binary (exit 101) on
        // e.g. a 36,525-day request instead of refusing with exit 8.
        for (value, want) in [
            (0_u64, "0"),
            (12, "12"),
            (730, "730"),
            (1_234, "1,234"),
            (8_760, "8,760"),
            (12_345, "12,345"),
            (36_525, "36,525"),
            (123_456, "123,456"),
            (525_600, "525,600"),
            (1_234_567, "1,234,567"),
            (12_345_678, "12,345,678"),
            (100_000_000, "100,000,000"),
        ] {
            assert_eq!(format_thousands(value), want, "value {value}");
        }
    }
}
