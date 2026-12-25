//! Explicit immutable-release admission and the single shared image loader.
// The only library-side unsafe boundary: no calculation code is exempted.
#![allow(unsafe_code)]
use super::{LebError, LebFile, LebSourceSelection, LebValidationPolicy, LibEphemerisBackend};
use crate::foundation::error::{KerykeionError, Result};
use std::path::{Path, PathBuf};

/// Original file-read failure or the existing native admission/decode failure.
/// Automatic Source callers need errno/filename/backing before legacy type
/// erasure; ordinary public constructors retain their original error mapping.
#[derive(Debug)]
pub enum LebFileLoadError {
    /// The actual single read failed before admission or decoding.
    Io {
        /// Original selected OS path, without lossy display conversion.
        path: PathBuf,
        /// Actual OS failure with its errno and native backing.
        error: std::io::Error,
    },
    /// Existing admission, mapping or SDK decode failure; no Source class or
    /// Source format diagnostic is inferred from this native error.
    Native(KerykeionError),
}
impl LebFileLoadError {
    /// Preserve exactly the existing public constructor's legacy mapping.
    fn legacy(self) -> KerykeionError {
        match self {
            Self::Io { path, error } => KerykeionError::from_io(
                path.to_string_lossy().into_owned(),
                format!("cannot read LEB image: {error}"),
                error,
            ),
            Self::Native(error) => error,
        }
    }
}
impl std::fmt::Display for LebFileLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io { error, .. } => write!(f, "cannot read LEB image: {error}"),
            Self::Native(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for LebFileLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(match self {
            Self::Io { error, .. } => error,
            Self::Native(error) => error,
        })
    }
}

/// Not public: a safe arbitrary-path caller cannot select mapping accidentally.
/// Mapped variants are constructed only at the unsafe release-asset boundary;
/// passing/copying this capability internally preserves its lifetime contract.
#[derive(Clone, Copy)]
pub(super) enum StorageMode {
    /// Safe default for any selected path. Unix reads blocks through the opened
    /// descriptor, as native discovery does; see [`bounded_memory_image`] for
    /// the cases that still copy the whole file.
    Owned,
    /// Read immutable cumulative release images through retained file descriptors.
    Indexed,
    ImmutableMapped,
}

impl StorageMode {
    /// Bind one selected image; strict validation reads the actual bound bytes.
    pub(super) fn load(
        self,
        path: &Path,
        validation: &LebValidationPolicy,
    ) -> Result<(LebFile, bool)> {
        self.load_retained(path, validation)
            .map_err(LebFileLoadError::legacy)
    }

    /// Use the same one read/admission/decode while retaining actual IO data.
    /// No preflight read, metadata probe, retry or alternate path is added.
    pub(super) fn load_retained(
        self,
        path: &Path,
        validation: &LebValidationPolicy,
    ) -> std::result::Result<(LebFile, bool), LebFileLoadError> {
        let label = path.to_string_lossy().into_owned();
        match self {
            Self::Owned => {
                if let Some(image) = bounded_memory_image(path, validation) {
                    return Ok((image, false));
                }
                let bytes = std::fs::read(path).map_err(|error| LebFileLoadError::Io {
                    path: path.to_owned(),
                    error,
                })?;
                // Preserve the legacy owned admission/error ordering.
                let reviewed = validation
                    .validate(path, &bytes)
                    .map_err(LebFileLoadError::Native)?;
                let image = LebFile::from_bytes(label.clone(), bytes).map_err(|e| {
                    LebFileLoadError::Native(KerykeionError::BackendFailure(format!(
                        "cannot decode {label}: {e:?}"
                    )))
                })?;
                Ok((image, reviewed))
            }
            Self::Indexed => indexed_image(path, validation).map_err(LebFileLoadError::Native),
            Self::ImmutableMapped => {
                // SAFETY: this private mode is created only by with_immutable_release.
                // Its caller covers every selected file and future reopen generation,
                // until the last derived image/context owner is dropped.
                let image = unsafe { LebFile::open_mapped(path) }.map_err(|e| {
                    LebFileLoadError::Native(KerykeionError::BackendFailure(format!(
                        "cannot map {label}: {e:?}"
                    )))
                })?;
                let reviewed = validation
                    .validate(
                        path,
                        image.bytes().map_err(|e| {
                            LebFileLoadError::Native(KerykeionError::BackendFailure(e.to_string()))
                        })?,
                    )
                    .map_err(LebFileLoadError::Native)?;
                Ok((image, reviewed))
            }
        }
    }
}

/// Open a selected file without copying it to memory, or `None` when the
/// original whole-file read must decide the result.
///
/// Three cases keep that read: `LIBEPHEMERIS_LEB_READER=owned`, for files that
/// may be rewritten in place; a strict manifest, which authenticates the exact
/// bytes it retains; and any failure to open, so its original error is kept.
/// Windows cannot replace a file that is open, so it always copies.
fn bounded_memory_image(path: &Path, validation: &LebValidationPolicy) -> Option<LebFile> {
    let copies_whole_files = !cfg!(unix)
        || matches!(validation, LebValidationPolicy::StrictManifest(_))
        || std::env::var("LIBEPHEMERIS_LEB_READER").is_ok_and(|reader| reader.trim() == "owned");
    if copies_whole_files {
        return None;
    }
    LebFile::open_indexed(path, indexed_limits()).ok()
}

/// SDK limits with the coefficient cache of a whole-file image.
fn indexed_limits() -> libephemeris_core::leb::IndexedLimits {
    libephemeris_core::leb::IndexedLimits {
        cache_bytes: libephemeris_core::leb::DEFAULT_CHUNK_CACHE_BYTES,
        ..Default::default()
    }
}

/// Open and authenticate one positional image without allocating a whole-file buffer.
///
/// # Errors
///
/// Propagates descriptor, index, resource and digest errors without retrying
/// with a mapped image or an owned copy.
fn indexed_image(path: &Path, validation: &LebValidationPolicy) -> Result<(LebFile, bool)> {
    let read_error = |error: LebError| {
        let kind = match &error {
            LebError::LebFileNotFound { .. } => std::io::ErrorKind::NotFound,
            LebError::EphemerisLoaderIo { kind, .. } => *kind,
            LebError::ResourceLimit { .. } => std::io::ErrorKind::Other,
            _ => std::io::ErrorKind::InvalidData,
        };
        KerykeionError::io_with_source(
            path.to_string_lossy(),
            format!("cannot read indexed LEB image: {error}"),
            kind,
            error,
        )
    };
    let image = LebFile::open_indexed(path, indexed_limits()).map_err(read_error)?;
    let reviewed = validation.validate_digest(path, || {
        image.sha256().map(str::to_owned).map_err(read_error)
    })?;
    Ok((image, reviewed))
}

impl LibEphemerisBackend {
    /// Bind explicit immutable release assets without allocating a whole-file Vec.
    /// Covers single files, grouped/cumulative sets and injected discovery through
    /// the same selection/admission logic as the safe owned constructors. No
    /// download, mmap failure fallback or implicit preload. Compatible is hash-free;
    /// StrictManifest hashes the bound mapping and can fault the entire file.
    ///
    /// # Safety
    /// All selected inodes must remain unchanged (no writes/truncation) until the
    /// last derived image/context owner is dropped. This promise covers the full
    /// preserved configuration, including files discovered on every later `reopen`.
    /// Release updates must use separate immutable files/generations; atomic
    /// pathname replacement is permitted without modifying the old mapped inode.
    /// O_RDONLY, permissions and digests alone cannot establish this invariant.
    /// Use the existing safe owned constructors for arbitrary mutable paths.
    pub unsafe fn with_immutable_release(
        selection: LebSourceSelection,
        validation: LebValidationPolicy,
    ) -> Result<Self> {
        Self::from_selection(selection, validation, StorageMode::ImmutableMapped)
    }

    /// Map the file selected by [`super::LEB_PATH_ENV`] under the compatible
    /// admission policy. The explicit file and mode use the same path and
    /// validation rules as [`Self::with_default_leb_file`].
    ///
    /// # Errors
    ///
    /// A missing or blank file override returns a configuration error because
    /// native discovery owns its own storage. Explicit file and mode failures
    /// preserve the original mapping and configuration diagnostics.
    ///
    /// # Safety
    /// The resolved release asset and every future reopen generation must obey
    /// the immutable-inode lifetime contract of [`Self::with_immutable_release`].
    pub unsafe fn with_default_immutable_release() -> Result<Self> {
        Self::default_file_storage(StorageMode::ImmutableMapped)
    }

    /// Replay a preserved selection with its privately admitted storage capability.
    pub(super) fn from_selection(
        selection: LebSourceSelection,
        validation: LebValidationPolicy,
        storage: StorageMode,
    ) -> Result<Self> {
        match selection {
            LebSourceSelection::NativeRuntime { sources, mode } => {
                if matches!(storage, StorageMode::ImmutableMapped) {
                    return Err(KerykeionError::InvalidConfiguration(
                        "native discovery owns its storage; mapped binding requires an explicit file".into(),
                    ));
                }
                Self::with_native_sources(sources, &mode)
            }
            LebSourceSelection::File(path) => {
                Self::with_leb_file_storage(path, validation, storage)
            }
            LebSourceSelection::Directory { directory, tier } => {
                Self::with_leb_directory_storage(directory, &tier, validation, storage)
            }
            LebSourceSelection::Cumulative {
                directory,
                active_tier,
            } => Self::with_cumulative_leb_directory_storage(
                directory,
                &active_tier,
                validation,
                storage,
            ),
            LebSourceSelection::Discovered { options, env } => {
                Self::with_discovered_setup_in_storage(options, &env, validation, storage)
            }
            LebSourceSelection::DiscoveredCumulative { options, env } => {
                Self::with_discovered_cumulative_setup_in_storage(
                    options, &env, validation, storage,
                )
            }
        }
    }
}
