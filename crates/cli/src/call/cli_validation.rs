//! CLI subject-input validation.
//!
//! This module ports the pure validation semantics of the pinned
//! `kerykeion-cli` 6.0.3 `cli/kerykeion_cli/subject_resolver.py`: the
//! `YYYY-MM-DD` / `HH:MM[:SS]` grammars, the sidereal-mode / perspective /
//! house-system canonicalisations, the `--points` / `--fixed-stars`
//! preset-or-list rule, the `--with` / `--without` feature names, the
//! `--set key=value` shape checks, the place-group mutual exclusions, the
//! online-mode default, the subject-mode resolution and the moment
//! requirements that `materialize` enforces before touching the factory.
//! Every failure message is byte-exact with the pinned `ValueError` text,
//! carried as [`KerykeionError::InvalidConfiguration`] (the typed analogue
//! of invalid CLI input).
//!
//! An absent flag is represented by `None`.
//!
//! Reference: `validation/references/reference-cli-validation/cases.json`, dumped by
//! `tools/reference/dump_cli_validation_reference.py` from `git show <pin>` by running
//! the real pinned functions (stubbed `kerykeion` / `kerykeion_cli` imports
//! carry AST-extracted pinned data; no backend import).
//!
//! # Examples
//!
//! ```rust
//! use kerykeion_cli::call::cli_validation::{parse_date, resolve_house_system};
//! use kerykeion_core::foundation::systems::HouseSystem;
//!
//! assert_eq!(parse_date("1990-07-15").expect("valid"), (1990, 7, 15));
//! assert_eq!(
//!     resolve_house_system(Some("whole-sign")).expect("valid"),
//!     Some(HouseSystem::WholeSign)
//! );
//! ```

use kerykeion_core::configuration::settings::{
    ALL_ACTIVE_POINTS, AXIAL_POINTS, BEHENIAN_FIXED_STARS, DEFAULT_ACTIVE_POINTS,
    DEFAULT_FIXED_STARS, LUNAR_NODES, MAIN_PLANETS, ROYAL_FIXED_STARS, TRADITIONAL_ACTIVE_POINTS,
    URANIAN_ACTIVE_POINTS, V5_DEFAULT_ACTIVE_POINTS,
};
use kerykeion_core::foundation::error::{KerykeionError, Result};
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};

/// Apply source civil-component ranges in their observable order.
/// The callback owns raw numeric comparison protocols. Dates admit year zero
/// and BCE without a year restriction; factory calendar validation is separate.
/// Returns the first failing component; callback errors propagate unchanged.
pub fn moment_ranges<E>(
    time: bool,
    mut compare: impl FnMut(usize, i32, i32) -> std::result::Result<bool, E>,
) -> std::result::Result<Option<&'static str>, E> {
    let parts: &[(usize, i32, i32, &str)] = if time {
        &[
            (0, 0, 23, "hour"),
            (1, 0, 59, "minute"),
            (2, 0, 59, "seconds"),
        ]
    } else {
        &[(1, 1, 12, "month"), (2, 1, 31, "day")]
    };
    for &(index, low, high, name) in parts {
        if !compare(index, low, high)? {
            return Ok(Some(name));
        }
    }
    Ok(None)
}

/// Inline subject flags gathered from a command (`None` = not given).
///
/// This mirrors the pinned `SubjectFlags` dataclass field for field, so the
/// profile merger can consume it unchanged. The two
/// `custom_ayanamsa_*` fields have no dedicated CLI flag in the pin (the
/// recipe and `--set` carry them); `transit` inherits them so a natal cast
/// with a `USER` ayanamsa still rebuilds. `mode_override` is set by `now`
/// (`"current"`), which dispatches to the current-time constructor.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SubjectFlags {
    /// Subject display name (`--name`).
    pub name: Option<String>,
    /// Calendar date `YYYY-MM-DD` (negative year = BCE; `--date`).
    pub date: Option<String>,
    /// Clock time `HH:MM` or `HH:MM:SS` (`--time`).
    pub time: Option<String>,
    /// Seconds component of the birth time (`--seconds`).
    pub seconds: Option<i64>,
    /// ISO-8601 UTC timestamp instead of `--date`/`--time` (`--iso-utc`).
    pub iso_utc: Option<String>,
    /// Birth latitude in decimal degrees (`--lat`).
    pub lat: Option<f64>,
    /// Birth longitude in decimal degrees (`--lng`).
    pub lng: Option<f64>,
    /// IANA timezone (`--tz` / `--tz-str`).
    pub tz: Option<String>,
    /// City name (display, and GeoNames when online; `--city`).
    pub city: Option<String>,
    /// ISO country code or name (`--nation`).
    pub nation: Option<String>,
    /// Explicit online request (`--online` / `--no-online`).
    pub online: Option<bool>,
    /// Explicit offline request (`--offline`).
    pub offline: Option<bool>,
    /// Birth altitude in metres (`--altitude`).
    pub altitude: Option<f64>,
    /// Zodiac type (`--zodiac`).
    pub zodiac: Option<String>,
    /// Ayanamsa for sidereal charts (`--sidereal-mode`).
    pub sidereal_mode: Option<String>,
    /// House system letter or name (`--houses`).
    pub houses: Option<String>,
    /// Observation center / corrections (`--perspective`).
    pub perspective: Option<String>,
    /// Custom ayanamsa epoch (recipe/`--set` only; no dedicated flag).
    pub custom_ayanamsa_t0: Option<f64>,
    /// Custom ayanamsa offset at the epoch (recipe/`--set` only).
    pub custom_ayanamsa_ayan_t0: Option<f64>,
    /// Point set preset or comma list (`--points`).
    pub points: Option<String>,
    /// Fixed-star preset or comma list (`--fixed-stars`).
    pub fixed_stars: Option<String>,
    /// Enabled `calculate_*` features (`--with`, repeatable).
    pub with_flags: Vec<String>,
    /// Disabled `calculate_*` features (`--without`, repeatable).
    pub without_flags: Vec<String>,
    /// Advanced profile fields as `key=value` (`--set`, repeatable).
    pub set_flags: Vec<String>,
    /// Mode override (`now` sets `"current"`).
    pub mode_override: Option<String>,
}

/// The subject-construction mode `merge_inputs` resolves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubjectMode {
    /// Birth-data construction (`from_birth_data`).
    Birth,
    /// ISO-UTC construction (`from_iso_utc_time`).
    IsoUtc,
    /// Current-moment construction (`from_current_time`).
    Current,
}

/// Missing ISO timestamp refusal shared by live and standalone materialization.
pub const MISSING_ISO_UTC: &str = "iso_utc mode needs --iso-utc";
/// Missing civil date refusal, before inspecting the time or calculating a subject.
pub const MISSING_BIRTH_DATE: &str = "birth mode needs --date (or a profile with a date)";
/// Missing civil time refusal; birth mode must not fill a natal time from now.
pub const MISSING_BIRTH_TIME: &str = "birth mode needs --time (HH:MM[:SS]); a natal chart requires a birth time. Pass --time, or use `kerykeion now` for the current moment.";

impl SubjectMode {
    /// The recipe `mode` string the pinned merge writes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            SubjectMode::Birth => "birth",
            SubjectMode::IsoUtc => "iso_utc",
            SubjectMode::Current => "current",
        }
    }
}

/// Render CLI string diagnostics through the shared native repr owner.
/// Quote selection, control escaping and the locked Unicode printability profile
/// are defined by [`kerykeion_core::foundation::utilities::python_repr_str`]. No parsing or IO occurs;
/// callers retain their existing validation and error order.
pub(crate) fn py_repr(value: &str) -> String {
    kerykeion_core::foundation::utilities::python_repr_str(value)
}

/// Shared source grammar, integer conversion and ordered range admission.
/// Python whitespace includes C0 separators beyond Unicode White_Space.
/// No calendar or timezone calculation is performed at this boundary.
fn parse_moment(value: &str, time: bool) -> Result<[i32; 3]> {
    let values = if time {
        kerykeion_core::foundation::civil_text::parse_clock_fields(value)
    } else {
        kerykeion_core::foundation::civil_text::parse_calendar_fields(value)
    }
    .ok_or_else(|| {
        KerykeionError::InvalidConfiguration(format!(
            "invalid {} {}; expected {}",
            if time { "time" } else { "date" },
            py_repr(value),
            if time {
                "HH:MM or HH:MM:SS"
            } else {
                "YYYY-MM-DD (negative year = BCE)"
            }
        ))
    })?;
    let failed = moment_ranges(time, |index, low, high| {
        Ok::<_, std::convert::Infallible>((low..=high).contains(&values[index]))
    })
    .unwrap();
    if let Some(name) = failed {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "{name} out of range in {}",
            py_repr(value)
        )));
    }
    Ok(values)
}

/// `YYYY-MM-DD` (negative year = BCE) to integers.
///
/// Dates go through the source regex grammar rather than a calendar parser:
/// the pinned regex: a general ISO parser rejects year < 1, and BCE is a
/// real case. The pinned grammar is the regex `^\s*(-?\d{1,5})-(\d{1,2})-(\d{1,2})\s*$`
/// with month `1–12` and day `1–31` range checks. There is deliberately no
/// month-length check (`2024-02-30` parses); the factory owns calendar
/// validity. Surrounding whitespace is allowed; the year keeps its sign.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when the shape or a range check fails.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_validation::parse_date;
///
/// assert_eq!(parse_date("-500-03-21").expect("valid"), (-500, 3, 21));
/// // No month-length check, like the pin:
/// assert!(parse_date("2024-02-30").is_ok());
/// assert!(parse_date("1990-13-01").is_err());
/// ```
pub fn parse_date(value: &str) -> Result<(i32, u32, u32)> {
    let [year, month, day] = parse_moment(value, false)?;
    Ok((year, month as u32, day as u32))
}

/// `HH:MM` or `HH:MM:SS` to hour, minute and seconds.
///
/// The pinned grammar is `^\s*(\d{1,2}):(\d{2})(?::(\d{2}))?\s*$`: the hour
/// takes one or two digits while minutes and seconds require exactly two.
/// Ranges are hour `0–23`, minute/second `0–59`; a missing seconds field
/// reads as `0`.
/// Unicode decimal digits and Python whitespace separators are accepted.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when the shape or a range check fails.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_validation::parse_time;
///
/// assert_eq!(parse_time("10:30").expect("valid"), (10, 30, 0));
/// assert_eq!(parse_time("10:30:45").expect("valid"), (10, 30, 45));
/// assert!(parse_time("10:3").is_err());
/// ```
pub fn parse_time(value: &str) -> Result<(u32, u32, u32)> {
    let [hour, minute, seconds] = parse_moment(value, true)?;
    Ok((hour as u32, minute as u32, seconds as u32))
}

/// Canonicalise a [`SiderealMode`] name case-insensitively.
///
/// The pinned resolver tries the stripped value as typed, then its
/// upper-case form; anything else is invalid input. On failure the pin
/// appends a `difflib` close-match hint (`Did you mean: …?`, `n=3`,
/// `cutoff=0.5` over the upper-cased word and the member spellings), empty
/// when nothing is close.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text, hint suffix included, for unknown modes.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_validation::resolve_sidereal_mode;
/// use kerykeion_core::foundation::systems::SiderealMode;
///
/// assert_eq!(resolve_sidereal_mode(Some("lahiri")).expect("valid"), Some(SiderealMode::Lahiri));
/// assert_eq!(resolve_sidereal_mode(None).expect("valid"), None);
/// ```
pub fn resolve_sidereal_mode(value: Option<&str>) -> Result<Option<SiderealMode>> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let stripped = raw.trim();
    if let Ok(mode) = SiderealMode::parse(stripped) {
        return Ok(Some(mode));
    }
    let upper = stripped.to_uppercase();
    if let Ok(mode) = SiderealMode::parse(&upper) {
        return Ok(Some(mode));
    }
    let modes: Vec<&str> = SiderealMode::ALL.iter().map(|mode| mode.as_str()).collect();
    Err(KerykeionError::InvalidConfiguration(format!(
        "unknown sidereal mode {} (see `kerykeion info literals SiderealMode` for the valid names).{}",
        py_repr(raw),
        crate::call::cli_hints::sidereal_hint(&upper, &modes)
    )))
}

/// Canonicalise a [`Perspective`]: case-, space-, dash- and
/// underscore-insensitive.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text (naming the valid spellings in code-point order) for unknown values.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_validation::resolve_perspective;
/// use kerykeion_core::foundation::systems::Perspective;
///
/// assert_eq!(
///     resolve_perspective(Some("true-geocentric")).expect("valid"),
///     Some(Perspective::TrueGeocentric)
/// );
/// ```
pub fn resolve_perspective(value: Option<&str>) -> Result<Option<Perspective>> {
    const ALL: [Perspective; 11] = [
        Perspective::ApparentGeocentric,
        Perspective::Heliocentric,
        Perspective::Topocentric,
        Perspective::TrueGeocentric,
        Perspective::Selenocentric,
        Perspective::Mercurycentric,
        Perspective::Venuscentric,
        Perspective::Marscentric,
        Perspective::Jupitercentric,
        Perspective::Saturncentric,
        Perspective::Barycentric,
    ];
    let Some(raw) = value else {
        return Ok(None);
    };
    let key = raw.trim().to_lowercase().replace(['-', '_'], " ");
    for candidate in ALL {
        if candidate.as_str().to_lowercase() == key {
            return Ok(Some(candidate));
        }
    }
    let mut names: Vec<&str> = ALL.iter().map(|p| p.as_str()).collect();
    names.sort_unstable();
    Err(KerykeionError::InvalidConfiguration(format!(
        "unknown perspective {}; give one of: {}.",
        py_repr(raw),
        names.join(", ")
    )))
}

/// The pinned `--houses` name table (`_HOUSES_BY_NAME`), in source order.
///
/// Shared with [`crate::call::cli_info::houses_info`] so the `info` report reads
/// the same table the resolver validates against.
pub(crate) const HOUSES_BY_NAME: [(&str, HouseSystem); 17] = [
    ("placidus", HouseSystem::Placidus),
    ("plac", HouseSystem::Placidus),
    ("koch", HouseSystem::Koch),
    ("whole_sign", HouseSystem::WholeSign),
    ("wholesign", HouseSystem::WholeSign),
    ("whole", HouseSystem::WholeSign),
    ("campanus", HouseSystem::Campanus),
    ("regiomontanus", HouseSystem::Regiomontanus),
    ("equal", HouseSystem::Equal),
    ("equal_house", HouseSystem::Equal),
    ("morinus", HouseSystem::Morinus),
    ("porphyry", HouseSystem::Porphyry),
    ("porphyrius", HouseSystem::Porphyry),
    ("meridian", HouseSystem::Meridian),
    ("azimuthal", HouseSystem::Horizon),
    ("polich_page", HouseSystem::PolichPage),
    ("apc", HouseSystem::Apc),
];

/// Every [`HouseSystem`] variant, for the letter-error spelling inventory.
///
/// Shared with [`crate::call::cli_info::houses_info`] so the `info` report reads
/// the same code set the letter arm validates against.
pub(crate) const ALL_CODES: [HouseSystem; 23] = [
    HouseSystem::Equal,
    HouseSystem::Alcabitius,
    HouseSystem::Campanus,
    HouseSystem::EqualMc,
    HouseSystem::Carter,
    HouseSystem::Horizon,
    HouseSystem::Sunshine,
    HouseSystem::SunshineAlt,
    HouseSystem::Koch,
    HouseSystem::PullenSd,
    HouseSystem::Morinus,
    HouseSystem::EqualAries,
    HouseSystem::Porphyry,
    HouseSystem::Placidus,
    HouseSystem::PullenSr,
    HouseSystem::Regiomontanus,
    HouseSystem::Sripati,
    HouseSystem::PolichPage,
    HouseSystem::KrusinskiPisaGoelzer,
    HouseSystem::Vehlow,
    HouseSystem::WholeSign,
    HouseSystem::Meridian,
    HouseSystem::Apc,
];

/// The single-letter arm of [`resolve_house_system`]: the letter as typed,
/// else its upper-case form, else the verbatim letter error.
fn single_letter_house(raw: &str, ch: char) -> Result<Option<HouseSystem>> {
    if let Ok(system) = HouseSystem::from_code(ch) {
        return Ok(Some(system));
    }
    let upper = ch.to_uppercase().collect::<String>();
    let mut upper_chars = upper.chars();
    if let (Some(single), None) = (upper_chars.next(), upper_chars.next())
        && let Ok(system) = HouseSystem::from_code(single)
    {
        return Ok(Some(system));
    }
    let mut letters: Vec<char> = ALL_CODES.iter().map(|s| s.code()).collect();
    letters.sort_unstable();
    let spelled = letters
        .iter()
        .map(std::string::ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    Err(KerykeionError::InvalidConfiguration(format!(
        "unknown house-system letter {}; give a valid letter ({}) or a name (placidus, koch, whole-sign, porphyry, …).",
        py_repr(raw),
        spelled
    )))
}

/// A single letter or a common name to the [`HouseSystem`] identifier.
///
/// Case matters for letters (`"i"` and `"I"` are two systems): a letter
/// valid as typed is kept, otherwise the upper-case form is tried, then the
/// value is rejected as a letter. Longer values — and single characters that
/// are not letters (`"?"` takes the name arm, not the letter arm, like the
/// pinned `len == 1 and isalpha` gate) — go through the name table after
/// lower-casing and dash-to-underscore normalisation.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text: the letter arm (naming the valid letters in code-point order) for a
/// single alphabetic character, the name arm otherwise.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_validation::resolve_house_system;
/// use kerykeion_core::foundation::systems::HouseSystem;
///
/// assert_eq!(resolve_house_system(Some("p")).expect("valid"), Some(HouseSystem::Placidus));
/// assert_eq!(resolve_house_system(Some("whole-sign")).expect("valid"), Some(HouseSystem::WholeSign));
/// ```
pub fn resolve_house_system(value: Option<&str>) -> Result<Option<HouseSystem>> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    let mut chars = trimmed.chars();
    if let (Some(first), None) = (chars.next(), chars.next())
        && first.is_alphabetic()
    {
        return single_letter_house(raw, first);
    }
    let key = trimmed.to_lowercase().replace('-', "_");
    for (name, system) in HOUSES_BY_NAME {
        if name == key {
            return Ok(Some(system));
        }
    }
    Err(KerykeionError::InvalidConfiguration(format!(
        "unknown house system {}; give a letter (P, K, W, C, R, A, M, …) or a name (placidus, koch, whole-sign, …).",
        py_repr(raw)
    )))
}

/// A `--points` preset alias or comma-separated list of point names.
///
/// Preset lookup is case-insensitive with dashes normalised to underscores
/// (`default`, `all`, `traditional`, `v5`, `uranian`, `main`, `nodes`,
/// `axes`); anything else splits on commas with surrounding whitespace
/// dropped. Names are returned verbatim — the factory validates them, not
/// this resolver.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when the list is empty.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_validation::resolve_points;
///
/// assert_eq!(
///     resolve_points(Some("nodes")).expect("valid").expect("list"),
///     ["Mean_North_Lunar_Node", "True_North_Lunar_Node"].map(str::to_owned)
/// );
/// assert_eq!(
///     resolve_points(Some("Sun, Moon")).expect("valid").expect("list"),
///     ["Sun", "Moon"].map(str::to_owned)
/// );
/// ```
pub fn resolve_points(value: Option<&str>) -> Result<Option<Vec<String>>> {
    const PRESETS: [(&str, &[AstrologicalPoint]); 8] = [
        ("default", &DEFAULT_ACTIVE_POINTS),
        ("all", &ALL_ACTIVE_POINTS),
        ("traditional", &TRADITIONAL_ACTIVE_POINTS),
        ("v5", &V5_DEFAULT_ACTIVE_POINTS),
        ("uranian", &URANIAN_ACTIVE_POINTS),
        ("main", &MAIN_PLANETS),
        ("nodes", &LUNAR_NODES),
        ("axes", &AXIAL_POINTS),
    ];
    resolve_preset_or_list(value, "point set", &PRESETS, |points| {
        points.iter().map(|p| p.as_str().to_owned()).collect()
    })
}

/// A `--fixed-stars` preset alias or comma-separated list of star names.
///
/// Presets are `royal`, `behenian` and `default-stars` (dash-insensitive);
/// anything else splits on commas like [`resolve_points`]. Names are
/// returned verbatim.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when the list is empty.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_validation::resolve_fixed_stars;
///
/// assert_eq!(
///     resolve_fixed_stars(Some("royal")).expect("valid").expect("list"),
///     ["Aldebaran", "Regulus", "Antares", "Fomalhaut"].map(str::to_owned)
/// );
/// ```
pub fn resolve_fixed_stars(value: Option<&str>) -> Result<Option<Vec<String>>> {
    const PRESETS: [(&str, &[&str]); 3] = [
        ("royal", &ROYAL_FIXED_STARS),
        ("behenian", &BEHENIAN_FIXED_STARS),
        ("default_stars", &DEFAULT_FIXED_STARS),
    ];
    resolve_preset_or_list(value, "fixed-star set", &PRESETS, |stars| {
        stars.iter().map(|s| (*s).to_owned()).collect()
    })
}

/// Shared preset-or-list rule behind [`resolve_points`] and
/// [`resolve_fixed_stars`].
///
/// A preset alias (stripped, lower-cased, dashes normalised to underscores:
/// `all`, `royal`, `default-stars`…) wins; anything else splits the raw
/// value on commas with surrounding whitespace dropped and empty items
/// removed, and names travel verbatim. An input with no preset match and no
/// surviving item (empty or all-commas) is invalid input.
fn resolve_preset_or_list<T>(
    value: Option<&str>,
    label: &str,
    presets: &[(&str, &[T])],
    render: impl Fn(&[T]) -> Vec<String>,
) -> Result<Option<Vec<String>>> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let key = raw.trim().to_lowercase().replace('-', "_");
    for (name, preset) in presets {
        if *name == key {
            return Ok(Some(render(preset)));
        }
    }
    let parts: Vec<String> = raw
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    if parts.is_empty() {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "empty {label} {}",
            py_repr(raw)
        )));
    }
    Ok(Some(parts))
}

/// A `--with` / `--without` feature name to its `calculate_*` field.
///
/// The `calculate_` prefix is optional (`lunar_phase` and
/// `calculate_lunar_phase` both work); matching is case-insensitive on the
/// stripped value.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text (naming the valid features in code-point order) for unknown names.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_validation::calc_feature_param;
///
/// assert_eq!(calc_feature_param("lunar_phase").expect("valid"), "calculate_lunar_phase");
/// assert!(calc_feature_param("bogus").is_err());
/// ```
pub fn calc_feature_param(feature: &str) -> Result<&'static str> {
    const FEATURES: [(&str, &str); 6] = [
        ("lunar_phase", "calculate_lunar_phase"),
        ("dignities", "calculate_dignities"),
        ("nakshatra", "calculate_nakshatra"),
        ("gauquelin", "calculate_gauquelin"),
        ("nutation", "calculate_nutation"),
        ("local_space", "calculate_local_space"),
    ];
    let key = feature.trim().to_lowercase();
    let short = key.strip_prefix("calculate_").unwrap_or(&key);
    for (name, field) in FEATURES {
        if name == short {
            return Ok(field);
        }
    }
    let mut names: Vec<&str> = FEATURES.iter().map(|(name, _)| *name).collect();
    names.sort_unstable();
    Err(KerykeionError::InvalidConfiguration(format!(
        "unknown feature {} for --with/--without; choose from {}.",
        py_repr(feature),
        names.join(", ")
    )))
}

/// Split one `--set key=value` flag and refuse private keys.
///
/// Both halves are stripped; the allowlist check against the profile recipe
/// and value coercion run during profile assembly.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when the flag carries no `=` or the key starts with `_`.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_validation::check_set_flag;
///
/// assert_eq!(check_set_flag("zodiac_type=sidereal").expect("valid"), ("zodiac_type", "sidereal"));
/// assert!(check_set_flag("oops").is_err());
/// ```
pub fn check_set_flag(item: &str) -> Result<(&str, &str)> {
    let Some((key, raw_value)) = item.split_once('=') else {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "--set expects key=value, got {}",
            py_repr(item)
        )));
    };
    let key = key.trim();
    let raw_value = raw_value.trim();
    if key.starts_with('_') {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "--set refuses private parameter {}",
            py_repr(key)
        )));
    }
    Ok((key, raw_value))
}

/// Reject a partial `--lat` / `--lng` / `--tz` coordinate group.
///
/// Coordinates are all-or-nothing: one or two of the three silently mixes
/// caller values with geocoded defaults, so the pinned merge fails instead.
/// Pass post-merge presence (inline flags over the stored recipe): the pin
/// reads the merged recipe dict, so a profile-supplied coordinate counts as
/// given here.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text (naming the given flags in `--lat, --lng, --tz` order) for partial
/// groups.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_validation::check_coordinate_group;
///
/// assert!(check_coordinate_group(true, true, true).is_ok());
/// assert!(check_coordinate_group(false, false, false).is_ok());
/// assert!(check_coordinate_group(true, false, false).is_err());
/// ```
pub fn check_coordinate_group(lat: bool, lng: bool, tz: bool) -> Result<()> {
    let given: Vec<&str> = [("--lat", lat), ("--lng", lng), ("--tz", tz)]
        .into_iter()
        .filter_map(|(flag, present)| present.then_some(flag))
        .collect();
    if !given.is_empty() && given.len() < 3 {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "coordinates are all-or-nothing: only {} given. Pass --lat, --lng and --tz together, or none of them (and let the city/geocode default supply the place); a partial group silently mixes your values with geocoded defaults.",
            given.join(", ")
        )));
    }
    Ok(())
}

/// Reject `--online` together with `--offline`.
///
/// Only literal `Some(true)` counts on either side: `--no-online`
/// (`Some(false)`) means the same as `--offline` and combines freely with
/// it.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when both are requested.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_validation::check_online_offline;
///
/// assert!(check_online_offline(Some(true), None).is_ok());
/// assert!(check_online_offline(Some(false), Some(true)).is_ok());
/// assert!(check_online_offline(Some(true), Some(true)).is_err());
/// ```
pub fn check_online_offline(online: Option<bool>, offline: Option<bool>) -> Result<()> {
    if online == Some(true) && offline == Some(true) {
        return Err(KerykeionError::InvalidConfiguration(
            "--online and --offline are mutually exclusive; pass one (or use --no-online, which means the same as --offline).".to_owned(),
        ));
    }
    Ok(())
}

/// Resolve the effective online flag: explicit flag, else stored recipe,
/// else inferred from missing coordinates.
///
/// `online == Some(true)` wins; `offline == Some(true)` or
/// `online == Some(false)` (the `--no-online` face) means offline; a stored
/// recipe value is kept when neither inline flag decides; otherwise the
/// subject goes online exactly when some of `lat` / `lng` / `tz_str` is
/// missing. Call [`check_online_offline`] first: combined `Some(true)`
/// flags are a caller error, not an online subject.
#[must_use]
pub fn resolve_online(
    online: Option<bool>,
    offline: Option<bool>,
    recipe_online: Option<bool>,
    coords_complete: bool,
) -> bool {
    if online == Some(true) {
        return true;
    }
    if offline == Some(true) || online == Some(false) {
        return false;
    }
    if let Some(stored) = recipe_online {
        return stored;
    }
    !coords_complete
}

/// Reject a `--city` combined with coordinates or with offline mode.
///
/// A city and coordinates are two answers to one question, and a city
/// cannot be geocoded offline. The coordinate-pair arm runs before the
/// offline arm, like the pinned merge. Pass post-merge presence and the
/// resolved online value: the pin reads the merged recipe after the online
/// default is applied, so `online` here must already include the
/// recipe/inferred outcome, not just the inline flags.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text for either conflict.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_validation::check_city_place;
///
/// assert!(check_city_place(false, false, false).is_ok());
/// assert!(check_city_place(true, true, true).is_err());
/// assert!(check_city_place(true, false, false).is_err());
/// ```
pub fn check_city_place(city: bool, has_coords: bool, online: bool) -> Result<()> {
    if city && has_coords {
        return Err(KerykeionError::InvalidConfiguration(
            "pass either --city or --lat/--lng/--tz, not both: mixing them silently picks one place and drops the other.".to_owned(),
        ));
    }
    if city && !online {
        return Err(KerykeionError::InvalidConfiguration(
            "--city cannot be resolved with --offline; drop it (geocoding needs the network) or pass --lat/--lng/--tz for an offline subject.".to_owned(),
        ));
    }
    Ok(())
}

/// Resolve the construction mode in pinned precedence order.
///
/// An explicit non-empty override wins (`now` passes `"current"`); then an
/// inline `--iso-utc` flag, then an inline `--date` / `--time` flag; then
/// the stored recipe mode; otherwise `iso_utc` when the recipe carries an
/// `iso_utc_time`, else `birth`. Mode follows what is actually present, so
/// a profile saved in one mode cannot pin another. An override or recipe
/// mode naming none of the three modes falls through to the birth branch
/// downstream, like the pinned `materialize` dispatch (the pin stores the
/// unknown string verbatim and the dispatch still lands on birth).
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_validation::{SubjectMode, resolve_subject_mode};
///
/// assert_eq!(resolve_subject_mode(None, true, false, false, None, false), SubjectMode::IsoUtc);
/// assert_eq!(resolve_subject_mode(Some("current"), false, false, false, None, false), SubjectMode::Current);
/// ```
#[must_use]
pub fn resolve_subject_mode(
    mode_override: Option<&str>,
    iso_utc_flag: bool,
    date_flag: bool,
    time_flag: bool,
    recipe_mode: Option<&str>,
    recipe_iso_utc: bool,
) -> SubjectMode {
    if let Some(mode) = mode_override.filter(|mode| !mode.is_empty()) {
        return match mode {
            "iso_utc" => SubjectMode::IsoUtc,
            "current" => SubjectMode::Current,
            _ => SubjectMode::Birth,
        };
    }
    if iso_utc_flag {
        return SubjectMode::IsoUtc;
    }
    if date_flag || time_flag {
        return SubjectMode::Birth;
    }
    if let Some(mode) = recipe_mode {
        return match mode {
            "iso_utc" => SubjectMode::IsoUtc,
            "current" => SubjectMode::Current,
            _ => SubjectMode::Birth,
        };
    }
    if recipe_iso_utc {
        SubjectMode::IsoUtc
    } else {
        SubjectMode::Birth
    }
}

/// Enforce the moment a construction mode requires, before the factory runs.
///
/// `iso_utc` mode needs an `--iso-utc` value (or a profile carrying one);
/// `birth` mode needs both `--date` and `--time` — the factory would fill a
/// missing time from the current moment, making a date-only natal
/// nondeterministic, so the resolver fails instead. `current` needs
/// nothing.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text for a missing moment.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_validation::{SubjectMode, check_moment_requirements};
///
/// assert!(check_moment_requirements(SubjectMode::Birth, false, true, true).is_ok());
/// assert!(check_moment_requirements(SubjectMode::IsoUtc, false, false, false).is_err());
/// ```
pub fn check_moment_requirements(
    mode: SubjectMode,
    has_iso_utc: bool,
    has_date: bool,
    has_time: bool,
) -> Result<()> {
    match mode {
        SubjectMode::IsoUtc => {
            if !has_iso_utc {
                return Err(KerykeionError::InvalidConfiguration(
                    MISSING_ISO_UTC.to_owned(),
                ));
            }
        }
        SubjectMode::Current => {}
        SubjectMode::Birth => {
            if !has_date {
                return Err(KerykeionError::InvalidConfiguration(
                    MISSING_BIRTH_DATE.to_owned(),
                ));
            }
            if !has_time {
                return Err(KerykeionError::InvalidConfiguration(
                    MISSING_BIRTH_TIME.to_owned(),
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{HOUSES_BY_NAME, HouseSystem, py_repr};

    #[test]
    fn py_repr_quoting_arms() {
        assert_eq!(py_repr("XYZ"), "'XYZ'");
        assert_eq!(py_repr("o'clock"), "\"o'clock\"");
        assert_eq!(py_repr("say \"hi\""), "'say \"hi\"'");
        assert_eq!(py_repr("a\\b"), "'a\\\\b'");
        assert_eq!(py_repr("\u{ad}"), "'\\xad'");
    }

    #[test]
    fn house_name_table_covers_expected_spellings() {
        assert_eq!(HOUSES_BY_NAME.len(), 17);
        assert!(HOUSES_BY_NAME.contains(&("whole_sign", HouseSystem::WholeSign)));
        assert!(HOUSES_BY_NAME.contains(&("azimuthal", HouseSystem::Horizon)));
    }
}
