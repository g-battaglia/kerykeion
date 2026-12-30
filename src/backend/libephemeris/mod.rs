//! Primary native LibEphemeris adapter for the backend-neutral Kerykeion contracts.
//!
//! Native [`libephemeris_core::native::Session`] and
//! [`libephemeris_core::config::Runtime`] own provider selection, clocks,
//! astronomical calculations and data resources. This module maps typed body,
//! flag, unit, configuration and error contracts; it never invokes Python or
//! compensates numerical results.
//!
//! [`LibEphemerisBackend::with_default_leb_file`] captures native configuration
//! and keeps data acquisition lazy **unless** an explicit file override is set.
//! The SDK selects cumulative installed files or its bundled image. Explicit
//! file/directory constructors eagerly admit their chosen images and retain
//! their validation policy; admission alone does not establish body/date coverage.
//! Each request has an independent configuration snapshot over shared immutable
//! resources. Missing data and unsupported operations remain explicit errors;
//! No other engine is used on failure.
//!
//! Explicit local JPL and Horizons setups retain their native registry/client.
//! Auto positions execute the synchronous SDK provider chain. Session reset,
//! close and reopen preserve the adapter's selected configuration while keeping
//! transient observer/sidereal settings local to each public request.
//!
//! # Ownership and lifecycle
//!
//! Borrow one backend for sequential calls, or put it in [`std::sync::Arc`] to
//! share the same owner. `Arc::clone` adds a reference; it does not duplicate
//! image bytes or create an independent configuration/lifecycle. Most resource
//! setters, reset and close require exclusive mutable access. Request contexts
//! share immutable image handles and coefficient caches, not calculated positions.
//! See [`LibEphemerisBackend`] for reset/close/reopen and memory-accounting limits.
//!
//! # Offline factories
//!
//! An installed compatible LEB image with the required coverage is needed, so
//! this example is intended to be compile-checked rather than executed by
//! Rustdoc. The existing `examples/offline_factories.rs` integration example
//! exercises natal subjects, returns and Sun events with data; eclipse execution
//! has its own `examples/offline_eclipses.rs`. Those are separate execution checks,
//! not evidence that the current local datasets have passed admission.
//!
//! ```no_run
//! use kerykeion_core::subjects::subject::{BirthData, create_subject};
//! use kerykeion_core::techniques::returns::{ReturnFactory, ReturnLocation, ReturnOptions};
//! use kerykeion_core::sky::sun_times::SunTimesFactory;
//! use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
//!
//! let backend = LibEphemerisBackend::with_default_leb_file()?;
//! let data = BirthData {
//!     name: "Offline natal".to_owned(),
//!     year: Some(1990), month: Some(6), day: Some(15),
//!     hour: Some(12), minute: Some(0),
//!     lng: Some(-0.12), lat: Some(51.5), tz_str: Some("Europe/London".to_owned()),
//!     ..BirthData::default()
//! };
//! let natal = create_subject(&backend, &data)?;
//! let location = ReturnLocation::offline(
//!     Some(12.5), Some(41.9), Some("Europe/Rome"), None, None, None,
//! )?;
//! let returns = ReturnFactory::new(natal, location, false, ReturnOptions::default())?;
//! let solar = returns.next_return_from_year(&backend, 2025, "Solar")?;
//! let lunar = returns.next_return_from_year(&backend, 2025, "Lunar")?;
//! let sun = SunTimesFactory::from_date(2023, 2, 25, 41.9, 12.5, "Europe/Rome", &backend)?;
//! assert!(sun.sunrise.is_some() && sun.solar_noon.is_some());
//! use kerykeion_core::sky::eclipses::{BackendEclipses, search_global};
//! use kerykeion_core::foundation::enums::ZodiacType;
//! let eclipses = BackendEclipses::new(&backend, ZodiacType::Tropical, None);
//! let found = search_global(&eclipses, Some(2023), 1, ZodiacType::Tropical, None)?;
//! assert_eq!(found.solar_eclipses.len(), 1);
//! # Ok::<(), kerykeion_core::KerykeionError>(())
//! ```

mod construction;
mod continuous_motion;
mod facade;
mod mapping;
mod position_diagnostics;
mod search_positions;
mod services;
mod star_batch_facade;

use std::path::PathBuf;

#[cfg(test)]
use libephemeris_core::api::{FLG_BARYCTR, FLG_EQUATORIAL, FLG_HELCTR, FLG_TRUEPOS, SIDM_LAHIRI};
use libephemeris_core::constants::{
    FLG_NONUT, FLG_SIDEREAL, FLG_SPEED, FLG_SWIEPH, FLG_TOPOCTR, SIDM_USER,
};
use libephemeris_core::context::{EphemerisContext, Observer, ProviderMode, Tier};
use libephemeris_core::errors::Error as LebError;
#[cfg(test)]
use libephemeris_core::houses::{ASCMC_ASC, ASCMC_MC, ASCMC_VERTEX};
use libephemeris_core::leb::LebFile;
use libephemeris_core::sidereal::{DYNAMIC_AYANAMSHA_MODES, strip_to_base_mode};
#[cfg(test)]
use libephemeris_core::sidereal::{SiderealRoute, resolve_sidereal_route};

use crate::backend::diagnostics::LebCalculationMode;
#[cfg(test)]
use crate::backend::{
    DataIdentityService, EquatorialService, HouseRequest, HouseService, PositionService,
    PrecisionClass, TimeAngleService,
};
use crate::backend::{
    EclipticPosition, EquatorialFullPosition, EquatorialRequest, PositionRequest,
    SiderealModeWithParams,
};
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::{KerykeionError, Result};
#[cfg(test)]
use crate::foundation::points::AstrologicalPoint;
#[cfg(test)]
use crate::foundation::systems::Perspective;
use crate::foundation::systems::SiderealMode;

// Keep the existing crate-local paths used by the other native adapters.
use mapping::{context_mode_for, map_sidereal_mode};
pub(crate) use mapping::{map_body, map_leb_error, normalize, unknown_body};

mod auto;
mod auto_equatorial;
mod catalog;
mod dataset;
/// Source-precedence environment/TOML/default discovery (binding layer).
pub mod discovery;
mod eclipses;
mod events;
mod time_equ;
mod utc;
pub use events::{
    RawHelioCrossingError, RawLunarCrossingError, RawNodeCrossingError, RawSolarCrossingError,
    RawStarError, RawStarPlace, crossing_direction_word, phenomena_observer_error,
    phenomena_unknown_body_error,
};
pub use position_diagnostics::{EphemerisRange, PositionBodyError};
pub use sidereal::{
    FacadePositionError, FacadeUtError, POSITION_FORMAT_METADATA, RawPositionError,
    missing_position_body_message,
};
pub use utc::RawUtcError;
mod heliacal;
mod horizons;
#[cfg(test)]
mod horizons_house_tests;
#[cfg(test)]
mod horizons_reentry_tests;
#[cfg(test)]
mod horizons_test_input;
#[cfg(test)]
mod horizons_time_tests;
mod iers;
/// Session/configuration lifecycle: reset vs close, preserved sets, re-bind plan.
pub mod lifecycle;
pub use iers::{IersManifest, IersTable};
mod local_spk_path;
mod polar_houses;
pub use local_spk_path::LocalSpkRegistry;
#[cfg(test)]
mod auto_equatorial_tests;
#[cfg(test)]
mod auto_fallback_tests;
#[cfg(test)]
mod auto_local_tests;
#[cfg(test)]
mod auto_remote_tests;
#[cfg(test)]
mod external_test_data;
mod metadata;
mod native_jpl;
mod runtime;
/// Deferred real fixed-star trace publication for native batch orchestration.
pub use metadata::DeferredStarTrace;
/// Native descriptive body-name tables; see [`PlanetNameMetadata`] for scope.
pub use metadata::PlanetNameMetadata;
pub use runtime::CapturedNativeConfiguration;
use runtime::{ContextAdmissionError, native_configuration_error};
mod nodaps;
pub use nodaps::RawNodesError;
mod occultations;
pub use eclipses::{RawEclipseError, saros_series_number};
pub use heliacal::{
    HELIACAL_METADATA, RawHeliacalError, RawVisibilityError, heliacal_object_number,
};
pub use occultations::RawOccultationError;
mod retained_sessions;
mod rise;
mod sidereal;
use libephemeris_core::positions::context_serving as serving;
mod storage;
pub use storage::LebFileLoadError;
mod validation;
use storage::StorageMode;
pub use validation::LebValidationPolicy;
#[cfg(test)]
mod memory;

/// Admit an immutable primary calculation session over the actual native owner.
/// Resource discovery and lifecycle remain with the supplied SDK context.
fn primary_session(context: EphemerisContext) -> Result<libephemeris_core::api::Session> {
    context
        .primary_session_builder()
        .build()
        .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))
}

/// One admitted LEB configuration and the SDK sessions derived from it. The SDK
/// assigns a new cache identity when a session is built from a context.
struct LebPreparation {
    context: EphemerisContext,
    raw_positions: Option<sidereal::PreparedRawPositions>,
    /// Runtime snapshot this Auto preparation copies. The Runtime replaces its
    /// snapshot on every edit; holding this one keeps its address unique.
    runtime_snapshot: Option<std::sync::Arc<libephemeris_core::native::Session>>,
    sessions: retained_sessions::RetainedSessions,
}

impl LebPreparation {
    fn new(context: EphemerisContext) -> Self {
        Self {
            context,
            raw_positions: None,
            runtime_snapshot: None,
            sessions: Default::default(),
        }
    }
}

/// Identifies the pinned dependency; this is not a numerical certification.
pub const BACKEND_ID: &str = "libephemeris-core/2.1.0@ba77497023a5aed7a7da2d84e1bb47c142df0de8";

/// Live fixed-star catalog over the pinned engine table (no bound image needed).
pub use catalog::{
    leb_find_star, leb_is_known_star_name, leb_known_star_slugs, leb_star_catalog,
    leb_star_catalog_count, leb_star_catalog_lookup_sets,
};
/// Source-precedence discovery setup (options, environment legs, directory).
pub use discovery::{LebDiscoveryEnv, LebDiscoveryOptions, discovered_leb_directory};
/// Session/configuration lifecycle: reset vs close, preserved source, re-bind plan.
pub use lifecycle::{LebLifecycle, LebSourceSelection};

/// Environment variable selecting one explicit LEB container **file**.
///
/// Used by [`LibEphemerisBackend::with_default_leb_file`], not by explicit
/// directory constructors. Missing, blank or non-Unicode values leave native
/// discovery in control; this is not a dataset-directory override.
pub const LEB_PATH_ENV: &str = "KERYKEION_LEB_FILE";

/// Source calculation-mode override for environment-backed setup.
///
/// Offline discovery defaults to `auto` with the `analytical` feature and `leb`
/// without it. Text is trimmed and lowercased. Native discovery admits
/// `leb`, `auto`, `skyfield` and `horizons`; explicit single-image bindings admit
/// `leb`/`auto`. These are LibEphemeris provider modes, not engine selectors.
/// Constructors do not switch engines when a requested mode cannot serve an
/// operation. See [`LibEphemerisBackend::with_default_leb_file`] for errors.
pub const LEB_MODE_ENV: &str = "KERYKEION_LEB_MODE";

/// Home-relative directory used by the explicit-path resolver
/// [`discovery::resolve_default_leb_path`], not an absolute path or an I/O action.
/// Native Runtime discovery owns the default provider paths.
pub const DEFAULT_LEB_DIR: &str = ".libephemeris/leb";

/// Container basename used by [`discovery::resolve_default_leb_path`].
/// This names a file, not a directory or guaranteed coverage set. Native Runtime
/// defaults do not synthesize this filename.
pub const DEFAULT_LEB_FILE: &str = "base_core.leb2";

// ---------------------------------------------------------------------------
// Backend
// ---------------------------------------------------------------------------

/// An additional immutable container from the explicitly bound dataset.
/// File path and review fact travel with the image, not a dataset-wide guess.
struct AdditionalLebImage {
    /// Actual container path.
    label: String,
    /// Shared immutable image and bounded decoded-coefficient cache.
    image: LebFile,
    /// Explicit strict snapshot verification for this particular container.
    reviewed: bool,
}

/// Primary native backend with request-local configuration over shared resources.
///
/// [`Self::with_default_leb_file`] captures native configuration and defers data
/// discovery unless an explicit file was supplied. Explicit file/directory
/// constructors eagerly admit their selected images. The selected provider,
/// body and date determine whether a later calculation is available; compatible
/// containers and matching digests do not certify accuracy or data coverage.
///
/// # Sharing and configuration
///
/// The backend itself is not `Clone`. Use [`std::sync::Arc`] to share one owner,
/// or construct separate owners when independent configuration is needed.
/// Request contexts cheaply clone immutable resource handles and bounded
/// decoded-coefficient caches; they do not retain calculated positions. Per-call
/// observer and sidereal settings are applied to independent context snapshots.
/// Explicit raw setters instead persist on this owner until cleared or reset.
/// Most configuration/lifecycle edits require `&mut self`; sharing an `Arc`
/// does not grant mutable access or make a multi-operation sequence atomic.
///
/// # Resource lifecycle
///
/// * [`Self::reset_session`] clears raw observer/sidereal overrides, retaining
///   the selected mode, images and provider configuration. It does not reopen.
/// * [`Self::release_data_cache`] cools decoded/mapped data without unbinding it.
/// * [`Self::close`] drops this owner's serving handles and marks it closed;
///   already shared resource handles are not revoked. Data-serving operations
///   refuse until [`Self::reopen`]. Static metadata/pure helpers need no owner.
/// * `reopen` re-reads explicit selections using their retained admission/storage
///   policy, or re-enables lazy acquisition from captured native configuration.
///
/// [`Self::memory_usage`] and related accessors describe retained LEB resources,
/// not total process memory or JPL/remote-client allocations. Missing resources,
/// unavailable coverage and unsupported operations remain explicit errors.
/// Provider routing stays inside LibEphemeris. Results receive no numerical compensation.
pub struct LibEphemerisBackend {
    /// Display label of the selected LEB set/local SPK or native discovery.
    /// Retained across [`Self::close`] as the preserved request leg; not proof of
    /// an opened file, actual source or successful coverage.
    label: String,
    /// Optional explicit immutable image, cheaply cloned by handle per request.
    /// Native Runtime owners keep selected resources separately, so absence need
    /// not mean closed. Close drops this owner's handle, not other live clones.
    image: Option<LebFile>,
    /// Explicit NativeJpl registry over one owned, structurally admitted SPK.
    /// It never contains a substitute LEB image and is released on close.
    native_jpl_context: Option<EphemerisContext>,
    /// Optional `Arc`-shared native configuration/discovery owner. Requests share
    /// immutable resources; observer/sidereal snapshots and calculations remain
    /// request-local. The retained owner survives close with its configuration.
    runtime: Option<std::sync::Arc<libephemeris_core::config::Runtime>>,
    /// Last acquired immutable native resource snapshot, for data identity and
    /// memory diagnostics without forcing discovery during import/configuration.
    runtime_context: std::sync::Mutex<Option<EphemerisContext>>,
    /// Late acquisition and actual opened-main receipt for Runtime JPL positions.
    /// Path changes replace this generation so an in-flight read cannot publish
    /// an old image under the new selection.
    main_image: std::sync::Mutex<libephemeris_core::native::MainImageLifecycle>,
    /// Successfully acquired LEB configuration and immutable image handles.
    /// Resource setters and close invalidate this preparation. The SDK owns
    /// its position cache; at most one configured position session is retained.
    leb_context: std::sync::Mutex<Option<LebPreparation>>,
    /// Immutable cumulative coverage dispatch, sharing the admitted image set.
    /// Every body/date lookup still runs; resource configuration/close invalidates
    /// the index together with the unconfigured native context.
    coverage_index: std::sync::Mutex<Option<metadata::PreparedCoverage>>,
    /// Client and vector cache for explicit Horizons queries only. Native
    /// `Runtime` owners retain their own client; Auto uses local providers.
    horizons_context: Option<std::sync::Mutex<Option<EphemerisContext>>>,
    /// Explicit strict snapshot digest agreement, not scientific acceptance.
    /// Compatible-mode artifacts remain unverified regardless of filename.
    reviewed: bool,
    /// Additional live containers in producer tier/group priority order.
    additional_images: Vec<AdditionalLebImage>,
    /// Actual configured directory for grouped setup; single-file identity
    /// continues to use its exact file label.
    dataset_directory: Option<String>,
    /// Explicit active tier for cumulative provisioning; legacy constructors
    /// retain their image-derived tier and default behavior.
    cumulative_tier: Option<Tier>,
    /// Explicit offline time inputs, independent of default SDK discovery.
    iers: Option<iers::IersBinding>,
    /// Session/configuration lifecycle: mode pin, preserved source
    /// selection and serving state (reset vs close, re-bind plan).
    lifecycle: LebLifecycle,
    /// Admission policy retained across teardown/rebinding; default is hash-free.
    validation: LebValidationPolicy,
    /// Explicit per-image cap, retained across reopen. Native discovery
    /// otherwise keeps the SDK reader's configured budget.
    decoded_cache_budget: Option<usize>,
    /// Private capability: mapped mode is only admitted by an unsafe constructor.
    /// Includes all selected files and every later reopen generation.
    storage: StorageMode,
    /// Owner-local raw mode/TT epoch/degree offset, overriding request defaults.
    /// Vendor SIDBIT flags never enter the neutral core request schema.
    raw_sidereal: Option<(i32, f64, f64)>,
    /// None uses request sites; Some(None) is the source's globally unset site.
    /// Some(Some(...)) stores east/north degrees and metre height unchanged.
    raw_topo: Option<Option<(f64, f64, f64)>>,
}

impl LibEphemerisBackend {
    /// Version of the compiled native library, without acquiring data or a Session.
    ///
    /// The SDK publishes its package version in its compiled default user agent.
    /// This accessor removes that identifier's documented library prefix; it
    /// returns `None` if a future SDK changes that format. No network is used.
    pub fn library_version() -> Option<&'static str> {
        libephemeris_core::net::DEFAULT_USER_AGENT.strip_prefix("libephemeris-core/")
    }

    /// Store this owner's observer override without acquiring data.
    ///
    /// # Arguments
    ///
    /// * `lon` — Geographic longitude in degrees, positive east.
    /// * `lat` — Geographic latitude in degrees, positive north.
    /// * `alt` — Observer height in metres, passed unchanged to native geometry.
    ///
    /// Storage performs no geometry or validation; native observer construction
    /// validates when consumed. The source facade admits coordinates before
    /// storage, including longitude through 360 degrees. A non-finite stored
    /// height is not attached as a guessed finite site by context preparation.
    /// This owner-local site overrides a position request's inherited site; it
    /// does not by itself select topocentric output. [`Self::reset_session`]
    /// clears the override. No C-global observer or independent-owner isolation
    /// is implied.
    pub fn set_topo(&mut self, lon: f64, lat: f64, alt: f64) {
        self.raw_topo = Some(Some((lon, lat, alt)));
    }

    /// Mark the source global observer unset without closing data or sessions.
    ///
    /// Later TOP positions fail for a missing site even when a stale inherited
    /// request contains one. Explicit geometry arguments remain per-operation.
    pub fn clear_topo(&mut self) {
        self.raw_topo = Some(None);
    }

    /// Restore per-request observer dispatch for an explicit convenience call.
    ///
    /// No calculation, geometry, data release or failure; the facade restores
    /// its global observer before the next read, including after exceptions.
    pub fn use_request_topo(&mut self) {
        self.raw_topo = None;
    }

    /// Choose the effective global or inherited request observer triple.
    ///
    /// Retain east/north degrees/metres unchanged, including no-site state;
    /// validation and errors belong to the native consuming operation.
    pub(crate) fn effective_topo(
        &self,
        request: Option<(f64, f64, f64)>,
    ) -> Option<(f64, f64, f64)> {
        self.raw_topo.unwrap_or(request)
    }

    /// Store a raw sidereal ID and USER epoch/offset for subsequent reads.
    ///
    /// # Arguments
    ///
    /// * `mode` — Native mode identifier, including any native projection/SIDBIT
    ///   or `USER_UT` bits. This is not a neutral [`SiderealMode`] enum value.
    /// * `t0` — USER reference epoch as a Julian day in TT, or UT with `USER_UT`.
    /// * `ayan_t0` — USER ayanamsa offset at that reference epoch, in degrees.
    ///
    /// The epoch is TT Julian days, or UT with USER_UT; offset is degrees.
    /// Storage does not acquire data, validate epochs or perform astronomy.
    /// Each computation installs the triple through the native context setter,
    /// preserving projection bits and native invalid-ID/value behavior.
    /// This owner-local selection takes precedence over neutral request modes.
    /// The binding surfaces setter warnings; callers must clear it for an
    /// explicit per-call named override. No global or thread-isolation claim.
    pub fn set_sid_mode(&mut self, mode: i32, t0: f64, ayan_t0: f64) {
        self.raw_sidereal = Some((mode, t0, ayan_t0));
    }

    /// Restore request-selected sidereal configuration without releasing data.
    ///
    /// Clears only the raw ID/epoch/degree override; later computations use
    /// their neutral request or native never-set default. No calculation,
    /// data acquisition or failure is possible.
    pub fn clear_sid_mode(&mut self) {
        self.raw_sidereal = None;
    }

    /// Find a native shorter-arc midpoint of two radian angles.
    ///
    /// Choose raw y minus x before reducing the first angle, fold the difference
    /// into (-pi,pi], take the positive half at exact opposition, then normalize
    /// only the final midpoint into [0,2pi). Native final normalization preserves
    /// near-zero snap and NaNs; zero alone becomes positive zero. No owner,
    /// epoch, files, mode or observer is acquired. This f64 helper does not
    /// itself preserve arbitrary-integer Python cancellation or operand errors.
    ///
    /// ```
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// assert_eq!(LibEphemerisBackend::radian_midpoint(0.0, 1.0), 0.5);
    /// ```
    pub fn radian_midpoint(x: f64, y: f64) -> f64 {
        let result = libephemeris_core::utils::rad_midp(x, y);
        if result == 0.0 { 0.0 } else { result }
    }

    /// Complete a radian midpoint from source-prepared scalar operands.
    ///
    /// The first radian angle has passed source modulo, including any rounded
    /// upper-bound artifact at 2pi. raw_difference is original y minus x, computed
    /// before conversion to f64 to preserve integer cancellation. Fold only the
    /// raw difference into (-pi,pi], halve the selected arc and normalize first
    /// plus that half with the native radian helper. Exact opposition takes the
    /// positive half; only final normalization applies near-zero snap, the
    /// half-open upper guard and positive zero. Nonfinite inputs retain native
    /// NaN. Source operand errors precede this pure f64 operation; no owner,
    /// files, epoch, mode or alternative model is acquired. Wider scalar subclass
    /// protocols are not inferred beyond the ordered boundary transport.
    ///
    /// ```
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// assert_eq!(LibEphemerisBackend::radian_midpoint_from_difference(1.0, 1.0), 1.5);
    /// ```
    pub fn radian_midpoint_from_difference(first: f64, raw_difference: f64) -> f64 {
        let tau = std::f64::consts::TAU;
        let mut difference = raw_difference.rem_euclid(tau);
        if difference > std::f64::consts::PI {
            difference -= tau;
        }
        Self::normalize_radians(first + difference / 2.0)
    }

    /// Find a native midpoint along the shorter arc between degree angles.
    ///
    /// Choose the raw x2-minus-x1 difference before reducing the first angle;
    /// fold into (-180,180], choose the clockwise arc at exact opposition,
    /// halve it and normalize only the final midpoint into [0,360).
    /// Native final normalization retains its near-zero snap and NaNs; zero
    /// alone is canonicalized to positive zero for Python modulo semantics.
    /// No owner, epoch, files, mode or observer is acquired. This f64 helper
    /// does not itself preserve arbitrary-integer Python operand protocols.
    ///
    /// ```
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// assert_eq!(LibEphemerisBackend::degree_midpoint(350.0, 10.0), 0.0);
    /// ```
    pub fn degree_midpoint(x1: f64, x2: f64) -> f64 {
        let result = libephemeris_core::utils::deg_midp(x1, x2);
        if result == 0.0 { 0.0 } else { result }
    }

    /// Complete a degree midpoint from source-prepared scalar operands.
    ///
    /// The first angle has passed source modulo, including a rounded upper-bound
    /// artifact at 360 degrees. raw_difference is x2 minus x1, computed before
    /// conversion to f64 so Python integers can
    /// cancel exactly. Reduce only that raw difference into (-180,180], choose
    /// the clockwise half at opposition, then normalize first plus half the
    /// difference with the native degree utility. Normalize only the final
    /// midpoint, preserving its exclusive near-zero snap; zero alone becomes
    /// positive zero. Nonfinite inputs produce native NaN. Operand errors are
    /// admitted by the public boundary in source order; no owner, files, epoch,
    /// mode or alternative model is acquired. Precision remains f64 after the
    /// ordered scalar transport; arbitrary subclass protocols are not inferred.
    ///
    /// ```
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// assert_eq!(LibEphemerisBackend::degree_midpoint_from_difference(10.0, 20.0), 20.0);
    /// ```
    pub fn degree_midpoint_from_difference(first: f64, raw_difference: f64) -> f64 {
        let mut difference = raw_difference.rem_euclid(360.0);
        if difference > 180.0 {
            difference -= 360.0;
        }
        let result = libephemeris_core::utils::degnorm(first + difference / 2.0);
        if result == 0.0 { 0.0 } else { result }
    }

    /// Return the native positive p1-minus-p2 degree difference.
    ///
    /// Wrap the original difference through the existing native difdegn helper,
    /// without a near-zero snap or half-turn fold. Ordinary results lie in
    /// [0,360); floating remainder rounding can retain exactly 360 degrees.
    /// Preserve that artifact, non-finite NaN and the native sign of zero.
    /// No owner, epoch, files, mode or observer is read. The public boundary
    /// converts the original scalar operands once before this native call.
    ///
    /// ```
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// assert_eq!(LibEphemerisBackend::positive_degree_difference(10.0, 20.0), 350.0);
    /// ```
    pub fn positive_degree_difference(p1: f64, p2: f64) -> f64 {
        libephemeris_core::utils::difdegn(p1, p2)
    }

    /// Return the native signed degree difference, folded into [-180,180).
    ///
    /// Read p1 minus p2 through the existing pure native difference helper.
    /// Full turns wrap and both exact half-turns fold to negative 180 degrees.
    /// Preserve native results without a near-zero snap, including NaN and
    /// signed zero. No owner, date, files, mode or observer is read. The public
    /// boundary converts the original scalar operands once before dispatch.
    ///
    /// ```
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// assert_eq!(LibEphemerisBackend::signed_degree_difference(180.0, 0.0), -180.0);
    /// ```
    pub fn signed_degree_difference(p1: f64, p2: f64) -> f64 {
        libephemeris_core::utils::difdeg2n(p1, p2)
    }

    /// Return the native signed radian difference, folded into [-pi,pi).
    ///
    /// Read p1 minus p2 through the existing pure native difference helper;
    /// full turns wrap and both exact half-turns fold to negative pi. Preserve
    /// non-finite NaN and signed zero unchanged. No owner, date, files, mode
    /// or place is read. The public boundary converts the original scalar
    /// operands once before this native call.
    ///
    /// ```
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// assert_eq!(LibEphemerisBackend::signed_radian_difference(1.0, 0.0), 1.0);
    /// ```
    pub fn signed_radian_difference(p1: f64, p2: f64) -> f64 {
        libephemeris_core::utils::difrad2n(p1, p2)
    }

    /// Normalize radians through the existing argument-only native utility.
    ///
    /// Native absolute inputs below the exclusive 1e-13-radian snap return
    /// zero; other inputs wrap into [0,2pi), folding an upper-bound artifact.
    /// Negative angles wrap forward and non-finite inputs produce native NaN.
    /// Preserve the SDK's zero sign: a negative full turn yields `-0.0` while
    /// a near-zero input within the snap threshold yields `+0.0`.
    /// No owner, date, files, mode or observer is acquired; scalar extraction
    /// errors belong to the public boundary. This is a pure angular-formatting
    /// operation, not an ephemeris model or scientific accuracy guarantee.
    ///
    /// ```
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// let turn = LibEphemerisBackend::normalize_radians(-std::f64::consts::TAU);
    /// assert_eq!(turn.to_bits(), (-0.0_f64).to_bits());
    /// assert_eq!(LibEphemerisBackend::normalize_radians(-0.0).to_bits(), 0);
    /// ```
    pub fn normalize_radians(x: f64) -> f64 {
        libephemeris_core::utils::radnorm(x)
    }

    /// Split decimal degrees into degree/minute/second/fraction/sign fields.
    ///
    /// Call the existing pure native utility once with rounding bits 1/2/4,
    /// zodiac bit 8, `KEEP_SIGN`/`KEEP_DEG` bits 16/32 and nakshatra bit 1024.
    /// Native rounding precedence, negative-input and raw segment-index rules
    /// are retained. The fourth field is fractional arcseconds without rounding
    /// and the integer seconds as a float with rounding. All other fields are
    /// integers. No owner, epoch, files or configuration is acquired.
    ///
    /// # Errors
    /// The checked SDK rejects NaN as an invalid value and infinite or absolute
    /// inputs of at least 2^63 degrees as out of range. This limit applies to
    /// the original angle, even when flags select a smaller segment.
    ///
    /// ```
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// assert_eq!(LibEphemerisBackend::split_degrees(45.5, 8).unwrap(), (15, 30, 0, 0.0, 1));
    /// ```
    pub fn split_degrees(degree: f64, roundflag: i32) -> Result<(i64, i64, i64, f64, i64)> {
        libephemeris_core::utils::split_deg_checked(degree, roundflag).map_err(
            |error| match error {
                LebError::IntegerOverflow => KerykeionError::range_error_with_source(
                    format!("split_deg requires |degree| < 2^63 degrees, got {degree}"),
                    error,
                ),
                LebError::NonFiniteArgument { .. } => KerykeionError::value_error_with_source(
                    format!("split_deg requires finite degrees, got {degree}"),
                    error,
                ),
                other => KerykeionError::BackendFailure(format!(
                    "libephemeris split_deg({degree}, {roundflag}): {other}"
                )),
            },
        )
    }

    /// Rotate finite angular coordinates using the native argument-only kernel.
    ///
    /// Longitude/RA, latitude/declination and obliquity are degrees; positive
    /// obliquity converts equatorial to ecliptic, negative converts back.
    /// Use unit radius because only angular words are returned, in that order;
    /// the caller retains its distance independently. No context, clock, data
    /// or sidereal mode is read. Non-finite arguments retain producer errors.
    pub fn rotate_coordinates(longitude: f64, latitude: f64, eps: f64) -> Result<[f64; 2]> {
        let result =
            libephemeris_core::native::cotrans(longitude, latitude, 1.0, eps).map_err(|error| {
                let detail = format!("libephemeris backend: coordinate rotation failed: {error:?}");
                match error {
                    LebError::NonFiniteArgument { .. } => {
                        KerykeionError::InvalidConfiguration(detail)
                    }
                    _ => KerykeionError::BackendFailure(detail),
                }
            })?;
        Ok([result[0], result[1]])
    }

    /// Rotate finite degree coordinates and their angular rates natively.
    ///
    /// Inputs are longitude/RA, latitude/declination, their rates in degrees
    /// per day, and fixed obliquity in degrees. Positive obliquity maps
    /// equatorial to ecliptic, negative the inverse. Read the existing analytic
    /// derivative at unit radius and zero radial rate, returning the two angles
    /// followed by their two rates; the caller retains its radial words.
    /// No context, clock, data or sidereal mode is read. Non-finite angular
    /// inputs and native failures propagate; pole conventions remain native.
    pub fn rotate_coordinates_with_rates(
        longitude: f64,
        latitude: f64,
        longitude_speed: f64,
        latitude_speed: f64,
        eps: f64,
    ) -> Result<[f64; 4]> {
        let (position, speed) = libephemeris_core::native::cotrans_sp(
            longitude,
            latitude,
            1.0,
            longitude_speed,
            latitude_speed,
            0.0,
            eps,
        )
        .map_err(|error| {
            let detail =
                format!("libephemeris backend: coordinate/rate rotation failed: {error:?}");
            match error {
                LebError::NonFiniteArgument { .. } => KerykeionError::InvalidConfiguration(detail),
                _ => KerykeionError::BackendFailure(detail),
            }
        })?;
        Ok([position[0], position[1], speed[0], speed[1]])
    }

    /// Source house-name metadata for a normalized Unicode selector code.
    ///
    /// Convert the scalar to a character, then delegate the producer's public
    /// catalogue. The binding folds ASCII case except i/g; the producer's
    /// metadata lookup maps g to Gauquelin and retains the distinct i system.
    /// Unknown selectors or non-scalars (including Python surrogates) return
    /// empty text, never a fabricated label/default system. No units, files,
    /// open calculation owner, astronomical computation or errors are involved.
    pub fn house_name(code: u32) -> &'static str {
        char::from_u32(code)
            .map(libephemeris_core::houses::house_name)
            .unwrap_or("")
    }

    /// Normalize one SDK house selector, retaining its original error message.
    ///
    /// # Errors
    /// Empty text and multi-character text are rejected.
    pub fn house_selector_from_text(selector: &str) -> libephemeris_core::errors::Result<char> {
        libephemeris_core::houses::hsys_from_str(selector)
    }

    /// Normalize an integer through the SDK's house selector rules.
    pub fn house_selector_from_int(selector: i32) -> char {
        libephemeris_core::houses::hsys_from_int(selector)
    }

    /// Source ayanamsa name metadata for a raw mode identifier.
    ///
    /// Delegates to the producer's static catalogue, using only the low byte
    /// of the two's-complement mode word. Predefined 0..46 return names; USER
    /// and unassigned IDs return the empty string, not an invented label.
    /// There are no astronomical units, data acquisition or errors; this
    /// metadata lookup is independent of an open calculation owner.
    pub fn ayanamsa_name(mode: i32) -> &'static str {
        libephemeris_core::sidereal::ayanamsha_name(mode)
    }

    /// Extended UT ayanamsa, retaining the producer's actual returned flag word.
    ///
    /// Validate finite UT Julian Day, raw SWIEPH/SPEED/SIDEREAL/NONUT bits and finite USER
    /// epoch/offset parameters, install the neutral mode on the owned context,
    /// then acquire one producer result. The tuple is (returned flags, offset
    /// degrees), not a requested-mask echo; NONUT selects the mean offset,
    /// otherwise the extended nutation-aware value. Raw flag meanings stay
    /// in this adapter. Missing anchors, model/date failures and producer advisories
    /// refuse explicitly without data substitution. This bounded raw route
    /// does not emulate other masks or change the existing factory getter.
    pub fn ayanamsa_ex_ut(
        &self,
        julian_day: f64,
        mode: SiderealModeWithParams,
        flags: i32,
    ) -> Result<(i32, f64)> {
        self.raw_ayanamsa_result(julian_day, mode, flags, false)
    }

    /// Acquire a raw planet-centric position directly at TT Julian Day.
    ///
    /// Target/center use native integer body identifiers and flags select the
    /// native frame/corrections/output layout. Install optional sidereal mode
    /// and finite USER epoch/degree offset on this owner's context, then call
    /// its TT entry once. Return six native words and actual returned flags.
    /// Default angular output is longitude/latitude degrees, distance AU and
    /// their daily rates; EQUATORIAL selects RA/declination, XYZ Cartesian AU,
    /// RADIANS angular radians. No caller TT-to-UT conversion is performed.
    /// Native endpoint/date/mask/model/data errors and nonempty advisories refuse
    /// without fallback. Stored raw ECL_T0, SSY_PLANE and ECL_DATE sidereal
    /// selections reach the same configured native Session. USER_UT keeps its
    /// original epoch and timescale bit; the SDK owns its clock conversion and
    /// validation order without an additional adapter-side Delta-T call.
    /// The pinned native frame/derivative has known strict source differences
    /// in some nutated longitudes/rates; no fitted correction or tolerance
    /// change is applied here. Numerical acceptance remains separate.
    pub fn calc_pctr_tt(
        &self,
        julian_day: f64,
        body: i32,
        center: i32,
        flags: i32,
        mode: Option<SiderealModeWithParams>,
    ) -> Result<([f64; 6], i32)> {
        let sidereal = mode
            .map(|mode| {
                Self::sidereal_selection(
                    ZodiacType::Sidereal,
                    Some(mode.mode),
                    mode.custom_t0,
                    mode.custom_ayan_t0,
                )
            })
            .transpose()?
            .flatten();
        self.planet_centric_position(julian_day, body, center, flags, sidereal)
            .map_err(FacadePositionError::into_domain)
    }

    /// Read one TT position and keep any coverage failure until the caller projects it.
    fn planet_centric_position(
        &self,
        julian_day: f64,
        body: i32,
        center: i32,
        flags: i32,
        sidereal: Option<(i32, f64, f64)>,
    ) -> std::result::Result<([f64; 6], i32), FacadePositionError> {
        let ctx = self.context_for(sidereal)?;
        let result = primary_session(ctx)?
            .calc_pctr(julian_day, body, center, flags)
            .map_err(|error| {
                FacadePositionError::position("raw TT planet-centric position", julian_day, error)
            })?;
        if !result.diagnostic.is_empty() {
            return Err(KerykeionError::UnsupportedCapability {
                operation: "raw TT planet-centric advisory".into(),
                reason: result.diagnostic,
            }
            .into());
        }
        Ok((result.values, result.returned_flags))
    }

    /// Extended TT ayanamsa with the producer's actual returned flag word.
    ///
    /// Inputs are finite TT Julian Day, SWIEPH/SPEED/SIDEREAL/NONUT bits and
    /// the neutral mode/finite USER reference JD/degree offset. Install the
    /// mode on the owned context and call its TT entry directly. The result
    /// is (actual flags, degree offset); NONUT gives mean, otherwise the
    /// nutation-aware extended value. No caller-side TT-to-UT conversion,
    /// requested-mask echo or data substitution. Missing anchors, invalid
    /// date/mode/masks, closed contexts and advisories fail explicitly.
    pub fn ayanamsa_ex_tt(
        &self,
        julian_day: f64,
        mode: SiderealModeWithParams,
        flags: i32,
    ) -> Result<(i32, f64)> {
        self.raw_ayanamsa_result(julian_day, mode, flags, true)
    }

    /// Validate and read one actual extended result in the requested scale.
    ///
    /// `tt` selects TT days, otherwise UT days. Check date/mask/USER domains,
    /// install the mode on the owned context, then call the corresponding
    /// producer entry once. Return its actual flags and degree offset; refuse
    /// native errors and nonempty advisories without conversion or fallback.
    /// Vendor flags and types stay here; factory getters remain unchanged.
    fn raw_ayanamsa_result(
        &self,
        julian_day: f64,
        mode: SiderealModeWithParams,
        flags: i32,
        tt: bool,
    ) -> Result<(i32, f64)> {
        if !julian_day.is_finite()
            || (mode.mode == SiderealMode::User
                && !matches!((mode.custom_t0, mode.custom_ayan_t0),
                    (Some(t0), Some(offset)) if t0.is_finite() && offset.is_finite()))
        {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "ayanamsa requires finite {} and finite USER epoch/offset",
                if tt { "TT" } else { "UT" }
            )));
        }
        if flags < 0 || flags & !(FLG_SWIEPH | FLG_SPEED | FLG_SIDEREAL | FLG_NONUT) != 0 {
            return Err(KerykeionError::UnsupportedCapability {
                operation: "raw ayanamsa flags".into(),
                reason: "only SWIEPH/SPEED/SIDEREAL/NONUT ayanamsa bits are served".into(),
            });
        }
        let sidereal = Self::sidereal_selection(
            ZodiacType::Sidereal,
            Some(mode.mode),
            mode.custom_t0,
            mode.custom_ayan_t0,
        )?;
        let ctx = self.ayanamsa_context(sidereal)?;
        // Error/advisory presentation remains part of the public contract;
        // every owner now executes the same primary numerical operation.
        let retained_presentation = self.raw_sidereal.is_some()
            || matches!(
                ctx.mode(),
                ProviderMode::NativeJpl | ProviderMode::HorizonsRemote
            );
        let operation = if retained_presentation {
            "retained ayanamsa"
        } else {
            "extended ayanamsa"
        };
        let session = crate::backend::libephemeris::primary_session(ctx)?;
        let result = if tt {
            session.get_ayanamsa_ex(julian_day, flags)
        } else {
            session.get_ayanamsa_ex_ut(julian_day, flags)
        }
        .map_err(|error| map_leb_error(operation, julian_day, error))?;
        if !retained_presentation && !result.diagnostic.is_empty() {
            return Err(KerykeionError::UnsupportedCapability {
                operation: "raw ayanamsa advisory".into(),
                reason: result.diagnostic,
            });
        }
        Ok(crate::backend::libephemeris::mapping::ayanamsa_with_flags(
            result,
        ))
    }

    /// Borrow the retained explicit-image admission policy.
    ///
    /// This performs no validation or I/O. The policy is replayed when explicit
    /// images are reopened; native-discovery resources remain SDK-owned. A strict
    /// policy describes required byte identity, not scientific acceptance.
    pub fn validation_policy(&self) -> &LebValidationPolicy {
        &self.validation
    }

    /// Return retained LEB `(owned_image_capacity, resident_decoded_bytes,
    /// decoded_byte_limit)`, all in bytes, without acquiring new data.
    ///
    /// Native discovery reports only its last acquired resource snapshot; zeroes
    /// can mean resources have not been acquired yet, not that data is unavailable.
    /// JPL, remote-client and unrelated owners' allocations are not included.
    /// Image vector capacity (zero for mappings) and caches are counted once, not per request/context.
    /// Zero owned capacity does not mean mapped pages use no RAM.
    /// Aggregate counts saturate at `usize::MAX`. The sum of per-image limits
    /// can exceed the SDK's shared Indexed retention ceiling. Decode scratch,
    /// metadata and process overhead are additional; this is not total RSS.
    /// Closed instances return zeroes without file I/O.
    pub fn memory_usage(&self) -> (usize, usize, usize) {
        self.retained_images()
            .iter()
            .fold((0, 0, 0), |(images, resident, limit), image| {
                let (r, l) = image.chunk_cache_memory().unwrap_or_default();
                (
                    images.saturating_add(image.allocated_image_bytes()),
                    resident.saturating_add(r),
                    limit.saturating_add(l),
                )
            })
    }

    /// File extent mapped into virtual address space, counted once per image.
    /// Zero for owned/closed images. NOT RSS or cgroup memory: faulted file pages
    /// may consume both. No I/O, hashing or artificial page faults occur here.
    pub fn mapped_file_bytes(&self) -> usize {
        self.retained_images().iter().fold(0_usize, |total, image| {
            total.saturating_add(image.mapped_file_bytes())
        })
    }

    /// Retained LEB2 v2 directory vector capacities, counted once per bound image.
    /// Additional to [`Self::memory_usage`]; excludes map/Arc/allocator overhead
    /// and is not total RSS. No parsing, I/O or hashing occurs. Immutable
    /// directories survive reset/cooling and coefficient budget zero, and are
    /// freed with the last image owner. Closed instances return zero.
    pub fn retained_chunk_index_bytes(&self) -> usize {
        self.retained_images().iter().fold(0_usize, |total, image| {
            total.saturating_add(image.retained_chunk_index_bytes())
        })
    }

    /// Set the retained decoded-coefficient cap per image.
    ///
    /// An image starts with a cap of 3 MiB when it is read by blocks, 1 MiB when
    /// it was copied to memory and 512 KiB when it is the bundled one.
    /// Native discovery uses the configured SDK reader budget until overridden.
    /// Indexed images still share the retention ceiling of their SDK domain.
    ///
    /// `bytes_per_image` is a byte budget, not a coefficient count or total RSS
    /// limit. Zero disables retention; oversized chunks still evaluate normally.
    /// Shrinking releases cached allocations, not image bytes. The setting
    /// survives reopen and is applied to later native acquisition. Aggregate
    /// limits multiply by the retained file count; shared request/context handles
    /// do not multiply them. A shared image's cache is affected for all holders.
    ///
    /// # Errors
    ///
    /// Native cache-budget failures map to [`KerykeionError::BackendFailure`].
    /// Images are updated in order, not transactionally: an error can leave
    /// earlier images updated while the owner's retained budget stays unchanged.
    /// No data is acquired merely to apply this setting.
    pub fn set_decoded_cache_budget(&mut self, bytes_per_image: usize) -> Result<()> {
        for image in self.retained_images() {
            image
                .set_chunk_cache_byte_budget(bytes_per_image)
                .map_err(|error| KerykeionError::BackendFailure(error.to_string()))?;
        }
        self.decoded_cache_budget = Some(bytes_per_image);
        Ok(())
    }

    /// Return aggregate `(hits, misses, resident_entries)` for retained LEB caches.
    ///
    /// Counts are diagnostic, not numerical state, byte usage or proof of
    /// coverage. No acquisition occurs; unopened/closed owners report zeroes.
    /// A native statistics-read error contributes zeroes for that image.
    /// Shared image handles contribute the same underlying cache's counters.
    pub fn decoded_cache_stats(&self) -> (u64, u64, usize) {
        self.retained_images()
            .iter()
            .fold((0, 0, 0), |(h, m, n), image| {
                let (ih, im, count) = image.chunk_cache_stats().unwrap_or_default();
                (h.saturating_add(ih), m.saturating_add(im), n + count)
            })
    }

    /// Release retained decoded coefficients and advise release of mapped pages
    /// and Linux file cache on the actual bound descriptors (never reopen paths).
    /// Best effort, not an immediate RSS/cgroup guarantee. No global directory walk.
    /// In-flight evaluations remain valid. Later requests refault/decompress as needed.
    /// Immutable directory metadata remains until the last image owner drops;
    /// see [`Self::retained_chunk_index_bytes`]. Cache effects are visible to
    /// all holders of those shared images. This does not close the backend,
    /// acquire an unopened dataset, or evict unrelated JPL/remote-client data.
    pub fn release_data_cache(&self) {
        for image in self.retained_images() {
            image.cool();
        }
    }

    /// Borrow the preserved display label, without discovery or filesystem I/O.
    ///
    /// Explicit paths use lossy display text; grouped selections can name a
    /// directory and native discovery has a descriptive label, not a file path.
    /// The label survives close and is not evidence of an actually serving file,
    /// source, coverage or verified byte identity.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Return whether this owner admits data-serving operations.
    ///
    /// `false` between close and successful reopen; `true` does not prove data
    /// has been acquired or a particular request can succeed. Lazy discovery
    /// remains unopened until needed. Static metadata/pure helpers do not depend
    /// on this flag. This accessor performs no I/O.
    pub fn is_serving(&self) -> bool {
        self.lifecycle.is_serving()
    }

    /// Clear transient observer/sidereal state, retaining provider resources.
    ///
    /// Clears both raw overrides and retires the prepared session if it has
    /// transient settings. An already neutral session stays bound, matching
    /// the SDK Runtime. Subsequent calls use their own observer/mode
    /// configuration. Selected mode, admission policy, cache budget, images,
    /// local SPK registry and remote client/configuration remain owned. The
    /// reset reads no file and the adapter stores no calculation results.
    ///
    /// This is not [`Self::close`] or [`Self::reopen`]: a closed owner stays
    /// closed, and a missing dataset is not repaired. Per-call contexts already
    /// isolate request observer state; the retained configuration is re-pinned.
    ///
    /// # Errors
    ///
    /// The lifecycle capability check is propagated if it rejects a mode. All
    /// four admitted modes (`leb`, `auto`, `skyfield`, `horizons`) pass that
    /// check; there is no I/O, coverage validation or fallible data acquisition.
    pub fn reset_session(&mut self) -> Result<()> {
        self.clear_sid_mode();
        self.use_request_topo();
        if let Some(runtime) = &self.runtime {
            runtime.reset_session();
        }
        // The SDK resets only transient state. Keep its admitted dispatch and
        // the existing position session when no frame or angle state changed.
        if let Some(prepared) = self
            .leb_context
            .get_mut()
            .unwrap_or_else(|error| error.into_inner())
        {
            prepared.context.reset_session();
            prepared.sessions = Default::default();
            if prepared
                .raw_positions
                .as_ref()
                .is_some_and(|positions| positions.needs_reset)
            {
                prepared.raw_positions = None;
            }
        }
        self.lifecycle.reset_session()
    }

    /// Close this owner's serving resources while preserving its selection.
    ///
    /// Drops explicit image/SPK/client handles and prepared/diagnostic contexts,
    /// asks a retained Runtime to close, and clears raw observer/sidereal
    /// overrides. Mode, source selection, network policy, requested label,
    /// admission/storage policy and decoded-cache budget survive. Data-serving
    /// operations refuse until [`Self::reopen`]; metadata/pure helpers remain
    /// separate from this lifecycle gate.
    ///
    /// Idempotent and performs no new data acquisition. Shared native image or
    /// context handles held elsewhere are not revoked: memory is freed only
    /// when their last owner releases it. This is not a guarantee of immediate
    /// RSS reduction, a process-wide reset, or cancellation of in-flight work.
    pub fn close(&mut self) {
        self.clear_sid_mode();
        self.use_request_topo();
        self.image = None;
        self.native_jpl_context = None;
        self.horizons_context = None;
        self.retire_main_image();
        if let Some(runtime) = &self.runtime {
            runtime.close();
        }
        self.additional_images.clear();
        *self
            .runtime_context
            .get_mut()
            .unwrap_or_else(|error| error.into_inner()) = None;
        self.invalidate_leb_context();
        self.lifecycle.close();
    }

    /// Restore serving from the preserved source selection after close.
    ///
    /// Explicit selections replay their preserved paths/settings through the
    /// original validation/storage policy. Filesystem contents can have changed:
    /// compatible admission does not require the old bytes, whereas strict
    /// manifests still require their configured identities. Relative paths are
    /// resolved again at reopen, not made absolute at construction.
    ///
    /// Native Runtime owners retain captured configuration and defer acquisition
    /// to the next data operation; current environment values are not recaptured.
    /// Mode, directory settings and decoded-cache budget are preserved. An owner
    /// already admitting operations is unchanged. See [`Self::with_leb_file`]
    /// for a data-dependent lifecycle example.
    ///
    /// # Errors
    ///
    /// Explicit selections retain constructor categories: `IoError` for reads,
    /// `InvalidConfiguration` for invalid setup/manifest entries, `BackendFailure`
    /// for decode/digest/cache failures, and `UnsupportedCapability` for an
    /// unserved setup mode. A failed explicit rebind leaves this owner closed;
    /// no different engine is tried. Native acquisition errors remain deferred
    /// to the later data operation, so successful reopen does not prove coverage.
    pub fn reopen(&mut self) -> Result<()> {
        if self.is_serving() {
            return Ok(());
        }
        if matches!(
            self.lifecycle.source(),
            LebSourceSelection::NativeRuntime { .. }
        ) {
            self.lifecycle.reopen_runtime();
            return Ok(());
        }
        let requested = self.lifecycle.requested_mode();
        let mut fresh = Self::from_selection(
            self.lifecycle.source().clone(),
            self.validation.clone(),
            self.storage,
        )?;
        fresh.iers = self.iers.clone();
        if fresh.lifecycle.requested_mode() != requested {
            fresh.lifecycle = LebLifecycle::bound(
                requested,
                fresh.lifecycle.source().clone(),
                fresh.label.clone(),
            );
        }
        fresh
            .lifecycle
            .set_auto_local_directory(self.lifecycle.auto_local_directory().map(PathBuf::from));
        if let Some(bytes_per_image) = self.decoded_cache_budget {
            fresh.set_decoded_cache_budget(bytes_per_image)?;
        }
        if let Some(runtime) = &self.runtime {
            if fresh.image.is_some() {
                // Runtime::close drops attached images and the active tier.
                // Bind the readmitted files to the SDK's post-close settings
                // before the new Runtime can perform any discovery.
                let context = fresh.context_with_bound_leb(runtime.context())?;
                fresh.runtime = Some(std::sync::Arc::new(
                    libephemeris_core::config::Runtime::from_context(context.clone()),
                ));
                *fresh
                    .runtime_context
                    .get_mut()
                    .unwrap_or_else(|error| error.into_inner()) = Some(context);
            } else {
                fresh.runtime = Some(std::sync::Arc::clone(runtime));
            }
            fresh.lifecycle = self.lifecycle.clone();
            fresh.lifecycle.reopen_runtime();
        } else if fresh.iers.is_some() {
            // Fail before replacing the closed owner if any time input changed.
            fresh.base_context()?;
        }
        *self = fresh;
        Ok(())
    }

    /// Acquire one native resource/configuration snapshot for a data operation.
    ///
    /// Runtime owners acquire the SDK's selected images and providers lazily.
    /// An unchanged LEB owner reuses that successful preparation; other provider
    /// modes retain native acquisition on each call. Explicit owners clone their
    /// admitted handles. Request-specific site/frame settings are applied later.
    ///
    /// # Errors
    ///
    /// Closed owners refuse before acquisition. Native discovery and explicit
    /// image/registry failures propagate without substituting a provider.
    fn base_context(&self) -> Result<EphemerisContext> {
        self.base_context_observed()
            .map_err(ContextAdmissionError::into_domain)
    }

    fn base_context_observed(
        &self,
    ) -> std::result::Result<EphemerisContext, ContextAdmissionError> {
        self.with_leb_preparation(|prepared| Ok(prepared.context.clone()))
    }

    /// Project an admitted context or build a session under the same lock that
    /// serializes shared path changes. The caller gets an owned value and runs
    /// the SDK calculation after releasing the lock.
    fn with_leb_preparation<T>(
        &self,
        project: impl FnOnce(&mut LebPreparation) -> std::result::Result<T, ContextAdmissionError>,
    ) -> std::result::Result<T, ContextAdmissionError> {
        // A runtime warning can synchronously reenter this backend through
        // the host logger. Keep the queue alive until the adapter has also
        // released its preparation lock, including on early error returns.
        if self.runtime.is_some() {
            return libephemeris_core::config::with_deferred_warnings(|| {
                self.prepare_and_project(project)
            });
        }
        self.prepare_and_project(project)
    }

    /// Serialize snapshot publication and projection with shared path edits.
    ///
    /// # Errors
    /// Propagates admission and projection errors without retrying either step.
    fn prepare_and_project<T>(
        &self,
        project: impl FnOnce(&mut LebPreparation) -> std::result::Result<T, ContextAdmissionError>,
    ) -> std::result::Result<T, ContextAdmissionError> {
        if let Some(runtime) = &self.runtime {
            self.lifecycle.require_bound("native Session")?;
            // Serialize acquisition with the shared path setter, so an older
            // in-flight acquisition cannot republish a snapshot after that edit.
            // Release this guard before any astronomical operation or callback.
            let mut prepared = self
                .leb_context
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let retained_leb = self.lifecycle.requested_mode() == LebCalculationMode::Leb;
            if retained_leb && let Some(snapshot) = prepared.as_mut() {
                return project(snapshot);
            }
            let session = runtime.shared_session().map_err(|error| match error {
                error @ (libephemeris_core::errors::Error::LebFileNotFound { .. }
                | libephemeris_core::errors::Error::LebCorrupt { .. }
                | libephemeris_core::errors::Error::LebUnknownFormat { .. }
                | libephemeris_core::errors::Error::LebUnsupportedVersion { .. }
                | libephemeris_core::errors::Error::LebUnsupportedCompression { .. }) => {
                    ContextAdmissionError::LebDataUnavailable(error.to_string())
                }
                error => ContextAdmissionError::Calculation(native_configuration_error(error)),
            })?;
            if let Some(bytes_per_image) = self.decoded_cache_budget {
                for image in session.context().leb_files() {
                    image
                        .set_chunk_cache_byte_budget(bytes_per_image)
                        .map_err(native_configuration_error)?;
                }
            }
            // The SDK resolves Auto on each request. An unchanged snapshot means
            // that nothing derived from it changed either.
            let retained_auto = self.lifecycle.requested_mode() == LebCalculationMode::Auto;
            if retained_auto
                && let Some(snapshot) = prepared.as_mut()
                && snapshot
                    .runtime_snapshot
                    .as_ref()
                    .is_some_and(|copied| std::sync::Arc::ptr_eq(copied, &session))
            {
                return project(snapshot);
            }
            let context = session.context().clone();
            *self
                .runtime_context
                .lock()
                .unwrap_or_else(|error| error.into_inner()) = Some(context.clone());
            let mut snapshot = LebPreparation::new(context);
            snapshot.runtime_snapshot = retained_auto.then_some(session);
            return if retained_leb || retained_auto {
                project(prepared.insert(snapshot))
            } else {
                project(&mut snapshot)
            };
        }
        if self.lifecycle.requested_mode() == LebCalculationMode::Skyfield {
            self.lifecycle.require_bound("native JPL context")?;
            let context = self
                .native_jpl_context
                .clone()
                .ok_or_else(|| self.lifecycle.closed_serving_error("native JPL context"))?;
            return project(&mut LebPreparation::new(context));
        }
        // Pin both settings explicitly, as the source does at startup and
        // after reset. The producer's unconfigured default is Auto, not LEB.
        self.lifecycle.require_leb("sealed context")?;
        self.lifecycle.require_bound("sealed context")?;
        if self.image.is_none() {
            return Err(self.lifecycle.closed_serving_error("sealed context").into());
        }
        // Explicit-image Core owners need the same immutable preparation as
        // Runtime owners. Request-specific observer and sidereal settings are
        // applied afterwards; the existing lifecycle edits retire this snapshot.
        let mut prepared = self
            .leb_context
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let retained_leb = self.lifecycle.requested_mode() == LebCalculationMode::Leb;
        if retained_leb && let Some(snapshot) = prepared.as_mut() {
            return project(snapshot);
        }
        let ctx = EphemerisContext::new()
            .with_mode(context_mode_for(self.lifecycle.requested_mode()))
            .with_network_policy(Some(self.lifecycle.network_policy()));
        let ctx = self.context_with_bound_leb(ctx)?;
        let mut snapshot = LebPreparation::new(ctx);
        if retained_leb {
            project(prepared.insert(snapshot))
        } else {
            project(&mut snapshot)
        }
    }

    /// Apply the admitted images and any explicit time tables in provider order.
    ///
    /// # Errors
    ///
    /// Returns an error if the requested offline IERS data fails admission.
    fn context_with_bound_leb(&self, mut ctx: EphemerisContext) -> Result<EphemerisContext> {
        for (_, image, _) in self.bound_images() {
            ctx.attach_leb_file(image.clone());
        }
        if let Some(binding) = &self.iers {
            binding.attach(&mut ctx)?;
        }
        Ok(if let Some(tier) = self.cumulative_tier {
            ctx.with_tier(tier)
        } else {
            let stem = self.label.rsplit(['/', '\\']).next().unwrap_or(&self.label);
            match libephemeris_core::leb::file_tier(stem) {
                Some(libephemeris_core::leb::LebTier::Base) => ctx.with_tier(Tier::Base),
                Some(libephemeris_core::leb::LebTier::Medium) => ctx.with_tier(Tier::Medium),
                Some(libephemeris_core::leb::LebTier::Extended) => ctx.with_tier(Tier::Extended),
                _ => ctx,
            }
        })
    }

    /// Configuration for native time/model frames without body acquisition.
    ///
    /// Explicit Horizons uses its existing owned configuration snapshot only
    /// after the lifecycle guard. These SDK entries consume clocks and analytic
    /// frame models, not the remote client or ephemeris vectors. Raw site and
    /// sidereal overrides do not participate. Other modes retain exactly the
    /// existing bound-context admission. No generic capability is opened.
    ///
    /// # Errors
    ///
    /// Closed, missing or poisoned remote owners fail before model evaluation;
    /// other modes preserve their existing data/configuration refusals.
    fn time_angle_context(&self) -> Result<EphemerisContext> {
        if let Some(context) = self.configured_runtime_context()? {
            return Ok(context);
        }
        if self.lifecycle.requested_mode() == LebCalculationMode::Horizons {
            self.lifecycle
                .require_bound("Horizons time/angle context")?;
            self.horizons_context_snapshot()
        } else {
            self.base_context()
        }
    }

    /// Observer triple for a topocentric request, or `None` for
    /// Earth-centre requests.
    pub(crate) fn topo_observer(
        request_observer: Option<(f64, f64, f64)>,
    ) -> Result<Option<Observer>> {
        request_observer
            .map(|(lon, lat, alt)| {
                Observer::new(lon, lat, alt).map_err(|e| {
                    KerykeionError::InvalidCoordinates(format!(
                        "libephemeris backend: invalid observer: {e:?}"
                    ))
                })
            })
            .transpose()
    }

    /// Sidereal mode code plus `USER` epoch pair for a sidereal request.
    pub(crate) fn sidereal_selection(
        zodiac: ZodiacType,
        sidereal: Option<SiderealMode>,
        t0: Option<f64>,
        ayan_t0: Option<f64>,
    ) -> Result<Option<(i32, f64, f64)>> {
        match zodiac {
            ZodiacType::Tropical => Ok(None),
            ZodiacType::Sidereal => {
                let mode = sidereal.unwrap_or(SiderealMode::FaganBradley);
                let code = map_sidereal_mode(mode);
                if code == SIDM_USER {
                    match (t0, ayan_t0) {
                        (Some(t0), Some(ayan_t0)) => Ok(Some((code, t0, ayan_t0))),
                        _ => Err(KerykeionError::InvalidConfiguration(
                            "libephemeris backend: sidereal_mode='USER' requires custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0".to_owned(),
                        )),
                    }
                } else {
                    Ok(Some((code, 0.0, 0.0)))
                }
            }
        }
    }

    /// Context for one computation: bound image plus the request's
    /// sidereal selection, overridden by an owner-local raw setter when set.
    /// The global site is attached for native TOP reads; tropical/geocentric
    /// flags still retain their coordinates. Nonfinite stored heights are
    /// unbound, so they never contaminate a geocentric read or become a guessed
    /// finite site. Native observer/data errors propagate.
    ///
    /// # Errors
    ///
    /// Same lifecycle/configuration refusals as [`Self::base_context`], including
    /// closed and unavailable owners. The selected operation retains its own
    /// provider capability checks.
    pub(crate) fn context_for(
        &self,
        sidereal: Option<(i32, f64, f64)>,
    ) -> Result<EphemerisContext> {
        let context = self
            .with_leb_preparation(|prepared| Ok(prepared.non_planetary_context(self)))
            .map_err(ContextAdmissionError::into_domain)?;
        self.configure_context(context, sidereal)
    }

    /// Keep stored-vector operations on their original offline provider.
    ///
    /// SDK Auto requires a main SPK for planetocentric and topocentric star
    /// places even inside Base coverage. Select the LEB route before dispatch,
    /// without retrying failures or modifying the owner's provider or images.
    fn non_planetary_context(&self, context: EphemerisContext) -> EphemerisContext {
        if self.lifecycle.planetary_fallback_only && context.mode() == ProviderMode::Auto {
            context.with_mode(ProviderMode::SealedLeb)
        } else {
            context
        }
    }

    /// Capture raw UT/TT configuration from the selected native owner.
    ///
    /// Runtime snapshots retain native path/provider resolution. Explicit Auto
    /// images retain their captured local root without acquiring a client;
    /// explicit Horizons retains its existing client. Raw observer/sidereal
    /// overrides apply once after acquisition.
    ///
    /// # Errors
    ///
    /// Closed, unavailable or poisoned owners and native acquisition failures
    /// propagate before calculation, without another engine or retry layer.
    pub(crate) fn raw_position_context(&self) -> Result<EphemerisContext> {
        self.raw_position_context_observed()
            .map_err(ContextAdmissionError::into_domain)
    }

    fn raw_position_context_observed(
        &self,
    ) -> std::result::Result<EphemerisContext, ContextAdmissionError> {
        if self.runtime.is_some() {
            return Ok(self.configure_context(self.base_context_observed()?, None)?);
        }
        if self.lifecycle.requested_mode() == LebCalculationMode::Horizons {
            self.lifecycle.require_bound("Horizons raw position")?;
            Ok(self.configure_context(self.horizons_context_snapshot()?, None)?)
        } else {
            let context = self.context_for(None)?;
            if self.lifecycle.requested_mode() == LebCalculationMode::Auto {
                Ok(context
                    .with_jpl_data_dir(self.lifecycle.auto_local_directory().map(PathBuf::from)))
            } else {
                Ok(context)
            }
        }
    }

    /// Apply the same retained raw site/mode to one admitted request context.
    /// Sites retain native units and validation; mode/TT epoch/offset selection
    /// follows the existing setter. This adds no provider or capability route.
    fn configure_context(
        &self,
        mut ctx: EphemerisContext,
        sidereal: Option<(i32, f64, f64)>,
    ) -> Result<EphemerisContext> {
        if let Some(site) = self.raw_topo.flatten()
            && site.2.is_finite()
            && let Some(observer) = Self::topo_observer(Some(site))?
        {
            ctx.set_observer(observer);
        }
        if let Some((code, t0, ayan_t0)) = self.raw_sidereal.or(sidereal) {
            let _ = ctx.set_sidereal_mode(code, t0, ayan_t0);
        }
        Ok(ctx)
    }

    /// Whether a resolved pctr sidereal route is served through the
    /// sealed ayanamsha feed.
    ///
    /// Base-correction offsets and fixed-epoch frame offsets both
    /// subtract the sealed feed: the release `calc_pctr` entry carries
    /// no fixed-epoch rotation branch (unlike `calc`/`calc_ut`, whose
    /// fixed-epoch interception the sealed fixed-epoch serving mirrors),
    /// so fixed-epoch planetocentric output is the feed-offset
    /// subtraction, never a rotation. SIDBIT projections stay
    /// contract-unsupported: the neutral contract carries no projection
    /// bits.
    #[cfg(test)]
    fn is_served_pctr_sidereal_route(route: Option<SiderealRoute>) -> bool {
        matches!(
            route,
            Some(SiderealRoute::BaseCorrection) | Some(SiderealRoute::FixedEpoch)
        )
    }

    /// Calculate tropical Sunshine houses with an explicit zero solar declination.
    ///
    /// Use this bounded geometry input when the caller has already selected
    /// zero declination after its source-defined solar-argument failure. UT
    /// days and north/east geographic degrees feed the current owned context's
    /// native frame and Delta-T; only I/i systems are admitted. The public
    /// native house provider receives zero degrees instead of a solar lookup.
    /// Return all twelve native cusp degrees and the first eight
    /// native angle degrees. No rates, positions, clock or angles are fitted.
    /// Nonfinite/range/polar/context/data failures propagate; no image, mode,
    /// sidereal, perspective or backend switch is performed.
    pub fn tropical_houses_zero_solar_declination(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
        system: char,
    ) -> Result<(Vec<f64>, [f64; 8])> {
        if !matches!(system, 'I' | 'i') {
            return Err(KerykeionError::InvalidConfiguration(
                "zero-declination houses require Sunshine I/i".into(),
            ));
        }
        let ctx = self.context_for(None)?;
        let session = libephemeris_core::native::Session::from_context(ctx.clone());
        let frame_at = |day| Self::frame_at(&ctx, day);
        let sun_declination_at = |_day: f64, _flags: i32| Ok(0.0);
        let deltat_days_at = |day| session.deltat(day);
        let providers = libephemeris_core::houses::HousesJdProviders {
            frame_at: &frame_at,
            sun_declination_at: &sun_declination_at,
            deltat_days_at: &deltat_days_at,
        };
        let (cusps, angles) = libephemeris_core::houses::houses_jd_via(
            julian_day, latitude, longitude, system, 0, &providers,
        )
        .map_err(|error| map_leb_error("zero-declination Sunshine houses", julian_day, error))?;
        Ok((cusps, std::array::from_fn(|index| angles[index])))
    }

    /// House frame in degrees at UT, delegated to the configured engine session.
    pub(crate) fn frame_at(
        ctx: &EphemerisContext,
        julian_day: f64,
    ) -> std::result::Result<(f64, f64), LebError> {
        libephemeris_core::native::Session::from_context(ctx.clone()).frame_at(julian_day)
    }
}

impl LibEphemerisBackend {
    /// Admit only the native house service's configured model context.
    ///
    /// Horizons snapshots its owned configuration, then applies the existing
    /// raw site/mode and typed sidereal policy. The public Session owns all
    /// house frames, degree/day stencils and consumed solar/anchor errors;
    /// this adds no position substitution or remote acquisition. Other modes
    /// retain their existing context admission. Closed, occupied or poisoned
    /// remote owners fail through the same snapshot errors without waiting,
    /// constructing a second client or admitting unrelated services.
    fn house_context(&self, sidereal: Option<(i32, f64, f64)>) -> Result<EphemerisContext> {
        if self.lifecycle.requested_mode() == LebCalculationMode::Horizons {
            self.lifecycle.require_bound("Horizons houses")?;
            self.configure_context(self.horizons_context_snapshot()?, sidereal)
        } else {
            self.context_for(sidereal)
        }
    }

    fn configure_house_observer(
        &self,
        context: &mut EphemerisContext,
        system: char,
        flags: i32,
        request: Option<(f64, f64, f64)>,
    ) -> std::result::Result<(), HouseError> {
        // Only solar-input systems consume the separate topocentric observer.
        if flags & FLG_TOPOCTR != 0
            && matches!(system.to_ascii_uppercase(), 'I' | 'W')
            && let Some((lon, lat, alt)) = self.effective_topo(request)
        {
            context.set_observer(Observer::new(lon, lat, alt)?);
        }
        Ok(())
    }

    /// Delegate house geometry/speeds; keep only the application's error mapping.
    pub(crate) fn houses_ex2(
        &self,
        ctx: &EphemerisContext,
        request: RawHouseGeometry,
    ) -> std::result::Result<HouseSpeedRing, HouseError> {
        let RawHouseGeometry {
            julian_day,
            latitude,
            longitude,
            letter,
            flags,
            topo_observer,
            rates,
        } = request;
        let mut ctx = ctx.clone();
        self.configure_house_observer(&mut ctx, letter, flags, topo_observer)?;
        // The fixed-layout sealed house API has no live anchor provider. Use
        // the SDK's public house operation for catalog anchors and the Valens
        // lunar anchor, as the raw facade does. This preserves the SDK's
        // rate samples on the same context without a local correction.
        if flags & FLG_SIDEREAL != 0 && ctx.mode() == ProviderMode::SealedLeb {
            use libephemeris_core::constants::SIDM_GALALIGN_MARDYKS;
            let mode = strip_to_base_mode(ctx.sidereal_mode());
            if DYNAMIC_AYANAMSHA_MODES.contains(&mode) && mode != SIDM_GALALIGN_MARDYKS {
                return libephemeris_core::native::Session::from_context(ctx)
                    .public_houses_ex2(julian_day, latitude, longitude, letter, flags)
                    .map_err(|error| HouseError::from_native(error, "houses", julian_day));
            }
        }
        let positions_suffice = rates == HouseRates::Unread
            && !libephemeris_core::trace::records_operations()
            && neighbours_cannot_refuse(&ctx, julian_day, latitude, letter, flags);
        let session = ctx
            .primary_session_builder()
            .build()
            .map_err(|error| HouseError::from_primary(error, "houses", julian_day))?;
        // A refused position is evaluated again below for its complete error.
        if positions_suffice
            && let Ok((sectors, angles)) = libephemeris_core::native::Session::from_context(ctx)
                .public_houses_ex(julian_day, latitude, longitude, letter, flags)
        {
            return Ok((sectors, angles, Vec::new(), [f64::NAN; 8]));
        }
        let result = if letter.eq_ignore_ascii_case(&'G') {
            session
                .houses_gauquelin(julian_day, flags, latitude, longitude)
                .map(|h| {
                    (
                        h.sectors.to_vec(),
                        h.angles,
                        h.sector_speeds.to_vec(),
                        h.angle_speeds,
                    )
                })
        } else {
            session
                .houses_ex2(julian_day, flags, latitude, longitude, letter as u8)
                .map(|h| {
                    (
                        h.cusps.to_vec(),
                        h.angles,
                        h.cusp_speeds.to_vec(),
                        h.angle_speeds,
                    )
                })
        };
        result.map_err(|error| HouseError::from_primary(error, "houses", julian_day))
    }
}

/// Whether the caller of a raw house read consumes its daily rates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HouseRates {
    /// The complete ring with rates.
    Read,
    /// Only positions are read. The rates may be absent (no cusp speeds and
    /// NaN angle speeds) where their samples could not have failed.
    Unread,
}

/// Whether the rate samples of a tropical Gauquelin ring, 21 seconds around the
/// request, are certain to succeed whenever the request itself does.
///
/// The ring is undefined only inside the polar circle, and the model obliquity
/// stays between 22.9 and 24 degrees over these epochs, far from the 30 needed
/// at latitude 60. A user clock or observed rows could leave that interval or
/// be acquired per sample, and sidereal anchors read data: they keep the rates.
fn neighbours_cannot_refuse(
    ctx: &EphemerisContext,
    julian_day: f64,
    latitude: f64,
    letter: char,
    flags: i32,
) -> bool {
    letter == 'G'
        && flags & FLG_SIDEREAL == 0
        && ctx.user_delta_t_days().is_none()
        && !ctx.effective_iers_delta_t()
        && (1_000_000.0..=4_000_000.0).contains(&julian_day)
        && latitude.abs() <= 60.0
}

/// Native house geometry with the selected site and optional installed observer.
pub(crate) struct RawHouseGeometry {
    pub(crate) julian_day: f64,
    pub(crate) latitude: f64,
    pub(crate) longitude: f64,
    pub(crate) letter: char,
    pub(crate) flags: i32,
    pub(crate) topo_observer: Option<(f64, f64, f64)>,
    pub(crate) rates: HouseRates,
}

/// House/sector positions and daily rates from one native house evaluation.
///
/// Tuple order is `(cusps_or_sectors, ascmc_angles, cusp_or_sector_speeds,
/// ascmc_speeds)`. The vectors contain twelve house cusps for ordinary systems,
/// or 36 sectors for Gauquelin; no unused leading cusp slot is inserted. Each
/// speed corresponds to the same index in its position collection. The eight
/// ASCMC slots follow the native [`libephemeris_core::houses`] angle order.
///
/// Cusp/sector longitudes use the requested tropical/sidereal ecliptic frame.
/// ASCMC angles retain their native per-slot conventions; in particular, ARMC
/// uses an equatorial convention, not an ecliptic longitude. Angles are degrees
/// and rates are degrees per day, evaluated at a UT Julian day for the requested
/// geographic site. This tuple has no absence/error sentinel: failures travel separately through
/// the service result. It is an output layout, not a precision guarantee.
pub type HouseSpeedRing = (Vec<f64>, [f64; 8], Vec<f64>, [f64; 8]);

/// Failure of a classified house read. Only a native polar-circle failure
/// admits a retry; an ordinary configuration or data error must propagate.
#[derive(Debug)]
pub enum HouseError {
    /// The requested system is undefined at this latitude. Native metadata
    /// travels unchanged into the successful public fallback record.
    PolarCircle {
        /// Native absolute polar threshold, in geographic degrees.
        threshold: f64,
        /// Native obliquity used for that threshold, in degrees.
        obliquity: f64,
    },
    /// Any other mapped failure.
    Other(KerykeionError),
}

impl HouseError {
    /// Preserve measured polar metadata while retaining each caller's ordinary
    /// native-error context and UT day in every other mapped failure.
    fn from_native(error: LebError, operation: &str, julian_day: f64) -> Self {
        match error {
            LebError::PolarCircle {
                threshold,
                obliquity,
                ..
            } => Self::PolarCircle {
                threshold,
                obliquity,
            },
            other => Self::Other(map_leb_error(operation, julian_day, other)),
        }
    }

    /// Preserve the structured polar cause carried by the primary operation.
    fn from_primary(error: libephemeris_core::api::Error, operation: &str, day: f64) -> Self {
        match mapping::native_cause(&error) {
            Some(LebError::PolarCircle {
                threshold,
                obliquity,
                ..
            }) => Self::PolarCircle {
                threshold: *threshold,
                obliquity: *obliquity,
            },
            _ => Self::Other(map_leb_error(operation, day, error)),
        }
    }

    /// Project to the raw house API's error after any polar decision is complete.
    pub fn into_inner(self) -> KerykeionError {
        match self {
            HouseError::PolarCircle { .. } => KerykeionError::BackendFailure(
                "libephemeris backend: polar-circle failure on the fallback system".to_owned(),
            ),
            HouseError::Other(error) => error,
        }
    }
}

impl From<KerykeionError> for HouseError {
    /// Preserve a non-polar failure without triggering a house-system retry.
    fn from(error: KerykeionError) -> Self {
        Self::Other(error)
    }
}

impl From<LebError> for HouseError {
    /// Engine failure inside the houses providers: the polar-circle arm
    /// stays distinct for the error-driven fallback, everything else
    /// maps through the neutral taxonomy without a Julian Day context.
    fn from(error: LebError) -> Self {
        Self::from_native(error, "houses provider", f64::NAN)
    }
}

/// Read `HOME` once for native user configuration and explicit-path resolution.
///
/// Missing or non-Unicode text yields relative `.`. This neither expands `~`
/// nor snapshots/canonicalizes the current directory, and performs no data I/O.
/// No `dirs` dependency is required.
fn dirs_home() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_polar_metadata_and_raw_failure_mapping_survive_transport() {
        let threshold: f64 = 65.0;
        let obliquity: f64 = 23.4;
        let error = HouseError::from(LebError::PolarCircle {
            latitude: 80.0,
            threshold,
            obliquity,
            house_system: 'P',
        });
        let HouseError::PolarCircle {
            threshold: actual_threshold,
            obliquity: actual_obliquity,
        } = error
        else {
            panic!("native polar failure lost its typed metadata");
        };
        assert!(
            actual_threshold.to_bits() == threshold.to_bits()
                && actual_obliquity.to_bits() == obliquity.to_bits(),
            "native polar metadata changed in transport"
        );
        assert!(matches!(
            error.into_inner(),
            KerykeionError::BackendFailure(message)
                if message == "libephemeris backend: polar-circle failure on the fallback system"
        ));
    }

    /// The chart reads the requested frame while standalone offsets keep the plain anchor.
    #[test]
    fn chart_ayanamsa_uses_the_subject_frame_for_stellar_anchors() {
        use crate::backend::SiderealService;

        let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
        let mode = SiderealModeWithParams {
            mode: SiderealMode::TrueCitra,
            custom_t0: None,
            custom_ayan_t0: None,
        };
        let day = 2_451_545.0;
        let context = backend
            .ayanamsa_context(Some((map_sidereal_mode(mode.mode), 0.0, 0.0)))
            .unwrap();
        let session = libephemeris_core::native::Session::from_context(context);
        let read = |flags| {
            session
                .public_ayanamsha(day, flags, true, true)
                .unwrap()
                .value
        };
        let plain = read(0);
        let chart = read(FLG_SWIEPH | FLG_SPEED | FLG_SIDEREAL | FLG_TRUEPOS);
        assert_ne!(plain.to_bits(), chart.to_bits());
        for (perspective, expected) in [
            (Perspective::TrueGeocentric, chart),
            (Perspective::ApparentGeocentric, plain),
        ] {
            let value = backend.ayanamsa_in_frame(day, mode, perspective).unwrap();
            assert_eq!(value.to_bits(), expected.to_bits());
        }
        assert_eq!(
            backend.ayanamsa(day, mode).unwrap().to_bits(),
            plain.to_bits()
        );
    }

    /// Check both positions and daily rates against the SDK's lunar anchor operation.
    #[test]
    fn valens_moon_uses_public_house_geometry_and_rates() {
        let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
        let mode = map_sidereal_mode(SiderealMode::ValensMoon);
        let context = backend.context_for(Some((mode, 0.0, 0.0))).unwrap();
        let session = libephemeris_core::native::Session::from_context(context.clone());
        for julian_day in [2_451_545.0, 2_460_000.5] {
            let request = RawHouseGeometry {
                julian_day,
                latitude: 51.48,
                longitude: 0.0,
                letter: 'P',
                flags: FLG_SIDEREAL,
                topo_observer: None,
                rates: HouseRates::Read,
            };
            let expected = session
                .public_houses_ex2(
                    julian_day,
                    request.latitude,
                    request.longitude,
                    request.letter,
                    request.flags,
                )
                .unwrap();
            assert_eq!(backend.houses_ex2(&context, request).unwrap(), expected);
        }
    }

    #[test]
    fn unread_gauquelin_rates_change_neither_positions_nor_refusals() {
        let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
        let context = EphemerisContext::new();
        type Words = Vec<u64>;
        let words = |values: &[f64]| -> Words { values.iter().map(|v| v.to_bits()).collect() };
        let read = |julian_day: f64, latitude: f64, longitude: f64, rates: HouseRates| {
            let geometry = RawHouseGeometry {
                julian_day,
                latitude,
                longitude,
                letter: 'G',
                flags: FLG_SWIEPH | FLG_SPEED,
                topo_observer: None,
                rates,
            };
            match backend.houses_ex2(&context, geometry) {
                Ok((sectors, angles, speeds, _)) => {
                    Ok((words(&sectors), words(&angles), speeds.len()))
                }
                Err(error) => Err(format!("{error:?}")),
            }
        };
        for day in [999_999.5_f64, 1_721_057.5, 2_451_545.25, 2_460_000.123, 5e6] {
            for latitude in [-60.0_f64, 0.0, 41.9, 60.1, 66.4, 70.0] {
                for longitude in [-180.0_f64, 12.5, 500.0, f64::NAN] {
                    let complete = read(day, latitude, longitude, HouseRates::Read);
                    let positions = read(day, latitude, longitude, HouseRates::Unread);
                    let served = (1e6..=4e6).contains(&day) && latitude.abs() <= 60.0;
                    assert_eq!(
                        complete.clone().map(|ring| (ring.0, ring.1)),
                        positions.clone().map(|ring| (ring.0, ring.1))
                    );
                    if let Ok((_, _, rates)) = positions {
                        assert_eq!(rates, if served { 0 } else { 36 });
                    }
                }
            }
        }
    }

    #[test]
    fn neutral_fixed_epoch_modes_resolve_to_the_served_route() {
        for mode in [
            SiderealMode::J2000,
            SiderealMode::J1900,
            SiderealMode::B1950,
            SiderealMode::GalalignMardyks,
        ] {
            let code = map_sidereal_mode(mode);
            let route = resolve_sidereal_route(FLG_SIDEREAL, strip_to_base_mode(code), 0);
            assert_eq!(route, Some(SiderealRoute::FixedEpoch), "mode {mode:?}");
        }
    }

    #[test]
    fn neutral_plain_modes_resolve_to_the_base_correction_route() {
        for mode in [
            SiderealMode::FaganBradley,
            SiderealMode::Lahiri,
            SiderealMode::Krishnamurti,
            SiderealMode::ValensMoon,
            SiderealMode::User,
        ] {
            let code = map_sidereal_mode(mode);
            let route = resolve_sidereal_route(FLG_SIDEREAL, strip_to_base_mode(code), 0);
            assert_eq!(route, Some(SiderealRoute::BaseCorrection), "mode {mode:?}");
        }
    }

    #[test]
    fn tropical_requests_carry_no_sidereal_route() {
        let base = strip_to_base_mode(map_sidereal_mode(SiderealMode::Lahiri));
        assert_eq!(resolve_sidereal_route(0, base, 0), None);
    }

    #[test]
    fn neutral_selections_never_resolve_to_a_sidbit_projection_route() {
        // The neutral contract carries no SIDBIT projection bits: every
        // sidereal selection the adapter can build (plain `SIDM_*` code
        // via `sidereal_selection`, installed with `set_sid_mode`)
        // resolves with `bits == 0`, so only the base-correction and
        // fixed-epoch routes are reachable. SIDBIT ecliptic/equatorial
        // projections stay explicitly unserved.
        assert_eq!(SiderealMode::ALL.len(), 48);
        for mode in SiderealMode::ALL {
            let code = map_sidereal_mode(mode);
            let base = strip_to_base_mode(code);
            let route = resolve_sidereal_route(FLG_SIDEREAL, base, 0);
            assert!(
                matches!(
                    route,
                    Some(SiderealRoute::BaseCorrection) | Some(SiderealRoute::FixedEpoch)
                ),
                "mode {mode:?} resolves to {route:?} without projection bits"
            );
        }
    }

    #[test]
    fn sidbit_projection_routes_exist_but_stay_unserved() {
        // Producer-level evidence for the refusal: with projection bits
        // set, the same base mode resolves to the SIDBIT arms the
        // adapter's `apply_sidereal_correction` refuses as
        // `UnsupportedCapability` (no neutral carrier for the bits).
        use libephemeris_core::constants::{SIDBIT_ECL_T0, SIDBIT_SSY_PLANE};
        let base = strip_to_base_mode(map_sidereal_mode(SiderealMode::FaganBradley));
        assert_eq!(
            resolve_sidereal_route(FLG_SIDEREAL, base, SIDBIT_ECL_T0),
            Some(SiderealRoute::SidbitEcliptic)
        );
        assert_eq!(
            resolve_sidereal_route(FLG_SIDEREAL, base, SIDBIT_SSY_PLANE),
            Some(SiderealRoute::SidbitEcliptic)
        );
        assert_eq!(
            resolve_sidereal_route(FLG_SIDEREAL | FLG_EQUATORIAL, base, SIDBIT_ECL_T0),
            Some(SiderealRoute::SidbitEquatorialT0)
        );
    }

    #[test]
    fn pctr_serves_offset_routes_and_refuses_projections() {
        // Adapter route gate, data-free: base-correction and fixed-epoch
        // sidereal planetocentric requests both run through the sealed
        // ayanamsha feed (the release `calc_pctr` entry subtracts the
        // feed value with no fixed-epoch rotation branch), while the
        // SIDBIT projection arms stay contract-unsupported.
        assert!(LibEphemerisBackend::is_served_pctr_sidereal_route(Some(
            SiderealRoute::BaseCorrection
        )));
        assert!(LibEphemerisBackend::is_served_pctr_sidereal_route(Some(
            SiderealRoute::FixedEpoch
        )));
        assert!(!LibEphemerisBackend::is_served_pctr_sidereal_route(Some(
            SiderealRoute::SidbitEcliptic
        )));
        assert!(!LibEphemerisBackend::is_served_pctr_sidereal_route(Some(
            SiderealRoute::SidbitEquatorialT0
        )));
    }

    #[test]
    fn recorded_modes_route_to_their_producer_legs() {
        // `leb` pins sealed LEB; `auto` routes through the producer's
        // accepted auto contract (Leb leg when bound — the serving stack
        // admits `Auto` contexts with bound images). Skyfield/horizons
        // name their producer legs but never reach a context:
        // `require_leb` refuses them first.
        assert_eq!(
            context_mode_for(LebCalculationMode::Leb),
            ProviderMode::SealedLeb
        );
        assert_eq!(
            context_mode_for(LebCalculationMode::Auto),
            ProviderMode::Auto
        );
        assert_eq!(
            context_mode_for(LebCalculationMode::Skyfield),
            ProviderMode::NativeJpl
        );
        assert_eq!(
            context_mode_for(LebCalculationMode::Horizons),
            ProviderMode::HorizonsRemote
        );
    }

    #[test]
    fn neutral_apogee_ids_map_to_their_leb_bodies() {
        // Per-body channel map: the neutral apogee/perigee ids
        // resolve to the pinned LEB bodies. Serving them is a separate
        // producer-side remainder (stored non-ICRS channels, LUN-02/LUN-03):
        // the sealed Pipeline-A binding refuses them as
        // `SealedChannelNotServed`, mapped below to `UnsupportedCapability`.
        use libephemeris_core::constants::{INTP_APOG, INTP_PERG, MEAN_APOG, OSCU_APOG};
        assert_eq!(map_body(12), Some(MEAN_APOG));
        assert_eq!(map_body(13), Some(OSCU_APOG));
        assert_eq!(map_body(21), Some(INTP_APOG));
        assert_eq!(map_body(22), Some(INTP_PERG));
        assert_eq!(map_body(23), None);
        assert_eq!(map_body(99), None);
    }

    #[test]
    fn neutral_body_ids_map_to_their_leb_bodies_exhaustively() {
        // Full per-body channel map: every neutral id the
        // factory can request resolves to its pinned LEB body, and every
        // id outside the admitted vocabulary refuses before any engine
        // call (the factory's explicit warn-and-skip arm). Whether the
        // bound image actually serves a mapped id is a runtime property
        // (unserved ids fail as `UnsupportedCapability`, never zeros).
        use libephemeris_core::constants as leb;
        for (neutral, expected) in [
            (0, leb::SUN),
            (1, leb::MOON),
            (2, leb::MERCURY),
            (3, leb::VENUS),
            (4, leb::MARS),
            (5, leb::JUPITER),
            (6, leb::SATURN),
            (7, leb::URANUS),
            (8, leb::NEPTUNE),
            (9, leb::PLUTO),
            (10, leb::MEAN_NODE),
            (11, leb::TRUE_NODE),
            (12, leb::MEAN_APOG),
            (13, leb::OSCU_APOG),
            (14, leb::EARTH),
            (15, leb::CHIRON),
            (16, leb::PHOLUS),
            (17, leb::CERES),
            (18, leb::PALLAS),
            (19, leb::JUNO),
            (20, leb::VESTA),
            (21, leb::INTP_APOG),
            (22, leb::INTP_PERG),
            (40, leb::CUPIDO),
            (41, leb::HADES),
            (42, leb::ZEUS),
            (43, leb::KRONOS),
            (44, leb::APOLLON),
            (45, leb::ADMETOS),
            (46, leb::VULKANUS),
            (47, leb::POSEIDON),
            (56, leb::WHITE_MOON),
        ] {
            assert_eq!(map_body(neutral), Some(expected), "neutral id {neutral}");
        }
        // Numbered asteroids: `10000 + MPC` with the producer offset.
        assert_eq!(map_body(10_000), Some(leb::AST_OFFSET));
        assert_eq!(map_body(10_001), Some(leb::AST_OFFSET + 1));
        assert_eq!(map_body(14_333), Some(leb::AST_OFFSET + 4333));
        // Outside the admitted vocabulary: refused before any engine call.
        for unknown in [-1, 23, 24, 30, 39, 48, 55, 57, 99, 9999] {
            assert_eq!(map_body(unknown), None, "neutral id {unknown}");
        }
    }

    #[test]
    fn perspective_routing_partition_is_closed_over_all_eleven_variants() {
        // Per-symbol perspective closure: the five served
        // perspectives carry their center/frame flag bits, and exactly
        // the six planetocentric perspectives take the routing-center
        // gate (served through `calc_pctr` once a center is provided,
        // refused as `UnsupportedCapability` without one),
        // never substituted with another center. An explicit
        // `planetocentric_center` refuses regardless of perspective
        // (instance-level arm, bind-gated).
        let served = [
            (Perspective::ApparentGeocentric, 0),
            (Perspective::TrueGeocentric, FLG_TRUEPOS),
            (Perspective::Heliocentric, FLG_HELCTR),
            (Perspective::Barycentric, FLG_BARYCTR),
            (Perspective::Topocentric, FLG_TOPOCTR),
        ];
        for (perspective, flags) in served {
            assert_eq!(
                LibEphemerisBackend::center_flags(perspective),
                flags,
                "perspective {}",
                perspective.as_str()
            );
            assert!(
                !LibEphemerisBackend::is_planetocentric_perspective(perspective),
                "perspective {} must be served",
                perspective.as_str()
            );
        }
        for perspective in [
            Perspective::Selenocentric,
            Perspective::Mercurycentric,
            Perspective::Venuscentric,
            Perspective::Marscentric,
            Perspective::Jupitercentric,
            Perspective::Saturncentric,
        ] {
            assert!(
                LibEphemerisBackend::is_planetocentric_perspective(perspective),
                "perspective {} must refuse as planetocentric",
                perspective.as_str()
            );
        }
    }

    #[test]
    fn lunar_planetocentric_legs_refuse_without_substitution() {
        // Geocentric-only closure: an explicit routing center or
        // a planetocentric perspective refuses lunar nodes/apsides as
        // `UnsupportedCapability` (the factory's warn-and-skip arm), never a
        // geocentric substitution; every other perspective passes through to
        // the heliocentric/barycentric arms. Data-free: no bound image.
        use crate::configuration::settings::BodyId;
        let center = Some(BodyId(0));
        for perspective in [
            Perspective::ApparentGeocentric,
            Perspective::TrueGeocentric,
            Perspective::Heliocentric,
            Perspective::Barycentric,
            Perspective::Topocentric,
        ] {
            let refused = LibEphemerisBackend::refuse_planetocentric_lunar(
                perspective,
                center,
                AstrologicalPoint::MeanNorthLunarNode,
                "position",
            );
            assert!(
                matches!(refused, Err(KerykeionError::UnsupportedCapability { .. })),
                "perspective {} with a center must refuse",
                perspective.as_str()
            );
            assert!(
                LibEphemerisBackend::refuse_planetocentric_lunar(
                    perspective,
                    None,
                    AstrologicalPoint::MeanLilith,
                    "position",
                )
                .is_ok(),
                "perspective {} without a center must pass through",
                perspective.as_str()
            );
        }
        for perspective in [
            Perspective::Selenocentric,
            Perspective::Mercurycentric,
            Perspective::Venuscentric,
            Perspective::Marscentric,
            Perspective::Jupitercentric,
            Perspective::Saturncentric,
        ] {
            for routing in [None, center] {
                let refused = LibEphemerisBackend::refuse_planetocentric_lunar(
                    perspective,
                    routing,
                    AstrologicalPoint::TrueLilith,
                    "equatorial",
                );
                assert!(
                    matches!(refused, Err(KerykeionError::UnsupportedCapability { .. })),
                    "perspective {} must refuse",
                    perspective.as_str()
                );
            }
        }
    }

    #[test]
    fn house_flag_routing_covers_all_eleven_perspectives() {
        // Topocentric house flags: rings
        // route `FLG_TOPOCTR` with the observer lat/lon, true-geocentric
        // rings `FLG_TRUEPOS`, and every other perspective — including the
        // six planetocentric ones, like the pinned source session, which
        // sets no calculation flag for them — reads the geocentric ring.
        // The sidereal bit follows the request zodiac independently.
        let topo = LibEphemerisBackend::house_flags(Perspective::Topocentric, false);
        assert_eq!(topo, FLG_SWIEPH | FLG_SPEED | FLG_TOPOCTR);
        let sidereal_topo = LibEphemerisBackend::house_flags(Perspective::Topocentric, true);
        assert_eq!(
            sidereal_topo,
            FLG_SWIEPH | FLG_SPEED | FLG_SIDEREAL | FLG_TOPOCTR
        );
        let true_geo = LibEphemerisBackend::house_flags(Perspective::TrueGeocentric, false);
        assert_eq!(true_geo, FLG_SWIEPH | FLG_SPEED | FLG_TRUEPOS);
        for perspective in [
            Perspective::ApparentGeocentric,
            Perspective::Heliocentric,
            Perspective::Barycentric,
            Perspective::Selenocentric,
            Perspective::Mercurycentric,
            Perspective::Venuscentric,
            Perspective::Marscentric,
            Perspective::Jupitercentric,
            Perspective::Saturncentric,
        ] {
            assert_eq!(
                LibEphemerisBackend::house_flags(perspective, false),
                FLG_SWIEPH | FLG_SPEED,
                "perspective {} must read the geocentric ring",
                perspective.as_str()
            );
            assert_eq!(
                LibEphemerisBackend::house_flags(perspective, true),
                FLG_SWIEPH | FLG_SPEED | FLG_SIDEREAL,
                "perspective {} must read the geocentric ring",
                perspective.as_str()
            );
        }
    }

    #[test]
    fn producer_house_geometry_ignores_the_topocentric_flag() {
        // Topo-house disposition evidence: over stub providers
        // (no data, no kernel reimplemented) the public producer cusp path
        // is exactly invariant under `FLG_TOPOCTR` — the flag selects no
        // observer-altitude correction in `houses_jd_via`/`houses_armc`,
        // which take no observer at all. The adapter therefore routes the
        // flag and observer (locked above) while documenting that only
        // the Sunshine Sun-declination fetch follows the observer.
        // The backend comparison suite checks cusp agreement.
        use libephemeris_core::errors::Result as LebResult;
        use libephemeris_core::houses::{
            HousesJdProviders, HousesSiderealProviders, houses_ex_via,
        };
        use libephemeris_core::sidereal::SiderealSelection;
        let frame_at = |_jd: f64| -> LebResult<(f64, f64)> { Ok((100.0, 23.44)) };
        let sun_declination_at = |_jd: f64, _eph: i32| -> LebResult<f64> { Ok(10.0) };
        let deltat_days_at = |_jd: f64| -> LebResult<f64> { Ok(0.0008) };
        let jd_providers = HousesJdProviders {
            frame_at: &frame_at,
            sun_declination_at: &sun_declination_at,
            deltat_days_at: &deltat_days_at,
        };
        let ayanamsha_ex_at = |_jd: f64, _masked: i32| -> LebResult<(i32, f64)> { Ok((0, 24.0)) };
        let mean_ut_plain_at = |_jd: f64| -> LebResult<f64> { Ok(24.0) };
        let nutation_at = |_jd: f64| -> LebResult<(f64, f64)> { Ok((0.0, 0.0)) };
        let sid_providers = HousesSiderealProviders {
            ayanamsha_ex_at: &ayanamsha_ex_at,
            mean_ut_plain_at: &mean_ut_plain_at,
            nutation_at: &nutation_at,
            user_t0_tt: 0.0,
            valens_epoch_tt: 0.0,
        };
        let base = FLG_SWIEPH | FLG_SPEED;
        let (cusps_geo, ascmc_geo) = houses_ex_via(
            2460000.5,
            41.9,
            12.5,
            'P',
            base,
            SiderealSelection::unset(),
            &jd_providers,
            &sid_providers,
        )
        .expect("stub Placidus ring");
        let (cusps_topo, ascmc_topo) = houses_ex_via(
            2460000.5,
            41.9,
            12.5,
            'P',
            base | FLG_TOPOCTR,
            SiderealSelection::unset(),
            &jd_providers,
            &sid_providers,
        )
        .expect("stub topocentric-flagged Placidus ring");
        assert_eq!(cusps_geo, cusps_topo);
        assert_eq!(ascmc_geo, ascmc_topo);
    }

    #[test]
    fn engine_error_taxonomy_maps_to_the_neutral_contract() {
        // Error-taxonomy closure: unserved bodies/channels are
        // the factory's warn-and-skip arm, coverage misses are backend
        // failures graded through the advisory coverage rule, bad
        // observer geometry and non-finite input keep their invalid
        // taxonomy. Source wording stays producer-owned; only the
        // classification is contracted here.
        use libephemeris_core::errors::Error as LebError;
        let jd = 2451545.0;
        for error in [
            LebError::LebBodyNotFound { body_id: 1 },
            LebError::SealedChannelNotServed {
                body_id: 12,
                coord_type: 1,
            },
            LebError::UnknownBody { body_id: 99 },
            LebError::InvalidBody {
                body_id: 0,
                operation: "heliacal",
            },
            LebError::LebStarNotFound { star_id: 1 },
            LebError::SpkUnregisteredBody { body: 1 },
            LebError::SpkBodyNotFound { target: 1 },
            LebError::UnsupportedFlagCombination {
                entry: "calc",
                flags: 0,
            },
        ] {
            let mapped = map_leb_error("position", jd, error);
            assert!(
                matches!(mapped, KerykeionError::UnsupportedCapability { .. }),
                "unserved channel must warn-and-skip: {mapped:?}"
            );
        }
        assert!(matches!(
            map_leb_error(
                "position",
                jd,
                LebError::InvalidObserver {
                    field: "lon",
                    value: 999.0
                }
            ),
            KerykeionError::InvalidCoordinates(_)
        ));
        assert!(matches!(
            map_leb_error(
                "position",
                jd,
                LebError::NonFiniteArgument { value: f64::NAN }
            ),
            KerykeionError::InvalidConfiguration(_)
        ));
        for error in [
            LebError::LebOutOfRange {
                body_id: 1,
                jd,
                start: jd - 10.0,
                end: jd + 10.0,
            },
            LebError::EphemerisRange {
                requested_jd: jd,
                start_jd: jd - 10.0,
                end_jd: jd + 10.0,
                body: None,
            },
            LebError::PolarCircle {
                latitude: 80.0,
                threshold: 65.0,
                obliquity: 23.4,
                house_system: 'P',
            },
        ] {
            let mapped = map_leb_error("position", jd, error);
            assert!(
                matches!(mapped, KerykeionError::BackendFailure(_)),
                "coverage/geometry miss must be a backend failure: {mapped:?}"
            );
        }
    }

    #[test]
    fn sealed_non_icrs_channels_map_to_unsupported_capability() {
        // A stored direct-ecliptic channel (coord_type 1, the apogee
        // layout) surfaces through the factory's explicit warn-and-skip
        // arm, never zeros or a silent substitution.
        use libephemeris_core::constants::MEAN_APOG;
        use libephemeris_core::errors::Error as LebError;
        let error = map_leb_error(
            "position",
            2451545.0,
            LebError::SealedChannelNotServed {
                body_id: MEAN_APOG,
                coord_type: 1,
            },
        );
        assert!(
            matches!(error, KerykeionError::UnsupportedCapability { .. }),
            "unexpected mapping: {error:?}"
        );
    }

    #[test]
    fn fictitious_channel_miss_maps_to_unsupported_capability() {
        // Selena/White Moon (56, BODY-03) has no stored channel in any
        // bound image: the sealed provider miss passes the producer's
        // fictitious-range escalation through unchanged, and the adapter
        // classifies it as `UnsupportedCapability` (the factory's
        // warn-and-skip arm, never zeros or a Priapus substitution). Only
        // the classification is contracted here; the producer owns the
        // exact miss wording. Serving it needs a public position-level
        // fictitious dispatch that does not exist at the pin: the
        // `hypothetical` kernels are geometric-only, and
        // `SealedFictitiousEventServing` is apparent-position-only on a
        // tropical basis (sidereal/J2000/NONUT/XYZ/radians/helio/bary
        // refused at construction), so composing speeds caller-side would
        // reimplement the release `_calc_body` fictitious arms.
        use libephemeris_core::constants::WHITE_MOON;
        use libephemeris_core::errors::Error as LebError;
        assert_eq!(map_body(56), Some(WHITE_MOON));
        let error = map_leb_error(
            "position",
            2451545.0,
            LebError::LebBodyNotFound {
                body_id: WHITE_MOON,
            },
        );
        assert!(
            matches!(error, KerykeionError::UnsupportedCapability { .. }),
            "unexpected mapping: {error:?}"
        );
        assert!(!error.to_string().contains(".leb2"));
    }

    #[test]
    fn raw_pctr_sidereal_projections_preserve_native_session_words_and_flags() {
        use libephemeris_core::constants::{SIDBIT_ECL_DATE, SIDBIT_ECL_T0, SIDBIT_SSY_PLANE};
        let flags = FLG_SWIEPH | FLG_SPEED | FLG_SIDEREAL;
        for projection in [SIDBIT_ECL_T0, SIDBIT_SSY_PLANE, SIDBIT_ECL_DATE] {
            let mut backend = LibEphemerisBackend::with_default_leb_file().unwrap();
            backend.set_sid_mode(SIDM_LAHIRI | projection, 0.0, 0.0);
            let native = libephemeris_core::native::Session::from_context(
                backend.context_for(None).unwrap(),
            );
            let expected = native.calc_pctr(2451545.0, 4, 5, flags).unwrap();
            assert!(expected.diagnostic.is_empty());
            let (actual, returned_flags) =
                backend.calc_pctr_tt(2451545.0, 4, 5, flags, None).unwrap();
            for (index, (actual, expected)) in actual.iter().zip(expected.values).enumerate() {
                assert!(
                    actual.to_bits() == expected.to_bits(),
                    "native Session transport differs at word {index} for projection {projection}"
                );
            }
            assert_eq!(returned_flags, expected.returned_flags);
        }
    }

    #[test]
    fn raw_pctr_user_ut_preserves_native_session_words_flags_and_error_order() {
        use libephemeris_core::constants::{SIDBIT_ECL_T0, SIDBIT_USER_UT};

        let day = 2451545.0;
        let flags = FLG_SWIEPH | FLG_SPEED | FLG_SIDEREAL;
        let mut backend = LibEphemerisBackend::with_default_leb_file().unwrap();
        for projection in [0, SIDBIT_ECL_T0] {
            backend.set_sid_mode(SIDM_USER | SIDBIT_USER_UT | projection, day, 24.0);
            let context = backend.context_for(None).unwrap();
            assert_eq!(context.sidereal_bits(), SIDBIT_USER_UT | projection);
            assert_eq!(context.sidereal_mode_full().1.to_bits(), day.to_bits());
            let native = libephemeris_core::native::Session::from_context(context);
            let expected = native.calc_pctr(day, 4, 5, flags).unwrap();
            assert!(expected.diagnostic.is_empty());
            let (actual, returned_flags) = backend.calc_pctr_tt(day, 4, 5, flags, None).unwrap();
            for (index, (actual, expected)) in actual.iter().zip(expected.values).enumerate() {
                assert!(
                    actual.to_bits() == expected.to_bits(),
                    "native USER_UT Session transport differs at word {index} for projection {projection}"
                );
            }
            assert_eq!(returned_flags, expected.returned_flags);
        }

        // The native entry validates both endpoints before consuming USER's
        // epoch. An adapter-side clock call must not replace that first error.
        backend.set_sid_mode(SIDM_USER | SIDBIT_USER_UT, f64::NAN, 24.0);
        for (body, center) in [(-1, 5), (4, -1)] {
            let native = libephemeris_core::native::Session::from_context(
                backend.context_for(None).unwrap(),
            );
            let expected = native.calc_pctr(day, body, center, flags).unwrap_err();
            assert!(matches!(&expected, LebError::UnknownBody { body_id } if *body_id == -1));
            let expected = map_leb_error("raw TT planet-centric position", day, expected);
            let actual = backend
                .calc_pctr_tt(day, body, center, flags, None)
                .unwrap_err();
            assert_eq!(actual, expected);
        }
    }
}
