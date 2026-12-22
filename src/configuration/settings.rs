//! Central default constants and calculation tables.
//!
//! Sources at the pinned source: `kerykeion.settings.config_constants`
//! (zodiac/perspective/chart-type/location/math/aspect/point constants),
//! `kerykeion.settings.chart_defaults` (point/aspect settings — ported with
//! the rendering family), `kerykeion.motion.state` (mean motions) and the
//! point-pair tables of `kerykeion.astrological_subject.factory`.

use std::collections::HashMap;

use crate::foundation::enums::ZodiacType;
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::{HouseSystem, Perspective, SiderealMode};

// ---------------------------------------------------------------------------
// Mathematical constants
// ---------------------------------------------------------------------------

/// Degrees in a complete circle.
pub const DEGREES_FULL_CIRCLE: f64 = 360.0;
/// Degrees in a semicircle (opposition).
pub const DEGREES_HALF_CIRCLE: f64 = 180.0;
/// Degrees per zodiac sign.
pub const DEGREES_PER_SIGN: f64 = 30.0;
/// Lunation bins in a complete cycle.
pub const LUNAR_PHASES_COUNT: u8 = 28;

// ---------------------------------------------------------------------------
// Zodiac / houses / perspective defaults
// ---------------------------------------------------------------------------

/// Default zodiac: tropical (western).
pub const DEFAULT_ZODIAC_TYPE: ZodiacType = ZodiacType::Tropical;

/// Default house system: Placidus (`"P"`).
pub const DEFAULT_HOUSE_SYSTEM: HouseSystem = HouseSystem::Placidus;

/// Default perspective: apparent geocentric.
pub const DEFAULT_PERSPECTIVE: Perspective = Perspective::ApparentGeocentric;

/// Default ayanamsa for sidereal charts.
pub const DEFAULT_SIDEREAL_MODE: SiderealMode = SiderealMode::FaganBradley;

/// Default ayanamsa used to place nakshatras on non-sidereal charts.
///
/// Deliberately different from [`DEFAULT_SIDEREAL_MODE`]: the nakshatras
/// divide the sidereal zodiac of the Jyotish tradition (Lahiri), not the
/// western sidereal frame (Fagan-Bradley).
pub const DEFAULT_NAKSHATRA_AYANAMSA: SiderealMode = SiderealMode::Lahiri;

// ---------------------------------------------------------------------------
// Default locations
// ---------------------------------------------------------------------------

/// Default city when none is given.
pub const DEFAULT_CITY: &str = "Greenwich";
/// Default nation (ISO 3166-1 alpha-2).
pub const DEFAULT_NATION: &str = "GB";
/// Default IANA timezone.
pub const DEFAULT_TIMEZONE: &str = "Etc/GMT";
/// Default latitude (Greenwich Observatory), degrees north.
pub const DEFAULT_LATITUDE: f64 = 51.5074;
/// Default longitude (prime meridian), degrees east.
pub const DEFAULT_LONGITUDE: f64 = 0.0;

// ---------------------------------------------------------------------------
// Active-point presets
// ---------------------------------------------------------------------------

/// Default active points (v6): 14 entries.
///
/// The Sun and Moon, Mercury through Pluto, the true north node, Chiron,
/// Ascendant and Medium Coeli. `Descendant`, `Imum_Coeli`,
/// `True_South_Lunar_Node` and `Mean_Lilith` are no longer active unless
/// requested (they are still derived when their counterpart is active).
pub const DEFAULT_ACTIVE_POINTS: [AstrologicalPoint; 14] = [
    AstrologicalPoint::Sun,
    AstrologicalPoint::Moon,
    AstrologicalPoint::Mercury,
    AstrologicalPoint::Venus,
    AstrologicalPoint::Mars,
    AstrologicalPoint::Jupiter,
    AstrologicalPoint::Saturn,
    AstrologicalPoint::Uranus,
    AstrologicalPoint::Neptune,
    AstrologicalPoint::Pluto,
    AstrologicalPoint::TrueNorthLunarNode,
    AstrologicalPoint::Chiron,
    AstrologicalPoint::Ascendant,
    AstrologicalPoint::MediumCoeli,
];

/// The 18 points `DEFAULT_ACTIVE_POINTS` held in v5, kept for continuity.
///
/// Pass this list to reproduce v5 output; it is a frozen historical record,
/// not a maintained preset.
pub const V5_DEFAULT_ACTIVE_POINTS: [AstrologicalPoint; 18] = [
    AstrologicalPoint::Sun,
    AstrologicalPoint::Moon,
    AstrologicalPoint::Mercury,
    AstrologicalPoint::Venus,
    AstrologicalPoint::Mars,
    AstrologicalPoint::Jupiter,
    AstrologicalPoint::Saturn,
    AstrologicalPoint::Uranus,
    AstrologicalPoint::Neptune,
    AstrologicalPoint::Pluto,
    AstrologicalPoint::TrueNorthLunarNode,
    AstrologicalPoint::TrueSouthLunarNode,
    AstrologicalPoint::Chiron,
    AstrologicalPoint::MeanLilith,
    AstrologicalPoint::Ascendant,
    AstrologicalPoint::MediumCoeli,
    AstrologicalPoint::Descendant,
    AstrologicalPoint::ImumCoeli,
];

/// Traditional astrology: the seven classical planets plus lunar nodes.
pub const TRADITIONAL_ACTIVE_POINTS: [AstrologicalPoint; 9] = [
    AstrologicalPoint::Sun,
    AstrologicalPoint::Moon,
    AstrologicalPoint::Mercury,
    AstrologicalPoint::Venus,
    AstrologicalPoint::Mars,
    AstrologicalPoint::Jupiter,
    AstrologicalPoint::Saturn,
    AstrologicalPoint::TrueNorthLunarNode,
    AstrologicalPoint::TrueSouthLunarNode,
];

/// Uranian / Hamburg School hypotheticals, used alongside the defaults.
pub const URANIAN_ACTIVE_POINTS: [AstrologicalPoint; 8] = [
    AstrologicalPoint::Cupido,
    AstrologicalPoint::Hades,
    AstrologicalPoint::Zeus,
    AstrologicalPoint::Kronos,
    AstrologicalPoint::Apollon,
    AstrologicalPoint::Admetos,
    AstrologicalPoint::Vulkanus,
    AstrologicalPoint::Poseidon,
];

/// Every point the charts/aspects calculations can activate (53 entries).
///
/// Planets, lunar nodes, special points, asteroids, trans-Neptunian objects,
/// angular points, Uranian hypotheticals, Lilith/Priapus variants, lunar
/// apse points and Arabic Parts, in source order. Fixed stars are activated
/// separately via `active_fixed_stars` (see [`ROYAL_FIXED_STARS`],
/// [`BEHENIAN_FIXED_STARS`], [`DEFAULT_FIXED_STARS`]).
pub const ALL_ACTIVE_POINTS: [AstrologicalPoint; 53] = [
    AstrologicalPoint::Sun,
    AstrologicalPoint::Moon,
    AstrologicalPoint::Mercury,
    AstrologicalPoint::Venus,
    AstrologicalPoint::Mars,
    AstrologicalPoint::Jupiter,
    AstrologicalPoint::Saturn,
    AstrologicalPoint::Uranus,
    AstrologicalPoint::Neptune,
    AstrologicalPoint::Pluto,
    AstrologicalPoint::MeanNorthLunarNode,
    AstrologicalPoint::TrueNorthLunarNode,
    AstrologicalPoint::MeanSouthLunarNode,
    AstrologicalPoint::TrueSouthLunarNode,
    AstrologicalPoint::Chiron,
    AstrologicalPoint::MeanLilith,
    AstrologicalPoint::TrueLilith,
    AstrologicalPoint::Earth,
    AstrologicalPoint::Pholus,
    AstrologicalPoint::Ceres,
    AstrologicalPoint::Pallas,
    AstrologicalPoint::Juno,
    AstrologicalPoint::Vesta,
    AstrologicalPoint::Eris,
    AstrologicalPoint::Sedna,
    AstrologicalPoint::Haumea,
    AstrologicalPoint::Makemake,
    AstrologicalPoint::Ixion,
    AstrologicalPoint::Orcus,
    AstrologicalPoint::Quaoar,
    AstrologicalPoint::Ascendant,
    AstrologicalPoint::MediumCoeli,
    AstrologicalPoint::Descendant,
    AstrologicalPoint::ImumCoeli,
    AstrologicalPoint::Vertex,
    AstrologicalPoint::AntiVertex,
    AstrologicalPoint::Cupido,
    AstrologicalPoint::Hades,
    AstrologicalPoint::Zeus,
    AstrologicalPoint::Kronos,
    AstrologicalPoint::Apollon,
    AstrologicalPoint::Admetos,
    AstrologicalPoint::Vulkanus,
    AstrologicalPoint::Poseidon,
    AstrologicalPoint::InterpolatedLilith,
    AstrologicalPoint::MeanPriapus,
    AstrologicalPoint::TruePriapus,
    AstrologicalPoint::InterpolatedPerigee,
    AstrologicalPoint::WhiteMoon,
    AstrologicalPoint::ParsFortunae,
    AstrologicalPoint::ParsSpiritus,
    AstrologicalPoint::ParsAmoris,
    AstrologicalPoint::ParsFidei,
];

/// The ten main planets (Sun, Moon, Mercury through Pluto), in canonical
/// report order.
pub const MAIN_PLANETS: [AstrologicalPoint; 10] = [
    AstrologicalPoint::Sun,
    AstrologicalPoint::Moon,
    AstrologicalPoint::Mercury,
    AstrologicalPoint::Venus,
    AstrologicalPoint::Mars,
    AstrologicalPoint::Jupiter,
    AstrologicalPoint::Saturn,
    AstrologicalPoint::Uranus,
    AstrologicalPoint::Neptune,
    AstrologicalPoint::Pluto,
];

/// North lunar nodes (mean and true). South nodes are derived via the
/// opposite-pair rule.
pub const LUNAR_NODES: [AstrologicalPoint; 2] = [
    AstrologicalPoint::MeanNorthLunarNode,
    AstrologicalPoint::TrueNorthLunarNode,
];

/// The four axial cusps (angles) of the horoscope.
pub const AXIAL_POINTS: [AstrologicalPoint; 4] = [
    AstrologicalPoint::Ascendant,
    AstrologicalPoint::MediumCoeli,
    AstrologicalPoint::Descendant,
    AstrologicalPoint::ImumCoeli,
];

/// The four Royal Stars (Watchers of the Sky).
pub const ROYAL_FIXED_STARS: [&str; 4] = ["Aldebaran", "Regulus", "Antares", "Fomalhaut"];

/// The 15 Behenian stars of the medieval/Hermetic tradition.
pub const BEHENIAN_FIXED_STARS: [&str; 15] = [
    "Algol",
    "Alcyone",
    "Aldebaran",
    "Capella",
    "Sirius",
    "Procyon",
    "Regulus",
    "Algorab",
    "Spica",
    "Arcturus",
    "Alphecca",
    "Antares",
    "Vega",
    "Deneb_Algedi",
    "Fomalhaut",
];

/// The 23 default fixed stars (same set as v5.12).
pub const DEFAULT_FIXED_STARS: [&str; 23] = [
    "Regulus",
    "Spica",
    "Aldebaran",
    "Antares",
    "Sirius",
    "Fomalhaut",
    "Algol",
    "Betelgeuse",
    "Canopus",
    "Procyon",
    "Arcturus",
    "Pollux",
    "Deneb",
    "Altair",
    "Rigel",
    "Achernar",
    "Capella",
    "Vega",
    "Alcyone",
    "Alphecca",
    "Algorab",
    "Deneb_Algedi",
    "Alkaid",
];

// ---------------------------------------------------------------------------
// Aspect defaults
// ---------------------------------------------------------------------------

/// An aspect with its base orb in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActiveAspect {
    /// Source aspect name (`"conjunction"`, ...).
    pub name: &'static str,
    /// Base orb in degrees.
    pub orb: f64,
}

/// Default active aspects for natal/synastry charts: five Ptolemaic aspects,
/// 6° base orb (5° for sextile). Luminary widening is applied separately via
/// [`default_natal_point_orb_adjustments()`].
pub const DEFAULT_ACTIVE_ASPECTS: [ActiveAspect; 5] = [
    ActiveAspect {
        name: "conjunction",
        orb: 6.0,
    },
    ActiveAspect {
        name: "opposition",
        orb: 6.0,
    },
    ActiveAspect {
        name: "trine",
        orb: 6.0,
    },
    ActiveAspect {
        name: "sextile",
        orb: 5.0,
    },
    ActiveAspect {
        name: "square",
        orb: 6.0,
    },
];

/// Predictive/dual-chart techniques (transits, progressions, solar arcs):
/// five Ptolemaic aspects at a flat 3° orb.
pub const PREDICTIVE_ACTIVE_ASPECTS: [ActiveAspect; 5] = [
    ActiveAspect {
        name: "conjunction",
        orb: 3.0,
    },
    ActiveAspect {
        name: "opposition",
        orb: 3.0,
    },
    ActiveAspect {
        name: "trine",
        orb: 3.0,
    },
    ActiveAspect {
        name: "sextile",
        orb: 3.0,
    },
    ActiveAspect {
        name: "square",
        orb: 3.0,
    },
];

/// Full aspect list including minors (majors 6°, sextile 5°, minors 2°).
pub const ALL_ACTIVE_ASPECTS: [ActiveAspect; 11] = [
    ActiveAspect {
        name: "conjunction",
        orb: 6.0,
    },
    ActiveAspect {
        name: "opposition",
        orb: 6.0,
    },
    ActiveAspect {
        name: "trine",
        orb: 6.0,
    },
    ActiveAspect {
        name: "sextile",
        orb: 5.0,
    },
    ActiveAspect {
        name: "square",
        orb: 6.0,
    },
    ActiveAspect {
        name: "quintile",
        orb: 2.0,
    },
    ActiveAspect {
        name: "semi-sextile",
        orb: 2.0,
    },
    ActiveAspect {
        name: "semi-square",
        orb: 2.0,
    },
    ActiveAspect {
        name: "sesquiquadrate",
        orb: 2.0,
    },
    ActiveAspect {
        name: "biquintile",
        orb: 2.0,
    },
    ActiveAspect {
        name: "quincunx",
        orb: 2.0,
    },
];

/// Aspect orbs of the Ciro Discepolo affinity-scoring methodology.
///
/// Port of `DISCEPOLO_SCORE_ACTIVE_ASPECTS`: the relationship score is a fixed
/// methodology and must not drift when chart-display default orbs change, so
/// it carries its own orb set (conjunction/opposition 8°, trine 7°,
/// square 5°, sextile 4°, minors 2°).
pub const DISCEPOLO_SCORE_ACTIVE_ASPECTS: [ActiveAspect; 8] = [
    ActiveAspect {
        name: "conjunction",
        orb: 8.0,
    },
    ActiveAspect {
        name: "semi-sextile",
        orb: 2.0,
    },
    ActiveAspect {
        name: "semi-square",
        orb: 2.0,
    },
    ActiveAspect {
        name: "sextile",
        orb: 4.0,
    },
    ActiveAspect {
        name: "square",
        orb: 5.0,
    },
    ActiveAspect {
        name: "trine",
        orb: 7.0,
    },
    ActiveAspect {
        name: "sesquiquadrate",
        orb: 2.0,
    },
    ActiveAspect {
        name: "opposition",
        orb: 8.0,
    },
];

/// Per-point orb widening for natal/relationship charts: the luminaries get
/// +1.5°, so a Sun/Moon major aspect resolves to 7.5°.
pub fn default_natal_point_orb_adjustments() -> HashMap<&'static str, f64> {
    HashMap::from([("Sun", 1.5), ("Moon", 1.5)])
}

// ---------------------------------------------------------------------------
// Ephemeris body identifiers
// ---------------------------------------------------------------------------

/// Native ephemeris identifiers for directly-calculable bodies.
///
/// Values are ephemeris body numbers shared by the Python backend
/// layer (`STANDARD_PLANETS`): 0–22 for planets/nodes/apsides, 40–47 for
/// Uranian hypotheticals, 56 for White Moon / Selena.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyId(pub i32);

impl BodyId {
    /// Raw numeric identifier.
    pub fn raw(self) -> i32 {
        self.0
    }
}

/// Map every directly-calculable point to its native body identifier.
///
/// South nodes, Priapus, Descendant, Imum Coeli and Anti-Vertex are absent: they are
/// derived geometrically (+180°) via [`opposite_pairs()`], never calculated.
/// White Moon is absent too: it is attempted natively (id 56) on its own
/// path so an unsupported backend degrades to a warning instead of a
/// fabricated Priapus value.
pub fn standard_body_ids() -> HashMap<AstrologicalPoint, BodyId> {
    STANDARD_PLANETS_ORDERED
        .iter()
        .map(|(point, id)| (*point, BodyId(*id)))
        .collect()
}

/// Look up a native body directly in the canonical constant table.
///
/// Subject calculations need individual identifiers, not an allocated map.
/// Public callers of [`standard_body_ids`] still receive their own mutable
/// map. Neither that map nor a caller's settings can alter this constant data.
pub(crate) fn standard_body_id(point: AstrologicalPoint) -> Option<BodyId> {
    STANDARD_PLANETS_ORDERED
        .iter()
        .find_map(|(name, id)| (*name == point).then_some(BodyId(*id)))
}

/// Directly-calculable bodies in canonical calculation order.
///
/// Order matters: successful calculations append to `active_points` in this
/// order, so the map iteration order must never drive the loop.
pub const STANDARD_PLANETS_ORDERED: [(AstrologicalPoint, i32); 31] = [
    (AstrologicalPoint::Sun, 0),
    (AstrologicalPoint::Moon, 1),
    (AstrologicalPoint::Mercury, 2),
    (AstrologicalPoint::Venus, 3),
    (AstrologicalPoint::Mars, 4),
    (AstrologicalPoint::Jupiter, 5),
    (AstrologicalPoint::Saturn, 6),
    (AstrologicalPoint::Uranus, 7),
    (AstrologicalPoint::Neptune, 8),
    (AstrologicalPoint::Pluto, 9),
    (AstrologicalPoint::MeanNorthLunarNode, 10),
    (AstrologicalPoint::TrueNorthLunarNode, 11),
    (AstrologicalPoint::MeanLilith, 12),
    (AstrologicalPoint::TrueLilith, 13),
    (AstrologicalPoint::Earth, 14),
    (AstrologicalPoint::Chiron, 15),
    (AstrologicalPoint::Pholus, 16),
    (AstrologicalPoint::Ceres, 17),
    (AstrologicalPoint::Pallas, 18),
    (AstrologicalPoint::Juno, 19),
    (AstrologicalPoint::Vesta, 20),
    (AstrologicalPoint::InterpolatedLilith, 21),
    (AstrologicalPoint::InterpolatedPerigee, 22),
    (AstrologicalPoint::Cupido, 40),
    (AstrologicalPoint::Hades, 41),
    (AstrologicalPoint::Zeus, 42),
    (AstrologicalPoint::Kronos, 43),
    (AstrologicalPoint::Apollon, 44),
    (AstrologicalPoint::Admetos, 45),
    (AstrologicalPoint::Vulkanus, 46),
    (AstrologicalPoint::Poseidon, 47),
];

/// Trans-Neptunian objects by minor-planet number (ephemeris asteroid offset
/// applied by the adapter).
pub fn tno_planet_numbers() -> HashMap<AstrologicalPoint, i32> {
    TNO_PLANETS_ORDERED.iter().copied().collect()
}

/// TNOs in canonical calculation order (see [`STANDARD_PLANETS_ORDERED`]).
pub const TNO_PLANETS_ORDERED: [(AstrologicalPoint, i32); 7] = [
    (AstrologicalPoint::Eris, 136199),
    (AstrologicalPoint::Sedna, 90377),
    (AstrologicalPoint::Haumea, 136108),
    (AstrologicalPoint::Makemake, 136472),
    (AstrologicalPoint::Ixion, 28978),
    (AstrologicalPoint::Orcus, 90482),
    (AstrologicalPoint::Quaoar, 50000),
];

// ---------------------------------------------------------------------------
// Derived-point geometry
// ---------------------------------------------------------------------------

/// How a derived antipode relates to its primary.
///
/// Each derived point sits at `primary + 180°` (mod 360°). The flags control
/// whether speed, declination and ecliptic latitude are mirrored: south
/// nodes share their north node's angular velocity (negating it would invert
/// applying/separating verdicts) but mirror declination; Priapus, the true
/// antipode of the off-ecliptic Lilith, mirrors both declination and ecliptic
/// latitude so local-space projection uses ∓β.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OppositePair {
    /// Point the derived one is the antipode of.
    pub primary: AstrologicalPoint,
    /// Mirror the speed (negate it).
    pub negate_speed: bool,
    /// Mirror the declination.
    pub negate_declination: bool,
    /// Mirror the ecliptic latitude.
    pub negate_latitude: bool,
}

/// Geometrically opposite point pairs (`OPPOSITE_PAIRS`).
pub fn opposite_pairs() -> HashMap<AstrologicalPoint, OppositePair> {
    OPPOSITE_PAIRS_ORDERED.iter().copied().collect()
}

/// Derived antipodes in canonical calculation order:
///
/// Descendant, Imum Coeli, Anti-Vertex, the two south nodes, then Priapus.
/// Order matters for the `calculated` list (see [`STANDARD_PLANETS_ORDERED`]).
pub const OPPOSITE_PAIRS_ORDERED: [(AstrologicalPoint, OppositePair); 7] = [
    (
        AstrologicalPoint::Descendant,
        OppositePair {
            primary: AstrologicalPoint::Ascendant,
            negate_speed: false,
            negate_declination: false,
            negate_latitude: false,
        },
    ),
    (
        AstrologicalPoint::ImumCoeli,
        OppositePair {
            primary: AstrologicalPoint::MediumCoeli,
            negate_speed: false,
            negate_declination: false,
            negate_latitude: false,
        },
    ),
    (
        AstrologicalPoint::AntiVertex,
        OppositePair {
            primary: AstrologicalPoint::Vertex,
            negate_speed: false,
            negate_declination: false,
            negate_latitude: false,
        },
    ),
    (
        AstrologicalPoint::MeanSouthLunarNode,
        OppositePair {
            primary: AstrologicalPoint::MeanNorthLunarNode,
            negate_speed: false,
            negate_declination: true,
            negate_latitude: false,
        },
    ),
    (
        AstrologicalPoint::TrueSouthLunarNode,
        OppositePair {
            primary: AstrologicalPoint::TrueNorthLunarNode,
            negate_speed: false,
            negate_declination: true,
            negate_latitude: false,
        },
    ),
    (
        AstrologicalPoint::MeanPriapus,
        OppositePair {
            primary: AstrologicalPoint::MeanLilith,
            negate_speed: false,
            negate_declination: true,
            negate_latitude: true,
        },
    ),
    (
        AstrologicalPoint::TruePriapus,
        OppositePair {
            primary: AstrologicalPoint::TrueLilith,
            negate_speed: false,
            negate_declination: true,
            negate_latitude: true,
        },
    ),
];

/// Arabic Part (Lot) formula configuration.
///
/// `day_formula`/`night_formula` select on the chart sect for Parts with a
/// day/night variant (Fortune, Spirit); `formula` is used directly otherwise.
/// Positions are absolute ecliptic longitudes in degrees:
/// `result = f(first, second, third)` of the `required` points' longitudes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArabicPartFormula {
    /// Day/night variant: Fortune and Spirit.
    DayNight,
    /// Single formula: Love and Faith.
    Single,
}

/// Required base points and formula kind per Arabic Part.
pub fn arabic_parts() -> HashMap<
    AstrologicalPoint,
    (
        AstrologicalPoint,
        AstrologicalPoint,
        AstrologicalPoint,
        ArabicPartFormula,
    ),
> {
    ARABIC_PARTS_ORDERED.iter().copied().collect()
}

/// Arabic Parts in canonical calculation order: Fortune, Spirit, Love,
/// Faith (see [`STANDARD_PLANETS_ORDERED`]).
///
/// The tuples bind positionally into [`arabic_part_day_formula`] /
/// [`arabic_part_night_formula`] (`asc + second - third` by day,
/// `asc + third - second` by night), so the Fortune row lists
/// (Ascendant, Moon, Sun) where the source `required` lists
/// (Ascendant, Sun, Moon): both describe the same day/night pair,
/// `asc + moon - sun` / `asc + sun - moon`.
pub const ARABIC_PARTS_ORDERED: [(
    AstrologicalPoint,
    (
        AstrologicalPoint,
        AstrologicalPoint,
        AstrologicalPoint,
        ArabicPartFormula,
    ),
); 4] = [
    (
        AstrologicalPoint::ParsFortunae,
        (
            AstrologicalPoint::Ascendant,
            AstrologicalPoint::Moon,
            AstrologicalPoint::Sun,
            ArabicPartFormula::DayNight,
        ),
    ),
    (
        AstrologicalPoint::ParsSpiritus,
        (
            AstrologicalPoint::Ascendant,
            AstrologicalPoint::Sun,
            AstrologicalPoint::Moon,
            ArabicPartFormula::DayNight,
        ),
    ),
    (
        AstrologicalPoint::ParsAmoris,
        (
            AstrologicalPoint::Ascendant,
            AstrologicalPoint::Venus,
            AstrologicalPoint::Sun,
            ArabicPartFormula::Single,
        ),
    ),
    (
        AstrologicalPoint::ParsFidei,
        (
            AstrologicalPoint::Ascendant,
            AstrologicalPoint::Jupiter,
            AstrologicalPoint::Saturn,
            ArabicPartFormula::Single,
        ),
    ),
];

/// Evaluate one Lot expression through the current addition/subtraction services.
///
/// Inputs are the original ascendant, added position and subtracted position,
/// normally absolute ecliptic degrees. Addition completes before subtraction;
/// its original result/error passes directly to the second operation. There is
/// no coercion, rounding or modulo here; existing typed/live callers own those
/// boundaries. The same kernel supports raw Python operators and typed f64.
pub fn arabic_part_formula_with<V, E>(
    asc: V,
    added: V,
    subtracted: V,
    add: impl FnOnce(V, V) -> std::result::Result<V, E>,
    subtract: impl FnOnce(V, V) -> std::result::Result<V, E>,
) -> std::result::Result<V, E> {
    subtract(add(asc, added)?, subtracted)
}

/// Day formula for the day/night Parts: `asc + second - third`.
pub fn arabic_part_day_formula(asc: f64, second: f64, third: f64) -> f64 {
    let result: std::result::Result<_, std::convert::Infallible> = arabic_part_formula_with(
        asc,
        second,
        third,
        |left, right| Ok(left + right),
        |left, right| Ok(left - right),
    );
    result.unwrap_or_else(|error| match error {})
}

/// Night formula for the day/night Parts: `asc + third - second`.
pub fn arabic_part_night_formula(asc: f64, second: f64, third: f64) -> f64 {
    arabic_part_day_formula(asc, third, second)
}

/// Points that are geocentric by construction and meaningless in
/// non-geocentric frames: lunar nodes and lunar apogee/perigee variants.
///
/// Backends disagree on what to return for these outside geocentric frames
/// (zero phantom vs. geocentric value), so they are excluded there.
pub const GEOCENTRIC_ONLY_POINTS: [AstrologicalPoint; 10] = [
    AstrologicalPoint::MeanNorthLunarNode,
    AstrologicalPoint::TrueNorthLunarNode,
    AstrologicalPoint::MeanSouthLunarNode,
    AstrologicalPoint::TrueSouthLunarNode,
    AstrologicalPoint::MeanLilith,
    AstrologicalPoint::TrueLilith,
    AstrologicalPoint::InterpolatedLilith,
    AstrologicalPoint::MeanPriapus,
    AstrologicalPoint::TruePriapus,
    AstrologicalPoint::InterpolatedPerigee,
];

// ---------------------------------------------------------------------------
// Motion classification tables
// ---------------------------------------------------------------------------

/// Mean geocentric daily motion in degrees/day, per planet.
///
/// Used only to classify motion states for Earth-centered perspectives; a
/// heliocentric speed measured against a geocentric mean is meaningless.
pub fn mean_daily_motions() -> HashMap<&'static str, f64> {
    HashMap::from([
        ("Sun", 0.9856),
        ("Moon", 13.176),
        ("Mercury", 1.383),
        ("Venus", 1.2),
        ("Mars", 0.524),
        ("Jupiter", 0.083),
        ("Saturn", 0.033),
        ("Uranus", 0.012),
        ("Neptune", 0.006),
        ("Pluto", 0.004),
    ])
}

/// Fraction of the mean motion bounding the stationary band.
pub const STATIONARY_FRACTION: f64 = 0.05;
/// Below this fraction of the mean motion a body is `slow`.
pub const SLOW_FRACTION: f64 = 0.8;
/// Above this fraction of the mean motion a body is `fast`.
pub const FAST_FRACTION: f64 = 1.2;
/// Day offset of the second speed sample distinguishing the two stations.
pub const STATION_TREND_DELTA_DAYS: f64 = 1.0;

// ---------------------------------------------------------------------------
// House-geometry tolerances
// ---------------------------------------------------------------------------

/// Rule-of-thumb polar latitude for house stability (±66°).
///
/// Narrow use: only the 36-sector Gauquelin ring (which has no 12-cusp
/// substitute) clamps here. Ordinary house calls substitute the *system* at
/// the real latitude instead.
pub const POLAR_LATITUDE_LIMIT: f64 = 66.0;

/// Two longitudes closer than this are the same point (degrees).
pub const ON_CUSP_TOLERANCE_DEGREES: f64 = 1e-9;

/// How far the twelve house widths may miss a full circle (degrees).
pub const HOUSE_WINDING_TOLERANCE_DEGREES: f64 = 1e-4;

/// Which cusp each angle is, zero-based, where the chart puts it on one:
/// Ascendant = 1st, Imum Coeli = 4th, Descendant = 7th, Midheaven = 10th.
pub const ANGLE_CUSP_INDEX: [(&str, usize); 4] = [
    ("ascendant", 0),
    ("imum_coeli", 3),
    ("descendant", 6),
    ("medium_coeli", 9),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_points_are_fourteen() {
        assert_eq!(DEFAULT_ACTIVE_POINTS.len(), 14);
        assert!(DEFAULT_ACTIVE_POINTS.contains(&AstrologicalPoint::Sun));
        assert!(!DEFAULT_ACTIVE_POINTS.contains(&AstrologicalPoint::Descendant));
    }

    #[test]
    fn v5_points_are_eighteen() {
        assert_eq!(V5_DEFAULT_ACTIVE_POINTS.len(), 18);
    }

    #[test]
    fn opposite_pairs_cover_seven_derived() {
        assert_eq!(opposite_pairs().len(), 7);
    }
}
