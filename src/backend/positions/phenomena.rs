//! Typed public phenomena requests shared by native facade owners.
use crate::backend::{PhenomenaData, PhenomenaService};
use crate::configuration::settings::BodyId;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::points::AstrologicalPoint;

/// One canonical point and its actual five-field physical observation.
#[derive(Clone, Copy, Debug)]
pub struct Observation {
    /// Native body number supplied by the caller.
    pub body: BodyId,
    /// Canonical public point name for that number.
    pub point: AstrologicalPoint,
    /// Angles and apparent diameter in degrees, fraction and visual magnitude.
    pub data: PhenomenaData,
}

/// Admit a finite UT instant and directly calculable public body.
fn prepare(day: f64, body: i32) -> Result<AstrologicalPoint> {
    if !day.is_finite() {
        return Err(KerykeionError::InvalidConfiguration(
            "julian_day must be a finite number".into(),
        ));
    }
    crate::backend::events::horizon::point(body)
}

/// Read exactly one apparent geocentric tropical physical observation.
///
/// `day` is a UT Julian day. The operation deliberately ignores an outer chart
/// frame; the backend retains its selected engine and data. Invalid dates/body
/// numbers and actual backend failures propagate without a retry or substitution.
pub fn read(
    backend: &(impl PhenomenaService + ?Sized),
    day: f64,
    body: i32,
) -> Result<Observation> {
    let point = prepare(day, body)?;
    let body = BodyId(body);
    let data = backend.phenomena(day, body)?;
    Ok(Observation { body, point, data })
}

/// Describe an actual uncurated-body refusal using its native body number.
/// This message maps an existing typed backend failure; it performs no lookup.
pub fn uncurated_body_message(body: i32) -> String {
    format!(
        "Asteroid {} (body ID {body}) has no curated local model and online/SPK sources are disabled in calculation mode 'leb'.",
        i64::from(body) - 10000
    )
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, error::Error as _};

    use super::*;
    use crate::backend::EngineId;

    const DATA: PhenomenaData = PhenomenaData {
        phase_angle: 17.25,
        phase: 0.5,
        elongation: 27.75,
        apparent_diameter: -0.0,
        apparent_magnitude: -3.125,
    };

    struct Backend {
        calls: RefCell<Vec<(u64, BodyId)>>,
        result: Result<PhenomenaData>,
    }

    impl Backend {
        fn returning(result: Result<PhenomenaData>) -> Self {
            Self {
                calls: RefCell::default(),
                result,
            }
        }
    }

    impl PhenomenaService for Backend {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn phenomena(&self, day: f64, body: BodyId) -> Result<PhenomenaData> {
            self.calls.borrow_mut().push((day.to_bits(), body));
            self.result.clone()
        }

        fn sun_longitude(&self, _: f64) -> Result<f64> {
            panic!("public phenomena read must not request a Sun longitude")
        }

        fn planet_longitude(&self, _: f64, _: BodyId) -> Result<f64> {
            panic!("public phenomena read must not request a planet longitude")
        }
    }

    #[test]
    fn admission_preserves_date_before_body_and_public_point_names() {
        let backend = Backend::returning(Ok(DATA));
        for (day, message) in [
            (f64::NAN, "julian_day must be a finite number"),
            (
                2451545.0,
                "unknown body id 9999: expected a directly-calculable Swiss body number",
            ),
        ] {
            assert_eq!(
                read(&backend, day, 9999).unwrap_err(),
                KerykeionError::InvalidConfiguration(message.into())
            );
            assert!(backend.calls.borrow().is_empty());
        }
    }

    #[test]
    fn read_preserves_payload_request_order_and_cause() {
        let mut backend = Backend::returning(Ok(DATA));
        for (day, body, point) in [
            (2451545.25, 3, AstrologicalPoint::Venus),
            (2451546.75, 56, AstrologicalPoint::WhiteMoon),
        ] {
            let result = read(&backend, day, body).unwrap();
            assert_eq!((result.body, result.point), (BodyId(body), point));
            assert_eq!(
                [
                    result.data.phase_angle,
                    result.data.phase,
                    result.data.elongation,
                    result.data.apparent_diameter,
                    result.data.apparent_magnitude,
                ]
                .map(f64::to_bits),
                [17.25_f64, 0.5, 27.75, -0.0, -3.125].map(f64::to_bits)
            );
        }

        let expected = KerykeionError::value_error_with_source(
            "selected phenomena failure",
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "the provider rejected the request",
            ),
        );
        backend.result = Err(expected.clone());
        let error = read(&backend, 2451547.5, 3).unwrap_err();
        assert_eq!(error, expected);
        assert!(std::ptr::eq(
            error.source().unwrap(),
            expected.source().unwrap()
        ));
        assert_eq!(
            backend.calls.into_inner(),
            [
                (2451545.25_f64.to_bits(), BodyId(3)),
                (2451546.75_f64.to_bits(), BodyId(56)),
                (2451547.5_f64.to_bits(), BodyId(3)),
            ]
        );
    }
}
