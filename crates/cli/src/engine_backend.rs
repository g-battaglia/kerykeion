//! CLI composition of the default native `LibEphemeris` engine.
//!
//! Commands depend only on neutral Core services. This module owns the selected
//! concrete adapter and forwards those services without Python or cross-engine
//! fallback. An absent or blank request selects `LibEphemeris`. Missing
//! resources remain a `LibEphemeris` error.
//!
//! A root `--leb-file` takes precedence over captured environment/discovery
//! inputs. One configured native owner can be retained within its invocation
//! frame; nested frames cannot inherit it. Catalog and calculation failures
//! propagate from the selected adapter rather than substituting another engine.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Weak};

use kerykeion_core::backend::diagnostics::{
    BodyCoverage, CoverageService, DiagnosticsService, EngineDiagnostics, LebCalculationMode,
    LebInventory, LebInventoryService, TraceScope, TraceService,
};
use kerykeion_core::backend::engine_selection::{
    ENGINE_ENV_VAR, EngineKind, require_served_engine, resolve_engine,
};
use kerykeion_core::backend::libephemeris::discovery::{
    LEB_CONFIG_ENV, LEB_DATA_DIR_ENV, LebDiscoveryEnv, LebDiscoveryOptions,
};
use kerykeion_core::backend::libephemeris::{
    BACKEND_ID as LEB_BACKEND_ID, LEB_PATH_ENV, LibEphemerisBackend, leb_star_catalog,
};

use kerykeion_core::backend::{
    DataIdentity, DataIdentityService, EclipseSearchService, EclipticPosition, EngineId,
    EquatorialFullPosition, EquatorialPosition, EquatorialRequest, EquatorialService,
    GauquelinRing, GauquelinRingRequest, GauquelinSectorRequest, GlobalLunarEclipse,
    GlobalSolarEclipse, HeliacalAtmosphere, HeliacalEventKind, HeliacalObserver, HeliacalService,
    HeliacalViewer, HorizontalPosition, HorizontalRequest, HouseRequest, HouseRing, HouseService,
    LocalEclipseService, LocalLunarEclipse, LocalSolarEclipse, LunarNodeCrossing, NodesApsidesData,
    NodesMethod, NodesService, ObserverService, OccultationHit, OccultationService, PhenomenaData,
    PhenomenaService, PositionRequest, PositionService, ReturnCrossingRequest,
    ReturnCrossingService, RiseSetEvents, RiseSetService, SiderealModeWithParams, SiderealService,
    StarEclipticPosition, StarPosition, StarService, SunAltitude, TimeAngleService, TwilightKind,
    TwilightService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::error::{KerykeionError, Result};
use kerykeion_core::foundation::models::NutationObliquity;
use kerykeion_core::foundation::systems::Perspective;
use kerykeion_core::sky::fixed_stars::FixedStarMetadata;

/// The engine retained for one CLI request.
///
/// `LibEphemeris` is the only built-in engine. A shared `LibEphemeris`
/// owner belongs to one exact invocation frame and does not outlive it.
#[allow(clippy::large_enum_variant)]
pub enum CliBackend {
    /// Native LibEphemeris adapter for default and explicit requests.
    LibEphemeris(LibEphemerisBackend),
    /// The same root-admitted native owner, shared only within its CLI frame.
    /// Registrations are applied before sharing; neutral calls dereference this
    /// handle without a mutex, owner clone or second main-image acquisition.
    RetainedLibEphemeris(Rc<LibEphemerisBackend>),
}

/// One root-admitted owner tagged by its exact invocation frame. A nested
/// command with different services cannot inherit data from its parent merely
/// because both selected LibEphemeris. Weak frame identity adds no provider
/// lifetime; the native owner remains alive through retained backend handles.
struct RetainedLibEphemeris {
    frame: Weak<crate::invocation_services::CommandServices>,
    owner: Rc<LibEphemerisBackend>,
}

thread_local! {
    static RETAINED_LIBEPHEMERIS: RefCell<Option<RetainedLibEphemeris>> = const { RefCell::new(None) };
}

/// Restore the nested parent before releasing a replaced native owner. No
/// native/provider destructor or command callback runs under the TLS borrow.
struct LibEphemerisScope(Option<RetainedLibEphemeris>);
impl Drop for LibEphemerisScope {
    fn drop(&mut self) {
        let removed = RETAINED_LIBEPHEMERIS.with(|slot| slot.replace(self.0.take()));
        drop(removed);
    }
}

/// Retain the already configured native owner for one synchronous command.
/// The root caller finishes all mutable path registration first. Only backend
/// selection in this exact service frame can reuse it; nested invocations and
/// unwinding restore the prior scope. Sharing does not copy a registry, reread
/// data or hold a mutable/locking guard across a borrowed native TraceScope.
pub(crate) fn with_libephemeris_owner<R>(
    frame: &Arc<crate::invocation_services::CommandServices>,
    owner: LibEphemerisBackend,
    operation: impl FnOnce() -> R,
) -> R {
    let retained = RetainedLibEphemeris {
        frame: Arc::downgrade(frame),
        owner: Rc::new(owner),
    };
    let prior = RETAINED_LIBEPHEMERIS.with(|slot| slot.replace(Some(retained)));
    let _scope = LibEphemerisScope(prior);
    operation()
}

/// Clone only the native handle for the current exact frame. Current services
/// are acquired before TLS inspection; no environment getter or native call is
/// made under its borrow. Foreign frames perform their ordinary constructor.
fn retained_libephemeris_owner() -> Option<Rc<LibEphemerisBackend>> {
    let current = crate::invocation_services::current()?;
    let current = Arc::downgrade(&current);
    RETAINED_LIBEPHEMERIS.with(|slot| {
        slot.borrow()
            .as_ref()
            .filter(|retained| Weak::ptr_eq(&retained.frame, &current))
            .map(|retained| Rc::clone(&retained.owner))
    })
}

impl std::fmt::Debug for CliBackend {
    /// Kind-only debug: the vendor backends carry no debug view, and the
    /// selected kind is what every assertion and log needs.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CliBackend({:?})", self.kind())
    }
}

/// Forward one neutral-contract method to the selected concrete backend.
///
/// Every forwarded method name except `engine` is unique across the
/// neutral traits, so plain method syntax resolves. `engine` exists on all
/// of them and needs the qualified `dispatch_engine!` form below.
macro_rules! dispatch {
    ($this:expr, $method:ident ($($arg:ident),*)) => {
        match $this {
            CliBackend::LibEphemeris(backend) => backend.$method($($arg),*),
            CliBackend::RetainedLibEphemeris(backend) => backend.$method($($arg),*),
        }
    };
}

/// Forward the per-trait [`EngineId`] read with an explicit trait path.
///
/// Each neutral trait declares its own `engine()` method, so the selected
/// backend's `engine` items only resolve through qualified
/// syntax (`Trait::engine(backend)`).
macro_rules! dispatch_engine {
    ($trait:ident, $this:expr) => {
        match $this {
            CliBackend::LibEphemeris(backend) => $trait::engine(backend),
            CliBackend::RetainedLibEphemeris(backend) => $trait::engine(backend.as_ref()),
        }
    };
}

impl CliBackend {
    /// Select the backend for an already-resolved engine request.
    ///
    /// `LibEphemeris` gives an explicit file priority. Otherwise it uses the
    /// captured calculation mode for the current request, either
    /// the existing default LEB file or the existing local Skyfield SPK setup.
    /// Missing/corrupt selected data fails explicitly; the caller maps that
    /// error through `fail_with` (CLI exit 6), never
    /// substituting another engine. The caller (here
    /// [`CliBackend::for_current_request`], behind the `engine_gate`)
    /// resolves the environment; unknown requests never reach this map —
    /// they refuse first.
    pub fn select(kind: EngineKind) -> Result<Self> {
        require_served_engine(kind)?;
        Self::select_with_environment()
    }

    /// Apply the invocation's captured canonical string only after existing
    /// programmatic/additive TOML gates. Native Unicode lower/strip mirrors the
    /// ordinary Source string domain; recognized live ENV returns before the
    /// metadata getter. The same shared data-directory policy strips live ENV,
    /// then expands/absolutizes the cached TOML root through owned native path
    /// primitives. False/absent cached roots use the selected import's captured
    /// raw default through those same late path calls. Hosts without an import
    /// snapshot retain the existing native setup fallback.
    /// No file is reread or directory created. Path/cwd errors propagate before
    /// construction; resolved options own the path for replay. The producer
    /// owns final tier resolution and source-mode/container interpretation.
    pub(crate) fn discovery_options(environment: &LebDiscoveryEnv) -> Result<LebDiscoveryOptions> {
        let mut options = LebDiscoveryOptions::default()
            .with_canonical_toml_precision(environment, || {
                let normalized = environment
                    .precision
                    .as_deref()
                    .and_then(crate::vendor_config::normalized_precision);
                Ok::<_, std::convert::Infallible>(normalized.or_else(|| {
                    crate::invocation_services::environment()
                        .and_then(|environment| environment.libephemeris_canonical_precision())
                        .as_deref()
                        .and_then(crate::vendor_config::normalized_precision)
                }))
            })
            .unwrap_or_else(|never| match never {});
        options.directory = crate::vendor_config::data_directory(environment.data_dir.as_deref())?;
        Ok(options)
    }

    /// Capture the existing discovery inputs only for an explicit Skyfield mode.
    /// The shared mode parser owns spelling after Python whitespace trimming;
    /// other modes return None for their existing caller-specific admission.
    /// Precision, data/config paths and HOME are read once in constructor order.
    /// An explicit provider's missing/non-Unicode HOME uses the same relative
    /// directory as the builder; no fallback provider, data read or kernel call
    /// occurs here. The caller must retain an explicit LEB file's precedence.
    pub(crate) fn skyfield_setup(mode: Option<String>) -> Option<LebDiscoveryEnv> {
        Self::captured_setup(mode, false)
    }

    /// Capture discovery inputs only for already served no-file native modes.
    /// Explicit Skyfield/Horizons reuse the adapter's same setup constructors;
    /// LEB, Auto and invalid names keep their existing caller-specific refusal.
    /// This never constructs a client, reads data or makes an HTTP request.
    pub(crate) fn setup_without_leb_file(mode: Option<String>) -> Option<LebDiscoveryEnv> {
        Self::captured_setup(mode, true)
    }

    /// Share spelling and input capture while retaining Skyfield-only local-SPK
    /// path admission. Read precision/data/config/HOME only after mode admission;
    /// source strings remain raw for the existing native setup validator.
    fn captured_setup(mode: Option<String>, horizons: bool) -> Option<LebDiscoveryEnv> {
        let served = mode.as_deref().is_some_and(|value| {
            match LebCalculationMode::parse(value.trim_matches(char::is_whitespace)) {
                Ok(LebCalculationMode::Skyfield) => true,
                Ok(LebCalculationMode::Horizons) => horizons,
                _ => false,
            }
        });
        if !served {
            return None;
        }
        Some(LebDiscoveryEnv {
            precision: crate::invocation_services::var("LIBEPHEMERIS_PRECISION").ok(),
            data_dir: crate::invocation_services::var(LEB_DATA_DIR_ENV).ok(),
            config_file: crate::invocation_services::var(LEB_CONFIG_ENV)
                .ok()
                .map(PathBuf::from),
            mode,
            home: Some(
                crate::invocation_services::var("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| PathBuf::from(".")),
            ),
        })
    }

    /// Bind the captured setup, with the reader that the invocation selects.
    pub(crate) fn discover(
        options: LebDiscoveryOptions,
        env: &LebDiscoveryEnv,
    ) -> Result<LibEphemerisBackend> {
        let reader = crate::invocation_services::var("LIBEPHEMERIS_LEB_READER").ok();
        LibEphemerisBackend::with_discovered_cumulative_setup_in_with_reader(
            options,
            env,
            Default::default(),
            reader.as_deref(),
        )
    }

    /// Select from the invocation provider without entering adapter host discovery.
    /// Input precedence and existing native file admission are shared with the
    /// adapters. A verbatim root `--ephe-path` wins even when empty, before host
    /// path trimming or HOME lookup. HOME's absent/non-Unicode fallback is the literal
    /// relative directory, not a second process/account lookup. The native C
    /// library's own lookup environment remains a distinct engine boundary.
    /// An explicit root LEB file precedes mode discovery. Otherwise explicit
    /// Skyfield/Horizons read precision/data/configuration inputs and use the
    /// same adapter setup as Python/library callers. Invalid modes retain the
    /// existing adapter validator and error text; no alternative provider is
    /// attempted. Provider misses never consult the real host environment.
    fn select_with_environment() -> Result<Self> {
        if let Some(owner) = retained_libephemeris_owner() {
            return Ok(Self::RetainedLibEphemeris(owner));
        }
        let home = || {
            crate::invocation_services::var("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|_| PathBuf::from("."))
        };
        if let Some(file) =
            crate::root_options::private_value(crate::root_options::EXPLICIT_LEB_FILE)
        {
            return Ok(Self::LibEphemeris(LibEphemerisBackend::with_leb_file(
                PathBuf::from(file),
            )?));
        }
        let mode = match crate::invocation_services::var(
            kerykeion_core::backend::libephemeris::LEB_MODE_ENV,
        ) {
            Ok(value) => Some(value),
            Err(std::env::VarError::NotPresent) => None,
            Err(std::env::VarError::NotUnicode(_)) => {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "{} must be Unicode text",
                    kerykeion_core::backend::libephemeris::LEB_MODE_ENV,
                )));
            }
        };
        if let Some(env) = Self::setup_without_leb_file(mode.clone()) {
            return Ok(Self::LibEphemeris(Self::discover(
                Self::discovery_options(&env)?,
                &env,
            )?));
        }
        let file = crate::invocation_services::var(LEB_PATH_ENV).ok();
        Ok(Self::LibEphemeris(
            LibEphemerisBackend::with_default_leb_file_in(
                file.as_deref(),
                mode.as_deref(),
                home(),
            )?,
        ))
    }

    /// Apply a factory's path before method admission, retaining its native owner.
    /// Shared root configuration remains on the same SDK runtime. A directory
    /// is never interpreted
    /// as an explicit LEB filename or changes the selected engine.
    pub(crate) fn with_ephe_path_override(mut self, directory: PathBuf) -> Result<Self> {
        match &mut self {
            Self::LibEphemeris(backend) => backend.set_ephe_path(Some(directory))?,
            Self::RetainedLibEphemeris(backend) => {
                backend.set_retained_ephe_path(Some(directory))?;
            }
        }
        Ok(self)
    }

    /// Resolve a `KERYKEION_BACKEND` request value and construct the
    /// backend serving it (automatic data directory).
    ///
    /// Pure over its input so the whole request matrix is unit-testable
    /// without mutating process environment (which is `unsafe` to do from
    /// tests and forbidden in this crate): `None`/blank selects LibEphemeris;
    /// unsupported selections return an explicit error,
    /// explicit `leb` spellings bind the selected local owner (default LEB file
    /// or explicit Skyfield SPK setup), failing when required data is missing.
    /// This is the second refusal point after the `engine_gate`: unknown
    /// names fail as `UnknownValue`, unconfigured LEB data as the
    /// construction error. Command paths map the error through
    /// `fail_with` (exits 4/6); nothing falls back to another engine.
    /// Its optional explicit root path is applied through the native setter.
    pub fn for_request(raw: Option<&str>) -> Result<Self> {
        let kind = resolve_engine(raw).and_then(require_served_engine)?;

        Self::select(kind)
    }

    /// Resolve the process `KERYKEION_BACKEND` request and construct the
    /// backend serving it (automatic data directory).
    pub fn for_current_request() -> Result<Self> {
        Self::for_request(
            crate::invocation_services::var(ENGINE_ENV_VAR)
                .ok()
                .as_deref(),
        )
    }

    /// The resolved engine serving this backend.
    #[must_use]
    pub fn kind(&self) -> EngineKind {
        match self {
            CliBackend::LibEphemeris(_) | CliBackend::RetainedLibEphemeris(_) => {
                EngineKind::LibEphemeris
            }
        }
    }

    /// Payload identity label for the serving engine.
    ///
    /// Envelope/provenance/profile/info/status payloads carry this string
    /// so a stored document names the engine that computed it. Built from
    /// the adapter `BACKEND_ID` consts, never hard-coded versions.
    #[must_use]
    pub fn backend_label(&self) -> String {
        match self {
            CliBackend::LibEphemeris(_) | CliBackend::RetainedLibEphemeris(_) => {
                format!("{LEB_BACKEND_ID} (libephemeris)")
            }
        }
    }

    /// Short engine-family tag for the `status` payload. The label identifies the
    /// selected engine.
    #[must_use]
    pub fn backend_family(&self) -> &'static str {
        match self {
            CliBackend::LibEphemeris(_) | CliBackend::RetainedLibEphemeris(_) => "libephemeris",
        }
    }

    /// Payload identity label for the current process request.
    ///
    /// Label-only helper for emission paths that hold no backend handle
    /// (shared envelope/profile/info builders, `status` state assembly):
    /// it derives the label from the same `KERYKEION_BACKEND` request the
    /// backend constructor resolves, so labels cannot name another engine
    /// than the one computing. The `engine_gate` runs before any command,
    /// so an unresolvable request only reaches the early version/help path.
    /// That path reports the actual resolution error as unresolved metadata.
    #[must_use]
    pub fn active_backend_label() -> String {
        let raw = crate::invocation_services::var(ENGINE_ENV_VAR).ok();
        match resolve_engine(raw.as_deref()).and_then(require_served_engine) {
            Ok(EngineKind::LibEphemeris) => format!("{LEB_BACKEND_ID} (libephemeris)"),

            Ok(kind) => format!("unresolved ({})", kind.label()),
            Err(error) => format!("unresolved ({error})"),
        }
    }

    /// Canonical public star metadata used by application discovery searches.
    ///
    /// Both selected engines scan the same immutable application catalog, in
    /// its published order, with its unitless visual magnitudes. Names in that
    /// inventory do not imply numerical support: the selected backend alone
    /// answers position requests and reports unresolved names.
    /// No positions, data images, network lookup or fallback engine are acquired.
    pub fn discovery_catalog(&self) -> Result<Vec<FixedStarMetadata>> {
        Ok(leb_star_catalog())
    }
}

impl PositionService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(PositionService, self)
    }
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<kerykeion_core::backend::ContinuousMotion> {
        dispatch!(self, continuous_motion(range, complete_reads))
    }
    fn position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
        dispatch!(self, position(request))
    }
    fn ecliptic_longitude(&self, request: &PositionRequest) -> Result<f64> {
        dispatch!(self, ecliptic_longitude(request))
    }
    fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
        dispatch!(self, ecliptic_longitude_speed(request))
    }
    fn speed_at(&self, request: &PositionRequest, delta_days: f64) -> Option<f64> {
        dispatch!(self, speed_at(request, delta_days))
    }
}

impl HouseService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(HouseService, self)
    }
    fn begin_preparation_scope(
        &self,
    ) -> Option<Box<dyn kerykeion_core::backend::PreparationScope>> {
        dispatch!(self, begin_preparation_scope())
    }
    fn houses(&self, request: &HouseRequest) -> Result<HouseRing> {
        dispatch!(self, houses(request))
    }
    fn houses_full(
        &self,
        request: &kerykeion_core::backend::HouseCalculationRequest,
    ) -> Result<kerykeion_core::backend::HouseCalculation> {
        dispatch!(self, houses_full(request))
    }
}

impl StarService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(StarService, self)
    }
    fn star(&self, catalog_name: &str, request: &PositionRequest) -> Result<StarPosition> {
        dispatch!(self, star(catalog_name, request))
    }
    fn star_ecliptic(
        &self,
        catalog_name: &str,
        request: &PositionRequest,
    ) -> Result<StarEclipticPosition> {
        dispatch!(self, star_ecliptic(catalog_name, request))
    }
    fn star_declination(&self, catalog_name: &str, request: &PositionRequest) -> Result<f64> {
        dispatch!(self, star_declination(catalog_name, request))
    }
}

impl ObserverService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(ObserverService, self)
    }
    fn sun_altitude(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
        altitude_m: f64,
    ) -> Result<SunAltitude> {
        dispatch!(
            self,
            sun_altitude(julian_day, latitude, longitude, altitude_m)
        )
    }
    fn horizontal(&self, request: &HorizontalRequest) -> Result<HorizontalPosition> {
        dispatch!(self, horizontal(request))
    }
    fn gauquelin_sector(&self, request: &GauquelinSectorRequest) -> Result<f64> {
        dispatch!(self, gauquelin_sector(request))
    }
    fn gauquelin_ring(&self, request: &GauquelinRingRequest) -> Result<GauquelinRing> {
        dispatch!(self, gauquelin_ring(request))
    }
}

impl EquatorialService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(EquatorialService, self)
    }
    fn equatorial(&self, request: &EquatorialRequest) -> Result<EquatorialPosition> {
        dispatch!(self, equatorial(request))
    }
    fn equatorial_full(&self, request: &EquatorialRequest) -> Result<EquatorialFullPosition> {
        dispatch!(self, equatorial_full(request))
    }
}

impl TimeAngleService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(TimeAngleService, self)
    }
    fn obliquity_with_nutation_cache(
        &self,
        julian_day: f64,
    ) -> Result<(f64, Option<NutationObliquity>)> {
        dispatch!(self, obliquity_with_nutation_cache(julian_day))
    }
    fn delta_t_days(&self, julian_day: f64) -> Result<f64> {
        dispatch!(self, delta_t_days(julian_day))
    }
    fn greenwich_sidereal_time_custom(
        &self,
        julian_day: f64,
        obliquity: Option<f64>,
        nutation: Option<f64>,
    ) -> Result<f64> {
        dispatch!(
            self,
            greenwich_sidereal_time_custom(julian_day, obliquity, nutation)
        )
    }
    fn true_obliquity(&self, julian_day: f64) -> Result<f64> {
        dispatch!(self, true_obliquity(julian_day))
    }
    fn ecliptic_nutation(&self, julian_day: f64) -> Result<NutationObliquity> {
        dispatch!(self, ecliptic_nutation(julian_day))
    }
    fn greenwich_sidereal_time_hours(&self, julian_day: f64) -> Result<f64> {
        dispatch!(self, greenwich_sidereal_time_hours(julian_day))
    }
    fn apparent_sidereal_time_hours(
        &self,
        julian_day: f64,
        longitude: f64,
        obliquity: Option<f64>,
        nutation: Option<f64>,
    ) -> Result<f64> {
        dispatch!(
            self,
            apparent_sidereal_time_hours(julian_day, longitude, obliquity, nutation)
        )
    }
}

impl PhenomenaService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(PhenomenaService, self)
    }
    fn phenomena(&self, julian_day: f64, body: BodyId) -> Result<PhenomenaData> {
        dispatch!(self, phenomena(julian_day, body))
    }
    fn sun_longitude(&self, julian_day: f64) -> Result<f64> {
        dispatch!(self, sun_longitude(julian_day))
    }
    fn planet_longitude(&self, julian_day: f64, body: BodyId) -> Result<f64> {
        dispatch!(self, planet_longitude(julian_day, body))
    }
}

impl NodesService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(NodesService, self)
    }
    fn nodes_apsides(
        &self,
        julian_day: f64,
        body: BodyId,
        method: NodesMethod,
    ) -> Result<NodesApsidesData> {
        dispatch!(self, nodes_apsides(julian_day, body, method))
    }
}

impl ReturnCrossingService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(ReturnCrossingService, self)
    }
    fn solar_crossing(&self, request: &ReturnCrossingRequest) -> Result<f64> {
        dispatch!(self, solar_crossing(request))
    }
    fn lunar_crossing(&self, request: &ReturnCrossingRequest) -> Result<f64> {
        dispatch!(self, lunar_crossing(request))
    }
    fn lunar_node_crossing(&self, request: &ReturnCrossingRequest) -> Result<LunarNodeCrossing> {
        dispatch!(self, lunar_node_crossing(request))
    }
    fn heliocentric_crossing(&self, request: &ReturnCrossingRequest, body: BodyId) -> Result<f64> {
        dispatch!(self, heliocentric_crossing(request, body))
    }
}

impl RiseSetService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(RiseSetService, self)
    }
    fn allows_single_events(&self, searched: [f64; 2]) -> bool {
        dispatch!(self, allows_single_events(searched))
    }
    fn next_rise(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>> {
        dispatch!(self, next_rise(julian_day, body, latitude, longitude))
    }
    fn next_set(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>> {
        dispatch!(self, next_set(julian_day, body, latitude, longitude))
    }
    fn rise_set(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<RiseSetEvents> {
        dispatch!(self, rise_set(julian_day, body, latitude, longitude))
    }
    fn meridian_transit(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>> {
        dispatch!(
            self,
            meridian_transit(julian_day, body, latitude, longitude)
        )
    }
}

impl EclipseSearchService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(EclipseSearchService, self)
    }
    fn next_solar_eclipse(&self, julian_day: f64) -> Result<Option<GlobalSolarEclipse>> {
        dispatch!(self, next_solar_eclipse(julian_day))
    }
    fn next_lunar_eclipse(&self, julian_day: f64) -> Result<Option<GlobalLunarEclipse>> {
        dispatch!(self, next_lunar_eclipse(julian_day))
    }
    // Optional capabilities must reach the selected owner too. Inheriting the
    // neutral trait's unavailable defaults silently discarded real Lib metadata.
    fn solar_eclipse_saros(&self, julian_day: f64) -> Result<Option<i32>> {
        dispatch!(self, solar_eclipse_saros(julian_day))
    }
    fn lunar_eclipse_saros(&self, julian_day: f64) -> Result<Option<i32>> {
        dispatch!(self, lunar_eclipse_saros(julian_day))
    }
    fn solar_eclipse_gamma(&self, julian_day: f64) -> Result<Option<f64>> {
        dispatch!(self, solar_eclipse_gamma(julian_day))
    }
    fn solar_eclipse_duration_minutes(&self, julian_day: f64) -> Result<Option<f64>> {
        dispatch!(self, solar_eclipse_duration_minutes(julian_day))
    }
}

impl LocalEclipseService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(LocalEclipseService, self)
    }
    fn next_solar_eclipse_local(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<LocalSolarEclipse>> {
        dispatch!(
            self,
            next_solar_eclipse_local(julian_day, latitude, longitude)
        )
    }
    fn next_lunar_eclipse_local(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<LocalLunarEclipse>> {
        dispatch!(
            self,
            next_lunar_eclipse_local(julian_day, latitude, longitude)
        )
    }
    fn lunar_eclipse_magnitudes(&self, julian_day: f64) -> Result<(f64, f64)> {
        dispatch!(self, lunar_eclipse_magnitudes(julian_day))
    }
}

impl TwilightService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(TwilightService, self)
    }
    fn twilight_crossing(
        &self,
        julian_day: f64,
        kind: TwilightKind,
        rising: bool,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>> {
        dispatch!(
            self,
            twilight_crossing(julian_day, kind, rising, latitude, longitude)
        )
    }
}

impl OccultationService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(OccultationService, self)
    }
    fn next_occultation_global(
        &self,
        julian_day: f64,
        body: BodyId,
    ) -> Result<Option<OccultationHit>> {
        dispatch!(self, next_occultation_global(julian_day, body))
    }
    fn next_occultation_local(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<OccultationHit>> {
        dispatch!(
            self,
            next_occultation_local(julian_day, body, latitude, longitude)
        )
    }
}

impl HeliacalService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(HeliacalService, self)
    }
    fn next_heliacal_event(
        &self,
        julian_day: f64,
        body_name: &str,
        event: HeliacalEventKind,
        observer: HeliacalObserver,
        atmosphere: HeliacalAtmosphere,
        viewer: HeliacalViewer,
    ) -> Result<Option<f64>> {
        dispatch!(
            self,
            next_heliacal_event(julian_day, body_name, event, observer, atmosphere, viewer)
        )
    }
}

impl SiderealService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(SiderealService, self)
    }
    fn ayanamsa(&self, julian_day: f64, mode: SiderealModeWithParams) -> Result<f64> {
        dispatch!(self, ayanamsa(julian_day, mode))
    }
    fn ayanamsa_in_frame(
        &self,
        julian_day: f64,
        mode: SiderealModeWithParams,
        perspective: Perspective,
    ) -> Result<f64> {
        dispatch!(self, ayanamsa_in_frame(julian_day, mode, perspective))
    }
}

impl DataIdentityService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(DataIdentityService, self)
    }
    fn data_identity(&self) -> DataIdentity {
        dispatch!(self, data_identity())
    }
}

impl DiagnosticsService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(DiagnosticsService, self)
    }
    fn diagnostics(&self) -> EngineDiagnostics {
        dispatch!(self, diagnostics())
    }
}

impl CoverageService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(CoverageService, self)
    }
    fn body_coverage(&self, body_id: i32, julian_day: f64) -> Option<BodyCoverage> {
        dispatch!(self, body_coverage(body_id, julian_day))
    }
}

impl TraceService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(TraceService, self)
    }
    fn trace_results(&self) -> Option<BTreeMap<i32, String>> {
        dispatch!(self, trace_results())
    }

    /// Forward the selected backend's existing native trace lifecycle.
    /// The thread-bound guard isolates result harvesting and restores its parent
    /// on success, errors and unwinding. Unsupported channels retain `None`;
    /// no source label, calculation, token or cache policy is introduced here.
    fn begin_trace_scope(&self) -> Option<Box<dyn TraceScope + '_>> {
        dispatch!(self, begin_trace_scope())
    }
}

impl LebInventoryService for CliBackend {
    fn engine(&self) -> EngineId {
        dispatch_engine!(LebInventoryService, self)
    }
    fn leb_inventory(&self) -> Option<LebInventory> {
        dispatch!(self, leb_inventory())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Searches from the command line run on the same proofs as the library.
    #[test]
    fn the_selected_backend_forwards_the_proof_of_continuous_motion() {
        let owner = || {
            LibEphemerisBackend::with_default_leb_file_in(
                None,
                Some("auto"),
                "/synthetic-only/bundled-data".into(),
            )
            .unwrap()
        };
        let year = [2_451_545.0, 2_451_910.0];
        for backend in [
            CliBackend::LibEphemeris(owner()),
            CliBackend::RetainedLibEphemeris(Rc::new(owner())),
        ] {
            assert!(backend.continuous_motion(year, 0).is_some());
            assert!(backend.allows_single_events(year));
            let single = (
                backend.next_rise(year[0], BodyId(0), 41.9, 12.5).unwrap(),
                backend.next_set(year[0], BodyId(0), 41.9, 12.5).unwrap(),
            );
            let pair = backend.rise_set(year[0], BodyId(0), 41.9, 12.5).unwrap();
            assert_eq!(single, (pair.rise_jd, pair.set_jd));
        }
    }

    #[test]
    fn leb_data_dir_override_uses_the_native_directory_setter() {
        let backend = CliBackend::select(EngineKind::LibEphemeris)
            .unwrap()
            .with_ephe_path_override(PathBuf::from("/tmp/ephe"))
            .expect("a directory configures the native path without rebinding LEB files");
        assert_eq!(backend.kind(), EngineKind::LibEphemeris);
    }

    #[test]
    fn default_request_preserves_libephemeris_data_errors() {
        use std::{ffi::OsString, sync::Arc};
        struct Environment;
        impl crate::invocation_services::CommandEnvironment for Environment {
            fn var_os(&self, name: &str) -> Option<OsString> {
                match name {
                    "HOME" => Some("/synthetic-only/libephemeris-home".into()),
                    LEB_PATH_ENV => Some("/synthetic-only/missing-default.leb2".into()),
                    _ => None,
                }
            }
        }
        let services = Arc::new(crate::invocation_services::CommandServices {
            environment: Some(Arc::new(Environment)),
            ..Default::default()
        });
        crate::invocation_services::with_services(services, || {
            let explicit = CliBackend::for_request(Some("libephemeris"))
                .expect_err("the selected file is absent");
            for request in [None, Some(""), Some("   "), Some("leb")] {
                let error = CliBackend::for_request(request)
                    .expect_err("the default must not substitute Swiss for an absent file");
                assert_eq!(error.to_string(), explicit.to_string());
            }
            let KerykeionError::IoError { path, .. } = explicit else {
                panic!("missing image must retain a typed IO failure");
            };
            assert_eq!(path, "/synthetic-only/missing-default.leb2");
        });
        let error = CliBackend::for_request(Some("de405"))
            .expect_err("unknown engines must refuse, never fall back");
        assert!(matches!(error, KerykeionError::UnknownValue { .. }));
    }

    #[test]
    fn explicit_swiss_requests_report_unavailable_build_support() {
        for request in ["swiss", "native", "swisseph-native"] {
            let error = CliBackend::for_request(Some(request))
                .expect_err("an optional adapter cannot be selected when not linked");
            assert!(matches!(
                error,
                KerykeionError::UnsupportedCapability { .. }
            ));
            assert!(error.to_string().contains("native-swiss"));
        }
        let kind = EngineKind::NativeSwiss;
        assert!(CliBackend::select(kind).is_err());
        assert!(
            CliBackend::select(kind)
                .and_then(|backend| backend.with_ephe_path_override(PathBuf::from("/unused")))
                .is_err()
        );
    }

    #[test]
    fn cli_skyfield_setup_uses_local_spk_and_preserves_explicit_leb_file() {
        use kerykeion_core::backend::EphemerisSource;
        use kerykeion_core::backend::diagnostics::{CalculationModeStatus, LebCalculationMode};
        use std::{ffi::OsString, sync::Arc};
        struct Environment(BTreeMap<&'static str, OsString>);
        impl crate::invocation_services::CommandEnvironment for Environment {
            fn var_os(&self, name: &str) -> Option<OsString> {
                self.0.get(name).cloned()
            }
        }
        let Some(spk) = crate::tests::external_ephemeris_file("de440.bsp") else {
            return;
        };
        let root = spk
            .parent()
            .expect("the SPK has a data directory")
            .to_path_buf();
        assert_eq!(std::fs::metadata(&spk).unwrap().len(), 119_799_808);
        let fields = BTreeMap::from([
            ("KERYKEION_LEB_MODE", OsString::from("\u{2003} SkyField \t")),
            ("LIBEPHEMERIS_PRECISION", OsString::from("medium")),
            ("LIBEPHEMERIS_DATA_DIR", root.into_os_string()),
            ("HOME", OsString::from("/not/the/process/home")),
        ]);
        let services = Arc::new(crate::invocation_services::CommandServices {
            environment: Some(Arc::new(Environment(fields.clone()))),
            ..Default::default()
        });
        let backend = crate::invocation_services::with_services(services, || {
            CliBackend::select(EngineKind::LibEphemeris)
        })
        .expect("explicit Skyfield must use the existing local SPK setup");
        assert_eq!(backend.kind(), EngineKind::LibEphemeris);
        let identity = backend.data_identity();
        assert_eq!(identity.source, EphemerisSource::Jpl);
        assert_eq!(identity.requested_source, EphemerisSource::Jpl);
        assert!(identity.source_is_requested);
        assert_eq!(identity.data_path.as_deref(), spk.to_str());
        let CalculationModeStatus::LibEphemeris {
            mode,
            precision_tier,
            network_policy,
        } = backend.diagnostics().mode
        else {
            panic!("the selected native owner must retain its diagnostic variant")
        };
        assert_eq!(mode, LebCalculationMode::Skyfield);
        assert_eq!(precision_tier, "medium");
        assert_eq!(network_policy, "allow");
        let inventory = backend.leb_inventory().unwrap();
        assert!(!inventory.is_ready());
        assert!(inventory.files.is_empty());
        assert!(backend.body_coverage(0, 2451545.0).is_none());

        // The root file action remains an explicit LEB selection, even with
        // a Skyfield import-mode request in the same invocation environment.
        let Some(leb) = crate::tests::external_ephemeris_file("leb/base_core.leb2") else {
            return;
        };
        let mut explicit = fields;
        explicit.insert(
            crate::root_options::EXPLICIT_LEB_FILE,
            leb.clone().into_os_string(),
        );
        let services = Arc::new(crate::invocation_services::CommandServices {
            environment: Some(Arc::new(Environment(explicit))),
            ..Default::default()
        });
        let backend = crate::invocation_services::with_services(services, || {
            CliBackend::select(EngineKind::LibEphemeris)
        })
        .expect("explicit LEB file must retain its original constructor");
        assert_eq!(backend.data_identity().source, EphemerisSource::Leb);
        assert_eq!(backend.data_identity().data_path.as_deref(), leb.to_str());
        let CalculationModeStatus::LibEphemeris {
            mode,
            network_policy,
            ..
        } = backend.diagnostics().mode
        else {
            panic!("explicit file must retain native diagnostics")
        };
        assert_eq!(mode, LebCalculationMode::Leb);
        assert_eq!(network_policy, "sealed");
    }

    #[test]
    fn cli_skyfield_setup_preserves_missing_and_corrupt_spk_failures() {
        use std::{ffi::OsString, sync::Arc};
        struct Inputs(PathBuf);
        impl Drop for Inputs {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        struct Environment(PathBuf);
        impl crate::invocation_services::CommandEnvironment for Environment {
            fn var_os(&self, name: &str) -> Option<OsString> {
                match name {
                    "KERYKEION_LEB_MODE" => Some("skyfield".into()),
                    "LIBEPHEMERIS_PRECISION" => Some("medium".into()),
                    "LIBEPHEMERIS_DATA_DIR" => Some(self.0.clone().into_os_string()),
                    "HOME" => Some("/not/the/process/home".into()),
                    _ => None,
                }
            }
        }
        let directory = std::env::temp_dir().join(format!(
            "kerykeion-cli-skyfield-admission-{}",
            std::process::id()
        ));
        std::fs::create_dir(&directory).expect("test needs a fresh local SPK directory");
        let inputs = Inputs(directory);
        let services = || {
            Arc::new(crate::invocation_services::CommandServices {
                environment: Some(Arc::new(Environment(inputs.0.clone()))),
                ..Default::default()
            })
        };
        let missing = crate::invocation_services::with_services(services(), || {
            CliBackend::select(EngineKind::LibEphemeris)
        })
        .expect_err("missing selected SPK must not fall back to a LEB file");
        assert!(matches!(missing, KerykeionError::BackendFailure(_)));
        assert!(format!("{missing:?}").contains("SpkFileNotFound"));
        std::fs::write(inputs.0.join("de440.bsp"), b"malformed SPK").unwrap();
        let corrupt = crate::invocation_services::with_services(services(), || {
            CliBackend::select(EngineKind::LibEphemeris)
        })
        .expect_err("corrupt selected SPK must not publish another owner");
        assert!(matches!(corrupt, KerykeionError::BackendFailure(_)));
        assert!(format!("{corrupt:?}").contains("Spk"));
    }

    #[test]
    fn cli_optional_capabilities_forward_to_the_actual_lib_owner() {
        let Some(file) = crate::tests::external_ephemeris_file("leb/base_core.leb2") else {
            return;
        };
        let backend = CliBackend::LibEphemeris(LibEphemerisBackend::with_leb_file(file).unwrap());
        let CliBackend::LibEphemeris(native) = &backend else {
            unreachable!()
        };
        // Compare in memory to the very same selected owner, not persisted
        // vectors or numbers copied from a different ephemeris implementation.
        let day = 2460409.28;
        assert_eq!(
            backend.solar_eclipse_saros(day).unwrap(),
            native.solar_eclipse_saros(day).unwrap()
        );
        assert_eq!(
            backend.lunar_eclipse_saros(day).unwrap(),
            native.lunar_eclipse_saros(day).unwrap()
        );
        assert_eq!(
            backend.solar_eclipse_gamma(day).unwrap(),
            native.solar_eclipse_gamma(day).unwrap()
        );
        assert_eq!(
            backend.solar_eclipse_duration_minutes(day).unwrap(),
            native.solar_eclipse_duration_minutes(day).unwrap()
        );
        assert_eq!(
            backend.delta_t_days(day).unwrap().to_bits(),
            native.delta_t_days(day).unwrap().to_bits()
        );
        assert_eq!(
            backend.obliquity_with_nutation_cache(day).unwrap(),
            native.obliquity_with_nutation_cache(day).unwrap()
        );
        assert_eq!(
            backend
                .greenwich_sidereal_time_custom(day, Some(23.4), Some(0.0))
                .unwrap()
                .to_bits(),
            native
                .greenwich_sidereal_time_custom(day, Some(23.4), Some(0.0))
                .unwrap()
                .to_bits()
        );
    }

    /// Reuse the same admitted local NativeJpl setup as the CLI constructor.
    /// This owner performs no download or Source calculation; tests retain only
    /// labels and lifecycle observations, never astronomical result vectors.
    fn cli_native_jpl_provenance_backend() -> Option<CliBackend> {
        let spk = crate::tests::external_ephemeris_file("de440.bsp")?;
        let directory = spk
            .parent()
            .expect("the SPK has a data directory")
            .to_path_buf();
        assert_eq!(std::fs::metadata(spk).unwrap().len(), 119_799_808);
        let native = LibEphemerisBackend::with_discovered_setup_in(
            kerykeion_core::backend::libephemeris::LebDiscoveryOptions {
                directory: Some(directory),
                tier: Some("medium".into()),
                ..Default::default()
            },
            &kerykeion_core::backend::libephemeris::LebDiscoveryEnv {
                mode: Some("skyfield".into()),
                ..Default::default()
            },
        )
        .expect("the approved local SPK must bind without another provider");
        Some(CliBackend::LibEphemeris(native))
    }

    /// The retained J2000 input enters the existing prepared-subject pipeline.
    /// Major bodies, an analytical node and a curated minor body deliberately
    /// share one configured mode while keeping their actual distinct sources.
    #[test]
    fn cli_native_jpl_provenance_preserves_real_model_and_minor_sources() {
        use kerykeion_core::foundation::points::AstrologicalPoint;
        use kerykeion_core::subjects::subject::{BirthData, PreparedSubject};

        let Some(backend) = cli_native_jpl_provenance_backend() else {
            return;
        };
        let CliBackend::LibEphemeris(native) = &backend else {
            unreachable!("fixture selects the native LibEphemeris owner")
        };
        let points = vec![
            AstrologicalPoint::Sun,
            AstrologicalPoint::Moon,
            AstrologicalPoint::MeanNorthLunarNode,
            AstrologicalPoint::Ceres,
        ];
        let input = BirthData {
            name: "Native source metadata".into(),
            year: Some(2000),
            month: Some(1),
            day: Some(1),
            hour: Some(12),
            minute: Some(0),
            lng: Some(12.5),
            lat: Some(41.9),
            tz_str: Some("UTC".into()),
            active_points: Some(points.clone()),
            calculate_lunar_phase: false,
            ..Default::default()
        };
        let prepared = PreparedSubject::from_civil_offset(&input, 0).unwrap();
        let expected = prepared
            .calculate(native)
            .result
            .expect("the actual native owner must serve these admitted points");
        let expected = serde_json::to_value(expected).unwrap();
        assert_eq!(expected["sun"]["source"].as_str(), Some("Skyfield"));
        assert_eq!(
            expected["mean_north_lunar_node"]["source"].as_str(),
            Some("Analytical")
        );
        // The pinned SDK's nbody provider owns this curated-body request.
        assert_eq!(expected["ceres"]["source"].as_str(), Some("ASSIST"));
        assert_eq!(native.trace_results(), Some(BTreeMap::new()));

        let actual = prepared
            .calculate(&backend)
            .result
            .expect("the CLI wrapper must preserve the same native execution");
        let actual = serde_json::to_value(actual).unwrap();
        for point in points {
            for field in ["source", "precision_class"] {
                let path = format!("/{}/{field}", point.key());
                assert_eq!(
                    actual.pointer(&path).and_then(serde_json::Value::as_str),
                    expected.pointer(&path).and_then(serde_json::Value::as_str),
                    "CLI metadata differs from its actual answering owner: {path}"
                );
            }
        }
        assert_eq!(backend.trace_results(), Some(BTreeMap::new()));
    }

    /// CLI scope forwarding must isolate and restore the existing producer
    /// channel after both a successful nested call and an ordinary native error.
    #[test]
    fn cli_native_jpl_provenance_scopes_restore_parent_on_success_and_error() {
        use kerykeion_core::configuration::settings::BodyId;
        use kerykeion_core::foundation::enums::ZodiacType;
        use kerykeion_core::foundation::points::AstrologicalPoint;
        use kerykeion_core::foundation::systems::Perspective;

        let Some(backend) = cli_native_jpl_provenance_backend() else {
            return;
        };
        let CliBackend::LibEphemeris(native) = &backend else {
            unreachable!("fixture selects the native LibEphemeris owner")
        };
        let request = |moon| PositionRequest {
            julian_day: 2_451_545.0,
            body: BodyId(if moon { 1 } else { 0 }),
            point: if moon {
                AstrologicalPoint::Moon
            } else {
                AstrologicalPoint::Sun
            },
            zodiac: ZodiacType::Tropical,
            sidereal: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        };
        let mut invalid = request(false);
        invalid.julian_day = f64::NAN;
        let expected_error = native
            .position(&invalid)
            .expect_err("the unchanged native owner must refuse this invalid request");
        let outer = native.begin_trace_scope().expect("native trace channel");
        native.position(&request(false)).unwrap();
        let parent = native.trace_results().unwrap();
        assert_eq!(parent.get(&0).map(String::as_str), Some("Skyfield"));
        {
            let _inner = backend
                .begin_trace_scope()
                .expect("the CLI wrapper must forward its selected trace scope");
            assert_eq!(backend.trace_results(), Some(BTreeMap::new()));
            backend.position(&request(true)).unwrap();
            assert_eq!(
                backend.trace_results().unwrap().get(&1).map(String::as_str),
                Some("Skyfield")
            );
        }
        assert_eq!(backend.trace_results(), Some(parent.clone()));
        let failure = (|| -> Result<()> {
            let _inner = backend
                .begin_trace_scope()
                .expect("the CLI wrapper must forward its selected trace scope");
            backend.position(&request(true))?;
            backend.position(&invalid)?;
            Ok(())
        })();
        let actual_error = failure.expect_err("CLI forwarding must preserve the native refusal");
        assert_eq!(
            std::mem::discriminant(&actual_error),
            std::mem::discriminant(&expected_error)
        );
        assert_eq!(actual_error.kind(), expected_error.kind());
        assert_eq!(actual_error.to_string(), expected_error.to_string());
        assert_eq!(backend.trace_results(), Some(parent));
        drop(outer);
        assert_eq!(backend.trace_results(), Some(BTreeMap::new()));
    }
}
