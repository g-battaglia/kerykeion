//! Native scalar projections for configured LEB searches.
//!
//! These existing narrow service methods need no declination. Complete subject
//! positions and other provider/perspective routes retain their current calls.
//! A tropical heliocentric search for a major planet uses the same position
//! and speed words as a complete read without computing unused declination.
//! Raw sidereal owners also retain their existing complete-position routing.
use super::{LibEphemerisBackend, map_body, map_leb_error, normalize, unknown_body};
use crate::backend::diagnostics::LebCalculationMode;
use crate::backend::{PositionRequest, PositionService};
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::Result;
use crate::foundation::systems::Perspective;
use libephemeris_core::api::Position;
use libephemeris_core::constants::{FLG_SIDEREAL, FLG_SPEED, FLG_SWIEPH, MERCURY, PLUTO};
#[cfg(test)]
use libephemeris_core::native::Session;

fn scalar_leb(backend: &LibEphemerisBackend, request: &PositionRequest) -> bool {
    backend.lifecycle.requested_mode() == LebCalculationMode::Leb
        && backend.raw_sidereal.is_none()
        && request.planetocentric_center.is_none()
}

fn geocentric_leb(backend: &LibEphemerisBackend, request: &PositionRequest) -> bool {
    request.perspective == Perspective::ApparentGeocentric && scalar_leb(backend, request)
}

fn heliocentric_planet(backend: &LibEphemerisBackend, request: &PositionRequest) -> bool {
    request.perspective == Perspective::Heliocentric
        && request.zodiac == ZodiacType::Tropical
        && (MERCURY..=PLUTO).contains(&request.body.raw())
        && scalar_leb(backend, request)
}

/// Read the original scalar UT entry with only the requested speed flag.
/// Body admission, captured configuration and native error classification match
/// complete positions. Each read still evaluates the configured native operation.
fn read(
    backend: &LibEphemerisBackend,
    request: &PositionRequest,
    with_speed: bool,
) -> Result<Position> {
    let raw = request.body.raw();
    let body = map_body(raw).ok_or_else(|| unknown_body(request.point, request.julian_day, raw))?;
    let sidereal = LibEphemerisBackend::sidereal_selection(
        request.zodiac,
        request.sidereal,
        request.custom_ayanamsa_t0,
        request.custom_ayanamsa_ayan_t0,
    )?;
    let flags = FLG_SWIEPH
        | LibEphemerisBackend::center_flags(request.perspective)
        | if with_speed { FLG_SPEED } else { 0 }
        | if sidereal.is_some() { FLG_SIDEREAL } else { 0 };
    // Scalar searches use the same validated sealed frame on successive
    // epochs. Keep the SDK's session identity and let each query read its
    // original native operation with exactly the same flag word.
    let session = backend
        .retained_position_session(sidereal)
        .ok_or_else(|| {
            crate::KerykeionError::InternalError(
                "scalar LEB search requires a sealed position session".into(),
            )
        })?
        .map_err(super::runtime::ContextAdmissionError::into_domain)?;
    session
        .calc_ut(request.julian_day, body, flags)
        .map_err(|error| map_leb_error("position", request.julian_day, error))
}

/// Longitude and speed of a geocentric Auto request, without its declination.
///
/// `None` keeps the complete position for every other mode and perspective, and
/// while the declination read would be recorded.
fn auto_read(
    backend: &LibEphemerisBackend,
    request: &PositionRequest,
) -> Option<Result<(f64, f64)>> {
    let body = map_body(request.body.raw())?;
    if backend.lifecycle.requested_mode() == LebCalculationMode::Horizons
        || !backend.lifecycle.uses_auto_position(body)
        || request.perspective != Perspective::ApparentGeocentric
        || request.planetocentric_center.is_some()
        || libephemeris_core::trace::records_operations()
    {
        return None;
    }
    Some(
        LibEphemerisBackend::sidereal_selection(
            request.zodiac,
            request.sidereal,
            request.custom_ayanamsa_t0,
            request.custom_ayanamsa_ayan_t0,
        )
        .and_then(|sidereal| backend.auto_ecliptic_position(request, body, sidereal))
        .map(|place| (normalize(place[0]), place[3])),
    )
}

pub(super) fn ecliptic_longitude(
    backend: &LibEphemerisBackend,
    request: &PositionRequest,
) -> Result<f64> {
    if let Some(read) = auto_read(backend, request) {
        return read.map(|(longitude, _)| longitude);
    }
    if !geocentric_leb(backend, request) {
        return backend.position(request).map(|position| position.longitude);
    }
    read(backend, request, false).map(|position| normalize(position.values[0]))
}

pub(super) fn ecliptic_longitude_speed(
    backend: &LibEphemerisBackend,
    request: &PositionRequest,
) -> Result<(f64, f64)> {
    if let Some(read) = auto_read(backend, request) {
        return read;
    }
    if !geocentric_leb(backend, request) && !heliocentric_planet(backend, request) {
        return backend
            .position(request)
            .map(|position| (position.longitude, position.longitude_speed));
    }
    read(backend, request, true).map(|position| (normalize(position.values[0]), position.values[3]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::libephemeris::external_test_data;
    use crate::configuration::settings::BodyId;
    use crate::foundation::enums::ZodiacType;
    use crate::foundation::points::AstrologicalPoint;
    use crate::foundation::systems::SiderealMode;
    use libephemeris_core::trace::{self, TraceEvent};

    fn backend() -> Option<LibEphemerisBackend> {
        let image = external_test_data::base_core()?;
        Some(LibEphemerisBackend::with_leb_file(image).unwrap())
    }

    fn request(point: AstrologicalPoint, body: i32) -> PositionRequest {
        PositionRequest {
            julian_day: 2_451_545.0,
            body: BodyId(body),
            point,
            zodiac: ZodiacType::Tropical,
            sidereal: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        }
    }

    fn records(events: &[TraceEvent], body: i32) -> usize {
        events
            .iter()
            .filter(|event| matches!(event, TraceEvent::Record { body: recorded, .. } if *recorded == body))
            .count()
    }

    #[test]
    fn geocentric_projections_keep_native_words_flags_and_single_read_boundary() {
        let Some(backend) = backend() else {
            return;
        };
        for (point, body) in [
            (AstrologicalPoint::Sun, 0),
            (AstrologicalPoint::Moon, 1),
            (AstrologicalPoint::Mars, 4),
        ] {
            for mode in [None, Some(SiderealMode::Lahiri), Some(SiderealMode::User)] {
                let mut request = request(point, body);
                let mut context = backend.base_context().unwrap();
                if let Some(mode) = mode {
                    request.zodiac = ZodiacType::Sidereal;
                    request.sidereal = Some(mode);
                    let (epoch, offset) = if mode == SiderealMode::User {
                        request.custom_ayanamsa_t0 = Some(2_451_545.0);
                        request.custom_ayanamsa_ayan_t0 = Some(23.5);
                        (2_451_545.0, 23.5)
                    } else {
                        (0.0, 0.0)
                    };
                    let _ = context.set_sidereal_mode(
                        super::super::map_sidereal_mode(mode),
                        epoch,
                        offset,
                    );
                }
                let native = Session::from_context(context);
                for with_speed in [false, true] {
                    let flags = FLG_SWIEPH
                        | if with_speed { FLG_SPEED } else { 0 }
                        | if mode.is_some() { FLG_SIDEREAL } else { 0 };
                    let (expected, expected_events) = trace::capture_events(|| {
                        native.calc_ut(request.julian_day, body, flags).unwrap()
                    });
                    let actual = read(&backend, &request, with_speed).unwrap();
                    assert!(
                        actual.values.map(f64::to_bits) == expected.values.map(f64::to_bits)
                            && actual.returned_flags == expected.returned_flags
                            && actual.diagnostic == expected.diagnostic,
                        "projection transport changed the native scalar operation"
                    );
                    let (actual, actual_events) = trace::capture_events(|| {
                        if with_speed {
                            backend.ecliptic_longitude_speed(&request).unwrap()
                        } else {
                            (backend.ecliptic_longitude(&request).unwrap(), 0.0)
                        }
                    });
                    assert!(
                        actual.0.to_bits() == normalize(expected.values[0]).to_bits()
                            && (!with_speed || actual.1.to_bits() == expected.values[3].to_bits()),
                        "narrow projection changed its requested native words"
                    );
                    // Count actual native records, not a wrapper-side counter.
                    // The full-position default adds an equatorial target read.
                    let expected_records = records(&expected_events, body);
                    assert!(
                        expected_records > 0,
                        "native trace boundary was not observed"
                    );
                    assert_eq!(records(&actual_events, body), expected_records);
                }
            }
        }
    }

    #[test]
    fn non_geocentric_and_auto_projections_keep_complete_position_fallback() {
        let Some(mut backend) = backend() else {
            return;
        };
        let mut request = request(AstrologicalPoint::Mars, 4);
        request.perspective = Perspective::Heliocentric;
        for auto in [false, true] {
            if auto {
                backend.set_calc_mode(Some("auto")).unwrap();
                request.perspective = Perspective::ApparentGeocentric;
            }
            assert!(!geocentric_leb(&backend, &request));
            match backend.position(&request) {
                Ok(expected) => {
                    let longitude = backend.ecliptic_longitude(&request).unwrap();
                    let pair = backend.ecliptic_longitude_speed(&request).unwrap();
                    assert!(longitude.to_bits() == expected.longitude.to_bits());
                    assert!(pair.0.to_bits() == expected.longitude.to_bits());
                    assert!(pair.1.to_bits() == expected.longitude_speed.to_bits());
                }
                Err(expected) => {
                    for actual in [
                        backend.ecliptic_longitude(&request).unwrap_err(),
                        backend.ecliptic_longitude_speed(&request).unwrap_err(),
                    ] {
                        assert!(
                            actual.kind() == expected.kind()
                                && actual.to_string() == expected.to_string(),
                            "fallback changed the complete-position failure"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn heliocentric_scalar_matches_only_the_native_ecliptic_read() {
        use libephemeris_core::constants::FLG_HELCTR;

        let Some(mut backend) = backend() else {
            return;
        };
        let native = Session::from_context(backend.base_context().unwrap());
        let flags = FLG_SWIEPH | FLG_SPEED | FLG_HELCTR;
        for (point, id) in [
            (AstrologicalPoint::Mercury, MERCURY),
            (AstrologicalPoint::Mars, 4),
            (AstrologicalPoint::Pluto, PLUTO),
        ] {
            let mut req = request(point, id);
            req.perspective = Perspective::Heliocentric;
            for day in [2_435_000.5, 2_451_545.0, 2_485_000.25] {
                req.julian_day = day;
                let (expected, expected_trace) =
                    trace::capture_events(|| native.calc_ut(day, id, flags).unwrap());
                let actual = read(&backend, &req, true).unwrap();
                assert_eq!(
                    actual.values.map(f64::to_bits),
                    expected.values.map(f64::to_bits)
                );
                assert_eq!(actual.returned_flags, expected.returned_flags);
                assert_eq!(actual.diagnostic, expected.diagnostic);

                let (actual, observed_trace) =
                    trace::capture_events(|| backend.ecliptic_longitude_speed(&req).unwrap());
                let complete = backend.position(&req).unwrap();
                assert_eq!(actual.0.to_bits(), complete.longitude.to_bits());
                assert_eq!(actual.1.to_bits(), complete.longitude_speed.to_bits());
                assert!(records(&expected_trace, id) > 0);
                assert_eq!(observed_trace, expected_trace);
            }
        }

        let mut req = request(AstrologicalPoint::Mars, 4);
        req.perspective = Perspective::Heliocentric;
        req.julian_day = f64::NAN;
        let expected = backend.position(&req).unwrap_err();
        let actual = backend.ecliptic_longitude_speed(&req).unwrap_err();
        assert_eq!(actual.kind(), expected.kind());
        assert_eq!(actual.to_string(), expected.to_string());

        req.julian_day = 2_451_545.0;
        backend.close();
        let expected = backend.position(&req).unwrap_err();
        let actual = backend.ecliptic_longitude_speed(&req).unwrap_err();
        assert_eq!(actual.kind(), expected.kind());
        assert_eq!(actual.to_string(), expected.to_string());
    }

    #[test]
    fn raw_sidereal_owner_keeps_complete_position_fallback() {
        let Some(mut backend) = backend() else {
            return;
        };
        let mut request = request(AstrologicalPoint::Mars, 4);
        request.zodiac = ZodiacType::Sidereal;
        request.sidereal = Some(SiderealMode::Lahiri);
        // The owner-local USER selection overrides the named request. Preserve
        // its existing retained-position path rather than assuming equivalence.
        backend.set_sid_mode(libephemeris_core::constants::SIDM_USER, 2_451_545.0, 23.5);
        assert!(!geocentric_leb(&backend, &request));
        match backend.position(&request) {
            Ok(expected) => {
                let longitude = backend.ecliptic_longitude(&request).unwrap();
                let pair = backend.ecliptic_longitude_speed(&request).unwrap();
                assert!(longitude.to_bits() == expected.longitude.to_bits());
                assert!(pair.0.to_bits() == expected.longitude.to_bits());
                assert!(pair.1.to_bits() == expected.longitude_speed.to_bits());
            }
            Err(expected) => {
                for actual in [
                    backend.ecliptic_longitude(&request).unwrap_err(),
                    backend.ecliptic_longitude_speed(&request).unwrap_err(),
                ] {
                    assert!(
                        actual.kind() == expected.kind()
                            && actual.to_string() == expected.to_string(),
                        "raw-owner fallback changed the complete-position failure"
                    );
                }
            }
        }
        // Even a tropical request keeps this owner's complete service; the
        // optimization guard must not reinterpret the raw mode's applicability.
        request.zodiac = ZodiacType::Tropical;
        request.sidereal = None;
        assert!(!geocentric_leb(&backend, &request));
    }

    #[test]
    fn projection_keeps_native_invalid_date_and_closed_owner_failures() {
        let Some(mut backend) = backend() else {
            return;
        };
        let mut request = request(AstrologicalPoint::Sun, 0);
        request.julian_day = f64::NAN;
        let native = Session::from_context(backend.base_context().unwrap());
        for with_speed in [false, true] {
            let flags = FLG_SWIEPH | if with_speed { FLG_SPEED } else { 0 };
            let expected = map_leb_error(
                "position",
                request.julian_day,
                native.calc_ut(request.julian_day, 0, flags).unwrap_err(),
            );
            let actual = read(&backend, &request, with_speed).unwrap_err();
            assert!(
                actual.kind() == expected.kind() && actual.to_string() == expected.to_string(),
                "projection changed native invalid-date failure"
            );
        }
        request.julian_day = 2_451_545.0;
        backend.close();
        let expected = backend.position(&request).unwrap_err();
        for actual in [
            backend.ecliptic_longitude(&request).unwrap_err(),
            backend.ecliptic_longitude_speed(&request).unwrap_err(),
        ] {
            assert!(
                actual.kind() == expected.kind() && actual.to_string() == expected.to_string(),
                "projection changed closed-owner admission"
            );
        }
    }
}
