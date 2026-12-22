//! House systems, perspectives and sidereal modes.
//!
//! Source: `kerykeion.schemas.literals` (`HousesSystemIdentifier`,
//! `PerspectiveType`, `SiderealMode`) at the pinned source.
//!
//! These are closed vocabularies with exact-match parsing: like the source
//! `Literal` membership gates, `"I"` and `"i"` are different house systems
//! and `"lahiri"` does not parse. Defaults live in [`crate::configuration::settings`], not
//! on these enums (none implements `Default`); unknown spellings surface as
//! [`KerykeionError::UnknownValue`], the typed analogue of the source
//! membership rejections.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as DeError};

use crate::foundation::enums::ZodiacType;
use crate::foundation::error::KerykeionError;
use crate::foundation::points::AstrologicalPoint;

/// Parse the canonical zodiac and optional sidereal mode for search requests.
///
/// Uses the public case-sensitive vocabulary. Tropical searches ignore a
/// supplied sidereal mode. Individual search services check which typed
/// sidereal modes are supported.
///
/// # Errors
/// Returns an input error when the zodiac name or a selected sidereal mode is
/// outside the accepted vocabulary.
pub fn parse_search_zodiac(
    zodiac: &str,
    mode: Option<&str>,
) -> crate::foundation::error::Result<(ZodiacType, Option<SiderealMode>)> {
    match zodiac {
        "Tropical" => Ok((ZodiacType::Tropical, None)),
        "Sidereal" => {
            let mode = mode
                .map(|name| {
                    SiderealMode::parse(name).map_err(|_| {
                        KerykeionError::InvalidConfiguration(format!(
                            "Unknown sidereal_mode: '{name}'."
                        ))
                    })
                })
                .transpose()?;
            Ok((ZodiacType::Sidereal, mode))
        }
        _ => Err(KerykeionError::InvalidConfiguration(format!(
            "Unknown zodiac_type: '{zodiac}' (expected 'Tropical' or 'Sidereal')."
        ))),
    }
}

/// Supported house systems, identified by their single-character code.
///
/// The 23 supported identifiers are
/// (`"A"`, `"B"`, `"C"`, `"D"`, `"F"`, `"H"`, `"I"`, `"i"`, `"K"`, `"L"`,
/// `"M"`, `"N"`, `"O"`, `"P"`, `"Q"`, `"R"`, `"S"`, `"T"`, `"U"`, `"V"`,
/// `"W"`, `"X"`, `"Y"`). The source settings default is Placidus (`"P"`,
/// [`crate::configuration::settings::DEFAULT_HOUSE_SYSTEM`]); the enum itself carries no
/// default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HouseSystem {
    /// `A` — Equal houses from the Ascendant.
    Equal,
    /// `B` — Alcabitius.
    Alcabitius,
    /// `C` — Campanus.
    Campanus,
    /// `D` — Equal houses from the MC.
    EqualMc,
    /// `F` — Carter poli-equatorial.
    Carter,
    /// `H` — Horizon/azimuth.
    Horizon,
    /// `I` — Sunshine.
    Sunshine,
    /// `i` — Sunshine, alternate method.
    SunshineAlt,
    /// `K` — Koch.
    Koch,
    /// `L` — Pullen sinusoidal delta.
    PullenSd,
    /// `M` — Morinus.
    Morinus,
    /// `N` — Equal houses from 0° Aries.
    EqualAries,
    /// `O` — Porphyry.
    Porphyry,
    /// `P` — Placidus (default).
    Placidus,
    /// `Q` — Pullen sinusoidal ratio.
    PullenSr,
    /// `R` — Regiomontanus.
    Regiomontanus,
    /// `S` — Sripati.
    Sripati,
    /// `T` — Polich/Page (topocentric).
    PolichPage,
    /// `U` — Krusinski-Pisa-Goelzer.
    KrusinskiPisaGoelzer,
    /// `V` — Equal houses, Vehlow variant (cusp 1 at Ascendant − 15°).
    Vehlow,
    /// `W` — Equal houses, whole sign.
    WholeSign,
    /// `X` — Axial rotation (meridian) houses.
    Meridian,
    /// `Y` — APC houses.
    Apc,
}

impl HouseSystem {
    /// All 23 supported values in public declaration order.
    pub const ALL: [Self; 23] = [
        Self::Equal,
        Self::Alcabitius,
        Self::Campanus,
        Self::EqualMc,
        Self::Carter,
        Self::Horizon,
        Self::Sunshine,
        Self::SunshineAlt,
        Self::Koch,
        Self::PullenSd,
        Self::Morinus,
        Self::EqualAries,
        Self::Porphyry,
        Self::Placidus,
        Self::PullenSr,
        Self::Regiomontanus,
        Self::Sripati,
        Self::PolichPage,
        Self::KrusinskiPisaGoelzer,
        Self::Vehlow,
        Self::WholeSign,
        Self::Meridian,
        Self::Apc,
    ];

    /// Single-character identifier used by the ephemeris backend.
    pub fn code(self) -> char {
        self.as_str().as_bytes()[0] as char
    }

    /// Canonical single-character spelling used in the public models.
    pub fn as_str(self) -> &'static str {
        match self {
            HouseSystem::Equal => "A",
            HouseSystem::Alcabitius => "B",
            HouseSystem::Campanus => "C",
            HouseSystem::EqualMc => "D",
            HouseSystem::Carter => "F",
            HouseSystem::Horizon => "H",
            HouseSystem::Sunshine => "I",
            HouseSystem::SunshineAlt => "i",
            HouseSystem::Koch => "K",
            HouseSystem::PullenSd => "L",
            HouseSystem::Morinus => "M",
            HouseSystem::EqualAries => "N",
            HouseSystem::Porphyry => "O",
            HouseSystem::Placidus => "P",
            HouseSystem::PullenSr => "Q",
            HouseSystem::Regiomontanus => "R",
            HouseSystem::Sripati => "S",
            HouseSystem::PolichPage => "T",
            HouseSystem::KrusinskiPisaGoelzer => "U",
            HouseSystem::Vehlow => "V",
            HouseSystem::WholeSign => "W",
            HouseSystem::Meridian => "X",
            HouseSystem::Apc => "Y",
        }
    }

    /// Parse a single-character identifier; case-sensitive (`"I"` and
    /// `"i"` are different systems).
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::UnknownValue`] naming `"house system"` for
    /// any other character — the typed analogue of the source
    /// `KerykeionException("... is not a valid house system! ...")`
    /// membership rejection (failure, not text, is the contract).
    pub fn from_code(code: char) -> Result<Self, KerykeionError> {
        Ok(match code {
            'A' => HouseSystem::Equal,
            'B' => HouseSystem::Alcabitius,
            'C' => HouseSystem::Campanus,
            'D' => HouseSystem::EqualMc,
            'F' => HouseSystem::Carter,
            'H' => HouseSystem::Horizon,
            'I' => HouseSystem::Sunshine,
            'i' => HouseSystem::SunshineAlt,
            'K' => HouseSystem::Koch,
            'L' => HouseSystem::PullenSd,
            'M' => HouseSystem::Morinus,
            'N' => HouseSystem::EqualAries,
            'O' => HouseSystem::Porphyry,
            'P' => HouseSystem::Placidus,
            'Q' => HouseSystem::PullenSr,
            'R' => HouseSystem::Regiomontanus,
            'S' => HouseSystem::Sripati,
            'T' => HouseSystem::PolichPage,
            'U' => HouseSystem::KrusinskiPisaGoelzer,
            'V' => HouseSystem::Vehlow,
            'W' => HouseSystem::WholeSign,
            'X' => HouseSystem::Meridian,
            'Y' => HouseSystem::Apc,
            _ => {
                return Err(KerykeionError::UnknownValue {
                    setting: "house system",
                    value: code.to_string(),
                });
            }
        })
    }

    /// Accept the one-character string form used in JSON/CLI input.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::UnknownValue`] naming `"house system"`
    /// for empty strings, multi-character strings and unknown codes.
    pub fn parse(value: &str) -> Result<Self, KerykeionError> {
        let mut chars = value.chars();
        match (chars.next(), chars.next()) {
            (Some(code), None) => Self::from_code(code),
            _ => Err(KerykeionError::UnknownValue {
                setting: "house system",
                value: value.to_owned(),
            }),
        }
    }

    /// Human-readable English name of the system.
    ///
    /// The names match the `house_name` strings reported
    /// on subjects (including the `"equal/ whole sign"` double space),
    /// verified character-for-character against the adapter's engine strings
    /// at integration (checked by the integration tests).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use kerykeion_core::foundation::systems::HouseSystem;
    ///
    /// assert_eq!(HouseSystem::parse("P")?.code(), 'P');
    /// assert_eq!(HouseSystem::Placidus.name(), "Placidus");
    /// assert_eq!(HouseSystem::WholeSign.name(), "equal/ whole sign");
    /// # Ok::<(), kerykeion_core::foundation::error::KerykeionError>(())
    /// ```
    pub fn name(self) -> &'static str {
        match self {
            HouseSystem::Equal => "equal",
            HouseSystem::Alcabitius => "Alcabitius",
            HouseSystem::Campanus => "Campanus",
            HouseSystem::EqualMc => "equal (MC)",
            HouseSystem::Carter => "Carter poli-equ.",
            HouseSystem::Horizon => "horizon/azimut",
            HouseSystem::Sunshine => "Sunshine",
            HouseSystem::SunshineAlt => "Sunshine/alt.",
            HouseSystem::Koch => "Koch",
            HouseSystem::PullenSd => "Pullen SD",
            HouseSystem::Morinus => "Morinus",
            HouseSystem::EqualAries => "equal/1=Aries",
            HouseSystem::Porphyry => "Porphyry",
            HouseSystem::Placidus => "Placidus",
            HouseSystem::PullenSr => "Pullen SR",
            HouseSystem::Regiomontanus => "Regiomontanus",
            HouseSystem::Sripati => "Sripati",
            HouseSystem::PolichPage => "Polich/Page",
            HouseSystem::KrusinskiPisaGoelzer => "Krusinski-Pisa-Goelzer",
            HouseSystem::Vehlow => "equal/Vehlow",
            HouseSystem::WholeSign => "equal/ whole sign",
            HouseSystem::Meridian => "axial rotation system/Meridian houses",
            HouseSystem::Apc => "APC houses",
        }
    }
}

impl fmt::Display for HouseSystem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for HouseSystem {
    type Err = KerykeionError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl Serialize for HouseSystem {
    /// Serializes as the single-character identifier (`"P"`, ...), matching
    /// the source `houses_system_identifier` payloads.
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.code().to_string())
    }
}

impl<'de> Deserialize<'de> for HouseSystem {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = String::deserialize(d)?;
        HouseSystem::parse(&value).map_err(D::Error::custom)
    }
}

/// Observation center / correction set for positions.
///
/// `"Apparent Geocentric"` is the default: Earth-centered with light-time
/// (aberration/deflection) correction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Perspective {
    /// Earth-centered, apparent positions (default).
    ApparentGeocentric,
    /// Sun-centered.
    Heliocentric,
    /// Observer's location on Earth's surface (parallax-corrected).
    Topocentric,
    /// Earth-centered, geometric positions (no light-time correction).
    TrueGeocentric,
    /// Moon-centered.
    Selenocentric,
    /// Mercury-centered.
    Mercurycentric,
    /// Venus-centered.
    Venuscentric,
    /// Mars-centered.
    Marscentric,
    /// Jupiter-centered.
    Jupitercentric,
    /// Saturn-centered.
    Saturncentric,
    /// Solar-system barycenter (v6.0 addition; the pin notes
    /// financial-astrology use).
    Barycentric,
}

impl Perspective {
    /// All 11 supported values in public declaration order.
    pub const ALL: [Self; 11] = [
        Self::ApparentGeocentric,
        Self::Heliocentric,
        Self::Topocentric,
        Self::TrueGeocentric,
        Self::Selenocentric,
        Self::Mercurycentric,
        Self::Venuscentric,
        Self::Marscentric,
        Self::Jupitercentric,
        Self::Saturncentric,
        Self::Barycentric,
    ];

    /// Canonical source spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Perspective::ApparentGeocentric => "Apparent Geocentric",
            Perspective::Heliocentric => "Heliocentric",
            Perspective::Topocentric => "Topocentric",
            Perspective::TrueGeocentric => "True Geocentric",
            Perspective::Selenocentric => "Selenocentric",
            Perspective::Mercurycentric => "Mercurycentric",
            Perspective::Venuscentric => "Venuscentric",
            Perspective::Marscentric => "Marscentric",
            Perspective::Jupitercentric => "Jupitercentric",
            Perspective::Saturncentric => "Saturncentric",
            Perspective::Barycentric => "Barycentric",
        }
    }

    /// Parse a canonical spelling (exact match).
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::UnknownValue`] naming `"chart perspective"`
    /// for anything outside the eleven canonical spellings — the typed
    /// analogue of the source `KerykeionException("... is not a valid chart
    /// perspective! ...")` membership rejection.
    pub fn parse(value: &str) -> Result<Self, KerykeionError> {
        Ok(match value {
            "Apparent Geocentric" => Perspective::ApparentGeocentric,
            "Heliocentric" => Perspective::Heliocentric,
            "Topocentric" => Perspective::Topocentric,
            "True Geocentric" => Perspective::TrueGeocentric,
            "Selenocentric" => Perspective::Selenocentric,
            "Mercurycentric" => Perspective::Mercurycentric,
            "Venuscentric" => Perspective::Venuscentric,
            "Marscentric" => Perspective::Marscentric,
            "Jupitercentric" => Perspective::Jupitercentric,
            "Saturncentric" => Perspective::Saturncentric,
            "Barycentric" => Perspective::Barycentric,
            _ => {
                return Err(KerykeionError::UnknownValue {
                    setting: "chart perspective",
                    value: value.to_owned(),
                });
            }
        })
    }

    /// Earth-centered perspectives (apparent/true geocentric, topocentric).
    ///
    /// Only these carry a meaningful day/night sect, geocentric lunar nodes,
    /// Arabic Parts and local-space horizon geometry. The set mirrors the
    /// pin `_GEO_TOPO_PERSPECTIVES` tuple consumed by the same gates.
    pub fn is_earth_centred(self) -> bool {
        matches!(
            self,
            Perspective::ApparentGeocentric
                | Perspective::TrueGeocentric
                | Perspective::Topocentric
        )
    }

    /// Point that IS the origin of this perspective and therefore has no
    /// position in it (`None` for barycentric: no single center body).
    ///
    /// Mirrors the pin `_degenerate_center_body_id` (Earth for
    /// geocentric/topocentric, Sun for heliocentric, the center planet for
    /// the planetocentric arms, `None` for barycentric): a body's position
    /// as seen from itself is degenerate, so the factory drops it instead
    /// of storing a phantom point. This enum covers exactly the eleven
    /// canonical perspectives, so only the geocentric/topocentric,
    /// heliocentric, selenocentric, planet-centered and barycentric arms
    /// apply; other planetocentric frames route through the `pctr` path
    /// in the backend adapter.
    pub fn center_point(self) -> Option<AstrologicalPoint> {
        match self {
            Perspective::ApparentGeocentric
            | Perspective::TrueGeocentric
            | Perspective::Topocentric => Some(AstrologicalPoint::Earth),
            Perspective::Heliocentric => Some(AstrologicalPoint::Sun),
            Perspective::Selenocentric => Some(AstrologicalPoint::Moon),
            Perspective::Mercurycentric => Some(AstrologicalPoint::Mercury),
            Perspective::Venuscentric => Some(AstrologicalPoint::Venus),
            Perspective::Marscentric => Some(AstrologicalPoint::Mars),
            Perspective::Jupitercentric => Some(AstrologicalPoint::Jupiter),
            Perspective::Saturncentric => Some(AstrologicalPoint::Saturn),
            Perspective::Barycentric => None,
        }
    }
}

impl fmt::Display for Perspective {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for Perspective {
    type Err = KerykeionError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl Serialize for Perspective {
    /// Serializes with the canonical source spelling (`"Apparent Geocentric"`).
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Perspective {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = String::deserialize(d)?;
        Perspective::parse(&value).map_err(D::Error::custom)
    }
}

/// Ayanamsa (sidereal zodiac offset) systems: 47 named modes plus `USER`.
///
/// Scalar offsets between the tropical and sidereal zodiacs; as of 2025 most
/// sit near 23–25°. `FaganBradley` is the source settings default for
/// sidereal charts (`DEFAULT_SIDEREAL_MODE`); the mode list grew from 20 to
/// 47 named modes plus `USER` in v5.12 and this enum keeps the pin literal
/// order so [`SiderealMode::ALL`] doubles as the canonical table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SiderealMode {
    /// Fagan/Bradley (default, ~24.74° in 2025).
    FaganBradley,
    /// Lahiri / Chitrapaksha (Indian government standard).
    Lahiri,
    /// De Luce.
    Deluce,
    /// Raman.
    Raman,
    /// Usha/Shashi.
    Ushashashi,
    /// Krishnamurti (KP system).
    Krishnamurti,
    /// Djwhal Khul.
    DjwhalKhul,
    /// Yukteshwar.
    Yukteshwar,
    /// J.N. Bhasin.
    JnBhasin,
    /// Babylonian/Kugler 1.
    BabylKugler1,
    /// Babylonian/Kugler 2.
    BabylKugler2,
    /// Babylonian/Kugler 3.
    BabylKugler3,
    /// Babylonian/Huber.
    BabylHuber,
    /// Babylonian/ETPSC.
    BabylEtpsc,
    /// Aldebaran at 15° Taurus.
    Aldebaran15Tau,
    /// Hipparchos.
    Hipparchos,
    /// Sassanian.
    Sassanian,
    /// J2000 reference frame.
    J2000,
    /// J1900 reference frame.
    J1900,
    /// B1950 reference frame.
    B1950,
    /// Aryabhata.
    Aryabhata,
    /// Aryabhata 522.
    Aryabhata522,
    /// Aryabhata mean-Sun.
    AryabhataMsun,
    /// Galactic center at 0° Sagittarius.
    Galcent0Sag,
    /// Galactic center (Cochrane).
    GalcentCochrane,
    /// Galactic center (Mula/Wilhelm).
    GalcentMulaWilhelm,
    /// Galactic center (R. Gilbrand).
    GalcentRgilbrand,
    /// Galactic equator (Fiorenza).
    GalequFiorenza,
    /// Galactic equator (IAU 1958).
    GalequIau1958,
    /// Galactic equator (Mula).
    GalequMula,
    /// Galactic equator (true).
    GalequTrue,
    /// Galactic alignment (Mardyks).
    GalalignMardyks,
    /// Krishnamurti VP291.
    KrishnamurtiVp291,
    /// Lahiri 1940.
    Lahiri1940,
    /// Lahiri ICRC.
    LahiriIcrc,
    /// Lahiri VP285.
    LahiriVp285,
    /// Suryasiddhanta.
    Suryasiddhanta,
    /// Suryasiddhanta mean-Sun.
    SuryasiddhantaMsun,
    /// Suryasiddhanta Citra.
    SsCitra,
    /// Suryasiddhanta Revati.
    SsRevati,
    /// True Citra.
    TrueCitra,
    /// True Mula.
    TrueMula,
    /// True Pushya.
    TruePushya,
    /// True Revati.
    TrueRevati,
    /// True Sheoran.
    TrueSheoran,
    /// Babylonian/Britton.
    BabylBritton,
    /// Valens Moon.
    ValensMoon,
    /// Caller-defined ayanamsa: the epoch `t0` (Julian Day when both
    /// zodiacs coincide) and the offset at `t0` in degrees must both be
    /// supplied and finite, else the backend refuses (pin
    /// `sidereal_mode='USER' requires custom_ayanamsa_t0 and
    /// custom_ayanamsa_ayan_t0`).
    User,
}

impl SiderealMode {
    /// Every named mode in declaration order (47 named frames plus `USER`).
    ///
    /// Declaration order is the pin `SiderealMode` literal order (re-proved
    /// in the vocabulary tests), so positional consumers stay aligned with the
    /// source.
    /// # Examples
    ///
    /// ```rust
    /// use kerykeion_core::foundation::systems::SiderealMode;
    ///
    /// assert_eq!(SiderealMode::ALL.len(), 48);
    /// assert!(SiderealMode::ALL.contains(&SiderealMode::Lahiri));
    /// ```
    pub const ALL: [SiderealMode; 48] = [
        SiderealMode::FaganBradley,
        SiderealMode::Lahiri,
        SiderealMode::Deluce,
        SiderealMode::Raman,
        SiderealMode::Ushashashi,
        SiderealMode::Krishnamurti,
        SiderealMode::DjwhalKhul,
        SiderealMode::Yukteshwar,
        SiderealMode::JnBhasin,
        SiderealMode::BabylKugler1,
        SiderealMode::BabylKugler2,
        SiderealMode::BabylKugler3,
        SiderealMode::BabylHuber,
        SiderealMode::BabylEtpsc,
        SiderealMode::Aldebaran15Tau,
        SiderealMode::Hipparchos,
        SiderealMode::Sassanian,
        SiderealMode::J2000,
        SiderealMode::J1900,
        SiderealMode::B1950,
        SiderealMode::Aryabhata,
        SiderealMode::Aryabhata522,
        SiderealMode::AryabhataMsun,
        SiderealMode::Galcent0Sag,
        SiderealMode::GalcentCochrane,
        SiderealMode::GalcentMulaWilhelm,
        SiderealMode::GalcentRgilbrand,
        SiderealMode::GalequFiorenza,
        SiderealMode::GalequIau1958,
        SiderealMode::GalequMula,
        SiderealMode::GalequTrue,
        SiderealMode::GalalignMardyks,
        SiderealMode::KrishnamurtiVp291,
        SiderealMode::Lahiri1940,
        SiderealMode::LahiriIcrc,
        SiderealMode::LahiriVp285,
        SiderealMode::Suryasiddhanta,
        SiderealMode::SuryasiddhantaMsun,
        SiderealMode::SsCitra,
        SiderealMode::SsRevati,
        SiderealMode::TrueCitra,
        SiderealMode::TrueMula,
        SiderealMode::TruePushya,
        SiderealMode::TrueRevati,
        SiderealMode::TrueSheoran,
        SiderealMode::BabylBritton,
        SiderealMode::ValensMoon,
        SiderealMode::User,
    ];

    /// Canonical `SCREAMING_SNAKE` source spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            SiderealMode::FaganBradley => "FAGAN_BRADLEY",
            SiderealMode::Lahiri => "LAHIRI",
            SiderealMode::Deluce => "DELUCE",
            SiderealMode::Raman => "RAMAN",
            SiderealMode::Ushashashi => "USHASHASHI",
            SiderealMode::Krishnamurti => "KRISHNAMURTI",
            SiderealMode::DjwhalKhul => "DJWHAL_KHUL",
            SiderealMode::Yukteshwar => "YUKTESHWAR",
            SiderealMode::JnBhasin => "JN_BHASIN",
            SiderealMode::BabylKugler1 => "BABYL_KUGLER1",
            SiderealMode::BabylKugler2 => "BABYL_KUGLER2",
            SiderealMode::BabylKugler3 => "BABYL_KUGLER3",
            SiderealMode::BabylHuber => "BABYL_HUBER",
            SiderealMode::BabylEtpsc => "BABYL_ETPSC",
            SiderealMode::Aldebaran15Tau => "ALDEBARAN_15TAU",
            SiderealMode::Hipparchos => "HIPPARCHOS",
            SiderealMode::Sassanian => "SASSANIAN",
            SiderealMode::J2000 => "J2000",
            SiderealMode::J1900 => "J1900",
            SiderealMode::B1950 => "B1950",
            SiderealMode::Aryabhata => "ARYABHATA",
            SiderealMode::Aryabhata522 => "ARYABHATA_522",
            SiderealMode::AryabhataMsun => "ARYABHATA_MSUN",
            SiderealMode::Galcent0Sag => "GALCENT_0SAG",
            SiderealMode::GalcentCochrane => "GALCENT_COCHRANE",
            SiderealMode::GalcentMulaWilhelm => "GALCENT_MULA_WILHELM",
            SiderealMode::GalcentRgilbrand => "GALCENT_RGILBRAND",
            SiderealMode::GalequFiorenza => "GALEQU_FIORENZA",
            SiderealMode::GalequIau1958 => "GALEQU_IAU1958",
            SiderealMode::GalequMula => "GALEQU_MULA",
            SiderealMode::GalequTrue => "GALEQU_TRUE",
            SiderealMode::GalalignMardyks => "GALALIGN_MARDYKS",
            SiderealMode::KrishnamurtiVp291 => "KRISHNAMURTI_VP291",
            SiderealMode::Lahiri1940 => "LAHIRI_1940",
            SiderealMode::LahiriIcrc => "LAHIRI_ICRC",
            SiderealMode::LahiriVp285 => "LAHIRI_VP285",
            SiderealMode::Suryasiddhanta => "SURYASIDDHANTA",
            SiderealMode::SuryasiddhantaMsun => "SURYASIDDHANTA_MSUN",
            SiderealMode::SsCitra => "SS_CITRA",
            SiderealMode::SsRevati => "SS_REVATI",
            SiderealMode::TrueCitra => "TRUE_CITRA",
            SiderealMode::TrueMula => "TRUE_MULA",
            SiderealMode::TruePushya => "TRUE_PUSHYA",
            SiderealMode::TrueRevati => "TRUE_REVATI",
            SiderealMode::TrueSheoran => "TRUE_SHEORAN",
            SiderealMode::BabylBritton => "BABYL_BRITTON",
            SiderealMode::ValensMoon => "VALENS_MOON",
            SiderealMode::User => "USER",
        }
    }

    /// Parse a canonical spelling (exact match).
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::UnknownValue`] naming `"sidereal mode"`
    /// for anything outside the 48 canonical spellings — the typed analogue
    /// of the source backend `ValueError("Unknown sidereal_mode ...")`
    /// ayanamsa-constant rejection.
    pub fn parse(value: &str) -> Result<Self, KerykeionError> {
        Ok(match value {
            "FAGAN_BRADLEY" => SiderealMode::FaganBradley,
            "LAHIRI" => SiderealMode::Lahiri,
            "DELUCE" => SiderealMode::Deluce,
            "RAMAN" => SiderealMode::Raman,
            "USHASHASHI" => SiderealMode::Ushashashi,
            "KRISHNAMURTI" => SiderealMode::Krishnamurti,
            "DJWHAL_KHUL" => SiderealMode::DjwhalKhul,
            "YUKTESHWAR" => SiderealMode::Yukteshwar,
            "JN_BHASIN" => SiderealMode::JnBhasin,
            "BABYL_KUGLER1" => SiderealMode::BabylKugler1,
            "BABYL_KUGLER2" => SiderealMode::BabylKugler2,
            "BABYL_KUGLER3" => SiderealMode::BabylKugler3,
            "BABYL_HUBER" => SiderealMode::BabylHuber,
            "BABYL_ETPSC" => SiderealMode::BabylEtpsc,
            "ALDEBARAN_15TAU" => SiderealMode::Aldebaran15Tau,
            "HIPPARCHOS" => SiderealMode::Hipparchos,
            "SASSANIAN" => SiderealMode::Sassanian,
            "J2000" => SiderealMode::J2000,
            "J1900" => SiderealMode::J1900,
            "B1950" => SiderealMode::B1950,
            "ARYABHATA" => SiderealMode::Aryabhata,
            "ARYABHATA_522" => SiderealMode::Aryabhata522,
            "ARYABHATA_MSUN" => SiderealMode::AryabhataMsun,
            "GALCENT_0SAG" => SiderealMode::Galcent0Sag,
            "GALCENT_COCHRANE" => SiderealMode::GalcentCochrane,
            "GALCENT_MULA_WILHELM" => SiderealMode::GalcentMulaWilhelm,
            "GALCENT_RGILBRAND" => SiderealMode::GalcentRgilbrand,
            "GALEQU_FIORENZA" => SiderealMode::GalequFiorenza,
            "GALEQU_IAU1958" => SiderealMode::GalequIau1958,
            "GALEQU_MULA" => SiderealMode::GalequMula,
            "GALEQU_TRUE" => SiderealMode::GalequTrue,
            "GALALIGN_MARDYKS" => SiderealMode::GalalignMardyks,
            "KRISHNAMURTI_VP291" => SiderealMode::KrishnamurtiVp291,
            "LAHIRI_1940" => SiderealMode::Lahiri1940,
            "LAHIRI_ICRC" => SiderealMode::LahiriIcrc,
            "LAHIRI_VP285" => SiderealMode::LahiriVp285,
            "SURYASIDDHANTA" => SiderealMode::Suryasiddhanta,
            "SURYASIDDHANTA_MSUN" => SiderealMode::SuryasiddhantaMsun,
            "SS_CITRA" => SiderealMode::SsCitra,
            "SS_REVATI" => SiderealMode::SsRevati,
            "TRUE_CITRA" => SiderealMode::TrueCitra,
            "TRUE_MULA" => SiderealMode::TrueMula,
            "TRUE_PUSHYA" => SiderealMode::TruePushya,
            "TRUE_REVATI" => SiderealMode::TrueRevati,
            "TRUE_SHEORAN" => SiderealMode::TrueSheoran,
            "BABYL_BRITTON" => SiderealMode::BabylBritton,
            "VALENS_MOON" => SiderealMode::ValensMoon,
            "USER" => SiderealMode::User,
            _ => {
                return Err(KerykeionError::UnknownValue {
                    setting: "sidereal mode",
                    value: value.to_owned(),
                });
            }
        })
    }

    /// Whether this is the caller-defined mode (requires epoch parameters).
    pub fn is_user_defined(self) -> bool {
        matches!(self, SiderealMode::User)
    }
}

impl fmt::Display for SiderealMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for SiderealMode {
    type Err = KerykeionError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl Serialize for SiderealMode {
    /// Serializes with the canonical `SCREAMING_SNAKE` spelling (`"LAHIRI"`).
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for SiderealMode {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = String::deserialize(d)?;
        SiderealMode::parse(&value).map_err(D::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn house_codes_round_trip() {
        assert_eq!(HouseSystem::from_code('P'), Ok(HouseSystem::Placidus));
        assert_eq!(HouseSystem::from_code('i'), Ok(HouseSystem::SunshineAlt));
        assert!(HouseSystem::from_code('Z').is_err());
        assert_eq!(HouseSystem::Placidus.code(), 'P');
    }

    #[test]
    fn perspectives_known() {
        assert!(Perspective::ApparentGeocentric.is_earth_centred());
        assert!(!Perspective::Heliocentric.is_earth_centred());
        assert_eq!(
            Perspective::Heliocentric.center_point(),
            Some(AstrologicalPoint::Sun)
        );
        assert_eq!(Perspective::Barycentric.center_point(), None);
    }

    #[test]
    fn earth_centred_partition_covers_all_11() {
        // The frame vocabulary tests pin the
        // geocentric-only omission (`resolve_active_points` drops lunar
        // nodes/Lilith outside Earth-centred perspectives, like the pin's
        // `exclude_geocentric_only` arm) hinges on exactly this partition —
        // True Geocentric and Topocentric keep the true node, Barycentric
        // drops it on both sides.
        const EARTH_CENTRED: [Perspective; 3] = [
            Perspective::ApparentGeocentric,
            Perspective::TrueGeocentric,
            Perspective::Topocentric,
        ];
        const NON_EARTH_CENTRED: [Perspective; 8] = [
            Perspective::Heliocentric,
            Perspective::Barycentric,
            Perspective::Selenocentric,
            Perspective::Mercurycentric,
            Perspective::Venuscentric,
            Perspective::Marscentric,
            Perspective::Jupitercentric,
            Perspective::Saturncentric,
        ];
        for perspective in EARTH_CENTRED {
            assert!(perspective.is_earth_centred(), "{perspective}");
        }
        for perspective in NON_EARTH_CENTRED {
            assert!(!perspective.is_earth_centred(), "{perspective}");
        }
        assert_eq!(
            Perspective::TrueGeocentric.center_point(),
            Some(AstrologicalPoint::Earth)
        );
        assert_eq!(
            Perspective::Topocentric.center_point(),
            Some(AstrologicalPoint::Earth)
        );
        assert_eq!(Perspective::Barycentric.center_point(), None);
    }

    #[test]
    fn sidereal_modes_parse() {
        assert_eq!(SiderealMode::parse("LAHIRI"), Ok(SiderealMode::Lahiri));
        assert!(SiderealMode::User.is_user_defined());
        assert!(SiderealMode::parse("NOPE").is_err());
    }
}
