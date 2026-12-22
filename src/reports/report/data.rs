//! Typed consumed fields for standalone technique report presentation.

use serde::{Deserialize, Deserializer, de};
use std::fmt;

/// Exact decimal display of admitted integer metadata, without a native-width cast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Integer(String);
impl fmt::Display for Integer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}
impl Integer {
    pub(super) fn nonzero(&self) -> bool {
        self.0.bytes().any(|byte| matches!(byte, b'1'..=b'9'))
    }
}
impl<'de> Deserialize<'de> for Integer {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Decimal;
        impl de::Visitor<'_> for Decimal {
            type Value = Integer;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an admitted decimal integer")
            }
            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Integer, E> {
                Ok(Integer(value.to_string()))
            }
            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Integer, E> {
                Ok(Integer(value.to_string()))
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Integer, E> {
                value
                    .parse::<bigdecimal::num_bigint::BigInt>()
                    .map(|value| Integer(value.to_string()))
                    .map_err(E::custom)
            }
            fn visit_string<E: de::Error>(self, value: String) -> Result<Integer, E> {
                self.visit_str(&value)
            }
        }
        deserializer.deserialize_any(Decimal)
    }
}

/// One supplied annual profection row.
#[derive(Debug, Deserialize)]
pub struct ProfectionYear {
    /// Age in completed years.
    pub age: Integer,
    /// One-based house number.
    pub house: Integer,
    /// Supplied sign for this report section.
    pub sign: String,
    /// Supplied lord for this report section.
    pub lord: String,
    /// Supplied year start for this report section.
    pub year_start: String,
    /// Supplied year end for this report section.
    pub year_end: String,
}
/// Current and listed annual profection rows.
#[derive(Debug, Deserialize)]
pub struct Profections {
    /// Supplied current for this report section.
    pub current: ProfectionYear,
    /// Supplied duration in years.
    #[serde(default)]
    pub years: Vec<ProfectionYear>,
}
/// One supplied Firdaria sub-period.
#[derive(Debug, Deserialize)]
pub struct SubPeriod {
    /// Supplied lord for this report section.
    pub lord: String,
    /// Supplied start for this report section.
    pub start: String,
    /// Supplied end for this report section.
    pub end: String,
}
/// One supplied Firdaria major period.
#[derive(Debug, Deserialize)]
pub struct FirdariaPeriod {
    /// Supplied lord for this report section.
    pub lord: String,
    /// Supplied duration in years.
    pub years: Integer,
    /// Starting age in years.
    pub age_start: Integer,
    /// Ending age in years.
    pub age_end: Integer,
    /// Supplied start for this report section.
    pub start: String,
    /// Supplied end for this report section.
    pub end: String,
    /// Supplied sub periods for this report section.
    #[serde(default)]
    pub sub_periods: Vec<SubPeriod>,
}
/// Supplied sect and Firdaria period selections.
#[derive(Debug, Deserialize)]
pub struct Firdaria {
    /// Supplied is diurnal for this report section.
    pub is_diurnal: bool,
    /// Supplied periods for this report section.
    #[serde(default)]
    pub periods: Vec<FirdariaPeriod>,
    /// Supplied current for this report section.
    pub current: Option<FirdariaPeriod>,
    /// Supplied current sub for this report section.
    pub current_sub: Option<SubPeriod>,
}
/// Supplied horary significator fields consumed by presentation.
#[derive(Debug, Deserialize)]
pub struct Significator {
    /// One-based house number.
    pub house: Integer,
    /// Supplied sign for this report section.
    pub sign: Option<String>,
    /// Supplied ruler for this report section.
    pub ruler: Option<String>,
    /// Supplied ruler sign for this report section.
    pub ruler_sign: Option<String>,
    /// Supplied ruler house number for this report section.
    pub ruler_house_number: Option<Integer>,
    /// Supplied essential dignity for this report section.
    pub essential_dignity: Option<String>,
    /// Supplied ruler retrograde for this report section.
    pub ruler_retrograde: Option<bool>,
}
/// A supplied horary consideration key and status.
#[derive(Debug, Deserialize)]
pub struct Consideration {
    /// Supplied key for this report section.
    pub key: String,
    /// Supplied status for this report section.
    pub status: String,
}
/// A supplied mutual reception between two named planets.
#[derive(Debug, Deserialize)]
pub struct Reception {
    /// Supplied first planet for this report section.
    pub first_planet: String,
    /// Supplied second planet for this report section.
    pub second_planet: String,
    /// Supplied reception type for this report section.
    pub reception_type: String,
}
/// Supplied horary indicators without recalculation.
#[derive(Debug, Deserialize)]
pub struct Horary {
    /// Supplied querent for this report section.
    pub querent: Significator,
    /// Supplied quesited for this report section.
    pub quesited: Significator,
    /// Ascendant position within its sign, in degrees.
    pub ascendant_degree: Option<f64>,
    /// Supplied considerations for this report section.
    #[serde(default)]
    pub considerations: Vec<Consideration>,
    /// Supplied mutual receptions for this report section.
    #[serde(default)]
    pub mutual_receptions: Vec<Reception>,
}
/// Supplied mutual reception rows.
#[derive(Debug, Deserialize)]
pub struct Receptions {
    /// Supplied receptions for this report section.
    #[serde(default)]
    pub receptions: Vec<Reception>,
}
/// A supplied rank and score row.
#[derive(Debug, Deserialize)]
pub struct DominantScore {
    /// Supplied name for this report section.
    pub name: String,
    /// Supplied category rank.
    pub rank: Integer,
    /// Supplied score in the category’s native units.
    pub score: f64,
    /// Supplied percentage, when available.
    pub percentage: Option<f64>,
}
/// Supplied dominant categories and selected winners.
#[derive(Debug, Deserialize)]
pub struct Dominants {
    /// Supplied strategy name for this report section.
    pub strategy_name: String,
    /// Supplied method for this report section.
    pub method: Option<String>,
    /// Supplied dominant planet for this report section.
    pub dominant_planet: Option<String>,
    /// Supplied dominant sign for this report section.
    pub dominant_sign: Option<String>,
    /// Supplied dominant element for this report section.
    pub dominant_element: Option<String>,
    /// Supplied dominant quality for this report section.
    pub dominant_quality: Option<String>,
    /// Supplied dominant house for this report section.
    pub dominant_house: Option<String>,
    /// Supplied planets for this report section.
    #[serde(default)]
    pub planets: Vec<DominantScore>,
    /// Supplied signs for this report section.
    #[serde(default)]
    pub signs: Vec<DominantScore>,
    /// Supplied elements for this report section.
    #[serde(default)]
    pub elements: Vec<DominantScore>,
    /// Supplied qualities for this report section.
    #[serde(default)]
    pub qualities: Vec<DominantScore>,
    /// Supplied houses for this report section.
    #[serde(default)]
    pub houses: Vec<DominantScore>,
    /// Supplied polarities for this report section.
    #[serde(default)]
    pub polarities: Vec<DominantScore>,
    /// Supplied hemispheres for this report section.
    #[serde(default)]
    pub hemispheres: Vec<DominantScore>,
    /// Supplied quadrants for this report section.
    #[serde(default)]
    pub quadrants: Vec<DominantScore>,
}
/// One supplied zodiacal releasing period.
#[derive(Debug, Deserialize)]
pub struct ReleasingPeriod {
    /// One-based releasing level.
    pub level: Integer,
    /// Supplied sign for this report section.
    pub sign: String,
    /// Supplied ruler for this report section.
    pub ruler: Option<String>,
    /// Supplied duration in years.
    pub years: f64,
    /// Supplied start for this report section.
    pub start: String,
    /// Supplied end for this report section.
    pub end: String,
    /// Supplied is angular for this report section.
    pub is_angular: bool,
    /// Supplied is loosing the bond for this report section.
    pub is_loosing_the_bond: bool,
}
/// Supplied releasing lot and period selections.
#[derive(Debug, Deserialize)]
pub struct Releasing {
    /// Supplied lot for this report section.
    pub lot: String,
    /// Supplied lot sign for this report section.
    pub lot_sign: String,
    /// Supplied lot longitude in degrees.
    pub lot_degree: f64,
    /// Supplied periods for this report section.
    #[serde(default)]
    pub periods: Vec<ReleasingPeriod>,
    /// Supplied current path for this report section.
    #[serde(default)]
    pub current_path: Vec<ReleasingPeriod>,
}
/// Optional eclipse labels already calculated by the caller.
#[derive(Debug, Deserialize)]
pub struct Eclipse {
    /// Supplied formatted date label.
    pub datestamp: Option<String>,
    /// Supplied kind for this report section.
    #[serde(rename = "type")]
    pub kind: Option<String>,
}
/// An already calculated event date label.
#[derive(Debug, Deserialize)]
pub struct Event {
    /// Supplied formatted date label.
    pub datestamp: Option<String>,
}
/// Already calculated phase endpoints.
#[derive(Debug, Deserialize)]
pub struct Window {
    /// Supplied last for this report section.
    pub last: Option<Event>,
    /// Supplied next for this report section.
    pub next: Option<Event>,
}
/// Already calculated major-phase windows.
#[derive(Debug, Deserialize)]
pub struct Upcoming {
    /// Supplied new moon for this report section.
    pub new_moon: Option<Window>,
    /// Supplied first quarter for this report section.
    pub first_quarter: Option<Window>,
    /// Supplied full moon for this report section.
    pub full_moon: Option<Window>,
    /// Supplied last quarter for this report section.
    pub last_quarter: Option<Window>,
}
/// Supplied lunar illumination measurements.
#[derive(Debug, Deserialize)]
pub struct Illumination {
    /// Supplied percentage, when available.
    pub percentage: Option<f64>,
    /// Illuminated fraction from zero to one.
    pub visible_fraction: Option<f64>,
    /// Phase angle in degrees.
    pub phase_angle: Option<f64>,
}
/// Optional detailed lunar measurements and phase windows.
#[derive(Debug, Deserialize)]
pub struct Details {
    /// Supplied illumination details for this report section.
    pub illumination_details: Option<Illumination>,
    /// Supplied upcoming phases for this report section.
    pub upcoming_phases: Option<Upcoming>,
}
/// Supplied luminary sign labels.
#[derive(Debug, Deserialize)]
pub struct Zodiac {
    /// Supplied sun sign for this report section.
    pub sun_sign: String,
    /// Supplied moon sign for this report section.
    pub moon_sign: String,
}
/// Supplied lunar summary fields consumed by the report.
#[derive(Debug, Deserialize)]
pub struct MoonSummary {
    /// Supplied phase name for this report section.
    pub phase_name: Option<String>,
    /// Supplied emoji for this report section.
    pub emoji: Option<String>,
    /// Supplied major phase for this report section.
    pub major_phase: Option<String>,
    /// Supplied stage for this report section.
    pub stage: Option<String>,
    /// Supplied illumination for this report section.
    pub illumination: Option<String>,
    /// Supplied lunar age in whole days.
    pub age_days: Option<Integer>,
    /// Supplied lunar age in fractional days.
    pub age_days_precise: Option<f64>,
    /// Supplied lunar cycle for this report section.
    pub lunar_cycle: Option<String>,
    /// Supplied zodiac for this report section.
    pub zodiac: Option<Zodiac>,
    /// Supplied detailed for this report section.
    pub detailed: Option<Details>,
    /// Supplied next lunar eclipse for this report section.
    pub next_lunar_eclipse: Option<Eclipse>,
}
/// Supplied solar horizontal angles, in degrees.
#[derive(Debug, Deserialize)]
pub struct SunPosition {
    /// Altitude in degrees.
    pub altitude: Option<f64>,
    /// Azimuth in degrees.
    pub azimuth: Option<f64>,
}
/// Local clock components consumed by the report, without a timezone service.
#[derive(Debug)]
pub struct Clock {
    /// Local hour from zero to twenty-three.
    pub hour: u32,
    /// Local minute from zero to fifty-nine.
    pub minute: u32,
}
impl<'de> Deserialize<'de> for Clock {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use chrono::Timelike;
        crate::foundation::time::deserialize_aware_model_datetime(deserializer).map(|instant| {
            Self {
                hour: instant.hour(),
                minute: instant.minute(),
            }
        })
    }
}
/// Supplied solar clock times, duration and eclipse labels.
#[derive(Debug, Deserialize)]
pub struct Sun {
    /// Supplied sunrise for this report section.
    pub sunrise: Option<Clock>,
    /// Supplied sunset for this report section.
    pub sunset: Option<Clock>,
    /// Supplied solar noon for this report section.
    pub solar_noon: Option<Clock>,
    /// Supplied signed daylight duration.
    #[serde(default, with = "crate::foundation::utilities::iso_duration_opt")]
    pub day_length: Option<chrono::Duration>,
    /// Supplied position for this report section.
    pub position: Option<SunPosition>,
    /// Supplied next solar eclipse for this report section.
    pub next_solar_eclipse: Option<Eclipse>,
}
/// Supplied formatted location labels.
#[derive(Debug, Deserialize)]
pub struct Location {
    /// Supplied latitude for this report section.
    pub latitude: Option<String>,
    /// Supplied longitude for this report section.
    pub longitude: Option<String>,
    /// Supplied using default location for this report section.
    pub using_default_location: Option<bool>,
}
/// Complete consumed Moon overview presentation data.
#[derive(Debug, Deserialize)]
pub struct Moon {
    /// Supplied formatted date label.
    pub datestamp: String,
    /// Supplied moon for this report section.
    pub moon: MoonSummary,
    /// Supplied sun for this report section.
    pub sun: Option<Sun>,
    /// Supplied location for this report section.
    pub location: Option<Location>,
}

/// Consumed standalone report data, with no calculation or language-object policy.
#[derive(Debug)]
#[allow(
    clippy::large_enum_variant,
    reason = "Preserves the public inline report payload variants without adding a per-report allocation."
)]
pub enum Technique {
    /// Moon presentation data.
    Moon(Moon),
    /// Profections presentation data.
    Profections(Profections),
    /// Firdaria presentation data.
    Firdaria(Firdaria),
    /// Horary presentation data.
    Horary(Horary),
    /// Receptions presentation data.
    Receptions(Receptions),
    /// Dominants presentation data.
    Dominants(Dominants),
    /// Releasing presentation data.
    Releasing(Releasing),
}
