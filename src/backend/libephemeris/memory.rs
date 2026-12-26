//! Memory, policy propagation and lifecycle regressions (same-engine evidence).
use super::*;
use crate::backend::diagnostics::{DiagnosticsService, LebInventoryService};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

#[allow(unsafe_code)] // Scratch fixtures establish the explicit immutable-file boundary.
mod mapped;

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/leb-memory-tests")
            .join(format!(
                "{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

/// Hand-packed LEB1 constant image, valid regardless of extension. No external
/// astronomical coefficients or reference outputs are stored.
fn synthetic_image(generation: f64) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"LEB1");
    for value in [1_u32, 1, 1] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    for value in [0.0_f64, 2.0, generation] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes.extend_from_slice(&[0; 20]);
    for value in [0_u32, 0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    for value in [88_u64, 52] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    for value in [0_u32, 0, 1] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    for value in [0.0_f64, 2.0, 2.0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    for value in [1_u32, 3] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&140_u64.to_le_bytes());
    for value in [1.0_f64, 0.0, 1.0, 0.0, 1.0, 0.0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

/// Owned constant coefficients in LEB2 v2 with a raw-block Zstandard frame.
/// A tiny hand-packed uncompressed frame avoids a new test-only dependency.
pub(super) fn synthetic_chunked_image(generation: f64, chunks: u32) -> Vec<u8> {
    let mut bytes = synthetic_image(generation);
    bytes.truncate(140);
    bytes[..4].copy_from_slice(b"LEB2");
    bytes[4..8].copy_from_slice(&2_u32.to_le_bytes());
    bytes[40..44].copy_from_slice(&1_u32.to_le_bytes()); // Zstandard
    bytes[80..88].copy_from_slice(&68_u64.to_le_bytes());
    bytes[96..100].copy_from_slice(&chunks.to_le_bytes());
    let interval = 2.0 / f64::from(chunks);
    bytes[116..124].copy_from_slice(&interval.to_le_bytes());
    bytes[132..140].copy_from_slice(&156_u64.to_le_bytes());
    bytes.extend_from_slice(&0_u64.to_le_bytes());
    bytes.extend_from_slice(&(48 * u64::from(chunks)).to_le_bytes());
    bytes.extend_from_slice(&chunks.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes.extend_from_slice(&1_f32.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    let raw: Vec<_> = [generation, 0.0, generation, 0.0, generation, 0.0]
        .into_iter()
        .flat_map(f64::to_le_bytes)
        .collect();
    let shuffled = libephemeris_core::leb::shuffle_bytes(&raw).unwrap();
    // Single-segment frame, 48-byte content size, one last raw block.
    let mut frame = vec![0x28, 0xb5, 0x2f, 0xfd, 0x20, 48, 0x81, 0x01, 0x00];
    frame.extend(shuffled);
    let mut blob_at = 156 + 16 + 48 * u64::from(chunks);
    for chunk in 0..chunks {
        bytes.extend_from_slice(&(f64::from(chunk) * interval).to_le_bytes());
        bytes.extend_from_slice(&(f64::from(chunk + 1) * interval).to_le_bytes());
        for value in [blob_at, frame.len() as u64, 48] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&chunk.to_le_bytes());
        bytes.extend_from_slice(&1_u32.to_le_bytes());
        blob_at += frame.len() as u64;
    }
    for _ in 0..chunks {
        bytes.extend_from_slice(&frame);
    }
    bytes
}

#[test]
fn reopen_same_path_uses_new_directories_and_old_clone_keeps_its_snapshot() {
    let dir = Scratch::new();
    let path = dir.0.join("base_core.leb2");
    std::fs::write(&path, synthetic_chunked_image(1.0, 1)).unwrap();
    let before = validation::hash_calls();
    let mut backend = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    let old = backend.image.as_ref().unwrap().clone();
    let first = old.eval_body_any(0, 1.25).unwrap();
    let old_metadata = old.retained_chunk_index_bytes();
    assert!(old_metadata > 0);
    assert_eq!(backend.retained_chunk_index_bytes(), old_metadata);
    backend.close();
    assert_eq!(backend.retained_chunk_index_bytes(), 0);
    std::fs::write(&path, synthetic_chunked_image(2.0, 2)).unwrap();
    backend.reopen().unwrap();
    assert_eq!(backend.retained_chunk_index_bytes(), 0);
    let fresh = backend.image.as_ref().unwrap();
    assert_eq!(fresh.eval_body_any(0, 1.25).unwrap().0, vec![2.0; 3]);
    assert_ne!(fresh.eval_body_any(0, 1.25).unwrap(), first);
    assert_eq!(old.eval_body_any(0, 1.25).unwrap(), first);
    assert!(backend.retained_chunk_index_bytes() > 0);
    backend.reset_session().unwrap();
    backend.release_data_cache();
    assert!(backend.retained_chunk_index_bytes() > 0);
    backend.close();
    std::fs::write(&path, b"corrupt").unwrap();
    assert!(backend.reopen().is_err());
    assert_eq!(backend.retained_chunk_index_bytes(), 0);
    assert_eq!(old.retained_chunk_index_bytes(), old_metadata);
    assert_eq!(validation::hash_calls(), before);
}

#[test]
fn compatible_metadata_reset_reopen_never_hash_and_contexts_share_bytes() {
    let dir = Scratch::new();
    let path = dir.0.join("ephemeris_base_planets.leb");
    std::fs::write(&path, synthetic_image(1.0)).unwrap();
    let before = validation::hash_calls();
    let mut backend = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    let index = std::ptr::from_ref(backend.image.as_ref().unwrap().index().unwrap());
    assert_eq!(backend.retained_chunk_index_bytes(), 0); // LEB1 has no chunk directories
    for _ in 0..100 {
        let ctx = backend.base_context().unwrap();
        assert_eq!(ctx.tier(), Tier::Base);
        assert!(std::ptr::eq(ctx.leb_files()[0].index().unwrap(), index));
        let other = backend.context_for(Some((SIDM_LAHIRI, 0.0, 0.0))).unwrap();
        assert!(std::ptr::eq(other.leb_files()[0].index().unwrap(), index));
        assert_ne!(other.sidereal(), ctx.sidereal());
        backend.diagnostics();
        backend.leb_inventory().unwrap();
    }
    backend.reset_session().unwrap();
    backend.reset_session().unwrap();
    // Blocks are read from the open file unless whole copies were requested.
    let copies = super::storage::copies_selected_files();
    assert_eq!(backend.memory_usage().0 > 0, copies);
    backend.close();
    backend.close();
    assert_eq!(backend.memory_usage(), (0, 0, 0));
    std::fs::write(&path, synthetic_image(2.0)).unwrap();
    backend.reopen().unwrap();
    assert_eq!(
        backend.validation_policy(),
        &LebValidationPolicy::Compatible
    );
    backend.close();
    std::fs::write(&path, b"corrupt").unwrap();
    assert!(backend.reopen().is_err());
    assert!(!backend.is_serving());
    assert_eq!(validation::hash_calls(), before);
}

#[test]
fn strict_policy_covers_companions_discovery_and_reopen() {
    let dir = Scratch::new();
    let mut manifest = BTreeMap::new();
    for group in ["core", "asteroids", "exotics", "apogee"] {
        let path = dir.0.join(format!("base_{group}.leb2"));
        std::fs::write(&path, synthetic_image(1.0)).unwrap();
        manifest.insert(
            path.clone(),
            libephemeris_core::download::file_sha256(&path).unwrap(),
        );
    }
    let policy = LebValidationPolicy::StrictManifest(manifest.clone());
    let before = validation::hash_calls();
    let mut backend = LibEphemerisBackend::with_discovered_setup_in_with_validation(
        LebDiscoveryOptions {
            tier: Some("base".into()),
            directory: Some(dir.0.clone()),
            toml_file: None,
        },
        &LebDiscoveryEnv::default(),
        policy.clone(),
    )
    .unwrap();
    assert_eq!(validation::hash_calls() - before, 4);
    assert_eq!(backend.validation_policy(), &policy);
    assert!(backend.bound_images().all(|(_, _, reviewed)| reviewed));
    backend.close();
    backend.reopen().unwrap();
    assert_eq!(validation::hash_calls() - before, 8);
    backend.close();
    std::fs::write(dir.0.join("base_asteroids.leb2"), synthetic_image(2.0)).unwrap();
    assert!(
        backend
            .reopen()
            .unwrap_err()
            .to_string()
            .contains("digest mismatch")
    );
    assert!(!backend.is_serving());
    assert_eq!(backend.memory_usage(), (0, 0, 0));
    manifest.remove(&dir.0.join("base_apogee.leb2"));
    assert!(
        LibEphemerisBackend::with_leb_directory_with_validation(
            dir.0.clone(),
            "base",
            LebValidationPolicy::StrictManifest(manifest)
        )
        .is_err()
    );
}

/// Measure exact cache counters without reading or changing another test's cache.
#[test]
fn real_requests_reuse_bounded_cache_across_contexts() {
    // The SDK shares the bundled reader across the process. Concurrent reads
    // change its hit count, and setting its budget to zero affects every clone.
    const CHILD: &str = "KERYKEION_TEST_ISOLATED_LEB_CACHE";
    const TEST: &str =
        "backend::libephemeris::memory::real_requests_reuse_bounded_cache_across_contexts";
    if std::env::var_os(CHILD).is_none() {
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", TEST, "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        // A stale filter that runs zero tests must not count as a pass.
        assert!(
            result.status.success() && String::from_utf8_lossy(&result.stdout).contains(CHILD),
            "isolated cache check failed: {result:?}"
        );
        return;
    }

    /// Check that the backend can be shared by independent callers.
    fn send_sync<T: Send + Sync>() {}
    send_sync::<LibEphemerisBackend>();
    let mut backend = LibEphemerisBackend::with_default_leb_file().unwrap();
    let context = backend.base_context().unwrap();
    // Native discovery may mix bundled and external images. Each image has
    // its own cache limit; indexed readers also share an SDK resource ceiling.
    let expected_limit: usize = context
        .leb_files()
        .iter()
        .map(|image| {
            if image.indexed_resource_usage().is_some() {
                libephemeris_core::leb::IndexedLimits::default().cache_bytes
            } else if image.allocated_image_bytes() > 0 {
                libephemeris_core::leb::DEFAULT_CHUNK_CACHE_BYTES
            } else {
                // The bundled image retains less than a copied file.
                512 * 1024
            }
        })
        .sum();
    // Embedded coefficient bytes do not allocate an owned image, but their
    // decoded chunks still occupy the same bounded cache as disk-backed data.
    let owned_capacity: usize = context
        .leb_files()
        .iter()
        .map(LebFile::allocated_image_bytes)
        .sum();
    let first = crate::backend::libephemeris::primary_session(context)
        .unwrap()
        .calc_ut(2451545.0, 0, FLG_SWIEPH | FLG_SPEED)
        .unwrap();
    let after = backend.decoded_cache_stats();
    for _ in 0..30 {
        let context = backend.base_context().unwrap();
        let next = crate::backend::libephemeris::primary_session(context)
            .unwrap()
            .calc_ut(2451545.0, 0, FLG_SWIEPH | FLG_SPEED)
            .unwrap();
        assert_eq!(
            first.values.map(f64::to_bits),
            next.values.map(f64::to_bits)
        );
        assert_eq!(first.returned_flags, next.returned_flags);
    }
    let metadata = backend.retained_chunk_index_bytes();
    assert!(metadata > 0);
    let later = backend.decoded_cache_stats();
    assert!(later.0 > after.0);
    assert_eq!(later.1, after.1);
    let (images, resident, limit) = backend.memory_usage();
    assert_eq!(images, owned_capacity);
    assert!(resident > 0 && resident <= limit);
    assert_eq!(limit, expected_limit);
    backend.reset_session().unwrap();
    assert_eq!(backend.decoded_cache_stats(), later);
    backend.release_data_cache();
    assert_eq!(backend.memory_usage().1, 0);
    assert_eq!(backend.retained_chunk_index_bytes(), metadata);
    backend.set_decoded_cache_budget(0).unwrap();
    assert_eq!(backend.memory_usage().2, 0);
    assert_eq!(backend.retained_chunk_index_bytes(), metadata);
    backend.close();
    assert_eq!(backend.memory_usage(), (0, 0, 0));
    assert_eq!(backend.retained_chunk_index_bytes(), 0);
    backend.reopen().unwrap();
    assert_eq!(backend.memory_usage().2, 0);
    assert_eq!(backend.retained_chunk_index_bytes(), 0);
    println!("{CHILD}");
}
