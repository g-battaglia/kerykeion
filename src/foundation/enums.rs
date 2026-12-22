//! Closed vocabularies: zodiac, signs, houses.
//!
//! These enumerations replace the matching `Literal` aliases of
//! `kerykeion.schemas.literals` at the pinned source (perspectives and
//! sidereal modes live in [`crate::foundation::systems`]). Every variant
//! documents the source spelling it serializes to, because several cross
//! system boundaries (JSON payloads, CLI flags, chart labels) where the
//! exact casing matters.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as DeError};

use crate::foundation::error::KerykeionError;

/// Which zodiac the ecliptic longitudes are measured in.
///
/// * `Tropical` — seasons-based, anchored to the vernal equinox (western default).
/// * `Sidereal` — star-based; requires a sidereal mode selecting the ayanamsa (see `crate::foundation::systems::SiderealMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ZodiacType {
    /// Western tropical zodiac.
    Tropical,
    /// Sidereal zodiac (Vedic/eastern and western-sidereal charts).
    Sidereal,
}

impl ZodiacType {
    /// Canonical source spelling (`"Tropical"` / `"Sidereal"`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tropical => "Tropical",
            Self::Sidereal => "Sidereal",
        }
    }

    /// Accept the canonical spellings case-insensitively, plus the legacy
    /// `"tropic"` spelling the source also accepts (`normalize_zodiac_type`
    /// in `kerykeion/utilities/core.py`).
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::UnknownValue`] for anything else; the
    /// source raises `ValueError` there, so the failure (not the message
    /// text) is the ported contract.
    pub fn parse(value: &str) -> Result<Self, KerykeionError> {
        match value.to_ascii_lowercase().as_str() {
            "tropical" | "tropic" => Ok(Self::Tropical),
            "sidereal" => Ok(Self::Sidereal),
            _ => Err(KerykeionError::UnknownValue {
                setting: "zodiac type",
                value: value.to_owned(),
            }),
        }
    }
}

impl fmt::Display for ZodiacType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ZodiacType {
    type Err = KerykeionError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

/// The twelve zodiac signs in order, Aries (0) through Pisces (11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Sign {
    /// Aries.
    Ari,
    /// Taurus.
    Tau,
    /// Gemini.
    Gem,
    /// Cancer.
    Can,
    /// Leo.
    Leo,
    /// Virgo.
    Vir,
    /// Libra.
    Lib,
    /// Scorpio.
    Sco,
    /// Sagittarius.
    Sag,
    /// Capricorn.
    Cap,
    /// Aquarius.
    Aqu,
    /// Pisces.
    Pis,
}

/// The four classical elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Element {
    /// Fire (Aries, Leo, Sagittarius).
    Fire,
    /// Earth (Taurus, Virgo, Capricorn).
    Earth,
    /// Air (Gemini, Libra, Aquarius).
    Air,
    /// Water (Cancer, Scorpio, Pisces).
    Water,
}

/// The three modal qualities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Quality {
    /// Cardinal (Aries, Cancer, Libra, Capricorn).
    Cardinal,
    /// Fixed (Taurus, Leo, Scorpio, Aquarius).
    Fixed,
    /// Mutable (Gemini, Virgo, Sagittarius, Pisces).
    Mutable,
}

impl Sign {
    /// The twelve signs in zodiacal order.
    pub const ORDERED: [Sign; 12] = [
        Sign::Ari,
        Sign::Tau,
        Sign::Gem,
        Sign::Can,
        Sign::Leo,
        Sign::Vir,
        Sign::Lib,
        Sign::Sco,
        Sign::Sag,
        Sign::Cap,
        Sign::Aqu,
        Sign::Pis,
    ];

    /// Three-letter source code (`"Ari"` .. `"Pis"`).
    pub fn code(self) -> &'static str {
        match self {
            Sign::Ari => "Ari",
            Sign::Tau => "Tau",
            Sign::Gem => "Gem",
            Sign::Can => "Can",
            Sign::Leo => "Leo",
            Sign::Vir => "Vir",
            Sign::Lib => "Lib",
            Sign::Sco => "Sco",
            Sign::Sag => "Sag",
            Sign::Cap => "Cap",
            Sign::Aqu => "Aqu",
            Sign::Pis => "Pis",
        }
    }

    /// Zero-based sign number, Aries = 0.
    pub fn number(self) -> u8 {
        Self::ORDERED.iter().position(|s| *s == self).unwrap_or(0) as u8
    }

    /// Chart glyph (emoji) for the sign.
    pub fn emoji(self) -> &'static str {
        match self {
            Sign::Ari => "♈️",
            Sign::Tau => "♉️",
            Sign::Gem => "♊️",
            Sign::Can => "♋️",
            Sign::Leo => "♌️",
            Sign::Vir => "♍️",
            Sign::Lib => "♎️",
            Sign::Sco => "♏️",
            Sign::Sag => "♐️",
            Sign::Cap => "♑️",
            Sign::Aqu => "♒️",
            Sign::Pis => "♓️",
        }
    }

    /// Element of the sign.
    pub fn element(self) -> Element {
        match self {
            Sign::Ari | Sign::Leo | Sign::Sag => Element::Fire,
            Sign::Tau | Sign::Vir | Sign::Cap => Element::Earth,
            Sign::Gem | Sign::Lib | Sign::Aqu => Element::Air,
            Sign::Can | Sign::Sco | Sign::Pis => Element::Water,
        }
    }

    /// Quality of the sign.
    pub fn quality(self) -> Quality {
        match self {
            Sign::Ari | Sign::Can | Sign::Lib | Sign::Cap => Quality::Cardinal,
            Sign::Tau | Sign::Leo | Sign::Sco | Sign::Aqu => Quality::Fixed,
            Sign::Gem | Sign::Vir | Sign::Sag | Sign::Pis => Quality::Mutable,
        }
    }

    /// Sign containing an absolute ecliptic longitude in `[0, 360)`.
    ///
    /// The input must already be normalized; use
    /// [`crate::foundation::angles::normalize_degree`] first. Out-of-domain inputs are
    /// not wrapped here: non-negative values still land on the right
    /// twelfth through the remainder, but a negative or `NaN` input
    /// saturates the index cast to Aries instead of wrapping to Pisces.
    /// Every in-repo caller normalizes first, mirroring the source
    /// wrapping finite degrees inside `get_kerykeion_point_from_degree`.
    pub fn from_longitude(longitude: f64) -> Sign {
        let index = (longitude / 30.0).floor() as usize % 12;
        Sign::ORDERED[index]
    }

    /// Properties record for this sign (see [`ZodiacSign`]).
    ///
    /// Port of the `_ZODIAC_SIGNS` table lookup in `utilities/core.py`:
    /// quality, element, glyph and number derive from the sign exactly as
    /// the pinned table rows do.
    pub fn zodiac_sign(self) -> ZodiacSign {
        ZodiacSign {
            sign: self,
            quality: self.quality(),
            element: self.element(),
            emoji: self.emoji().to_owned(),
            sign_num: self.number(),
        }
    }
}

impl fmt::Display for Sign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Zodiac-sign properties: quality, element, glyph and sign number.
///
/// Port of `ZodiacSignModel` (`kerykeion/schemas/models.py`). The source
/// keeps the twelve rows in the `_ZODIAC_SIGNS` table
/// (`kerykeion/utilities/core.py`), consumed by
/// `get_kerykeion_point_from_degree`, the midpoints factory and solar arc
/// to stamp `quality`/`element`/`sign`/`sign_num`/`emoji` onto points.
///
/// Field order matches the pin (`sign`, `quality`, `element`, `emoji`,
/// `sign_num`), so serialized key order matches `model_dump` output. The
/// glyph is an owned [`String`] like [`crate::foundation::models::ChartPoint::emoji`];
/// the literal glyphs (with variation selectors) live on [`Sign::emoji`].
/// There is deliberately no `Default`: a sign record without a sign is not
/// representable upstream either.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZodiacSign {
    /// Three-letter sign code (`Ari` .. `Pis`).
    pub sign: Sign,
    /// Modal quality (Cardinal / Fixed / Mutable).
    pub quality: Quality,
    /// Classical element (Fire / Earth / Air / Water).
    pub element: Element,
    /// Chart glyph, variation selector included (e.g. `"♈️"`).
    pub emoji: String,
    /// Zero-based sign number, Aries = 0.
    pub sign_num: u8,
}

impl ZodiacSign {
    /// The twelve sign records in zodiacal order, mirroring `_ZODIAC_SIGNS`.
    ///
    /// Index `n` holds the sign with `sign_num == n`.
    pub fn table() -> [ZodiacSign; 12] {
        Sign::ORDERED.map(Sign::zodiac_sign)
    }
}

/// The twelve houses, First through Twelfth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HouseName {
    /// First house.
    FirstHouse,
    /// Second house.
    SecondHouse,
    /// Third house.
    ThirdHouse,
    /// Fourth house.
    FourthHouse,
    /// Fifth house.
    FifthHouse,
    /// Sixth house.
    SixthHouse,
    /// Seventh house.
    SeventhHouse,
    /// Eighth house.
    EighthHouse,
    /// Ninth house.
    NinthHouse,
    /// Tenth house.
    TenthHouse,
    /// Eleventh house.
    EleventhHouse,
    /// Twelfth house.
    TwelfthHouse,
}

impl HouseName {
    /// The twelve houses in order.
    pub const ORDERED: [HouseName; 12] = [
        HouseName::FirstHouse,
        HouseName::SecondHouse,
        HouseName::ThirdHouse,
        HouseName::FourthHouse,
        HouseName::FifthHouse,
        HouseName::SixthHouse,
        HouseName::SeventhHouse,
        HouseName::EighthHouse,
        HouseName::NinthHouse,
        HouseName::TenthHouse,
        HouseName::EleventhHouse,
        HouseName::TwelfthHouse,
    ];

    /// Source spelling (`"First_House"` .. `"Twelfth_House"`).
    pub fn as_str(self) -> &'static str {
        match self {
            HouseName::FirstHouse => "First_House",
            HouseName::SecondHouse => "Second_House",
            HouseName::ThirdHouse => "Third_House",
            HouseName::FourthHouse => "Fourth_House",
            HouseName::FifthHouse => "Fifth_House",
            HouseName::SixthHouse => "Sixth_House",
            HouseName::SeventhHouse => "Seventh_House",
            HouseName::EighthHouse => "Eighth_House",
            HouseName::NinthHouse => "Ninth_House",
            HouseName::TenthHouse => "Tenth_House",
            HouseName::EleventhHouse => "Eleventh_House",
            HouseName::TwelfthHouse => "Twelfth_House",
        }
    }

    /// One-based house number (1..=12).
    pub fn number(self) -> u8 {
        Self::ORDERED.iter().position(|h| *h == self).unwrap_or(0) as u8 + 1
    }

    /// House by one-based number; `None` outside 1..=12.
    pub fn from_number(n: u8) -> Option<HouseName> {
        Self::ORDERED.get(n.checked_sub(1)? as usize).copied()
    }
}

impl fmt::Display for HouseName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for HouseName {
    /// Serializes with the source spelling (`"First_House"`).
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for HouseName {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = String::deserialize(d)?;
        HouseName::ORDERED
            .iter()
            .find(|h| h.as_str() == value)
            .copied()
            .ok_or_else(|| {
                D::Error::custom(KerykeionError::UnknownValue {
                    setting: "house",
                    value,
                })
            })
    }
}
