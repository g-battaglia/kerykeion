//! Mapped selection/reopen/admission regressions. Never truncate a live inode.
use super::*;

#[test]
fn mapped_all_selection_shapes_preserve_storage_policy_and_budget() {
    let dir = Scratch::new();
    let mut manifest = BTreeMap::new();
    let bytes = synthetic_chunked_image(1.0, 2);
    for tier in ["base", "medium", "extended"] {
        for group in ["core", "asteroids", "exotics", "apogee"] {
            let path = dir.0.join(format!("{tier}_{group}.leb2"));
            std::fs::write(&path, &bytes).unwrap();
            manifest.insert(
                path.clone(),
                libephemeris_core::download::file_sha256(&path).unwrap(),
            );
        }
    }
    let options = LebDiscoveryOptions {
        tier: Some("medium".into()),
        directory: Some(dir.0.clone()),
        toml_file: None,
    };
    let env = LebDiscoveryEnv {
        mode: Some("auto".into()),
        ..Default::default()
    };
    let selections = [
        (LebSourceSelection::File(dir.0.join("base_core.leb2")), 1),
        (
            LebSourceSelection::Directory {
                directory: dir.0.clone(),
                tier: "extended".into(),
            },
            4,
        ),
        (
            LebSourceSelection::Cumulative {
                directory: dir.0.clone(),
                active_tier: "extended".into(),
            },
            12,
        ),
        (
            LebSourceSelection::Discovered {
                options: options.clone(),
                env: env.clone(),
            },
            4,
        ),
        (LebSourceSelection::DiscoveredCumulative { options, env }, 8),
    ];
    for (selection, count) in selections {
        for policy in [
            LebValidationPolicy::Compatible,
            LebValidationPolicy::StrictManifest(manifest.clone()),
        ] {
            let before = validation::hash_calls();
            // SAFETY: all fixtures are immutable until this backend and clones drop.
            let mut backend = unsafe {
                LibEphemerisBackend::with_immutable_release(selection.clone(), policy.clone())
            }
            .unwrap();
            let hash_per_open = if matches!(policy, LebValidationPolicy::Compatible) {
                0
            } else {
                count
            };
            assert_eq!(validation::hash_calls() - before, hash_per_open);
            assert_eq!(backend.mapped_file_bytes(), count * bytes.len());
            assert_eq!(backend.memory_usage().0, 0);
            assert_eq!(
                backend.memory_usage().2,
                count * libephemeris_core::leb::DEFAULT_CHUNK_CACHE_BYTES
            );
            let mode = backend.lifecycle.requested_mode();
            let ctx = backend.base_context().unwrap();
            for ((_, file, _), clone) in backend.bound_images().zip(ctx.leb_files()) {
                assert_eq!(
                    file.bytes().unwrap().as_ptr(),
                    clone.bytes().unwrap().as_ptr()
                );
                clone.eval_body_any(0, 1.25).unwrap();
            }
            backend.leb_inventory().unwrap();
            backend.diagnostics();
            assert_eq!(validation::hash_calls() - before, hash_per_open);
            assert!(backend.retained_chunk_index_bytes() > 0);
            backend.set_decoded_cache_budget(0).unwrap();
            backend.release_data_cache();
            assert_eq!(backend.memory_usage(), (0, 0, 0));
            assert!(backend.retained_chunk_index_bytes() > 0);
            backend.close();
            assert_eq!(backend.mapped_file_bytes(), 0);
            for file in ctx.leb_files() {
                assert!(file.eval_body_any(0, 1.25).is_ok());
            }
            backend.reopen().unwrap();
            assert_eq!(backend.lifecycle.requested_mode(), mode);
            assert_eq!(backend.mapped_file_bytes(), count * bytes.len());
            assert_eq!(backend.memory_usage(), (0, 0, 0));
            assert_eq!(backend.retained_chunk_index_bytes(), 0);
            assert_eq!(validation::hash_calls() - before, 2 * hash_per_open);
        }
    }
}

#[cfg(unix)]
#[test]
fn mapped_atomic_release_update_and_failed_reopen_keep_old_clone_valid() {
    let dir = Scratch::new();
    let path = dir.0.join("base_core.leb2");
    std::fs::write(&path, synthetic_chunked_image(1.0, 1)).unwrap();
    let before = validation::hash_calls();
    // SAFETY: updates below always rename a different inode into place.
    let mut backend = unsafe {
        LibEphemerisBackend::with_immutable_release(
            LebSourceSelection::File(path.clone()),
            LebValidationPolicy::Compatible,
        )
    }
    .unwrap();
    let old = backend.image.as_ref().unwrap().clone();
    let expected = old.eval_body_any(0, 1.25).unwrap();
    let next = dir.0.join("new-release");
    std::fs::write(&next, synthetic_chunked_image(2.0, 2)).unwrap();
    std::fs::rename(&next, &path).unwrap();
    backend.release_data_cache();
    assert_eq!(old.eval_body_any(0, 1.25).unwrap(), expected);
    backend.close();
    backend.reopen().unwrap();
    assert_eq!(backend.retained_chunk_index_bytes(), 0);
    assert_ne!(
        backend
            .image
            .as_ref()
            .unwrap()
            .eval_body_any(0, 1.25)
            .unwrap(),
        expected
    );
    backend.close();
    std::fs::write(&next, b"corrupt").unwrap();
    std::fs::rename(&next, &path).unwrap();
    assert!(backend.reopen().is_err());
    assert!(!backend.is_serving());
    assert_eq!(backend.mapped_file_bytes(), 0);
    old.cool();
    assert_eq!(old.eval_body_any(0, 1.25).unwrap(), expected);
    assert_eq!(validation::hash_calls(), before);
}

#[test]
fn strict_mapping_rejects_digest_mismatch_and_strict_copy_stays_a_snapshot() {
    let dir = Scratch::new();
    let path = dir.0.join("base_core.leb2");
    std::fs::write(&path, synthetic_image(1.0)).unwrap();
    let digest = libephemeris_core::download::file_sha256(&path).unwrap();
    let owned = LibEphemerisBackend::with_leb_file_with_validation(
        path.clone(),
        LebValidationPolicy::StrictManifest(BTreeMap::from([(path.clone(), digest)])),
    )
    .unwrap();
    let expected = owned.image.as_ref().unwrap().bytes().unwrap().to_vec();
    let policy =
        LebValidationPolicy::StrictManifest(BTreeMap::from([(path.clone(), "0".repeat(64))]));
    // SAFETY: the mapping is dropped by failed admission before the write below.
    assert!(
        unsafe {
            LibEphemerisBackend::with_immutable_release(
                LebSourceSelection::File(path.clone()),
                policy,
            )
        }
        .is_err()
    );
    std::fs::write(&path, synthetic_image(2.0)).unwrap();
    assert_eq!(owned.image.as_ref().unwrap().bytes().unwrap(), expected);
    assert_eq!(owned.mapped_file_bytes(), 0);
    assert!(owned.memory_usage().0 > 0);
}

/// An explicitly selected file is read by blocks, with the values and the
/// errors of the whole-file copy that a strict manifest still makes.
#[test]
fn explicit_file_is_not_copied_and_keeps_values_and_errors() {
    if crate::backend::libephemeris::storage::copies_selected_files() {
        return;
    }
    let dir = Scratch::new();
    let path = dir.0.join("base_core.leb2");
    std::fs::write(&path, synthetic_image(1.0)).unwrap();
    let digest = libephemeris_core::download::file_sha256(&path).unwrap();
    let strict = LebValidationPolicy::StrictManifest(BTreeMap::from([(path.clone(), digest)]));
    let bounded = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    let copied = LibEphemerisBackend::with_leb_file_with_validation(path.clone(), strict).unwrap();
    assert_eq!(bounded.memory_usage().0, 0);
    assert!(copied.memory_usage().0 > 0);
    let indexed_default = libephemeris_core::leb::IndexedLimits::default().cache_bytes;
    assert_eq!(bounded.memory_usage().2, indexed_default);
    let evaluate = |backend: &LibEphemerisBackend| {
        backend
            .image
            .as_ref()
            .unwrap()
            .eval_body_any(0, 1.25)
            .unwrap()
    };
    assert_eq!(evaluate(&bounded), evaluate(&copied));

    let missing = dir.0.join("absent.leb2");
    let error = LibEphemerisBackend::with_leb_file(missing).err().unwrap();
    assert!(error.to_string().contains("cannot read LEB image"));
    std::fs::write(&path, b"corrupt").unwrap();
    let error = LibEphemerisBackend::with_leb_file(path).err().unwrap();
    assert!(error.to_string().contains("cannot decode"));
}
