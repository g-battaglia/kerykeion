//! Typed native ingress after Python-compatible civil/default resolution.
//!
//! This is not the public Python validator. It accepts a complete request from
//! the facade and refuses unknown fields rather than silently dropping options.

use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::subjects::subject::BirthData;
use serde::Deserialize;

/// Complete input for the private native subject entry point.
///
/// Python resolves its own datetime/zoneinfo semantics before conversion. Date
/// and location fields cannot be omitted here. Option defaults below describe
/// only this private protocol, never the public factory signature/defaults.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SubjectInput {
    /// User label.
    name: String,
    /// Astronomical civil year.
    year: i32,
    /// Month 1–12.
    month: i32,
    /// Day in the selected calendar.
    day: i32,
    /// Local hour 0–23.
    hour: i32,
    /// Local minute 0–59.
    minute: i32,
    /// Whole seconds 0–59, already resolved from optional Python input.
    seconds: u8,
    /// Resolved city label.
    city: String,
    /// Resolved nation label.
    nation: String,
    /// East longitude in degrees.
    lng: f64,
    /// North latitude in degrees.
    lat: f64,
    /// Caller-owned timezone label, not re-resolved by Rust.
    tz_str: String,
    /// Observer height in meters.
    altitude: Option<f64>,
    /// Zodiac mode, with public Python normalization already performed.
    zodiac_type: ZodiacType,
    /// Optional sidereal rotation.
    sidereal_mode: Option<SiderealMode>,
    /// Source-spelled house system.
    houses_system_identifier: HouseSystem,
    /// Source-spelled observer perspective.
    perspective_type: Perspective,
    /// Optional USER reference Julian day.
    custom_ayanamsa_t0: Option<f64>,
    /// Optional USER rotation in degrees at the reference day.
    custom_ayanamsa_ayan_t0: Option<f64>,
    /// Resolved regular point selection.
    active_points: Option<Vec<AstrologicalPoint>>,
    /// Separate fixed-star selection.
    active_fixed_stars: Option<Vec<String>>,
    /// Lunar phase enrichment.
    calculate_lunar_phase: bool,
    /// Essential dignities enrichment.
    calculate_dignities: bool,
    /// Nakshatra enrichment.
    calculate_nakshatra: bool,
    /// Non-sidereal nakshatra rotation.
    nakshatra_ayanamsa: Option<SiderealMode>,
    /// Diurnal-sector enrichment.
    calculate_gauquelin: bool,
    /// Nutation/obliquity enrichment.
    calculate_nutation: bool,
    /// Horizon projection enrichment.
    calculate_local_space: bool,
}

impl From<SubjectInput> for BirthData {
    /// Transfer resolved native input without JSON, clock reads or network IO.
    fn from(input: SubjectInput) -> Self {
        Self {
            name: input.name,
            year: Some(input.year),
            month: Some(input.month),
            day: Some(input.day),
            hour: Some(input.hour),
            minute: Some(input.minute),
            seconds: input.seconds,
            city: Some(input.city),
            nation: Some(input.nation),
            lng: Some(input.lng),
            lat: Some(input.lat),
            tz_str: Some(input.tz_str),
            altitude: input.altitude,
            zodiac_type: input.zodiac_type,
            sidereal_mode: input.sidereal_mode,
            houses_system: input.houses_system_identifier,
            perspective_type: input.perspective_type,
            custom_ayanamsa_t0: input.custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0: input.custom_ayanamsa_ayan_t0,
            active_points: input.active_points,
            active_fixed_stars: input.active_fixed_stars,
            calculate_lunar_phase: input.calculate_lunar_phase,
            calculate_dignities: input.calculate_dignities,
            calculate_nakshatra: input.calculate_nakshatra,
            nakshatra_ayanamsa: input.nakshatra_ayanamsa,
            calculate_gauquelin: input.calculate_gauquelin,
            calculate_nutation: input.calculate_nutation,
            calculate_local_space: input.calculate_local_space,
            ..Self::default()
        }
    }
}
