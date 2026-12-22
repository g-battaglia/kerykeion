//! Owned synthetic service answers for Rust API delegation tests only.
//! Never astronomical fixtures, LibEphemeris stand-ins or numerical acceptance.

use kerykeion_core::backend::diagnostics::{BodyCoverage, CoverageService, TraceService};
use kerykeion_core::backend::*;
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::HouseName;
use kerykeion_core::foundation::models::NutationObliquity;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::{KerykeionError, Result};
use std::cell::{Cell, RefCell};

#[derive(Default)]
pub struct SyntheticBackend {
    pub calls: Cell<usize>,
    pub fail_sun: bool,
    pub fail_chiron: bool,
    pub gauquelin_fixture: Option<GauquelinRing>,
    pub gauquelin_ring_requests: RefCell<Vec<GauquelinRingRequest>>,
    pub gauquelin_sector_requests: RefCell<Vec<GauquelinSectorRequest>>,
    pub nutation_fixture: Option<NutationObliquity>,
    pub horizontal_fixture: Option<HorizontalPosition>,
    pub star_fixture: Option<StarPosition>,
    pub star_queries: RefCell<Vec<String>>,
}
fn unsupported<T>() -> Result<T> {
    Err(KerykeionError::UnsupportedCapability {
        operation: "synthetic test service".into(),
        reason: "not needed by this delegation test".into(),
    })
}
impl PositionService for SyntheticBackend {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }
    fn position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
        self.calls.set(self.calls.get() + 1);
        if (self.fail_sun && request.point == AstrologicalPoint::Sun)
            || (self.fail_chiron && request.point == AstrologicalPoint::Chiron)
        {
            return Err(KerykeionError::BackendFailure(
                "synthetic position refusal".into(),
            ));
        }
        Ok(EclipticPosition {
            longitude: 100.0 + request.body.raw() as f64,
            latitude: 1.0,
            distance: 1.0,
            longitude_speed: 1.0,
            latitude_speed: 0.0,
            distance_speed: 0.0,
            declination: 5.0,
            source: EphemerisSource::Analytical,
            precision_class: PrecisionClass::Analytical,
            source_is_requested: true,
        })
    }
}
impl HouseService for SyntheticBackend {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }
    fn houses(&self, request: &HouseRequest) -> Result<HouseRing> {
        self.calls.set(self.calls.get() + 1);
        Ok(HouseRing {
            cusps: std::array::from_fn(|i| 10.0 + i as f64 * 30.0),
            cusp_speeds: [0.0; 12],
            ascendant: 10.0,
            medium_coeli: 280.0,
            ascendant_speed: 0.0,
            medium_coeli_speed: 0.0,
            vertex: 190.0,
            angle_houses: vec![
                ("ascendant".into(), HouseName::FirstHouse),
                ("medium_coeli".into(), HouseName::TenthHouse),
            ],
            coincident_cusps: vec![],
            polar_fallback: None,
            effective_system: request.system,
            effective_system_name: request.system.name().into(),
            source: EphemerisSource::Analytical,
            source_is_requested: true,
        })
    }
}
impl StarService for SyntheticBackend {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }
    fn star(&self, name: &str, _: &PositionRequest) -> Result<StarPosition> {
        self.star_queries.borrow_mut().push(name.to_owned());
        match &self.star_fixture {
            Some(position) => Ok(position.clone()),
            None => unsupported(),
        }
    }
}
impl ObserverService for SyntheticBackend {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }
    fn sun_altitude(&self, _: f64, _: f64, _: f64, _: f64) -> Result<SunAltitude> {
        Ok(SunAltitude { altitude: -10.0 })
    }
    fn horizontal(&self, _: &HorizontalRequest) -> Result<HorizontalPosition> {
        match self.horizontal_fixture {
            Some(position) => Ok(position),
            None => unsupported(),
        }
    }
    fn gauquelin_sector(&self, request: &GauquelinSectorRequest) -> Result<f64> {
        self.gauquelin_sector_requests.borrow_mut().push(*request);
        unsupported()
    }
    fn gauquelin_ring(&self, request: &GauquelinRingRequest) -> Result<GauquelinRing> {
        self.gauquelin_ring_requests
            .borrow_mut()
            .push(request.clone());
        match &self.gauquelin_fixture {
            Some(ring) => Ok(ring.clone()),
            None => unsupported(),
        }
    }
}
impl SiderealService for SyntheticBackend {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }
    fn ayanamsa(&self, _: f64, _: SiderealModeWithParams) -> Result<f64> {
        Ok(24.0)
    }
}
impl EquatorialService for SyntheticBackend {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }
    fn equatorial(&self, _: &EquatorialRequest) -> Result<EquatorialPosition> {
        unsupported()
    }
}
impl TimeAngleService for SyntheticBackend {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }
    fn true_obliquity(&self, _: f64) -> Result<f64> {
        Ok(23.44)
    }
    fn obliquity_with_nutation_cache(
        &self,
        julian_day: f64,
    ) -> Result<(f64, Option<NutationObliquity>)> {
        match &self.nutation_fixture {
            Some(words) => Ok((words.true_obliquity, Some(words.clone()))),
            None => self
                .true_obliquity(julian_day)
                .map(|obliquity| (obliquity, None)),
        }
    }
    fn ecliptic_nutation(&self, _: f64) -> Result<NutationObliquity> {
        self.nutation_fixture
            .clone()
            .ok_or_else(|| KerykeionError::UnsupportedCapability {
                operation: "ecliptic nutation words".to_owned(),
                reason: "this backend serves no ECL_NUT composition".to_owned(),
            })
    }
    fn greenwich_sidereal_time_hours(&self, _: f64) -> Result<f64> {
        Ok(6.0)
    }
}
impl ReturnCrossingService for SyntheticBackend {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }
    fn solar_crossing(&self, _: &ReturnCrossingRequest) -> Result<f64> {
        unsupported()
    }
    fn lunar_crossing(&self, _: &ReturnCrossingRequest) -> Result<f64> {
        unsupported()
    }
    fn lunar_node_crossing(&self, _: &ReturnCrossingRequest) -> Result<LunarNodeCrossing> {
        unsupported()
    }
    fn heliocentric_crossing(&self, _: &ReturnCrossingRequest, _: BodyId) -> Result<f64> {
        unsupported()
    }
}
impl DataIdentityService for SyntheticBackend {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }
    fn data_identity(&self) -> DataIdentity {
        DataIdentity {
            engine: EngineId::Swiss,
            source: EphemerisSource::Analytical,
            data_path: None,
            source_is_requested: true,
            requested_source: EphemerisSource::Analytical,
            requested_data_path: None,
        }
    }
}
impl CoverageService for SyntheticBackend {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }
    fn body_coverage(&self, _: i32, _: f64) -> Option<BodyCoverage> {
        None
    }
}
impl TraceService for SyntheticBackend {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }
    fn trace_results(&self) -> Option<std::collections::BTreeMap<i32, String>> {
        None
    }
}
