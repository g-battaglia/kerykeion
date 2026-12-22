//! Explicit, in-process services for applications that supply their own backend.
//!
//! The embedding application owns construction, data selection and licensing.
//! This module does no discovery, dynamic loading or environment lookup.

use super::{EclipticPosition, EngineId, EphemerisBackend, PositionRequest, PositionService};
use crate::configuration::settings::standard_body_id;
use crate::foundation::enums::ZodiacType;
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::Perspective;
use crate::subjects::subject::{BirthData, IsoUtcData, create_subject_from_iso_utc};
use crate::{KerykeionError, Result, Subject};

/// One application-owned backend. Position-only adapters may decline natal work
/// without having to fabricate houses, time conversions or other capabilities.
pub enum Adapter {
    /// A backend that supports only position requests through this handle.
    Positions(Box<dyn PositionService>),
    /// A complete subject backend, including positions.
    Subjects(Box<dyn EphemerisBackend>),
}

impl Adapter {
    /// Borrow the common position service without changing engines.
    fn positions(&self) -> &dyn PositionService {
        match self {
            Self::Positions(service) => service.as_ref(),
            Self::Subjects(service) => service.as_ref(),
        }
    }

    /// Stable, case-sensitive selector advertised by the position service.
    pub fn name(&self) -> &'static str {
        self.positions().engine().as_str()
    }

    /// Require an exact match with the supplied backend. Empty labels and
    /// external labels impersonating built-in engines are invalid.
    ///
    /// # Errors
    /// Rejects invalid or reserved external labels and a mismatched request.
    pub fn select(&self, requested: &str) -> Result<()> {
        let engine = self.positions().engine();
        let name = engine.as_str();
        if name.trim().is_empty()
            || name.trim() != name
            || (matches!(engine, EngineId::External(_))
                && super::engine_selection::parse_engine_request(name).is_ok())
        {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "invalid or reserved external engine name {name:?}"
            )));
        }
        if requested != name {
            return Err(KerykeionError::UnsupportedCapability {
                operation: format!("engine {requested:?}"),
                reason: format!("this adapter serves {name:?}"),
            });
        }
        Ok(())
    }

    /// Read an apparent geocentric tropical position at a finite UT Julian day.
    /// The point must have a direct body identifier. Unknown or derived points,
    /// adapter errors and unrequested sources fail without a second calculation.
    /// Angles are degrees, distances AU and speeds per day.
    ///
    /// # Errors
    /// Rejects an engine mismatch, a non-finite day or result, an unsupported
    /// point, or a substituted data source. Propagates calculation failures.
    pub fn position(&self, requested: &str, day: f64, point: &str) -> Result<EclipticPosition> {
        self.select(requested)?;
        if !day.is_finite() {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "Julian day (UT) must be finite, received {day}"
            )));
        }
        let point = AstrologicalPoint::parse(point)?;
        let body =
            standard_body_id(point).ok_or_else(|| KerykeionError::UnsupportedCapability {
                operation: format!("direct position of {point}"),
                reason: "point has no direct body identifier".into(),
            })?;
        let position = self.positions().position(&PositionRequest {
            julian_day: day,
            body,
            point,
            zodiac: ZodiacType::Tropical,
            sidereal: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        })?;
        if !position.source_is_requested {
            return Err(KerykeionError::UnsupportedCapability {
                operation: format!("{requested} position of {point} at JD {day} UT"),
                reason: format!("adapter substituted source {:?}", position.source),
            });
        }
        if ![
            position.longitude,
            position.latitude,
            position.distance,
            position.longitude_speed,
            position.latitude_speed,
            position.distance_speed,
            position.declination,
        ]
        .into_iter()
        .all(f64::is_finite)
        {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{requested} returned a non-finite position for {point} at JD {day} UT"
            )));
        }
        Ok(position)
    }

    /// Calculate an offline subject from an ISO UTC instant and coordinates
    /// in degrees north and east. Uses the standard birth settings and UTC.
    /// Position-only handles refuse the request before calculation. The full
    /// subject preserves Core's point omissions and ephemeris warnings.
    ///
    /// # Errors
    /// Rejects incompatible engine identities and position-only services.
    /// Propagates invalid birth inputs and subject calculation failures.
    pub fn natal(
        &self,
        requested: &str,
        utc: &str,
        latitude: f64,
        longitude: f64,
    ) -> Result<Subject> {
        self.select(requested)?;
        let Self::Subjects(backend) = self else {
            return Err(KerykeionError::UnsupportedCapability {
                operation: "natal".into(),
                reason: format!("{requested} provides positions only"),
            });
        };
        if backend.data_identity().engine != self.positions().engine() {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{requested} position and data identities disagree"
            )));
        }
        create_subject_from_iso_utc(
            backend.as_ref(),
            &IsoUtcData {
                iso_utc_time: utc.into(),
                birth: BirthData {
                    name: "Natal".into(),
                    lat: Some(latitude),
                    lng: Some(longitude),
                    tz_str: Some("Etc/UTC".into()),
                    ..BirthData::default()
                },
            },
        )
    }
}
