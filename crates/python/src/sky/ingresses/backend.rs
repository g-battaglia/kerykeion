//! One captured typed longitude/calendar adapter for ingress searches.
use crate::convert::{
    callback_error,
    ephe::{CapturedEphe, CapturedPositions},
};
use crate::sky::geocentric::is_geocentric_longitude;
use kerykeion_core::backend::session::configuration::SessionConfiguration;
use kerykeion_core::sky::ingresses::{self, IngressBody, IngressEphemeris, ZodiacConfig};
use kerykeion_core::{KerykeionError, Result};
use pyo3::prelude::*;
use std::cell::Cell;

pub(super) struct Search<'a, 'py> {
    captured: &'a CapturedEphe<'py>,
    positions: CapturedPositions<'a, 'py>,
    /// Public flags of every longitude read.
    flags: i32,
    recoverable: Cell<bool>,
}
impl<'a, 'py> Search<'a, 'py> {
    pub(super) fn new(captured: &'a CapturedEphe<'py>, config: &ZodiacConfig) -> PyResult<Self> {
        let provider = &captured.provider;
        let flags = provider.getattr("FLG_SWIEPH")?.extract::<i32>()?
            | provider.getattr("FLG_SPEED")?.extract::<i32>()?
            | if config.zodiac == kerykeion_core::foundation::enums::ZodiacType::Sidereal {
                provider.getattr("FLG_SIDEREAL")?.extract::<i32>()?
            } else {
                0
            };
        let options = SessionConfiguration {
            zodiac_type: Some(config.zodiac.as_str().to_owned()),
            sidereal_mode: config.sidereal.map(|mode| mode.as_str().to_owned()),
            perspective_type: Some("Apparent Geocentric".into()),
            ..Default::default()
        };
        Ok(Self {
            captured,
            positions: captured.positions(flags, options)?,
            flags,
            recoverable: Cell::new(true),
        })
    }

    pub(super) fn finish(self) -> PyResult<()> {
        self.positions.finish()
    }
}
impl IngressEphemeris for Search<'_, '_> {
    /// The unchanged native service reports real positions; a replaced one may
    /// not, and neither do other flags in the public constants.
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<kerykeion_core::backend::ContinuousMotion> {
        let is_native = self.captured.original("calc_ut") && is_geocentric_longitude(self.flags);
        is_native
            .then(|| self.captured.continuous_motion(range, complete_reads))
            .flatten()
    }
    fn longitude(&self, day: f64, body: IngressBody) -> Result<f64> {
        self.recoverable.set(true);
        let read = || -> PyResult<f64> {
            let (words, _) = self.positions.calc_ut(day, body.id.raw())?;
            words.first().copied().ok_or_else(|| {
                pyo3::exceptions::PyIndexError::new_err("position coordinate sequence is empty")
            })
        };
        read().map_err(|error| {
            self.recoverable.set(
                error.is_instance_of::<pyo3::exceptions::PyException>(self.captured.provider.py()),
            );
            callback_error(error)
        })
    }
    fn iso_utc(&self, day: f64) -> Result<String> {
        kerykeion_core::techniques::predictive::jd_to_iso_utc_with_calendar(self.captured, day)
    }
    fn edge_error_recoverable(&self) -> bool {
        self.recoverable.get()
    }
    fn longitude_failure(&self, day: f64, error: KerykeionError) -> KerykeionError {
        if self.recoverable.get() {
            ingresses::longitude_callback_failure(day, error)
        } else {
            error
        }
    }
}
