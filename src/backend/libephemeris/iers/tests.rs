//! Exercise IERS file admission with temporary synthetic tables and no network.

use super::super::memory::synthetic_chunked_image;
use super::*;
use libephemeris_core::leb::IndexedLimits;
use std::fs;
use std::sync::Arc;

/// Own a fresh test directory without reading or mutating any installed tables.
struct Tables(IersBinding);

impl Tables {
    /// Build a minimal IERS-format release with one row in each table.
    fn new() -> Self {
        let directory = std::env::temp_dir().join(format!(
            "kerykeion-iers-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&directory).unwrap();
        let table = |filename: &str, data: &str| {
            fs::write(directory.join(filename), data).unwrap();
            IersTable {
                sha256: snapshot_sha256(data.as_bytes()),
                rows: 1,
            }
        };
        let finals = format!("00 1 1 51544.00{:42}I{:10.6}\n", "", 0.35);
        let manifest = IersManifest {
            finals: table(FINALS_CACHE_FILENAME, &finals),
            leap_seconds: table(LEAP_SECONDS_CACHE_FILENAME, "51179.0 1 1 1999 32\n"),
            delta_t: table(DELTA_T_CACHE_FILENAME, "2000 1 1 63.82\n"),
        };
        Self(IersBinding {
            directory,
            manifest,
        })
    }

    /// Supply all four Base groups as independent immutable test files.
    fn images(&self) -> BTreeMap<PathBuf, String> {
        let bytes = synthetic_chunked_image(1.0, 2);
        let digest = snapshot_sha256(&bytes).to_uppercase();
        ["core", "asteroids", "exotics", "apogee"]
            .into_iter()
            .map(|group| {
                let path = self.0.directory.join(format!("base_{group}.leb2"));
                fs::write(&path, &bytes).unwrap();
                (path, digest.clone())
            })
            .collect()
    }

    /// Admit a positional release without any owner or network configuration.
    fn indexed(&self, images: BTreeMap<PathBuf, String>) -> Result<LibEphemerisBackend> {
        LibEphemerisBackend::with_indexed_cumulative_leb_and_iers(
            self.0.directory.clone(),
            "base",
            images,
            self.0.directory.clone(),
            self.0.manifest.clone(),
        )
    }
}

impl Drop for Tables {
    /// Remove only the directory created by this fixture.
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0.directory).unwrap();
    }
}

/// A replacement pathname must not change existing calculations or evade readmission.
#[test]
fn indexed_release_preserves_descriptors_and_rechecks_both_manifests() {
    let tables = Tables::new();
    let mut backend = tables.indexed(tables.images()).unwrap();
    let context = backend.base_context().unwrap();
    assert!(context.effective_iers_delta_t());
    assert_eq!(context.leb_files().len(), 4);
    assert_eq!(
        backend.memory_usage(),
        (0, 0, 4 * IndexedLimits::default().cache_bytes)
    );
    assert_eq!(backend.mapped_file_bytes(), 0);
    for (_, image, reviewed) in backend.bound_images() {
        assert!(reviewed && image.indexed_resource_usage().is_some());
    }
    let path = tables.0.directory.join("base_core.leb2");
    let original = path.with_extension("original");
    backend.set_decoded_cache_budget(0).unwrap();
    backend.close();
    fs::rename(&path, &original).unwrap();
    fs::write(&path, synthetic_chunked_image(2.0, 2)).unwrap();
    // First coefficient read happens after replacement, with no decoded cache.
    let old = &context.leb_files()[0];
    assert_eq!(old.eval_body_any(0, 1.25).unwrap().0, vec![1.0; 3]);
    assert!(
        matches!(backend.reopen(), Err(KerykeionError::BackendFailure(reason))
        if reason.contains("digest mismatch"))
    );
    assert!(!backend.is_serving());
    fs::remove_file(&path).unwrap();
    fs::rename(original, &path).unwrap();
    backend.reopen().unwrap();
    assert_eq!(backend.memory_usage(), (0, 0, 0));
    assert!(
        backend
            .bound_images()
            .all(|(_, file, _)| file.indexed_resource_usage().is_some())
    );
    backend.close();
    fs::remove_file(tables.0.directory.join(DELTA_T_CACHE_FILENAME)).unwrap();
    assert!(matches!(
        backend.reopen(),
        Err(KerykeionError::IoError { .. })
    ));
    assert!(!backend.is_serving());
}

/// Strict admission covers companions as well as the first image; no owned retry.
#[test]
fn indexed_companions_require_valid_identities_and_readable_files() {
    let tables = Tables::new();
    let images = tables.images();
    let path = tables.0.directory.join("base_apogee.leb2");
    let non_hex = "z".repeat(64);
    for replacement in [None, Some("abc"), Some(non_hex.as_str())] {
        let mut invalid = images.clone();
        invalid.remove(&path);
        if let Some(value) = replacement {
            invalid.insert(path.clone(), value.to_owned());
        }
        assert!(
            matches!(tables.indexed(invalid), Err(KerykeionError::InvalidConfiguration(reason))
            if reason.contains("base_apogee.leb2"))
        );
    }
    fs::remove_file(path).unwrap();
    let Err(error @ KerykeionError::IoError { .. }) = tables.indexed(images) else {
        panic!("a missing companion must fail positional admission");
    };
    assert!(matches!(
        super::super::mapping::native_cause(&error),
        Some(super::super::LebError::LebFileNotFound { .. })
    ));
}

/// The current snapshot survives file removal; a new binding must fail instead.
#[test]
fn admitted_generation_is_shared_and_never_rereads_files() {
    let tables = Tables::new();
    let mut context = EphemerisContext::new();
    tables.0.attach(&mut context).unwrap();
    assert!(context.effective_iers_delta_t());
    assert!(!context.effective_iers_auto_download());
    let rows = context.iers_source().loaded_row_snapshot().unwrap();
    let counts = rows.counts();
    assert_eq!(
        (counts.finals, counts.leap_seconds, counts.delta_t),
        (1, 1, 1)
    );
    fs::remove_file(tables.0.directory.join(LEAP_SECONDS_CACHE_FILENAME)).unwrap();
    let mut next = context.clone();
    next.reset_session();
    assert!(matches!(
        tables.0.attach(&mut next),
        Err(KerykeionError::IoError { .. })
    ));
    assert!(Arc::ptr_eq(
        &rows,
        &next.iers_source().loaded_row_snapshot().unwrap()
    ));
}

/// Digest agreement alone must not qualify built-in leap seconds as file rows.
#[test]
fn authenticated_garbage_cannot_select_the_bundled_leap_table() {
    let mut tables = Tables::new();
    let bad = b"not an IERS table\n";
    fs::write(tables.0.directory.join(LEAP_SECONDS_CACHE_FILENAME), bad).unwrap();
    tables.0.manifest.leap_seconds = IersTable {
        sha256: snapshot_sha256(bad),
        rows: IersDataSnapshot::from_texts(None, None, None)
            .counts()
            .leap_seconds,
    };
    let mut context = EphemerisContext::new();
    assert!(
        matches!(tables.0.attach(&mut context), Err(KerykeionError::BackendFailure(reason))
        if reason.contains(LEAP_SECONDS_CACHE_FILENAME) && reason.contains("parsed 0"))
    );
    assert!(context.iers_source().loaded_row_snapshot().is_none());
}

/// Reject changed bytes or dropped records before publishing a new generation.
#[test]
fn digest_and_row_count_are_independent_requirements() {
    let tables = Tables::new();
    for key in [
        FINALS_CACHE_FILENAME,
        LEAP_SECONDS_CACHE_FILENAME,
        DELTA_T_CACHE_FILENAME,
    ] {
        for wrong_digest in [true, false] {
            let mut binding = tables.0.clone();
            let table = match key {
                FINALS_CACHE_FILENAME => &mut binding.manifest.finals,
                LEAP_SECONDS_CACHE_FILENAME => &mut binding.manifest.leap_seconds,
                _ => &mut binding.manifest.delta_t,
            };
            if wrong_digest {
                table.sha256 = "0".repeat(64);
            } else {
                table.rows += 1;
            }
            let mut context = EphemerisContext::new();
            assert!(
                matches!(binding.attach(&mut context), Err(KerykeionError::BackendFailure(reason))
                if reason.contains(key))
            );
            assert!(context.iers_source().loaded_row_snapshot().is_none());
        }
    }
}
