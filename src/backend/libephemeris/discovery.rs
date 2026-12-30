//! Source-precedence environment/TOML/default dataset discovery.
//!
//! This is the binding layer the producer points at: the engine crate owns
//! the pure precedence helpers and key names, while reading the process
//! environment or TOML files belongs here, never to the engine.
//!
//! Tier precedence mirrors the release `resolve_tier` contract exactly by
//! calling it: programmatic (explicit constructor tier) wins, then the
//! `LIBEPHEMERIS_PRECISION` environment value (ASCII case/whitespace
//! normalized, silently skipped when unknown or blank), then the TOML
//! `precision` key (same normalization, same silent skip), then the
//! `medium` default. Unknown spellings never fail here; only an explicit
//! tier outside `base`/`medium`/`extended` is a loud configuration error,
//! like the source `set_precision_tier`.
//!
//! Directory precedence mirrors the producer binary's `resolve_data_dir`
//! convention (`src/bin/libephemeris.rs` at the consumed pin): explicit
//! directory wins, then `LIBEPHEMERIS_DATA_DIR` (whose `leb` subdirectory
//! must exist, after the `local_leb_dir` helper convention), then
//! `~/.libephemeris/leb`. There is no further fallback: inventing another
//! search path would hide a provisioning error.
//!
//! The TOML input is a minimal documented subset, not a general TOML
//! parser: only a top-level `precision = "<tier>"` string entry (single or
//! double quotes, `#` comments, tightening whitespace) before any
//! `[table]` header is honored. A missing file leg (no explicit path and
//! no `KERYKEION_LEB_CONFIG`) means no TOML leg; an explicitly configured
//! but unreadable file is a hard I/O failure. A present file without a
//! usable key contributes nothing, like the source silent skip.
//!
//! The `KERYKEION_LEB_CONFIG` variable naming the TOML file is an
//! adapter-owned convention: the source defines the `precision` key name
//! (reused here through the public `TIER_TOML_KEY`), but no config-file
//! location. `KERYKEION_LEB_FILE` overrides retain their separate explicit-file
//! constructor. Discovery admits `leb`/`auto` through directory groups and
//! explicit `skyfield` through the local tier SPK registry. Skyfield resolves
//! the same explicit/data/HOME root without appending `leb`; missing/corrupt
//! kernels fail before owner publication. Its Source Auto network policy is
//! retained. Explicit Horizons owns a remote client/cache at that same root,
//! with an optional local SPK for the native public fallback. Missing fallback
//! files do not block remote setup. Raw Auto positions retain the same captured
//! local root for an eligible completed-fast miss, without opening its SPK at
//! setup or on a hit. Auto absent-local/remote acquisition remains unavailable.
//! [`LibEphemerisBackend::with_discovered_cumulative_setup`] applies the
//! same precedence with the resolved tier as the cumulative active tier.

use std::path::{Path, PathBuf};

use crate::foundation::error::{KerykeionError, Result};
use libephemeris_core::context::{TIER_ENV_VAR, TIER_TOML_KEY};

use super::{
    DEFAULT_LEB_DIR, DEFAULT_LEB_FILE, LEB_MODE_ENV, LebValidationPolicy, LibEphemerisBackend,
    StorageMode, dirs_home,
};
use crate::backend::libephemeris::lifecycle::{
    LebLifecycle, LebSourceSelection, cumulative_group_paths, resolve_discovered_tier_and_directory,
};
use crate::backend::libephemeris::metadata::{validate_bound_mode, validate_setup_mode};

/// Environment variable naming an optional TOML file with source keys.
///
/// Adapter-owned convention (the source defines key names, not file
/// locations). An empty value behaves as unset. An explicit
/// [`LebDiscoveryOptions::toml_file`] wins over this variable.
pub const LEB_CONFIG_ENV: &str = "KERYKEION_LEB_CONFIG";

/// Environment variable overriding the LEB data root.
///
/// Mirrors the producer binary convention: the `leb` subdirectory of this
/// root is used when it exists. An empty value behaves as unset.
pub const LEB_DATA_DIR_ENV: &str = "LIBEPHEMERIS_DATA_DIR";

pub(super) fn setup_data_root(
    environment: Option<&str>,
    configured: Option<&PathBuf>,
) -> Result<Option<String>> {
    use crate::backend::session::configuration::CanonicalSetup;
    CanonicalSetup {
        data_directory: configured.map(|path| path.to_string_lossy().into_owned()),
        ..CanonicalSetup::default()
    }
    .data_directory(environment)
    .map_err(|error| {
        KerykeionError::from_io(
            configured.map_or_else(String::new, |path| path.display().to_string()),
            error.to_string(),
            error,
        )
    })
}

/// Explicit source-precedence discovery setup.
///
/// Every field is optional. `tier` is the programmatic override with the
/// exact `base`/`medium`/`extended` grammar (anything else is a loud
/// configuration error). `directory` is the explicit data root.
/// `toml_file` is an explicit TOML file contributing the `precision` key;
/// when absent, the environment's config file is consulted instead.
#[derive(Debug, Clone, Default)]
pub struct LebDiscoveryOptions {
    /// Programmatic precision tier (`base`, `medium` or `extended`).
    pub tier: Option<String>,
    /// Explicit data root holding the `leb` group containers.
    pub directory: Option<PathBuf>,
    /// Explicit TOML file holding source keys such as `precision`.
    pub toml_file: Option<PathBuf>,
}

/// Process-environment legs for discovery, read once and injected.
///
/// `None` behaves exactly like an unset/empty variable. Splitting the
/// process read ([`LebDiscoveryEnv::from_process`]) from the resolution
/// keeps the precedence pure, parallel-test safe and embedder-friendly:
/// hosts pass their own values without touching the process environment.
#[derive(Debug, Clone, Default)]
pub struct LebDiscoveryEnv {
    /// `LIBEPHEMERIS_PRECISION` value (tier precedence leg).
    pub precision: Option<String>,
    /// `LIBEPHEMERIS_DATA_DIR` value (data-root leg).
    pub data_dir: Option<String>,
    /// `KERYKEION_LEB_CONFIG` value (TOML file leg).
    pub config_file: Option<PathBuf>,
    /// `KERYKEION_LEB_MODE` value (calculation-mode guard leg).
    pub mode: Option<String>,
    /// `HOME` value (default-directory leg).
    pub home: Option<PathBuf>,
}

mod canonical_precision;

impl LebDiscoveryEnv {
    /// Normalize the setup data-root environment through the existing OS path service.
    ///
    /// An invalid host path or working directory returns an I/O error.
    pub fn normalize_setup_data_root(&mut self) -> Result<()> {
        self.data_dir = setup_data_root(self.data_dir.as_deref(), None)?;
        Ok(())
    }

    /// Process setup rejects invalid encoding in the mode setting before any I/O.
    fn for_process_setup() -> Result<Self> {
        let mut env = Self::from_process();
        env.mode = match std::env::var(LEB_MODE_ENV) {
            Ok(value) => Some(value),
            Err(std::env::VarError::NotPresent) => None,
            Err(std::env::VarError::NotUnicode(_)) => {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "{LEB_MODE_ENV} must be Unicode text"
                )));
            }
        };
        Ok(env)
    }

    /// Read every discovery leg from the process environment.
    ///
    /// Empty values behave as unset. Non-Unicode values behave as unset
    /// for path/precision legs; a non-Unicode mode is a loud
    /// configuration error downstream, like an explicit bad setting.
    pub fn from_process() -> Self {
        Self {
            precision: std::env::var(TIER_ENV_VAR).ok(),
            data_dir: std::env::var(LEB_DATA_DIR_ENV).ok(),
            config_file: std::env::var(LEB_CONFIG_ENV).ok().map(PathBuf::from),
            mode: std::env::var(LEB_MODE_ENV).ok(),
            home: std::env::var("HOME").ok().map(PathBuf::from),
        }
    }
}

/// Read the TOML `precision` leg from `path`.
///
/// Returns `None` when the file holds no usable top-level `precision`
/// string entry (missing key, non-string value, or table-scoped only),
/// which the tier precedence silently skips like the source does.
/// A minimal documented subset is supported: `precision = "base"` with
/// single or double quotes, optional whitespace and `#` comments, before
/// any `[table]` header. A `#` always starts a comment in this subset
/// (values containing `#` are not supported and read truncated).
///
/// # Errors
///
/// Returns [`KerykeionError::IoError`] when the file cannot be read.
pub fn read_toml_precision(path: &std::path::Path) -> Result<Option<String>> {
    let label = path.to_string_lossy().into_owned();
    let text = std::fs::read_to_string(path).map_err(|e| {
        KerykeionError::from_io(label, format!("cannot read LEB TOML configuration: {e}"), e)
    })?;
    Ok(extract_toml_precision(&text))
}

/// Extract the top-level `precision` string from TOML `text`.
///
/// Pure helper behind [`read_toml_precision`]: line-oriented, only the
/// first top-level `precision = "<tier>"` entry before any `[table]`
/// header counts. See the module docs for the exact supported subset.
fn extract_toml_precision(text: &str) -> Option<String> {
    let mut in_table = false;
    for line in text.lines() {
        let mut line = line.trim();
        if line.is_empty() {
            continue;
        }
        // A `#` starts a comment in this minimal subset.
        if let Some(hash) = line.find('#') {
            line = line[..hash].trim();
        }
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            in_table = true;
            continue;
        }
        if in_table {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != TIER_TOML_KEY {
            continue;
        }
        let value = value.trim();
        // Quoted string (source key values are strings).
        if value.len() >= 2
            && ((value.starts_with('"') && value.ends_with('"'))
                || (value.starts_with('\'') && value.ends_with('\'')))
        {
            return Some(value[1..value.len() - 1].to_owned());
        }
        // Bare token: unknown spellings are skipped downstream by
        // `resolve_tier`, exactly like unknown env/TOML values upstream.
        if !value.is_empty() {
            return Some(value.to_owned());
        }
        return None;
    }
    None
}

/// Resolve the TOML `precision` leg: explicit file wins, then
/// `KERYKEION_LEB_CONFIG`. No configured file means no TOML leg.
///
/// # Errors
///
/// Returns [`KerykeionError::IoError`] when a configured file cannot be
/// read. Unset/empty configuration is not an error.
pub(super) fn toml_precision_leg(
    explicit: Option<&std::path::Path>,
    env: Option<&std::path::Path>,
) -> Result<Option<String>> {
    let Some(path) = explicit.or(env) else {
        return Ok(None);
    };
    if path.as_os_str().is_empty() {
        return Ok(None);
    }
    read_toml_precision(path)
}

/// Resolve the data directory: explicit wins, then
/// `LIBEPHEMERIS_DATA_DIR/leb`, then `~/.libephemeris/leb`.
///
/// Every candidate must be an existing directory. An invalid explicit path
/// refuses immediately; only a missing environment candidate falls through
/// to the home leg. There is no further fallback.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] when no candidate is
/// a directory, listing every candidate tried. An explicit path that is
/// not a directory fails the same way without consulting later legs.
pub fn discovered_leb_directory_with(
    explicit: Option<PathBuf>,
    data_dir_env: Option<&str>,
    home: Option<PathBuf>,
) -> Result<PathBuf> {
    let mut tried = Vec::new();
    if let Some(dir) = explicit {
        if dir.is_dir() {
            return Ok(dir);
        }
        return Err(KerykeionError::InvalidConfiguration(format!(
            "libephemeris backend: explicit LEB data directory {} is not a directory",
            dir.display()
        )));
    }
    if let Some(root) = data_dir_env.filter(|root| !root.is_empty()) {
        let candidate = PathBuf::from(root).join("leb");
        tried.push(candidate.to_string_lossy().into_owned());
        if candidate.is_dir() {
            return Ok(candidate);
        }
    }
    let mut default = home.unwrap_or_else(dirs_home);
    default.push(DEFAULT_LEB_DIR);
    tried.push(default.to_string_lossy().into_owned());
    if default.is_dir() {
        return Ok(default);
    }
    Err(KerykeionError::InvalidConfiguration(format!(
        "libephemeris backend: no LEB data directory found (tried {}); set {LEB_DATA_DIR_ENV} or install ~/.libephemeris/leb",
        tried.join(", ")
    )))
}

/// Resolve the data directory from the process environment.
///
/// Explicit wins, then `LIBEPHEMERIS_DATA_DIR/leb`, then
/// `~/.libephemeris/leb`; see [`discovered_leb_directory_with`] for the
/// injected-leg form.
///
/// # Errors
///
/// Same as [`discovered_leb_directory_with`].
pub fn discovered_leb_directory(explicit: Option<PathBuf>) -> Result<PathBuf> {
    let env = LebDiscoveryEnv::from_process();
    discovered_leb_directory_with(explicit, env.data_dir.as_deref(), env.home)
}

/// Resolve the default single-file path: an explicit `KERYKEION_LEB_FILE`
/// leg wins when non-empty after trimming, else
/// `home/.libephemeris/leb/base_core.leb2`.
///
/// Pure path construction: the file is selected, never opened, read or
/// verified here — that stays in [`LibEphemerisBackend::with_leb_file`].
/// `KERYKEION_LEB_FILE` is an adapter-owned convention (absent from the
/// pinned 6.0.3 source, which defines only `KERYKEION_LEB_MODE` there);
/// an unset, empty or whitespace-only leg behaves as absent. A non-Unicode
/// process value cannot travel in `Option<&str>`; the process wrapper
/// treats it as unset, like a missing variable.
pub fn resolve_default_leb_path(file_env: Option<&str>, home: &Path) -> PathBuf {
    if let Some(path) = file_env.map(str::trim).filter(|path| !path.is_empty()) {
        return PathBuf::from(path);
    }
    let mut default = home.to_owned();
    default.push(DEFAULT_LEB_DIR);
    default.push(DEFAULT_LEB_FILE);
    default
}

impl LibEphemerisBackend {
    /// Bind an explicit file or preserve lazy native discovery with injected legs.
    ///
    /// `file` and `mode` replace the adapter environment values; `home` supplies
    /// native user-configuration discovery. Without a nonempty file, the SDK
    /// captures `LIBEPHEMERIS_*` and project/user settings once and owns tier,
    /// cumulative file and bundled-data selection. No default path is invented.
    /// Mode admission precedes image acquisition. Explicit files retain their
    /// existing read/validation errors; native discovery remains lazy. The
    /// process value of `LIBEPHEMERIS_LEB_READER` still selects the file reader.
    ///
    /// # Errors
    ///
    /// Same as [`Self::with_default_leb_file`].
    ///
    /// ```no_run
    /// use std::path::PathBuf;
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// // Real local LEB distribution required; exercised by integration tests.
    /// let backend = LibEphemerisBackend::with_default_leb_file_in(
    ///     None, None, PathBuf::from("/root"),
    /// )?;
    /// # Ok::<(), kerykeion_core::foundation::error::KerykeionError>(())
    /// ```
    pub fn with_default_leb_file_in(
        file: Option<&str>,
        mode: Option<&str>,
        home: PathBuf,
    ) -> Result<Self> {
        Self::with_default_leb_file_in_storage(file, mode, home, StorageMode::selected())
    }

    /// Default-path and mode resolution is independent of storage admission.
    pub(super) fn with_default_leb_file_in_storage(
        file: Option<&str>,
        mode: Option<&str>,
        home: PathBuf,
        storage: StorageMode,
    ) -> Result<Self> {
        if file.map(str::trim).is_none_or(str::is_empty) {
            let configuration = super::CapturedNativeConfiguration::capture(home, mode)?;
            if matches!(storage, StorageMode::ImmutableMapped) {
                return Err(KerykeionError::InvalidConfiguration(
                    "native discovery owns its storage; mapped binding requires an explicit file"
                        .into(),
                ));
            }
            return configuration.open();
        }
        let requested = validate_bound_mode(mode)?;
        let path = resolve_default_leb_path(file, &home);
        let mut backend =
            Self::with_leb_file_storage(path.clone(), LebValidationPolicy::Compatible, storage)?;
        // Record the requested mode (`leb` or `auto`) so serving,
        // diagnostics and reopen replay the request instead of the
        // constructor default; the source stays the explicit file leg.
        backend.lifecycle = LebLifecycle::bound(
            requested,
            LebSourceSelection::File(path),
            backend.label.clone(),
        );
        if requested == crate::backend::diagnostics::LebCalculationMode::Auto {
            backend
                .lifecycle
                .set_auto_local_directory(Some(home.join(".libephemeris")));
        }
        Ok(backend)
    }

    /// Bind one precision tier through source-precedence discovery.
    ///
    /// Tier follows programmatic > `LIBEPHEMERIS_PRECISION` > TOML
    /// `precision` > `medium` via the public producer `resolve_tier`;
    /// the directory follows explicit > `LIBEPHEMERIS_DATA_DIR/leb` >
    /// `~/.libephemeris/leb`. The bound groups, compatible structure checks,
    /// per-call sealed contexts and error taxonomy are exactly the
    /// [`Self::with_leb_directory`] behavior over the resolved pair.
    /// `KERYKEION_LEB_MODE` admits `leb` and `auto` (auto serves its Leb
    /// leg through the bound tier). Explicit `skyfield` uses the same tier
    /// resolver and binds its producer-named SPK from the explicit/data/HOME
    /// root, without the LEB subdirectory. Explicit Horizons owns a native
    /// client/cache and admits that local SPK only when present for the public
    /// fallback. Construction downloads nothing and substitutes no provider.
    /// `KERYKEION_LEB_FILE` is deliberately not consulted here: that
    /// single-file override belongs to [`Self::with_default_leb_file`].
    ///
    /// # Errors
    ///
    /// Invalid explicit tier, unreadable configured TOML file, missing
    /// data directory, or missing/corrupt group containers fail; unknown
    /// env/TOML tier spellings fall through to the default instead of failing.
    ///
    /// ```no_run
    /// use kerykeion_core::backend::libephemeris::{LebDiscoveryOptions, LibEphemerisBackend};
    /// // Real local LEB distribution required; exercised by integration tests.
    /// let backend = LibEphemerisBackend::with_discovered_setup(LebDiscoveryOptions::default())?;
    /// # Ok::<(), kerykeion_core::foundation::error::KerykeionError>(())
    /// ```
    pub fn with_discovered_setup(options: LebDiscoveryOptions) -> Result<Self> {
        Self::with_discovered_setup_with_validation(options, LebValidationPolicy::Compatible)
    }

    /// Process-environment discovery with explicit admission policy; same
    /// precedence/errors as [`Self::with_discovered_setup`], plus strict
    /// snapshot errors for every required container.
    pub fn with_discovered_setup_with_validation(
        options: LebDiscoveryOptions,
        validation: LebValidationPolicy,
    ) -> Result<Self> {
        let env = LebDiscoveryEnv::for_process_setup()?;
        Self::with_discovered_setup_in_storage(options, &env, validation, StorageMode::selected())
    }

    /// Bind one precision tier with explicitly injected environment legs.
    ///
    /// Same precedence and behavior as [`Self::with_discovered_setup`],
    /// but every process-environment leg comes from `env` instead of the
    /// live process: hosts embed their own values without touching global
    /// state, and tests exercise precedence without mutating it. A
    /// non-Unicode mode cannot travel in `env` (it is `Option<String>`);
    /// represent that deployment failure with an explicit bad mode value.
    ///
    /// # Errors
    ///
    /// Same as [`Self::with_discovered_setup`].
    ///
    /// ```no_run
    /// use kerykeion_core::backend::libephemeris::{LebDiscoveryEnv, LebDiscoveryOptions, LibEphemerisBackend};
    /// // Real local LEB distribution required; exercised by integration tests.
    /// let env = LebDiscoveryEnv { precision: Some("base".to_owned()), ..LebDiscoveryEnv::default() };
    /// let backend = LibEphemerisBackend::with_discovered_setup_in(LebDiscoveryOptions::default(), &env)?;
    /// # Ok::<(), kerykeion_core::foundation::error::KerykeionError>(())
    /// ```
    pub fn with_discovered_setup_in(
        options: LebDiscoveryOptions,
        env: &LebDiscoveryEnv,
    ) -> Result<Self> {
        Self::with_discovered_setup_in_with_validation(
            options,
            env,
            LebValidationPolicy::Compatible,
        )
    }

    /// Injected discovery with explicit admission policy, preserved by reopen.
    /// Selection/errors follow [`Self::with_discovered_setup_in`]; strict
    /// manifests additionally require the resolved paths' loaded digests.
    /// The process value of `LIBEPHEMERIS_LEB_READER` is not read: see
    /// [`Self::with_discovered_setup_in_with_reader`].
    pub fn with_discovered_setup_in_with_validation(
        options: LebDiscoveryOptions,
        env: &LebDiscoveryEnv,
        validation: LebValidationPolicy,
    ) -> Result<Self> {
        Self::with_discovered_setup_in_with_reader(options, env, validation, None)
    }

    /// Injected discovery with the value of `LIBEPHEMERIS_LEB_READER` as well:
    /// `owned` copies whole files to memory, anything else is the platform default.
    /// The choice is preserved by reopen. Errors follow
    /// [`Self::with_discovered_setup_in_with_validation`].
    pub fn with_discovered_setup_in_with_reader(
        options: LebDiscoveryOptions,
        env: &LebDiscoveryEnv,
        validation: LebValidationPolicy,
        reader: Option<&str>,
    ) -> Result<Self> {
        let storage = StorageMode::for_reader(reader);
        Self::with_discovered_setup_in_storage(options, env, validation, storage)
    }

    /// Resolve preserved discovery inputs, then bind one admitted local owner.
    /// Skyfield registers its selected SPK before publication; other modes keep
    /// the existing tier/container policy. Storage mismatches and IO/format
    /// errors propagate without a partial owner or a second provider attempt.
    pub(super) fn with_discovered_setup_in_storage(
        options: LebDiscoveryOptions,
        env: &LebDiscoveryEnv,
        validation: LebValidationPolicy,
        storage: StorageMode,
    ) -> Result<Self> {
        let requested = validate_setup_mode(env.mode.as_deref())?;
        if requested == crate::backend::diagnostics::LebCalculationMode::Skyfield {
            return Self::with_native_jpl_setup(options, env, validation, storage, false);
        }
        if requested == crate::backend::diagnostics::LebCalculationMode::Horizons {
            return Self::with_horizons_setup(options, env, validation, storage, false);
        }
        let (tier, directory) = resolve_discovered_tier_and_directory(&options, env)?;
        let mut backend = Self::with_leb_directory_storage(
            directory.clone(),
            tier.as_name(),
            validation,
            storage,
        )?;
        // Preserve the discovery selection (options plus the injected
        // environment snapshot) so reopen replays it instead of re-reading
        // the process environment; the resolved directory stays the
        // requested identity label. The requested mode (`leb` or `auto`)
        // is preserved too, so reopen re-serves the same leg.
        let auto_local_directory = (requested
            == crate::backend::diagnostics::LebCalculationMode::Auto)
            .then(|| super::native_jpl::setup_directory(&options, env));
        backend.lifecycle = LebLifecycle::bound(
            requested,
            LebSourceSelection::Discovered {
                options,
                env: env.clone(),
            },
            directory.to_string_lossy().into_owned(),
        );
        backend
            .lifecycle
            .set_auto_local_directory(auto_local_directory);
        Ok(backend)
    }

    /// Bind the cumulative eligible-tier set through source-precedence discovery.
    ///
    /// Same tier/directory precedence as [`Self::with_discovered_setup`]
    /// (programmatic > `LIBEPHEMERIS_PRECISION` > TOML `precision` >
    /// `medium` via the public producer `resolve_tier`; explicit >
    /// `LIBEPHEMERIS_DATA_DIR/leb` > `~/.libephemeris/leb`), but the
    /// resolved tier is the cumulative active tier: the source's
    /// eligible-tier set binds in Base → Medium → Extended priority order,
    /// exactly the [`Self::with_cumulative_leb_directory`] behavior over
    /// the resolved pair. The active tier stays in all per-call contexts;
    /// `KERYKEION_LEB_MODE` admits `leb` and `auto` (auto serves its Leb
    /// leg through the bound set) and
    /// `KERYKEION_LEB_FILE` is deliberately not consulted here.
    ///
    /// # Errors
    ///
    /// Invalid explicit tier, unreadable configured TOML file, missing
    /// data directory, or missing/corrupt group containers fail; unknown
    /// env/TOML tier spellings fall through to the default instead of failing.
    ///
    /// ```no_run
    /// use kerykeion_core::backend::libephemeris::{LebDiscoveryOptions, LibEphemerisBackend};
    /// // Real local LEB distribution required; exercised by integration tests.
    /// let backend = LibEphemerisBackend::with_discovered_cumulative_setup(LebDiscoveryOptions::default())?;
    /// # Ok::<(), kerykeion_core::foundation::error::KerykeionError>(())
    /// ```
    pub fn with_discovered_cumulative_setup(options: LebDiscoveryOptions) -> Result<Self> {
        Self::with_discovered_cumulative_setup_with_validation(
            options,
            LebValidationPolicy::Compatible,
        )
    }

    /// Cumulative process-environment discovery with explicit admission policy.
    /// Every eligible-tier container uses the policy; selection/errors follow
    /// [`Self::with_discovered_cumulative_setup`].
    pub fn with_discovered_cumulative_setup_with_validation(
        options: LebDiscoveryOptions,
        validation: LebValidationPolicy,
    ) -> Result<Self> {
        let env = LebDiscoveryEnv::for_process_setup()?;
        let storage = StorageMode::selected();
        Self::with_discovered_cumulative_setup_in_storage(options, &env, validation, storage)
    }

    /// Bind the cumulative eligible-tier set with explicitly injected legs.
    ///
    /// Same precedence and behavior as
    /// [`Self::with_discovered_cumulative_setup`], but every
    /// process-environment leg comes from `env` instead of the live
    /// process: hosts embed their own values without touching global
    /// state, and tests exercise precedence without mutating it. A
    /// non-Unicode mode cannot travel in `env` (it is `Option<String>`);
    /// represent that deployment failure with an explicit bad mode value.
    ///
    /// # Errors
    ///
    /// Same as [`Self::with_discovered_cumulative_setup`].
    ///
    /// ```no_run
    /// use kerykeion_core::backend::libephemeris::{LebDiscoveryEnv, LebDiscoveryOptions, LibEphemerisBackend};
    /// // Real local LEB distribution required; exercised by integration tests.
    /// let env = LebDiscoveryEnv { precision: Some("base".to_owned()), ..LebDiscoveryEnv::default() };
    /// let backend = LibEphemerisBackend::with_discovered_cumulative_setup_in(LebDiscoveryOptions::default(), &env)?;
    /// # Ok::<(), kerykeion_core::foundation::error::KerykeionError>(())
    /// ```
    pub fn with_discovered_cumulative_setup_in(
        options: LebDiscoveryOptions,
        env: &LebDiscoveryEnv,
    ) -> Result<Self> {
        Self::with_discovered_cumulative_setup_in_with_validation(
            options,
            env,
            LebValidationPolicy::Compatible,
        )
    }

    /// Cumulative injected discovery with explicit admission policy, preserved
    /// by reopen. Errors follow [`Self::with_discovered_cumulative_setup_in`]
    /// plus strict identity errors; no implicit partial-set admission.
    /// The process value of `LIBEPHEMERIS_LEB_READER` is not read: see
    /// [`Self::with_discovered_cumulative_setup_in_with_reader`].
    pub fn with_discovered_cumulative_setup_in_with_validation(
        options: LebDiscoveryOptions,
        env: &LebDiscoveryEnv,
        validation: LebValidationPolicy,
    ) -> Result<Self> {
        Self::with_discovered_cumulative_setup_in_with_reader(options, env, validation, None)
    }

    /// Cumulative form of [`Self::with_discovered_setup_in_with_reader`]. Errors
    /// follow [`Self::with_discovered_cumulative_setup_in_with_validation`].
    pub fn with_discovered_cumulative_setup_in_with_reader(
        options: LebDiscoveryOptions,
        env: &LebDiscoveryEnv,
        validation: LebValidationPolicy,
        reader: Option<&str>,
    ) -> Result<Self> {
        let storage = StorageMode::for_reader(reader);
        Self::with_discovered_cumulative_setup_in_storage(options, env, validation, storage)
    }

    /// Resolve cumulative LEB discovery or the one selected local Skyfield SPK.
    /// Both paths share tier/configuration precedence and atomic publication;
    /// the native SPK registry is not represented as a cumulative LEB set.
    /// IO/format/storage/admission errors preserve their constructor taxonomy.
    pub(super) fn with_discovered_cumulative_setup_in_storage(
        options: LebDiscoveryOptions,
        env: &LebDiscoveryEnv,
        validation: LebValidationPolicy,
        storage: StorageMode,
    ) -> Result<Self> {
        let requested = validate_setup_mode(env.mode.as_deref())?;
        if requested == crate::backend::diagnostics::LebCalculationMode::Skyfield {
            return Self::with_native_jpl_setup(options, env, validation, storage, true);
        }
        if requested == crate::backend::diagnostics::LebCalculationMode::Horizons {
            return Self::with_horizons_setup(options, env, validation, storage, true);
        }
        let (tier, directory) = resolve_discovered_tier_and_directory(&options, env)?;
        // Binding order is the source priority Base → Medium → Extended
        // restricted to the eligible set, like the grouped binding's
        // attach sequence.
        let mut paths = cumulative_group_paths(&directory, tier);
        if paths.is_empty() {
            return Err(KerykeionError::BackendFailure(
                "LEB distribution group registry is empty".to_owned(),
            ));
        }
        let core_path = paths.remove(0);
        let mut backend = Self::with_leb_file_storage(core_path, validation, storage)?;
        for path in paths {
            backend.bind_additional(path)?;
        }
        backend.dataset_directory = Some(directory.to_string_lossy().into_owned());
        backend.cumulative_tier = Some(tier);
        // Preserve the discovery selection (options plus the injected
        // environment snapshot) so reopen replays the cumulative set
        // instead of re-reading the process environment; the resolved
        // directory stays the requested identity label. The requested mode
        // (`leb` or `auto`) is preserved too.
        let auto_local_directory = (requested
            == crate::backend::diagnostics::LebCalculationMode::Auto)
            .then(|| super::native_jpl::setup_directory(&options, env));
        backend.lifecycle = LebLifecycle::bound(
            requested,
            LebSourceSelection::DiscoveredCumulative {
                options,
                env: env.clone(),
            },
            directory.to_string_lossy().into_owned(),
        );
        backend
            .lifecycle
            .set_auto_local_directory(auto_local_directory);
        Ok(backend)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_precision_supported_subset() {
        assert_eq!(
            extract_toml_precision("precision = \"base\"\n"),
            Some("base".to_owned())
        );
        assert_eq!(
            extract_toml_precision("# comment\n  precision='medium'  # trailing\n"),
            Some("medium".to_owned())
        );
        assert_eq!(extract_toml_precision("other = 1\n"), None);
        // Table-scoped keys are not top-level source configuration.
        assert_eq!(
            extract_toml_precision("[engine]\nprecision = \"base\"\n"),
            None
        );
        // A later table does not revoke an earlier top-level key.
        assert_eq!(
            extract_toml_precision("precision = \"extended\"\n[engine]\n"),
            Some("extended".to_owned())
        );
        // Bare tokens pass through; unknown spellings skip downstream.
        assert_eq!(
            extract_toml_precision("precision = swisseph\n"),
            Some("swisseph".to_owned())
        );
    }

    #[test]
    fn default_path_prefers_the_explicit_file_leg() {
        let home = PathBuf::from("/root");
        assert_eq!(
            resolve_default_leb_path(Some("/data/custom.leb2"), &home),
            PathBuf::from("/data/custom.leb2")
        );
        // Surrounding whitespace trims; the stored label keeps no padding.
        assert_eq!(
            resolve_default_leb_path(Some("  /data/custom.leb2\t"), &home),
            PathBuf::from("/data/custom.leb2")
        );
    }

    #[test]
    fn default_path_falls_back_to_the_home_core() {
        let home = PathBuf::from("/root");
        let expected = PathBuf::from("/root/.libephemeris/leb/base_core.leb2");
        for leg in [None, Some(""), Some("   "), Some("\t ")] {
            assert_eq!(resolve_default_leb_path(leg, &home), expected);
        }
    }

    #[test]
    fn default_file_setup_validates_mode_before_touching_data() {
        let home = std::env::temp_dir();
        // The file leg points nowhere; mode validation must fail first,
        // without any data read.
        for mode in [Some("invalid"), Some("swisseph")] {
            assert!(
                matches!(
                    LibEphemerisBackend::with_default_leb_file_in(
                        Some("/definitely/missing.leb2"),
                        mode,
                        home.clone(),
                    ),
                    Err(KerykeionError::InvalidConfiguration(_))
                ),
                "mode {mode:?} must fail configuration first"
            );
        }
        for mode in [Some("skyfield"), Some("horizons")] {
            let error = match LibEphemerisBackend::with_default_leb_file_in(
                Some("/definitely/missing.leb2"),
                mode,
                home.clone(),
            ) {
                Err(error) => error,
                Ok(_) => panic!("skyfield/horizons must refuse before binding"),
            };
            assert!(
                matches!(error, KerykeionError::UnsupportedCapability { .. }),
                "wrong taxonomy: {error:?}"
            );
            assert!(
                format!("{error:?}").contains("non_leb_leg_wiring"),
                "must name the missing composition: {error:?}"
            );
        }
        // `auto` passes mode validation and reaches the bind: a missing
        // file fails I/O naming that file (the Leb leg was selected,
        // nothing was substituted or downloaded).
        let error = match LibEphemerisBackend::with_default_leb_file_in(
            Some("/definitely/missing-391.leb2"),
            Some("auto"),
            home.clone(),
        ) {
            Err(error) => error,
            Ok(_) => panic!("missing file must fail I/O"),
        };
        assert!(
            matches!(error, KerykeionError::IoError { .. }),
            "wrong taxonomy: {error:?}"
        );
        assert!(
            format!("{error:?}").contains("missing-391.leb2"),
            "must name the selected file: {error:?}"
        );
    }

    #[test]
    fn default_file_setup_selects_the_file_leg_without_real_data() {
        // `leb` mode with a missing explicit file reaches the bind and
        // fails I/O naming that file: the leg was selected, nothing was
        // substituted or downloaded.
        let missing = std::env::temp_dir().join("slice-376-probe.leb2");
        assert!(!missing.exists(), "probe path must stay unbound");
        let error = match LibEphemerisBackend::with_default_leb_file_in(
            Some(&missing.to_string_lossy()),
            None,
            std::env::temp_dir(),
        ) {
            Err(error) => error,
            Ok(_) => panic!("missing file must fail I/O"),
        };
        assert!(
            matches!(error, KerykeionError::IoError { .. }),
            "wrong taxonomy: {error:?}"
        );
        assert!(
            format!("{error:?}").contains("slice-376-probe.leb2"),
            "must name the selected file: {error:?}"
        );
    }

    #[test]
    fn discovered_cumulative_setup_validates_before_touching_data() {
        let home = std::env::temp_dir();
        let env_with = |mode: Option<&str>| LebDiscoveryEnv {
            mode: mode.map(str::to_owned),
            home: Some(home.clone()),
            ..LebDiscoveryEnv::default()
        };
        // Mode validation runs before any tier/directory/data leg.
        for mode in [Some("invalid"), Some("swisseph")] {
            assert!(
                matches!(
                    LibEphemerisBackend::with_discovered_cumulative_setup_in(
                        LebDiscoveryOptions {
                            directory: Some(PathBuf::from("/definitely/missing-378")),
                            ..LebDiscoveryOptions::default()
                        },
                        &env_with(mode),
                    ),
                    Err(KerykeionError::InvalidConfiguration(_))
                ),
                "mode {mode:?} must fail configuration first"
            );
        }
        {
            let mode = Some("horizons");
            let backend = LibEphemerisBackend::with_discovered_cumulative_setup_in(
                LebDiscoveryOptions {
                    directory: Some(PathBuf::from("/definitely/missing-378")),
                    ..LebDiscoveryOptions::default()
                },
                &env_with(mode),
            )
            .expect("remote setup needs no local fallback SPK");
            assert!(backend.is_serving());
            let diagnostics =
                crate::backend::diagnostics::DiagnosticsService::diagnostics(&backend);
            assert_eq!(
                diagnostics.mode,
                crate::backend::diagnostics::CalculationModeStatus::LibEphemeris {
                    mode: crate::backend::diagnostics::LebCalculationMode::Horizons,
                    precision_tier: "medium".into(),
                    network_policy: "allow".into(),
                }
            );
            // Setup admission does not open typed/unclaimed operations.
            let error = backend
                .context_for(None)
                .expect_err("typed operations retain their explicit refusal");
            assert!(
                matches!(error, KerykeionError::UnsupportedCapability { .. }),
                "wrong taxonomy: {error:?}"
            );
            assert!(
                format!("{error:?}").contains("non_leb_leg_wiring"),
                "must name the missing composition: {error:?}"
            );
        }
        // Skyfield admits the mode, then refuses the missing selected SPK.
        let error = match LibEphemerisBackend::with_discovered_cumulative_setup_in(
            LebDiscoveryOptions {
                directory: Some(PathBuf::from("/definitely/missing-378")),
                ..LebDiscoveryOptions::default()
            },
            &env_with(Some("skyfield")),
        ) {
            Err(error) => error,
            Ok(_) => panic!("missing Skyfield SPK must refuse before publication"),
        };
        assert!(matches!(error, KerykeionError::BackendFailure(_)));
        assert!(format!("{error:?}").contains("SpkFileNotFound"));
        // `auto` passes mode validation and reaches the directory leg: a
        // missing directory fails configuration naming the legs (the Leb
        // leg was selected, nothing was substituted).
        assert!(matches!(
            LibEphemerisBackend::with_discovered_cumulative_setup_in(
                LebDiscoveryOptions {
                    directory: Some(PathBuf::from("/definitely/not/here-391")),
                    ..LebDiscoveryOptions::default()
                },
                &env_with(Some("auto")),
            ),
            Err(KerykeionError::InvalidConfiguration(_))
        ));
        // An invalid explicit tier is a loud configuration error.
        assert!(matches!(
            LibEphemerisBackend::with_discovered_cumulative_setup_in(
                LebDiscoveryOptions {
                    tier: Some("ultra".to_owned()),
                    ..LebDiscoveryOptions::default()
                },
                &env_with(None),
            ),
            Err(KerykeionError::InvalidConfiguration(_))
        ));
        // An explicitly configured but unreadable TOML file is a hard error.
        assert!(matches!(
            LibEphemerisBackend::with_discovered_cumulative_setup_in(
                LebDiscoveryOptions {
                    toml_file: Some(std::env::temp_dir().join("slice-378-absent.toml")),
                    ..LebDiscoveryOptions::default()
                },
                &env_with(None),
            ),
            Err(KerykeionError::IoError { .. })
        ));
        // An explicit non-directory fails without consulting later legs.
        assert!(matches!(
            LibEphemerisBackend::with_discovered_cumulative_setup_in(
                LebDiscoveryOptions {
                    directory: Some(PathBuf::from("/definitely/not/here-378")),
                    ..LebDiscoveryOptions::default()
                },
                &env_with(None),
            ),
            Err(KerykeionError::InvalidConfiguration(_))
        ));
    }
    #[test]
    fn tier_precedence_is_programmatic_env_toml_default() {
        use libephemeris_core::context::{Tier, resolve_tier};
        assert_eq!(
            resolve_tier(Some(Tier::Base), Some("medium"), Some("extended")),
            Tier::Base
        );
        assert_eq!(
            resolve_tier(None, Some("  EXTENDED "), Some("base")),
            Tier::Extended
        );
        assert_eq!(
            resolve_tier(None, Some("swisseph"), Some("base")),
            Tier::Base
        );
        assert_eq!(resolve_tier(None, Some(""), None), Tier::Medium);
        assert_eq!(resolve_tier(None, None, None), Tier::Medium);
    }
}
