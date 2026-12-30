//! Geocentric longitude searches. Times are UT Julian days, angles are degrees.
//!
//! A contact is a point, never a zero-duration interval. Windows use half-open
//! time bounds. The UTC labels are rounded for display only; compare Julian days.

use super::mundane_aspects::{MundaneAspectFactory, MundaneBody, MundaneEphemeris, mundane_body};
use crate::techniques::predictive::{jd_to_iso_utc, validate_julian_bounds};
use crate::{KerykeionError, Result};
use serde::{Deserialize, Serialize};

mod scan;
#[cfg(test)]
mod tests;

/// A fixed zodiacal longitude or a second transiting body.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Target {
    /// A longitude in `[0, 360)`.
    Fixed(f64),
    /// A canonical mundane body name, distinct from the source.
    Moving(String),
}

/// A single condition on a body's longitude, independent of any chart.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    /// All contacts with one degree, including a stationary touch.
    Crossing {
        /// Absolute zodiacal longitude.
        longitude: f64,
    },
    /// A directed arc, increasing through zero when `start > end`.
    Arc {
        /// First boundary in degrees.
        start: f64,
        /// Last boundary in degrees, distinct from `start`.
        end: f64,
    },
    /// Either orientation of an angular separation.
    Aspect {
        /// The other body or a fixed longitude.
        target: Target,
        /// Unsigned separation, from 0 to 180 degrees.
        angle: f64,
        /// Symmetric tolerance. Zero requests contacts only.
        orb: f64,
    },
}

/// An instant, with a display label distinct from the numerical search key.
#[derive(Debug, Clone, Serialize)]
pub struct Instant {
    /// Full-precision UT Julian day.
    pub jd: f64,
    /// Gregorian UTC timestamp rounded to the nearest second.
    pub iso_utc: String,
}

impl Instant {
    /// Format only instants returned to the caller, not intermediate samples.
    fn new(jd: f64) -> Result<Self> {
        Ok(Self {
            jd,
            iso_utc: jd_to_iso_utc(jd)?,
        })
    }
}

/// A verified equality, not merely a local minimum inside an orb.
#[derive(Debug, Serialize)]
pub struct Contact {
    /// Time of equality.
    pub at: Instant,
    /// Absolute source longitude at the contact.
    pub longitude: f64,
    /// Source speed in degrees/day; negative means retrograde.
    pub speed: f64,
    /// Signed speed of the source relative to its target, in degrees/day.
    pub relative_speed: f64,
    /// True when the relative motion reverses at the contact.
    pub tangent: bool,
    /// Absolute angular error in degrees after refinement.
    pub residual: f64,
}

/// Part of a window with monotonic distance to the exact aspect.
#[derive(Debug, Serialize)]
pub struct Phase {
    /// Inclusive start in UT Julian days.
    pub start_jd: f64,
    /// Exclusive end in UT Julian days.
    pub end_jd: f64,
    /// True while the absolute angular error decreases.
    pub applying: bool,
}

/// A maximal continuous stay within a directed arc or aspect orb.
#[derive(Debug, Serialize)]
pub struct Window {
    /// Inclusive start within the requested range.
    pub start: Instant,
    /// Exclusive end within the requested range.
    pub end: Instant,
    /// The range begins inside the condition, not at a detected boundary.
    pub clipped_start: bool,
    /// The range ends inside the condition, not at a detected boundary.
    pub clipped_end: bool,
    /// Closest approach in the closure of an aspect window, not a contact claim.
    pub closest: Option<Instant>,
    /// Orb at closest approach, absent for arcs.
    pub minimum_orb: Option<f64>,
    /// Applying/separating spans, empty for arcs.
    pub phases: Vec<Phase>,
}

/// Ordered results for one condition on `[start_jd, end_jd)`.
#[derive(Debug, Serialize)]
pub struct LongitudeEvents {
    /// Inclusive lower bound.
    pub start_jd: f64,
    /// Exclusive upper bound.
    pub end_jd: f64,
    /// Exact instants for crossings and aspects; arcs have no central contact.
    pub contacts: Vec<Contact>,
    /// Arc or nonzero-orb windows, including those without a perfection.
    pub windows: Vec<Window>,
}

/// Use the same public error category for all inadmissible queries.
fn invalid(message: &str) -> KerykeionError {
    KerykeionError::ApplicationError(message.into())
}

/// Resolve a moving point without substituting a default planet.
fn body(name: &str) -> Result<MundaneBody> {
    mundane_body(name).ok_or_else(|| invalid(&format!("Unsupported longitude body: {name}")))
}

/// Accept finite, canonical degrees only, including zero but excluding 360.
fn degree(value: f64) -> Result<f64> {
    if !(0.0..360.0).contains(&value) {
        return Err(invalid("Longitude must be in [0, 360) degrees"));
    }
    Ok(value)
}

impl Condition {
    /// Resolve both operands before the first ephemeris call.
    fn operands(&self, source: MundaneBody) -> Result<(Option<MundaneBody>, f64)> {
        match self {
            Self::Crossing { longitude } => Ok((None, degree(*longitude)?)),
            Self::Arc { start, end } => {
                if degree(*start)? == degree(*end)? {
                    return Err(invalid("Arc endpoints must be distinct"));
                }
                Ok((None, 0.0))
            }
            Self::Aspect { target, angle, orb } => {
                if !(0.0..=180.0).contains(angle) || !(0.0..=180.0).contains(orb) {
                    return Err(invalid("Aspect angle and orb must be in [0, 180] degrees"));
                }
                match target {
                    Target::Fixed(lon) => Ok((None, degree(*lon)?)),
                    Target::Moving(name) => {
                        let target = body(name)?;
                        if target.name == source.name {
                            return Err(invalid("Aspect bodies must be distinct"));
                        }
                        Ok((Some(target), 0.0))
                    }
                }
            }
        }
    }

    /// Search an ISO range. A date-only end includes the whole UTC day.
    ///
    /// # Errors
    /// Rejects invalid timestamps and propagates [`Self::from_julian_day`] errors.
    pub fn from_iso_range(
        &self,
        sky: &impl MundaneEphemeris,
        source: &str,
        start: &str,
        end: &str,
    ) -> Result<LongitudeEvents> {
        let (start, end) = MundaneAspectFactory::iso_range_bounds(start, end)?;
        self.from_julian_day(sky, source, start, end)
    }

    /// Find all contacts and windows in a half-open UT Julian day range.
    ///
    /// # Errors
    /// Rejects ranges longer than 36,525 days, invalid geometry, unsupported
    /// bodies, invalid samples and failed ephemeris or refinement operations.
    pub fn from_julian_day(
        &self,
        sky: &impl MundaneEphemeris,
        source: &str,
        start: f64,
        end: f64,
    ) -> Result<LongitudeEvents> {
        validate_julian_bounds(start, end)?;
        if end <= start || end - start > 36_525.0 {
            return Err(invalid("Longitude search requires 0 < days <= 36525"));
        }
        // At extreme finite magnitudes a quarter-day step can round back
        // to the same date, preventing the grid scan from advancing.
        if start.abs().max(end.abs()) >= 2.0_f64.powi(51) {
            return Err(invalid("Julian days too large for a six-hour search grid"));
        }
        let source = body(source)?;
        let (target, fixed) = self.operands(source)?;
        scan::search(sky, source, target, fixed, self, start, end)
    }
}
