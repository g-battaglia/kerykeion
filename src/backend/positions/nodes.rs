//! Typed public node/apsis requests shared by native facade owners.
use crate::backend::{NodesApsidesData, NodesMethod, NodesService};
use crate::configuration::settings::{BodyId, STANDARD_PLANETS_ORDERED};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::points::AstrologicalPoint;

/// Canonical public body, method and four tropical longitudes.
#[derive(Clone, Copy, Debug)]
pub struct Observation {
    /// Native body number in the Moon-through-Pluto domain.
    pub body: BodyId,
    /// Canonical public point name.
    pub point: AstrologicalPoint,
    /// Requested element model, preserved in the output.
    pub method: NodesMethod,
    /// Ascending/descending node and peri/apoapsis longitudes in degrees.
    pub data: NodesApsidesData,
}

fn prepare(day: f64, body: i32, method: &str) -> Result<(AstrologicalPoint, NodesMethod)> {
    if !day.is_finite() {
        return Err(KerykeionError::InvalidConfiguration(
            "julian_day must be a finite number".into(),
        ));
    }
    if body == 0 {
        return Err(KerykeionError::InvalidConfiguration(
            "The Sun has no geocentric orbital nodes or apsides".into(),
        ));
    }
    let point = STANDARD_PLANETS_ORDERED
        .iter()
        .find(|(_, id)| *id == body)
        .map(|(point, _)| *point)
        .filter(|_| (1..=9).contains(&body))
        .ok_or_else(|| {
            KerykeionError::InvalidConfiguration(format!(
                "unknown body id {body}: expected a directly-calculable Swiss body number"
            ))
        })?;
    let method = match method {
        "mean" => NodesMethod::Mean,
        "osculating" => NodesMethod::Osculating,
        _ => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "Invalid nodes method {method:?}: expected 'mean' or 'osculating'."
            )));
        }
    };
    Ok((point, method))
}

/// Read exactly one tropical node/apsis observation from the selected backend.
///
/// `day` is a UT Julian day. Outer chart sidereal/perspective settings do not
/// steer this convenience operation. Invalid date/body/method and actual
/// backend failures propagate; no vector is inferred and no backend is retried.
pub fn read(
    backend: &(impl NodesService + ?Sized),
    day: f64,
    body: i32,
    method: &str,
) -> Result<Observation> {
    let (point, method) = prepare(day, body, method)?;
    let body = BodyId(body);
    let data = backend.nodes_apsides(day, body, method)?;
    Ok(Observation {
        body,
        point,
        method,
        data,
    })
}

/// Attach the actual native entry name to its unchanged object diagnostic.
pub fn native_object_message(entry: &str, detail: &str) -> String {
    format!("{entry}: {detail}")
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, error::Error as _};

    use super::*;
    use crate::backend::EngineId;

    const DATA: NodesApsidesData = NodesApsidesData {
        ascending_longitude: -0.0,
        descending_longitude: 180.25,
        perihelion_longitude: 0.125,
        aphelion_longitude: 359.75,
    };

    struct Backend {
        calls: RefCell<Vec<(u64, BodyId, NodesMethod)>>,
        result: Result<NodesApsidesData>,
    }

    impl Backend {
        fn returning(result: Result<NodesApsidesData>) -> Self {
            Self {
                calls: RefCell::default(),
                result,
            }
        }
    }

    impl NodesService for Backend {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn nodes_apsides(
            &self,
            day: f64,
            body: BodyId,
            method: NodesMethod,
        ) -> Result<NodesApsidesData> {
            self.calls.borrow_mut().push((day.to_bits(), body, method));
            self.result.clone()
        }
    }

    #[test]
    fn admission_preserves_date_body_method_order_and_labels() {
        let backend = Backend::returning(Ok(DATA));
        for (day, body, message) in [
            (f64::NAN, 0, "julian_day must be a finite number"),
            (
                2451545.0,
                0,
                "The Sun has no geocentric orbital nodes or apsides",
            ),
            (
                2451545.0,
                9999,
                "unknown body id 9999: expected a directly-calculable Swiss body number",
            ),
            (
                2451545.0,
                4,
                "Invalid nodes method \"unknown\": expected 'mean' or 'osculating'.",
            ),
        ] {
            assert_eq!(
                read(&backend, day, body, "unknown").unwrap_err(),
                KerykeionError::InvalidConfiguration(message.into())
            );
            assert!(backend.calls.borrow().is_empty());
        }
    }

    #[test]
    fn read_preserves_payload_request_order_and_cause() {
        let mut backend = Backend::returning(Ok(DATA));
        for (day, body, label, point, method) in [
            (
                2451545.25,
                1,
                "mean",
                AstrologicalPoint::Moon,
                NodesMethod::Mean,
            ),
            (
                2451546.75,
                4,
                "osculating",
                AstrologicalPoint::Mars,
                NodesMethod::Osculating,
            ),
        ] {
            let result = read(&backend, day, body, label).unwrap();
            assert_eq!(
                (result.body, result.point, result.method),
                (BodyId(body), point, method)
            );
            assert_eq!(
                [
                    result.data.ascending_longitude,
                    result.data.descending_longitude,
                    result.data.perihelion_longitude,
                    result.data.aphelion_longitude,
                ]
                .map(f64::to_bits),
                [-0.0_f64, 180.25, 0.125, 359.75].map(f64::to_bits)
            );
        }

        let expected = KerykeionError::value_error_with_source(
            "selected node failure",
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "the provider rejected the request",
            ),
        );
        backend.result = Err(expected.clone());
        let error = read(&backend, 2451547.5, 4, "mean").unwrap_err();
        assert_eq!(error, expected);
        assert!(std::ptr::eq(
            error.source().unwrap(),
            expected.source().unwrap()
        ));
        assert_eq!(
            backend.calls.into_inner(),
            [
                (2451545.25_f64.to_bits(), BodyId(1), NodesMethod::Mean),
                (2451546.75_f64.to_bits(), BodyId(4), NodesMethod::Osculating,),
                (2451547.5_f64.to_bits(), BodyId(4), NodesMethod::Mean),
            ]
        );
    }
}
