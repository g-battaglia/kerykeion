//! Center-free tropical equatorial Auto acquisition over the existing SDK hook.
//!
//! The existing Auto owner supplies intrinsic fast-error classification, late
//! selected-local admission and its native tail. This module only shapes that
//! single equatorial acquisition and reads its genuine published provenance.

use super::{EquatorialFullPosition, EquatorialRequest, LibEphemerisBackend, map_leb_error};
use crate::foundation::error::Result;
use libephemeris_core::constants::{FLG_EQUATORIAL, FLG_SPEED, FLG_SWIEPH};

impl LibEphemerisBackend {
    /// Acquire one center-free Auto equatorial UT state with its actual source.
    ///
    /// Common body/lunar/center admission precedes this private opt-in. The
    /// existing raw context retains configured mode/site, captured local root
    /// and sealed networking. Apply the same request observer policy, then run
    /// exactly one tropical equatorial acquisition with speeds through the
    /// existing Auto SDK hook. Angles/rates are degrees and degrees/day;
    /// distance/rate are AU and AU/day. No ecliptic transformation, extra tail,
    /// clock inversion, numerical reduction or error-text classification runs.
    ///
    /// A real native success must publish its source. Existing source mapping
    /// and the configured request determine requested-source truth without
    /// changing inventory/identity. Parent trace generation/events survive;
    /// otherwise an owned temporary trace is restored on every exit. Native
    /// first-leg/local/context/observer failures keep the existing mapper.
    /// Missing local coverage never opens a Horizons client.
    /// Planetocentric routing and Python logging remain separate; this opens no
    /// other typed service or generic context.
    pub(super) fn auto_typed_equatorial(
        &self,
        request: &EquatorialRequest,
        body: i32,
        lunar: bool,
    ) -> Result<EquatorialFullPosition> {
        let mut context = self.raw_position_context()?;
        if !lunar
            && request.perspective == crate::foundation::systems::Perspective::Topocentric
            && let Some(observer) = Self::topo_observer(self.effective_topo(request.observer))?
        {
            context.set_observer(observer);
        }
        let _scope = if libephemeris_core::trace::is_active() {
            None
        } else {
            self.owned_trace_scope()
        };
        let flags =
            FLG_SWIEPH | FLG_SPEED | FLG_EQUATORIAL | Self::center_flags(request.perspective);
        let session = libephemeris_core::native::Session::from_context(context);
        let values = super::auto::position(&session, request.julian_day, body, flags)
            .map_err(|error| map_leb_error("equatorial", request.julian_day, error))?;
        let (_, source, _) = super::horizons::successful_source(body)
            .map_err(|error| map_leb_error("equatorial", request.julian_day, error))?;
        Ok(EquatorialFullPosition {
            right_ascension: super::normalize(values[0]),
            declination: values[1],
            distance: values[2],
            ra_speed: values[3],
            dec_speed: values[4],
            distance_speed: values[5],
            source,
            source_is_requested: source == self.lifecycle.data_source(),
        })
    }
}
