//! Moon-phase overview: illumination, surrounding phases, Sun times, eclipses.
//!
//! Sources at the pinned source: `moon_phase_details/factory.py`
//! (`MoonPhaseDetailsFactory` with `_get_utc_datetime`,
//! `_compute_major_phase_name`, `_create_event_moment`,
//! `_build_major_phase_window`, `_build_upcoming_phases`,
//! `_resolve_civil_midnight`, `_local_civil_day_window`,
//! `_next_local_midnight`, `_compute_moon_times`, `_compute_sun_times`,
//! `_compute_sun_position`, `_compute_next_solar_eclipse`,
//! `_compute_next_lunar_eclipse`, `_compute_lunar_phase_metrics`,
//! `_build_moon_zodiac_info`) and `moon_phase_details/utils.py`
//! (`safe_parse_iso_datetime`, `describe_solar_eclipse_type`,
//! `describe_lunar_eclipse_type`, `compute_lunar_phase_jd`,
//! `greenwich_mean_sidereal_time`, `equatorial_to_horizontal`,
//! `compute_sun_position`, `compute_sun_rise_set_ephe`,
//! `compute_sun_transit_ephe`, `compute_rise_set_ephe` +
//! `compute_next_solar/lunar_eclipse_jd`), plus the phase vocabulary of
//! `utilities/core.py` (`lunar_major_phase_from_degrees`,
//! `lunar_stage_from_degrees`, `SYNODIC_MONTH_DAYS`) and the civil-time
//! helpers (`datetime_to_julian`, `julian_to_datetime`).
//!
//! Compared to the subject's `LunarPhase` summary, this factory produces a
//! richer UI-oriented overview: normalized phase metrics, the precise
//! last/next occurrences of the four major phases, the next global solar and
//! lunar eclipses, sunrise/sunset/solar-noon/day-length for the subject's
//! civil day, moonrise/moonset for that day, the apparent Sun position and a
//! Sun/Moon sign snapshot.
//!
//! Backend boundary: the phase solver reuses
//! [`crate::sky::lunations::compute_lunar_phase_jd`] over the tropical Sun–Moon
//! pair (the source solver hard-codes its flags even inside a sidereal
//! session); horizon events and transits go through
//! [`crate::backend::RiseSetService`], eclipse searches through
//! [`crate::backend::EclipseSearchService`], and the Sun's equatorial
//! coordinates/distance through [`crate::backend::EquatorialService`] /
//! [`crate::backend::PositionService`]. The Greenwich sidereal time and the
//! equatorial-to-horizontal projection are pure closed-form mathematics
//! ported from the source utils. Every backend failure degrades to an absent
//! field at the existing helper boundaries. Timezone construction failures omit
//! horizon fields; an unparseable clock or post-load civil projection failure
//! propagates through the existing checked error categories.
//!
//! Units: angles in decimal degrees, distances in kilometers for the Sun
//! position display, Julian Days on the UT scale, Unix timestamps truncated
//! toward zero (like the source `int(...)`).
//!
//! Owned JSON models reuse shared non-strict admission for ordinary numeric
//! fields, with checked finite-float and signed-i64 capacity limits. Optional
//! nulls remain absent; strings, literals, required fields and datetime/duration
//! readers retain their own declaration rules. No scalar admission calculates
//! or fills an astronomical observation.

/// Admitted stored overview fields, independent of lunar factory calculation.
mod stored;
pub use stored::StoredMoonOverviewDocument;

/// Civil boundaries and local offsets for one horizon search.
mod civil_day;
mod input_datetime;

use self::civil_day::CivilDay;
use chrono::{DateTime, Datelike, FixedOffset, Timelike, Utc};
use serde::{Deserialize, Serialize};

use crate::backend::{
    EclipseSearchService, EquatorialRequest, EquatorialService, LunarEclipseKind, PositionRequest,
    PositionService, RiseSetEvents, RiseSetService, SolarEclipseKind,
};
use crate::configuration::settings::BodyId;
#[cfg(test)]
use crate::foundation::angles::julian_day_from_utc;
use crate::foundation::angles::{lunar_major_phase_from_degrees, lunar_stage_from_degrees};
use crate::foundation::enums::{Sign, ZodiacType};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::host_timezone::HostTimezonePaths;
use crate::foundation::models::Subject;
use crate::foundation::numbers::round_half_even;
use crate::foundation::points::{
    AstrologicalPoint, LunarPhaseEmoji, LunarPhaseName, LunarPhaseStage,
};
use crate::foundation::systems::Perspective;
use crate::sky::lunations::BackendSunMoon;
#[cfg(test)]
use crate::sky::void_of_course::julian_day_to_utc;

/// Mean synodic month (lunation period) in days.
///
/// Average New-Moon-to-New-Moon time from Chapront ELP 2000-82B; actual
/// lunations vary (~29.27–29.83 days). Same value the lunation solver cites.
pub const SYNODIC_MONTH_DAYS: f64 = 29.530588853;

/// Astronomical Unit in kilometers (IAU 2012 nominal value, exact).
///
/// Same value the source falls back to when the backend exposes no `AUNIT`;
/// used here as the single definition on the Rust side of the boundary (no
/// vendor math crosses it — the adapter feeds AU distances, this constant
/// converts them).
pub const ASTRONOMICAL_UNIT_KM: f64 = 149_597_870.7;

/// Declared lunar fields consumed by the overview, independent of unused point data.
#[derive(Clone, Debug, Deserialize)]
pub struct MoonPhaseLunarInput {
    /// Stored Sun–Moon elongation, in degrees.
    pub degrees_between_s_m: f64,
    /// Stored public phase name, without recalculation.
    pub moon_phase_name: LunarPhaseName,
    /// Stored public phase emoji.
    pub moon_emoji: LunarPhaseEmoji,
}
/// The public sign declaration consumed from a luminary point.
#[derive(Clone, Debug, Deserialize)]
pub struct MoonPhasePointInput {
    /// Stored zodiac sign, preserving the caller's chart frame.
    pub sign: Sign,
}
/// Owned fields actually consumed by the Moon overview calculation.
/// Location absence omits horizon/position data without inventing coordinates;
/// the parsed ISO clock remains authoritative over an unused stored Julian Day.
#[derive(Clone, Debug, Deserialize)]
pub struct MoonPhaseInput {
    /// Preferred UTC ISO clock; an empty value selects the local clock.
    pub iso_formatted_utc_datetime: Option<String>,
    /// Local ISO fallback, including its declared numeric offset.
    pub iso_formatted_local_datetime: Option<String>,
    /// Observer north latitude in degrees, when available.
    pub lat: Option<f64>,
    /// Observer east longitude in degrees, when available.
    pub lng: Option<f64>,
    /// Civil timezone key for horizon windows.
    pub tz_str: Option<String>,
    /// Stored phase labels and elongation, when calculated by the subject.
    pub lunar_phase: Option<MoonPhaseLunarInput>,
    /// Stored Sun sign, when that point is present.
    pub sun: Option<MoonPhasePointInput>,
    /// Stored Moon sign, when that point is present.
    pub moon: Option<MoonPhasePointInput>,
}
impl From<&Subject> for MoonPhaseInput {
    fn from(subject: &Subject) -> Self {
        Self {
            iso_formatted_utc_datetime: Some(subject.iso_formatted_utc_datetime.clone()),
            iso_formatted_local_datetime: Some(subject.iso_formatted_local_datetime.clone()),
            lat: Some(subject.lat),
            lng: Some(subject.lng),
            tz_str: Some(subject.tz_str.clone()),
            lunar_phase: subject
                .lunar_phase
                .as_ref()
                .map(|phase| MoonPhaseLunarInput {
                    degrees_between_s_m: phase.degrees_between_s_m,
                    moon_phase_name: phase.moon_phase_name,
                    moon_emoji: phase.moon_emoji,
                }),
            sun: subject
                .sun
                .as_ref()
                .map(|point| MoonPhasePointInput { sign: point.sign }),
            moon: subject
                .moon
                .as_ref()
                .map(|point| MoonPhasePointInput { sign: point.sign }),
        }
    }
}
/// Calendar, host timezone and public physical constants captured once at entry.
pub struct MoonPhaseServices<'a> {
    /// Civil calendar used to seed searches and convert event days to UTC dates.
    pub calendar: &'a dyn crate::techniques::progressions::ProgressionCalendar,
    /// Explicit host database search paths; the calculation does not read Python.
    pub paths: &'a HostTimezonePaths,
    /// Mean synodic month used only when no previous New Moon is available.
    pub synodic_month_days: f64,
    /// Tropical Sun/Moon longitudes from the same captured provider.
    pub phases: Option<&'a dyn crate::sky::lunations::LunationEphemeris>,
    /// Typed apparent solar-position service; no provenance is invented for callbacks.
    #[allow(
        clippy::type_complexity,
        reason = "The public service field preserves its typed optional-result callback signature."
    )]
    pub solar_position: Option<&'a dyn Fn(f64, f64, f64) -> Result<Option<MoonPhaseSunPosition>>>,
}
/// Default calendar for overview callers without a calendar callback.
struct NativeCalendar;

/// Use the native backend's civil calendar in both conversion directions.
impl crate::techniques::progressions::ProgressionCalendar for NativeCalendar {
    /// Convert civil fields and decimal hours to a Julian Day.
    fn julday(&self, y: i32, m: u8, d: u8, h: f64, g: bool) -> Result<f64> {
        crate::backend::calendar::julday(y, m, d, h, if g { "gregorian" } else { "julian" })
    }
    /// Recover civil fields and decimal hours from a Julian Day.
    fn revjul(&self, jd: f64, g: bool) -> Result<(i32, u8, u8, f64)> {
        crate::backend::calendar::revjul(jd, if g { "gregorian" } else { "julian" })
    }
}
impl MoonPhaseServices<'_> {
    /// The standard civil-calendar adapter used by the Moon overview.
    ///
    /// Calendar conversion is independent of the ephemeris service. Callers
    /// supplying their own Rust calendar can still use the `calendar` field.
    pub fn civil_calendar() -> &'static dyn crate::techniques::progressions::ProgressionCalendar {
        &NativeCalendar
    }

    /// Resolve one horizon search using the captured paths and calendar.
    fn civil_day(
        &self,
        subject: &MoonPhaseInput,
        instant: DateTime<Utc>,
    ) -> Result<Option<CivilDay>> {
        let key = subject.tz_str.as_deref().unwrap_or("");
        CivilDay::open(key, instant, self.paths, self.calendar)
    }

    /// Convert an event Julian Day to its UTC instant with the captured calendar.
    fn utc(&self, jd: f64) -> Result<DateTime<Utc>> {
        crate::foundation::calendar_utilities::julian_datetime_with_calendar(self.calendar, jd)
            .map(|moment| moment.and_utc())
    }
}

/// Session boundaries around groups of Moon overview service calls.
///
/// A transport can provide its existing configuration and cleanup scope
/// while Core retains the calculation, helper grouping and output order.
pub trait MoonPhaseSessions {
    /// Run one group with the provider's session setup and cleanup.
    ///
    /// # Errors
    /// Propagates setup, operation and cleanup failures from the provider.
    fn run<T>(&self, operation: impl FnOnce() -> Result<T>) -> Result<T>;

    /// Read moonrise and moonset through the provider's horizon scope.
    ///
    /// # Errors
    /// Preserves unhandled provider failures. Expected horizon outages
    /// produce absence.
    fn moon_horizon(
        &self,
        operation: impl FnOnce() -> Result<RiseSetEvents>,
    ) -> Result<Option<RiseSetEvents>> {
        optional_service(self.run(operation))
    }

    /// Search one side of a phase window within the active session.
    ///
    /// # Errors
    /// Propagates unhandled provider failures. Expected search failures
    /// produce absence.
    fn phase_search(
        &self,
        ephemeris: &dyn crate::sky::lunations::LunationEphemeris,
        jd: f64,
        angle: f64,
        forward: bool,
    ) -> Result<Option<f64>> {
        solve_phase(ephemeris, jd, angle, forward)
    }
}

struct DirectMoonPhaseSessions;

impl MoonPhaseSessions for DirectMoonPhaseSessions {
    fn run<T>(&self, operation: impl FnOnce() -> Result<T>) -> Result<T> {
        operation()
    }
}
// ---------------------------------------------------------------------------
// Output models (field order mirrors the source models)
// ---------------------------------------------------------------------------

/// Apparent solar position at the chart moment.
///
/// Source: `MoonPhaseSunPositionModel` (`altitude`, `azimuth`, `distance`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseSunPosition {
    /// Sun altitude above the horizon, degrees.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub altitude: Option<f64>,
    /// Sun azimuth, degrees.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub azimuth: Option<f64>,
    /// Earth–Sun distance, kilometers.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub distance: Option<f64>,
}

/// Next global solar eclipse after the chart moment.
///
/// Source: `MoonPhaseSolarEclipseModel` (`timestamp`, `datestamp`, `type`,
/// `visibility_regions` — always `None` from this factory).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseSolarEclipse {
    /// Unix timestamp (truncated seconds, UTC) of maximum eclipse.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub timestamp: Option<i64>,
    /// RFC-2822-like UTC datestamp of maximum eclipse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub datestamp: Option<String>,
    /// Human-readable eclipse type (e.g. `"Total Solar Eclipse"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "type")]
    pub eclipse_type: Option<String>,
    /// Visibility regions (never populated by this factory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility_regions: Option<String>,
}

/// Next global lunar eclipse after the chart moment.
///
/// Source: `MoonPhaseEclipseModel` (same four fields as the solar model).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseLunarEclipse {
    /// Unix timestamp (truncated seconds, UTC) of maximum eclipse.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub timestamp: Option<i64>,
    /// RFC-2822-like UTC datestamp of maximum eclipse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub datestamp: Option<String>,
    /// Human-readable eclipse type (e.g. `"Total Lunar Eclipse"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "type")]
    pub eclipse_type: Option<String>,
    /// Visibility regions (never populated by this factory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility_regions: Option<String>,
}

/// Sun information block for the subject's civil day.
///
/// Source: `MoonPhaseSunInfoModel`. `sunrise`/`sunset`/`solar_noon` are
/// timezone-aware datetimes in the subject's local zone; `day_length` is the
/// UTC sunrise→sunset `timedelta`, serialized as an ISO-8601 duration string.
/// During polar day/night the pair is absent while the transit can still be
/// present.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseSunInfo {
    /// Local sunrise, `None` on polar day/night or backend failure.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "input_datetime::deserialize_optional"
    )]
    pub sunrise: Option<DateTime<FixedOffset>>,
    /// Local sunset, `None` on polar day/night or backend failure.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "input_datetime::deserialize_optional"
    )]
    pub sunset: Option<DateTime<FixedOffset>>,
    /// Local upper-meridian transit (true solar noon, not the pair
    /// midpoint), `None` when the backend produces none.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "input_datetime::deserialize_optional"
    )]
    pub solar_noon: Option<DateTime<FixedOffset>>,
    /// Sunrise→sunset duration, `None` without the full pair.
    ///
    /// Source `timedelta`, serialized as an ISO-8601 duration string via
    /// [`crate::foundation::utilities::iso_duration_opt`] (plain seconds also accepted
    /// on input, as the pin does).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(with = "crate::foundation::utilities::iso_duration_opt")]
    pub day_length: Option<chrono::Duration>,
    /// Apparent solar position, `None` when unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<MoonPhaseSunPosition>,
    /// Next global solar eclipse, `None` when the search finds none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_solar_eclipse: Option<MoonPhaseSolarEclipse>,
}

/// Sun/Moon zodiac-sign snapshot.
///
/// Source: `MoonPhaseZodiacModel` (`sun_sign`, `moon_sign`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseZodiac {
    /// Zodiac sign of the Sun.
    pub sun_sign: Sign,
    /// Zodiac sign of the Moon.
    pub moon_sign: Sign,
}

/// Generic last/next lunar-event moment.
///
/// Source: `MoonPhaseEventMomentModel` (`timestamp`, `datestamp`,
/// `days_ago`/`days_ahead`, `name`, `description` — the last two are never
/// populated by this factory).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseEventMoment {
    /// Unix timestamp (truncated seconds, UTC) of the event.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub timestamp: Option<i64>,
    /// RFC-2822-like UTC datestamp of the event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub datestamp: Option<String>,
    /// Whole days from the event to the chart moment (past events).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub days_ago: Option<i64>,
    /// Whole days from the chart moment to the event (future events).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub days_ahead: Option<i64>,
    /// Event name (never populated by this factory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Event description (never populated by this factory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Last/next occurrence window of one major lunar phase.
///
/// Source: `MoonPhaseMajorPhaseWindowModel` (`last`, `next` — both `None`
/// when the solver fails on either side).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseMajorPhaseWindow {
    /// Most recent occurrence at or before the chart moment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<MoonPhaseEventMoment>,
    /// Next occurrence after the chart moment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<MoonPhaseEventMoment>,
}

/// Surrounding major lunar phases.
///
/// Source: `MoonPhaseUpcomingPhasesModel` (`new_moon`, `first_quarter`,
/// `full_moon`, `last_quarter`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseUpcomingPhases {
    /// Last/next New Moon window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_moon: Option<MoonPhaseMajorPhaseWindow>,
    /// Last/next First Quarter window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_quarter: Option<MoonPhaseMajorPhaseWindow>,
    /// Last/next Full Moon window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full_moon: Option<MoonPhaseMajorPhaseWindow>,
    /// Last/next Last Quarter window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_quarter: Option<MoonPhaseMajorPhaseWindow>,
}

/// Numeric illumination details.
///
/// Source: `MoonPhaseIlluminationDetailsModel`. `phase_angle` holds the
/// Sun–Moon elongation (~0° at New Moon, ~180° at Full Moon), not the
/// astronomical phase angle; `percentage` is whole-valued but floats at
/// runtime (the source annotation is `Optional[float]` and pydantic keeps
/// the float shape, e.g. `59.0`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseIlluminationDetails {
    /// Illuminated percent, 0–100 (whole-valued float).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub percentage: Option<f64>,
    /// Illuminated fraction, 0.0–1.0.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub visible_fraction: Option<f64>,
    /// Sun–Moon elongation, degrees.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub phase_angle: Option<f64>,
}

/// Apparent lunar position details (never populated by this factory).
///
/// Source: `MoonPhaseMoonPositionModel`. Kept for serialization parity; the
/// factory always leaves `detailed.position` empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseMoonPosition {
    /// Moon altitude above the horizon, degrees.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub altitude: Option<f64>,
    /// Moon azimuth, degrees.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub azimuth: Option<f64>,
    /// Earth–Moon distance, kilometers.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub distance: Option<f64>,
    /// Parallactic angle, degrees.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub parallactic_angle: Option<f64>,
    /// Phase angle Sun–Moon, degrees.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub phase_angle: Option<f64>,
}

/// Recommended observing equipment for the current lunar phase (never
/// populated by this factory).
///
/// Source: `MoonPhaseViewingEquipmentModel` (`filters`, `telescope`,
/// `best_magnification`, in that order). Kept for serialization parity: the
/// factory always leaves `viewing_conditions.recommended_equipment` empty, so
/// this struct only surfaces when a caller builds the model by hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseViewingEquipment {
    /// Recommended optical filters label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filters: Option<String>,
    /// Recommended telescope label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub telescope: Option<String>,
    /// Recommended magnification label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub best_magnification: Option<String>,
}

/// Qualitative viewing conditions and equipment recommendations (never
/// populated by this factory).
///
/// Source: `MoonPhaseViewingConditionsModel` (`phase_quality`,
/// `recommended_equipment`, in that order). Kept for serialization parity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseViewingConditions {
    /// Phase quality label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase_quality: Option<String>,
    /// Recommended equipment block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_equipment: Option<MoonPhaseViewingEquipment>,
}

/// Qualitative visibility block (never populated by this factory).
///
/// Source: `MoonPhaseVisibilityModel` (`visible_hours`, `best_viewing_time`,
/// `visibility_rating`, `illumination`, `viewing_conditions`, in that
/// order). Kept for serialization parity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseVisibility {
    /// Visible hours.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub visible_hours: Option<f64>,
    /// Best viewing time label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub best_viewing_time: Option<String>,
    /// Visibility rating label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility_rating: Option<String>,
    /// Illumination label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub illumination: Option<String>,
    /// Viewing conditions and equipment recommendations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewing_conditions: Option<MoonPhaseViewingConditions>,
}

/// Detailed Moon block.
///
/// Source: `MoonPhaseMoonDetailedModel` (`position`, `visibility` — always
/// empty from this factory — plus `upcoming_phases` and
/// `illumination_details`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseMoonDetailed {
    /// Apparent lunar position (always `None` from this factory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<MoonPhaseMoonPosition>,
    /// Visibility block (always `None` from this factory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<MoonPhaseVisibility>,
    /// Surrounding major phases.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upcoming_phases: Option<MoonPhaseUpcomingPhases>,
    /// Numeric illumination details.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub illumination_details: Option<MoonPhaseIlluminationDetails>,
}

/// Suggested optimal viewing window for the Moon (never populated by this
/// factory).
///
/// Source: `MoonPhaseOptimalViewingPeriodModel` (`start_time`, `end_time`,
/// `duration_hours`, `viewing_quality`, `recommendations`, in that order).
/// Kept for serialization parity: the factory always leaves
/// `events.optimal_viewing_period` empty, so this struct only surfaces when a
/// caller builds the model by hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseOptimalViewingPeriod {
    /// Suggested window start label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
    /// Suggested window end label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
    /// Suggested window duration in hours.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub duration_hours: Option<f64>,
    /// Viewing quality label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewing_quality: Option<String>,
    /// Free-text recommendations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommendations: Option<Vec<String>>,
}

/// Event-style lunar block (never populated by this factory).
///
/// Source: `MoonPhaseEventsModel` (`moonrise_visible`, `moonset_visible`,
/// `optimal_viewing_period`, in that order). Kept for serialization parity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseEvents {
    /// Whether moonrise is visible.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub moonrise_visible: Option<bool>,
    /// Whether moonset is visible.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub moonset_visible: Option<bool>,
    /// Suggested optimal viewing window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optimal_viewing_period: Option<MoonPhaseOptimalViewingPeriod>,
}

/// High-level Moon summary.
///
/// Source: `MoonPhaseMoonSummaryModel`. Note the deliberate asymmetry with
/// the Sun block: `moonrise`/`moonset` are pre-formatted local ISO-8601
/// strings (web-API shape), while the Sun's instants are native datetimes;
/// `moonrise_timestamp`/`moonset_timestamp` carry the same instants as Unix
/// seconds for consumers that need an instant rather than a rendering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseMoonSummary {
    /// Lunation fraction, 0.0–1.0 (`degrees_between_s_m / 360`).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub phase: Option<f64>,
    /// Phase name from the event-centered windows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase_name: Option<LunarPhaseName>,
    /// Nearest major phase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub major_phase: Option<LunarPhaseName>,
    /// Waxing before the opposition, waning after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<LunarPhaseStage>,
    /// Illumination percent label (e.g. `"73%"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub illumination: Option<String>,
    /// Lunar age in whole days (bankers-rounded).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub age_days: Option<i64>,
    /// Lunar age in days since the last New Moon, unrounded.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub age_days_precise: Option<f64>,
    /// Lunation-cycle percent label at 3 decimals (e.g. `"12.346%"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lunar_cycle: Option<String>,
    /// Phase glyph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<LunarPhaseEmoji>,
    /// Sun/Moon sign snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zodiac: Option<MoonPhaseZodiac>,
    /// Local-ISO moonrise for the civil day, `None` on days with none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moonrise: Option<String>,
    /// Unix timestamp of the same instant as `moonrise`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub moonrise_timestamp: Option<i64>,
    /// Local-ISO moonset for the civil day, `None` on days with none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moonset: Option<String>,
    /// Unix timestamp of the same instant as `moonset`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub moonset_timestamp: Option<i64>,
    /// Next global lunar eclipse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_lunar_eclipse: Option<MoonPhaseLunarEclipse>,
    /// Detailed Moon block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detailed: Option<MoonPhaseMoonDetailed>,
    /// Event-style block (always `None` from this factory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<MoonPhaseEvents>,
}

/// Location metadata.
///
/// Source: `MoonPhaseLocationModel`. Latitude/longitude render like the
/// source `f"{lat}"` (integral values keep their `.0`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseLocation {
    /// Latitude rendering, `None` without coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latitude: Option<String>,
    /// Longitude rendering, `None` without coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub longitude: Option<String>,
    /// Caller-supplied plain integer metadata; factory settings remain i32.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub precision: Option<i64>,
    /// Whether the location comes from a default configuration.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub using_default_location: Option<bool>,
    /// Location note (never populated by this factory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Top-level lunar-phase context.
///
/// Source: `MoonPhaseOverviewModel` (`timestamp`, `datestamp`, `sun`,
/// `moon`, `location`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoonPhaseOverview {
    /// Unix timestamp (truncated seconds, UTC) of the chart moment.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub timestamp: i64,
    /// RFC-2822-like UTC datestamp of the chart moment.
    pub datestamp: String,
    /// Sun information block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sun: Option<MoonPhaseSunInfo>,
    /// Moon summary block.
    pub moon: MoonPhaseMoonSummary,
    /// Location metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<MoonPhaseLocation>,
}

// ---------------------------------------------------------------------------
// Pure astronomical helpers (source `moon_phase_details/utils.py`)
// ---------------------------------------------------------------------------

/// Greenwich Mean Sidereal Time in hours for a Julian Day (UT).
///
/// `T = (jd − 2451545.0) / 36525`; `GMST = (280.46061837 +
/// 360.98564736629 · (jd − 2451545.0) + 0.000387933 · T² − T³ / 38710000) / 15`
/// reduced to [0, 24). The square and cube are obtained from the same native
/// float-power primitive, in that order; coefficients and arithmetic stages
/// retain the original closed-form expression.
///
/// # Errors
///
/// A native power range failure retains ordinary OverflowError metadata and its
/// original integer/text arguments; other host math failures retain ValueError.
/// An unimplemented native platform remains an explicit capability error. No
/// date clamp, backend read or generic finite-input rejection is introduced.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::sky::moon_phase::greenwich_mean_sidereal_time;
///
/// // J2000.0: the defining constant over 15.
/// # fn main() -> kerykeion_core::Result<()> {
/// assert!((greenwich_mean_sidereal_time(2451545.0)? - 280.46061837 / 15.0).abs() < 1e-9);
/// # Ok(())
/// # }
/// ```
pub fn greenwich_mean_sidereal_time(jd_ut: f64) -> Result<f64> {
    let days = jd_ut - 2_451_545.0;
    let t = days / 36_525.0;
    let linear = 280.46061837 + 360.98564736629 * days;
    let square = sidereal_polynomial_power(t, 2.0)?;
    let quadratic = linear + 0.000387933 * square;
    let cube = sidereal_polynomial_power(t, 3.0)?;
    let gmst_deg = quadratic - cube / 38_710_000.0;
    Ok(gmst_deg.rem_euclid(360.0) / 15.0)
}

/// Raise the Julian-century offset to an integer power used in the sidereal
/// polynomial. An infinite result for a finite offset reports numeric overflow.
/// Preserve the sign of odd powers and ordinary IEEE results for nonfinite input.
fn sidereal_polynomial_power(offset: f64, exponent: f64) -> Result<f64> {
    if offset.is_nan() {
        return Ok(offset);
    }
    let magnitude = offset.abs();
    let power = magnitude.powf(exponent);
    if power.is_infinite() && offset.is_finite() {
        return Err(KerykeionError::NumericalOverflow(format!(
            "Julian-century offset {offset} raised to power {exponent} exceeds the finite f64 range"
        )));
    }
    Ok(if exponent == 3.0 && offset.is_sign_negative() {
        -power
    } else {
        power
    })
}

/// Convert equatorial coordinates to horizontal coordinates.
///
/// Standard spherical-trigonometry projection for an observer at
/// (`latitude`, `longitude`): hour angle from the local sidereal time,
/// altitude from the sine rule (clamped against numerical noise), azimuth
/// from `atan2` with 0° = North growing eastward. At the zenith/nadir
/// (`|cos(alt)| < 1e-9`) the azimuth is undefined and reported as 0. Angles
/// are degrees and the date is a UT Julian day; this pure operation imposes no
/// physical observer range. The shared GMST power error propagates unchanged;
/// no backend calculation, projection fallback or date clamp is performed.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::sky::moon_phase::{equatorial_to_horizontal, greenwich_mean_sidereal_time};
///
/// // Body on the meridian south of the zenith: altitude 65°, due south.
/// # fn main() -> kerykeion_core::Result<()> {
/// let jd = 2460000.5;
/// let lst_hours = (greenwich_mean_sidereal_time(jd)? + 12.5 / 15.0) % 24.0;
/// let (alt, az) = equatorial_to_horizontal(lst_hours * 15.0, 20.0, jd, 45.0, 12.5)?;
/// assert!((alt - 65.0).abs() < 1e-9);
/// assert!((az - 180.0).abs() < 1e-9);
/// # Ok(())
/// # }
/// ```
pub fn equatorial_to_horizontal(
    ra_deg: f64,
    dec_deg: f64,
    jd_ut: f64,
    latitude: f64,
    longitude: f64,
) -> Result<(f64, f64)> {
    let ra_hours = ra_deg / 15.0;
    let dec_rad = dec_deg.to_radians();
    let lat_rad = latitude.to_radians();
    let lst_hours = (greenwich_mean_sidereal_time(jd_ut)? + longitude / 15.0).rem_euclid(24.0);
    let mut hour_angle_hours = (lst_hours - ra_hours).rem_euclid(24.0);
    if hour_angle_hours > 12.0 {
        hour_angle_hours -= 24.0;
    }
    let hour_angle_rad = (hour_angle_hours * 15.0).to_radians();
    let sin_alt =
        dec_rad.sin() * lat_rad.sin() + dec_rad.cos() * lat_rad.cos() * hour_angle_rad.cos();
    let alt_rad = sin_alt.clamp(-1.0, 1.0).asin();
    let alt_deg = alt_rad.to_degrees();
    let cos_alt = alt_rad.cos();
    if cos_alt.abs() < 1e-9 {
        return Ok((alt_deg, 0.0));
    }
    let sin_az = -dec_rad.cos() * hour_angle_rad.sin() / cos_alt;
    let cos_az = (dec_rad.sin() - alt_rad.sin() * lat_rad.sin()) / (cos_alt * lat_rad.cos());
    let az_deg = (sin_az.atan2(cos_az).to_degrees() + 360.0).rem_euclid(360.0);
    Ok((alt_deg, az_deg))
}

/// Apparent Sun position from its equatorial coordinates and AU distance.
///
/// Returns `(altitude_deg, azimuth_deg, distance_km)`; the distance is the
/// AU value times [`ASTRONOMICAL_UNIT_KM`]. RA/declination and observer angles
/// are degrees, and the date is a UT Julian day. The shared projection's native
/// GMST power errors propagate before distance conversion; no position service,
/// observer validation or nonfinite fallback is added.
pub fn sun_position_from_equatorial(
    ra_deg: f64,
    dec_deg: f64,
    distance_au: f64,
    jd_ut: f64,
    latitude: f64,
    longitude: f64,
) -> Result<(f64, f64, f64)> {
    sun_position_from_equatorial_with_unit(
        ra_deg,
        dec_deg,
        distance_au,
        jd_ut,
        latitude,
        longitude,
        ASTRONOMICAL_UNIT_KM,
    )
}

/// Project apparent Sun geometry with the captured public AU-to-kilometer unit.
/// Angles are degrees and distance AU; the existing spherical projection and
/// its checked numeric errors are unchanged.
pub fn sun_position_from_equatorial_with_unit(
    ra_deg: f64,
    dec_deg: f64,
    distance_au: f64,
    jd_ut: f64,
    latitude: f64,
    longitude: f64,
    au_km: f64,
) -> Result<(f64, f64, f64)> {
    let (altitude, azimuth) =
        equatorial_to_horizontal(ra_deg, dec_deg, jd_ut, latitude, longitude)?;
    Ok((altitude, azimuth, distance_au * au_km))
}

/// Human-readable solar-eclipse type for a search classification.
///
/// Source: `describe_solar_eclipse_type` (total → hybrid → annular →
/// partial → generic). A pure label map: the flag-precedence classification
/// itself lives adapter-side (`classify_solar`), this function only renders
/// its outcome.
pub fn describe_solar_eclipse(kind: SolarEclipseKind) -> &'static str {
    match kind {
        SolarEclipseKind::Total => "Total Solar Eclipse",
        SolarEclipseKind::Hybrid => "Hybrid Solar Eclipse",
        SolarEclipseKind::Annular => "Annular Solar Eclipse",
        SolarEclipseKind::Partial => "Partial Solar Eclipse",
        SolarEclipseKind::Other => "Solar Eclipse",
    }
}

/// Human-readable lunar-eclipse type for a search classification.
///
/// Source: `describe_lunar_eclipse_type` (total → partial → penumbral →
/// generic). A pure label map: the flag-precedence classification itself
/// lives adapter-side (`classify_lunar`), this function only renders its
/// outcome.
pub fn describe_lunar_eclipse(kind: LunarEclipseKind) -> &'static str {
    match kind {
        LunarEclipseKind::Total => "Total Lunar Eclipse",
        LunarEclipseKind::Partial => "Partial Lunar Eclipse",
        LunarEclipseKind::Penumbral => "Penumbral Lunar Eclipse",
        LunarEclipseKind::Other => "Lunar Eclipse",
    }
}

// ---------------------------------------------------------------------------
// Formatting helpers (source `strftime` / `isoformat` shapes)
// ---------------------------------------------------------------------------

/// RFC-2822-like UTC datestamp: `"%a, %d %b %Y %H:%M:%S %z"`.
///
/// English weekday/month abbreviations, always (chrono names are
/// locale-independent), e.g. `"Wed, 01 Jan 2025 00:00:00 +0000"`.
pub fn format_datestamp(moment_utc: &DateTime<Utc>) -> String {
    moment_utc.format("%a, %d %b %Y %H:%M:%S %z").to_string()
}

/// Local ISO-8601 rendering with the source `datetime.isoformat()` shape.
///
/// Whole seconds render bare (`...+01:00`); a nonzero microsecond grid
/// renders six digits (`.752771+00:00`). Offsets retain nonzero historical
/// seconds (`-04:56:02`); integral-minute offsets keep `+HH:MM`. All instants
/// pass through the microsecond-grid JD conversion, so nanosecond leftovers
/// cannot occur. This formats the selected offset without timezone lookup.
pub fn format_local_iso(moment: &DateTime<FixedOffset>) -> String {
    let base = moment.format("%Y-%m-%dT%H:%M:%S").to_string();
    let offset = if moment.offset().local_minus_utc() % 60 == 0 {
        moment.format("%:z").to_string()
    } else {
        moment.format("%::z").to_string()
    };
    let nanos = moment.nanosecond();
    if nanos == 0 {
        format!("{base}{offset}")
    } else {
        format!("{base}.{:06}{offset}", nanos / 1_000)
    }
}

/// Unix timestamp truncated toward zero, like the source `int(...)`.
///
/// `timestamp_micros() / 1e6` truncates (Rust integer division), matching
/// `int()` for pre-1970 instants where `timestamp()` floors instead.
fn unix_trunc(moment_utc: &DateTime<Utc>) -> i64 {
    moment_utc.timestamp_micros() / 1_000_000
}

/// Whole-day offset with the source `int(round(...))` bankers rounding.
fn days_rounded(difference_days: f64) -> i64 {
    round_half_even(difference_days, 0) as i64
}

/// Shortest float rendering with the source `str(float)` shape.
///
/// Python always shows a decimal point on integral floats (`"50.0"`, never
/// `"50"`); Rust's `Display` drops it. Values here are bounded percents, so
/// the integral case is the only divergence to repair.
fn python_float_str(value: f64) -> String {
    if !value.is_finite() {
        return format!("{value}");
    }
    let text = format!("{value}");
    if text.contains(['.', 'e', 'E']) {
        text
    } else {
        format!("{text}.0")
    }
}

/// Coordinate rendering with the source `f"{lat}"` shape.
fn coordinate_str(value: f64) -> String {
    python_float_str(value)
}

/// Parse the preferred UTC ISO clock, falling back only to the stored local ISO.
/// The public parser owns ISO syntax, timezone offsets, errors and the naive UTC
/// assumption; this selection neither constructs a current clock nor a timezone.
fn parse_subject_utc(subject: &MoonPhaseInput) -> Result<DateTime<Utc>> {
    let preferred = subject
        .iso_formatted_utc_datetime
        .as_deref()
        .filter(|text| !text.is_empty());
    parse_iso_datetime(preferred.or(subject.iso_formatted_local_datetime.as_deref()))
}

/// Parse the public ISO helper with the existing civil parser, assuming UTC only
/// for a naive value. Empty values and parser failures retain Kerykeion's wrapper
/// and the original primitive cause; no current-clock fallback exists.
pub fn parse_iso_datetime(raw: Option<&str>) -> Result<DateTime<Utc>> {
    let Some(raw) = raw.filter(|text| !text.is_empty()) else {
        return Err(KerykeionError::InvalidConfiguration(
            "Cannot parse ISO datetime: value is empty or None.".into(),
        ));
    };
    let parse = |text: &str| {
        crate::foundation::time::parse_iso_display_fields(
            text,
            crate::foundation::time::IsoDisplayProfile::Python314,
        )
    };
    let parsed = parse(raw).or_else(|_| parse(&raw.replace('Z', "+00:00")));
    match parsed {
        Ok(parsed) => parsed.naive_utc().map(|moment| moment.and_utc()),
        Err(cause) => Err(KerykeionError::ApplicationWithCause {
            message: format!(
                "Cannot parse ISO datetime {}: {}",
                crate::foundation::utilities::python_repr_str(raw),
                cause
            ),
            cause: Box::new(cause),
        }),
    }
}

/// Parse the same UTC clock into public datetime construction operands.
/// The tuple is year, month, day, hour, minute, second and microsecond. Parsing,
/// UTC normalization and failures are owned by [`parse_iso_datetime`].
pub fn parse_iso_datetime_components(
    raw: Option<&str>,
) -> Result<(i32, u32, u32, u32, u32, u32, u32)> {
    let moment = parse_iso_datetime(raw)?;
    Ok((
        moment.year(),
        moment.month(),
        moment.day(),
        moment.hour(),
        moment.minute(),
        moment.second(),
        moment.timestamp_subsec_micros(),
    ))
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Builds a [`MoonPhaseOverview`] from an existing [`Subject`].
///
/// Source: `MoonPhaseDetailsFactory` (single entry point `from_subject`).
/// The subject's `lunar_phase` block feeds the phase metrics when the Sun
/// and Moon points are present; moonrise/moonset are computed regardless
/// (horizon crossings are a fact about the place and the day, present even
/// for subjects without a lunar phase).
pub struct MoonPhaseDetailsFactory;

impl MoonPhaseDetailsFactory {
    /// Build the overview for `subject` through `backend`.
    ///
    /// `using_default_location` / `location_precision` only annotate the
    /// location block. Precision retains the Source plain integer as i64,
    /// including negative values; it does not round or change coordinates.
    /// The phase solver always reads the tropical Sun–Moon
    /// pair (frame-independent elongation); reported signs come from the
    /// subject's own points. The parsed ISO clock is authoritative for the
    /// display, civil day and all astronomical seeds (Julian Days in UT),
    /// regardless of the mutable subject's stored `julian_day`. No subject
    /// fields are repaired or recomputed.
    ///
    /// The source entry point is a classmethod with keyword-only
    /// `using_default_location` / `location_precision` (after `*`); here all
    /// four arguments are positional, and `backend` is a Rust-side injection
    /// (explicit service traits replace the process-global session).
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::InvalidDateTime`] when the subject clock
    /// cannot be parsed. Backend outages, polar absence and missing lunar
    /// data degrade to absent fields at their existing helper boundaries. Zone
    /// construction failures omit horizon fields; post-load civil projection
    /// failures propagate through the existing checked host-data category. Exact
    /// Python exception classes/causes for this typed category remain separate.
    pub fn from_subject<B>(
        backend: &B,
        subject: &Subject,
        using_default_location: bool,
        location_precision: i64,
    ) -> Result<MoonPhaseOverview>
    where
        B: PositionService + EquatorialService + RiseSetService + EclipseSearchService + ?Sized,
    {
        let paths = HostTimezonePaths::from_environment();
        let phases = BackendSunMoon::new(backend, ZodiacType::Tropical, None);
        let solar_position =
            |jd, lat, lng| sun_position_from_backend(backend, jd, lat, lng, ASTRONOMICAL_UNIT_KM);
        Self::from_input(
            backend,
            &MoonPhaseInput::from(subject),
            using_default_location,
            location_precision,
            &MoonPhaseServices {
                calendar: &NativeCalendar,
                paths: &paths,
                synodic_month_days: SYNODIC_MONTH_DAYS,
                phases: Some(&phases),
                solar_position: Some(&solar_position),
            },
        )
    }

    /// Build one overview from captured public fields and native typed services.
    /// Existing horizon, phase, eclipse and display kernels retain their errors
    /// and absence rules; no caller model or configuration is reread.
    pub fn from_input<B>(
        backend: &B,
        subject: &MoonPhaseInput,
        using_default_location: bool,
        location_precision: i64,
        services: &MoonPhaseServices<'_>,
    ) -> Result<MoonPhaseOverview>
    where
        B: RiseSetService + EclipseSearchService + ?Sized,
    {
        Self::from_input_with_sessions(
            backend,
            subject,
            using_default_location,
            location_precision,
            services,
            &DirectMoonPhaseSessions,
        )
    }

    /// Build an overview with session setup and cleanup for each service group.
    ///
    /// Each horizon, eclipse, major phase window and solar-position group
    /// uses its own scope. The sunrise, repair and meridian transit share
    /// one scope. Civil calendar conversions run outside those scopes.
    ///
    /// # Errors
    /// Propagates the clock, projection and unhandled provider errors of
    /// [`Self::from_input`], plus unhandled provider session errors.
    pub fn from_input_with_sessions<B>(
        backend: &B,
        subject: &MoonPhaseInput,
        using_default_location: bool,
        location_precision: i64,
        services: &MoonPhaseServices<'_>,
        sessions: &impl MoonPhaseSessions,
    ) -> Result<MoonPhaseOverview>
    where
        B: RiseSetService + EclipseSearchService + ?Sized,
    {
        let base_utc = parse_subject_utc(subject)?;
        let base_jd = civil_day::julian_day(base_utc, services.calendar)?;
        let moon = build_moon_summary(backend, subject, &base_utc, base_jd, services, sessions)?;
        let sun = build_sun_info(backend, subject, &base_utc, base_jd, services, sessions)?;
        let coordinates = subject.lat.zip(subject.lng);
        Ok(MoonPhaseOverview {
            timestamp: unix_trunc(&base_utc),
            datestamp: format_datestamp(&base_utc),
            moon,
            sun: Some(sun),
            location: Some(MoonPhaseLocation {
                latitude: coordinates.map(|(latitude, _)| coordinate_str(latitude)),
                longitude: coordinates.map(|(_, longitude)| coordinate_str(longitude)),
                precision: Some(location_precision),
                using_default_location: Some(using_default_location),
                note: None,
            }),
        })
    }
}

/// Local-ISO rise/set pair with Unix stamps.
type MoonPair = (Option<(String, i64)>, Option<(String, i64)>);
/// Local sunrise/sunset/solar-noon triple.
type SunTriple = (
    Option<DateTime<FixedOffset>>,
    Option<DateTime<FixedOffset>>,
    Option<DateTime<FixedOffset>>,
);

/// Typed backend failures retain the existing absent-field policy. An original
/// extension exception has already passed its adapter's documented handlers and
/// must reach the caller unchanged rather than becoming a missing observation.
fn optional_service<T>(result: Result<T>) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(
            error @ (KerykeionError::InvalidValue(_)
            | KerykeionError::MissingIndex(_)
            | KerykeionError::Callback(_)),
        ) => Err(error),
        Err(_) => Ok(None),
    }
}

/// Moonrise/moonset for the subject's local civil day, using host timezone data.
/// Coordinates are degrees and horizon inputs Julian Days in UT. Backend or
/// closing-boundary failures drop the pair; each event outside the half-open
/// day window or failing the existing JD conversion is absent independently.
/// Timezone construction failure keeps absence, while post-load opening/event
/// projection errors propagate outside the narrow backend/closing handler.
#[cfg(test)]
fn moon_times<B>(
    backend: &B,
    subject: &MoonPhaseInput,
    base_utc: &DateTime<Utc>,
) -> Result<MoonPair>
where
    B: RiseSetService + ?Sized,
{
    moon_times_with_paths(
        backend,
        subject,
        base_utc,
        HostTimezonePaths::from_environment,
    )
}

/// Execute Moon horizon policy with one explicit, retained host-zone selection.
/// The supplied service runs before backend work; callback order, half-open
/// clipping, event timestamps and existing backend/JD absence rules are unchanged.
/// No additional meridian transit, file read or observer-LMT conversion occurs.
fn moon_times_with_services<B>(
    backend: &B,
    subject: &MoonPhaseInput,
    base_utc: &DateTime<Utc>,
    services: &MoonPhaseServices<'_>,
    sessions: &impl MoonPhaseSessions,
) -> Result<MoonPair>
where
    B: RiseSetService + ?Sized,
{
    const ABSENT: MoonPair = (None, None);
    let Some((latitude, longitude)) = subject.lat.zip(subject.lng) else {
        return Ok(ABSENT);
    };
    let Some(day) = services.civil_day(subject, *base_utc)? else {
        return Ok(ABSENT);
    };
    let opening = day.opening;
    let Some(closing) = optional_service(day.closing(services.calendar))? else {
        return Ok(ABSENT);
    };
    let events = match sessions
        .moon_horizon(|| backend.rise_set(opening, BodyId(1), latitude, longitude))?
    {
        Some(events) => events,
        None => return Ok(ABSENT),
    };
    let inside = |event_jd: f64| -> Result<Option<(String, i64)>> {
        if !(opening <= event_jd && event_jd < closing) {
            return Ok(None);
        }
        let Some(utc) = optional_service(services.utc(event_jd))? else {
            return Ok(None);
        };
        let local = day.local(utc)?;
        Ok(Some((format_local_iso(&local), unix_trunc(&utc))))
    };
    Ok((
        events.rise_jd.map(inside).transpose()?.flatten(),
        events.set_jd.map(inside).transpose()?.flatten(),
    ))
}

/// Sunrise, sunset and solar noon for the subject's local civil day.
///
/// Host timezone data supplies the plain opening and event offsets; backend
/// queries retain UT Julian Days and degree coordinates. Pair/transit failures
/// remain independent, polar absence keeps noon, and midnight-sun days retain
/// the existing forward-sunset repair. Sun does not request a closing boundary.
/// Constructor failures keep absence; post-load opening/event errors propagate.
#[cfg(test)]
fn sun_times<B>(
    backend: &B,
    subject: &MoonPhaseInput,
    base_utc: &DateTime<Utc>,
) -> Result<SunTriple>
where
    B: RiseSetService + ?Sized,
{
    sun_times_with_paths(
        backend,
        subject,
        base_utc,
        HostTimezonePaths::from_environment,
    )
}

/// Execute Sun horizon policy with one explicit, retained host-zone selection.
/// The same reader serves opening and all event offsets, without observer LMT.
/// Backend repair/transit order and independent absence rules stay unchanged;
/// later timezone projection failures are not relabeled as a missing timezone.
fn sun_times_with_services<B>(
    backend: &B,
    subject: &MoonPhaseInput,
    base_utc: &DateTime<Utc>,
    services: &MoonPhaseServices<'_>,
    sessions: &impl MoonPhaseSessions,
) -> Result<SunTriple>
where
    B: RiseSetService + ?Sized,
{
    const ABSENT: SunTriple = (None, None, None);
    let Some((latitude, longitude)) = subject.lat.zip(subject.lng) else {
        return Ok(ABSENT);
    };
    let Some(day) = services.civil_day(subject, *base_utc)? else {
        return Ok(ABSENT);
    };
    let opening = day.opening;
    let (rise_jd, set_jd, transit_jd) = sessions.run(|| {
        let (rise_jd, mut set_jd) =
            match optional_service(backend.rise_set(opening, BodyId(0), latitude, longitude))? {
                Some(events) => (events.rise_jd, events.set_jd),
                None => (None, None),
            };
        if let (Some(rise), Some(set)) = (rise_jd, set_jd)
            && set <= rise
        {
            set_jd = match optional_service(backend.rise_set(
                rise + 1e-6,
                BodyId(0),
                latitude,
                longitude,
            ))? {
                Some(repaired) => repaired.set_jd.filter(|paired| *paired > rise),
                None => None,
            };
        };
        let transit_jd =
            optional_service(backend.meridian_transit(opening, BodyId(0), latitude, longitude))?
                .flatten();
        Ok((rise_jd, set_jd, transit_jd))
    })?;
    let to_local = |jd: f64| -> Result<Option<DateTime<FixedOffset>>> {
        let Some(utc) = optional_service(services.utc(jd))? else {
            return Ok(None);
        };
        day.local(utc).map(Some)
    };
    let noon = transit_jd.map(to_local).transpose()?.flatten();
    if rise_jd.is_none() || set_jd.is_none() {
        return Ok((None, None, noon));
    }
    let rise = rise_jd.map(to_local).transpose()?.flatten();
    let set = set_jd.map(to_local).transpose()?.flatten();
    if rise.is_none() || set.is_none() {
        Ok((None, None, noon))
    } else {
        Ok((rise, set, noon))
    }
}

/// Apparent Sun position (altitude, azimuth, distance).
///
/// At `base_jd` (UT, derived from the parsed ISO clock), read apparent
/// geocentric equatorial coordinates in degrees and tropical distance in
/// AU, then project for the subject's latitude/longitude in degrees and
/// convert distance to kilometers. The backend controls supported epochs
/// and coordinate domains; subject coordinates pass through without repair
/// or additional numeric validation. No stored points are recalculated.
/// `None` when either backend read fails (the source computes both inside
/// one session, so any backend failure drops the whole triple). Post-read
/// projection errors propagate through Result, preserving the GMST power error.
pub fn sun_position_from_backend<B>(
    backend: &B,
    base_jd: f64,
    latitude: f64,
    longitude: f64,
    astronomical_unit_km: f64,
) -> Result<Option<MoonPhaseSunPosition>>
where
    B: PositionService + EquatorialService + ?Sized,
{
    let distance = match backend.position(&PositionRequest {
        julian_day: base_jd,
        body: BodyId(0),
        point: AstrologicalPoint::Sun,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    }) {
        Ok(value) => value,
        Err(_) => return Ok(None),
    };
    let equatorial = match backend.equatorial(&EquatorialRequest {
        julian_day: base_jd,
        body: BodyId(0),
        point: AstrologicalPoint::Sun,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    }) {
        Ok(value) => value,
        Err(_) => return Ok(None),
    };
    let (altitude, azimuth, _) = sun_position_from_equatorial(
        equatorial.right_ascension,
        equatorial.declination,
        distance.distance,
        base_jd,
        latitude,
        longitude,
    )?;
    let distance_km = distance.distance * astronomical_unit_km;
    Ok(Some(MoonPhaseSunPosition {
        altitude: Some(altitude),
        azimuth: Some(azimuth),
        distance: Some(distance_km),
    }))
}

/// Next global solar eclipse after a seed Julian Day in UT.
///
/// Search forward, convert the maximum's UT JD to UTC, then render truncated
/// Unix seconds, the UTC datestamp and the classification label. Backend
/// failure or no event omits the block. Once an event exists, its calendar
/// conversion and an unhandled extension exception retain their errors.
/// Visibility regions remain absent; no observer visibility is computed.
fn next_solar_eclipse<B>(
    backend: &B,
    julian_day: f64,
    services: &MoonPhaseServices<'_>,
    sessions: &impl MoonPhaseSessions,
) -> Result<Option<MoonPhaseSolarEclipse>>
where
    B: EclipseSearchService + ?Sized,
{
    let Some(found) = sessions
        .run(|| optional_service(backend.next_solar_eclipse(julian_day)))?
        .flatten()
    else {
        return Ok(None);
    };
    let utc = services.utc(found.time_maximum_jd)?;
    Ok(Some(MoonPhaseSolarEclipse {
        timestamp: Some(unix_trunc(&utc)),
        datestamp: Some(format_datestamp(&utc)),
        eclipse_type: Some(describe_solar_eclipse(found.kind).to_owned()),
        visibility_regions: None,
    }))
}

/// Next global lunar eclipse after a seed Julian Day in UT.
///
/// Search forward, convert the maximum's UT JD to UTC, then render truncated
/// Unix seconds, the UTC datestamp and the classification label. Backend
/// failure or no event omits the block. Once an event exists, its calendar
/// conversion and an unhandled extension exception retain their errors.
/// Visibility regions remain absent; no observer visibility is computed.
fn next_lunar_eclipse<B>(
    backend: &B,
    julian_day: f64,
    services: &MoonPhaseServices<'_>,
    sessions: &impl MoonPhaseSessions,
) -> Result<Option<MoonPhaseLunarEclipse>>
where
    B: EclipseSearchService + ?Sized,
{
    let Some(found) = sessions
        .run(|| optional_service(backend.next_lunar_eclipse(julian_day)))?
        .flatten()
    else {
        return Ok(None);
    };
    let utc = services.utc(found.time_maximum_jd)?;
    Ok(Some(MoonPhaseLunarEclipse {
        timestamp: Some(unix_trunc(&utc)),
        datestamp: Some(format_datestamp(&utc)),
        eclipse_type: Some(describe_lunar_eclipse(found.kind).to_owned()),
        visibility_regions: None,
    }))
}

/// One last/next event moment around the chart moment.
///
/// Truncated Unix stamp plus the `strftime` datestamp, with the whole-day
/// offset under the source `int(round(...))` bankers rounding (`days_ago` for
/// past events, `days_ahead` for future ones); `name` / `description` stay
/// empty like the source.
fn event_moment(
    event_utc: DateTime<Utc>,
    reference_utc: &DateTime<Utc>,
    is_past: bool,
) -> MoonPhaseEventMoment {
    let difference_days =
        (reference_utc.timestamp_micros() - event_utc.timestamp_micros()) as f64 / 86_400_000_000.0;
    let (days_ago, days_ahead) = if is_past {
        (Some(days_rounded(difference_days)), None)
    } else {
        (None, Some(days_rounded(-difference_days)))
    };
    MoonPhaseEventMoment {
        timestamp: Some(unix_trunc(&event_utc)),
        datestamp: Some(format_datestamp(&event_utc)),
        days_ago,
        days_ahead,
        name: None,
        description: None,
    }
}

/// Solve a lunar phase through the existing fallible search kernel.
/// A backend-reported expected failure omits the phase. Other typed errors,
/// including an original extension callback exception, retain their carrier.
pub fn solve_phase<E: crate::sky::lunations::LunationEphemeris + ?Sized>(
    ephemeris: &E,
    jd: f64,
    target: f64,
    forward: bool,
) -> Result<Option<f64>> {
    match crate::sky::lunations::try_compute_lunar_phase_jd(ephemeris, jd, target, forward) {
        Err(KerykeionError::BackendFailure(_)) => Ok(None),
        result => result,
    }
}

/// Last/next window for one major phase angle via the precise solver.
///
/// Both sides must resolve: a missing bracket or a backend failure empties
/// the whole window (never a half window).
fn major_phase_window(
    ephemeris: &dyn crate::sky::lunations::LunationEphemeris,
    base_utc: &DateTime<Utc>,
    base_jd: f64,
    target_angle: f64,
    services: &MoonPhaseServices<'_>,
    sessions: &impl MoonPhaseSessions,
) -> Result<MoonPhaseMajorPhaseWindow> {
    const EMPTY: MoonPhaseMajorPhaseWindow = MoonPhaseMajorPhaseWindow {
        last: None,
        next: None,
    };
    let (Some(next_jd), Some(last_jd)) = sessions.run(|| {
        Ok((
            sessions.phase_search(ephemeris, base_jd, target_angle, true)?,
            sessions.phase_search(ephemeris, base_jd, target_angle, false)?,
        ))
    })?
    else {
        return Ok(EMPTY);
    };
    let next_utc = services.utc(next_jd)?;
    let last_utc = services.utc(last_jd)?;
    Ok(MoonPhaseMajorPhaseWindow {
        last: Some(event_moment(last_utc, base_utc, true)),
        next: Some(event_moment(next_utc, base_utc, false)),
    })
}

/// Precise last/next occurrences of the four major phases.
///
/// Four windows in source order (New, First Quarter, Full, Last Quarter) at
/// 0/90/180/270°. The solver always reads the tropical Sun–Moon pair, even
/// inside a sidereal session (the source hard-codes its flags there too).
fn upcoming_phases(
    ephemeris: &dyn crate::sky::lunations::LunationEphemeris,
    base_utc: &DateTime<Utc>,
    base_jd: f64,
    services: &MoonPhaseServices<'_>,
    sessions: &impl MoonPhaseSessions,
) -> Result<MoonPhaseUpcomingPhases> {
    Ok(MoonPhaseUpcomingPhases {
        new_moon: Some(major_phase_window(
            ephemeris, base_utc, base_jd, 0.0, services, sessions,
        )?),
        first_quarter: Some(major_phase_window(
            ephemeris, base_utc, base_jd, 90.0, services, sessions,
        )?),
        full_moon: Some(major_phase_window(
            ephemeris, base_utc, base_jd, 180.0, services, sessions,
        )?),
        last_quarter: Some(major_phase_window(
            ephemeris, base_utc, base_jd, 270.0, services, sessions,
        )?),
    })
}

/// Illumination from a Sun–Moon elongation: visible fraction, integer
/// percent and percent label.
///
/// `k = ½(1 − cos(elongation))`: 0 at New Moon, 1 at Full Moon; the percent
/// is bankers-rounded like the source `round(...)`.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::sky::moon_phase::illumination_parts;
///
/// assert_eq!(illumination_parts(180.0), (1.0, 100.0, "100%".to_owned()));
/// ```
pub fn illumination_parts(degrees_between: f64) -> (f64, f64, String) {
    let visible_fraction = 0.5 * (1.0 - degrees_between.to_radians().cos());
    let percentage = round_half_even(visible_fraction * 100.0, 0);
    let label = format!("{}%", percentage as i64);
    (visible_fraction, percentage, label)
}

/// Phase metrics from the Sun–Moon separation and the surrounding phases.
///
/// Returns `(phase, major_phase, stage, illumination_label, age_days,
/// age_days_precise, lunar_cycle_label, illumination_details)`. The precise
/// age counts back from the last New Moon when its timestamp is known and
/// falls back to `phase · SYNODIC_MONTH_DAYS` otherwise, so a missing
/// timestamp can never leave the age at a bogus 0.0.
fn lunar_phase_metrics(
    degrees_between: f64,
    base_utc: &DateTime<Utc>,
    upcoming: &MoonPhaseUpcomingPhases,
    synodic_month_days: f64,
) -> (
    f64,
    LunarPhaseName,
    LunarPhaseStage,
    String,
    i64,
    f64,
    String,
    MoonPhaseIlluminationDetails,
) {
    let phase = degrees_between / 360.0;
    let stage = lunar_stage_from_degrees(degrees_between);
    let major_phase = lunar_major_phase_from_degrees(degrees_between);
    let (visible_fraction, percentage, illumination) = illumination_parts(degrees_between);
    let mut age_days_precise = phase * synodic_month_days;
    if let Some(window) = upcoming.new_moon.as_ref()
        && let Some(last) = window.last.as_ref()
        && let Some(last_ts) = last.timestamp
        && let Some(last_utc) = DateTime::from_timestamp(last_ts, 0)
    {
        age_days_precise =
            (base_utc.timestamp_micros() - last_utc.timestamp_micros()) as f64 / 86_400_000_000.0;
    }
    let age_days = round_half_even(age_days_precise, 0) as i64;
    let lunar_cycle = format!("{}%", python_float_str(round_half_even(phase * 100.0, 3)));
    let illumination_details = MoonPhaseIlluminationDetails {
        percentage: Some(percentage),
        visible_fraction: Some(visible_fraction),
        phase_angle: Some(degrees_between),
    };
    (
        phase,
        major_phase,
        stage,
        illumination,
        age_days,
        age_days_precise,
        lunar_cycle,
        illumination_details,
    )
}

/// The Moon summary block: metrics plus moonrise/moonset, eclipse and signs.
///
/// `base_utc` and its `base_jd` (UT) come from the parsed ISO clock: civil-day
/// crossings use the former, phase searches and the eclipse seed use the
/// latter. Phase metrics retain the stored elongation in degrees; signs,
/// `phase_name` and `emoji` likewise echo stored subject data, not a repaired
/// chart. Phase fields and the eclipse stay `None` without a lunar phase or
/// either luminary; horizon crossings are computed regardless. Backend and
/// closing-boundary failures omit fields at their existing helper boundaries.
/// Horizon opening/event projection errors propagate before later Moon services;
/// timezone construction remains absence. No clock/zone or model is synthesized.
fn build_moon_summary<B>(
    backend: &B,
    subject: &MoonPhaseInput,
    base_utc: &DateTime<Utc>,
    base_jd: f64,
    services: &MoonPhaseServices<'_>,
    sessions: &impl MoonPhaseSessions,
) -> Result<MoonPhaseMoonSummary>
where
    B: RiseSetService + EclipseSearchService + ?Sized,
{
    let (moonrise, moonset) =
        moon_times_with_services(backend, subject, base_utc, services, sessions)?;
    let (moonrise_str, moonrise_ts) = moonrise.unzip();
    let (moonset_str, moonset_ts) = moonset.unzip();
    let mut summary = MoonPhaseMoonSummary {
        phase: None,
        phase_name: None,
        major_phase: None,
        stage: None,
        illumination: None,
        age_days: None,
        age_days_precise: None,
        lunar_cycle: None,
        emoji: None,
        zodiac: None,
        moonrise: moonrise_str,
        moonrise_timestamp: moonrise_ts,
        moonset: moonset_str,
        moonset_timestamp: moonset_ts,
        next_lunar_eclipse: None,
        detailed: None,
        events: None,
    };
    let (Some(lunar), Some(sun), Some(moon)) = (
        subject.lunar_phase.as_ref(),
        subject.sun.as_ref(),
        subject.moon.as_ref(),
    ) else {
        return Ok(summary);
    };
    let solver = services
        .phases
        .ok_or_else(|| KerykeionError::UnsupportedCapability {
            operation: "lunar phase longitudes".into(),
            reason: "the captured service is absent".into(),
        })?;
    let upcoming = upcoming_phases(solver, base_utc, base_jd, services, sessions)?;
    let (
        phase,
        major_phase,
        stage,
        illumination,
        age_days,
        age_days_precise,
        lunar_cycle,
        illumination_details,
    ) = lunar_phase_metrics(
        lunar.degrees_between_s_m,
        base_utc,
        &upcoming,
        services.synodic_month_days,
    );
    summary.phase = Some(phase);
    summary.phase_name = Some(lunar.moon_phase_name);
    summary.major_phase = Some(major_phase);
    summary.stage = Some(stage);
    summary.illumination = Some(illumination);
    summary.age_days = Some(age_days);
    summary.age_days_precise = Some(age_days_precise);
    summary.lunar_cycle = Some(lunar_cycle);
    summary.emoji = Some(lunar.moon_emoji);
    summary.zodiac = Some(MoonPhaseZodiac {
        sun_sign: sun.sign,
        moon_sign: moon.sign,
    });
    summary.detailed = Some(MoonPhaseMoonDetailed {
        position: None,
        visibility: None,
        upcoming_phases: Some(upcoming),
        illumination_details: Some(illumination_details),
    });
    summary.next_lunar_eclipse = next_lunar_eclipse(backend, base_jd, services, sessions)?;
    Ok(summary)
}

/// The Sun block: rise/set/noon/day-length, apparent position, next eclipse.
///
/// The parsed `base_utc` determines the civil day; its `base_jd` in UT seeds
/// the apparent position and eclipse search, never the stored subject JD.
/// Rise/set degrade as a coupled pair independently of noon, position and
/// eclipse. Day length is the elapsed UTC duration of the complete pair
/// (not local wall-clock time); absent endpoints leave it empty. Position
/// angles are degrees and distance is kilometers. Helper failures omit only
/// their existing fields; the caller has already validated the clock. Opening
/// and event timezone conversion errors propagate before position/eclipse work,
/// while timezone construction alone retains absence. No observer LMT is added.
fn build_sun_info<B>(
    backend: &B,
    subject: &MoonPhaseInput,
    base_utc: &DateTime<Utc>,
    base_jd: f64,
    services: &MoonPhaseServices<'_>,
    sessions: &impl MoonPhaseSessions,
) -> Result<MoonPhaseSunInfo>
where
    B: RiseSetService + EclipseSearchService + ?Sized,
{
    let next_solar = next_solar_eclipse(backend, base_jd, services, sessions)?;
    let (sunrise, sunset, solar_noon) =
        sun_times_with_services(backend, subject, base_utc, services, sessions)?;
    let day_length = match (&sunrise, &sunset) {
        (Some(rise), Some(set)) => {
            // Both endpoints convert to UTC BEFORE the subtraction: across a
            // DST transition the wall-clock difference is not the elapsed
            // time.
            let rise_utc = rise.with_timezone(&Utc);
            let set_utc = set.with_timezone(&Utc);
            Some(set_utc - rise_utc)
        }
        _ => None,
    };
    Ok(MoonPhaseSunInfo {
        sunrise,
        sunset,
        solar_noon,
        day_length,
        position: match subject.lat.zip(subject.lng) {
            Some((lat, lng)) => {
                let solar_position = services.solar_position.ok_or_else(|| {
                    KerykeionError::UnsupportedCapability {
                        operation: "apparent Sun position".into(),
                        reason: "the captured service is absent".into(),
                    }
                })?;
                sessions.run(|| solar_position(base_jd, lat, lng))?
            }
            None => None,
        },
        next_solar_eclipse: next_solar,
    })
}

/// Resolve a test day against explicit host paths without a live backend.
#[cfg(test)]
fn civil_day_window_with_paths(
    subject: &MoonPhaseInput,
    base: &DateTime<Utc>,
    paths: impl FnOnce() -> HostTimezonePaths,
) -> Result<Option<CivilDay>> {
    CivilDay::open(
        subject.tz_str.as_deref().unwrap_or(""),
        *base,
        &paths(),
        &NativeCalendar,
    )
}

/// Exercise lunar horizon selection with caller-owned host paths.
#[cfg(test)]
fn moon_times_with_paths<B: RiseSetService + ?Sized>(
    backend: &B,
    subject: &MoonPhaseInput,
    base: &DateTime<Utc>,
    paths: impl FnOnce() -> HostTimezonePaths,
) -> Result<MoonPair> {
    let paths = paths();
    moon_times_with_services(
        backend,
        subject,
        base,
        &MoonPhaseServices {
            calendar: &NativeCalendar,
            paths: &paths,
            synodic_month_days: SYNODIC_MONTH_DAYS,
            phases: None,
            solar_position: None,
        },
        &DirectMoonPhaseSessions,
    )
}

/// Exercise solar horizon selection with caller-owned host paths.
#[cfg(test)]
fn sun_times_with_paths<B: RiseSetService + ?Sized>(
    backend: &B,
    subject: &MoonPhaseInput,
    base: &DateTime<Utc>,
    paths: impl FnOnce() -> HostTimezonePaths,
) -> Result<SunTriple> {
    let paths = paths();
    sun_times_with_services(
        backend,
        subject,
        base,
        &MoonPhaseServices {
            calendar: &NativeCalendar,
            paths: &paths,
            synodic_month_days: SYNODIC_MONTH_DAYS,
            phases: None,
            solar_position: None,
        },
        &DirectMoonPhaseSessions,
    )
}
#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::backend::{
        EclipticPosition, EngineId, EphemerisSource, GlobalLunarEclipse, GlobalSolarEclipse,
        PrecisionClass, RiseSetEvents,
    };
    use crate::foundation::angles::{calculate_moon_phase, point_from_degree};
    use crate::foundation::enums::{HouseName, ZodiacType};
    use crate::foundation::error::Result as KResult;
    use crate::foundation::models::ChartPoint;
    use crate::foundation::points::PointType;
    use crate::foundation::systems::HouseSystem;

    /// Closed-form stub: Sun drifts 1°/day, Moon separates at 12.176°/day.
    struct Linear {
        rise: Option<f64>,
        set: Option<f64>,
        transit: Option<f64>,
        solar: Option<(f64, SolarEclipseKind)>,
        lunar: Option<(f64, LunarEclipseKind)>,
        fail_horizon: bool,
        /// Midnight-sun pairing: the opening scan returns a set before the
        /// rise; the repair scan (any later JD) returns `repair_set`.
        pairing: bool,
        repair_set: Option<f64>,
    }

    impl Linear {
        fn quiet() -> Self {
            Linear {
                rise: Some(2_460_000.6),
                set: Some(2_460_001.1),
                transit: Some(2_460_000.85),
                solar: Some((2_460_100.5, SolarEclipseKind::Total)),
                lunar: Some((2_460_050.5, LunarEclipseKind::Partial)),
                fail_horizon: false,
                pairing: false,
                repair_set: None,
            }
        }
    }

    fn sun_moon(jd: f64) -> (f64, f64) {
        let t = jd - 2_460_000.5;
        (
            t.rem_euclid(360.0),
            (10.0 + 13.1763966 * t).rem_euclid(360.0),
        )
    }

    impl PositionService for Linear {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn position(&self, request: &PositionRequest) -> KResult<EclipticPosition> {
            let (sun, moon) = sun_moon(request.julian_day);
            Ok(EclipticPosition {
                longitude: if request.body == BodyId(0) { sun } else { moon },
                latitude: 0.0,
                distance: 1.0,
                longitude_speed: 1.0,
                latitude_speed: 0.0,
                distance_speed: 0.0,
                declination: 10.0,
                source: EphemerisSource::Analytical,
                precision_class: PrecisionClass::Analytical,
                source_is_requested: true,
            })
        }
    }

    impl EquatorialService for Linear {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn equatorial(
            &self,
            request: &EquatorialRequest,
        ) -> KResult<crate::backend::EquatorialPosition> {
            let (sun, _) = sun_moon(request.julian_day);
            Ok(crate::backend::EquatorialPosition {
                right_ascension: sun,
                declination: 10.0,
            })
        }
    }

    impl RiseSetService for Linear {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn rise_set(
            &self,
            julian_day: f64,
            _body: BodyId,
            _latitude: f64,
            _longitude: f64,
        ) -> KResult<RiseSetEvents> {
            if self.fail_horizon {
                return Err(KerykeionError::BackendFailure("horizon down".to_owned()));
            }
            if self.pairing && (julian_day - 2_460_000.5).abs() > 1e-9 {
                return Ok(RiseSetEvents {
                    rise_jd: None,
                    set_jd: self.repair_set,
                });
            }
            if self.pairing {
                return Ok(RiseSetEvents {
                    rise_jd: self.rise,
                    set_jd: self.set,
                });
            }
            Ok(RiseSetEvents {
                rise_jd: self.rise,
                set_jd: self.set,
            })
        }

        fn meridian_transit(
            &self,
            _julian_day: f64,
            _body: BodyId,
            _latitude: f64,
            _longitude: f64,
        ) -> KResult<Option<f64>> {
            if self.fail_horizon {
                return Err(KerykeionError::BackendFailure("horizon down".to_owned()));
            }
            Ok(self.transit)
        }
    }

    impl EclipseSearchService for Linear {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn next_solar_eclipse(&self, _julian_day: f64) -> KResult<Option<GlobalSolarEclipse>> {
            Ok(self.solar.map(|(jd, kind)| GlobalSolarEclipse {
                time_maximum_jd: jd,
                kind,
            }))
        }

        fn next_lunar_eclipse(&self, _julian_day: f64) -> KResult<Option<GlobalLunarEclipse>> {
            Ok(self.lunar.map(|(jd, kind)| GlobalLunarEclipse {
                time_maximum_jd: jd,
                kind,
            }))
        }
    }

    impl crate::sky::lunations::LunationEphemeris for Linear {
        fn sun_moon_tropical(&self, julian_day: f64) -> KResult<(f64, f64)> {
            Ok(sun_moon(julian_day))
        }

        fn sun_moon_chart(&self, julian_day: f64) -> KResult<(f64, f64)> {
            Ok(sun_moon(julian_day))
        }
    }

    #[test]
    fn captured_calendar_normalizes_fractional_hours_without_second_rounding() {
        struct Calendar(std::cell::Cell<usize>);
        impl crate::techniques::progressions::ProgressionCalendar for Calendar {
            fn julday(&self, _: i32, _: u8, _: u8, _: f64, _: bool) -> KResult<f64> {
                Ok(0.0)
            }
            fn revjul(&self, _: f64, gregorian: bool) -> KResult<(i32, u8, u8, f64)> {
                assert!(gregorian);
                self.0.set(self.0.get() + 1);
                Ok((2000, 1, 1, 25.25))
            }
        }
        let calendar = Calendar(std::cell::Cell::new(0));
        let actual =
            crate::foundation::calendar_utilities::julian_datetime_with_calendar(&calendar, 0.0)
                .expect("the supplied calendar owns the civil result");
        assert_eq!(actual.to_string(), "2000-01-02 01:15:00");
        assert_eq!(calendar.0.get(), 1);
    }

    #[test]
    fn an_unhandled_extension_error_is_not_a_missing_observation() {
        let cause = KerykeionError::from_callback(
            crate::foundation::error::CallbackKind::Failed,
            "owned callback failure".into(),
            std::io::Error::other("owned callback failure"),
        );
        let expected = cause.clone();
        let error = optional_service::<()>(Err(cause)).expect_err("the callback must propagate");
        assert_eq!(error, expected);
        assert!(std::ptr::eq(
            std::error::Error::source(&error).unwrap(),
            std::error::Error::source(&expected).unwrap()
        ));
        assert_eq!(
            optional_service::<()>(Err(KerykeionError::BackendFailure("unavailable".into())))
                .unwrap(),
            None
        );
    }

    /// Test-only wrapper preserving the linear fixture's numeric outputs.
    ///
    /// Record position/equatorial request JDs and eclipse seeds in UT so
    /// fixed fixture distances and eclipse dates cannot hide a wrong clock.
    /// Independent switches inject rise/set-pair or transit backend errors;
    /// the transit count also detects an unused Moon lookup. Coordinates,
    /// angular degrees and AU distances pass through unchanged. This is
    /// service-routing evidence, not astronomical reference data.
    struct ServiceProbe {
        linear: Linear,
        trace: Mutex<ServiceTrace>,
        fail_pair: bool,
        fail_transit: bool,
    }

    /// Ordered position samples and individual service seeds in UT, plus
    /// the number of transit attempts (successful or failed).
    #[derive(Default)]
    struct ServiceTrace {
        position_jds: Vec<f64>,
        equatorial_jd: Option<f64>,
        solar_eclipse_seed: Option<f64>,
        lunar_eclipse_seed: Option<f64>,
        transit_calls: usize,
        horizon_bodies: Vec<BodyId>,
    }

    impl ServiceProbe {
        /// Wrap the unchanged quiet fixture with empty records and no
        /// injected errors; recording requires no external services.
        fn quiet() -> Self {
            Self {
                linear: Linear::quiet(),
                trace: Mutex::new(ServiceTrace::default()),
                fail_pair: false,
                fail_transit: false,
            }
        }
    }

    impl PositionService for ServiceProbe {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn position(&self, request: &PositionRequest) -> KResult<EclipticPosition> {
            self.trace
                .lock()
                .unwrap()
                .position_jds
                .push(request.julian_day);
            self.linear.position(request)
        }
    }

    impl EquatorialService for ServiceProbe {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn equatorial(
            &self,
            request: &EquatorialRequest,
        ) -> KResult<crate::backend::EquatorialPosition> {
            self.trace.lock().unwrap().equatorial_jd = Some(request.julian_day);
            self.linear.equatorial(request)
        }
    }

    impl RiseSetService for ServiceProbe {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        /// Inject only a pair failure, otherwise forward UT JD and degree
        /// coordinates to the fixture without requesting a transit.
        fn rise_set(
            &self,
            julian_day: f64,
            body: BodyId,
            latitude: f64,
            longitude: f64,
        ) -> KResult<RiseSetEvents> {
            self.trace.lock().unwrap().horizon_bodies.push(body);
            if self.fail_pair {
                return Err(KerykeionError::BackendFailure("pair down".to_owned()));
            }
            self.linear.rise_set(julian_day, body, latitude, longitude)
        }

        /// Count even failed calls, then inject only a transit failure or
        /// forward the UT seed and degree coordinates unchanged.
        fn meridian_transit(
            &self,
            julian_day: f64,
            body: BodyId,
            latitude: f64,
            longitude: f64,
        ) -> KResult<Option<f64>> {
            self.trace.lock().unwrap().transit_calls += 1;
            if self.fail_transit {
                return Err(KerykeionError::BackendFailure("transit down".to_owned()));
            }
            self.linear
                .meridian_transit(julian_day, body, latitude, longitude)
        }
    }

    impl EclipseSearchService for ServiceProbe {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn next_solar_eclipse(&self, julian_day: f64) -> KResult<Option<GlobalSolarEclipse>> {
            self.trace.lock().unwrap().solar_eclipse_seed = Some(julian_day);
            self.linear.next_solar_eclipse(julian_day)
        }

        fn next_lunar_eclipse(&self, julian_day: f64) -> KResult<Option<GlobalLunarEclipse>> {
            self.trace.lock().unwrap().lunar_eclipse_seed = Some(julian_day);
            self.linear.next_lunar_eclipse(julian_day)
        }
    }

    fn cusp(name: &str, abs_pos: f64) -> ChartPoint {
        point_from_degree(abs_pos, name, PointType::House).expect("finite test cusp")
    }

    /// Subject on 2023-02-25T01:12:00Z (JD ≈ 2460000.55) at the equator, in
    /// `Etc/UTC`, with Sun/Moon points matching the linear stub.
    fn stub_subject() -> Subject {
        let sun_lon = 0.05;
        let moon_lon = 10.0 + 13.1763966 * 0.05;
        let mut sun =
            point_from_degree(sun_lon, "Sun", PointType::AstrologicalPoint).expect("finite");
        sun.name = "Sun".to_owned();
        let mut moon =
            point_from_degree(moon_lon, "Moon", PointType::AstrologicalPoint).expect("finite");
        moon.name = "Moon".to_owned();
        Subject {
            name: "Stub".to_owned(),
            metadata: crate::foundation::models::DatedMetadata {
                city: "Null Island".to_owned(),
                nation: "XX".to_owned(),
                lng: 0.0,
                lat: 0.0,
                tz_str: "Etc/UTC".to_owned(),
                iso_formatted_local_datetime: "2023-02-25T01:12:00+00:00".to_owned(),
                iso_formatted_utc_datetime: "2023-02-25T01:12:00+00:00".to_owned(),
                julian_day: julian_day_from_utc(2023, 2, 25, 1, 12, 0, 0),
                day_of_week: "Saturday".to_owned(),
                year: 2023,
                month: 2,
                day: 25,
                hour: 1,
                minute: 12,
            },
            altitude: None,
            zodiac_type: ZodiacType::Tropical,
            sidereal_mode: None,
            houses_system_identifier: HouseSystem::Placidus,
            houses_system_name: "Placidus".to_owned(),
            perspective_type: Perspective::ApparentGeocentric,
            ayanamsa_value: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            nakshatra_ayanamsa: None,
            nakshatra_ayanamsa_value: None,
            is_diurnal: Some(false),
            sun: Some(sun),
            moon: Some(moon),
            mercury: None,
            venus: None,
            mars: None,
            jupiter: None,
            saturn: None,
            uranus: None,
            neptune: None,
            pluto: None,
            ascendant: None,
            descendant: None,
            medium_coeli: None,
            imum_coeli: None,
            chiron: None,
            earth: None,
            pholus: None,
            mean_lilith: None,
            true_lilith: None,
            interpolated_lilith: None,
            mean_priapus: None,
            true_priapus: None,
            interpolated_perigee: None,
            white_moon: None,
            ceres: None,
            pallas: None,
            juno: None,
            vesta: None,
            eris: None,
            sedna: None,
            haumea: None,
            makemake: None,
            ixion: None,
            orcus: None,
            quaoar: None,
            cupido: None,
            hades: None,
            zeus: None,
            kronos: None,
            apollon: None,
            admetos: None,
            vulkanus: None,
            poseidon: None,
            fixed_stars: Vec::new(),
            active_midpoints: Vec::new(),
            pars_fortunae: None,
            pars_spiritus: None,
            pars_amoris: None,
            pars_fidei: None,
            vertex: None,
            anti_vertex: None,
            first_house: cusp("First_House", 0.0),
            second_house: cusp("Second_House", 30.0),
            third_house: cusp("Third_House", 60.0),
            fourth_house: cusp("Fourth_House", 90.0),
            fifth_house: cusp("Fifth_House", 120.0),
            sixth_house: cusp("Sixth_House", 150.0),
            seventh_house: cusp("Seventh_House", 180.0),
            eighth_house: cusp("Eighth_House", 210.0),
            ninth_house: cusp("Ninth_House", 240.0),
            tenth_house: cusp("Tenth_House", 270.0),
            eleventh_house: cusp("Eleventh_House", 300.0),
            twelfth_house: cusp("Twelfth_House", 330.0),
            mean_north_lunar_node: None,
            true_north_lunar_node: None,
            mean_south_lunar_node: None,
            true_south_lunar_node: None,
            houses_names_list: HouseName::ORDERED.to_vec(),
            active_points: vec![AstrologicalPoint::Sun, AstrologicalPoint::Moon],
            ephemeris_warnings: Vec::new(),
            polar_house_fallbacks: Vec::new(),
            coincident_house_cusps: Vec::new(),
            lunar_phase: Some(calculate_moon_phase(moon_lon, sun_lon)),
            gauquelin_sector_cusps: None,
            nutation: None,
        }
    }

    #[test]
    fn gmst_and_horizontal_closed_form() {
        assert!(
            (greenwich_mean_sidereal_time(2_451_545.0).unwrap() - 280.46061837 / 15.0).abs() < 1e-9
        );
        // Zenith case: azimuth undefined, reported 0.
        let jd = 2_460_000.5;
        let lst = (greenwich_mean_sidereal_time(jd).unwrap() + 12.5 / 15.0).rem_euclid(24.0);
        let (alt, az) = equatorial_to_horizontal(lst * 15.0, 45.0, jd, 45.0, 12.5).unwrap();
        assert!((alt - 90.0).abs() < 1e-9, "alt {alt}");
        assert_eq!(az, 0.0);
        // Meridian culmination south of the zenith.
        let (alt, az) = equatorial_to_horizontal(lst * 15.0, 20.0, jd, 45.0, 12.5).unwrap();
        assert!((alt - 65.0).abs() < 1e-9, "alt {alt}");
        assert!((az - 180.0).abs() < 1e-9, "az {az}");
    }

    #[test]
    fn gmst_power_errors_propagate_through_all_checked_exports() {
        for jd in [1e110, -1e110, 1e200, -1e200] {
            let errors = [
                greenwich_mean_sidereal_time(jd).unwrap_err(),
                equatorial_to_horizontal(15.0, 20.0, jd, 45.0, 12.5).unwrap_err(),
                sun_position_from_equatorial(15.0, 20.0, 1.0, jd, 45.0, 12.5).unwrap_err(),
            ];
            for error in errors {
                assert!(matches!(error, KerykeionError::NumericalOverflow(_)));
                assert!(error.to_string().contains("Julian-century offset"));
                assert!(!error.is_user_error());
            }
        }
    }

    #[test]
    fn sidereal_powers_keep_ieee_sign_and_underflow() {
        assert_eq!(
            sidereal_polynomial_power(-0.0, 3.0).unwrap().to_bits(),
            (-0.0f64).to_bits()
        );
        assert_eq!(
            sidereal_polynomial_power(-0.0, 2.0).unwrap().to_bits(),
            0.0f64.to_bits()
        );
        assert_eq!(
            sidereal_polynomial_power(-1e-300, 3.0).unwrap().to_bits(),
            (-0.0f64).to_bits()
        );
        assert!(sidereal_polynomial_power(f64::NAN, 2.0).unwrap().is_nan());
        assert_eq!(
            sidereal_polynomial_power(f64::NEG_INFINITY, 3.0).unwrap(),
            f64::NEG_INFINITY
        );
    }

    #[test]
    fn illumination_endpoints() {
        assert_eq!(illumination_parts(0.0), (0.0, 0.0, "0%".to_owned()));
        let (frac, percent, label) = illumination_parts(180.0);
        assert!((frac - 1.0).abs() < 1e-12);
        assert_eq!(percent, 100.0);
        assert_eq!(label, "100%");
        let (frac, _, _) = illumination_parts(90.0);
        assert!((frac - 0.5).abs() < 1e-12);
    }

    #[test]
    fn eclipse_labels_cover_kinds() {
        assert_eq!(
            describe_solar_eclipse(SolarEclipseKind::Total),
            "Total Solar Eclipse"
        );
        assert_eq!(
            describe_solar_eclipse(SolarEclipseKind::Hybrid),
            "Hybrid Solar Eclipse"
        );
        assert_eq!(
            describe_solar_eclipse(SolarEclipseKind::Annular),
            "Annular Solar Eclipse"
        );
        assert_eq!(
            describe_solar_eclipse(SolarEclipseKind::Partial),
            "Partial Solar Eclipse"
        );
        assert_eq!(
            describe_solar_eclipse(SolarEclipseKind::Other),
            "Solar Eclipse"
        );
        assert_eq!(
            describe_lunar_eclipse(LunarEclipseKind::Total),
            "Total Lunar Eclipse"
        );
        assert_eq!(
            describe_lunar_eclipse(LunarEclipseKind::Partial),
            "Partial Lunar Eclipse"
        );
        assert_eq!(
            describe_lunar_eclipse(LunarEclipseKind::Penumbral),
            "Penumbral Lunar Eclipse"
        );
        assert_eq!(
            describe_lunar_eclipse(LunarEclipseKind::Other),
            "Lunar Eclipse"
        );
    }

    #[test]
    fn datestamp_and_local_iso_shapes() {
        let utc = DateTime::from_timestamp(1_735_689_600, 0).unwrap();
        assert_eq!(format_datestamp(&utc), "Wed, 01 Jan 2025 00:00:00 +0000");
        assert_eq!(
            format_local_iso(&utc.fixed_offset()),
            "2025-01-01T00:00:00+00:00"
        );
        let micro = julian_day_to_utc(2_460_831.052_960_101_5).unwrap();
        assert_eq!(
            format_local_iso(&micro.fixed_offset()),
            "2025-06-04T13:16:15.752771+00:00"
        );
        for (seconds, expected) in [
            (19_801, "2025-01-01T05:30:01+05:30:01"),
            (-17_762, "2024-12-31T19:03:58-04:56:02"),
        ] {
            let fixed = FixedOffset::east_opt(seconds).unwrap();
            assert_eq!(format_local_iso(&utc.with_timezone(&fixed)), expected);
        }
    }

    #[test]
    fn python_float_rendering() {
        assert_eq!(python_float_str(50.0), "50.0");
        assert_eq!(python_float_str(12.346), "12.346");
        assert_eq!(coordinate_str(51.0), "51.0");
        assert_eq!(coordinate_str(-0.1276), "-0.1276");
    }

    #[test]
    fn unparseable_clock_fails() {
        let mut subject = stub_subject();
        subject.iso_formatted_utc_datetime = "not-a-date".to_owned();
        subject.iso_formatted_local_datetime = String::new();
        let err = MoonPhaseDetailsFactory::from_subject(&Linear::quiet(), &subject, false, 0)
            .unwrap_err();
        assert!(
            err.to_string().contains("Cannot parse ISO datetime"),
            "{err}"
        );
    }

    #[test]
    fn stub_overview_proves_source_rules() {
        let backend = Linear::quiet();
        let subject = stub_subject();
        let overview = MoonPhaseDetailsFactory::from_subject(&backend, &subject, false, 0).unwrap();

        // Clock echo.
        assert_eq!(overview.datestamp, "Sat, 25 Feb 2023 01:12:00 +0000");
        assert_eq!(
            overview.timestamp,
            DateTime::parse_from_rfc3339("2023-02-25T01:12:00+00:00")
                .unwrap()
                .timestamp()
        );

        // Phase block: 10.61° separation, waxing crescent.
        let moon = &overview.moon;
        let expected_deg = (10.0 + 13.1763966 * 0.05) - 0.05;
        assert!((moon.phase.unwrap() - expected_deg / 360.0).abs() < 1e-12);
        assert_eq!(moon.phase_name.unwrap(), LunarPhaseName::WaxingCrescent);
        assert_eq!(moon.stage.unwrap(), LunarPhaseStage::Waxing);
        assert_eq!(moon.major_phase.unwrap(), LunarPhaseName::NewMoon);
        assert_eq!(moon.illumination.as_deref().unwrap(), "1%");
        assert_eq!(moon.zodiac.as_ref().unwrap().sun_sign, Sign::Ari);
        assert_eq!(moon.zodiac.as_ref().unwrap().moon_sign, Sign::Ari);

        // Precise age counts back from the stub's last New Moon (~0.87 d),
        // not from the phase fraction (~8.6 d).
        let precise = moon.age_days_precise.unwrap();
        assert!((precise - 0.87).abs() < 0.05, "age {precise}");
        assert_eq!(moon.age_days.unwrap(), 1);

        // Upcoming windows resolve on both sides with day offsets.
        let detailed = moon.detailed.as_ref().unwrap();
        let upcoming = detailed.upcoming_phases.as_ref().unwrap();
        let full = upcoming.full_moon.as_ref().unwrap();
        assert!(full.last.as_ref().unwrap().days_ago.unwrap() >= 0);
        assert!(full.next.as_ref().unwrap().days_ahead.unwrap() > 0);

        // Horizon pair inside the civil day passes through with strings and
        // truncated stamps (strings render the microsecond grid faithfully).
        let expect_rise = format_local_iso(&julian_day_to_utc(2_460_000.6).unwrap().fixed_offset());
        let expect_set = format_local_iso(&julian_day_to_utc(2_460_001.1).unwrap().fixed_offset());
        assert_eq!(moon.moonrise.as_deref().unwrap(), expect_rise);
        assert_eq!(moon.moonset.as_deref().unwrap(), expect_set);
        assert_eq!(
            moon.moonrise_timestamp.unwrap(),
            julian_day_to_utc(2_460_000.6).unwrap().timestamp()
        );

        // Sun triple + day length (0.5 d = 43200 s, microsecond grid) and position.
        let sun = overview.sun.as_ref().unwrap();
        assert!(sun.sunrise.is_some() && sun.sunset.is_some() && sun.solar_noon.is_some());
        let day_micros = sun.day_length.unwrap().num_microseconds().unwrap();
        assert!(
            (day_micros - 43_200_000_000).abs() <= 20,
            "day {day_micros}"
        );
        let position = sun.position.as_ref().unwrap();
        assert!((position.distance.unwrap() - ASTRONOMICAL_UNIT_KM).abs() < 1.0);

        // Eclipse blocks carry type labels and truncated stamps.
        let solar = sun.next_solar_eclipse.as_ref().unwrap();
        assert_eq!(
            solar.eclipse_type.as_deref().unwrap(),
            "Total Solar Eclipse"
        );
        let lunar = moon.next_lunar_eclipse.as_ref().unwrap();
        assert_eq!(
            lunar.eclipse_type.as_deref().unwrap(),
            "Partial Lunar Eclipse"
        );

        // Location block echoes coordinates in source rendering.
        let location = overview.location.as_ref().unwrap();
        assert_eq!(location.latitude.as_deref().unwrap(), "0.0");
        assert!(!location.using_default_location.unwrap());
    }

    #[test]
    fn overview_uses_iso_instant_not_mutable_subject_julian_day() {
        for (utc_iso, local_iso, nanos) in [
            ("2023-02-25T01:12:00+00:00", "2023-02-25T01:12:00+00:00", 0),
            (
                "2023-02-25T01:12:00.123456Z",
                "2023-02-26T03:12:00+02:00", // UTC wins over a conflicting local day.
                123_456_000,
            ),
            (
                "",
                "2023-02-25T03:12:00.123456+02:00", // Empty UTC uses the local offset.
                123_456_000,
            ),
        ] {
            let mut subject = stub_subject();
            subject.iso_formatted_utc_datetime = utc_iso.to_owned();
            subject.iso_formatted_local_datetime = local_iso.to_owned();
            let expected_jd = julian_day_from_utc(2023, 2, 25, 1, 12, 0, nanos);
            let original_backend = ServiceProbe::quiet();
            let original =
                MoonPhaseDetailsFactory::from_subject(&original_backend, &subject, false, 0)
                    .unwrap();

            subject.julian_day += 40.0;
            let changed_jd = subject.julian_day;
            let backend = ServiceProbe::quiet();
            let changed =
                MoonPhaseDetailsFactory::from_subject(&backend, &subject, false, 0).unwrap();
            assert_eq!(changed, original, "ISO clocks {utc_iso:?} / {local_iso:?}");
            assert_eq!(subject.julian_day, changed_jd);
            assert_eq!(subject.iso_formatted_utc_datetime, utc_iso);
            assert_eq!(subject.iso_formatted_local_datetime, local_iso);

            // Every solver sample remains identical. The final position read
            // is the Sun distance, which is constant in the unchanged fixture.
            let trace = backend.trace.lock().unwrap();
            let original_trace = original_backend.trace.lock().unwrap();
            assert_eq!(trace.position_jds, original_trace.position_jds);
            assert_eq!(trace.position_jds.last().copied(), Some(expected_jd));
            assert_eq!(trace.equatorial_jd, Some(expected_jd));
            assert_eq!(trace.solar_eclipse_seed, Some(expected_jd));
            assert_eq!(trace.lunar_eclipse_seed, Some(expected_jd));
            assert!(changed.sun.as_ref().unwrap().position.is_some());
            let upcoming = changed
                .moon
                .detailed
                .as_ref()
                .unwrap()
                .upcoming_phases
                .as_ref()
                .unwrap();
            let new_moon = upcoming.new_moon.as_ref().unwrap();
            assert!(new_moon.last.is_some() && new_moon.next.is_some());
        }
    }

    #[test]
    fn sunrise_and_sunset_survive_transit_failure() {
        let backend = ServiceProbe {
            fail_transit: true,
            ..ServiceProbe::quiet()
        };
        let overview =
            MoonPhaseDetailsFactory::from_subject(&backend, &stub_subject(), false, 0).unwrap();
        let sun = overview.sun.as_ref().unwrap();
        let rise_utc = julian_day_to_utc(backend.linear.rise.unwrap()).unwrap();
        let set_utc = julian_day_to_utc(backend.linear.set.unwrap()).unwrap();
        assert_eq!(sun.sunrise, Some(rise_utc.fixed_offset()));
        assert_eq!(sun.sunset, Some(set_utc.fixed_offset()));
        assert_eq!(sun.day_length, Some(set_utc - rise_utc));
        assert!(sun.solar_noon.is_none());
        assert!(sun.position.is_some() && sun.next_solar_eclipse.is_some());
        assert!(overview.moon.moonrise.is_some() && overview.moon.moonset.is_some());
        assert_eq!(backend.trace.lock().unwrap().transit_calls, 1);
    }

    #[test]
    fn solar_noon_survives_rise_set_failure() {
        let backend = ServiceProbe {
            fail_pair: true,
            ..ServiceProbe::quiet()
        };
        let overview =
            MoonPhaseDetailsFactory::from_subject(&backend, &stub_subject(), false, 0).unwrap();
        let sun = overview.sun.as_ref().unwrap();
        let noon = julian_day_to_utc(backend.linear.transit.unwrap()).unwrap();
        assert!(sun.sunrise.is_none() && sun.sunset.is_none());
        assert!(sun.day_length.is_none());
        assert_eq!(sun.solar_noon, Some(noon.fixed_offset()));
        assert!(sun.position.is_some() && sun.next_solar_eclipse.is_some());
        assert!(overview.moon.moonrise.is_none() && overview.moon.moonset.is_none());
        assert!(overview.moon.phase.is_some());
        assert_eq!(backend.trace.lock().unwrap().transit_calls, 1);
    }

    #[test]
    fn moon_rise_set_does_not_request_unused_transit() {
        let backend = ServiceProbe {
            fail_transit: true,
            ..ServiceProbe::quiet()
        };
        let subject = stub_subject();
        let base_utc = parse_subject_utc(&MoonPhaseInput::from(&subject)).unwrap();
        let pair = moon_times(&backend, &MoonPhaseInput::from(&subject), &base_utc).unwrap();
        let rise = julian_day_to_utc(backend.linear.rise.unwrap()).unwrap();
        let set = julian_day_to_utc(backend.linear.set.unwrap()).unwrap();
        assert_eq!(
            pair,
            (
                Some((format_local_iso(&rise.fixed_offset()), unix_trunc(&rise))),
                Some((format_local_iso(&set.fixed_offset()), unix_trunc(&set))),
            )
        );
        assert_eq!(backend.trace.lock().unwrap().transit_calls, 0);
    }

    #[test]
    fn incomplete_sun_pair_keeps_transit() {
        let subject = stub_subject();
        let base_utc = parse_subject_utc(&MoonPhaseInput::from(&subject)).unwrap();
        for (rise, set) in [
            (None, Some(2_460_001.1)),
            (Some(2_460_000.6), None),
            (None, None),
        ] {
            let backend = Linear {
                rise,
                set,
                ..Linear::quiet()
            };
            let (sunrise, sunset, noon) =
                sun_times(&backend, &MoonPhaseInput::from(&subject), &base_utc).unwrap();
            assert!(sunrise.is_none() && sunset.is_none());
            assert_eq!(
                noon,
                Some(
                    julian_day_to_utc(backend.transit.unwrap())
                        .unwrap()
                        .fixed_offset()
                )
            );
        }
    }

    #[test]
    fn missing_lunar_phase_keeps_horizon_pair() {
        let mut subject = stub_subject();
        subject.lunar_phase = None;
        let overview =
            MoonPhaseDetailsFactory::from_subject(&Linear::quiet(), &subject, true, 2).unwrap();
        assert!(overview.moon.phase.is_none());
        assert!(overview.moon.detailed.is_none());
        assert!(overview.moon.moonrise.is_some());
        assert!(overview.moon.next_lunar_eclipse.is_none());
        assert_eq!(overview.location.as_ref().unwrap().precision.unwrap(), 2);
    }

    #[test]
    fn horizon_failure_drops_events_but_keeps_phase() {
        let backend = Linear {
            fail_horizon: true,
            ..Linear::quiet()
        };
        let overview =
            MoonPhaseDetailsFactory::from_subject(&backend, &stub_subject(), false, 0).unwrap();
        assert!(overview.moon.phase.is_some());
        assert!(overview.moon.moonrise.is_none());
        assert!(overview.moon.moonset.is_none());
        let sun = overview.sun.as_ref().unwrap();
        assert!(sun.sunrise.is_none() && sun.sunset.is_none() && sun.solar_noon.is_none());
        assert!(sun.day_length.is_none());
    }

    #[test]
    fn moonrise_outside_the_day_is_none() {
        let backend = Linear {
            rise: Some(2_460_001.7), // tomorrow: outside [midnight, next midnight)
            ..Linear::quiet()
        };
        let overview =
            MoonPhaseDetailsFactory::from_subject(&backend, &stub_subject(), false, 0).unwrap();
        assert!(overview.moon.moonrise.is_none());
        assert!(overview.moon.moonrise_timestamp.is_none());
        assert!(overview.moon.moonset.is_some());
    }

    #[test]
    fn midnight_sun_repair_pairs_forward() {
        let backend = Linear {
            rise: Some(2_460_000.6),
            set: Some(2_460_000.55), // precedes the rise: transition day
            pairing: true,
            repair_set: Some(2_460_001.0),
            ..Linear::quiet()
        };
        let overview =
            MoonPhaseDetailsFactory::from_subject(&backend, &stub_subject(), false, 0).unwrap();
        let sun = overview.sun.as_ref().unwrap();
        let rise = sun.sunrise.unwrap();
        let set = sun.sunset.unwrap();
        assert!(set > rise);
        // 0.4 d = 34560 s through the microsecond grid (endpoint
        // quantization shaves microseconds, never seconds).
        let pair_micros = (set - rise).num_microseconds().unwrap();
        assert!(
            (pair_micros - 34_560_000_000).abs() <= 20,
            "pair {pair_micros}"
        );
        let day_micros = sun.day_length.unwrap().num_microseconds().unwrap();
        assert!(
            (day_micros - 34_560_000_000).abs() <= 20,
            "day {day_micros}"
        );
    }
    /// Selected host bytes determine the civil date/boundary; an empty search
    /// path or a malformed selected file cannot fall back to embedded rules.
    #[test]
    fn civil_day_window_observes_owned_host_paths_and_load_absence() {
        let fixture = MoonTimezone::new("Etc/GMT-2", "Etc/UTC");
        let mut subject = stub_subject();
        subject.tz_str = "Etc/UTC".into();
        let base = parse_subject_utc(&MoonPhaseInput::from(&subject)).unwrap();
        let calls = std::cell::Cell::new(0);
        let day = civil_day_window_with_paths(&MoonPhaseInput::from(&subject), &base, || {
            calls.set(calls.get() + 1);
            fixture.paths()
        })
        .unwrap()
        .unwrap();
        let local = day.local(base).unwrap();
        assert_eq!(local.fixed_offset().offset().local_minus_utc(), 7200);
        assert_eq!((local.hour(), local.minute()), (3, 12));
        assert_eq!(day.opening, julian_day_from_utc(2023, 2, 24, 22, 0, 0, 0));
        assert_eq!(calls.get(), 1);
        let empty = crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
            std::ffi::OsStr::new(""),
        ));
        assert!(
            civil_day_window_with_paths(&MoonPhaseInput::from(&subject), &base, || empty)
                .unwrap()
                .is_none()
        );
        let fallback = MoonTimezone::new("Etc/UTC", "Etc/UTC");
        std::fs::write(&fixture.file, b"invalid selected TZif").unwrap();
        let mut paths = fixture.paths();
        paths.directories.push(fallback.directory.clone());
        assert!(
            civil_day_window_with_paths(&MoonPhaseInput::from(&subject), &base, || paths)
                .unwrap()
                .is_none()
        );
    }

    /// The shared midpoint choice opens folds at their first reading and gaps
    /// after the skipped hour; retained bytes serve the matching closing edge.
    #[test]
    fn civil_day_boundaries_share_host_fold_gap_and_plain_lmt_rules() {
        let mut subject = stub_subject();
        subject.tz_str = "Moon/Zone".into();
        for (source, base, opening, closing) in [
            (
                "America/Havana",
                // Exercise an established fold, independent of revised 2026 rules.
                "2025-11-02T16:00:00Z",
                julian_day_from_utc(2025, 11, 2, 4, 0, 0, 0),
                julian_day_from_utc(2025, 11, 3, 5, 0, 0, 0),
            ),
            (
                "America/Santiago",
                "2026-09-06T16:00:00Z",
                julian_day_from_utc(2026, 9, 6, 4, 0, 0, 0),
                julian_day_from_utc(2026, 9, 7, 3, 0, 0, 0),
            ),
        ] {
            let fixture = MoonTimezone::new(source, "Moon/Zone");
            let base = DateTime::parse_from_rfc3339(base)
                .unwrap()
                .with_timezone(&Utc);
            let calls = std::cell::Cell::new(0);
            let day = civil_day_window_with_paths(&MoonPhaseInput::from(&subject), &base, || {
                calls.set(calls.get() + 1);
                fixture.paths()
            })
            .unwrap()
            .unwrap();
            let local = day.local(base).unwrap();
            assert_eq!(day.opening, opening, "{source} opening");
            // Destroy the path after acquisition: both boundaries must use the
            // same already-owned rules, rather than load a new timezone object.
            std::fs::write(&fixture.file, b"replaced after zone acquisition").unwrap();
            assert_eq!(
                day.closing(&NativeCalendar).unwrap(),
                closing,
                "{source} closing"
            );
            assert_eq!(day.local(base).unwrap(), local);
            assert_eq!(calls.get(), 1);
        }

        let fixture = MoonTimezone::new("America/New_York", "Moon/Zone");
        subject.lng = 30.0;
        let base = DateTime::parse_from_rfc3339("1850-01-01T04:30:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let day =
            civil_day_window_with_paths(&MoonPhaseInput::from(&subject), &base, || fixture.paths())
                .unwrap()
                .unwrap();
        let local = day.local(base).unwrap();
        assert_eq!(local.offset().local_minus_utc(), -17_762);
        assert_eq!((local.year(), local.month(), local.day()), (1849, 12, 31));
        assert_eq!((local.hour(), local.minute(), local.second()), (23, 33, 58));
        assert_eq!(day.opening, julian_day_from_utc(1849, 12, 31, 4, 56, 2, 0));
    }

    /// A 25-hour day includes the opening and the extra hour, but not the next midnight.
    #[test]
    fn lunar_window_clips_at_real_midnights_across_a_fold() {
        let fixture = MoonTimezone::new("America/Havana", "Moon/Zone");
        let mut subject = MoonPhaseInput::from(&stub_subject());
        subject.tz_str = Some("Moon/Zone".into());
        let base = DateTime::parse_from_rfc3339("2025-11-02T16:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let mut backend = Linear {
            rise: Some(julian_day_from_utc(2025, 11, 2, 4, 0, 0, 0)),
            set: Some(julian_day_from_utc(2025, 11, 3, 5, 0, 0, 0)),
            ..Linear::quiet()
        };
        let (rise, set) =
            moon_times_with_paths(&backend, &subject, &base, || fixture.paths()).unwrap();
        assert!(rise.unwrap().0.ends_with("-04:00"));
        assert!(set.is_none());

        backend.set = Some(julian_day_from_utc(2025, 11, 3, 4, 30, 0, 0));
        let (_, set) =
            moon_times_with_paths(&backend, &subject, &base, || fixture.paths()).unwrap();
        assert!(set.unwrap().0.ends_with("-05:00"));
    }

    /// Both horizon consumers format through configured host rules; errors
    /// after a successful load must propagate instead of becoming no window.
    #[test]
    fn horizon_consumers_keep_selected_offsets_and_post_load_failures() {
        let fixture = MoonTimezone::new("Etc/GMT-2", "Etc/UTC");
        let subject = stub_subject();
        let base = parse_subject_utc(&MoonPhaseInput::from(&subject)).unwrap();
        let backend = Linear::quiet();
        let calls = std::cell::Cell::new(0);
        let (rise, set) =
            moon_times_with_paths(&backend, &MoonPhaseInput::from(&subject), &base, || {
                calls.set(calls.get() + 1);
                fixture.paths()
            })
            .unwrap();
        assert!(rise.unwrap().0.ends_with("+02:00"));
        assert!(set.unwrap().0.ends_with("+02:00"));
        assert_eq!(calls.get(), 1);
        let (rise, set, noon) =
            sun_times_with_paths(&backend, &MoonPhaseInput::from(&subject), &base, || {
                calls.set(calls.get() + 1);
                fixture.paths()
            })
            .unwrap();
        for local in [rise.unwrap(), set.unwrap(), noon.unwrap()] {
            assert_eq!(local.offset().local_minus_utc(), 7200);
        }
        assert_eq!(calls.get(), 2);

        // The TZif itself loads successfully. Its positive offset cannot fit
        // this already-representable UTC endpoint in chrono's civil calendar.
        // This is a native error-transport control, not a new Source date bound.
        let selected = fixture.paths().resolve("Etc/UTC").unwrap();
        let maximum = DateTime::<Utc>::MAX_UTC;
        let cause = match selected.civil_at(maximum) {
            Err(cause) => cause,
            Ok(_) => panic!("positive offset must overflow the maximum civil calendar"),
        };
        let expected = civil_day::zone_error(&selected, cause);
        let actual = civil_day_window_with_paths(&MoonPhaseInput::from(&subject), &maximum, || {
            fixture.paths()
        })
        .expect_err("loaded-zone conversion failure must not become no window");
        assert_eq!(actual, expected);
        let backend = ServiceProbe::quiet();
        assert_eq!(
            moon_times_with_paths(&backend, &MoonPhaseInput::from(&subject), &maximum, || {
                fixture.paths()
            })
            .unwrap_err(),
            expected
        );
        assert_eq!(
            sun_times_with_paths(&backend, &MoonPhaseInput::from(&subject), &maximum, || {
                fixture.paths()
            })
            .unwrap_err(),
            expected
        );
        assert_eq!(backend.trace.lock().unwrap().transit_calls, 0);
    }

    /// The Source calendar has no closing midnight after 9999-12-31.
    /// That error belongs only to the Moon handler; Sun services still run.
    #[test]
    fn last_civil_day_handles_closing_failure_only_for_moon() {
        let fixture = MoonTimezone::new("Etc/UTC", "Etc/UTC");
        let subject = stub_subject();
        let base = DateTime::parse_from_rfc3339("9999-12-31T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let day =
            civil_day_window_with_paths(&MoonPhaseInput::from(&subject), &base, || fixture.paths())
                .unwrap()
                .unwrap();
        assert!(day.closing(&NativeCalendar).is_err());
        let opening = day.opening;
        let mut backend = ServiceProbe::quiet();
        backend.linear.rise = Some(opening + 0.25);
        backend.linear.set = Some(opening + 0.75);
        backend.linear.transit = Some(opening + 0.5);
        assert_eq!(
            moon_times_with_paths(&backend, &MoonPhaseInput::from(&subject), &base, || fixture
                .paths())
            .unwrap(),
            (None, None)
        );
        assert!(backend.trace.lock().unwrap().horizon_bodies.is_empty());
        let (rise, set, noon) =
            sun_times_with_paths(&backend, &MoonPhaseInput::from(&subject), &base, || {
                fixture.paths()
            })
            .unwrap();
        for local in [rise.unwrap(), set.unwrap(), noon.unwrap()] {
            assert_eq!((local.year(), local.month(), local.day()), (9999, 12, 31));
        }
        let trace = backend.trace.lock().unwrap();
        assert_eq!(trace.horizon_bodies, [BodyId(0)]);
        assert_eq!(trace.transit_calls, 1);
    }

    /// Loaded-zone local projection and opening-UTC overflow propagate before
    /// backend work; the constructor's missing-key handler remains separate.
    #[test]
    fn civil_day_opening_calendar_errors_propagate_at_both_edges() {
        let mut subject = stub_subject();
        for (source, raw) in [
            // The local date fits, but its midnight is before UTC year 1.
            ("Etc/GMT-2", "0001-01-01T01:00:00Z"),
            // The input UTC date fits, but its local date is year 0/10000.
            ("Etc/GMT+12", "0001-01-01T01:00:00Z"),
            ("Etc/GMT-2", "9999-12-31T23:00:00Z"),
        ] {
            let fixture = MoonTimezone::new(source, "Etc/UTC");
            let base = DateTime::parse_from_rfc3339(raw)
                .unwrap()
                .with_timezone(&Utc);
            let error = civil_day_window_with_paths(&MoonPhaseInput::from(&subject), &base, || {
                fixture.paths()
            })
            .expect_err("opening conversion errors must not become no window");
            assert_eq!(
                error,
                KerykeionError::UnrepresentableInstant("date value out of range".into())
            );
            let backend = ServiceProbe::quiet();
            assert_eq!(
                moon_times_with_paths(&backend, &MoonPhaseInput::from(&subject), &base, || fixture
                    .paths())
                .unwrap_err(),
                error
            );
            assert_eq!(
                sun_times_with_paths(&backend, &MoonPhaseInput::from(&subject), &base, || fixture
                    .paths())
                .unwrap_err(),
                error
            );
            let trace = backend.trace.lock().unwrap();
            assert!(trace.horizon_bodies.is_empty());
            assert_eq!(trace.transit_calls, 0);
            drop(trace);
            subject.tz_str = "Missing/Zone".into();
            assert!(
                civil_day_window_with_paths(&MoonPhaseInput::from(&subject), &base, || fixture
                    .paths())
                .unwrap()
                .is_none()
            );
            subject.tz_str = "Etc/UTC".into();
        }

        // A valid last-day opening does not grant Sun events a year-10000
        // local projection. Noon conversion remains outside backend handlers.
        let fixture = MoonTimezone::new("Etc/GMT-2", "Etc/UTC");
        let base = DateTime::parse_from_rfc3339("9999-12-31T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let mut backend = ServiceProbe::quiet();
        backend.linear.rise = None;
        backend.linear.set = None;
        backend.linear.transit = Some(julian_day_from_utc(9999, 12, 31, 23, 0, 0, 0));
        assert_eq!(
            sun_times_with_paths(&backend, &MoonPhaseInput::from(&subject), &base, || fixture
                .paths())
            .unwrap_err(),
            KerykeionError::UnrepresentableInstant("date value out of range".into())
        );
        let trace = backend.trace.lock().unwrap();
        assert_eq!(trace.horizon_bodies, [BodyId(0)]);
        assert_eq!(trace.transit_calls, 1);
    }

    /// An isolated copy of host timezone data for native civil-day controls.
    struct MoonTimezone {
        directory: std::path::PathBuf,
        file: std::path::PathBuf,
    }
    impl MoonTimezone {
        /// Select a real TZif under an owned key; missing inputs fail setup.
        fn new(source: &str, key: &str) -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let directory = std::env::temp_dir().join(format!(
                "kerykeion-moon-zone-{}-{stamp}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            let file = directory.join(key);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::copy(
                std::path::Path::new("/usr/share/zoneinfo").join(source),
                &file,
            )
            .unwrap();
            Self { directory, file }
        }
        /// Search only this owned directory, with no package or embedded fallback.
        fn paths(&self) -> crate::foundation::host_timezone::HostTimezonePaths {
            crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
                self.directory.as_os_str(),
            ))
        }
    }
    impl Drop for MoonTimezone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }
}
