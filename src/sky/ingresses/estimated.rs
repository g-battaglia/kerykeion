//! Ingress searches that read only the samples whose sign is in doubt.
//!
//! The scan compares each longitude with multiples of 30 degrees and uses nothing
//! else of its value. An estimate whose error cannot reach the nearest multiple
//! therefore selects the same cells, midpoints and instants as a real read.
use super::{INGRESS_PLANETS, IngressBody, IngressEphemeris, Result};
use crate::KerykeionError;
use crate::sky::smooth_motion::{SmoothReads, SolarRegion, motion_bounds};
use std::cell::RefCell;

/// Answers longitudes from earlier reads when their sign is proved.
struct Estimated<'a, E: ?Sized> {
    provider: &'a E,
    /// Range whose ends are served; a probe outside it may fail.
    served: [f64; 2],
    /// Absent when every sample must be read from the provider.
    reads: Option<RefCell<SmoothReads>>,
}

impl<E: IngressEphemeris + ?Sized> Estimated<'_, E> {
    fn read(&self, julian_day: f64, body: IngressBody) -> Result<f64> {
        let longitude = self.provider.longitude(julian_day, body)?;
        if let Some(reads) = &self.reads {
            reads.borrow_mut().record(julian_day, longitude);
        }
        Ok(longitude)
    }
}

impl<E: IngressEphemeris + ?Sized> IngressEphemeris for Estimated<'_, E> {
    fn longitude(&self, julian_day: f64, body: IngressBody) -> Result<f64> {
        if let Some(reads) = &self.reads {
            let reads = reads.borrow();
            if let Some(longitude) = reads.known(julian_day) {
                return Ok(longitude);
            }
            if (self.served[0]..=self.served[1]).contains(&julian_day)
                && let Some(estimate) = reads.estimate(julian_day)
            {
                let within_sign = estimate.value.rem_euclid(30.0);
                if within_sign.min(30.0 - within_sign) > estimate.error {
                    return Ok(estimate.value);
                }
            }
        }
        self.read(julian_day, body)
    }
    fn iso_utc(&self, julian_day: f64) -> Result<String> {
        self.provider.iso_utc(julian_day)
    }
    fn edge_error_recoverable(&self) -> bool {
        self.provider.edge_error_recoverable()
    }
    fn longitude_failure(&self, day: f64, error: KerykeionError) -> KerykeionError {
        self.provider.longitude_failure(day, error)
    }
}

/// Run one body's search over estimates, or over `provider` itself.
///
/// Both range ends are read first: with them served, every skipped sample would
/// have been served too. Any failure repeats the search with all of its reads, so
/// errors keep their instant and text.
pub(super) fn with_estimates<E: IngressEphemeris + ?Sized, T>(
    provider: &E,
    body: IngressBody,
    (start, end): (f64, f64),
    search: impl Fn(&dyn IngressEphemeris) -> Result<T>,
) -> Result<T> {
    let bounds = provider
        .follows_physical_motion()
        .then(|| motion_bounds(body.id, [start, end]))
        .flatten();
    if let Some(bounds) = bounds {
        let attempt = || {
            let solar = if bounds.bent_by_sun {
                let sun = provider.longitude(start, INGRESS_PLANETS[0])?;
                Some(SolarRegion::from_sun(start, sun))
            } else {
                None
            };
            let estimated = Estimated {
                provider,
                served: [start, end],
                reads: Some(RefCell::new(SmoothReads::longitudes(bounds, solar))),
            };
            estimated.read(end, body)?;
            estimated.read(start, body)?;
            search(&estimated)
        };
        match attempt() {
            Err(error) if !error.is_interruption() => {}
            outcome => return outcome,
        }
    }
    search(&Estimated {
        provider,
        served: [start, end],
        reads: None,
    })
}
