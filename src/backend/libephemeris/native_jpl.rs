//! One owned local NativeJpl setup behind the existing discovery constructors.
//!
//! Resolve only the admitted precision/directory inputs, load the tier's exact
//! SPK once and register its actual NAIF targets before publishing the owner.
//! No LEB placeholder, kernel fallback, download, new provider or astronomical
//! formula is introduced. Requests retain the configured native Session path.

use super::discovery::{LebDiscoveryEnv, LebDiscoveryOptions};
use super::lifecycle::{LebLifecycle, LebSourceSelection, resolve_discovered_tier};
use super::{LebValidationPolicy, LibEphemerisBackend, StorageMode, dirs_home};
use crate::backend::diagnostics::LebCalculationMode;
use crate::foundation::error::{KerykeionError, Result};
use libephemeris_core::context::{EphemerisContext, NetworkPolicy, ProviderMode, Tier};
use std::path::{Path, PathBuf};

/// Resolve the existing setup tier and local SPK root without reading a kernel.
/// Explicit directory wins the captured data root, then HOME/.libephemeris.
/// The producer owns the tier filename. Missing files remain errors when the
/// setup binds; no alternate tier, image or transport is attempted.
pub(super) fn setup_path(
    options: &LebDiscoveryOptions,
    env: &LebDiscoveryEnv,
) -> Result<(Tier, PathBuf)> {
    let tier = resolve_discovered_tier(options, env)?;
    let directory = setup_directory(options, env);
    Ok((
        tier,
        directory.join(libephemeris_core::positions::tier_de_kernel(tier)),
    ))
}

/// Resolve only the existing captured local data-root precedence.
///
/// Explicit directory wins the captured data root, then captured HOME's
/// .libephemeris directory. This is path construction only; it reads no TOML,
/// file, registry or transport. Setup and lazy Auto share these same spellings.
pub(super) fn setup_directory(options: &LebDiscoveryOptions, env: &LebDiscoveryEnv) -> PathBuf {
    options
        .directory
        .clone()
        .or_else(|| {
            env.data_dir
                .as_ref()
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| {
            env.home
                .clone()
                .unwrap_or_else(dirs_home)
                .join(".libephemeris")
        })
}

impl LibEphemerisBackend {
    /// Bind one existing local SPK atomically through the native registry.
    /// All file/format/target/strict-admission errors precede publishing this
    /// backend. Compatible mode never hashes. NativeJpl's Source Auto network
    /// policy is retained (effective Allow), but this constructor never invokes
    /// a Session or transport: a missing/corrupt selected file fails directly.
    /// Only an owned SPK is supported; the separate unsafe LEB mmap capability
    /// cannot silently become a different memory policy. Cloned per-call
    /// contexts share the native immutable image; raw sites/modes stay local.
    pub(super) fn with_native_jpl_setup(
        options: LebDiscoveryOptions,
        env: &LebDiscoveryEnv,
        validation: LebValidationPolicy,
        storage: StorageMode,
        cumulative: bool,
    ) -> Result<Self> {
        if matches!(storage, StorageMode::ImmutableMapped) {
            return Err(KerykeionError::UnsupportedCapability { operation: "NativeJpl mapped setup".into(), reason: "the native SPK registry owns its image; the LEB mmap capability is not substituted".into() });
        }
        let (tier, path) = setup_path(&options, env)?;
        let mut context = EphemerisContext::new()
            .with_mode(ProviderMode::NativeJpl)
            .with_tier(tier)
            .with_network_policy(Some(NetworkPolicy::Auto));
        let reviewed = bind_native_spk(&mut context, &path, &validation)?;
        let label = path.to_string_lossy().into_owned();
        let source = if cumulative {
            LebSourceSelection::DiscoveredCumulative {
                options,
                env: env.clone(),
            }
        } else {
            LebSourceSelection::Discovered {
                options,
                env: env.clone(),
            }
        };
        Ok(Self {
            label: label.clone(),
            image: None,
            native_jpl_context: Some(context),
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
            lifecycle: LebLifecycle::bound(LebCalculationMode::Skyfield, source, label),
            validation,
            decoded_cache_budget: Some(libephemeris_core::leb::DEFAULT_CHUNK_CACHE_BYTES),
            unproved_reads: Default::default(),
            storage,
            raw_sidereal: None,
            raw_topo: None,
        })
    }
}

/// Admit and register one exact supplied SPK image in the caller's context.
/// The same native registration, compatible/strict validation and target order
/// serves explicit NativeJpl and an optional Horizons fallback; errors propagate
/// before publishing an owner. No data sample, download or alternate file occurs.
pub(super) fn bind_native_spk(
    context: &mut EphemerisContext,
    path: &Path,
    validation: &LebValidationPolicy,
) -> Result<bool> {
    let key = context
        .spk_registry_mut()
        .register_file(path)
        .map_err(|error| {
            KerykeionError::BackendFailure(format!(
                "cannot bind NativeJpl SPK {}: {error:?}",
                path.display()
            ))
        })?;
    let reviewed = validation.validate(
        path,
        context
            .spk_registry()
            .kernel(&key)
            .expect("successful registration retains its exact image")
            .bytes(),
    )?;
    libephemeris_core::spk::register_all_naif_targets(context.spk_registry_mut(), &key).map_err(
        |error| {
            KerykeionError::BackendFailure(format!(
                "cannot register NativeJpl SPK {}: {error:?}",
                path.display()
            ))
        },
    )?;
    Ok(reviewed)
}
