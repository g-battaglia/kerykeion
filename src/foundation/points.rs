//! Calculable point names, motion states and lunar-phase vocabularies.
//!
//! Source: `kerykeion.schemas.literals` (`AstrologicalPoint`,
//! `MotionState`, `PointType`, lunar-phase literals) at the pinned source.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as DeError};

use crate::foundation::error::KerykeionError;

/// Every named point the subject factory can place on a chart.
///
/// Planets, lunar nodes, apsides, asteroids, trans-Neptunian objects,
/// Uranian hypotheticals, Arabic Parts, angles and axial cusps. The 23
/// v5.12 fixed-star names (Regulus through Alkaid) ARE members, but only as
/// legacy aliases: the factory redirects them to the `active_fixed_stars`
/// channel with a warning instead of calculating them (see
/// [`AstrologicalPoint::is_legacy_star_alias`]). Fixed stars selected by
/// arbitrary catalog name are NOT members: they travel on that separate
/// channel as plain strings.
///
/// Serialization uses the exact source spellings (`"Mean_North_Lunar_Node"`,
/// ...), so JSON payloads stay compatible with the Python models. The 76
/// names keep the pin `AstrologicalPoint` literal order end to end
/// ([`AstrologicalPoint::ALL_NAMES`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AstrologicalPoint {
    /// Sun.
    Sun,
    /// Moon.
    Moon,
    /// Mercury.
    Mercury,
    /// Venus.
    Venus,
    /// Mars.
    Mars,
    /// Jupiter.
    Jupiter,
    /// Saturn.
    Saturn,
    /// Uranus.
    Uranus,
    /// Neptune.
    Neptune,
    /// Pluto.
    Pluto,
    /// Mean north lunar node (Rahu).
    MeanNorthLunarNode,
    /// True (osculating) north lunar node.
    TrueNorthLunarNode,
    /// Mean south lunar node (derived antipode).
    MeanSouthLunarNode,
    /// True south lunar node (derived antipode).
    TrueSouthLunarNode,
    /// Chiron (2060).
    Chiron,
    /// Mean Black Moon Lilith (mean lunar apogee).
    MeanLilith,
    /// True (osculating) Black Moon Lilith.
    TrueLilith,
    /// Interpolated lunar apogee.
    InterpolatedLilith,
    /// Mean Priapus (antipode of mean Lilith).
    MeanPriapus,
    /// True Priapus (antipode of true Lilith).
    TruePriapus,
    /// Interpolated lunar perigee.
    InterpolatedPerigee,
    /// White Moon / Selena.
    WhiteMoon,
    /// Earth (heliocentric charts).
    Earth,
    /// Pholus (5145).
    Pholus,
    /// Ceres (1).
    Ceres,
    /// Pallas (2).
    Pallas,
    /// Juno (3).
    Juno,
    /// Vesta (4).
    Vesta,
    /// Eris.
    Eris,
    /// Sedna.
    Sedna,
    /// Haumea.
    Haumea,
    /// Makemake.
    Makemake,
    /// Ixion.
    Ixion,
    /// Orcus.
    Orcus,
    /// Quaoar.
    Quaoar,
    /// Regulus (legacy active-points star name; redirected to the star channel).
    Regulus,
    /// Spica (legacy active-points star name; redirected to the star channel).
    Spica,
    /// Aldebaran (legacy star name).
    Aldebaran,
    /// Antares (legacy star name).
    Antares,
    /// Sirius (legacy star name).
    Sirius,
    /// Fomalhaut (legacy star name).
    Fomalhaut,
    /// Algol (legacy star name).
    Algol,
    /// Betelgeuse (legacy star name).
    Betelgeuse,
    /// Canopus (legacy star name).
    Canopus,
    /// Procyon (legacy star name).
    Procyon,
    /// Arcturus (legacy star name).
    Arcturus,
    /// Pollux (legacy star name).
    Pollux,
    /// Deneb (legacy star name).
    Deneb,
    /// Altair (legacy star name).
    Altair,
    /// Rigel (legacy star name).
    Rigel,
    /// Achernar (legacy star name).
    Achernar,
    /// Capella (legacy star name).
    Capella,
    /// Vega (legacy star name).
    Vega,
    /// Alcyone (legacy star name).
    Alcyone,
    /// Alphecca (legacy star name).
    Alphecca,
    /// Algorab (legacy star name).
    Algorab,
    /// Deneb Algedi (legacy star name).
    DenebAlgedi,
    /// Alkaid (legacy star name).
    Alkaid,
    /// Cupido (Uranian hypothetical).
    Cupido,
    /// Hades (Uranian hypothetical).
    Hades,
    /// Zeus (Uranian hypothetical).
    Zeus,
    /// Kronos (Uranian hypothetical).
    Kronos,
    /// Apollon (Uranian hypothetical).
    Apollon,
    /// Admetos (Uranian hypothetical).
    Admetos,
    /// Vulkanus (Uranian hypothetical).
    Vulkanus,
    /// Poseidon (Uranian hypothetical).
    Poseidon,
    /// Part of Fortune.
    ParsFortunae,
    /// Part of Spirit.
    ParsSpiritus,
    /// Part of Love.
    ParsAmoris,
    /// Part of Faith.
    ParsFidei,
    /// Vertex.
    Vertex,
    /// Anti-Vertex (derived antipode).
    AntiVertex,
    /// Ascendant.
    Ascendant,
    /// Medium Coeli (midheaven).
    MediumCoeli,
    /// Descendant (derived antipode).
    Descendant,
    /// Imum Coeli (derived antipode).
    ImumCoeli,
}

macro_rules! point_names {
    ($(($variant:ident, $name:literal)),* $(,)?) => {
        impl AstrologicalPoint {
            /// Exact source spelling (`"True_North_Lunar_Node"`, ...).
            pub fn as_str(self) -> &'static str {
                match self {
                    $(AstrologicalPoint::$variant => $name,)*
                }
            }

            /// All valid point names in source order.
            pub const ALL_NAMES: &[&'static str] = &[$($name),*];
        }

        impl FromStr for AstrologicalPoint {
            type Err = KerykeionError;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Ok(match s {
                    $($name => AstrologicalPoint::$variant,)*
                    _ => {
                        return Err(KerykeionError::UnknownValue {
                            setting: "astrological point",
                            value: s.to_owned(),
                        });
                    }
                })
            }
        }
    };
}

point_names!(
    (Sun, "Sun"),
    (Moon, "Moon"),
    (Mercury, "Mercury"),
    (Venus, "Venus"),
    (Mars, "Mars"),
    (Jupiter, "Jupiter"),
    (Saturn, "Saturn"),
    (Uranus, "Uranus"),
    (Neptune, "Neptune"),
    (Pluto, "Pluto"),
    (MeanNorthLunarNode, "Mean_North_Lunar_Node"),
    (TrueNorthLunarNode, "True_North_Lunar_Node"),
    (MeanSouthLunarNode, "Mean_South_Lunar_Node"),
    (TrueSouthLunarNode, "True_South_Lunar_Node"),
    (Chiron, "Chiron"),
    (MeanLilith, "Mean_Lilith"),
    (TrueLilith, "True_Lilith"),
    (InterpolatedLilith, "Interpolated_Lilith"),
    (MeanPriapus, "Mean_Priapus"),
    (TruePriapus, "True_Priapus"),
    (InterpolatedPerigee, "Interpolated_Perigee"),
    (WhiteMoon, "White_Moon"),
    (Earth, "Earth"),
    (Pholus, "Pholus"),
    (Ceres, "Ceres"),
    (Pallas, "Pallas"),
    (Juno, "Juno"),
    (Vesta, "Vesta"),
    (Eris, "Eris"),
    (Sedna, "Sedna"),
    (Haumea, "Haumea"),
    (Makemake, "Makemake"),
    (Ixion, "Ixion"),
    (Orcus, "Orcus"),
    (Quaoar, "Quaoar"),
    (Regulus, "Regulus"),
    (Spica, "Spica"),
    (Aldebaran, "Aldebaran"),
    (Antares, "Antares"),
    (Sirius, "Sirius"),
    (Fomalhaut, "Fomalhaut"),
    (Algol, "Algol"),
    (Betelgeuse, "Betelgeuse"),
    (Canopus, "Canopus"),
    (Procyon, "Procyon"),
    (Arcturus, "Arcturus"),
    (Pollux, "Pollux"),
    (Deneb, "Deneb"),
    (Altair, "Altair"),
    (Rigel, "Rigel"),
    (Achernar, "Achernar"),
    (Capella, "Capella"),
    (Vega, "Vega"),
    (Alcyone, "Alcyone"),
    (Alphecca, "Alphecca"),
    (Algorab, "Algorab"),
    (DenebAlgedi, "Deneb_Algedi"),
    (Alkaid, "Alkaid"),
    (Cupido, "Cupido"),
    (Hades, "Hades"),
    (Zeus, "Zeus"),
    (Kronos, "Kronos"),
    (Apollon, "Apollon"),
    (Admetos, "Admetos"),
    (Vulkanus, "Vulkanus"),
    (Poseidon, "Poseidon"),
    (ParsFortunae, "Pars_Fortunae"),
    (ParsSpiritus, "Pars_Spiritus"),
    (ParsAmoris, "Pars_Amoris"),
    (ParsFidei, "Pars_Fidei"),
    (Vertex, "Vertex"),
    (AntiVertex, "Anti_Vertex"),
    (Ascendant, "Ascendant"),
    (MediumCoeli, "Medium_Coeli"),
    (Descendant, "Descendant"),
    (ImumCoeli, "Imum_Coeli"),
);

impl AstrologicalPoint {
    /// Whether the name is a legacy fixed-star alias that must be redirected
    /// to the `active_fixed_stars` channel with a warning.
    ///
    /// Exactly the 23 v5.12 star names in the pin literal (Regulus through
    /// Alkaid); every other member calculates normally. The redirect itself
    /// lives in the subject factory.
    pub fn is_legacy_star_alias(self) -> bool {
        matches!(
            self,
            AstrologicalPoint::Regulus
                | AstrologicalPoint::Spica
                | AstrologicalPoint::Aldebaran
                | AstrologicalPoint::Antares
                | AstrologicalPoint::Sirius
                | AstrologicalPoint::Fomalhaut
                | AstrologicalPoint::Algol
                | AstrologicalPoint::Betelgeuse
                | AstrologicalPoint::Canopus
                | AstrologicalPoint::Procyon
                | AstrologicalPoint::Arcturus
                | AstrologicalPoint::Pollux
                | AstrologicalPoint::Deneb
                | AstrologicalPoint::Altair
                | AstrologicalPoint::Rigel
                | AstrologicalPoint::Achernar
                | AstrologicalPoint::Capella
                | AstrologicalPoint::Vega
                | AstrologicalPoint::Alcyone
                | AstrologicalPoint::Alphecca
                | AstrologicalPoint::Algorab
                | AstrologicalPoint::DenebAlgedi
                | AstrologicalPoint::Alkaid
        )
    }

    /// Lowercase model key for this point.
    ///
    /// Source spellings mix cases (`"Medium_Coeli"`); the source model
    /// attributes are uniformly lowercase (`medium_coeli`,
    /// `true_north_lunar_node`, ...), so the key lowercases the spelling.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use kerykeion_core::foundation::points::AstrologicalPoint;
    ///
    /// assert_eq!(AstrologicalPoint::MediumCoeli.key(), "medium_coeli");
    /// assert_eq!(
    ///     AstrologicalPoint::parse("True_North_Lunar_Node")?,
    ///     AstrologicalPoint::TrueNorthLunarNode
    /// );
    /// assert!(AstrologicalPoint::Regulus.is_legacy_star_alias());
    /// # Ok::<(), kerykeion_core::foundation::error::KerykeionError>(())
    /// ```
    pub fn key(self) -> String {
        self.as_str().to_ascii_lowercase()
    }

    /// Parse any valid point name, including legacy star aliases.
    ///
    /// Exact match on the 76 source spellings, like the source `Literal`
    /// membership gate.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::UnknownValue`] naming `"astrological point"`
    /// for anything outside the 76 spellings.
    pub fn parse(value: &str) -> Result<Self, KerykeionError> {
        value.parse()
    }
}

impl fmt::Display for AstrologicalPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for AstrologicalPoint {
    /// Serializes with the exact source spelling (`"Mean_North_Lunar_Node"`).
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for AstrologicalPoint {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = String::deserialize(d)?;
        value.parse().map_err(D::Error::custom)
    }
}

/// Motion of a body relative to its mean daily motion.
///
/// `StationaryRetrograde` opens the retrograde phase (speed falling through
/// the stationary band), `StationaryDirect` closes it (speed rising).
/// Plain `Stationary` is kept for a station whose direction could not be
/// resolved. The bands are fractions of the geocentric mean daily motion
/// ([`crate::configuration::settings::STATIONARY_FRACTION`] = 5% stationary,
/// [`crate::configuration::settings::SLOW_FRACTION`] = 80% and
/// [`crate::configuration::settings::FAST_FRACTION`] = 120% slow/fast splits, as in the pin
/// `motion/state.py`); classification itself lives in the motion/angles
/// helpers. Means are geocentric, so this is only populated for
/// Earth-centered perspectives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MotionState {
    /// Moving backwards faster than the stationary band.
    #[serde(rename = "retrograde")]
    Retrograde,
    /// Inside the stationary band, direction unresolved.
    #[serde(rename = "stationary")]
    Stationary,
    /// Stationary, turning into the retrograde phase.
    #[serde(rename = "stationary_retrograde")]
    StationaryRetrograde,
    /// Stationary, resuming direct motion.
    #[serde(rename = "stationary_direct")]
    StationaryDirect,
    /// Forward but below 80% of the mean motion.
    #[serde(rename = "slow")]
    Slow,
    /// Forward within 80–120% of the mean motion.
    #[serde(rename = "average")]
    Average,
    /// Forward above 120% of the mean motion.
    #[serde(rename = "fast")]
    Fast,
}

/// What kind of object a chart point is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PointType {
    /// Planets, nodes, asteroids, Arabic Parts, angles, stars.
    #[serde(rename = "AstrologicalPoint")]
    AstrologicalPoint,
    /// One of the twelve house cusps.
    #[serde(rename = "House")]
    House,
    /// A pairwise midpoint (sensitive point).
    #[serde(rename = "Midpoint")]
    Midpoint,
}

/// The eight named lunar phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LunarPhaseName {
    /// New Moon.
    #[serde(rename = "New Moon")]
    NewMoon,
    /// Waxing Crescent.
    #[serde(rename = "Waxing Crescent")]
    WaxingCrescent,
    /// First Quarter.
    #[serde(rename = "First Quarter")]
    FirstQuarter,
    /// Waxing Gibbous.
    #[serde(rename = "Waxing Gibbous")]
    WaxingGibbous,
    /// Full Moon.
    #[serde(rename = "Full Moon")]
    FullMoon,
    /// Waning Gibbous.
    #[serde(rename = "Waning Gibbous")]
    WaningGibbous,
    /// Last Quarter.
    #[serde(rename = "Last Quarter")]
    LastQuarter,
    /// Waning Crescent.
    #[serde(rename = "Waning Crescent")]
    WaningCrescent,
}

impl LunarPhaseName {
    /// Source spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            LunarPhaseName::NewMoon => "New Moon",
            LunarPhaseName::WaxingCrescent => "Waxing Crescent",
            LunarPhaseName::FirstQuarter => "First Quarter",
            LunarPhaseName::WaxingGibbous => "Waxing Gibbous",
            LunarPhaseName::FullMoon => "Full Moon",
            LunarPhaseName::WaningGibbous => "Waning Gibbous",
            LunarPhaseName::LastQuarter => "Last Quarter",
            LunarPhaseName::WaningCrescent => "Waning Crescent",
        }
    }
}

/// Lunar-phase glyphs in phase order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LunarPhaseEmoji {
    /// New Moon glyph.
    #[serde(rename = "🌑")]
    New,
    /// Waxing Crescent glyph.
    #[serde(rename = "🌒")]
    WaxingCrescent,
    /// First Quarter glyph.
    #[serde(rename = "🌓")]
    FirstQuarter,
    /// Waxing Gibbous glyph.
    #[serde(rename = "🌔")]
    WaxingGibbous,
    /// Full Moon glyph.
    #[serde(rename = "🌕")]
    Full,
    /// Waning Gibbous glyph.
    #[serde(rename = "🌖")]
    WaningGibbous,
    /// Last Quarter glyph.
    #[serde(rename = "🌗")]
    LastQuarter,
    /// Waning Crescent glyph.
    #[serde(rename = "🌘")]
    WaningCrescent,
}

impl LunarPhaseEmoji {
    /// Glyph string.
    pub fn as_str(self) -> &'static str {
        match self {
            LunarPhaseEmoji::New => "🌑",
            LunarPhaseEmoji::WaxingCrescent => "🌒",
            LunarPhaseEmoji::FirstQuarter => "🌓",
            LunarPhaseEmoji::WaxingGibbous => "🌔",
            LunarPhaseEmoji::Full => "🌕",
            LunarPhaseEmoji::WaningGibbous => "🌖",
            LunarPhaseEmoji::LastQuarter => "🌗",
            LunarPhaseEmoji::WaningCrescent => "🌘",
        }
    }
}

/// Whether the Moon is waxing (separation growing toward opposition) or waning.
///
/// The seam follows [`crate::foundation::angles::lunar_stage_from_degrees`]: `[0°, 180°)`
/// waxing, `[180°, 360°)` waning, measured on the anti-clockwise Moon − Sun arc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LunarPhaseStage {
    /// Separation on [0°, 180°).
    #[serde(rename = "waxing")]
    Waxing,
    /// Separation on [180°, 360°).
    #[serde(rename = "waning")]
    Waning,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_names_cover_source_literal() {
        // 76 names: the full AstrologicalPoint literal at the pin.
        assert_eq!(AstrologicalPoint::ALL_NAMES.len(), 76);
        assert!("True_North_Lunar_Node".parse::<AstrologicalPoint>().is_ok());
        assert!("Sunn".parse::<AstrologicalPoint>().is_err());
    }

    #[test]
    fn legacy_star_aliases_detected() {
        assert!(AstrologicalPoint::Regulus.is_legacy_star_alias());
        assert!(!AstrologicalPoint::Chiron.is_legacy_star_alias());
    }

    #[test]
    fn model_keys_are_lowercase() {
        assert_eq!(AstrologicalPoint::MediumCoeli.key(), "medium_coeli");
        assert_eq!(
            AstrologicalPoint::MeanNorthLunarNode.key(),
            "mean_north_lunar_node"
        );
    }
}
