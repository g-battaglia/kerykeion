//! Actual backend, path and subject primitives for standalone diagnostics.
//! The shared collection policy selects all probes, handlers and check rows.
use super::{Error, Result};
use crate::{CliBackend, Outcome};
use kerykeion_core::{
    backend::{
        DataIdentity, DataIdentityService,
        diagnostics::{
            CalculationModeStatus, DiagnosticsService, LebInventory, LebInventoryService,
        },
    },
    foundation::error::KerykeionError,
    subjects::subject::BirthData,
};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

/// Actual consumed metadata and subject-factory capabilities, without CLI policy.
pub(super) trait Services {
    /// Selected engine declaration; no second engine is constructed.
    fn backend_name(&self) -> Result<String>;
    /// Actual selected adapter version/identity label.
    fn backend_version(&self) -> Result<String>;
    /// Actual requested/observed source identity, without calculation.
    fn identity(&self) -> Result<DataIdentity>;
    /// Existing engine-specific calculation regime.
    fn mode(&self) -> Result<CalculationModeStatus>;
    /// Existing LEB inventory, absent on other engines.
    fn inventory(&self) -> Result<Option<LebInventory>>;
    /// Current caller override or existing profile-store service.
    fn store(&self) -> Result<PathBuf>;
    /// Existing native subject construction, projecting only its optional Sun sign.
    fn sample_sign(&self, birth: &BirthData) -> Result<Option<String>>;
}

/// One request's lazily selected backend and original profile-store override.
/// Selection is deferred to the first shared metadata read. No output, directory
/// creation or numerical calculation occurs at construction.
pub(crate) struct NativeServices<'a> {
    select: &'a dyn Fn() -> std::result::Result<CliBackend, Outcome>,
    selected: RefCell<Option<Rc<CliBackend>>>,
    store: Option<&'a Path>,
}
impl<'a> NativeServices<'a> {
    /// Retain real services; each public invocation owns its backend lifetime.
    pub(crate) fn new(
        select: &'a dyn Fn() -> std::result::Result<CliBackend, Outcome>,
        store: Option<&'a Path>,
    ) -> Self {
        Self {
            select,
            selected: RefCell::new(None),
            store,
        }
    }
    /// Resolve once, retaining the selected object for all subsequent probes.
    fn backend(&self) -> Result<Rc<CliBackend>> {
        if let Some(value) = self.selected.borrow().as_ref() {
            return Ok(value.clone());
        }
        let value = Rc::new((self.select)().map_err(Error::Output)?);
        *self.selected.borrow_mut() = Some(value.clone());
        Ok(value)
    }
}
impl Services for NativeServices<'_> {
    fn backend_name(&self) -> Result<String> {
        Ok(self.backend()?.backend_family().into())
    }
    fn backend_version(&self) -> Result<String> {
        Ok(self.backend()?.backend_label())
    }
    fn identity(&self) -> Result<DataIdentity> {
        Ok(self.backend()?.data_identity())
    }
    fn mode(&self) -> Result<CalculationModeStatus> {
        Ok(self.backend()?.diagnostics().mode)
    }
    fn inventory(&self) -> Result<Option<LebInventory>> {
        Ok(self.backend()?.leb_inventory())
    }
    fn store(&self) -> Result<PathBuf> {
        self.store
            .map_or_else(crate::store_dir, |v| Ok(v.to_path_buf()))
            .map_err(Error::Core)
    }
    fn sample_sign(&self, birth: &BirthData) -> Result<Option<String>> {
        let backend = self.backend()?;
        let subject = crate::clock_consumers::create_subject_with_transport(
            backend.as_ref(),
            birth,
            &crate::SealedTransport,
        )?;
        Ok(subject.sun.as_ref().map(|sun| sun.sign.code().into()))
    }
}

/// Stable backend-source labels at the existing identity projection boundary.
/// No source support or actual file usage is inferred from these enum labels.
pub(super) fn source_name(source: kerykeion_core::backend::EphemerisSource) -> &'static str {
    use kerykeion_core::backend::EphemerisSource;
    match source {
        EphemerisSource::Analytical => "analytical",
        EphemerisSource::SwissFiles => "swiss_files",
        EphemerisSource::Jpl => "jpl",
        EphemerisSource::Leb => "leb",
        EphemerisSource::Spk => "spk",
        EphemerisSource::Other => "other",
    }
}
/// Preserve the native OS failure's class/name at the object-protocol boundary.
pub(super) fn io_error(error: std::io::Error) -> Error {
    let name = match error.kind() {
        std::io::ErrorKind::NotFound => "FileNotFoundError",
        std::io::ErrorKind::PermissionDenied => "PermissionError",
        std::io::ErrorKind::AlreadyExists => "FileExistsError",
        _ => "OSError",
    };
    Error::Primitive(name, error.to_string())
}
/// Source-style semantic error class for an existing checked Rust result.
/// The error message remains the actual service message, without debug wrapping.
pub(super) fn core_class(error: &KerykeionError) -> &'static str {
    match error {
        KerykeionError::IoError { .. } => "OSError",
        KerykeionError::InvalidType(_) => "TypeError",
        KerykeionError::MissingField { .. } => "AttributeError",
        KerykeionError::BackendFailure(_)
        | KerykeionError::RequiredCalculationFailed { .. }
        | KerykeionError::UnsupportedCapability { .. }
        | KerykeionError::OptionalPointOmitted { .. } => "KerykeionException",
        KerykeionError::InternalError(_) | KerykeionError::OperationFailed(_) => "RuntimeError",
        KerykeionError::NumericalOverflow(_) => "OverflowError",
        _ => "ValueError",
    }
}

/// Deterministic application-only metadata for essential shared-owner controls.
#[cfg(test)]
pub(super) struct Fixture {
    pub(super) inventory: Option<LebInventory>,
    pub(super) events: RefCell<Vec<&'static str>>,
    pub(super) fail_sample: bool,
}
#[cfg(test)]
impl Fixture {
    pub(super) fn new() -> Self {
        Self {
            inventory: None,
            events: RefCell::new(Vec::new()),
            fail_sample: false,
        }
    }
}
#[cfg(test)]
impl Services for Fixture {
    fn backend_name(&self) -> Result<String> {
        self.events.borrow_mut().push("gather");
        Ok("swisseph".into())
    }
    fn backend_version(&self) -> Result<String> {
        Ok("synthetic metadata".into())
    }
    fn identity(&self) -> Result<DataIdentity> {
        use kerykeion_core::backend::{EngineId, EphemerisSource};
        Ok(DataIdentity {
            engine: EngineId::Swiss,
            source: EphemerisSource::Other,
            data_path: None,
            source_is_requested: false,
            requested_source: EphemerisSource::Analytical,
            requested_data_path: None,
        })
    }
    fn mode(&self) -> Result<CalculationModeStatus> {
        Ok(CalculationModeStatus::SwissFileSelection)
    }
    fn inventory(&self) -> Result<Option<LebInventory>> {
        Ok(self.inventory.clone())
    }
    fn store(&self) -> Result<PathBuf> {
        self.events.borrow_mut().push("checks");
        Ok(std::env::temp_dir().join(format!(
            "kerykeion-diagnostic-absent-fixture-{}",
            std::process::id()
        )))
    }
    fn sample_sign(&self, birth: &BirthData) -> Result<Option<String>> {
        assert_eq!(birth.name, "check");
        assert_eq!(
            (birth.year, birth.month, birth.day, birth.hour, birth.minute),
            (Some(2000), Some(1), Some(1), Some(12), Some(0))
        );
        assert_eq!((birth.lat, birth.lng), (Some(51.5), Some(-0.12)));
        assert_eq!(birth.tz_str.as_deref(), Some("Europe/London"));
        assert!(!birth.online);
        assert!(birth.suppress_geonames_warning);
        if self.fail_sample {
            Err(KerykeionError::InvalidConfiguration("synthetic sample failure".into()).into())
        } else {
            Ok(Some("Cap".into()))
        }
    }
}
