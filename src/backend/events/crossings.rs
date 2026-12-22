//! Typed crossing request admission over the existing backend search services.
use crate::backend::session::configuration::{
    RequestFrame, RequestOptions, SessionConfiguration, admit_request_frame,
    resolve_request_options,
};
use crate::backend::{LunarNodeCrossing, ReturnCrossingRequest, ReturnCrossingService};
use crate::configuration::settings::{BodyId, STANDARD_PLANETS_ORDERED};
use crate::foundation::error::{KerykeionError, Result};

/// Operands for a raw longitude search on the selected native session.
#[derive(Debug, Clone, Copy)]
pub struct RawLongitudeCrossing {
    /// Target longitude in the units admitted by the selected native operation.
    pub target: f64,
    /// Seed Julian day on the selected clock.
    pub day: f64,
    /// Native source and position flags.
    pub flags: i32,
    /// Whether to search backward where the selected native operation admits it.
    pub backwards: bool,
    /// Select TT when true and UT when false.
    pub tt: bool,
}

/// Build one forward crossing request from the declared public options.
/// Days are UT, targets and observer coordinates are degrees, altitude metres.
/// Invalid finite/domain/configuration inputs retain their existing diagnostics.
pub fn request(
    julian_day: f64,
    target_longitude: f64,
    options: RequestOptions,
) -> Result<ReturnCrossingRequest> {
    if !julian_day.is_finite() || !target_longitude.is_finite() {
        return Err(KerykeionError::InvalidConfiguration(
            "julian_day and target_longitude must be finite numbers".into(),
        ));
    }
    let RequestFrame {
        zodiac,
        perspective,
        sidereal,
        observer,
    } = admit_request_frame(options)?;
    Ok(ReturnCrossingRequest {
        julian_day,
        target_longitude,
        zodiac,
        sidereal,
        custom_ayanamsa_t0: options.epoch,
        custom_ayanamsa_ayan_t0: options.offset,
        perspective,
        observer,
        backwards: false,
    })
}

/// Resolve public convenience options against one captured active session.
/// A direct setter's observer is retained; explicit mode parameters belong to
/// that mode and never inherit another mode's epoch or offset.
pub fn configured_request(
    day: f64,
    target: f64,
    options: &SessionConfiguration,
    active: Option<&SessionConfiguration>,
    observer: Option<(f64, f64, f64)>,
) -> Result<ReturnCrossingRequest> {
    let options = resolve_request_options(options, active, observer)?;
    request(day, target, options)
}

/// Validate convenience configuration before body and date/target admission.
pub fn configured_heliocentric_request(
    day: f64,
    target: f64,
    body_id: i32,
    options: &SessionConfiguration,
    active: Option<&SessionConfiguration>,
    observer: Option<(f64, f64, f64)>,
) -> Result<(ReturnCrossingRequest, BodyId)> {
    let options = resolve_request_options(options, active, observer)?;
    let body = body(body_id)?;
    let request = request(day, target, options)?;
    Ok((request, body))
}

/// Read one forward solar or lunar longitude crossing with no engine fallback.
pub fn longitude(
    backend: &(impl ReturnCrossingService + ?Sized),
    request: &ReturnCrossingRequest,
    solar: bool,
) -> Result<f64> {
    if solar {
        backend.solar_crossing(request)
    } else {
        backend.lunar_crossing(request)
    }
}

/// Admit the public directly calculable body number before a heliocentric read.
pub fn body(body: i32) -> Result<BodyId> {
    if STANDARD_PLANETS_ORDERED.iter().any(|(_, id)| *id == body) || body == 56 {
        Ok(BodyId(body))
    } else {
        Err(KerykeionError::InvalidConfiguration(format!(
            "unknown body id {body}: expected a directly-calculable Swiss body number"
        )))
    }
}

/// Read one heliocentric crossing after the canonical body has been admitted.
pub fn heliocentric(
    backend: &(impl ReturnCrossingService + ?Sized),
    request: &ReturnCrossingRequest,
    body: BodyId,
) -> Result<f64> {
    backend.heliocentric_crossing(request, body)
}

/// Read a default tropical geocentric node crossing, ignoring an outer frame.
/// The result contains UT Julian day, longitude and latitude in degrees.
pub fn lunar_node(
    backend: &(impl ReturnCrossingService + ?Sized),
    day: f64,
) -> Result<LunarNodeCrossing> {
    if !day.is_finite() {
        return Err(KerykeionError::InvalidConfiguration(
            "julian_day must be a finite number".into(),
        ));
    }
    backend.lunar_node_crossing(&request(day, 0.0, RequestOptions::default())?)
}

/// Admit the existing experimental degree/radian target and native raw mask.
/// This is only facade argument policy; the selected backend owns the solver.
pub fn experimental_target(target: f64, flags: i32) -> (f64, i32) {
    let (target, flags) = if flags & 8192 != 0 {
        (target.to_degrees(), flags & !8192)
    } else {
        (target, flags)
    };
    (target.rem_euclid(360.0), flags)
}

/// Describe only the existing public raw missing-observer guards.
/// Solar/lunar TT entries retain their native domain validation instead.
pub fn missing_observer(
    solar: Option<bool>,
    tt: bool,
    flags: i32,
    observer: Option<(f64, f64, f64)>,
) -> Option<&'static str> {
    if flags & 32768 == 0 || observer.is_some() {
        return None;
    }
    match (solar, tt) {
        (None, _) => Some("mooncross_node: geographic position has not been set"),
        (Some(true), false) => Some("swisseph.solcross_ut: geographic position has not been set"),
        (Some(false), false) => Some("mooncross_ut: geographic position has not been set"),
        _ => None,
    }
}

/// Decode only the existing public experimental text direction spellings.
/// Invalid words return the established application diagnostic.
pub fn direction_word(word: &str) -> std::result::Result<bool, String> {
    match word.trim().to_lowercase().as_str() {
        "backward" | "backwards" | "true" | "1" => Ok(true),
        "forward" | "forwards" | "false" | "0" | "" => Ok(false),
        _ => Err(format!(
            "invalid backwards value {}: expected a bool, an int, or one of 'backward'/'backwards'/'true'/'1' (backward search) or 'forward'/'forwards'/'false'/'0'/'' (forward search)",
            crate::foundation::utilities::python_repr_str(word)
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::systems::SiderealMode;
    #[test]
    fn configured_options_inherit_only_the_captured_session() {
        let active = SessionConfiguration {
            zodiac_type: Some("Sidereal".into()),
            sidereal_mode: Some("USER".into()),
            custom_ayanamsa_t0: Some(2451545.),
            custom_ayanamsa_ayan_t0: Some(23.5),
            perspective_type: Some("Topocentric".into()),
            topo: Some((12.5, 41.9, 100.)),
        };
        let resolved = configured_request(
            2451545.,
            90.,
            &SessionConfiguration::default(),
            Some(&active),
            None,
        )
        .unwrap();
        assert_eq!(resolved.sidereal, Some(SiderealMode::User));
        assert_eq!(resolved.custom_ayanamsa_t0, Some(2451545.));
        assert_eq!(resolved.observer, active.topo);
        let explicit = SessionConfiguration {
            sidereal_mode: Some("USER".into()),
            ..SessionConfiguration::default()
        };
        assert!(configured_request(2451545., 90., &explicit, Some(&active), None).is_err());
        assert!(body(9999).is_err());
        assert_eq!(body(56).unwrap(), BodyId(56));
    }
}
