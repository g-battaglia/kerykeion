//! Canonical TOML fallback for explicitly configured consumer setup options.
//!
//! Preserve explicit tier and additive adapter-file priority. The caller owns
//! canonical config capture/normalization; the existing producer resolves pure
//! environment/TOML/default precedence. No file, environment mutation or provider
//! acquisition runs here, and ordinary constructors remain unchanged.

use super::{LebDiscoveryEnv, LebDiscoveryOptions};
use libephemeris_core::context::resolve_tier;

impl LebDiscoveryOptions {
    /// Apply a consumer's cached canonical precision only at the fallback leg.
    ///
    /// An explicit tier or nonempty additive adapter TOML path bypasses the
    /// callback, retaining existing validation and IO order. Otherwise invoke
    /// the caller once; it must preserve live-env precedence before accessing
    /// cached config. Resolve its nominal result with the already captured
    /// environment through the producer, retaining the actual tier in options
    /// so reopen does not reread canonical config. Unknown/absent fallback stays
    /// with existing setup defaults. Callback errors propagate unchanged.
    ///
    /// This adds no source/provenance marker, new tier, parser or file location.
    pub fn with_canonical_toml_precision<E>(
        mut self,
        environment: &LebDiscoveryEnv,
        fallback: impl FnOnce() -> std::result::Result<Option<String>, E>,
    ) -> std::result::Result<Self, E> {
        let adapter_file = self
            .toml_file
            .as_deref()
            .or(environment.config_file.as_deref())
            .is_some_and(|path| !path.as_os_str().is_empty());
        if self.tier.is_none()
            && !adapter_file
            && let Some(precision) = fallback()?
        {
            self.tier = Some(
                resolve_tier(None, environment.precision.as_deref(), Some(&precision))
                    .as_name()
                    .to_owned(),
            );
        }
        Ok(self)
    }
}
