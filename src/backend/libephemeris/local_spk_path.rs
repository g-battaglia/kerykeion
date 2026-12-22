//! Local minor-SPK discovery over the producer's existing registry owner.
//!
//! A path selection can discover local bodies before the first main kernel is
//! acquired. Retain those immutable images here, then attach their validated
//! registrations to the same configured NativeJpl owner without another read.
//! This does not change the explicitly selected main image, dataset, tier,
//! network policy or default engine, and introduces no download or calculation.

use super::LibEphemerisBackend;
use crate::foundation::error::{KerykeionError, Result};
use libephemeris_core::spk::SpkRegistry;
use std::path::Path;

/// Native pending registrations for one public path configuration.
///
/// The producer owns discovery, known-body matching, wider-span replacement
/// and malformed-file refusal. Images are immutable native owners; attaching
/// them shares their existing bytes/cache and does not revalidate or reread.
/// The caller owns lifetime and reset/close policy. No source label or
/// successful numerical result is manufactured by registration.
#[derive(Debug, Default)]
pub struct LocalSpkRegistry {
    registry: SpkRegistry,
}

impl LocalSpkRegistry {
    /// Discover known minor bodies locally, retaining preceding registrations.
    ///
    /// The existing producer scan skips malformed/unreadable files and admits
    /// missing directories. Its only top-level failure is directory listing;
    /// the public caller owns the Source best-effort exception/log boundary.
    /// Path spelling is supplied by the binding, without environment discovery,
    /// canonicalization, network access, kernel fallback or a main-file open.
    pub fn discover(&mut self, path: &Path) -> Result<()> {
        libephemeris_core::spk::discover_local_spks(&mut self.registry, path)
            .map(|_| ())
            .map_err(discovery_error)
    }

    /// Discover directly in an already open NativeJpl registry.
    ///
    /// The native scanner compares candidates against that actual owner's
    /// existing registrations, including its wider-span rule. Retain the resulting
    /// known-minor registrations in this pending owner without rereading images.
    /// Other modes/closed owners return false so the caller can use pre-bind
    /// discovery instead. No second span chooser, calculation or main-image
    /// selection occurs here. The caller converts paths before borrowing owners.
    pub fn discover_attached(
        &mut self,
        backend: &mut LibEphemerisBackend,
        path: &Path,
    ) -> Result<bool> {
        let Some(context) = backend.native_jpl_context.as_mut() else {
            return Ok(false);
        };
        libephemeris_core::spk::discover_local_spks(context.spk_registry_mut(), path)
            .map_err(discovery_error)?;
        for &(body, _, _) in libephemeris_core::constants::SPK_BODY_NAME_MAP {
            if context.spk_registry().body_info(body).is_some() {
                self.registry
                    .retain_registration_from(context.spk_registry(), body)
                    .map_err(retain_error)?;
            }
        }
        Ok(true)
    }

    /// Attach validated minor registrations to an actual open NativeJpl owner.
    ///
    /// Other selected modes and closed owners return false without mutation.
    /// Each registration retains its exact image/cache through the producer's
    /// no-read ownership primitive. The same mutable backend remains selected;
    /// its main image and source identity are unchanged. Native invariant errors
    /// remain errors, never an invented successful attachment or retry.
    pub fn attach_to(&self, backend: &mut LibEphemerisBackend) -> Result<bool> {
        let Some(context) = backend.native_jpl_context.as_mut() else {
            return Ok(false);
        };
        for body in self.registry.registered_bodies() {
            context
                .spk_registry_mut()
                .retain_registration_from(&self.registry, body.body)
                .map_err(retain_error)?;
        }
        Ok(true)
    }
}

/// Preserve the native discovery failure for the caller's narrow IO boundary.
/// Only the existing native scan can produce this value; no text is classified.
fn discovery_error(error: libephemeris_core::errors::Error) -> KerykeionError {
    KerykeionError::BackendFailure(format!("local SPK discovery failed: {error}"))
}

/// Retain the native invariant failure without a retry or alternate registry.
fn retain_error(error: libephemeris_core::errors::Error) -> KerykeionError {
    KerykeionError::BackendFailure(format!("cannot retain local SPK registration: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DataIdentityService;
    use crate::backend::libephemeris::{LebDiscoveryEnv, LebDiscoveryOptions};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// One temporary metadata container, removed even when a test assertion fails.
    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "kerykeion-local-spk-metadata-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Write NAIF DAF/SPK header and one descriptor, with no orbital coefficients.
    /// Addresses are one-based double words; coverage is ephemeris seconds past
    /// J2000. Registration reads descriptors only: no state is evaluated here.
    fn descriptor(path: &Path, target: i32, span: f64) {
        use libephemeris_core::spk::{RECORD_BYTES, SPK_FILE_ID, SPK_ND, SPK_NI};
        let mut bytes = vec![0_u8; 4 * RECORD_BYTES];
        bytes[..8].copy_from_slice(SPK_FILE_ID);
        bytes[8..12].copy_from_slice(&SPK_ND.to_le_bytes());
        bytes[12..16].copy_from_slice(&SPK_NI.to_le_bytes());
        bytes[76..80].copy_from_slice(&2_i32.to_le_bytes());
        bytes[80..84].copy_from_slice(&2_i32.to_le_bytes());
        bytes[84..88].copy_from_slice(&386_i32.to_le_bytes());
        bytes[88..96].copy_from_slice(b"LTL-IEEE");
        bytes[RECORD_BYTES + 16..RECORD_BYTES + 24].copy_from_slice(&1_f64.to_le_bytes());
        let summary = RECORD_BYTES + 24;
        bytes[summary..summary + 8].copy_from_slice(&(-span).to_le_bytes());
        bytes[summary + 8..summary + 16].copy_from_slice(&span.to_le_bytes());
        for (index, value) in [target, 0, 1, 2, 385, 385].into_iter().enumerate() {
            let at = summary + 16 + 4 * index;
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        std::fs::write(path, bytes).unwrap();
    }

    /// Bind a metadata-only main image through the actual discovery constructor.
    fn backend(directory: &Path) -> LibEphemerisBackend {
        std::fs::create_dir_all(directory).unwrap();
        descriptor(&directory.join("de440.bsp"), 10, 10.0);
        LibEphemerisBackend::with_discovered_setup_in(
            LebDiscoveryOptions {
                directory: Some(directory.to_owned()),
                tier: Some("medium".into()),
                ..Default::default()
            },
            &LebDiscoveryEnv {
                mode: Some("skyfield".into()),
                ..Default::default()
            },
        )
        .expect("actual native owner must admit the metadata descriptor")
    }

    #[test]
    fn local_spk_attachment_retains_metadata_after_input_is_removed() {
        let directory = Directory::new();
        let minor_dir = directory.0.join("minor");
        std::fs::create_dir_all(&minor_dir).unwrap();
        let (body, _, naif) = libephemeris_core::constants::SPK_BODY_NAME_MAP[0];
        let minor = minor_dir.join("minor.bsp");
        descriptor(&minor, naif, 1.0);
        let mut pending = LocalSpkRegistry::default();
        pending.discover(&minor_dir).unwrap();
        let discovered = pending
            .registry
            .body_info(body)
            .expect("native known minor mapping");
        assert_eq!(discovered.naif_id, naif);
        let mut backend = backend(&directory.0.join("main"));
        let identity = backend.data_identity();
        // The main constructor registers raw NAIF targets, not Swiss body IDs.
        const MAIN_SUN_NAIF: i32 = 10;
        let main = backend
            .native_jpl_context
            .as_ref()
            .unwrap()
            .spk_registry()
            .body_info(MAIN_SUN_NAIF)
            .unwrap();
        std::fs::remove_file(&minor).unwrap();
        assert!(pending.attach_to(&mut backend).unwrap());
        let attached = backend.native_jpl_context.as_ref().unwrap().spk_registry();
        let registration = attached.body_info(body).unwrap();
        assert_eq!(registration.kernel, discovered.kernel);
        assert_eq!(registration.naif_id, discovered.naif_id);
        assert!(attached.kernel(&registration.kernel).is_some());
        assert_eq!(
            attached.body_info(MAIN_SUN_NAIF).unwrap().kernel,
            main.kernel
        );
        assert_eq!(backend.data_identity(), identity);
        backend.close();
        assert!(!pending.attach_to(&mut backend).unwrap());
    }

    #[test]
    fn local_spk_active_discovery_preserves_native_wider_span_choice() {
        let directory = Directory::new();
        let (body, _, naif) = libephemeris_core::constants::SPK_BODY_NAME_MAP[0];
        let narrow = directory.0.join("narrow");
        std::fs::create_dir_all(&narrow).unwrap();
        descriptor(&narrow.join("minor.bsp"), naif, 1.0);
        let wide = directory.0.join("wide.bsp");
        descriptor(&wide, naif, 2.0);
        let mut backend = backend(&directory.0.join("main"));
        let registry = backend
            .native_jpl_context
            .as_mut()
            .unwrap()
            .spk_registry_mut();
        let wide_key = registry.register_file(&wide).unwrap();
        registry.register_body(body, &wide_key, naif).unwrap();
        let mut pending = LocalSpkRegistry::default();
        pending.discover(&narrow).unwrap();
        assert!(pending.discover_attached(&mut backend, &narrow).unwrap());
        let actual = backend.native_jpl_context.as_ref().unwrap().spk_registry();
        assert_eq!(actual.body_info(body).unwrap().kernel, wide_key);
        assert_eq!(pending.registry.body_info(body).unwrap().kernel, wide_key);
        std::fs::remove_file(&wide).unwrap();
        std::fs::remove_file(narrow.join("minor.bsp")).unwrap();
        assert!(pending.attach_to(&mut backend).unwrap());
        assert_eq!(
            backend
                .native_jpl_context
                .as_ref()
                .unwrap()
                .spk_registry()
                .body_info(body)
                .unwrap()
                .kernel,
            wide_key
        );
    }

    #[test]
    fn local_spk_discovery_skips_missing_and_malformed_without_fallback() {
        let directory = Directory::new();
        let mut pending = LocalSpkRegistry::default();
        pending.discover(&directory.0.join("absent")).unwrap();
        std::fs::write(directory.0.join("bad.bsp"), b"not an SPK").unwrap();
        std::fs::write(directory.0.join("ignored.txt"), b"not an SPK").unwrap();
        pending.discover(&directory.0).unwrap();
        assert!(pending.registry.registered_bodies().is_empty());
        let mut remote = LibEphemerisBackend::with_discovered_setup_in(
            LebDiscoveryOptions {
                directory: Some(directory.0.join("absent")),
                ..Default::default()
            },
            &LebDiscoveryEnv {
                mode: Some("horizons".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let identity = remote.data_identity();
        assert!(
            !pending
                .discover_attached(&mut remote, &directory.0)
                .unwrap()
        );
        assert!(!pending.attach_to(&mut remote).unwrap());
        assert_eq!(remote.data_identity(), identity);
    }
}
