//! Ptolemaic essential dignities and classical rulership lookups.
//!
//! Sources at the pinned source: `kerykeion.dignities.data` (reference
//! tables), `kerykeion.dignities.factory` (`calculate_essential_dignity` and
//! its `_get_decan` / `_get_decan_ruler` / `_get_term_ruler` /
//! `_compute_dignity` helpers), `kerykeion.dignities.rulers`
//! (`get_domicile_ruler`, `get_exaltation_ruler`) and
//! `kerykeion.dignities.triplicity_lords` (`get_triplicity_lords`).
//!
//! Essential dignities evaluate how well a planet expresses itself in its
//! current zodiacal position. The Ptolemaic scoring system assigns:
//!
//! ```text
//! +5  Domicile (planet rules the sign)
//! +4  Exaltation
//! +3  Triplicity (in-sect lord only: day lord on a day chart, night lord
//!     on a night chart)
//! +2  Term (Egyptian bound)
//! +1  Face (Chaldean decan)
//!  0  Peregrine (no dignity)
//! -4  Fall
//! -5  Detriment
//! ```
//!
//! The reported `score` is the net sum of every applicable dignity and
//! debility (several can coincide — Mercury in Virgo is domicile,
//! exaltation and term at once), so the achievable range is −9 to +11,
//! not ±5. The reported `dignity` is the single highest-ranked dignity, or
//! `"Detriment"` / `"Fall"` when only debilities apply, or `"Peregrine"`
//! when nothing applies.
//!
//! Only the seven classical planets (`Sun` … `Saturn`) carry dignities; any
//! other point name yields an all-`None` reading, exactly like the source.
//! This is an astrological application rule, not an astronomical claim.
//!
//! Units: `position` is the degree within the sign in [0, 30); sign codes
//! are the three-letter source spellings (`"Ari"` … `"Pis"`); elements are
//! `"Fire"`, `"Earth"`, `"Air"`, `"Water"`.
//!
//! Mapping notes vs the source:
//!
//! * Table lookups take `&str` codes and return `None` (or an empty slice)
//!   for unknown codes. The source raises `KeyError` from
//!   `get_domicile_ruler` / `get_exaltation_ruler` on an unknown sign and
//!   returns `None` from the `_get_*` helpers; typed callers should use
//!   [`calculate_for_point`], where an unknown sign is unrepresentable.
//! * [`get_triplicity_lords`] raises [`crate::KerykeionError::UnknownValue`] for an
//!   unknown element, matching the source `KerykeionException`.

use crate::foundation::enums::{Element, Sign};
use crate::foundation::error::Result;

mod table_views;

pub use table_views::{
    DignityReading, DignitySettings, DignityTables, TriplicityLookupError, TriplicityReading,
};

// ---------------------------------------------------------------------------
// Reference tables
// ---------------------------------------------------------------------------

/// Planets that can hold essential dignities (the classical seven only).
///
/// Source: `DIGNITY_PLANETS` in `kerykeion.dignities.data`.
pub const DIGNITY_PLANETS: [&str; 7] = [
    "Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn",
];

/// Whether `planet_name` is one of the seven classical dignity holders.
pub fn is_dignity_planet(planet_name: &str) -> bool {
    DIGNITY_PLANETS.contains(&planet_name)
}

/// Read a required classical-planet field while retaining its String storage.
/// The existing dignity-holder catalog checks the exact label without case or
/// whitespace normalization; non-string/null admission remains Serde-owned.
/// This validates stored input, without recalculating rulership or changing a
/// caller's already-constructed record.
///
/// # Errors
/// Returns the original string-admission failure or a native field error for a
/// label outside the seven classical planets. Missing fields remain required.
pub(crate) fn deserialize_classical_planet<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    checked_classical_planet(<String as serde::Deserialize>::deserialize(deserializer)?)
}

/// Read a nullable classical-planet field with the same exact catalog check.
/// An explicit null stays None; the model declaration separately owns omitted
/// defaults. Present labels retain their original String and canonical casing.
///
/// # Errors
/// Returns the original optional-string admission failure or the same unknown
/// label error as the required field, without converting arbitrary text.
pub(crate) fn deserialize_optional_classical_planet<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error> {
    <Option<String> as serde::Deserialize>::deserialize(deserializer)?
        .map(checked_classical_planet::<D::Error>)
        .transpose()
}

/// Keep owned text only when the existing classical dignity predicate admits it.
/// Unknown labels return a field-data error; this does not introduce aliases or
/// impose a planet restriction on other declarations whose field is plain str.
fn checked_classical_planet<E: serde::de::Error>(value: String) -> std::result::Result<String, E> {
    if is_dignity_planet(&value) {
        Ok(value)
    } else {
        Err(E::custom(format!(
            "invalid ClassicalPlanet literal {value:?}"
        )))
    }
}

/// Domicile (rulership) holders by sign: the planet ruling the sign.
///
/// Traditional rulerships only — modern co-rulers (Pluto for Scorpio,
/// Uranus for Aquarius, Neptune for Pisces) are not part of the classical
/// scheme and never appear here. Score: +5.
///
/// Source: `DOMICILE_RULERS` in `kerykeion.dignities.data`. Every sign maps
/// to a single traditional ruler, so this returns the singleton slice;
/// use [`get_domicile_ruler`] for the planet directly. Unknown codes yield
/// an empty slice (the source `.get(sign, [])` fallback).
pub fn domicile_rulers(sign_code: &str) -> &'static [&'static str] {
    match sign_code {
        "Ari" => &["Mars"],
        "Tau" => &["Venus"],
        "Gem" => &["Mercury"],
        "Can" => &["Moon"],
        "Leo" => &["Sun"],
        "Vir" => &["Mercury"],
        "Lib" => &["Venus"],
        "Sco" => &["Mars"],
        "Sag" => &["Jupiter"],
        "Cap" => &["Saturn"],
        "Aqu" => &["Saturn"],
        "Pis" => &["Jupiter"],
        _ => &[],
    }
}

/// Detriment holders by sign: planets in the sign opposite their domicile.
///
/// Score: −5. Source: `DETRIMENT_RULERS` in `kerykeion.dignities.data`;
/// unknown codes yield an empty slice (the source `.get(sign, [])`
/// fallback).
pub fn detriment_rulers(sign_code: &str) -> &'static [&'static str] {
    match sign_code {
        "Ari" => &["Venus"],
        "Tau" => &["Mars"],
        "Gem" => &["Jupiter"],
        "Can" => &["Saturn"],
        "Leo" => &["Saturn"],
        "Vir" => &["Jupiter"],
        "Lib" => &["Mars"],
        "Sco" => &["Venus"],
        "Sag" => &["Mercury"],
        "Cap" => &["Moon"],
        "Aqu" => &["Sun"],
        "Pis" => &["Mercury"],
        _ => &[],
    }
}

/// Exalted planet and exact traditional degree by sign.
///
/// Score: +4. `None` planet marks signs with no classical exaltation.
/// Source: `EXALTATION_TABLE` in `kerykeion.dignities.data`; unknown codes
/// yield `(None, None)` (the source `.get(sign, (None, None))` fallback).
pub fn exaltation(sign_code: &str) -> (Option<&'static str>, Option<u8>) {
    match sign_code {
        "Ari" => (Some("Sun"), Some(19)),
        "Tau" => (Some("Moon"), Some(3)),
        "Gem" => (None, None),
        "Can" => (Some("Jupiter"), Some(15)),
        "Leo" => (None, None),
        "Vir" => (Some("Mercury"), Some(15)),
        "Lib" => (Some("Saturn"), Some(21)),
        "Sco" => (None, None),
        "Sag" => (None, None),
        "Cap" => (Some("Mars"), Some(28)),
        "Aqu" => (None, None),
        "Pis" => (Some("Venus"), Some(27)),
        _ => (None, None),
    }
}

/// Planet in fall in the sign (the opposite of exaltation), if any.
///
/// Score: −4. Source: `FALL_TABLE` in `kerykeion.dignities.data`; unknown
/// codes yield `None` (the source `.get(sign)` fallback).
pub fn fall_planet(sign_code: &str) -> Option<&'static str> {
    match sign_code {
        "Ari" => Some("Saturn"),
        "Tau" => None,
        "Gem" => None,
        "Can" => Some("Mars"),
        "Leo" => None,
        "Vir" => Some("Venus"),
        "Lib" => Some("Sun"),
        "Sco" => Some("Moon"),
        "Sag" => None,
        "Cap" => Some("Jupiter"),
        "Aqu" => None,
        "Pis" => Some("Mercury"),
        _ => None,
    }
}

/// Dorothean triplicity rulers of an element: in-sect day and night lords
/// plus the participating lord.
///
/// Only the in-sect lord (day lord on a day chart, night lord on a night
/// chart) scores +3 in the essential-dignity computation; the
/// participating lord never contributes to that score and is retained for
/// the classical triplicity-lords technique ([`get_triplicity_lords`]).
/// Source: `TRIPLICITY_RULERS` in `kerykeion.dignities.data`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriplicityRulers {
    /// Diurnal (day-chart) lord.
    pub day: &'static str,
    /// Nocturnal (night-chart) lord.
    pub night: &'static str,
    /// Participating lord, active in both sects.
    pub participating: &'static str,
}

/// Dorothean triplicity rulers for `element` (`"Fire"`, `"Earth"`,
/// `"Air"`, `"Water"`), or `None` for an unknown element.
///
/// Source: `TRIPLICITY_RULERS` in `kerykeion.dignities.data` (the source
/// `.get(element, {})` fallback).
pub fn triplicity_rulers(element: &str) -> Option<TriplicityRulers> {
    match element {
        "Fire" => Some(TriplicityRulers {
            day: "Sun",
            night: "Jupiter",
            participating: "Saturn",
        }),
        "Earth" => Some(TriplicityRulers {
            day: "Venus",
            night: "Moon",
            participating: "Mars",
        }),
        "Air" => Some(TriplicityRulers {
            day: "Saturn",
            night: "Mercury",
            participating: "Jupiter",
        }),
        "Water" => Some(TriplicityRulers {
            day: "Venus",
            night: "Mars",
            participating: "Moon",
        }),
        _ => None,
    }
}

/// One Egyptian term (bound): ruling planet and half-open degree range.
///
/// Source: `EGYPTIAN_TERMS` in `kerykeion.dignities.data`. These are the
/// Egyptian bounds transmitted by Dorotheus/Valens (the table Lilly
/// prints), NOT Ptolemy's Tetrabiblos variant, which differs in several
/// segments. Score: +2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EgyptianTerm {
    /// Ruling planet of the bound.
    pub ruler: &'static str,
    /// Inclusive start degree within the sign.
    pub start: u8,
    /// Exclusive end degree within the sign.
    pub end: u8,
}

/// Egyptian term segments of a sign, in ascending degree order.
///
/// Unknown codes yield an empty slice (the source `.get(sign)` → `None`
/// → `None` path). Every sign divides [0, 30) into five contiguous
/// segments.
pub fn egyptian_terms(sign_code: &str) -> &'static [EgyptianTerm] {
    match sign_code {
        "Ari" => &[
            EgyptianTerm {
                ruler: "Jupiter",
                start: 0,
                end: 6,
            },
            EgyptianTerm {
                ruler: "Venus",
                start: 6,
                end: 12,
            },
            EgyptianTerm {
                ruler: "Mercury",
                start: 12,
                end: 20,
            },
            EgyptianTerm {
                ruler: "Mars",
                start: 20,
                end: 25,
            },
            EgyptianTerm {
                ruler: "Saturn",
                start: 25,
                end: 30,
            },
        ],
        "Tau" => &[
            EgyptianTerm {
                ruler: "Venus",
                start: 0,
                end: 8,
            },
            EgyptianTerm {
                ruler: "Mercury",
                start: 8,
                end: 14,
            },
            EgyptianTerm {
                ruler: "Jupiter",
                start: 14,
                end: 22,
            },
            EgyptianTerm {
                ruler: "Saturn",
                start: 22,
                end: 27,
            },
            EgyptianTerm {
                ruler: "Mars",
                start: 27,
                end: 30,
            },
        ],
        "Gem" => &[
            EgyptianTerm {
                ruler: "Mercury",
                start: 0,
                end: 6,
            },
            EgyptianTerm {
                ruler: "Jupiter",
                start: 6,
                end: 12,
            },
            EgyptianTerm {
                ruler: "Venus",
                start: 12,
                end: 17,
            },
            EgyptianTerm {
                ruler: "Mars",
                start: 17,
                end: 24,
            },
            EgyptianTerm {
                ruler: "Saturn",
                start: 24,
                end: 30,
            },
        ],
        "Can" => &[
            EgyptianTerm {
                ruler: "Mars",
                start: 0,
                end: 7,
            },
            EgyptianTerm {
                ruler: "Venus",
                start: 7,
                end: 13,
            },
            EgyptianTerm {
                ruler: "Mercury",
                start: 13,
                end: 19,
            },
            EgyptianTerm {
                ruler: "Jupiter",
                start: 19,
                end: 26,
            },
            EgyptianTerm {
                ruler: "Saturn",
                start: 26,
                end: 30,
            },
        ],
        "Leo" => &[
            EgyptianTerm {
                ruler: "Jupiter",
                start: 0,
                end: 6,
            },
            EgyptianTerm {
                ruler: "Venus",
                start: 6,
                end: 11,
            },
            EgyptianTerm {
                ruler: "Saturn",
                start: 11,
                end: 18,
            },
            EgyptianTerm {
                ruler: "Mercury",
                start: 18,
                end: 24,
            },
            EgyptianTerm {
                ruler: "Mars",
                start: 24,
                end: 30,
            },
        ],
        "Vir" => &[
            EgyptianTerm {
                ruler: "Mercury",
                start: 0,
                end: 7,
            },
            EgyptianTerm {
                ruler: "Venus",
                start: 7,
                end: 17,
            },
            EgyptianTerm {
                ruler: "Jupiter",
                start: 17,
                end: 21,
            },
            EgyptianTerm {
                ruler: "Mars",
                start: 21,
                end: 28,
            },
            EgyptianTerm {
                ruler: "Saturn",
                start: 28,
                end: 30,
            },
        ],
        "Lib" => &[
            EgyptianTerm {
                ruler: "Saturn",
                start: 0,
                end: 6,
            },
            EgyptianTerm {
                ruler: "Mercury",
                start: 6,
                end: 14,
            },
            EgyptianTerm {
                ruler: "Jupiter",
                start: 14,
                end: 21,
            },
            EgyptianTerm {
                ruler: "Venus",
                start: 21,
                end: 28,
            },
            EgyptianTerm {
                ruler: "Mars",
                start: 28,
                end: 30,
            },
        ],
        "Sco" => &[
            EgyptianTerm {
                ruler: "Mars",
                start: 0,
                end: 7,
            },
            EgyptianTerm {
                ruler: "Venus",
                start: 7,
                end: 11,
            },
            EgyptianTerm {
                ruler: "Mercury",
                start: 11,
                end: 19,
            },
            EgyptianTerm {
                ruler: "Jupiter",
                start: 19,
                end: 24,
            },
            EgyptianTerm {
                ruler: "Saturn",
                start: 24,
                end: 30,
            },
        ],
        "Sag" => &[
            EgyptianTerm {
                ruler: "Jupiter",
                start: 0,
                end: 12,
            },
            EgyptianTerm {
                ruler: "Venus",
                start: 12,
                end: 17,
            },
            EgyptianTerm {
                ruler: "Mercury",
                start: 17,
                end: 21,
            },
            EgyptianTerm {
                ruler: "Saturn",
                start: 21,
                end: 26,
            },
            EgyptianTerm {
                ruler: "Mars",
                start: 26,
                end: 30,
            },
        ],
        "Cap" => &[
            EgyptianTerm {
                ruler: "Mercury",
                start: 0,
                end: 7,
            },
            EgyptianTerm {
                ruler: "Jupiter",
                start: 7,
                end: 14,
            },
            EgyptianTerm {
                ruler: "Venus",
                start: 14,
                end: 22,
            },
            EgyptianTerm {
                ruler: "Saturn",
                start: 22,
                end: 26,
            },
            EgyptianTerm {
                ruler: "Mars",
                start: 26,
                end: 30,
            },
        ],
        "Aqu" => &[
            EgyptianTerm {
                ruler: "Mercury",
                start: 0,
                end: 7,
            },
            EgyptianTerm {
                ruler: "Venus",
                start: 7,
                end: 13,
            },
            EgyptianTerm {
                ruler: "Jupiter",
                start: 13,
                end: 20,
            },
            EgyptianTerm {
                ruler: "Mars",
                start: 20,
                end: 25,
            },
            EgyptianTerm {
                ruler: "Saturn",
                start: 25,
                end: 30,
            },
        ],
        "Pis" => &[
            EgyptianTerm {
                ruler: "Venus",
                start: 0,
                end: 12,
            },
            EgyptianTerm {
                ruler: "Jupiter",
                start: 12,
                end: 16,
            },
            EgyptianTerm {
                ruler: "Mercury",
                start: 16,
                end: 19,
            },
            EgyptianTerm {
                ruler: "Mars",
                start: 19,
                end: 28,
            },
            EgyptianTerm {
                ruler: "Saturn",
                start: 28,
                end: 30,
            },
        ],
        _ => &[],
    }
}

/// Chaldean planetary order cycling through the 36 decans.
///
/// Each sign holds three decans of 10°; the rulers step through this order
/// starting at Mars for the first decan of Aries. The list is the classical
/// Chaldean cycle (which the source comment names Saturn-first) rotated so
/// index 0 opens Aries, exactly like the source generation loop
/// (`sign_index * 3 mod 7`). Score: +1.
/// Source: `_CHALDEAN_ORDER` in `kerykeion.dignities.data`.
pub const CHALDEAN_ORDER: [&str; 7] = [
    "Mars", "Sun", "Venus", "Mercury", "Moon", "Saturn", "Jupiter",
];

/// Zero-based zodiacal index of a sign code (`"Ari"` → 0 … `"Pis"` → 11),
/// or `None` for an unknown code.
pub fn sign_index(sign_code: &str) -> Option<usize> {
    match sign_code {
        "Ari" => Some(0),
        "Tau" => Some(1),
        "Gem" => Some(2),
        "Can" => Some(3),
        "Leo" => Some(4),
        "Vir" => Some(5),
        "Lib" => Some(6),
        "Sco" => Some(7),
        "Sag" => Some(8),
        "Cap" => Some(9),
        "Aqu" => Some(10),
        "Pis" => Some(11),
        _ => None,
    }
}

/// Chaldean decan rulers of a sign (first, second, third decan), or `None`
/// for an unknown sign.
///
/// Derived exactly like the source loop: sign index `i` (Aries = 0) times
/// three, stepping through [`CHALDEAN_ORDER`] modulo 7. Source:
/// `CHALDEAN_DECANS` in `kerykeion.dignities.data`.
pub fn chaldean_decans(sign_code: &str) -> Option<[&'static str; 3]> {
    sign_index(sign_code).map(table_views::chaldean)
}

// ---------------------------------------------------------------------------
// Helpers (source `_get_*`)
// ---------------------------------------------------------------------------

/// Decan number (1–3) of a position within its sign (0–30°).
///
/// 0–10° → 1, 10–20° → 2, 20° and above → 3. Source: `_get_decan` in
/// `kerykeion.dignities.factory`.
pub fn decan_number(position: f64) -> u8 {
    table_views::decan(position)
}

/// Chaldean decan ruler of `sign_code`'s `decan_number` (1–3).
///
/// Returns `None` for an unknown sign or an out-of-range decan. Source:
/// `_get_decan_ruler` in `kerykeion.dignities.factory`.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::analysis::dignities::decan_ruler;
///
/// assert_eq!(decan_ruler("Ari", 1), Some("Mars"));
/// assert_eq!(decan_ruler("Unknown", 1), None);
/// ```
pub fn decan_ruler(sign_code: &str, decan_number: u8) -> Option<&'static str> {
    table_views::decan_ruler(sign_code, decan_number)
}

/// Look up the Egyptian term ruler within a sign, in decimal degrees.
///
/// Uses the shared floor/table policy. Unknown signs return None before floor;
/// finite degrees outside the term segments also return None.
///
/// # Errors
///
/// A nonfinite position on a known sign returns InvalidConfiguration with the
/// floor diagnostic instead of a saturated integer projection.
///
/// ```rust
/// use kerykeion_core::analysis::dignities::term_ruler;
/// assert_eq!(term_ruler("Ari", 3.0).unwrap(), Some("Jupiter"));
/// assert_eq!(term_ruler("Ari", 30.0).unwrap(), None);
/// ```
pub fn term_ruler(sign_code: &str, position: f64) -> Result<Option<&'static str>> {
    table_views::term(sign_code, position)
}

// ---------------------------------------------------------------------------
// Essential dignity result
// ---------------------------------------------------------------------------

/// Essential dignity reading of one planet at one position.
///
/// Mirrors the `calculate_essential_dignity` return dict. Every field is
/// `None` for a non-classical planet (modern/outer bodies, asteroids,
/// angles, houses, Lots, stars): rulership is undefined for them.
///
/// Field-name mapping to the source dict: `dignity` carries the source
/// `essential_dignity` value and `score` carries `dignity_score`; the other
/// three fields keep their source names. The subject point model
/// ([`ChartPoint`](crate::foundation::models::ChartPoint)) keeps the source spellings
/// (`essential_dignity`, `dignity_score`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EssentialDignity {
    /// Decan number (1–3) within the sign.
    pub decan_number: Option<u8>,
    /// Ruling planet of the Chaldean decan.
    pub decan_ruler: Option<&'static str>,
    /// Ruling planet of the Egyptian term (bound).
    pub term_ruler: Option<&'static str>,
    /// Highest active dignity (`"Domicile"`, `"Exaltation"`,
    /// `"Triplicity"`, `"Term"`, `"Face"`, `"Peregrine"`, `"Detriment"`,
    /// `"Fall"`).
    pub dignity: Option<&'static str>,
    /// Net Ptolemaic score, the sum of every applicable dignity and
    /// debility (achievable range −9 to +11).
    pub score: Option<i8>,
}

/// Essential dignity data of a planet at a zodiacal position.
///
/// Args mirror the source: `planet_name` (e.g. `"Mars"`), `sign_code`
/// (e.g. `"Ari"`), `element_name` (e.g. `"Fire"`), `position` (degree
/// within the sign, 0–30), `is_diurnal` (day-chart sect). Non-classical
/// planet names yield an all-`None` reading. Source:
/// `calculate_essential_dignity` in `kerykeion.dignities.factory`.
///
/// Non-classical names return all None before positional work. Known signs
/// with nonfinite classical positions return InvalidConfiguration at floor;
/// unknown signs have no terms and skip floor. Finite inputs have no new range
/// restriction. The shared factory reads tables and performs no astronomy.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::analysis::dignities::calculate_essential_dignity;
///
/// let mars = calculate_essential_dignity("Mars", "Ari", "Fire", 15.0, true).unwrap();
/// assert_eq!(mars.dignity, Some("Domicile"));
/// assert!(mars.score.unwrap() >= 5);
///
/// let uranus = calculate_essential_dignity("Uranus", "Aqu", "Air", 10.0, true).unwrap();
/// assert_eq!(uranus.dignity, None);
/// ```
pub fn calculate_essential_dignity(
    planet_name: &str,
    sign_code: &str,
    element_name: &str,
    position: f64,
    is_diurnal: bool,
) -> Result<EssentialDignity> {
    table_views::calculate(planet_name, sign_code, element_name, position, is_diurnal)
}

/// Source spelling of an element for dignity table lookups.
pub(crate) fn element_name(element: Element) -> &'static str {
    match element {
        Element::Fire => "Fire",
        Element::Earth => "Earth",
        Element::Air => "Air",
        Element::Water => "Water",
    }
}

/// Essential dignity of the planet behind a chart point.
///
/// Typed wrapper over [`calculate_essential_dignity`] for the subject
/// factory: the point's own `name` (e.g. `"Sun"`), `sign`, `element` and
/// `position` feed the classical tables, so non-classical points
/// (angles, houses, Lots, stars, modern bodies) naturally read all-`None`.
/// Typed sign/element spellings feed the shared dignity factory. Known-sign
/// nonfinite floor failures propagate without a fallback; no model validation,
/// positional conversion or astronomical calculation occurs here.
pub fn calculate_for_point(
    planet_name: &str,
    sign: Sign,
    element: Element,
    position: f64,
    is_diurnal: bool,
) -> Result<EssentialDignity> {
    calculate_essential_dignity(
        planet_name,
        sign.code(),
        element_name(element),
        position,
        is_diurnal,
    )
}

// ---------------------------------------------------------------------------
// Rulership lookups (source `rulers.py`)
// ---------------------------------------------------------------------------

/// Traditional (domicile) ruler of the sign.
///
/// The dignity table lists the traditional ruler first; modern co-rulers
/// are not part of the classical scheme and are never returned. Returns
/// `None` for an unknown code (the source raises `KeyError` there; typed
/// callers pass [`Sign`] and cannot reach it). Source: `get_domicile_ruler`
/// in `kerykeion.dignities.rulers`.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::analysis::dignities::get_domicile_ruler;
///
/// assert_eq!(get_domicile_ruler("Sco"), Some("Mars"));
/// ```
pub fn get_domicile_ruler(sign_code: &str) -> Option<&'static str> {
    table_views::ruler(sign_code, false)
}

/// Planet exalted in the sign, or `None` for signs with no classical
/// exaltation (Gemini, Leo, Scorpio, Sagittarius, Aquarius) and for unknown
/// codes. Source: `get_exaltation_ruler` in `kerykeion.dignities.rulers`.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::analysis::dignities::get_exaltation_ruler;
///
/// assert_eq!(get_exaltation_ruler("Lib"), Some("Saturn"));
/// assert_eq!(get_exaltation_ruler("Leo"), None);
/// ```
pub fn get_exaltation_ruler(sign_code: &str) -> Option<&'static str> {
    table_views::ruler(sign_code, true)
}

// ---------------------------------------------------------------------------
// Triplicity lords (source `triplicity_lords.py`)
// ---------------------------------------------------------------------------

/// Chart sect ordering a triplicity reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sect {
    /// Day chart (`is_diurnal`).
    Day,
    /// Night chart.
    Night,
}

impl Sect {
    /// Source spelling (`"day"` / `"night"`).
    pub fn as_str(self) -> &'static str {
        match self {
            Sect::Day => "day",
            Sect::Night => "night",
        }
    }
}

/// The three Dorothean triplicity lords of an element, ordered by sect.
///
/// This is the rulership set of the traditional triplicity-lords technique
/// (dividing a topic into thirds of time), distinct from the Ptolemaic
/// essential-dignity score, which credits only the in-sect (`primary`)
/// lord with +3. Source: `TriplicityLordsModel` in
/// `kerykeion.schemas.models`, built by `get_triplicity_lords`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriplicityLords {
    /// Triplicity element name (`"Fire"`, `"Earth"`, `"Air"`, `"Water"`).
    pub element: &'static str,
    /// Sect used to order the lords.
    pub sect: Sect,
    /// In-sect lord (first lord).
    pub primary: &'static str,
    /// Out-of-sect lord (second lord).
    pub secondary: &'static str,
    /// Participating lord (third lord, active in both sects).
    pub participating: &'static str,
}

/// The three Dorothean triplicity lords of `element`, ordered by sect.
///
/// `is_diurnal` selects the in-sect (`primary`) lord — the day lord on a
/// day chart, the night lord on a night chart — and the out-of-sect lord
/// becomes `secondary`; the participating lord is the same for both sects.
/// Source: `get_triplicity_lords` in
/// `kerykeion.dignities.triplicity_lords`.
///
/// # Errors
///
/// Unknown elements fail with [`crate::KerykeionError::UnknownValue`] (the source
/// raises `KerykeionException`; the message wording is the crate's stable
/// taxonomy form).
///
/// # Example
///
/// ```rust
/// use kerykeion_core::analysis::dignities::{Sect, get_triplicity_lords};
///
/// let lords = get_triplicity_lords("Fire", true).unwrap();
/// assert_eq!((lords.primary, lords.secondary, lords.participating), ("Sun", "Jupiter", "Saturn"));
/// assert_eq!(lords.sect, Sect::Day);
/// ```
pub fn get_triplicity_lords(element: &str, is_diurnal: bool) -> Result<TriplicityLords> {
    table_views::triplicity(element, is_diurnal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_cover_all_signs_and_elements() {
        for code in [
            "Ari", "Tau", "Gem", "Can", "Leo", "Vir", "Lib", "Sco", "Sag", "Cap", "Aqu", "Pis",
        ] {
            assert!(!domicile_rulers(code).is_empty(), "{code}");
            assert!(!detriment_rulers(code).is_empty(), "{code}");
            let terms = egyptian_terms(code);
            assert_eq!(terms.len(), 5, "{code}");
            assert_eq!((terms[0].start, terms[4].end), (0, 30), "{code}");
            assert_eq!(chaldean_decans(code).map(|d| d.len()), Some(3), "{code}");
        }
        for element in ["Fire", "Earth", "Air", "Water"] {
            let trip = triplicity_rulers(element).expect(element);
            assert_ne!(trip.day, trip.night);
            get_triplicity_lords(element, true).unwrap();
            get_triplicity_lords(element, false).unwrap();
        }
    }

    #[test]
    fn chaldean_sequence_matches_source_loop() {
        // The source builds the table by stepping `i * 3` through the
        // 7-planet order; spot-check the generated first decans.
        assert_eq!(chaldean_decans("Ari"), Some(["Mars", "Sun", "Venus"]));
        assert_eq!(chaldean_decans("Tau"), Some(["Mercury", "Moon", "Saturn"]));
        assert_eq!(chaldean_decans("Pis"), Some(["Saturn", "Jupiter", "Mars"]));
    }

    #[test]
    fn mars_in_aries_is_domicile() {
        let reading = calculate_essential_dignity("Mars", "Ari", "Fire", 15.0, true).unwrap();
        assert_eq!(reading.dignity, Some("Domicile"));
        assert!(reading.score.unwrap() >= 5);
    }

    #[test]
    fn mercury_in_virgo_stacks_domicile_exaltation() {
        let reading = calculate_essential_dignity("Mercury", "Vir", "Earth", 15.0, true).unwrap();
        assert_eq!(reading.dignity, Some("Domicile"));
        assert!(reading.score.unwrap() >= 9);
    }

    #[test]
    fn sect_selects_triplicity_lord() {
        let day = calculate_essential_dignity("Sun", "Sag", "Fire", 15.0, true).unwrap();
        assert!(day.score.unwrap() >= 3);
        let night = calculate_essential_dignity("Jupiter", "Leo", "Fire", 15.0, false).unwrap();
        assert!(night.score.unwrap() >= 3);
        // Out-of-sect lord scores no triplicity: Jupiter in a Fire sign on
        // a day chart holds no dignity from it (Jupiter in Leo at 15° is
        // not term/face either — Leo 10–20° is Saturn term, second decan
        // Jupiter... check the label stays honest instead).
        let out_of_sect =
            calculate_essential_dignity("Jupiter", "Leo", "Fire", 15.0, true).unwrap();
        assert_ne!(out_of_sect.dignity, Some("Triplicity"));
    }

    #[test]
    fn debility_labels_without_dignity() {
        let detriment = calculate_essential_dignity("Venus", "Ari", "Fire", 15.0, true).unwrap();
        assert!(detriment.score.unwrap() < 0);
        assert!(matches!(
            detriment.dignity,
            Some("Detriment" | "Face" | "Term" | "Peregrine")
        ));
        // Moon in Scorpio: fall (−4) with no detriment; Scorpio 10–20° is
        // Mercury term and the second decan is Venus-ruled, so no dignity
        // coincides and the label is "Fall".
        let fall = calculate_essential_dignity("Moon", "Sco", "Water", 15.0, true).unwrap();
        assert_eq!(fall.dignity, Some("Fall"));
        assert!(fall.score.unwrap() < 0);
    }

    #[test]
    fn non_classical_planets_read_none() {
        for name in [
            "Uranus",
            "Neptune",
            "Pluto",
            "Chiron",
            "Ascendant",
            "Pars_Fortunae",
        ] {
            let reading = calculate_essential_dignity(name, "Aqu", "Air", 10.0, true).unwrap();
            assert_eq!(
                reading,
                EssentialDignity {
                    decan_number: None,
                    decan_ruler: None,
                    term_ruler: None,
                    dignity: None,
                    score: None,
                },
                "{name}"
            );
        }
    }

    #[test]
    fn checked_nonfinite_floor_errors_and_original_short_circuits() {
        for (position, message) in [
            (f64::NAN, "cannot convert float NaN to integer"),
            (f64::INFINITY, "cannot convert float infinity to integer"),
            (
                f64::NEG_INFINITY,
                "cannot convert float infinity to integer",
            ),
        ] {
            assert_eq!(
                term_ruler("Ari", position).unwrap_err().to_string(),
                message
            );
            assert_eq!(
                calculate_essential_dignity("Mars", "Ari", "Fire", position, true)
                    .unwrap_err()
                    .to_string(),
                message
            );
            assert_eq!(
                calculate_for_point("Mars", Sign::Ari, Element::Fire, position, true)
                    .unwrap_err()
                    .to_string(),
                message
            );
            assert_eq!(term_ruler("Unknown", position).unwrap(), None);
            assert_eq!(
                calculate_essential_dignity("Uranus", "Ari", "Fire", position, true)
                    .unwrap()
                    .decan_number,
                None
            );
            assert_eq!(
                calculate_essential_dignity("Mars", "Unknown", "Fire", position, true)
                    .unwrap()
                    .term_ruler,
                None
            );
        }
    }

    #[test]
    fn finite_dignity_domain_keeps_all_stages_and_nonclassical_short_circuit() {
        for planet in DIGNITY_PLANETS.into_iter().chain(["Uranus"]) {
            for sign in ["Ari", "Vir", "Lib", "Unknown"] {
                for position in [-1e300, -0.0, 0.0, 9.999, 10.0, 20.0, 28.0, 30.0, 1e300] {
                    for diurnal in [false, true] {
                        let result =
                            calculate_essential_dignity(planet, sign, "Fire", position, diurnal)
                                .unwrap();
                        assert_eq!(
                            result.decan_number,
                            (planet != "Uranus").then(|| decan_number(position))
                        );
                        if planet == "Uranus" {
                            assert_eq!(result.score, None);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn helper_edges_match_source() {
        assert_eq!(decan_ruler("Unknown", 1), None);
        assert_eq!(decan_ruler("Ari", 0), None);
        assert_eq!(decan_ruler("Ari", 4), None);
        assert_eq!(term_ruler("Unknown", 15.0).unwrap(), None);
        assert_eq!(term_ruler("Ari", 30.0).unwrap(), None);
        assert_eq!(term_ruler("Ari", 3.0).unwrap(), Some("Jupiter"));
        assert_eq!(decan_number(5.0), 1);
        assert_eq!(decan_number(15.0), 2);
        assert_eq!(decan_number(25.0), 3);
    }

    #[test]
    fn rulers_and_sect_ordering() {
        assert_eq!(get_domicile_ruler("Sco"), Some("Mars"));
        assert_eq!(get_domicile_ruler("Unknown"), None);
        assert_eq!(get_exaltation_ruler("Lib"), Some("Saturn"));
        assert_eq!(get_exaltation_ruler("Leo"), None);
        let day = get_triplicity_lords("Fire", true).unwrap();
        assert_eq!(day.sect, Sect::Day);
        assert_eq!((day.primary, day.secondary), ("Sun", "Jupiter"));
        let night = get_triplicity_lords("Fire", false).unwrap();
        assert_eq!((night.primary, night.secondary), ("Jupiter", "Sun"));
        assert!(get_triplicity_lords("Aether", true).is_err());
    }

    #[test]
    fn public_term_lookup_rejects_the_historical_nonfinite_projection() {
        for position in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(term_ruler("Ari", position).is_err());
            assert_eq!(term_ruler("Unknown", position).unwrap(), None);
        }
    }
}
