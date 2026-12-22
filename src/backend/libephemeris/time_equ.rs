//! Equation of time over the selected native data and clock.

use crate::backend::libephemeris::{FacadePositionError, LibEphemerisBackend, map_leb_error};
use crate::foundation::error::Result;

impl LibEphemerisBackend {
    /// Return apparent minus mean solar time in days at a UT Julian day.
    ///
    /// # Errors
    /// Reports input, provider and clock failures through the Core error category.
    pub fn time_equ_raw(&self, jd_ut: f64) -> Result<f64> {
        self.time_equ_observed(jd_ut)
            .map_err(FacadePositionError::into_domain)
    }

    /// Return the equation of time in days, retaining the SDK's solar coverage window.
    ///
    /// Sealed LEB uses the complete native operation. Other modes keep their
    /// configured Sun and clock reads at the supplied UT Julian day.
    ///
    /// # Errors
    /// Preserves the native range diagnostic when the Sun cannot be read.
    /// Invalid inputs, setup and other calculation failures remain Core errors.
    pub fn time_equ_observed(&self, jd_ut: f64) -> std::result::Result<f64, FacadePositionError> {
        if self.lifecycle.requested_mode() == crate::backend::diagnostics::LebCalculationMode::Leb {
            return crate::backend::libephemeris::primary_session(self.raw_position_context()?)?
                .time_equ(jd_ut)
                .map(|result| result.days)
                .map_err(|error| {
                    match crate::backend::libephemeris::mapping::native_cause(&error) {
                        Some(
                            cause @ libephemeris_core::errors::Error::NonFiniteArgument { .. },
                        ) => crate::KerykeionError::value_error(cause.to_string()).into(),
                        _ => FacadePositionError::calculation("equation of time", jd_ut, error),
                    }
                });
        }
        use crate::backend::TimeAngleService;
        // The solar read is internal: do not expose position-only admission
        // errors in place of the clock's existing Core diagnostic.
        let (sun, _) = self
            .calc_ut_observed(jd_ut, 0, 2048)
            .map_err(|error| match error {
                FacadePositionError::Range(_) => error,
                other => FacadePositionError::Calculation(other.into_domain()),
            })?;
        let gast = self.greenwich_sidereal_time_hours(jd_ut)?;
        Self::time_equ_components_raw(jd_ut, sun[0], gast).map_err(Into::into)
    }

    /// Return equation of time in days from actual apparent Sun RA and GAST.
    ///
    /// Input UT Julian days, Sun right ascension in degrees and Greenwich
    /// apparent sidereal hours come from the selected native public providers.
    /// Delegate their words to the producer's `time_equ_injected` kernel: RA/15,
    /// signed UT-day fmod, apparent-minus-mean normalization into [-12,12]
    /// hours, then divide by 24. Positive means the sundial is ahead. This pure
    /// normalization acquires no data, image or clock; provider configuration
    /// and original callback ordering remain the caller's responsibility.
    ///
    /// # Errors
    /// Native nonfinite/domain errors propagate without fitted astronomy or
    /// stronger scientific/clock precision guarantees.
    ///
    /// ```
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// let days = LibEphemerisBackend::time_equ_components_raw(2451545.0, 0.0, 18.0).unwrap();
    /// assert_eq!(days, -0.25);
    /// ```
    pub fn time_equ_components_raw(jd_ut: f64, sun_ra_deg: f64, gast_hours: f64) -> Result<f64> {
        libephemeris_core::time::time_equ_injected(jd_ut, |_| Ok(sun_ra_deg), |_| Ok(gast_hours))
            .map_err(|error| map_leb_error("equation of time", jd_ut, error))
    }
}
