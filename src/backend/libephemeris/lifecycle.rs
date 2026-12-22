//! Preserved provider selection and reset/close/reopen state.
//!
//! Native Runtime owners keep captured configuration and acquire data lazily.
//! Explicit file/group setups retain their original validation/storage policy;
//! explicit local JPL and Horizons setups retain their registry/client until
//! close. Reset clears transient observing settings without changing selection.
//! Close releases serving resources and subsequent operations refuse until reopen.
//!
//! [`LebLifecycle::bind_plan`] reports the configured native or explicit file
//! selection without opening coefficient images. A bundled native selection has
//! no filesystem path. Closed identity/inventory report the preserved request,
//! never stale resources as actively serving. Provider fallback and numerical
//! error classification belong to the synchronous SDK, not this state machine.

use std::path::{Path, PathBuf};

use crate::backend::diagnostics::{LebCalculationMode, LebInventory};
use crate::backend::{DataIdentity, EngineId, EphemerisSource};
use crate::foundation::error::{KerykeionError, Result};
use libephemeris_core::context::{
    EffectiveNetworkPolicy, NetworkPolicy, ProviderMode, Tier, effective_network_policy,
    resolve_tier,
};
use libephemeris_core::leb::{LEB2_GROUPS, LebTier, eligible_tiers};

use super::discovery::toml_precision_leg;
use super::discovery::{LebDiscoveryEnv, LebDiscoveryOptions, discovered_leb_directory_with};

/// Explicit sealed policy for LEB contexts, mirroring the pinned source
/// `set_network_policy("sealed")`. NativeJpl/Horizons setup instead uses Auto.
pub const SEALED_NETWORK_POLICY: &str = "sealed";

/// Precision-tier label reported while no image is serving.
pub const CLOSED_PRECISION_TIER: &str = "closed";

/// Preserved source selection: paths and setup only, never image bytes.
///
/// Every variant carries enough information to re-bind after
/// [`LebLifecycle::close`] without consulting new configuration: reopen
/// replays the preserved selection through the normal constructors and the
/// adapter's retained admission policy (hash-free by default).
#[derive(Debug, Clone)]
pub enum LebSourceSelection {
    /// Native configuration snapshot used for cumulative SDK discovery.
    /// The runtime resolves and retains its real images, including bundled data;
    /// no adapter filename or directory layout is substituted.
    NativeRuntime {
        /// Environment/TOML inputs captured when the backend was constructed.
        sources: libephemeris_core::config::ConfigurationSources,
        /// Validated native provider name (`leb`, `auto`, `skyfield` or `horizons`).
        mode: String,
    },
    /// One explicit container file ([`LibEphemerisBackend::with_leb_file`](super::LibEphemerisBackend::with_leb_file)).
    File(PathBuf),
    /// All live groups of one explicit tier from a directory
    /// ([`LibEphemerisBackend::with_leb_directory`](super::LibEphemerisBackend::with_leb_directory)).
    /// `tier` keeps the exact `base`/`medium`/`extended` grammar.
    Directory {
        /// Directory holding `{tier}_{group}.leb2` containers.
        directory: PathBuf,
        /// Explicit precision tier name.
        tier: String,
    },
    /// The source's cumulative eligible-tier set from a directory
    /// ([`LibEphemerisBackend::with_cumulative_leb_directory`](super::LibEphemerisBackend::with_cumulative_leb_directory)).
    Cumulative {
        /// Directory holding the tiered group containers.
        directory: PathBuf,
        /// Explicit active tier name.
        active_tier: String,
    },
    /// Source-precedence discovery replay
    /// ([`LibEphemerisBackend::with_discovered_setup_in`](super::LibEphemerisBackend::with_discovered_setup_in)).
    /// The injected environment snapshot is preserved verbatim: reopen
    /// replays it rather than re-reading the process environment.
    Discovered {
        /// Explicit discovery options from construction.
        options: LebDiscoveryOptions,
        /// Injected environment legs from construction.
        env: LebDiscoveryEnv,
    },
    /// Source-precedence discovery replay for the cumulative eligible-tier
    /// set
    /// ([`LibEphemerisBackend::with_discovered_cumulative_setup_in`](super::LibEphemerisBackend::with_discovered_cumulative_setup_in)).
    /// Same precedence replay as [`LebSourceSelection::Discovered`], but the
    /// resolved tier is the cumulative active tier (the eligible set binds in
    /// producer priority order, like
    /// [`LibEphemerisBackend::with_cumulative_leb_directory`](super::LibEphemerisBackend::with_cumulative_leb_directory)).
    DiscoveredCumulative {
        /// Explicit discovery options from construction.
        options: LebDiscoveryOptions,
        /// Injected environment legs from construction.
        env: LebDiscoveryEnv,
    },
}

/// Map the context tier vocabulary to the producer's reader-tier vocabulary.
///
/// Shared with the grouped binding so the cumulative set and its re-bind
/// plan cannot disagree on tier membership.
pub(super) fn leb_tier_of(active: Tier) -> LebTier {
    match active {
        Tier::Base => LebTier::Base,
        Tier::Medium => LebTier::Medium,
        Tier::Extended => LebTier::Extended,
    }
}

/// Resolve a configured network policy under a provider mode through the
/// producer's release contract ([`effective_network_policy`], the pin
/// `8e2ba66d`): explicit `Sealed`/`Allow` are mode-independent, `Auto`
/// seals exactly the sealed-LEB mode. Thin wrapper so diagnostics,
/// context construction and tests resolve one shared value instead of
/// re-stating the arms.
pub(super) fn resolve_effective_network_policy(
    configured: NetworkPolicy,
    mode: ProviderMode,
) -> EffectiveNetworkPolicy {
    effective_network_policy(configured, mode)
}

/// Container list for one explicit tier from `directory`, in producer group
/// order (core first, matching the grouped binding's core-first dispatch).
///
/// Pure path construction: no file is opened, read or verified here.
pub(super) fn directory_group_paths(directory: &Path, tier: Tier) -> Vec<PathBuf> {
    LEB2_GROUPS
        .into_iter()
        .map(|group| directory.join(format!("{}_{}.leb2", tier.as_name(), group)))
        .collect()
}

/// Container list for the source's cumulative eligible-tier set, in binding
/// order: the base groups first, then each higher admitted tier in producer
/// priority order (the same order the grouped binding attaches).
///
/// Pure path construction: no file is opened, read or verified here.
pub(super) fn cumulative_group_paths(directory: &Path, active: Tier) -> Vec<PathBuf> {
    eligible_tiers(leb_tier_of(active))
        .iter()
        .flat_map(|tier| {
            LEB2_GROUPS
                .into_iter()
                .map(|group| directory.join(format!("{}_{}.leb2", tier.name(), group)))
        })
        .collect()
}

/// Resolve a preserved discovery selection to its (tier, directory) pair.
///
/// Shared by the single-tier and cumulative `bind_plan` replays so the two
/// cannot disagree on precedence: programmatic > `LIBEPHEMERIS_PRECISION` >
/// TOML `precision` > `medium` via the public producer `resolve_tier`, and
/// explicit > `LIBEPHEMERIS_DATA_DIR/leb` > `~/.libephemeris/leb` for the
/// directory. Only TOML/directory-leg reads occur (configuration, never
/// ephemeris data).
pub(super) fn resolve_discovered_tier_and_directory(
    options: &LebDiscoveryOptions,
    env: &LebDiscoveryEnv,
) -> Result<(Tier, PathBuf)> {
    let tier = resolve_discovered_tier(options, env)?;
    let directory = discovered_leb_directory_with(
        options.directory.clone(),
        env.data_dir.as_deref(),
        env.home.clone(),
    )?;
    Ok((tier, directory))
}

/// Resolve the existing explicit/environment/TOML precision policy once.
/// Unknown environment/TOML names retain the producer's fallback; an invalid
/// explicit tier or unreadable configured TOML remains a hard setup error.
pub(super) fn resolve_discovered_tier(
    options: &LebDiscoveryOptions,
    env: &LebDiscoveryEnv,
) -> Result<Tier> {
    let programmatic = match &options.tier {
        Some(name) => Some(Tier::from_name(name).ok_or_else(|| {
            KerykeionError::InvalidConfiguration(format!(
                "Invalid LibEphemeris precision tier {name:?}; expected base, medium or extended"
            ))
        })?),
        None => None,
    };
    let toml_tier = toml_precision_leg(options.toml_file.as_deref(), env.config_file.as_deref())?;
    let tier = resolve_tier(programmatic, env.precision.as_deref(), toml_tier.as_deref());
    Ok(tier)
}

/// Adapter session/configuration lifecycle: mode pin, preserved source
/// selection and serving state.
///
/// The decoded images (the warm store) live on the backend, not here: this
/// state machine tracks *whether* serving is available and *from what
/// preserved configuration* it re-binds, while every serving path consults
/// [`LebLifecycle::require_bound`] (and [`LebLifecycle::require_leb`])
/// through the backend's context constructors. Diagnostics for a closed
/// backend report the preserved request with no live image, never a stale
/// serving identity.
#[derive(Debug, Clone)]
pub struct LebLifecycle {
    /// Requested native provider mode; no different engine is substituted.
    requested: LebCalculationMode,
    /// Unconfigured discovery extends only planetary positions, not other SDK routes.
    pub(super) planetary_fallback_only: bool,
    /// Recorded network policy for the bound contexts and diagnostics.
    /// Uses [`NetworkPolicy::Sealed`] for LEB/Auto, mirroring the pinned source
    /// `set_network_policy("sealed")` leb-mode pin, or Auto for explicit
    /// NativeJpl/Horizons setup. Recording
    /// (rather than hardcoding at each use site) keeps the preserved set,
    /// the per-call context gate and the reported diagnostics on one value.
    network_policy: NetworkPolicy,
    /// Preserved source selection for re-binding after [`LebLifecycle::close`].
    source: LebSourceSelection,
    /// Requested identity label from construction (file path, or dataset
    /// directory for grouped setups): the preserved request leg of the
    /// closed-state identity.
    requested_label: String,
    /// Captured local data root for explicit-image Auto configuration.
    /// This path alone is not an admitted SPK or retained resource owner.
    auto_local_directory: Option<PathBuf>,
    /// Whether operations are admitted; native data acquisition may remain lazy.
    bound: bool,
}

impl LebLifecycle {
    /// A lifecycle for a freshly bound backend: serving, under `requested`.
    ///
    /// `requested_label` is the construction identity (bound file path, or
    /// the dataset directory for grouped/discovered setups); it is
    /// preserved across [`LebLifecycle::close`] as the request leg.
    /// LEB/Auto record the sealed regime. Explicit Skyfield and Horizons use
    /// Source Auto; the producer resolves its effective gate for diagnostics.
    pub fn bound(
        requested: LebCalculationMode,
        source: LebSourceSelection,
        requested_label: String,
    ) -> Self {
        LebLifecycle {
            requested,
            planetary_fallback_only: false,
            source,
            requested_label,
            network_policy: if matches!(
                requested,
                LebCalculationMode::Skyfield | LebCalculationMode::Horizons
            ) {
                NetworkPolicy::Auto
            } else {
                NetworkPolicy::Sealed
            },
            auto_local_directory: None,
            bound: true,
        }
    }

    /// Retain an already captured Auto root without path inspection or IO.
    /// Non-Auto modes never consume it. Reset/close preserve configuration;
    /// reopen copies this value after replaying the original LEB selection.
    pub(super) fn set_auto_local_directory(&mut self, directory: Option<PathBuf>) {
        self.auto_local_directory = directory;
    }

    /// Borrow the captured Auto local root, not a live data/source guarantee.
    /// The native provider owns its eventual use. Borrowing this setting does
    /// not acquire a file, registry or transport.
    pub(super) fn auto_local_directory(&self) -> Option<&Path> {
        self.auto_local_directory.as_deref()
    }

    /// Preserved source selection (for re-bind and diagnostics).
    pub fn source(&self) -> &LebSourceSelection {
        &self.source
    }

    /// Whether this owner uses the SDK Auto chain for this center-free body.
    /// An explicit Auto selection keeps the SDK's full provider policy.
    pub(super) fn uses_auto_position(&self, body: i32) -> bool {
        self.requested == LebCalculationMode::Auto
            && (!self.planetary_fallback_only
                || libephemeris_core::positions::is_leb_stored_state_body(body))
    }

    /// Requested calculation mode pin.
    pub fn requested_mode(&self) -> LebCalculationMode {
        self.requested
    }

    /// Map only the providers shipped by Kerykeion, never a substitute for harmonics.
    pub(super) fn supported_mode(mode: ProviderMode) -> Result<LebCalculationMode> {
        match mode {
            ProviderMode::SealedLeb => Ok(LebCalculationMode::Leb),
            ProviderMode::Auto => Ok(LebCalculationMode::Auto),
            ProviderMode::NativeJpl => Ok(LebCalculationMode::Skyfield),
            ProviderMode::HorizonsRemote => Ok(LebCalculationMode::Horizons),
            ProviderMode::Analytical => Err(KerykeionError::value_error(
                "Direct 'analytical' mode is not supported by Kerykeion; use 'auto' for offline fallback".to_owned(),
            )),
        }
    }

    /// Publish an accepted Runtime configuration without changing its sources,
    /// images or serving state. The SDK resolves provider and network policy;
    /// this record only keeps adapter gates and closed diagnostics coherent.
    pub(super) fn synchronize_runtime_configuration(
        &mut self,
        context: &libephemeris_core::context::EphemerisContext,
    ) -> Result<()> {
        self.requested = Self::supported_mode(context.mode())?;
        self.network_policy = context.network_policy_override().unwrap_or_default();
        if let LebSourceSelection::NativeRuntime { mode, .. } = &mut self.source {
            *mode = context.calc_mode_name().to_owned();
        }
        Ok(())
    }

    /// Resume the same lazy Runtime after close, retaining its already accepted
    /// mode, network override, source snapshot and local-directory selection.
    /// No provider is reconstructed and no image is acquired.
    pub(super) fn reopen_runtime(&mut self) {
        self.bound = true;
    }

    /// Recorded network policy (sealed LEB or explicit native/remote Auto).
    ///
    /// Preserved across [`LebLifecycle::close`]; backend
    /// [`reopen`](crate::backend::libephemeris::LibEphemerisBackend::reopen) paths rebuild
    /// through the constructors, which pin the same value.
    pub fn network_policy(&self) -> NetworkPolicy {
        self.network_policy
    }

    /// Effective network gate for the recorded request, resolved through
    /// the producer's own release contract
    /// ([`effective_network_policy`]): an explicit `Sealed` stays sealed
    /// under every mode, an explicit `Allow` stays allowed, and `Auto`
    /// seals the sealed-LEB mode while allowing the rest. This names the setup
    /// gate, not operation availability or the actual source of a result.
    pub fn effective_network_policy(&self) -> EffectiveNetworkPolicy {
        resolve_effective_network_policy(self.network_policy, self.provider_mode())
    }

    /// Diagnostic spelling of [`LebLifecycle::effective_network_policy`]
    /// (`"sealed"` / `"allow"`, the release `get_network_policy` return
    /// vocabulary — the `"auto"` spelling never survives resolution).
    pub fn effective_network_policy_name(&self) -> &'static str {
        match self.effective_network_policy() {
            EffectiveNetworkPolicy::Sealed => "sealed",
            EffectiveNetworkPolicy::Allow => "allow",
        }
    }

    /// Recorded request in the producer's provider-mode vocabulary.
    fn provider_mode(&self) -> ProviderMode {
        match self.requested {
            LebCalculationMode::Leb => ProviderMode::SealedLeb,
            LebCalculationMode::Auto => ProviderMode::Auto,
            LebCalculationMode::Skyfield => ProviderMode::NativeJpl,
            LebCalculationMode::Horizons => ProviderMode::HorizonsRemote,
        }
    }

    /// Whether this lifecycle admits data-serving operations rather than being closed.
    ///
    /// A lazy Runtime may be admitted before any image is acquired or decoded.
    /// This flag neither proves resource availability nor checks request coverage.
    pub fn is_serving(&self) -> bool {
        self.bound
    }

    /// Reset the session and re-pin the construction mode.
    ///
    /// Mirrors the pinned source `reset_ephemeris_session`: reset, then
    /// re-apply the pinned mode, because reset paths clear it. Per-call
    /// contexts already isolate observer/sidereal state structurally, so
    /// no serving state is cleared here; bound images and the preserved
    /// configuration are untouched. Explicit NativeJpl likewise retains its
    /// local registry; Horizons retains its actual client/cache and optional
    /// fallback registry without substituting an LEB image.
    ///
    /// # Errors
    ///
    /// Sealed-helper modes retain their capability checks; explicit native
    /// and remote setup can reset without requiring any LEB image.
    /// `auto` re-pins like `leb`: its Leb leg serves bound images.
    pub fn reset_session(&mut self) -> Result<()> {
        if !matches!(
            self.requested,
            LebCalculationMode::Skyfield | LebCalculationMode::Horizons
        ) {
            self.require_leb("reset session")?;
        }
        Ok(())
    }

    /// Release serving state, preserving process-level configuration.
    ///
    /// The producer-`close` preserved set, adapted to what this adapter
    /// configures: the mode pin, the source selection, the recorded network
    /// policy and the requested identity label survive; the bound images
    /// (dropped by the backend) and any derived tier state do not.
    /// Idempotent: closing a closed lifecycle is a no-op.
    pub fn close(&mut self) {
        self.bound = false;
    }

    /// Refuse serving work when this lifecycle is closed.
    ///
    /// An admitted lazy Runtime passes without acquiring data; resource availability
    /// and coverage are checked separately by the consuming operation.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::BackendFailure`] naming the operation and
    /// the [`LibEphemerisBackend::reopen`](super::LibEphemerisBackend::reopen)
    /// recovery. Required missing date coverage stays a separate,
    /// data-driven failure once serving is restored.
    pub fn require_bound(&self, operation: &str) -> Result<()> {
        if self.bound {
            return Ok(());
        }
        Err(self.closed_serving_error(operation))
    }

    /// Require an LEB context for operations that use sealed image helpers.
    ///
    /// `leb` always passes; `auto` passes because its Leb leg serves
    /// through the bound images (the producer's accepted auto-routing
    /// contract). This gate does not enable another service: raw positions and
    /// center-free typed positions have their explicit local Auto continuation;
    /// absent-local remote and other service tails remain separately refused.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::UnsupportedCapability`] with the
    /// `non_leb_leg_wiring` missing composition (the same taxonomy as the
    /// serving layer): the request is recorded, never substituted with
    /// bound LEB or geometric words.
    pub fn require_leb(&self, operation: &str) -> Result<()> {
        if matches!(
            self.requested,
            LebCalculationMode::Leb | LebCalculationMode::Auto
        ) {
            return Ok(());
        }
        Err(KerykeionError::UnsupportedCapability {
            operation: format!("LibEphemeris {operation}"),
            reason: format!(
                "requested calculation mode '{}' has no non-LEB provider composition (non_leb_leg_wiring); refusing rather than substituting bound LEB",
                self.requested.as_str(),
            ),
        })
    }

    /// Closed-state serving error for `operation` (also returned by
    /// [`LebLifecycle::require_bound`]).
    pub fn closed_serving_error(&self, operation: &str) -> KerykeionError {
        KerykeionError::BackendFailure(format!(
            "libephemeris backend: {operation} needs a bound {}, but the backend is closed; reopen it from the preserved source selection ({})",
            if self.requested == LebCalculationMode::Skyfield {
                "NativeJpl SPK kernel"
            } else if self.requested == LebCalculationMode::Horizons {
                "Horizons client/context"
            } else {
                "LEB image"
            },
            self.requested_label,
        ))
    }

    /// Tabulated source selected by this owner's admitted data configuration.
    /// The spelling is independent of legacy returned calculation flags.
    pub(super) fn data_source(&self) -> EphemerisSource {
        if self.requested == LebCalculationMode::Skyfield {
            EphemerisSource::Jpl
        } else if self.requested == LebCalculationMode::Horizons {
            EphemerisSource::Other
        } else {
            EphemerisSource::Leb
        }
    }

    /// Closed-state data identity: the preserved request with no live image.
    ///
    /// `data_path` is `None` (nothing is serving), the requested legs carry
    /// the preserved selection, and `source_is_requested` is false so no
    /// consumer can mistake this for live serving identity.
    pub fn closed_data_identity(&self) -> DataIdentity {
        DataIdentity {
            engine: EngineId::LibEphemeris,
            source: self.data_source(),
            data_path: None,
            source_is_requested: false,
            requested_source: self.data_source(),
            requested_data_path: if self.requested == LebCalculationMode::Horizons {
                None
            } else {
                Some(self.requested_label.clone())
            },
        }
    }

    /// Closed-state inventory: not ready, no files, with the reason.
    pub fn closed_inventory(&self) -> LebInventory {
        LebInventory {
            ready: false,
            files: Vec::new(),
            body_count: None,
            error: Some(format!(
                "LEB inventory: backend is closed (preserved source: {})",
                self.requested_label,
            )),
        }
    }

    /// Closed-state precision-tier label.
    pub fn closed_precision_tier(&self) -> &'static str {
        CLOSED_PRECISION_TIER
    }

    /// Resolve the source selection to the concrete container list binding
    /// would read, without reading any LEB data.
    ///
    /// Directory selections expand the producer group registry for the
    /// tier; cumulative selections expand the eligible-tier set in binding
    /// order; discovered setups replay the source-precedence tier and
    /// directory resolution first (single-tier for `Discovered`,
    /// cumulative eligible set for `DiscoveredCumulative`). Explicit Skyfield
    /// discovery instead lists the selected tier SPK without opening it.
    /// Horizons needs no local file and returns an empty required-file plan;
    /// its constructor alone inspects the optional fallback SPK.
    /// Only TOML/directory-leg reads occur
    /// (configuration, not ephemeris data); containers are listed, never
    /// opened, decoded or digest-checked — that stays in the constructors.
    ///
    /// # Errors
    ///
    /// Invalid explicit tiers are [`KerykeionError::InvalidConfiguration`];
    /// an unreadable configured TOML file is [`KerykeionError::IoError`] and
    /// a missing data directory is [`KerykeionError::InvalidConfiguration`],
    /// with the same taxonomy as the binding setup.
    pub fn bind_plan(&self) -> Result<Vec<PathBuf>> {
        if self.requested == LebCalculationMode::Horizons {
            return Ok(Vec::new());
        }
        if self.requested == LebCalculationMode::Skyfield
            && let LebSourceSelection::Discovered { options, env }
            | LebSourceSelection::DiscoveredCumulative { options, env } = &self.source
        {
            return super::native_jpl::setup_path(options, env).map(|(_, path)| vec![path]);
        }
        if !matches!(self.source, LebSourceSelection::NativeRuntime { .. }) {
            self.require_leb("source selection")?;
        }
        match &self.source {
            LebSourceSelection::NativeRuntime { sources, mode } => {
                let runtime = libephemeris_core::config::Runtime::with_sources(sources.clone());
                runtime
                    .set_calc_mode(Some(mode))
                    .map_err(super::runtime::native_configuration_error)?;
                runtime
                    .set_network_policy(Some(self.network_policy.as_policy_name()))
                    .map_err(super::runtime::native_configuration_error)?;
                let context = runtime
                    .effective_context()
                    .map_err(super::runtime::native_configuration_error)?;
                if matches!(context.mode(), ProviderMode::Auto | ProviderMode::SealedLeb) {
                    Ok(sources.leb_paths(&context))
                } else {
                    // Native JPL/Horizons do not select stored coefficient files.
                    Ok(Vec::new())
                }
            }
            LebSourceSelection::File(path) => Ok(vec![path.clone()]),
            LebSourceSelection::Directory { directory, tier } => {
                let parsed = Tier::from_name(tier).ok_or_else(|| {
                    KerykeionError::InvalidConfiguration(format!(
                        "Invalid LibEphemeris precision tier {tier:?}; expected base, medium or extended"
                    ))
                })?;
                Ok(directory_group_paths(directory, parsed))
            }
            LebSourceSelection::Cumulative {
                directory,
                active_tier,
            } => {
                let parsed = Tier::from_name(active_tier).ok_or_else(|| {
                    KerykeionError::InvalidConfiguration(format!(
                        "Invalid LibEphemeris precision tier {active_tier:?}; expected base, medium or extended"
                    ))
                })?;
                Ok(cumulative_group_paths(directory, parsed))
            }
            LebSourceSelection::Discovered { options, env } => {
                let (tier, directory) = resolve_discovered_tier_and_directory(options, env)?;
                Ok(directory_group_paths(&directory, tier))
            }
            LebSourceSelection::DiscoveredCumulative { options, env } => {
                let (tier, directory) = resolve_discovered_tier_and_directory(options, env)?;
                Ok(cumulative_group_paths(&directory, tier))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file_lifecycle(mode: LebCalculationMode) -> LebLifecycle {
        LebLifecycle::bound(
            mode,
            LebSourceSelection::File(PathBuf::from("/data/leb/base_core.leb2")),
            "/data/leb/base_core.leb2".to_owned(),
        )
    }

    #[test]
    fn reset_re_pins_leb_and_auto_without_substituting() {
        for mode in [LebCalculationMode::Leb, LebCalculationMode::Auto] {
            let mut lifecycle = file_lifecycle(mode);
            assert!(lifecycle.reset_session().is_ok(), "mode {mode:?}");
            assert!(lifecycle.is_serving());
            assert!(lifecycle.require_bound("position").is_ok());
            assert_eq!(lifecycle.requested_mode(), mode);
        }
    }

    #[test]
    fn auto_serves_its_leb_leg_while_skyfield_and_horizons_refuse() {
        assert!(
            file_lifecycle(LebCalculationMode::Auto)
                .require_leb("position")
                .is_ok()
        );
        assert!(file_lifecycle(LebCalculationMode::Auto).bind_plan().is_ok());
    }

    #[test]
    fn reset_preserves_native_jpl_and_horizons_without_substituting() {
        {
            let mode = LebCalculationMode::Horizons;
            let mut lifecycle = LebLifecycle::bound(
                mode,
                LebSourceSelection::Discovered {
                    options: LebDiscoveryOptions {
                        directory: Some(PathBuf::from("/data/spk")),
                        tier: Some("medium".to_owned()),
                        ..LebDiscoveryOptions::default()
                    },
                    env: LebDiscoveryEnv {
                        mode: Some("horizons".to_owned()),
                        ..LebDiscoveryEnv::default()
                    },
                },
                "Horizons remote client".to_owned(),
            );
            lifecycle.reset_session().unwrap();
            assert_eq!(lifecycle.requested_mode(), mode);
            assert_eq!(lifecycle.network_policy(), NetworkPolicy::Auto);
            assert_eq!(lifecycle.effective_network_policy_name(), "allow");
            assert!(lifecycle.bind_plan().unwrap().is_empty());
            let error = lifecycle
                .require_leb("position")
                .expect_err("unclaimed sealed-image operations still refuse");
            assert!(
                matches!(error, KerykeionError::UnsupportedCapability { .. }),
                "wrong taxonomy: {error:?}"
            );
            let message = format!("{error:?}");
            assert!(
                message.contains("non_leb_leg_wiring"),
                "must name the missing composition: {message}"
            );
            // Reset preserves the owned remote setup; refusing a separate
            // sealed-image operation must not close or substitute that owner.
            assert!(lifecycle.is_serving());
        }
        // The native registry belongs to discovery; resetting its lifecycle
        // preserves the admitted mode, selected path and Source Auto policy.
        let mut lifecycle = LebLifecycle::bound(
            LebCalculationMode::Skyfield,
            LebSourceSelection::Discovered {
                options: LebDiscoveryOptions {
                    directory: Some(PathBuf::from("/data/spk")),
                    tier: Some("medium".to_owned()),
                    ..LebDiscoveryOptions::default()
                },
                env: LebDiscoveryEnv::default(),
            },
            "/data/spk/de440.bsp".to_owned(),
        );
        lifecycle.reset_session().unwrap();
        assert!(lifecycle.is_serving());
        assert_eq!(lifecycle.requested_mode(), LebCalculationMode::Skyfield);
        assert_eq!(
            lifecycle.bind_plan().unwrap(),
            vec![PathBuf::from("/data/spk/de440.bsp")]
        );
        assert_eq!(lifecycle.network_policy(), NetworkPolicy::Auto);
        assert_eq!(lifecycle.effective_network_policy_name(), "allow");
    }

    #[test]
    fn close_releases_serving_and_preserves_configuration() {
        let mut lifecycle = file_lifecycle(LebCalculationMode::Leb);
        lifecycle.close();
        assert!(!lifecycle.is_serving());
        let error = lifecycle
            .require_bound("position")
            .expect_err("closed serving must refuse");
        assert!(
            matches!(error, KerykeionError::BackendFailure(_)),
            "wrong taxonomy: {error:?}"
        );
        assert!(
            format!("{error:?}").contains("reopen"),
            "must name the recovery: {error:?}"
        );
        // Preserved set survives the close.
        assert_eq!(lifecycle.requested_mode(), LebCalculationMode::Leb);
        assert!(matches!(lifecycle.source(), LebSourceSelection::File(_)));
        // Idempotent: closing a closed lifecycle is a no-op.
        lifecycle.close();
        assert!(!lifecycle.is_serving());
    }

    #[test]
    fn network_policy_resolution_follows_the_release_contract() {
        // Explicit spellings are mode-independent (producer resolution,
        // not an adapter restatement).
        for mode in [
            ProviderMode::SealedLeb,
            ProviderMode::Auto,
            ProviderMode::NativeJpl,
            ProviderMode::HorizonsRemote,
        ] {
            assert_eq!(
                resolve_effective_network_policy(NetworkPolicy::Sealed, mode),
                EffectiveNetworkPolicy::Sealed
            );
            assert_eq!(
                resolve_effective_network_policy(NetworkPolicy::Allow, mode),
                EffectiveNetworkPolicy::Allow
            );
        }
        // Auto seals exactly the sealed-LEB mode and allows the rest.
        assert_eq!(
            resolve_effective_network_policy(NetworkPolicy::Auto, ProviderMode::SealedLeb),
            EffectiveNetworkPolicy::Sealed
        );
        for mode in [
            ProviderMode::Auto,
            ProviderMode::NativeJpl,
            ProviderMode::HorizonsRemote,
        ] {
            assert_eq!(
                resolve_effective_network_policy(NetworkPolicy::Auto, mode),
                EffectiveNetworkPolicy::Allow
            );
        }
    }

    #[test]
    fn bound_lifecycle_pins_sealed_network_like_the_source() {
        // Mirrors the pinned source `set_network_policy("sealed")` leb-mode
        // pin; the adapter performs no network I/O.
        let lifecycle = file_lifecycle(LebCalculationMode::Leb);
        assert_eq!(lifecycle.network_policy(), NetworkPolicy::Sealed);
        assert_eq!(
            lifecycle.effective_network_policy(),
            EffectiveNetworkPolicy::Sealed
        );
        assert_eq!(lifecycle.effective_network_policy_name(), "sealed");
        assert_eq!(
            lifecycle.effective_network_policy_name(),
            SEALED_NETWORK_POLICY
        );
    }

    #[test]
    fn close_preserves_the_recorded_network_policy() {
        let mut lifecycle = file_lifecycle(LebCalculationMode::Leb);
        lifecycle.close();
        assert!(!lifecycle.is_serving());
        assert_eq!(lifecycle.network_policy(), NetworkPolicy::Sealed);
        assert_eq!(lifecycle.effective_network_policy_name(), "sealed");
    }

    #[test]
    fn closed_mappings_report_the_preserved_request() {
        let mut lifecycle = LebLifecycle::bound(
            LebCalculationMode::Leb,
            LebSourceSelection::Directory {
                directory: PathBuf::from("/data/leb"),
                tier: "medium".to_owned(),
            },
            "/data/leb".to_owned(),
        );
        lifecycle.close();
        let identity = lifecycle.closed_data_identity();
        assert_eq!(identity.engine, EngineId::LibEphemeris);
        assert_eq!(identity.source, EphemerisSource::Leb);
        assert_eq!(identity.data_path, None);
        assert!(!identity.source_is_requested);
        assert_eq!(identity.requested_source, EphemerisSource::Leb);
        assert_eq!(identity.requested_data_path, Some("/data/leb".to_owned()));
        let inventory = lifecycle.closed_inventory();
        assert!(!inventory.ready);
        assert!(inventory.files.is_empty());
        assert_eq!(inventory.body_count, None);
        assert!(inventory.error.is_some());
        assert_eq!(lifecycle.closed_precision_tier(), "closed");
    }

    #[test]
    fn bind_plan_lists_files_without_reading_data() {
        let dir = PathBuf::from("/data/leb");
        let single = LebLifecycle::bound(
            LebCalculationMode::Leb,
            LebSourceSelection::Directory {
                directory: dir.clone(),
                tier: "base".to_owned(),
            },
            "/data/leb".to_owned(),
        );
        assert_eq!(
            single.bind_plan().expect("valid tier plans"),
            vec![
                dir.join("base_core.leb2"),
                dir.join("base_asteroids.leb2"),
                dir.join("base_exotics.leb2"),
                dir.join("base_apogee.leb2"),
            ]
        );
        let cumulative = LebLifecycle::bound(
            LebCalculationMode::Leb,
            LebSourceSelection::Cumulative {
                directory: dir.clone(),
                active_tier: "medium".to_owned(),
            },
            "/data/leb".to_owned(),
        );
        let plan = cumulative.bind_plan().expect("valid tier plans");
        assert_eq!(plan.len(), 8);
        assert_eq!(plan[0], dir.join("base_core.leb2"));
        assert_eq!(plan[4], dir.join("medium_core.leb2"));
        // Invalid tiers fail configuration, like the binding setup.
        let bad = LebLifecycle::bound(
            LebCalculationMode::Leb,
            LebSourceSelection::Directory {
                directory: dir,
                tier: "swisseph".to_owned(),
            },
            "/data/leb".to_owned(),
        );
        assert!(matches!(
            bad.bind_plan(),
            Err(KerykeionError::InvalidConfiguration(_))
        ));
    }

    #[test]
    fn bind_plan_replays_discovered_precedence_data_free() {
        let home = std::env::temp_dir();
        let env = LebDiscoveryEnv {
            precision: Some("base".to_owned()),
            home: Some(home.clone()),
            ..LebDiscoveryEnv::default()
        };
        // The explicit directory leg only needs to exist (it does: the
        // system temp dir); the group containers are listed, never opened.
        let options = LebDiscoveryOptions {
            directory: Some(home.clone()),
            ..LebDiscoveryOptions::default()
        };
        let lifecycle = LebLifecycle::bound(
            LebCalculationMode::Leb,
            LebSourceSelection::Discovered { options, env },
            home.to_string_lossy().into_owned(),
        );
        let plan = lifecycle.bind_plan();
        assert!(plan.is_ok(), "plan resolves legs, not data: {plan:?}");
        let plan = plan.expect("valid legs plan");
        assert_eq!(plan.len(), 4);
        assert_eq!(plan[0], home.join("base_core.leb2"));
        // A recorded non-LEB request plans nothing.
        let non_leb = LebLifecycle::bound(
            LebCalculationMode::Skyfield,
            LebSourceSelection::File(PathBuf::from("/data/leb/base_core.leb2")),
            "/data/leb/base_core.leb2".to_owned(),
        );
        assert!(matches!(
            non_leb.bind_plan(),
            Err(KerykeionError::UnsupportedCapability { .. })
        ));
    }

    #[test]
    fn bind_plan_replays_discovered_cumulative_precedence_data_free() {
        let home = std::env::temp_dir();
        // The resolved tier is the cumulative active tier: the eligible set
        // binds in producer priority order (containers listed, never opened).
        for (precision, expected) in [("base", 4), ("medium", 8), ("extended", 12)] {
            let env = LebDiscoveryEnv {
                precision: Some(precision.to_owned()),
                home: Some(home.clone()),
                ..LebDiscoveryEnv::default()
            };
            let options = LebDiscoveryOptions {
                directory: Some(home.clone()),
                ..LebDiscoveryOptions::default()
            };
            let lifecycle = LebLifecycle::bound(
                LebCalculationMode::Leb,
                LebSourceSelection::DiscoveredCumulative { options, env },
                home.to_string_lossy().into_owned(),
            );
            let plan = lifecycle.bind_plan().expect("valid legs plan");
            assert_eq!(plan.len(), expected, "active tier {precision}");
            assert_eq!(plan[0], home.join("base_core.leb2"));
        }
        let medium_env = LebDiscoveryEnv {
            precision: Some("medium".to_owned()),
            home: Some(home.clone()),
            ..LebDiscoveryEnv::default()
        };
        let medium_options = LebDiscoveryOptions {
            directory: Some(home.clone()),
            ..LebDiscoveryOptions::default()
        };
        let medium = LebLifecycle::bound(
            LebCalculationMode::Leb,
            LebSourceSelection::DiscoveredCumulative {
                options: medium_options,
                env: medium_env,
            },
            home.to_string_lossy().into_owned(),
        );
        let plan = medium.bind_plan().expect("valid legs plan");
        assert_eq!(plan[4], home.join("medium_core.leb2"));
        // The single-tier replay over the same legs binds one tier only.
        let single = LebLifecycle::bound(
            LebCalculationMode::Leb,
            LebSourceSelection::Discovered {
                options: LebDiscoveryOptions {
                    directory: Some(home.clone()),
                    ..LebDiscoveryOptions::default()
                },
                env: LebDiscoveryEnv {
                    precision: Some("medium".to_owned()),
                    home: Some(home.clone()),
                    ..LebDiscoveryEnv::default()
                },
            },
            home.to_string_lossy().into_owned(),
        );
        assert_eq!(single.bind_plan().expect("valid legs plan").len(), 4);
        // Invalid explicit tiers fail configuration, like the binding setup.
        let bad = LebLifecycle::bound(
            LebCalculationMode::Leb,
            LebSourceSelection::DiscoveredCumulative {
                options: LebDiscoveryOptions {
                    tier: Some("swisseph".to_owned()),
                    directory: Some(home),
                    ..LebDiscoveryOptions::default()
                },
                env: LebDiscoveryEnv::default(),
            },
            "/data/leb".to_owned(),
        );
        assert!(matches!(
            bad.bind_plan(),
            Err(KerykeionError::InvalidConfiguration(_))
        ));
    }
}
