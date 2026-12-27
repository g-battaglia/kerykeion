//! Explicit single-tier/cumulative grouped binding, with per-container identity.
//!
//! Uses the producer's live distribution group and eligible-tier registries.
//! No ad-hoc scan, retired companions, implicit tier widening or downloads.
//! Cumulative provisioning is explicit; environment/TOML default setup is separate.

use std::path::PathBuf;

use crate::backend::diagnostics::LebCalculationMode;
use crate::foundation::error::{KerykeionError, Result};
use libephemeris_core::context::Tier;
use libephemeris_core::leb::LebFile;

use super::lifecycle::{
    LebLifecycle, LebSourceSelection, cumulative_group_paths, directory_group_paths,
};
use super::{AdditionalLebImage, LebValidationPolicy, LibEphemerisBackend, StorageMode};

impl LibEphemerisBackend {
    /// Bind all live LEB2 distribution groups from one explicit precision tier.
    ///
    /// `directory` contains `{tier}_{group}.leb2`; `precision_tier` accepts
    /// exact `base`, `medium`, `extended` (no case/whitespace normalization). Group
    /// order is core, asteroids, exotics, apogee. Retired Uranian companions
    /// are deliberately never consulted. Every required container must decode
    /// under the hash-free compatible default policy. No downloads or filename
    /// substitutions occur. The directory is the dataset identity; inventory
    /// retains every actual file and coverage its particular review status.
    ///
    /// This explicitly bound single-tier setup is NOT cumulative source-default
    /// tier discovery: no claim of automatic cross-tier/date fallback. Contexts
    /// keep the selected tier and sealed networking. Immutable images and
    /// bounded coefficient caches are shared; observer/sidereal state is private.
    ///
    /// # Errors
    /// Invalid tier is configuration failure. Missing/unreadable containers and
    /// corrupt containers use [`Self::with_leb_file`]'s hard
    /// failures. Partial required sets never become a successful empty inventory.
    ///
    /// ```no_run
    /// use std::path::PathBuf;
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// // Requires real distribution data; exercised by integration tests.
    /// let backend = LibEphemerisBackend::with_leb_directory(
    ///     PathBuf::from("/data/libephemeris/leb"), "base",
    /// )?;
    /// # Ok::<(), kerykeion_core::foundation::error::KerykeionError>(())
    /// ```
    pub fn with_leb_directory(directory: PathBuf, precision_tier: &str) -> Result<Self> {
        Self::with_leb_directory_with_validation(
            directory,
            precision_tier,
            LebValidationPolicy::Compatible,
        )
    }

    /// Single-tier grouped binding with explicit snapshot admission policy.
    /// Every required file uses this policy; strict mode requires all paths
    /// in its manifest. Selection/errors follow [`Self::with_leb_directory`].
    pub fn with_leb_directory_with_validation(
        directory: PathBuf,
        precision_tier: &str,
        validation: LebValidationPolicy,
    ) -> Result<Self> {
        Self::with_leb_directory_storage(
            directory,
            precision_tier,
            validation,
            StorageMode::selected(),
        )
    }

    /// Group selection shared by owned and explicitly admitted mapped configurations.
    pub(super) fn with_leb_directory_storage(
        directory: PathBuf,
        precision_tier: &str,
        validation: LebValidationPolicy,
        storage: StorageMode,
    ) -> Result<Self> {
        let tier = Tier::from_name(precision_tier).ok_or_else(|| KerykeionError::InvalidConfiguration(
            format!("Invalid LibEphemeris precision tier {precision_tier:?}; expected base, medium or extended")))?;
        // The producer group registry is nonempty and starts with the
        // physical core, which keeps the core-first dispatch order.
        let mut paths = directory_group_paths(&directory, tier);
        if paths.is_empty() {
            return Err(KerykeionError::BackendFailure(
                "LEB distribution group registry is empty".to_owned(),
            ));
        }
        let core_path = paths.remove(0);
        let mut backend = Self::with_leb_file_storage(core_path, validation, storage)?;
        for path in paths {
            backend.bind_additional(path)?;
        }
        backend.dataset_directory = Some(directory.to_string_lossy().into_owned());
        backend.lifecycle = LebLifecycle::bound(
            LebCalculationMode::Leb,
            LebSourceSelection::Directory {
                directory,
                tier: tier.as_name().to_owned(),
            },
            backend
                .dataset_directory
                .clone()
                .expect("dataset directory just set"),
        );
        Ok(backend)
    }

    /// Bind the source's cumulative eligible-tier set from a real directory.
    ///
    /// Exact `active_tier` values are `base`, `medium`, `extended`. Base admits
    /// Base; Medium admits Base + Medium; Extended admits all three. Every live
    /// group in every admitted tier is required and structurally checked. Source
    /// priority is Base → Medium → Extended, selecting the first tier covering
    /// each actual evaluation date, including retarded/speed-sample TT dates and
    /// the nutation carrier. This is not a different engine/data fallback.
    ///
    /// The explicit active tier remains in all per-call contexts. Inventory is
    /// the real bound file set; date-aware coverage uses the selected file's
    /// bounds/review fact, or the source's unlabeled union outside all windows.
    /// Existing single-file and single-tier constructors keep their behavior.
    ///
    /// # Errors
    /// Invalid tier, missing/corrupt/mismatched required artifact, or an
    /// ineligible bound set fails; no download or partial successful setup.
    /// This constructor does not read environment/TOML configuration or enable
    /// non-LEB modes. Those separate setup capabilities must be explicit.
    ///
    /// ```no_run
    /// use std::path::PathBuf;
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// // Real cumulative distribution data required; integration example runs it.
    /// let backend = LibEphemerisBackend::with_cumulative_leb_directory(
    ///     PathBuf::from("/data/libephemeris/leb"), "medium",
    /// )?;
    /// # Ok::<(), kerykeion_core::foundation::error::KerykeionError>(())
    /// ```
    pub fn with_cumulative_leb_directory(directory: PathBuf, active_tier: &str) -> Result<Self> {
        Self::with_cumulative_leb_directory_with_validation(
            directory,
            active_tier,
            LebValidationPolicy::Compatible,
        )
    }

    /// Cumulative grouped binding with explicit snapshot admission policy.
    /// All eligible-tier files must satisfy the same policy. Date routing and
    /// failures follow [`Self::with_cumulative_leb_directory`].
    pub fn with_cumulative_leb_directory_with_validation(
        directory: PathBuf,
        active_tier: &str,
        validation: LebValidationPolicy,
    ) -> Result<Self> {
        Self::with_cumulative_leb_directory_storage(
            directory,
            active_tier,
            validation,
            StorageMode::selected(),
        )
    }

    /// Cumulative selection shared by owned, indexed and mapped configurations.
    pub(super) fn with_cumulative_leb_directory_storage(
        directory: PathBuf,
        active_tier: &str,
        validation: LebValidationPolicy,
        storage: StorageMode,
    ) -> Result<Self> {
        let active = Tier::from_name(active_tier).ok_or_else(|| KerykeionError::InvalidConfiguration(
            format!("Invalid LibEphemeris precision tier {active_tier:?}; expected base, medium or extended")))?;
        // Binding order is the source priority Base → Medium → Extended
        // restricted to the eligible set, like the grouped binding's
        // attach sequence.
        let mut paths = cumulative_group_paths(&directory, active);
        if paths.is_empty() {
            return Err(KerykeionError::BackendFailure(
                "LEB distribution group registry is empty".to_owned(),
            ));
        }
        let core_path = paths.remove(0);
        let mut backend = Self::with_leb_file_storage(core_path, validation, storage)?;
        for path in paths {
            backend.bind_additional(path)?;
        }
        backend.dataset_directory = Some(directory.to_string_lossy().into_owned());
        backend.cumulative_tier = Some(active);
        backend.lifecycle = LebLifecycle::bound(
            LebCalculationMode::Leb,
            LebSourceSelection::Cumulative {
                directory,
                active_tier: active.as_name().to_owned(),
            },
            backend
                .dataset_directory
                .clone()
                .expect("dataset directory just set"),
        );
        Ok(backend)
    }

    /// Bind one more container file as an additional image, preserving its
    /// path label and individual snapshot-verification fact.
    pub(super) fn bind_additional(&mut self, path: PathBuf) -> Result<()> {
        let (image, reviewed) = self.storage.load(&path, &self.validation)?;
        if let Some(bytes_per_image) = self.decoded_cache_budget {
            image
                .set_chunk_cache_byte_budget(bytes_per_image)
                .map_err(|error| KerykeionError::BackendFailure(error.to_string()))?;
        }
        self.additional_images.push(AdditionalLebImage {
            label: path.to_string_lossy().into_owned(),
            image,
            reviewed,
        });
        Ok(())
    }

    /// A promoted SDK context keeps the original admission policy only while
    /// it serves the same explicit snapshots in the same order. Their clones
    /// share decoded indices, including for positional images that lack bytes.
    pub(super) fn matches_bound_leb(&self, images: &[LebFile]) -> bool {
        self.image.is_some()
            && images.len() == 1 + self.additional_images.len()
            && self
                .bound_images()
                .zip(images)
                .all(|((_, bound, _), active)| {
                    bound
                        .index()
                        .ok()
                        .zip(active.index().ok())
                        .is_some_and(|(bound, active)| std::ptr::eq(bound, active))
                })
    }

    /// Actual bound containers in calculation/first-wins dispatch order.
    /// Each tuple carries path, immutable image and its individual manifest
    /// fact. No allocation or aggregate review assumption; scope is adapter-only.
    /// After [`LibEphemerisBackend::close`] the primary image is gone and the
    /// additional set is empty, so this yields nothing (coverage and
    /// inventory read the closed state instead of a stale set).
    pub(super) fn bound_images(&self) -> impl Iterator<Item = (&str, &LebFile, bool)> {
        self.image
            .as_ref()
            .map(|image| (self.label.as_str(), image, self.reviewed))
            .into_iter()
            .chain(
                self.additional_images
                    .iter()
                    .map(|image| (image.label.as_str(), &image.image, image.reviewed)),
            )
    }
}
