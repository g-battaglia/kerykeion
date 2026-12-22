//! Typed physical horizon requests shared by public facades and sessions.
//!
//! Dates are UT Julian days and geographic angles are north/east degrees.
//! Existing backend services own all astronomy; this module owns admission and
//! orchestration of the public convenience results without any host objects.
use crate::{
    KerykeionError, Result,
    backend::{
        EquatorialPosition, EquatorialRequest, EquatorialService, ObserverService, RiseSetService,
        TwilightKind, TwilightService,
    },
    configuration::settings::{BodyId, STANDARD_PLANETS_ORDERED},
    foundation::{points::AstrologicalPoint, systems::Perspective},
};

/// The actual typed capabilities required by physical horizon conveniences.
/// No host values or policy callbacks cross this service boundary.
pub trait Backend: EquatorialService + ObserverService + RiseSetService + TwilightService {}
impl<T: EquatorialService + ObserverService + RiseSetService + TwilightService + ?Sized> Backend
    for T
{
}

/// Validate finite physical observer inputs, without imposing geographic bounds.
pub fn finite_observer(day: f64, latitude: f64, longitude: f64) -> Result<()> {
    if !day.is_finite() {
        return Err(invalid("julian_day must be a finite number"));
    }
    if !latitude.is_finite() || !longitude.is_finite() {
        return Err(invalid("latitude and longitude must be finite numbers"));
    }
    Ok(())
}
fn invalid(message: &str) -> KerykeionError {
    KerykeionError::InvalidConfiguration(message.into())
}

/// Validate an explicit observer. Raw global topocentric requests may allow
/// longitude through 360 degrees; physical horizon requests use 180 degrees.
pub fn observer(day: f64, latitude: f64, longitude: f64, maximum: f64) -> Result<()> {
    finite_observer(day, latitude, longitude)?;
    if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=maximum).contains(&longitude) {
        return Err(invalid(if maximum == 180.0 {
            "latitude must be within ±90 degrees and longitude within ±180 degrees"
        } else {
            "latitude must be within ±90 degrees and longitude within [-180,360] degrees"
        }));
    }
    Ok(())
}

/// Map one directly calculable identifier, retaining the public diagnostic.
pub fn point(body: i32) -> Result<AstrologicalPoint> {
    STANDARD_PLANETS_ORDERED
        .iter()
        .find(|(_, id)| *id == body)
        .map(|(point, _)| *point)
        .or((body == 56).then_some(AstrologicalPoint::WhiteMoon))
        .ok_or_else(|| {
            invalid(&format!(
                "unknown body id {body}: expected a directly-calculable Swiss body number"
            ))
        })
}

/// Prepare a physical equatorial request at a finite UT1 Julian day.
///
/// `body` is an integer body identifier. The named
/// `perspective` determines the center. Selenocentric and the five supported
/// planet-centered perspectives set a center body for the backend to use
/// with its own UT1-to-TT conversion. The request carries no zodiac rotation.
///
/// `topo` supplies east longitude and north latitude in degrees and altitude
/// in metres. It is required for Topocentric and ignored for other perspectives.
///
/// # Errors
///
/// Returns a configuration error for an unknown body or perspective, a
/// non-finite day, or a missing or invalid topocentric observer.
pub fn equatorial_request(
    day: f64,
    body: i32,
    perspective: &str,
    topo: Option<(f64, f64, f64)>,
) -> Result<EquatorialRequest> {
    if !day.is_finite() {
        return Err(invalid("julian_day must be a finite number"));
    }
    let point = point(body)?;
    let perspective = Perspective::parse(perspective)?;
    let observer = if perspective == Perspective::Topocentric {
        let (lng, lat, alt) = topo.ok_or_else(|| {
            invalid("perspective_type='Topocentric' requires the topo=(lng, lat, alt) argument")
        })?;
        observer(day, lat, lng, 360.)?;
        if !alt.is_finite() {
            return Err(invalid("topo altitude must be a finite number"));
        }
        Some((lng, lat, alt))
    } else {
        None
    };
    let planetocentric_center = match perspective {
        Perspective::Selenocentric => Some(BodyId(1)),
        Perspective::Mercurycentric => Some(BodyId(2)),
        Perspective::Venuscentric => Some(BodyId(3)),
        Perspective::Marscentric => Some(BodyId(4)),
        Perspective::Jupitercentric => Some(BodyId(5)),
        Perspective::Saturncentric => Some(BodyId(6)),
        _ => None,
    };
    Ok(EquatorialRequest {
        julian_day: day,
        body: BodyId(body),
        point,
        perspective,
        observer,
        planetocentric_center,
    })
}

/// Read physical right ascension and declination in degrees.
///
/// The supplied backend owns the calculation and its resource lifetime.
/// The request determines the center and observer. Backend input, data
/// and calculation errors propagate to the caller.
pub fn equatorial(
    backend: &(impl EquatorialService + ?Sized),
    request: &EquatorialRequest,
) -> Result<EquatorialPosition> {
    backend.equatorial(request)
}

/// Find the next geometric Sun twilight crossing at sea level, or polar absence.
/// Invalid kinds and observers fail before backend acquisition.
pub fn twilight(
    backend: &(impl TwilightService + ?Sized),
    day: f64,
    kind: &str,
    rising: bool,
    latitude: f64,
    longitude: f64,
) -> Result<Option<f64>> {
    observer(day, latitude, longitude, 180.)?;
    let kind = match kind {
        "civil" => TwilightKind::Civil,
        "nautical" => TwilightKind::Nautical,
        "astronomical" => TwilightKind::Astronomical,
        _ => {
            return Err(invalid(
                "twilight kind must be 'civil', 'nautical' or 'astronomical'",
            ));
        }
    };
    backend.twilight_crossing(day, kind, rising, latitude, longitude)
}

/// Read tropical geocentric Sun altitude, independent of chart configuration.
pub fn sun_altitude(
    backend: &(impl ObserverService + ?Sized),
    day: f64,
    latitude: f64,
    longitude: f64,
    altitude: f64,
) -> Result<f64> {
    observer(day, latitude, longitude, 180.)?;
    if !altitude.is_finite() {
        return Err(invalid("altitude_m must be a finite number"));
    }
    backend
        .sun_altitude(day, latitude, longitude, altitude)
        .map(|value| value.altitude)
}

/// Complete public rise/set result, optionally including a separate culmination.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RiseSummary {
    /// Original body identifier.
    pub body: i32,
    /// Canonical point name.
    pub point: AstrologicalPoint,
    /// Next rising UT day, or circumpolar absence.
    pub rise_jd: Option<f64>,
    /// Next setting UT day, or circumpolar absence.
    pub set_jd: Option<f64>,
    /// Next upper transit UT day; absent when not requested or unavailable.
    pub transit_jd: Option<f64>,
}

/// Admit the common event seed, observer and body in their public error order.
pub fn event_point(
    day: f64,
    body: i32,
    latitude: f64,
    longitude: f64,
) -> Result<AstrologicalPoint> {
    observer(day, latitude, longitude, 180.)?;
    point(body)
}

/// Read one physical rise/set pair and, only when requested, one transit.
/// The existing services own searches and absence; this adds no retry or solver.
pub fn rise_set(
    backend: &(impl RiseSetService + ?Sized),
    day: f64,
    body: i32,
    latitude: f64,
    longitude: f64,
    include_transit: bool,
) -> Result<RiseSummary> {
    let point = event_point(day, body, latitude, longitude)?;
    let body_id = BodyId(body);
    let events = backend.rise_set(day, body_id, latitude, longitude)?;
    let transit_jd = if include_transit {
        backend.meridian_transit(day, body_id, latitude, longitude)?
    } else {
        None
    };
    Ok(RiseSummary {
        body,
        point,
        rise_jd: events.rise_jd,
        set_jd: events.set_jd,
        transit_jd,
    })
}

/// Read only the next upper-meridian transit; no horizon-pair acquisition occurs.
pub fn meridian_transit(
    backend: &(impl RiseSetService + ?Sized),
    day: f64,
    body: i32,
    latitude: f64,
    longitude: f64,
) -> Result<Option<f64>> {
    event_point(day, body, latitude, longitude)?;
    backend.meridian_transit(day, BodyId(body), latitude, longitude)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::backend::{EngineId, RiseSetEvents};

    #[derive(Debug, PartialEq, Eq)]
    enum Operation {
        RiseSet,
        MeridianTransit,
    }

    #[derive(Debug, PartialEq, Eq)]
    struct Call {
        operation: Operation,
        day_bits: u64,
        body: BodyId,
        latitude_bits: u64,
        longitude_bits: u64,
    }

    #[derive(Default)]
    struct Events {
        calls: RefCell<Vec<Call>>,
    }

    impl Events {
        fn record(
            &self,
            operation: Operation,
            day: f64,
            body: BodyId,
            latitude: f64,
            longitude: f64,
        ) {
            self.calls.borrow_mut().push(Call {
                operation,
                day_bits: day.to_bits(),
                body,
                latitude_bits: latitude.to_bits(),
                longitude_bits: longitude.to_bits(),
            });
        }
    }

    impl RiseSetService for Events {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn rise_set(
            &self,
            day: f64,
            body: BodyId,
            latitude: f64,
            longitude: f64,
        ) -> Result<RiseSetEvents> {
            self.record(Operation::RiseSet, day, body, latitude, longitude);
            Ok(RiseSetEvents {
                rise_jd: Some(2.0),
                set_jd: None,
            })
        }

        fn meridian_transit(
            &self,
            day: f64,
            body: BodyId,
            latitude: f64,
            longitude: f64,
        ) -> Result<Option<f64>> {
            self.record(Operation::MeridianTransit, day, body, latitude, longitude);
            Ok(Some(3.0))
        }
    }

    #[test]
    fn combined_horizon_only_acquires_requested_transit() {
        let events = Events::default();
        let call = |operation| Call {
            operation,
            day_bits: 1.0_f64.to_bits(),
            body: BodyId(0),
            latitude_bits: 41.9_f64.to_bits(),
            longitude_bits: 12.5_f64.to_bits(),
        };
        let without_transit = [call(Operation::RiseSet)];
        let with_transit = [call(Operation::RiseSet), call(Operation::MeridianTransit)];
        for (include_transit, transit, expected_calls) in [
            (false, None, without_transit.as_slice()),
            (true, Some(3.0_f64.to_bits()), with_transit.as_slice()),
        ] {
            let result = rise_set(&events, 1.0, 0, 41.9, 12.5, include_transit).unwrap();
            assert_eq!((result.body, result.point), (0, AstrologicalPoint::Sun));
            assert_eq!(
                [result.rise_jd, result.set_jd, result.transit_jd].map(|day| day.map(f64::to_bits)),
                [Some(2.0_f64.to_bits()), None, transit]
            );
            assert_eq!(events.calls.take().as_slice(), expected_calls);
        }
    }

    #[test]
    fn admission_fails_before_any_backend_acquisition() {
        let events = Events::default();
        for (day, body, latitude, longitude, message) in [
            (
                f64::NAN,
                0,
                41.9,
                12.5,
                "julian_day must be a finite number",
            ),
            (
                1.0,
                0,
                100.0,
                12.5,
                "latitude must be within ±90 degrees and longitude within ±180 degrees",
            ),
            (
                f64::NAN,
                999,
                100.0,
                f64::INFINITY,
                "julian_day must be a finite number",
            ),
            (
                1.0,
                999,
                100.0,
                f64::INFINITY,
                "latitude and longitude must be finite numbers",
            ),
            (
                1.0,
                999,
                100.0,
                12.5,
                "latitude must be within ±90 degrees and longitude within ±180 degrees",
            ),
            (
                1.0,
                999,
                41.9,
                12.5,
                "unknown body id 999: expected a directly-calculable Swiss body number",
            ),
        ] {
            assert_eq!(
                rise_set(&events, day, body, latitude, longitude, true).unwrap_err(),
                KerykeionError::InvalidConfiguration(message.into())
            );
            assert!(events.calls.borrow().is_empty());
        }
        assert!(equatorial_request(1., 1, "Topocentric", None).is_err());
        assert!(equatorial_request(1., 1, "Topocentric", Some((200., 41.9, 100.))).is_ok());
    }
}
