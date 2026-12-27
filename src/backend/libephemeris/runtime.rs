//! Native configuration acquisition and request-owned Session snapshots.
//!
//! Defaults are selected by the SDK, including its cumulative files and bundled
//! image. Construction and path setters acquire no Session: a missing data file
//! is reported by the operation that actually needs it.

use std::path::PathBuf;
use std::sync::Arc;

use crate::backend::diagnostics::LebCalculationMode;
use crate::foundation::error::{KerykeionError, Result};
use libephemeris_core::config::{ConfigurationSources, Runtime};
use libephemeris_core::context::EphemerisContext;

use super::{
    LebLifecycle, LebSourceSelection, LebValidationPolicy, LibEphemerisBackend, StorageMode,
};

pub(super) fn native_configuration_error(
    error: libephemeris_core::errors::Error,
) -> KerykeionError {
    KerykeionError::BackendFailure(error.to_string())
}

pub(super) enum ContextAdmissionError {
    LebDataUnavailable(String),
    Calculation(KerykeionError),
}

impl ContextAdmissionError {
    pub(super) fn into_domain(self) -> KerykeionError {
        match self {
            Self::LebDataUnavailable(message) => KerykeionError::BackendFailure(message),
            Self::Calculation(error) => error,
        }
    }
}

impl From<KerykeionError> for ContextAdmissionError {
    fn from(error: KerykeionError) -> Self {
        Self::Calculation(error)
    }
}

/// Native configuration captured before the first use of an automatic owner.
///
/// The SDK owns dotenv and TOML parsing and resolves the retained inputs when
/// an owner is opened. Capturing them opens no calculation session or data file.
#[derive(Clone)]
pub struct CapturedNativeConfiguration {
    /// Configuration files and environment captured before the first session.
    sources: ConfigurationSources,
    /// Keep absence distinct from an explicit SDK Auto selection.
    mode: Option<LebCalculationMode>,
}

impl CapturedNativeConfiguration {
    /// Capture the selected mode, namespaced environment and SDK configuration files.
    ///
    /// Returns an error if the requested calculation mode is invalid. The
    /// supplied home is used by the SDK for configuration and data defaults.
    pub fn capture(home: PathBuf, mode: Option<&str>) -> Result<Self> {
        let mode = Self::startup_mode(mode)?;
        let environment = std::env::vars_os()
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
            .filter(|(name, _)| name.starts_with("LIBEPHEMERIS_"))
            .collect();
        let sources = ConfigurationSources::load(
            environment,
            std::env::current_dir().ok().as_deref(),
            Some(home),
        );
        Ok(Self { sources, mode })
    }

    /// Apply the product default only to unconfigured discovery. Explicit files
    /// and cumulative inventories retain their strict constructor policies.
    fn startup_mode(mode: Option<&str>) -> Result<Option<LebCalculationMode>> {
        mode.map(|value| super::metadata::validate_setup_mode(Some(value)))
            .transpose()
    }

    /// Bind a new explicit mode to the existing SDK configuration capture.
    ///
    /// Files and environment entries are kept from the original capture.
    /// Returns a configuration error if the new mode name is invalid.
    pub fn for_mode(&self, mode: Option<&str>) -> Result<Self> {
        Ok(Self {
            sources: self.sources.clone(),
            mode: Self::startup_mode(mode)?,
        })
    }

    /// Construct an automatic owner from these inputs without loading an image.
    ///
    /// Invalid SDK configuration is returned before an owner can serve.
    pub fn open(&self) -> Result<LibEphemerisBackend> {
        let mode = self.mode.unwrap_or_default();
        let network_policy = if matches!(mode, LebCalculationMode::Leb | LebCalculationMode::Auto) {
            "sealed"
        } else {
            "auto"
        };
        let mut backend = LibEphemerisBackend::with_native_sources_and_policy(
            self.sources.clone(),
            mode.as_str(),
            Some(network_policy),
        )?;
        backend.lifecycle.planetary_fallback_only =
            self.mode.is_none() && mode == LebCalculationMode::Auto;
        Ok(backend)
    }

    /// SDK diagnostics from configuration capture, in their original order.
    pub fn warnings(&self) -> impl Iterator<Item = String> + '_ {
        self.sources.warnings().iter().map(ToString::to_string)
    }

    /// Apply the captured SDK logging threshold and return its Python severity.
    pub fn initialize_log_threshold(&self) -> i32 {
        let level = self.sources.log_level();
        libephemeris_core::logging::set_threshold(level);
        level
    }

    /// Apply native canonical tier and data-root defaults to explicit setup.
    ///
    /// The caller's explicit directory and live environment retain precedence.
    /// Additive adapter TOML still owns its separate precision leg.
    ///
    /// # Errors
    ///
    /// Returns native configuration or OS path resolution failures before setup.
    pub fn apply_setup_defaults(
        &self,
        options: super::LebDiscoveryOptions,
        env: &mut super::LebDiscoveryEnv,
    ) -> Result<super::LebDiscoveryOptions> {
        use libephemeris_core::context::{NetworkPolicy, ProviderMode};

        // Setup only consumes the canonical tier and path. Its owned storage,
        // provider and network policy are established by the setup constructor.
        let mut explicit = EphemerisContext::new().with_network_policy(Some(NetworkPolicy::Sealed));
        explicit
            .set_leb_read_policy(Some(libephemeris_core::leb::LebReadPolicy::Owned))
            .map_err(native_configuration_error)?;
        let context = self
            .sources
            .resolve(&explicit, Some(ProviderMode::SealedLeb), None)
            .map_err(native_configuration_error)?;
        let options = options.with_canonical_toml_precision(env, || {
            Ok::<_, KerykeionError>(Some(context.tier().as_name().to_owned()))
        })?;
        if options.directory.is_none() {
            let default_root = self
                .sources
                .home_directory()
                .map(|home| home.join(".libephemeris"));
            let configured = context
                .jpl_data_dir()
                .filter(|path| Some(*path) != default_root.as_ref());
            env.data_dir = super::discovery::setup_data_root(env.data_dir.as_deref(), configured)?;
        }
        Ok(options)
    }
}

/// Preserve the native public calculation-mode value error without interpreting
/// its diagnostic. Other configuration failures retain their existing carrier.
fn native_mode_error(error: libephemeris_core::errors::Error) -> KerykeionError {
    match error {
        error @ libephemeris_core::errors::Error::InvalidCalcMode { .. } => {
            KerykeionError::value_error(error.to_string())
        }
        error => native_configuration_error(error),
    }
}

impl LibEphemerisBackend {
    pub(super) fn retire_main_image(&mut self) {
        *self
            .main_image
            .get_mut()
            .unwrap_or_else(|error| error.into_inner()) = Default::default();
    }

    /// Drop preparation after an accepted owner edit without altering the last
    /// diagnostic snapshot. Rejected setters preserve both native state and this
    /// preparation; raw per-request site/frame overrides are never stored in it.
    pub(super) fn invalidate_leb_context(&mut self) {
        *self
            .leb_context
            .get_mut()
            .unwrap_or_else(|error| error.into_inner()) = None;
        *self
            .coverage_index
            .get_mut()
            .unwrap_or_else(|error| error.into_inner()) = None;
    }

    /// Retain the source snapshot, not a guessed default filename. Resolving
    /// configuration performs no coefficient/SPK acquisition or calculation.
    pub(super) fn with_native_sources(sources: ConfigurationSources, mode: &str) -> Result<Self> {
        Self::with_native_sources_and_policy(sources, mode, None)
    }

    fn with_native_sources_and_policy(
        sources: ConfigurationSources,
        mode: &str,
        network_policy: Option<&str>,
    ) -> Result<Self> {
        let requested = super::metadata::validate_setup_mode(Some(mode))?;
        let runtime = Arc::new(Runtime::with_sources(sources.clone()));
        runtime
            .set_calc_mode(Some(mode))
            .map_err(native_configuration_error)?;
        if let Some(policy) = network_policy {
            runtime
                .set_network_policy(Some(policy))
                .map_err(native_configuration_error)?;
        }
        let context = runtime
            .effective_context()
            .map_err(native_configuration_error)?;
        let label = "LibEphemeris native discovery".to_owned();
        let mut lifecycle = LebLifecycle::bound(
            requested,
            LebSourceSelection::NativeRuntime {
                sources,
                mode: mode.into(),
            },
            label.clone(),
        );
        lifecycle.synchronize_runtime_configuration(&context)?;
        lifecycle.set_auto_local_directory(context.jpl_data_dir().cloned());
        Ok(Self {
            label,
            image: None,
            native_jpl_context: None,
            runtime: Some(runtime),
            runtime_context: std::sync::Mutex::new(None),
            main_image: Default::default(),
            leb_context: std::sync::Mutex::new(None),
            coverage_index: std::sync::Mutex::new(None),
            horizons_context: None,
            reviewed: false,
            additional_images: Vec::new(),
            dataset_directory: None,
            cumulative_tier: Some(context.tier()),
            iers: None,
            lifecycle,
            validation: LebValidationPolicy::Compatible,
            decoded_cache_budget: None,
            unproved_reads: Default::default(),
            storage: StorageMode::selected(),
            raw_sidereal: None,
            raw_topo: None,
        })
    }

    /// Retain one native owner before applying a lazy public configuration edit.
    /// Explicit constructors transfer their already-owned image/client context;
    /// no file is reopened and their storage/validation policy stays unchanged.
    fn ensure_runtime(&mut self) -> Result<&Runtime> {
        if self.runtime.is_none() {
            let context = if self.lifecycle.requested_mode() == LebCalculationMode::Horizons {
                self.horizons_context_snapshot()?
            } else if self.lifecycle.requested_mode() == LebCalculationMode::Auto {
                // Keep the captured local root but not request-specific site or frame overrides.
                self.base_context()?
                    .with_jpl_data_dir(self.lifecycle.auto_local_directory().map(PathBuf::from))
            } else {
                self.base_context()?
            };
            self.runtime = Some(Arc::new(Runtime::from_context(context)));
        }
        Ok(self.runtime.as_deref().expect("native owner was installed"))
    }

    /// Prepare the existing owner for configuration after immutable sharing.
    ///
    /// An existing Runtime is retained unchanged. An explicit image, client or
    /// SPK owner transfers its actual context to the SDK without reopening it.
    /// Call this while the owner is mutable, before sharing it with a command.
    ///
    /// # Errors
    /// Closed explicit owners and unavailable contexts retain their ordinary
    /// configuration errors. No alternate data source is selected.
    pub fn prepare_shared_configuration(&mut self) -> Result<()> {
        if self.runtime.is_none() {
            let context = self.ensure_runtime()?.context();
            // Explicit owners already admitted these images or SPKs. Retain
            // their actual identity through promotion without acquiring data.
            *self
                .runtime_context
                .get_mut()
                .unwrap_or_else(|error| error.into_inner()) = Some(context);
        }
        Ok(())
    }

    /// Set the JPL/SPK directory on an already prepared, shared Runtime owner.
    ///
    /// The SDK retains provider settings, LEB selection and registered SPKs.
    /// A changed path clears prepared resources and the last diagnostic snapshot.
    /// Reapplying the same native path preserves them, as in the SDK. The setter
    /// performs no Session acquisition. The pre-Runtime directory mirror
    /// is not consumed while this native owner exists, including after reopen.
    ///
    /// # Errors
    /// Owners not prepared by [`Self::prepare_shared_configuration`] fail
    /// explicitly. Data errors remain deferred to the operation needing data.
    pub fn set_retained_ephe_path(&self, path: Option<PathBuf>) -> Result<()> {
        let runtime = self.runtime.as_deref().ok_or_else(|| {
            KerykeionError::InvalidConfiguration(
                "shared path configuration requires a prepared native Runtime".into(),
            )
        })?;
        let mut main = self
            .main_image
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let mut prepared = self
            .leb_context
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if runtime.context().paths().jpl_dir == path {
            return Ok(());
        }
        runtime.set_ephe_path(path);
        *main = Default::default();
        *prepared = None;
        *self
            .coverage_index
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = None;
        *self
            .runtime_context
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = None;
        Ok(())
    }

    /// Snapshot the SDK's explicit JPL directory and match its resolved default.
    ///
    /// The optional candidate matches the current path spelling or the
    /// effective loader directory in sealed LEB mode. An empty implicit
    /// candidate also matches an unset JPL path in sealed LEB and Auto modes:
    /// it names no directory, and storing it would only drop the open readers
    /// and make the SDK scan the process working directory. An unavailable Runtime or unresolved mode yields no match.
    /// This configuration read opens no image.
    pub fn scoped_ephe_path(&self, candidate: Option<&std::path::Path>) -> (Option<PathBuf>, bool) {
        let Some(runtime) = &self.runtime else {
            return (None, false);
        };
        let current = runtime.context().paths().jpl_dir.clone();
        let matches_default = candidate.is_some_and(|path| {
            use libephemeris_core::context::ProviderMode;
            let blank_and_unset = path.as_os_str().is_empty() && current.is_none();
            current
                .as_ref()
                .is_some_and(|directory| directory.as_os_str() == path.as_os_str())
                || runtime
                    .effective_context()
                    .is_ok_and(|context| match context.mode() {
                        ProviderMode::SealedLeb => {
                            blank_and_unset
                                || context.jpl_data_dir().is_some_and(|directory| {
                                    directory.as_os_str() == path.as_os_str()
                                })
                        }
                        ProviderMode::Auto => blank_and_unset,
                        _ => false,
                    })
        });
        (current, matches_default)
    }

    /// Set the native provider without acquiring a Session or opening data.
    /// The SDK owns normalization, `None` and atomic invalid-name rejection.
    /// Accepted changes preserve images, paths, observer settings and the
    /// captured configuration sources; they do not alter an import-time pin.
    ///
    /// # Errors
    /// Unknown names retain the native diagnostic as a value error. The optional
    /// analytical provider is rejected before changing the current selection. Explicit
    /// closed owners can refuse ownership transfer. Resolution of other invalid
    /// captured settings remains deferred to the query that consumes them.
    pub fn set_calc_mode(&mut self, mode: Option<&str>) -> Result<()> {
        let previous_mode = self.lifecycle.requested_mode();
        let context = {
            let runtime = self.ensure_runtime()?;
            // Core 2 accepts analytical mode even without its coefficients. Check
            // both an explicit request and the provider revealed by clearing it
            // before retiring the current session. Let the SDK diagnose typos.
            let requested = match mode {
                Some(name) => libephemeris_core::context::ProviderMode::from_calc_mode_name(name),
                None => runtime
                    .sources()
                    .resolve(&runtime.context(), None, None)
                    .ok()
                    .map(|ctx| ctx.mode()),
            };
            if let Some(provider) = requested {
                LebLifecycle::supported_mode(provider)?;
            }
            runtime.set_calc_mode(mode).map_err(native_mode_error)?;
            // The native setter itself does not resolve environment/TOML fields.
            // Keep that success contract if a later metadata query must report
            // an invalid captured setting; never turn it into a setter failure.
            runtime
                .effective_context()
                .unwrap_or_else(|_| runtime.context())
        };
        // The SDK setter still runs, including its validation and explicit-mode
        // provenance. It edits only mode. A retained context with the same mode
        // therefore keeps the same admitted resources and configuration; all
        // other accepted configuration setters retire preparation themselves.
        let same_mode = self
            .leb_context
            .get_mut()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
            .is_some_and(|prepared| prepared.context.mode() == context.mode());
        if !same_mode {
            self.invalidate_leb_context();
        }
        self.lifecycle.synchronize_runtime_configuration(&context)?;
        if self.lifecycle.requested_mode() != previous_mode {
            self.retire_main_image();
        }
        Ok(())
    }

    /// Read the SDK's effective provider name without opening data.
    /// The name is unitless; `None` setter overrides resolve through the same
    /// captured sources as calculation. Closed Runtime owners retain it.
    ///
    /// # Errors
    /// Invalid captured calculation-mode settings retain the native value-error
    /// diagnostic. Other configuration failures propagate without a substitute
    /// mode or an image acquisition.
    pub fn calculation_mode(&self) -> Result<&'static str> {
        match &self.runtime {
            Some(runtime) => runtime
                .effective_context()
                .map(|context| context.calc_mode_name())
                .map_err(native_mode_error),
            None => Ok(self.lifecycle.requested_mode().as_str()),
        }
    }

    /// Set the native ephemeris directory without opening a calculation Session.
    /// `None` restores native path resolution. Explicitly attached LEB images
    /// remain explicit; automatic readers are invalidated by the SDK itself.
    /// The next data operation observes the new selection and reports its errors.
    ///
    /// # Errors
    /// Closed explicit owners or unavailable/poisoned contexts fail before native
    /// ownership transfer. Data acquisition errors remain deferred to calculation.
    pub fn set_ephe_path(&mut self, path: Option<PathBuf>) -> Result<()> {
        self.prepare_shared_configuration()?;
        self.set_retained_ephe_path(path.clone())?;
        self.lifecycle.set_auto_local_directory(path);
        Ok(())
    }

    /// Select a JPL filename without opening or evaluating it.
    /// The native Runtime owns invalidation and reset/close semantics. An
    /// unavailable file fails only when an operation needs it.
    ///
    /// # Errors
    /// Closed explicit owners or unavailable/poisoned contexts fail before native
    /// ownership transfer. This setter does not open the selected file.
    pub fn set_ephemeris_file(&mut self, filename: &str) -> Result<()> {
        self.ensure_runtime()?.set_ephemeris_file(filename);
        self.retire_main_image();
        self.invalidate_leb_context();
        *self
            .runtime_context
            .get_mut()
            .unwrap_or_else(|error| error.into_inner()) = None;
        Ok(())
    }

    /// Cached image handles only: memory diagnostics never trigger discovery or
    /// I/O. These are the same immutable images held by the acquired Session,
    /// including a bundled image when native discovery selected one.
    pub(super) fn retained_images(&self) -> Vec<libephemeris_core::leb::LebFile> {
        if self.runtime.is_some() {
            self.runtime_context
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .as_ref()
                .map(|context| context.leb_files().to_vec())
                .unwrap_or_default()
        } else {
            self.bound_images()
                .map(|(_, image, _)| image.clone())
                .collect()
        }
    }

    /// Native configuration can serve clocks and catalog operations without
    /// opening images. Data-dependent operations instead call `base_context`.
    pub(super) fn configured_runtime_context(&self) -> Result<Option<EphemerisContext>> {
        self.runtime
            .as_ref()
            .map(|runtime| {
                self.lifecycle.require_bound("native configuration")?;
                runtime
                    .effective_context()
                    .map_err(native_configuration_error)
            })
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::super::external_test_data;
    use super::*;
    use crate::backend::diagnostics::{CalculationModeStatus, CoverageService, DiagnosticsService};
    use crate::backend::{DataIdentityService, HouseService, TimeAngleService};
    use libephemeris_core::constants::{FLG_SPEED, FLG_SWIEPH, SUN};
    use std::collections::BTreeMap;

    /// Unconfigured discovery extends planetary coverage without giving stored
    /// vectors or topocentric stars the SDK Auto requirement for a main SPK.
    #[test]
    fn implicit_planetary_fallback_is_distinct_from_explicit_auto() {
        use libephemeris_core::constants::CHIRON;
        use libephemeris_core::context::ProviderMode;

        let configuration = CapturedNativeConfiguration {
            sources: ConfigurationSources::load(BTreeMap::new(), None, None),
            mode: None,
        };
        let mut backend = configuration.open().unwrap();
        let fallback = cfg!(feature = "analytical");
        assert_eq!(backend.lifecycle.uses_auto_position(SUN), fallback);
        assert!(!backend.lifecycle.uses_auto_position(CHIRON));
        assert_eq!(
            backend.context_for(None).unwrap().mode(),
            ProviderMode::SealedLeb
        );
        backend.close();
        backend.reopen().unwrap();
        assert_eq!(backend.lifecycle.uses_auto_position(SUN), fallback);
        assert_eq!(
            backend.context_for(None).unwrap().mode(),
            ProviderMode::SealedLeb
        );

        let explicit = configuration
            .for_mode(Some("auto"))
            .unwrap()
            .open()
            .unwrap();
        assert!(explicit.lifecycle.uses_auto_position(CHIRON));
        assert_eq!(
            explicit.context_for(None).unwrap().mode(),
            ProviderMode::Auto
        );
    }

    #[test]
    fn empty_implicit_directory_matches_only_unset_discovery() {
        let missing = PathBuf::from("unused-sealed-image.leb2");
        let mut backend = LibEphemerisBackend::with_native_sources(sources(missing), "leb")
            .expect("configuration does not open the image");
        let blank = std::path::Path::new("");
        assert_eq!(backend.scoped_ephe_path(Some(blank)), (None, true));
        backend.set_calc_mode(Some("auto")).unwrap();
        assert_eq!(backend.scoped_ephe_path(Some(blank)), (None, true));
        backend.set_calc_mode(Some("leb")).unwrap();
        let manual = std::env::temp_dir().join("kerykeion-missing-jpl-directory");
        backend.set_ephe_path(Some(manual.clone())).unwrap();
        assert_eq!(backend.scoped_ephe_path(Some(blank)), (Some(manual), false));
    }

    fn sources(path: PathBuf) -> ConfigurationSources {
        ConfigurationSources::load(
            BTreeMap::from([
                (
                    "LIBEPHEMERIS_LEB".into(),
                    path.to_string_lossy().into_owned(),
                ),
                ("LIBEPHEMERIS_PRECISION".into(), "base".into()),
                ("LIBEPHEMERIS_NETWORK_POLICY".into(), "sealed".into()),
                ("LIBEPHEMERIS_IERS_DELTA_T".into(), "false".into()),
            ]),
            None,
            None,
        )
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "kerykeion-shared-runtime-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn runtime_position_frame(
        flags: i32,
    ) -> crate::backend::session::configuration::PositionConfiguration {
        use crate::backend::session::configuration::PositionConfiguration;

        PositionConfiguration {
            flags: Some(flags),
            zodiac: None,
            perspective: None,
            sidereal: None,
            observer: None,
        }
    }

    #[test]
    fn unavailable_selected_runtime_image_retains_the_exact_ut_and_tt_diagnostics() {
        use crate::backend::libephemeris::{FacadeUtError, RawPositionError};
        use libephemeris_core::errors::Error as LebError;
        use std::path::Path;

        let scratch = Scratch::new();
        let missing = scratch.0.join("unavailable-selected.leb2");
        assert!(!missing.exists());
        let sources = sources(missing.clone());
        let native = Runtime::with_sources(sources.clone());
        native.set_calc_mode(Some("leb")).unwrap();
        let mut backend = LibEphemerisBackend::with_native_sources(sources, "leb")
            .expect("selecting the Runtime must defer opening its image");
        let day = 2_451_545.0;
        let flags = FLG_SWIEPH | FLG_SPEED;
        let frame = runtime_position_frame(flags);

        let expected_ut = native
            .session()
            .and_then(|session| session.calc_ut(day, SUN, flags))
            .unwrap_err();
        let expected_tt = native
            .session()
            .and_then(|session| session.calc(day, SUN, flags))
            .unwrap_err();
        for error in [&expected_ut, &expected_tt] {
            assert!(
                matches!(
                    error,
                    LebError::LebFileNotFound { path } if Path::new(path) == missing.as_path()
                ),
                "the SDK must fail admission for the explicitly selected file: {error:?}"
            );
        }

        let ut = backend
            .facade_calc_ut_observed(day, SUN, &frame)
            .unwrap_err();
        let FacadeUtError::LebDataUnavailable(ut) = ut else {
            panic!("the UT facade changed the native data refusal: {ut:?}");
        };
        assert_eq!(ut, expected_ut.to_string());

        let tt = backend.facade_calc_tt(day, SUN, flags, &frame).unwrap_err();
        let RawPositionError::LebDataUnavailable(tt) = tt else {
            panic!("the TT facade changed the native data refusal: {tt:?}");
        };
        assert_eq!(tt, expected_tt.to_string());
    }

    #[test]
    fn utc_facades_preserve_the_selected_sdk_image_admission_error() {
        use crate::backend::libephemeris::RawUtcError;
        use libephemeris_core::errors::Error as LebError;

        let scratch = Scratch::new();
        let missing = scratch.0.join("unavailable-calendar.leb2");
        let sources = sources(missing.clone());
        let native = Runtime::with_sources(sources.clone());
        native.set_calc_mode(Some("leb")).unwrap();
        let backend = LibEphemerisBackend::with_native_sources(sources, "leb").unwrap();
        let Err(expected) = native.primary_session() else {
            panic!("SDK must fail admission");
        };

        assert!(matches!(&expected, LebError::LebFileNotFound { path }
                if std::path::Path::new(path) == missing.as_path()));

        let day = 2_451_545.0;
        for observed in [
            backend
                .facade_utc_to_jd(
                    crate::backend::session::RawCivilLabel {
                        year: 2000,
                        month: 1,
                        day: 1,
                        hour: 12,
                        minute: 0,
                        second: 0.0,
                    },
                    1,
                )
                .unwrap_err(),
            backend.facade_jdet_to_utc(day, 1).unwrap_err(),
            backend.facade_jdut1_to_utc(day, 1).unwrap_err(),
        ] {
            let RawUtcError::DataNotFound(message) = observed else {
                panic!("UTC facade lost the SDK data admission error: {observed:?}");
            };
            assert_eq!(message, expected.to_string());
        }
    }

    #[test]
    fn runtime_missing_topocentric_observer_keeps_native_advice_and_cause() {
        use crate::backend::libephemeris::{FacadeUtError, RawPositionError};
        use libephemeris_core::constants::FLG_TOPOCTR;
        use libephemeris_core::errors::Error as LebError;

        let Some(path) = external_test_data::base_core() else {
            return;
        };
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 10_232_271);
        let sources = sources(path);
        let native = Runtime::with_sources(sources.clone());
        native.set_calc_mode(Some("leb")).unwrap();
        let mut backend = LibEphemerisBackend::with_native_sources(sources, "leb").unwrap();
        let day = 2_451_545.0;
        let flags = FLG_SWIEPH | FLG_SPEED | FLG_TOPOCTR;
        let frame = runtime_position_frame(flags);

        let expected_ut = native
            .session()
            .and_then(|session| session.calc_ut(day, SUN, flags))
            .unwrap_err();
        let LebError::ConfigurationMissing {
            missing_config: "observer_location",
            suggestion: expected_advice,
        } = &expected_ut
        else {
            panic!("the SDK must reject the missing observer: {expected_ut:?}");
        };
        let ut = backend
            .facade_calc_ut_observed(day, SUN, &frame)
            .unwrap_err();
        let FacadeUtError::MissingObserver {
            message,
            suggestion,
            cause,
        } = ut
        else {
            panic!("the UT facade lost the observer refusal: {ut:?}");
        };
        assert_eq!(message, expected_ut.to_string());
        assert_eq!(suggestion, *expected_advice);
        assert_eq!(
            cause,
            KerykeionError::BackendFailure(format!(
                "libephemeris backend: raw retained sidereal position failed (jd={day}): {expected_ut:?}"
            ))
        );

        assert!(matches!(
            native
                .session()
                .and_then(|session| session.calc(day, SUN, flags)),
            Err(LebError::ConfigurationMissing {
                missing_config: "observer_location",
                ..
            })
        ));
        assert!(matches!(
            backend.facade_calc_tt(day, SUN, flags, &frame),
            Err(RawPositionError::MissingObserver)
        ));
    }

    #[test]
    fn native_indexed_discovery_preserves_reader_budget_until_explicit_override() {
        let Some(path) = external_test_data::base_core() else {
            return;
        };
        let scratch = Scratch::new();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 10_232_271);
        let reader_budget = 3 * 1024 * 1024;
        std::fs::write(
            scratch.0.join("libephemeris-config.toml"),
            format!(
                "[libephemeris]\nleb_reader='indexed'\n[libephemeris.leb_limits]\ncache_bytes={reader_budget}\n"
            ),
        )
        .unwrap();
        let sources = ConfigurationSources::load(
            BTreeMap::from([
                (
                    "LIBEPHEMERIS_LEB".into(),
                    path.to_string_lossy().into_owned(),
                ),
                ("LIBEPHEMERIS_PRECISION".into(), "base".into()),
                ("LIBEPHEMERIS_NETWORK_POLICY".into(), "sealed".into()),
                ("LIBEPHEMERIS_IERS_DELTA_T".into(), "false".into()),
            ]),
            Some(&scratch.0),
            None,
        );
        let runtime = Runtime::with_sources(sources.clone());
        runtime.set_calc_mode(Some("leb")).unwrap();
        let direct = runtime.session().unwrap();
        let date = 2_451_545.0;
        let flags = FLG_SWIEPH | FLG_SPEED;
        let expected = direct.calc_ut(date, SUN, flags).unwrap();
        let images = direct.context().leb_files();
        assert!(
            images
                .iter()
                .any(|image| image.path() == path.to_str().unwrap())
        );
        let resident = images
            .iter()
            .map(|image| {
                assert_eq!(image.allocated_image_bytes(), 0);
                let (resident, limit) = image.chunk_cache_memory().unwrap();
                assert_eq!(limit, reader_budget);
                resident
            })
            .sum::<usize>();
        assert!(resident > 0);
        let total_budget = reader_budget * images.len();
        let compare = |backend: &LibEphemerisBackend| {
            let (actual, returned) = backend.calc_ut_raw(date, SUN, flags).unwrap();
            assert_eq!(returned, expected.returned_flags);
            assert_eq!(actual.map(f64::to_bits), expected.values.map(f64::to_bits));
        };

        let mut backend = LibEphemerisBackend::with_native_sources(sources.clone(), "leb").unwrap();
        assert_eq!(backend.memory_usage(), (0, 0, 0));
        compare(&backend);
        assert_eq!(backend.memory_usage(), (0, resident, total_budget));
        backend.release_data_cache();
        assert_eq!(backend.memory_usage(), (0, 0, total_budget));
        backend.close();
        assert_eq!(backend.memory_usage(), (0, 0, 0));
        backend.reopen().unwrap();
        compare(&backend);
        assert_eq!(backend.memory_usage(), (0, resident, total_budget));

        backend.set_decoded_cache_budget(0).unwrap();
        compare(&backend);
        assert_eq!(backend.memory_usage(), (0, 0, 0));
        backend.close();
        backend.reopen().unwrap();
        compare(&backend);
        assert_eq!(backend.memory_usage(), (0, 0, 0));

        let mut unopened = LibEphemerisBackend::with_native_sources(sources, "leb").unwrap();
        let override_budget = 2 * 1024 * 1024;
        unopened.set_decoded_cache_budget(override_budget).unwrap();
        assert_eq!(unopened.memory_usage(), (0, 0, 0));
        compare(&unopened);
        assert_eq!(
            unopened.memory_usage(),
            (0, resident, override_budget * images.len())
        );
    }

    #[test]
    fn explicit_image_warm_reads_preserve_native_frame_edits_and_reopen() {
        use libephemeris_core::constants::{FLG_SIDEREAL, FLG_TOPOCTR};
        use libephemeris_core::context::{NetworkPolicy, Observer, ProviderMode, Tier};
        use libephemeris_core::leb::LebFile;
        use libephemeris_core::native::Session;

        let Some(path) = external_test_data::base_core() else {
            return;
        };
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 10_232_271);
        let mut backend = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
        let mut context = EphemerisContext::new()
            .with_mode(ProviderMode::SealedLeb)
            .with_network_policy(Some(NetworkPolicy::Sealed))
            .with_tier(Tier::Base);
        context.attach_leb_file(LebFile::open(&path).unwrap());
        let compare = |backend: &LibEphemerisBackend, context: &EphemerisContext, flags| {
            let expected = Session::from_context(context.clone())
                .calc_ut(2_451_545.0, SUN, flags)
                .unwrap();
            let (actual, returned) = backend.calc_ut_raw(2_451_545.0, SUN, flags).unwrap();
            assert_eq!(returned, expected.returned_flags);
            assert!(actual.map(f64::to_bits) == expected.values.map(f64::to_bits));
        };
        let flags = FLG_SWIEPH | FLG_SPEED;
        compare(&backend, &context, flags);
        compare(&backend, &context, flags);

        backend.set_sid_mode(1, 0.0, 0.0);
        backend.set_topo(12.0, 42.0, 100.0);
        context.set_sidereal_mode(1, 0.0, 0.0);
        context.set_observer(Observer::new(12.0, 42.0, 100.0).unwrap());
        compare(&backend, &context, flags | FLG_SIDEREAL | FLG_TOPOCTR);

        backend.reset_session().unwrap();
        context.reset_session();
        compare(&backend, &context, flags);
        backend
            .set_ephe_path(Some(path.parent().unwrap().to_path_buf()))
            .unwrap();
        compare(&backend, &context, flags);
        let identity = backend.data_identity();
        backend.close();
        assert!(backend.calc_ut_raw(2_451_545.0, SUN, flags).is_err());
        backend.reopen().unwrap();
        assert_eq!(backend.data_identity(), identity);
        assert_eq!(backend.base_context().unwrap().tier(), Tier::Base);
        assert_eq!(backend.retained_images().len(), 1);
        compare(&backend, &context, flags);
    }

    #[test]
    fn promoted_explicit_leb_reopen_readmits_the_file_and_keeps_failed_reopen_closed() {
        let Some(owner) = external_test_data::base_core() else {
            return;
        };
        let scratch = Scratch::new();
        let path = scratch.0.join("base_core.leb2");
        std::fs::copy(&owner, &path).unwrap();
        let mut backend = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
        let day = 2_451_545.0;
        let coverage = backend.body_coverage(SUN, day).unwrap();
        assert!(!coverage.reviewed);
        backend.set_ephe_path(Some(scratch.0.clone())).unwrap();
        assert_eq!(backend.body_coverage(SUN, day), Some(coverage.clone()));
        backend.set_decoded_cache_budget(4 * 1024 * 1024).unwrap();
        backend.close();
        assert!(backend.body_coverage(SUN, day).is_none());
        std::fs::remove_file(&path).unwrap();
        assert!(matches!(
            backend.reopen(),
            Err(KerykeionError::IoError { path: failed, .. }) if failed == path.to_string_lossy()
        ));
        assert!(!backend.is_serving());
        std::fs::copy(&owner, &path).unwrap();
        backend.reopen().unwrap();
        assert_eq!(backend.retained_images()[0].path(), path.to_str().unwrap());
        assert_eq!(backend.memory_usage().2, 4 * 1024 * 1024);
        assert_eq!(backend.body_coverage(SUN, day), Some(coverage));
    }

    #[test]
    fn date_preparation_leaves_tracing_and_configuration_lifetimes_independent() {
        let Some(image) = external_test_data::base_core() else {
            return;
        };
        let mut prepared = LibEphemerisBackend::with_leb_file(image.clone()).unwrap();
        let mut scalar = LibEphemerisBackend::with_leb_file(image).unwrap();
        let flags = FLG_SWIEPH | FLG_SPEED;
        let token = prepared.start_tracing();
        prepared.calc_ut_raw(2_451_545.0, SUN, flags).unwrap();
        let before = prepared.trace_snapshot();
        assert!(prepared.owned_preparation_scope().is_none());
        let guard = HouseService::begin_preparation_scope(&prepared);
        assert!(guard.is_none());
        assert_eq!(prepared.trace_snapshot(), before);
        for mode in [0, 1] {
            prepared.set_sid_mode(mode, 0.0, 0.0);
            scalar.set_sid_mode(mode, 0.0, 0.0);
            for body in [SUN, 1] {
                let flags = flags | libephemeris_core::constants::FLG_SIDEREAL;
                let (actual, returned) = prepared.calc_ut_raw(2_451_545.0, body, flags).unwrap();
                let (expected, expected_flags) =
                    scalar.calc_ut_raw(2_451_545.0, body, flags).unwrap();
                assert_eq!(returned, expected_flags);
                assert!(actual.map(f64::to_bits) == expected.map(f64::to_bits));
            }
        }
        let during = prepared.trace_snapshot();
        assert!(during.contains_key(&SUN) && during.contains_key(&1));
        prepared.close();
        assert!(prepared.calc_ut_raw(2_451_545.0, SUN, flags).is_err());
        drop(guard);
        assert_eq!(prepared.trace_snapshot(), during);
        assert!(prepared.reset_tracing(token));
        prepared.reopen().unwrap();
        let (actual, returned) = prepared.calc_ut_raw(2_451_545.0, SUN, flags).unwrap();
        let (expected, expected_flags) = scalar.calc_ut_raw(2_451_545.0, SUN, flags).unwrap();
        assert_eq!(returned, expected_flags);
        assert!(actual.map(f64::to_bits) == expected.map(f64::to_bits));
    }

    #[test]
    fn warm_native_context_preserves_setters_resets_and_direct_position_words() {
        let Some(image) = external_test_data::base_core() else {
            return;
        };
        let captured = sources(image);
        let native = Runtime::with_sources(captured.clone());
        native.set_calc_mode(Some("leb")).unwrap();
        let mut backend = LibEphemerisBackend::with_native_sources(captured, "leb").unwrap();
        let scratch = Scratch::new();
        let day = 2_451_545.0;
        let compare = |backend: &LibEphemerisBackend, flags| {
            let expected = native.session().unwrap();
            let actual = backend.base_context().unwrap();
            assert_eq!(actual.mode(), expected.context().mode());
            assert_eq!(actual.tier(), expected.context().tier());
            assert_eq!(actual.jpl_data_dir(), expected.context().jpl_data_dir());
            assert_eq!(
                actual.ephemeris_file_override(),
                expected.context().ephemeris_file_override()
            );
            let expected = expected.calc_ut(day, SUN, flags).unwrap();
            let (actual, returned) = backend.calc_ut_raw(day, SUN, flags).unwrap();
            assert_eq!(returned, expected.returned_flags);
            assert!(
                actual
                    .iter()
                    .zip(expected.values)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
        };

        // Warm reads retain the same request contract. Configuration edits must
        // remain visible after acquisition, including edits through a shared owner.
        compare(&backend, FLG_SWIEPH | FLG_SPEED);
        compare(&backend, FLG_SWIEPH | FLG_SPEED);
        for _ in 0..2 {
            native.reset_session();
            backend.reset_session().unwrap();
            native.set_calc_mode(Some("leb")).unwrap();
            backend.set_calc_mode(Some("leb")).unwrap();
            compare(&backend, FLG_SWIEPH | FLG_SPEED);
        }
        for path in [Some(scratch.0.join("jpl")), None] {
            native.set_ephe_path(path.clone());
            backend.set_retained_ephe_path(path.clone()).unwrap();
            assert!(backend.retained_images().is_empty());
            compare(&backend, FLG_SWIEPH | FLG_SPEED);
            let identity = backend.data_identity().data_path;
            let image_count = backend.retained_images().len();
            assert!(image_count > 0);
            backend.set_retained_ephe_path(path).unwrap();
            assert_eq!(backend.retained_images().len(), image_count);
            assert_eq!(backend.data_identity().data_path, identity);
        }
        native.set_ephemeris_file("intentionally-unopened-warm.bsp");
        backend
            .set_ephemeris_file("intentionally-unopened-warm.bsp")
            .unwrap();
        compare(&backend, FLG_SWIEPH | FLG_SPEED);
        for mode in [Some("auto"), Some("leb")] {
            native.set_calc_mode(mode).unwrap();
            backend.set_calc_mode(mode).unwrap();
            compare(&backend, FLG_SWIEPH | FLG_SPEED);
        }
        let expected = native.set_calc_mode(Some("invalid-warm-mode")).unwrap_err();
        let actual = backend
            .set_calc_mode(Some("invalid-warm-mode"))
            .unwrap_err();
        assert_eq!(actual.to_string(), expected.to_string());
        compare(&backend, FLG_SWIEPH | FLG_SPEED);

        native.set_sid_mode(1, 0.0, 0.0);
        native.set_topo(12.0, 42.0, 100.0).unwrap();
        backend.set_sid_mode(1, 0.0, 0.0);
        backend.set_topo(12.0, 42.0, 100.0);
        compare(
            &backend,
            FLG_SWIEPH
                | FLG_SPEED
                | libephemeris_core::constants::FLG_SIDEREAL
                | libephemeris_core::constants::FLG_TOPOCTR,
        );
        native.reset_session();
        backend.reset_session().unwrap();
        compare(&backend, FLG_SWIEPH | FLG_SPEED);
        native.close();
        backend.close();
        assert!(backend.base_context().is_err());
        assert!(backend.retained_images().is_empty());
        backend.reopen().unwrap();
        compare(&backend, FLG_SWIEPH | FLG_SPEED);
    }

    /// Auto defers file admission until session creation, even after a shared path edit.
    #[test]
    fn shared_path_configuration_retains_runtime_sources_and_native_lazy_errors() {
        use libephemeris_core::errors::Error as LebError;
        use std::path::Path;

        let scratch = Scratch::new();
        let missing = scratch.0.join("base_core.leb2");
        let directory = scratch.0.join("jpl");
        std::fs::create_dir(&directory).unwrap();
        let captured = sources(missing.clone());
        let native = Runtime::with_sources(captured.clone());
        native.set_calc_mode(Some("auto")).unwrap();
        let mut backend = LibEphemerisBackend::with_native_sources(captured, "auto").unwrap();
        let retained = Arc::clone(backend.runtime.as_ref().unwrap());

        backend.prepare_shared_configuration().unwrap();
        backend.prepare_shared_configuration().unwrap();
        assert!(Arc::ptr_eq(backend.runtime.as_ref().unwrap(), &retained));
        assert!(std::ptr::eq(
            backend.runtime.as_ref().unwrap().sources(),
            retained.sources(),
        ));
        let backend = std::rc::Rc::new(backend);
        let shared = std::rc::Rc::clone(&backend);

        // Exercise the shared-owner setter, including native reapply/clear
        // semantics. Configuration succeeds before the absent image is needed.
        for path in [Some(directory.clone()), Some(directory), None] {
            native.set_ephe_path(path.clone());
            shared.set_retained_ephe_path(path).unwrap();
            let expected = native.effective_context().unwrap();
            let actual = retained.effective_context().unwrap();
            assert_eq!(actual.jpl_data_dir(), expected.jpl_data_dir());
            assert_eq!(actual.mode(), expected.mode());
            assert_eq!(actual.tier(), expected.tier());
            assert_eq!(
                actual.network_policy_override(),
                expected.network_policy_override()
            );
            assert!(Arc::ptr_eq(shared.runtime.as_ref().unwrap(), &retained));
            assert!(shared.retained_images().is_empty());
            assert!(shared.data_identity().data_path.is_none());

            // Core 2 rejects a missing explicit file at session admission. Do not
            // silently use the bundled image or try JPL instead of that file.
            let expected = native.session().expect_err("missing explicit LEB file");
            assert!(
                matches!(&expected, LebError::LebFileNotFound { path } if Path::new(path) == missing)
            );
            let expected = KerykeionError::BackendFailure(expected.to_string());
            let actual = shared.base_context().expect_err("session must fail");
            assert_eq!(actual.to_string(), expected.to_string());
            let actual = shared.calc_ut_raw(2_451_545.0, SUN, FLG_SPEED).unwrap_err();
            assert_eq!(actual.to_string(), expected.to_string());
            assert!(shared.retained_images().is_empty());
        }
    }

    /// Promoting Auto retains local resources without creating a remote client.
    #[test]
    fn explicit_auto_promotion_retains_local_root_and_separate_raw_overrides() {
        let Some(image) = external_test_data::base_core() else {
            return;
        };
        let scratch = Scratch::new();
        let mut backend = LibEphemerisBackend::with_default_leb_file_in(
            Some(image.to_str().unwrap()),
            Some("auto"),
            scratch.0.clone(),
        )
        .unwrap();
        assert!(backend.runtime.is_none());
        let expected = backend.raw_position_context().unwrap();
        assert_eq!(
            expected.jpl_data_dir(),
            Some(&scratch.0.join(".libephemeris"))
        );
        assert!(expected.horizons_client().is_none());
        backend.set_topo(12.0, 42.0, 100.0);
        backend.set_sid_mode(1, 0.0, 0.0);
        let configured = backend.raw_position_context().unwrap();
        assert_ne!(configured.observer(), expected.observer());
        assert_ne!(configured.sidereal(), expected.sidereal());

        backend.prepare_shared_configuration().unwrap();
        let retained = Arc::clone(backend.runtime.as_ref().unwrap());
        let actual = retained.effective_context().unwrap();
        assert_eq!(actual.jpl_data_dir(), expected.jpl_data_dir());
        assert_eq!(actual.mode(), expected.mode());
        assert_eq!(actual.tier(), expected.tier());
        assert_eq!(
            actual.network_policy_override(),
            expected.network_policy_override()
        );
        assert!(actual.horizons_client().is_none());
        assert_eq!(actual.leb_files().len(), expected.leb_files().len());
        for (actual, expected) in actual.leb_files().iter().zip(expected.leb_files()) {
            // Both handles must own the same image. An indexed one retains no
            // bytes to compare, so its shared coefficient cache proves it.
            match (actual.bytes(), expected.bytes()) {
                (Ok(actual), Ok(expected)) => assert_eq!(actual.as_ptr(), expected.as_ptr()),
                (Err(_), Err(_)) => {}
                _ => panic!("one handle retains bytes and the other does not"),
            }
            let (_, original_limit) = expected.chunk_cache_memory().unwrap();
            actual.set_chunk_cache_byte_budget(12_345).unwrap();
            assert_eq!(expected.chunk_cache_memory().unwrap().1, 12_345);
            actual.set_chunk_cache_byte_budget(original_limit).unwrap();
        }
        // Raw overrides belong to each request, never to the promoted owner.
        assert_eq!(actual.observer(), expected.observer());
        assert_eq!(actual.sidereal(), expected.sidereal());
        backend.use_request_topo();
        backend.clear_sid_mode();
        let cleared = backend
            .configure_context(retained.effective_context().unwrap(), None)
            .unwrap();
        assert_eq!(cleared.observer(), expected.observer());
        assert_eq!(cleared.sidereal(), expected.sidereal());
        assert!(cleared.horizons_client().is_none());
        backend.prepare_shared_configuration().unwrap();
        assert!(Arc::ptr_eq(backend.runtime.as_ref().unwrap(), &retained));
    }

    #[test]
    fn native_configuration_and_clock_do_not_require_a_coefficient_file() {
        let missing = std::env::temp_dir().join(format!(
            "kerykeion-native-missing-{}/base_core.leb2",
            std::process::id(),
        ));
        let sources = sources(missing.clone());
        let native = Runtime::with_sources(sources.clone());
        native.set_calc_mode(Some("leb")).unwrap();
        let mut backend = LibEphemerisBackend::with_native_sources(sources, "leb").unwrap();
        let directory = missing.parent().unwrap().to_path_buf();
        native.set_ephe_path(Some(directory.clone()));
        backend.set_ephe_path(Some(directory)).unwrap();

        // A missing data image must not turn import/configuration or a scalar
        // clock query into an image read. The first data operation owns that error.
        let day = 2_451_545.0;
        let expected_clock =
            libephemeris_core::native::Session::from_context(native.effective_context().unwrap())
                .deltat(day)
                .unwrap();
        assert_eq!(
            backend.delta_t_days(day).unwrap().to_bits(),
            expected_clock.to_bits()
        );
        assert!(backend.data_identity().data_path.is_none());
        let expected = native.session().unwrap_err();
        let actual = backend
            .calc_ut_raw(day, SUN, FLG_SWIEPH | FLG_SPEED)
            .unwrap_err();
        assert_eq!(
            actual.to_string(),
            native_configuration_error(expected).to_string()
        );

        backend.close();
        backend.reopen().unwrap();
        assert_eq!(
            backend.delta_t_days(day).unwrap().to_bits(),
            expected_clock.to_bits()
        );
        assert!(
            backend
                .calc_ut_raw(day, SUN, FLG_SWIEPH | FLG_SPEED)
                .is_err()
        );
        assert!(backend.data_identity().data_path.is_none());
    }

    #[test]
    fn runtime_tropical_houses_match_sdk_without_planetary_image() {
        use crate::backend::session::configuration::PositionConfiguration;
        use libephemeris_core::constants::FLG_SIDEREAL;

        fn words(values: &[f64]) -> Vec<u64> {
            values.iter().copied().map(f64::to_bits).collect()
        }

        let scratch = Scratch::new();
        let missing = scratch.0.join("missing.leb2");
        let sources = sources(missing.clone());
        let native = Runtime::with_sources(sources.clone());
        native.set_calc_mode(Some("leb")).unwrap();
        let mut backend = LibEphemerisBackend::with_native_sources(sources, "leb").unwrap();
        let (day, latitude, longitude) = (2_461_041.5, 51.5074, -0.1278);
        let configuration = PositionConfiguration {
            flags: Some(0),
            zodiac: None,
            perspective: None,
            sidereal: None,
            observer: None,
        };

        for system in ['P', 'G', 'g'] {
            let session = native.house_session(system, 0).unwrap();
            let selector = system as u8;
            let expected = session
                .public_houses(day, latitude, longitude, system, 0)
                .unwrap();
            let actual = backend
                .facade_houses(day, latitude, longitude, selector, 0, &configuration)
                .unwrap();
            assert_eq!(words(&actual.0), words(&expected.0));
            assert_eq!(words(&actual.1), words(&expected.1));
            let expected = session
                .public_houses_ex(day, latitude, longitude, system, 0)
                .unwrap();
            let actual = backend
                .facade_houses_ex(day, latitude, longitude, selector, 0, &configuration)
                .unwrap();
            assert_eq!(words(&actual.0), words(&expected.0));
            assert_eq!(words(&actual.1), words(&expected.1));
            let expected = session
                .public_houses_ex2(day, latitude, longitude, system, 0)
                .unwrap();
            let actual = backend
                .facade_houses_ex2(day, latitude, longitude, selector, 0, &configuration)
                .unwrap();
            assert_eq!(words(&actual.0), words(&expected.0));
            assert_eq!(words(&actual.1), words(&expected.1));
            assert_eq!(words(&actual.2), words(&expected.2));
            assert_eq!(words(&actual.3), words(&expected.3));
        }

        let acquisition_error = native.session().unwrap_err().to_string();
        for (system, flags) in [('I', 0), ('P', FLG_SIDEREAL)] {
            let actual = backend
                .facade_houses_ex2(
                    day,
                    latitude,
                    longitude,
                    system as u8,
                    flags,
                    &configuration,
                )
                .unwrap_err();
            assert_eq!(
                actual.to_string(),
                native_configuration_error(native.house_session(system, flags).unwrap_err())
                    .to_string()
            );
        }
        let error = backend
            .calc_ut_raw(day, SUN, FLG_SWIEPH | FLG_SPEED)
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            KerykeionError::BackendFailure(acquisition_error).to_string()
        );
        assert!(backend.retained_images().is_empty());
        assert!(!missing.exists());
    }

    #[test]
    fn native_modes_and_filename_configuration_stay_lazy_across_reopen() {
        let missing = std::env::temp_dir().join(format!(
            "kerykeion-native-mode-missing-{}/base_core.leb2",
            std::process::id(),
        ));
        for mode in ["leb", "auto", "skyfield", "horizons"] {
            let sources = sources(missing.clone());
            let native = Runtime::with_sources(sources.clone());
            native.set_calc_mode(Some(mode)).unwrap();
            native.set_ephemeris_file("intentionally-unopened.bsp");
            let mut backend = LibEphemerisBackend::with_native_sources(sources, mode).unwrap();
            backend
                .set_ephemeris_file("intentionally-unopened.bsp")
                .unwrap();
            backend.close();
            native.close();
            backend.reopen().unwrap();
            let expected = native.effective_context().unwrap();
            let actual = backend.configured_runtime_context().unwrap().unwrap();
            assert_eq!(actual.mode(), expected.mode());
            assert_eq!(actual.tier(), expected.tier());
            assert_eq!(
                actual.ephemeris_file_override(),
                expected.ephemeris_file_override()
            );
            assert!(backend.data_identity().data_path.is_none());
            assert!(backend.delta_t_days(2_451_545.0).is_ok());
        }
    }

    #[test]
    fn native_mode_setter_preserves_errors_metadata_and_reopen_configuration() {
        let missing = std::env::temp_dir().join(format!(
            "kerykeion-native-set-mode-missing-{}/base_core.leb2",
            std::process::id(),
        ));
        let sources = sources(missing);
        let native = Runtime::with_sources(sources.clone());
        native.set_calc_mode(Some("leb")).unwrap();
        native.set_ephemeris_file("intentionally-unopened-mode.bsp");
        let mut backend = LibEphemerisBackend::with_native_sources(sources, "leb").unwrap();
        backend
            .set_ephemeris_file("intentionally-unopened-mode.bsp")
            .unwrap();

        for mode in [
            Some(" AUTO "),
            Some("horizons"),
            Some("\u{2003}SkyFIELD\u{2003}"),
            Some("leb"),
            None,
        ] {
            backend.set_sid_mode(1, 0.0, 0.0);
            backend.set_topo(12.0, 42.0, 100.0);
            let sidereal = backend.raw_sidereal;
            let observer = backend.raw_topo;
            native.set_calc_mode(mode).unwrap();
            backend.set_calc_mode(mode).unwrap();
            assert_eq!(backend.raw_sidereal, sidereal);
            assert_eq!(backend.raw_topo, observer);

            let expected = native.effective_context().unwrap();
            let name = expected.calc_mode_name();
            assert_eq!(backend.calculation_mode().unwrap(), name);
            assert_eq!(backend.lifecycle.requested_mode().as_str(), name);
            let CalculationModeStatus::LibEphemeris {
                mode,
                network_policy,
                ..
            } = backend.diagnostics().mode
            else {
                panic!("native mode metadata lost its selected engine");
            };
            assert_eq!(mode.as_str(), name);
            assert_eq!(network_policy, "sealed");
            assert!(backend.retained_images().is_empty());
            assert!(backend.data_identity().data_path.is_none());

            let native_error = native.set_calc_mode(Some("not-a-provider")).unwrap_err();
            let error = backend.set_calc_mode(Some("not-a-provider")).unwrap_err();
            assert_eq!(
                error.kind(),
                crate::foundation::error::ErrorKind::InvalidValue
            );
            assert_eq!(error.to_string(), native_error.to_string());
            assert_eq!(backend.calculation_mode().unwrap(), name);
            assert_eq!(backend.lifecycle.requested_mode().as_str(), name);

            native.close();
            backend.close();
            assert_eq!(backend.calculation_mode().unwrap(), name);
            backend.reopen().unwrap();
            let actual = backend.configured_runtime_context().unwrap().unwrap();
            let expected = native.effective_context().unwrap();
            assert_eq!(actual.mode(), expected.mode());
            assert_eq!(
                actual.ephemeris_file_override(),
                expected.ephemeris_file_override()
            );
            assert_eq!(
                actual.effective_network_policy(),
                expected.effective_network_policy()
            );
            let CalculationModeStatus::LibEphemeris {
                mode,
                network_policy,
                ..
            } = backend.diagnostics().mode
            else {
                panic!("reopened native metadata lost its selected engine");
            };
            assert_eq!(mode.as_str(), name);
            assert_eq!(network_policy, "sealed");
        }
    }

    /// A rejected provider must not replace the previously selected sealed mode.
    #[test]
    fn analytical_mode_is_rejected_before_changing_the_runtime() {
        let sources = ConfigurationSources::load(
            BTreeMap::from([("LIBEPHEMERIS_MODE".into(), "analytical".into())]),
            None,
            None,
        );
        let mut backend = LibEphemerisBackend::with_native_sources(sources, "leb").unwrap();
        for mode in [Some(" Analytical "), None] {
            let error = backend.set_calc_mode(mode).unwrap_err();
            assert_eq!(
                error.kind(),
                crate::foundation::error::ErrorKind::InvalidValue
            );
            assert!(error.to_string().contains("analytical"));
            assert_eq!(backend.calculation_mode().unwrap(), "leb");
            assert_eq!(backend.lifecycle.requested_mode(), LebCalculationMode::Leb);
        }
    }

    #[test]
    fn clearing_mode_override_uses_captured_native_sources_and_defers_their_errors() {
        for configured in ["horizons", "invalid-captured-provider"] {
            let sources = ConfigurationSources::load(
                BTreeMap::from([
                    ("LIBEPHEMERIS_MODE".into(), configured.into()),
                    ("LIBEPHEMERIS_NETWORK_POLICY".into(), "sealed".into()),
                    ("LIBEPHEMERIS_IERS_DELTA_T".into(), "false".into()),
                ]),
                None,
                None,
            );
            let native = Runtime::with_sources(sources.clone());
            native.set_calc_mode(Some("leb")).unwrap();
            let mut backend = LibEphemerisBackend::with_native_sources(sources, "leb").unwrap();
            native.set_calc_mode(None).unwrap();
            backend.set_calc_mode(None).unwrap();
            match native.effective_context() {
                Ok(expected) => {
                    assert_eq!(
                        backend.calculation_mode().unwrap(),
                        expected.calc_mode_name()
                    );
                    assert_eq!(
                        backend.lifecycle.requested_mode().as_str(),
                        expected.calc_mode_name()
                    );
                }
                Err(expected) => {
                    let error = backend.calculation_mode().unwrap_err();
                    assert_eq!(
                        error.kind(),
                        crate::foundation::error::ErrorKind::InvalidValue
                    );
                    assert_eq!(error.to_string(), expected.to_string());
                }
            }
            assert!(backend.retained_images().is_empty());
        }
    }

    #[test]
    fn explicit_image_reopen_preserves_the_native_mode_and_configuration() {
        let Some(path) = external_test_data::base_core() else {
            return;
        };
        for mode in ["auto", "skyfield", "horizons"] {
            let mut backend = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
            let native = Runtime::from_context(backend.base_context().unwrap());
            native.set_calc_mode(Some(mode)).unwrap();
            native.set_ephemeris_file("intentionally-unopened-explicit-mode.bsp");
            backend.set_calc_mode(Some(mode)).unwrap();
            backend
                .set_ephemeris_file("intentionally-unopened-explicit-mode.bsp")
                .unwrap();
            let label = backend.label().to_owned();
            native.close();
            backend.close();
            backend.reopen().unwrap();
            let actual = backend.configured_runtime_context().unwrap().unwrap();
            let mut expected = native
                .effective_context()
                .unwrap()
                .with_tier(libephemeris_core::context::Tier::Base);
            expected.attach_leb_file(libephemeris_core::leb::LebFile::open(&path).unwrap());
            assert_eq!(backend.label(), label);
            assert_eq!(
                backend.calculation_mode().unwrap(),
                expected.calc_mode_name()
            );
            assert_eq!(
                backend.lifecycle.requested_mode().as_str(),
                expected.calc_mode_name()
            );
            assert_eq!(actual.mode(), expected.mode());
            assert_eq!(actual.tier(), expected.tier());
            assert_eq!(
                actual.network_policy_override(),
                expected.network_policy_override()
            );
            assert_eq!(
                actual.ephemeris_file_override(),
                expected.ephemeris_file_override()
            );
            assert_eq!(
                actual
                    .leb_files()
                    .iter()
                    .map(|image| image.path())
                    .collect::<Vec<_>>(),
                expected
                    .leb_files()
                    .iter()
                    .map(|image| image.path())
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn runtime_skyfield_tt_retains_the_sdk_opened_main_and_retires_it_on_path_edit() {
        let Some(kernel) = external_test_data::file("de440.bsp") else {
            return;
        };
        let root = kernel
            .parent()
            .expect("the SPK has a data directory")
            .to_path_buf();
        assert_eq!(std::fs::metadata(&kernel).unwrap().len(), 119_799_808);
        let environment = BTreeMap::from([
            (
                "LIBEPHEMERIS_DATA_DIR".to_owned(),
                root.to_string_lossy().into_owned(),
            ),
            ("LIBEPHEMERIS_PRECISION".to_owned(), "medium".to_owned()),
            (
                "LIBEPHEMERIS_NETWORK_POLICY".to_owned(),
                "sealed".to_owned(),
            ),
        ]);
        let sources = ConfigurationSources::load(environment, None, None);
        let mut backend = LibEphemerisBackend::with_native_sources(sources, "skyfield").unwrap();
        let context = backend.raw_position_context().unwrap();
        let native = libephemeris_core::native::SessionBuilder::from_context(context)
            .build()
            .unwrap();
        let day = 2_451_545.0;
        let flags = FLG_SWIEPH | FLG_SPEED;
        let direct = native.calc(day, SUN, flags).unwrap();
        assert!(backend.data_identity().data_path.is_none());
        let (words, returned_flags) = backend.calc_tt_raw(day, SUN, flags).unwrap();
        assert!(words.map(f64::to_bits) == direct.values.map(f64::to_bits));
        assert_eq!(returned_flags, direct.returned_flags);
        assert_eq!(
            backend.data_identity().data_path.as_deref(),
            kernel.to_str()
        );
        backend.set_ephe_path(Some(root)).unwrap();
        assert!(backend.data_identity().data_path.is_none());
        let (words, returned_flags) = backend.calc_tt_raw(day, SUN, flags).unwrap();
        assert!(words.map(f64::to_bits) == direct.values.map(f64::to_bits));
        assert_eq!(returned_flags, direct.returned_flags);
        assert_eq!(
            backend.data_identity().data_path.as_deref(),
            kernel.to_str()
        );
    }

    #[test]
    fn native_runtime_positions_and_reopen_keep_the_selected_configuration() {
        let Some(path) = external_test_data::base_core() else {
            return;
        };
        let sources = sources(path.clone());
        let native = Runtime::with_sources(sources.clone());
        native.set_calc_mode(Some("leb")).unwrap();
        let mut backend = LibEphemerisBackend::with_native_sources(sources, "leb").unwrap();
        let day = 2_451_545.0;
        let flags = FLG_SWIEPH | FLG_SPEED;
        let expected = native.calc_ut(day, SUN, flags).unwrap();
        let expected_context = native.effective_context().unwrap();
        for reopen in [false, true] {
            if reopen {
                backend.close();
                backend.reopen().unwrap();
            }
            let crate::backend::libephemeris::lifecycle::LebSourceSelection::NativeRuntime {
                sources,
                mode,
            } = backend.lifecycle.source()
            else {
                panic!("native discovery must retain the original setup");
            };
            assert_eq!(mode, "leb");
            assert_eq!(sources.environment("LIBEPHEMERIS_LEB"), path.to_str());
            assert_eq!(sources.environment("LIBEPHEMERIS_PRECISION"), Some("base"));
            assert_eq!(
                sources.environment("LIBEPHEMERIS_NETWORK_POLICY"),
                Some("sealed")
            );
            assert_eq!(
                sources.environment("LIBEPHEMERIS_IERS_DELTA_T"),
                Some("false")
            );
            let actual_context = backend.configured_runtime_context().unwrap().unwrap();
            assert_eq!(actual_context.mode(), expected_context.mode());
            assert_eq!(actual_context.tier(), expected_context.tier());
            assert_eq!(
                actual_context.effective_network_policy(),
                expected_context.effective_network_policy()
            );
            let (values, returned_flags) = backend.calc_ut_raw(day, SUN, flags).unwrap();
            assert!(
                values.map(f64::to_bits) == expected.values.map(f64::to_bits),
                "native Runtime transport changed the position words"
            );
            assert_eq!(returned_flags, expected.returned_flags);
            assert_eq!(
                backend.data_identity().data_path.as_deref(),
                Some(native.leb_reader().unwrap().unwrap().path())
            );
        }
    }
}
