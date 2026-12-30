//! Explicit file admission and environment-backed construction.
//!
//! Explicit-file constructors read and structurally decode one container before
//! returning. Default construction without a file override instead captures native
//! configuration (which can read configuration files), deferring coefficient/SPK
//! acquisition until a data-dependent operation. Neither path downloads a
//! replacement image or switches engines.
//!
//! Images and decoded-coefficient caches are shared by request contexts, not
//! copied for each calculation. Configuration snapshots and calculated positions
//! are distinct: sharing resources does not retain numerical results.

use std::path::PathBuf;

use libephemeris_core::leb::LebFile;

use crate::backend::diagnostics::LebCalculationMode;
use crate::foundation::error::{KerykeionError, Result};

use crate::backend::libephemeris::storage::StorageMode;
use crate::backend::libephemeris::{
    LEB_MODE_ENV, LEB_PATH_ENV, LebFileLoadError, LebLifecycle, LebSourceSelection,
    LebValidationPolicy, LibEphemerisBackend, dirs_home,
};

impl LibEphemerisBackend {
    /// Read and bind one owned LEB container in `leb` mode.
    ///
    /// # Arguments
    ///
    /// * `path` — Container **file**, not a dataset directory. Relative paths
    ///   are resolved by the filesystem against the current working directory;
    ///   `~` and environment-variable text are not expanded. No companion files
    ///   or tier groups are inferred. The path is retained for later reopen.
    ///
    /// # Returns
    ///
    /// An owner of the file with [`LebValidationPolicy::Compatible`] admission.
    /// On Unix the file is read by blocks and must not be rewritten in place,
    /// nor have its modification time changed: a later read then fails with
    /// "immutable file changed". Call [`Self::close`] and then [`Self::reopen`],
    /// which alone does nothing on an open backend, or select the `owned` reader.
    /// It is copied whole to memory instead on Windows, when
    /// `LIBEPHEMERIS_LEB_READER=owned`, when it cannot be opened by blocks and
    /// when its frames exceed the reader's limits. Reopening keeps the selection
    /// made from the platform and the environment, and checks the new file again.
    /// Construction calculates no digest: compatible structure is not verified
    /// byte identity or numerical accuracy. Long searches may hash the file once.
    /// Request contexts share the image and bounded coefficient cache
    /// (initially 3 MiB for a file read by blocks, 1 MiB for a copied one and
    /// 512 KiB for the bundled image). Compressed blocks are decoded as needed;
    /// successful construction does not establish body/date coverage.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::IoError`] if `path` cannot be read, or
    /// [`KerykeionError::BackendFailure`] if the bytes cannot be decoded as a
    /// compatible container. Lazy compressed-block errors occur at evaluation.
    /// No download, analytical fallback or cross-engine fallback is attempted.
    ///
    /// # Examples
    ///
    /// This needs a real compatible container, so Rustdoc only compiles it.
    /// The existing `offline_factories` example exercises explicit-file loading;
    /// `tests/session_lifecycle.rs` exercises reset, close and reopen with data.
    /// Their execution is a separate integration check, not implied here.
    ///
    /// ```no_run
    /// use std::path::PathBuf;
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    ///
    /// let mut backend = LibEphemerisBackend::with_leb_file(
    ///     PathBuf::from("/data/leb/base_core.leb2"),
    /// )?;
    /// backend.reset_session()?; // Retains admitted images.
    /// backend.close();          // Drops this owner's serving resources.
    /// assert!(!backend.is_serving());
    /// backend.reopen()?;        // Reads the preserved explicit path again.
    /// # Ok::<(), kerykeion_core::KerykeionError>(())
    /// ```
    pub fn with_leb_file(path: PathBuf) -> Result<Self> {
        Self::with_leb_file_with_validation(path, LebValidationPolicy::Compatible)
    }

    /// Read one owned container with an explicit byte-admission policy.
    ///
    /// # Arguments
    ///
    /// * `path` — The file path, with the same semantics as [`Self::with_leb_file`].
    /// * `validation` — `Compatible` performs no hashing. `StrictManifest`
    ///   requires an entry keyed by this exact configured path, without
    ///   canonicalization or filename inference, containing 64 hexadecimal
    ///   SHA-256 digits. It hashes the loaded snapshot once, before decoding.
    ///
    /// # Returns
    ///
    /// An owner retaining `validation` for every later explicit-file reopen.
    /// Digest agreement establishes byte identity only, not scientific readiness.
    /// See [`Self::with_leb_file`] for resource sharing and a lifecycle example.
    ///
    /// # Errors
    ///
    /// In addition to the I/O and structural errors of [`Self::with_leb_file`],
    /// returns [`KerykeionError::InvalidConfiguration`] for a missing or malformed
    /// manifest entry, and [`KerykeionError::BackendFailure`] for digest mismatch.
    /// The path is read once per construction; there is no alternate-file retry.
    pub fn with_leb_file_with_validation(
        path: PathBuf,
        validation: LebValidationPolicy,
    ) -> Result<Self> {
        Self::with_leb_file_storage(path, validation, StorageMode::selected())
    }

    /// Load `path` once through `storage`, validate that snapshot with
    /// `validation`, and assemble the owner without a second read.
    ///
    /// A mapped capability originates only at the explicitly unsafe immutable
    /// admission boundary; copying it here retains that boundary's lifetime
    /// obligations. Positional admission requires a separate explicit selection.
    /// Read, admission and decode errors propagate unchanged from the loader.
    pub(super) fn with_leb_file_storage(
        path: PathBuf,
        validation: LebValidationPolicy,
        storage: StorageMode,
    ) -> Result<Self> {
        let (image, reviewed) = storage.load(&path, &validation)?;
        Ok(Self::with_loaded_leb_file(
            path, validation, storage, image, reviewed,
        ))
    }

    /// Bind one explicitly selected file, retaining the original OS read error.
    ///
    /// Despite the name, this method does not discover a file: `path` is a
    /// container file with the semantics of [`Self::with_leb_file`]. It performs
    /// one owned read/admission/decode using compatible, hash-free admission,
    /// then returns the same kind of `leb` owner. It selects no tier, fallback,
    /// companion file or different engine.
    ///
    /// # Errors
    ///
    /// [`LebFileLoadError::Io`] retains the actual selected `PathBuf` and
    /// `std::io::Error` (including its OS error information), rather than the
    /// ordinary constructor's string-based `IoError` projection.
    /// [`LebFileLoadError::Native`] carries admission/decode failures in their
    /// existing [`KerykeionError`] category; no Python exception text is inferred.
    pub fn with_automatic_leb_file(path: PathBuf) -> std::result::Result<Self, LebFileLoadError> {
        let validation = LebValidationPolicy::Compatible;
        let storage = StorageMode::selected();
        let (image, reviewed) = storage.load_retained(&path, &validation)?;
        Ok(Self::with_loaded_leb_file(
            path, validation, storage, image, reviewed,
        ))
    }

    /// Assemble a serving `leb` owner from the already admitted `image`.
    ///
    /// `path` becomes the lossy display label and the preserved exact reopen
    /// path. `validation` and `storage` survive close; `reviewed` records explicit
    /// digest agreement only. This step performs no I/O, retry or block decode.
    /// Request preparation and the optional remote context start empty; the
    /// image's default decoded-cache budget is retained.
    fn with_loaded_leb_file(
        path: PathBuf,
        validation: LebValidationPolicy,
        storage: StorageMode,
        image: LebFile,
        reviewed: bool,
    ) -> Self {
        let label = path.to_string_lossy().into_owned();
        let lifecycle = LebLifecycle::bound(
            LebCalculationMode::Leb,
            LebSourceSelection::File(path),
            label.clone(),
        );
        LibEphemerisBackend {
            label,
            image: Some(image),
            native_jpl_context: None,
            runtime: None,
            runtime_context: std::sync::Mutex::new(None),
            main_image: Default::default(),
            leb_context: std::sync::Mutex::new(None),
            coverage_index: std::sync::Mutex::new(None),
            horizons_context: None,
            reviewed,
            additional_images: Vec::new(),
            dataset_directory: None,
            cumulative_tier: None,
            iers: None,
            lifecycle,
            validation,
            // Each image keeps the default of its own storage.
            decoded_cache_budget: None,
            storage,
            raw_sidereal: None,
            raw_topo: None,
        }
    }

    /// Bind an environment-selected file, or capture lazy native discovery.
    ///
    /// There are no Rust arguments; configuration is read at construction:
    ///
    /// * [`LEB_PATH_ENV`] (`KERYKEION_LEB_FILE`) selects a single container file
    ///   when nonempty after trimming. A relative path uses the current working
    ///   directory; no shell expansion is performed. Missing, blank or non-Unicode
    ///   values select native discovery, **not** a synthesized default filename.
    /// * [`LEB_MODE_ENV`] (`KERYKEION_LEB_MODE`) defaults to offline `auto` for
    ///   discovery with `analytical`, or `leb` without it or for an explicit file. Mode names
    ///   are trimmed and lowercased. Native discovery admits `leb`, `auto`,
    ///   `skyfield` or `horizons`; explicit files admit only `leb`/`auto`.
    /// * Without a file override, `LIBEPHEMERIS_*`, project/user configuration
    ///   and the home directory are captured once. Configuration-file reads can
    ///   occur here, but coefficient/SPK acquisition is deferred. The SDK owns
    ///   tier selection, cumulative installed groups and bundled-image selection.
    ///   No particular body/date coverage is promised by construction.
    ///
    /// # Returns
    ///
    /// A serving owner, not necessarily an opened dataset. An explicit file is
    /// read eagerly with compatible, hash-free owned admission as in
    /// [`Self::with_leb_file`]; otherwise the first data-dependent operation
    /// acquires native resources. LEB/Auto use sealed networking; the explicit
    /// JPL/Horizons modes use the SDK's Auto network policy.
    /// See the [crate example](crate) for data-dependent factory usage.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::InvalidConfiguration`] reports unknown or non-Unicode
    /// mode text. [`KerykeionError::UnsupportedCapability`] reports `skyfield`
    /// or `horizons` combined with an explicit single-file override. Explicit
    /// files propagate the `IoError`/`BackendFailure` errors of
    /// [`Self::with_leb_file`]; native configuration resolution can also return
    /// `BackendFailure`. Lazy data acquisition errors belong to the operation
    /// requiring those resources. No alternative engine is substituted.
    pub fn with_default_leb_file() -> Result<Self> {
        Self::default_file_storage(StorageMode::selected())
    }

    /// Capture adapter environment legs and home, then apply default selection.
    ///
    /// `storage` retains the already admitted ownership/mapping capability.
    /// Non-Unicode mode text is `InvalidConfiguration`; non-Unicode file text
    /// behaves as absent. Home is read once, falling back to `.`. Remaining
    /// mode/admission/configuration errors come from the selected constructor.
    /// Shared with the storage module's explicitly unsafe mapped entry.
    pub(super) fn default_file_storage(storage: StorageMode) -> Result<Self> {
        let requested_mode = match std::env::var(LEB_MODE_ENV) {
            Ok(value) => Some(value),
            Err(std::env::VarError::NotPresent) => None,
            Err(std::env::VarError::NotUnicode(_)) => {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "{LEB_MODE_ENV} must be Unicode text"
                )));
            }
        };
        let file = std::env::var(LEB_PATH_ENV).ok();
        Self::with_default_leb_file_in_storage(
            file.as_deref(),
            requested_mode.as_deref(),
            dirs_home(),
            storage,
        )
    }
}
