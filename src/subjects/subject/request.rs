//! Complete, owned inputs for the numerical subject executor.
//!
//! This module deliberately contains no clock, timezone lookup, transport or
//! environment access. Public legacy inputs remain permissive; only their
//! resolved values cross this boundary. Julian days retain the backend's UT
//! convention, including the separate Julian-calendar BCE path.

use super::{BirthData, ChartConfiguration};
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::SiderealMode;
use crate::foundation::time::ResolvedMoment;
use crate::subjects::location::LocationData;

/// Requested enrichments, without unresolved date/location/network input.
#[derive(Debug, Clone)]
pub(super) struct EnrichmentOptions {
    /// Include the geocentric lunar-phase summary.
    pub(super) calculate_lunar_phase: bool,
    /// Include essential dignities.
    pub(super) calculate_dignities: bool,
    /// Include the nakshatra division.
    pub(super) calculate_nakshatra: bool,
    /// Rotation for non-sidereal nakshatras; absent preserves the legacy rule.
    pub(super) nakshatra_ayanamsa: Option<SiderealMode>,
    /// Include diurnal sectors and their ring.
    pub(super) calculate_gauquelin: bool,
    /// Include the local horizon projection.
    pub(super) calculate_local_space: bool,
    /// Include the four nutation/obliquity words.
    pub(super) calculate_nutation: bool,
}

impl From<&BirthData> for EnrichmentOptions {
    /// Copy only calculation options, never the unresolved ingress fields.
    fn from(data: &BirthData) -> Self {
        Self {
            calculate_lunar_phase: data.calculate_lunar_phase,
            calculate_dignities: data.calculate_dignities,
            calculate_nakshatra: data.calculate_nakshatra,
            nakshatra_ayanamsa: data.nakshatra_ayanamsa,
            calculate_gauquelin: data.calculate_gauquelin,
            calculate_local_space: data.calculate_local_space,
            calculate_nutation: data.calculate_nutation,
        }
    }
}

/// Complete civil labels associated with a resolved astronomical instant.
///
/// Years use astronomical numbering. BCE labels describe the Julian-calendar
/// local mean time branch, not a chrono Gregorian date. These labels are
/// retained for output; they are never used to resolve the instant again.
#[derive(Debug, Clone)]
pub(super) struct CivilLabels {
    /// Astronomical year, including zero and negative years.
    pub(super) year: i32,
    /// Month in 1–12.
    pub(super) month: u8,
    /// Calendar-validated day.
    pub(super) day: u8,
    /// Local hour in 0–23.
    pub(super) hour: u8,
    /// Local minute in 0–59.
    pub(super) minute: u8,
    /// Local second in 0–59.
    pub(super) seconds: u8,
    /// Weekday in the source's English spelling.
    pub(super) day_of_week: String,
}

/// Owned request created only by resolution inside the subject module.
///
/// Configuration and civil time are checked before construction. Location is
/// already prepared, point/star redirects already decided, and the instant
/// carries its output strings. This promises numerical preconditions, not
/// validation of arbitrary mutable external subject models. No final model
/// validator is silently moved into this type.
#[derive(Debug, Clone)]
pub(super) struct ResolvedSubjectRequest {
    /// User-visible subject label.
    pub(super) name: String,
    /// Prepared location and original timezone label.
    pub(super) location: LocationData,
    /// Validated/defaulted chart geometry.
    pub(super) config: ChartConfiguration,
    /// Civil labels, resolved once.
    pub(super) civil: CivilLabels,
    /// Julian day (UT), local and UTC output strings.
    pub(super) moment: ResolvedMoment,
    /// Requested regular points after perspective filtering.
    pub(super) active_points: Vec<AstrologicalPoint>,
    /// Separate fixed-star names, including legacy redirects.
    pub(super) fixed_stars: Vec<String>,
    /// Optional calculation choices.
    pub(super) enrichments: EnrichmentOptions,
}
