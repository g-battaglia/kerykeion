//! Authenticate offline IERS tables before admitting a cumulative LEB context.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use libephemeris_core::context::EphemerisContext;
use libephemeris_core::iers::{
    DELTA_T_CACHE_FILENAME, FINALS_CACHE_FILENAME, IersDataSnapshot, LEAP_SECONDS_CACHE_FILENAME,
};
use libephemeris_core::time::parse_leap_seconds_iers;
use serde::Deserialize;

use super::{LebValidationPolicy, LibEphemerisBackend, StorageMode, validation::snapshot_sha256};
use crate::foundation::error::{KerykeionError, Result};

/// The reviewed identity of one uncompressed IERS file and its parsed row count.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IersTable {
    /// SHA-256 of the original bytes, as 64 hexadecimal digits.
    pub sha256: String,
    /// Expected number of rows retained by the SDK, excluding comments and headers.
    pub rows: usize,
}

/// All three tables are mandatory; bundled leap seconds cannot replace a file.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IersManifest {
    /// Earth orientation observations and predictions from `finals2000A.data`.
    pub finals: IersTable,
    /// IERS-format `leap_seconds.dat` (not the IETF NTP format).
    pub leap_seconds: IersTable,
    /// Monthly observations from `deltat.data`.
    pub delta_t: IersTable,
}

/// Preserved selection for a new preparation, not a second copy of the parsed rows.
#[derive(Clone)]
pub(super) struct IersBinding {
    /// Directory containing the three SDK cache basenames.
    directory: PathBuf,
    /// Trusted identities retained across close and reopen.
    manifest: IersManifest,
}

impl LibEphemerisBackend {
    /// Bind cumulative LEB files and offline IERS Delta-T inputs to one owner.
    ///
    /// The SDK owns interpolation and behavior outside the observed intervals.
    /// This operation never downloads data. It installs the authenticated rows
    /// before returning, shares them across requests and revalidates them after
    /// close. File age and release selection are the caller's responsibility.
    ///
    /// # Errors
    ///
    /// Returns the cumulative image admission error, or refuses missing, unreadable,
    /// oversized (over 16 MiB per file), digest-mismatched or incomplete IERS data.
    pub fn with_cumulative_leb_and_iers(
        directory: PathBuf,
        active_tier: &str,
        validation: LebValidationPolicy,
        iers_directory: PathBuf,
        manifest: IersManifest,
    ) -> Result<Self> {
        Self::with_cumulative_leb_directory_with_validation(directory, active_tier, validation)?
            .bind_offline_iers(iers_directory, manifest)
    }

    /// Read a reviewed, immutable cumulative LEB release by index with offline IERS tables.
    ///
    /// Every selected image needs a SHA-256 entry keyed by its exact path. The
    /// SDK streams each digest through the descriptor retained for calculations.
    /// Keep each inode unchanged from admission until the last derived context
    /// is dropped. Publish replacements as new files, never by rewriting or
    /// truncating a live file. For mutable files, use [`Self::with_cumulative_leb_and_iers`],
    /// whose strict manifest keeps the whole authenticated bytes in memory.
    ///
    /// Each image has a 3 MiB decoded cache ceiling, 8 MiB metadata and 64 MiB
    /// working budgets. Compressed ranges are limited to 4 MiB, decoded frames
    /// and decoder windows to 8 MiB. These are not total process memory limits.
    /// Lazy block errors surface during evaluation. Reopen repeats admission.
    ///
    /// # Errors
    ///
    /// Rejects invalid tiers, unreadable images, invalid indices, resource limit
    /// failures, absent or mismatched identities and the same IERS failures as
    /// [`Self::with_cumulative_leb_and_iers`]. No alternate reader is attempted.
    pub fn with_indexed_cumulative_leb_and_iers(
        directory: PathBuf,
        active_tier: &str,
        image_digests: BTreeMap<PathBuf, String>,
        iers_directory: PathBuf,
        manifest: IersManifest,
    ) -> Result<Self> {
        Self::with_cumulative_leb_directory_storage(
            directory,
            active_tier,
            LebValidationPolicy::StrictManifest(image_digests),
            StorageMode::Indexed,
        )?
        .bind_offline_iers(iers_directory, manifest)
    }

    /// Prepare a new generation before any caller can acquire its context.
    ///
    /// # Errors
    ///
    /// Propagates input authentication and context preparation failures.
    fn bind_offline_iers(mut self, directory: PathBuf, manifest: IersManifest) -> Result<Self> {
        self.iers = Some(IersBinding {
            directory,
            manifest,
        });
        self.base_context()?;
        Ok(self)
    }
}

impl IersBinding {
    /// Parse only the verified buffers, never a second read of mutable files.
    ///
    /// # Errors
    ///
    /// Rejects file admission failures and any missing or unexpected SDK rows.
    pub(super) fn attach(&self, context: &mut EphemerisContext) -> Result<()> {
        let manifest = &self.manifest;
        let finals = manifest
            .finals
            .read(&self.directory.join(FINALS_CACHE_FILENAME))?;
        let leaps = manifest
            .leap_seconds
            .read(&self.directory.join(LEAP_SECONDS_CACHE_FILENAME))?;
        let monthly = manifest
            .delta_t
            .read(&self.directory.join(DELTA_T_CACHE_FILENAME))?;
        let rows = IersDataSnapshot::from_texts(Some(&finals), Some(&leaps), Some(&monthly));
        let counts = rows.counts();
        manifest
            .finals
            .check_rows(FINALS_CACHE_FILENAME, counts.finals)?;
        manifest
            .delta_t
            .check_rows(DELTA_T_CACHE_FILENAME, counts.delta_t)?;
        // The general SDK parser substitutes bundled leaps on malformed input.
        // Compare with its non-fallback IERS parser, not just the loaded count.
        let parsed = parse_leap_seconds_iers(&leaps);
        manifest
            .leap_seconds
            .check_rows(LEAP_SECONDS_CACHE_FILENAME, parsed.len())?;
        if parsed != rows.leap_seconds() {
            return Err(KerykeionError::BackendFailure(
                "IERS leap-second rows differ from the ordered input table".into(),
            ));
        }
        context.set_iers_auto_download(Some(false));
        context.set_iers_delta_t(Some(true));
        context.attach_iers_rows(rows);
        Ok(())
    }
}

impl IersTable {
    /// Read a bounded regular file and decode the verified bytes as SDK Latin-1 text.
    ///
    /// # Errors
    ///
    /// Retains the filesystem cause or reports a refused file, size or digest.
    fn read(&self, path: &Path) -> Result<String> {
        const MAX_BYTES: u64 = 16 * 1024 * 1024;
        let io =
            |error| KerykeionError::from_io(path.display().to_string(), "read IERS data", error);
        if !path.symlink_metadata().map_err(io)?.is_file() {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "Expected a regular IERS file: {}",
                path.display()
            )));
        }
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(io)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(io)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "IERS file {} exceeds {MAX_BYTES} bytes",
                path.display()
            )));
        }
        let actual = snapshot_sha256(&bytes);
        if !actual.eq_ignore_ascii_case(&self.sha256) {
            return Err(KerykeionError::BackendFailure(format!(
                "IERS SHA-256 mismatch for {}: found {actual}",
                path.display()
            )));
        }
        Ok(bytes.into_iter().map(char::from).collect())
    }

    /// Require the declared positive number of usable records.
    ///
    /// # Errors
    ///
    /// Rejects empty or partially parsed tables even when their bytes matched.
    fn check_rows(&self, file: &str, actual: usize) -> Result<()> {
        if actual == 0 || actual != self.rows {
            return Err(KerykeionError::BackendFailure(format!(
                "IERS {file} needs {} rows (at least one), parsed {actual}",
                self.rows
            )));
        }
        Ok(())
    }
}
