//! Callback-safe access to the same native LEB subject owner.
//!
//! This view only forwards existing backend services. Each native read takes a
//! short immutable owner borrow, returns its owned result, then releases the
//! borrow before the subject executor can invoke a live Python callback. Mode,
//! site, data identity and diagnostics therefore remain on the original owner.

use std::collections::BTreeMap;

use kerykeion_core::Result;
use kerykeion_core::backend::diagnostics::{
    BodyCoverage, CoverageService, TraceScope, TraceService,
};
use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::{
    ContinuousMotion, DataIdentity, DataIdentityService, EclipticPosition, EngineId,
    EquatorialFullPosition, EquatorialPosition, EquatorialRequest, EquatorialService,
    GauquelinRing, GauquelinRingRequest, GauquelinSectorRequest, HorizontalPosition,
    HorizontalRequest, HouseCalculation, HouseCalculationRequest, HouseRequest, HouseRing,
    HouseService, LunarNodeCrossing, ObserverService, PositionRequest, PositionService,
    ReturnCrossingRequest, ReturnCrossingService, SiderealModeWithParams, SiderealService,
    StarEclipticPosition, StarPosition, StarService, SunAltitude, TimeAngleService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::models::NutationObliquity;
use kerykeion_core::foundation::systems::Perspective;
use pyo3::prelude::*;

use super::LebSession;

/// Open an owned native trace without keeping a session borrow across Core.
/// The guard restores the enclosing trace after callbacks or calculation errors.
pub(crate) fn trace_scope(owner: &Bound<'_, PyAny>) -> Option<Box<dyn TraceScope>> {
    owner
        .cast::<LebSession>()
        .ok()
        .and_then(|owner| SubjectBackend::new(owner).read(LibEphemerisBackend::owned_trace_scope))
}

/// Open native date preparation, releasing the owner borrow before Core work.
/// Source tracing is deliberately independent of this call-scoped preparation.
pub(crate) fn preparation_scope(
    owner: &Bound<'_, PyAny>,
) -> Option<Box<dyn kerykeion_core::backend::PreparationScope>> {
    owner.cast::<LebSession>().ok().and_then(|owner| {
        SubjectBackend::new(owner).read(LibEphemerisBackend::owned_preparation_scope)
    })
}

/// Borrowed object identity for one callback-capable subject execution.
///
/// Neither the backend nor its mutable configuration is copied. This view is
/// private to the GIL-held executor; it never exposes an owner borrow to core
/// callbacks, and no native LEB service forwarded here calls Python.
pub(super) struct SubjectBackend<'a, 'py> {
    /// Original explicitly configured session, retained by the active method.
    owner: &'a Bound<'py, LebSession>,
}

impl<'a, 'py> SubjectBackend<'a, 'py> {
    /// Retain the original object reference without acquiring its Rust borrow.
    /// All validation, callbacks and native errors retain their existing stages.
    pub(super) fn new(owner: &'a Bound<'py, LebSession>) -> Self {
        Self { owner }
    }

    /// Run one callback-free service against this owner's current backend.
    ///
    /// The GIL serializes native method entry and the view is called only by
    /// the synchronous subject executor. Its receiver has no enclosing PyRef,
    /// and each forwarded native service returns before any Python callback.
    /// Thus no mutable owner borrow can overlap this short immutable borrow.
    /// Return only owned service values; release the borrow on success or error.
    fn read<T>(&self, service: impl FnOnce(&LibEphemerisBackend) -> T) -> T {
        let owner = self.owner.borrow();
        let result = service(&owner.backend);
        drop(owner);
        result
    }
}

/// Forward the full existing subject capability without adding engine policy.
/// Defaulted service methods are also forwarded, so existing adapter overrides
/// retain acquisition count, result/error shape and native cache/diagnostic updates;
/// none change at this host-only borrowing boundary.
macro_rules! services {
    ($trait:ident { $(fn $name:ident($($arg:ident: $ty:ty),*) -> $out:ty;)* }) => {
        impl $trait for SubjectBackend<'_, '_> {
            fn engine(&self) -> EngineId {
                self.read($trait::engine)
            }
            $(
                fn $name(&self, $($arg: $ty),*) -> $out {
                    self.read(|backend| $trait::$name(backend, $($arg),*))
                }
            )*
        }
    };
}

services!(PositionService {
    fn position(request: &PositionRequest) -> Result<EclipticPosition>;
    fn ecliptic_longitude(request: &PositionRequest) -> Result<f64>;
    fn ecliptic_longitude_speed(request: &PositionRequest) -> Result<(f64, f64)>;
    fn speed_at(request: &PositionRequest, delta_days: f64) -> Option<f64>;
    fn continuous_motion(range: [f64; 2], complete_reads: usize) -> Option<ContinuousMotion>;
});
services!(HouseService {
    fn begin_preparation_scope() -> Option<Box<dyn kerykeion_core::backend::PreparationScope>>;
    fn houses(request: &HouseRequest) -> Result<HouseRing>;
    fn houses_full(request: &HouseCalculationRequest) -> Result<HouseCalculation>;
});
services!(StarService {
    fn star(catalog_name: &str, request: &PositionRequest) -> Result<StarPosition>;
    fn star_ecliptic(catalog_name: &str, request: &PositionRequest) -> Result<StarEclipticPosition>;
    fn star_declination(catalog_name: &str, request: &PositionRequest) -> Result<f64>;
});
services!(ObserverService {
    fn sun_altitude(julian_day: f64, latitude: f64, longitude: f64, altitude_m: f64) -> Result<SunAltitude>;
    fn horizontal(request: &HorizontalRequest) -> Result<HorizontalPosition>;
    fn gauquelin_sector(request: &GauquelinSectorRequest) -> Result<f64>;
    fn gauquelin_ring(request: &GauquelinRingRequest) -> Result<GauquelinRing>;
});
services!(SiderealService {
    fn ayanamsa(julian_day: f64, mode: SiderealModeWithParams) -> Result<f64>;
    fn ayanamsa_in_frame(julian_day: f64, mode: SiderealModeWithParams, perspective: Perspective) -> Result<f64>;
});
services!(EquatorialService {
    fn equatorial(request: &EquatorialRequest) -> Result<EquatorialPosition>;
    fn equatorial_full(request: &EquatorialRequest) -> Result<EquatorialFullPosition>;
});
services!(TimeAngleService {
    fn true_obliquity(julian_day: f64) -> Result<f64>;
    fn obliquity_with_nutation_cache(julian_day: f64) -> Result<(f64, Option<NutationObliquity>)>;
    fn delta_t_days(julian_day: f64) -> Result<f64>;
    fn ecliptic_nutation(julian_day: f64) -> Result<NutationObliquity>;
    fn greenwich_sidereal_time_hours(julian_day: f64) -> Result<f64>;
    fn apparent_sidereal_time_hours(julian_day: f64, longitude: f64, obliquity: Option<f64>, nutation: Option<f64>) -> Result<f64>;
    fn greenwich_sidereal_time_custom(julian_day: f64, obliquity: Option<f64>, nutation: Option<f64>) -> Result<f64>;
});
services!(ReturnCrossingService {
    fn solar_crossing(request: &ReturnCrossingRequest) -> Result<f64>;
    fn lunar_crossing(request: &ReturnCrossingRequest) -> Result<f64>;
    fn lunar_node_crossing(request: &ReturnCrossingRequest) -> Result<LunarNodeCrossing>;
    fn heliocentric_crossing(request: &ReturnCrossingRequest, body: BodyId) -> Result<f64>;
});
services!(DataIdentityService {
    fn data_identity() -> DataIdentity;
});
services!(CoverageService {
    fn body_coverage(body_id: i32, julian_day: f64) -> Option<BodyCoverage>;
});
impl TraceService for SubjectBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.read(TraceService::engine)
    }

    fn trace_results(&self) -> Option<BTreeMap<i32, String>> {
        self.read(TraceService::trace_results)
    }

    /// Retain the adapter's owned trace guard without retaining an owner borrow.
    /// The same native scope restores its parent after callbacks and errors.
    fn begin_trace_scope(&self) -> Option<Box<dyn TraceScope + '_>> {
        self.read(LibEphemerisBackend::owned_trace_scope)
    }
}
