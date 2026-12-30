//! Explicit immutable-release admission and the single shared image loader.
// The only library-side unsafe boundary: no calculation code is exempted.
#![allow(unsafe_code)]
use super::{LebError, LebFile, LebSourceSelection, LebValidationPolicy, LibEphemerisBackend};
use crate::foundation::error::{KerykeionError, Result};
use libephemeris_core::leb::IndexedLimits;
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
    /// Copy the whole selected file, which may then be rewritten in place.
    Owned,
    /// Safe default for any selected path. Unix reads blocks through the opened
    /// descriptor, as native discovery does; see [`bounded_memory_image`] for
    /// the cases that still copy the whole file.
    Automatic,
    /// Read immutable cumulative release images through retained file descriptors.
    Indexed,
    ImmutableMapped,
}

impl StorageMode {
    /// Policy of a new owner. It is resolved once: a later change of the
    /// environment does not reach the reopening of the same selection.
    pub(super) fn selected() -> Self {
        Self::for_reader(std::env::var(LEB_READER_ENV).ok().as_deref())
    }

    /// The same policy for an injected value of [`LEB_READER_ENV`]. Windows
    /// cannot replace a file that is open, so it always copies.
    pub(super) fn for_reader(reader: Option<&str>) -> Self {
        if !cfg!(unix) || reader.is_some_and(|reader| reader.trim() == "owned") {
            Self::Owned
        } else {
            Self::Automatic
        }
    }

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
            Self::Owned | Self::Automatic => {
                if matches!(self, Self::Automatic)
                    && let Some(image) = bounded_memory_image(path, validation)
                {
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

/// Environment variable of the file reader: `owned` serves files that may be
/// rewritten in place.
pub(super) const LEB_READER_ENV: &str = "LIBEPHEMERIS_LEB_READER";

/// Whether the platform or the process environment asks for whole-file copies.
#[cfg(test)]
pub(super) fn copies_selected_files() -> bool {
    matches!(StorageMode::selected(), StorageMode::Owned)
}

/// Open a selected file without copying it to memory, or `None` when the
/// original whole-file read must decide the result.
///
/// Three cases keep that read: a strict manifest, which authenticates the exact
/// bytes it retains; a valid file with frames above the reader's limits, which
/// the caller never asked for; and any failure to open, so its original error is
/// kept. The rejected image is dropped: the whole read decides on its own bytes.
fn bounded_memory_image(path: &Path, validation: &LebValidationPolicy) -> Option<LebFile> {
    if matches!(validation, LebValidationPolicy::StrictManifest(_)) {
        return None;
    }
    LebFile::open_indexed(path, IndexedLimits::default())
        .ok()
        .filter(|image| image.frames_fit_limits().unwrap_or(false))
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
    let image = LebFile::open_indexed(path, IndexedLimits::default()).map_err(read_error)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A valid LEB2 v1 image of zero coefficients. The compressed data of each
    /// body is one zstd frame, then the `following` bytes.
    fn zero_image(segments: u32, following: &[u8]) -> Vec<u8> {
        const BODIES: [i32; 3] = [0, 2, 14];
        const HEADER_AND_SECTIONS: usize = 64 + 2 * 24;
        const ENTRY_BYTES: usize = 68;
        const LARGEST_BLOCK: u32 = 128 * 1024;
        let decoded = segments * 16 * 3 * 8;
        // One zstd segment whose blocks repeat a zero byte.
        let mut frame = vec![0x28, 0xb5, 0x2f, 0xfd, 0xa0];
        frame.extend(decoded.to_le_bytes());
        let mut remaining = decoded;
        while remaining > 0 {
            let size = remaining.min(LARGEST_BLOCK);
            remaining -= size;
            let header = u32::from(remaining == 0) | 1 << 1 | size << 3;
            frame.extend(&header.to_le_bytes()[..3]);
            frame.push(0);
        }
        frame.extend(following);
        let entries = BODIES.len() * ENTRY_BYTES;
        let blocks = HEADER_AND_SECTIONS + entries;
        let mut image = b"LEB2".to_vec();
        let words = |image: &mut Vec<u8>, values: &[u32]| {
            for value in values {
                image.extend(value.to_le_bytes());
            }
        };
        let days = |image: &mut Vec<u8>, values: &[f64]| {
            for value in values {
                image.extend(value.to_le_bytes());
            }
        };
        let sizes = |image: &mut Vec<u8>, values: &[usize]| {
            for value in values {
                image.extend((*value as u64).to_le_bytes());
            }
        };
        words(&mut image, &[1, 2, BODIES.len() as u32]);
        days(&mut image, &[0.0, f64::from(segments), 0.0]);
        words(&mut image, &[1]);
        image.resize(64, 0);
        words(&mut image, &[0, 0]);
        sizes(&mut image, &[HEADER_AND_SECTIONS, entries]);
        words(&mut image, &[6, 0]);
        sizes(&mut image, &[blocks, BODIES.len() * frame.len()]);
        for (index, body) in BODIES.iter().enumerate() {
            words(&mut image, &[*body as u32, 0, segments]);
            days(&mut image, &[0.0, f64::from(segments), 1.0]);
            words(&mut image, &[15, 3]);
            sizes(
                &mut image,
                &[blocks + index * frame.len(), frame.len(), decoded as usize],
            );
        }
        for _ in BODIES {
            image.extend(&frame);
        }
        image
    }

    #[test]
    fn selected_file_above_the_reader_limits_is_read_whole() {
        let directory =
            std::env::temp_dir().join(format!("kerykeion-large-frames-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        // A second frame without output, whose window is 16 MiB.
        const WIDE_WINDOW: [u8; 9] = [0x28, 0xb5, 0x2f, 0xfd, 0, 14 << 3, 1, 0, 0];
        // The indexed reader admits frames and windows of 8 MiB; the last file
        // has frames of 9 MiB.
        for (name, segments, following, admitted) in [
            ("ordinary", 8, &[][..], true),
            ("wide-window", 8, &WIDE_WINDOW[..], false),
            ("large-frames", 24_576, &[][..], false),
        ] {
            let path = directory.join(name);
            std::fs::write(&path, zero_image(segments, following)).unwrap();
            let (image, _) = StorageMode::Automatic
                .load(&path, &LebValidationPolicy::default())
                .unwrap();
            assert_eq!(image.bytes().is_ok(), !admitted);
            assert_eq!(
                image.eval_body_any(2, 1.25).unwrap(),
                (vec![0.0; 3], vec![0.0; 3])
            );
            // The immutable release mode keeps its limits.
            let indexed = LebFile::open_indexed(&path, IndexedLimits::default()).unwrap();
            assert_eq!(indexed.eval_body_any(2, 1.25).is_ok(), admitted);
        }
        std::fs::remove_dir_all(directory).unwrap();
    }

    /// Touching a file is a change too: blocks read later may belong to new bytes.
    #[cfg(unix)]
    #[test]
    fn a_touched_file_is_refused_until_it_is_opened_again() {
        let path = std::env::temp_dir().join(format!("kerykeion-touched-{}", std::process::id()));
        for storage in [StorageMode::Owned, StorageMode::Automatic] {
            std::fs::write(&path, zero_image(8, &[])).unwrap();
            let mut backend = LibEphemerisBackend::from_selection(
                LebSourceSelection::File(path.clone()),
                LebValidationPolicy::default(),
                storage,
            )
            .unwrap();
            let read = |backend: &LibEphemerisBackend| {
                backend.retained_images()[0].eval_body_any(2, 1.25).is_ok()
            };
            assert!(read(&backend));
            let touched = std::time::SystemTime::now() + std::time::Duration::from_secs(10);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .and_then(|file| file.set_modified(touched))
                .unwrap();
            backend.release_data_cache();
            assert_eq!(read(&backend), matches!(storage, StorageMode::Owned));
            // An open backend is not opened again.
            backend.reopen().unwrap();
            assert_eq!(read(&backend), matches!(storage, StorageMode::Owned));
            backend.close();
            backend.reopen().unwrap();
            assert!(read(&backend));
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn an_injected_environment_selects_the_reader_alone() {
        for (reader, copies) in [
            (None, false),
            (Some("indexed"), false),
            (Some(" owned "), true),
        ] {
            let storage = StorageMode::for_reader(reader);
            assert_eq!(
                matches!(storage, StorageMode::Owned),
                copies || !cfg!(unix),
                "{reader:?}"
            );
        }
        // The constructors take it from there, whatever the process has set.
        let directory =
            std::env::temp_dir().join(format!("kerykeion-reader-{}", std::process::id()));
        std::fs::create_dir_all(directory.join("leb")).unwrap();
        for group in ["core", "asteroids", "exotics", "apogee"] {
            let file = directory.join(format!("leb/base_{group}.leb2"));
            std::fs::write(file, zero_image(8, &[])).unwrap();
        }
        for (reader, copies) in [
            (None, !cfg!(unix)),
            (Some("indexed"), !cfg!(unix)),
            (Some("owned"), true),
        ] {
            let env = crate::backend::libephemeris::LebDiscoveryEnv {
                data_dir: Some(directory.to_string_lossy().into_owned()),
                precision: Some("base".into()),
                // Every field is named, as in callers that would not compile
                // with a new one.
                config_file: None,
                mode: None,
                home: None,
            };
            for discover in [
                LibEphemerisBackend::with_discovered_setup_in_with_reader,
                LibEphemerisBackend::with_discovered_cumulative_setup_in_with_reader,
            ] {
                let validation = LebValidationPolicy::default();
                let backend = discover(Default::default(), &env, validation, reader).unwrap();
                assert_eq!(backend.memory_usage().0 > 0, copies, "{reader:?}");
            }
        }
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn reopening_keeps_the_reader_of_the_first_selection() {
        let directory =
            std::env::temp_dir().join(format!("kerykeion-reopen-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("selected.leb2");
        for storage in [StorageMode::Owned, StorageMode::Automatic] {
            let copies = matches!(storage, StorageMode::Owned);
            std::fs::write(&path, zero_image(8, &[])).unwrap();
            let mut backend = LibEphemerisBackend::from_selection(
                LebSourceSelection::File(path.clone()),
                LebValidationPolicy::default(),
                storage,
            )
            .unwrap();
            for _ in 0..2 {
                assert_eq!(backend.memory_usage().0 > 0, copies);
                backend.close();
                // An atomic replacement is a new file at the same path.
                let replacement = directory.join("replacement");
                std::fs::write(&replacement, zero_image(8, &[])).unwrap();
                std::fs::rename(&replacement, &path).unwrap();
                backend.reopen().unwrap();
            }
            assert_eq!(backend.memory_usage().0 > 0, copies);
        }
        std::fs::remove_dir_all(directory).unwrap();
    }
}
