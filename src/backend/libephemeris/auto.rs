//! Synchronous Auto positions through the native Session provider chain.
//!
//! The SDK owns LEB admission, local JPL selection, clocks and diagnostics.
//! Core 2 no longer consults Horizons in Auto. Without the optional analytical
//! coefficients, an exhausted local route returns the native error.

use super::{EclipticPosition, LibEphemerisBackend, PositionRequest, map_leb_error};
use libephemeris_core::errors::Result;
use libephemeris_core::native::Session;

/// Read six native coordinates and rates at a UT1 Julian day in the requested frame.
pub(super) fn position(session: &Session, jd: f64, body: i32, flags: i32) -> Result<[f64; 6]> {
    Ok(session.calc_ut(jd, body, flags)?.values)
}

impl LibEphemerisBackend {
    /// Read only the ecliptic place of an apparent geocentric Auto request.
    ///
    /// Longitude searches use neither the declination nor the source label of
    /// [`Self::auto_typed_position`]. The session, flags and native call are the
    /// same, so coordinates, rates and failures are the same too.
    pub(super) fn auto_ecliptic_position(
        &self,
        request: &PositionRequest,
        body: i32,
        sidereal: Option<(i32, f64, f64)>,
    ) -> crate::foundation::error::Result<[f64; 6]> {
        let session = self.planetary_session(sidereal, None)?;
        let flags = libephemeris_core::constants::FLG_SWIEPH
            | libephemeris_core::constants::FLG_SPEED
            | Self::center_flags(request.perspective)
            | if sidereal.is_some() {
                libephemeris_core::constants::FLG_SIDEREAL
            } else {
                0
            };
        position(&session, request.julian_day, body, flags)
            .map_err(|error| map_leb_error("position", request.julian_day, error))
    }

    /// Project a center-free typed Auto position through its actual native legs.
    ///
    /// Existing request/body/center admission precedes this opt-in. Configure the
    /// same request/retained raw sidereal selection and site over bound LEB, then
    /// consume the already captured local root only after an eligible SDK fast
    /// miss. Ecliptic angles/speeds are degrees/day, distance/rate AU and AU/day;
    /// declination remains a separate tropical equatorial UT read. No clocks,
    /// frames, numerical reductions or provenance labels are fitted.
    ///
    /// A genuine successful ecliptic trace supplies source/grade before the
    /// equatorial tail can update it. Parent trace token/events are preserved;
    /// an otherwise inactive scope is restored on success/error. Only a served
    /// LEB first leg matches Auto's configured LEB request; actual local/native
    /// sources remain distinct. Configured `DataIdentity`/inventory is unchanged.
    /// Closed/data/observer/frame/trace failures propagate without fake sources.
    /// Planetocentric routes remain separately scoped. Neither read opens a
    /// Horizons client when local coverage is missing.
    pub(super) fn auto_typed_position(
        &self,
        request: &PositionRequest,
        body: i32,
        lunar: bool,
        sidereal: Option<(i32, f64, f64)>,
    ) -> crate::foundation::error::Result<EclipticPosition> {
        let request_site = (!lunar
            && request.perspective == crate::foundation::systems::Perspective::Topocentric)
            .then(|| self.effective_topo(request.observer))
            .flatten();
        let session = self.planetary_session(sidereal, request_site)?;
        let _scope = if libephemeris_core::trace::is_active() {
            None
        } else {
            self.owned_trace_scope()
        };
        let base = libephemeris_core::constants::FLG_SWIEPH
            | libephemeris_core::constants::FLG_SPEED
            | Self::center_flags(request.perspective);
        let flags = base
            | if sidereal.is_some() {
                libephemeris_core::constants::FLG_SIDEREAL
            } else {
                0
            };
        let ecliptic = position(&session, request.julian_day, body, flags)
            .map_err(|error| map_leb_error("position", request.julian_day, error))?;
        let (label, source, _) = super::horizons::successful_source(body)
            .map_err(|error| map_leb_error("position", request.julian_day, error))?;
        let equatorial = position(
            &session,
            request.julian_day,
            body,
            base | libephemeris_core::constants::FLG_EQUATORIAL,
        )
        .map_err(|error| map_leb_error("position", request.julian_day, error))?;
        Ok(EclipticPosition {
            longitude: super::normalize(ecliptic[0]),
            latitude: ecliptic[1],
            distance: ecliptic[2],
            longitude_speed: ecliptic[3],
            latitude_speed: ecliptic[4],
            distance_speed: ecliptic[5],
            declination: equatorial[1],
            source,
            precision_class: super::horizons::native_precision_class(&label),
            source_is_requested: source == self.lifecycle.data_source(),
        })
    }
}
