//! Runtime admission policy, separate from scientific/release validation.
//!
//! Normal operation checks the container structure without computing hashes.
//! Strict verification is explicit, hashes the loaded snapshot once, and never
//! reads a second disk image. Digest agreement proves identity, not accuracy.
use crate::foundation::error::{KerykeionError, Result};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Admission policy used by every container in an adapter instance.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum LebValidationPolicy {
    /// Compatible structure/version/compression, no hash or manifest lookup.
    /// Lazy compressed-block corruption is still reported during evaluation.
    #[default]
    Compatible,
    /// Expected SHA-256 by exact configured path (no canonicalization or
    /// filename inference). Every bound file must have a 64-hex-digit entry.
    /// Missing identity/mismatch refuses binding without fallback.
    StrictManifest(BTreeMap<PathBuf, String>),
}

impl LebValidationPolicy {
    /// Validate loaded bytes. `true` denotes explicit verified byte identity;
    /// compatible mode returns `false` without invoking the hash function.
    pub(crate) fn validate(&self, path: &Path, bytes: &[u8]) -> Result<bool> {
        self.validate_digest(path, || Ok(snapshot_sha256(bytes)))
    }

    /// Check the exact path before hashing its already acquired image.
    ///
    /// A positional reader must hash its open descriptor, never a new file at
    /// the same path. Compatible admission does not call `digest` at all.
    ///
    /// # Errors
    ///
    /// Rejects missing or malformed identities, read failures and mismatches.
    pub(super) fn validate_digest(
        &self,
        path: &Path,
        digest: impl FnOnce() -> Result<String>,
    ) -> Result<bool> {
        let Self::StrictManifest(manifest) = self else {
            return Ok(false);
        };
        let expected = manifest.get(path).ok_or_else(|| {
            KerykeionError::InvalidConfiguration(format!(
                "LEB strict manifest has no identity for {}",
                path.display()
            ))
        })?;
        if expected.len() != 64 || !expected.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "LEB strict manifest needs 64 hexadecimal SHA-256 digits for {}",
                path.display()
            )));
        }
        let actual = digest()?;
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(KerykeionError::BackendFailure(format!(
                "LEB manifest digest mismatch for {}: expected {}, found {}",
                path.display(),
                expected,
                actual
            )));
        }
        Ok(true)
    }
}

/// SHA-256 of the actual snapshot, without allocating another file buffer.
pub(super) fn snapshot_sha256(bytes: &[u8]) -> String {
    #[cfg(test)]
    HASH_CALLS.with(|calls| calls.set(calls.get() + 1));
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
thread_local! { static HASH_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

/// Thread-local instrumentation: test that normal serving never hashes.
#[cfg(test)]
pub(crate) fn hash_calls() -> usize {
    HASH_CALLS.with(|calls| calls.get())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compatible_never_hashes_strict_hashes_snapshot_once() {
        HASH_CALLS.with(|calls| calls.set(0));
        let path = Path::new("base_core.leb2");
        assert!(
            !LebValidationPolicy::Compatible
                .validate(path, b"abc")
                .unwrap()
        );
        assert_eq!(HASH_CALLS.with(|calls| calls.get()), 0);
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let policy = LebValidationPolicy::StrictManifest(BTreeMap::from([(
            path.to_owned(),
            expected.to_uppercase(),
        )]));
        assert!(policy.validate(path, b"abc").unwrap());
        assert_eq!(HASH_CALLS.with(|calls| calls.get()), 1);
        assert!(policy.validate(path, b"changed").is_err());
        assert!(policy.validate(Path::new("missing.leb"), b"abc").is_err());
        let bad =
            LebValidationPolicy::StrictManifest(BTreeMap::from([(path.to_owned(), "xyz".into())]));
        assert!(bad.validate(path, b"abc").is_err());
        assert_eq!(HASH_CALLS.with(|calls| calls.get()), 2);
    }
}
