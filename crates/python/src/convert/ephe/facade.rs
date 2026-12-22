//! Typed raw facade boundary and owner configuration, captured from real setters.
use super::EphemerisHandle;
use kerykeion_core::backend::libephemeris::{CapturedNativeConfiguration, LebDiscoveryEnv};
use kerykeion_core::backend::session::configuration::{
    FacadeConfiguration, SessionConfiguration, SiderealSelection,
};
use kerykeion_core::backend::session::selection::Selection;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyAnyMethods, PyBytes, PyModule, PyTuple};
use pyo3::{Borrowed, Bound, FromPyObject, PyAny, PyErr, PyResult, Python};
use std::path::PathBuf;

/// Preserve omitted versus explicit native flags without a Python sentinel.
#[derive(Clone, Copy)]
pub(crate) enum Flags {
    Omitted,
    Explicit(i32),
}
impl<'a, 'py> FromPyObject<'a, 'py> for Flags {
    type Error = PyErr;
    fn extract(value: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        value.extract::<i32>().map(Self::Explicit)
    }
}
/// One native system byte, admitted at the public data boundary.
#[derive(Clone, Copy)]
pub(crate) struct HouseSystem(pub(crate) u8);
impl<'a, 'py> FromPyObject<'a, 'py> for HouseSystem {
    type Error = PyErr;
    fn extract(value: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        house_system(&value).map(Self)
    }
}

impl Flags {
    fn value(self) -> Option<i32> {
        match self {
            Self::Omitted => None,
            Self::Explicit(value) => Some(value),
        }
    }
}

/// Native selection state, never reconstructed from private Python attributes.
/// Configuration snapshots are owned values, not borrows of the selected SDK.
/// The root handle remains the lifecycle owner of this state and native session.
#[derive(Clone, Default)]
pub(super) struct State {
    configuration: FacadeConfiguration,
    selection: Selection,
    closed: bool,
    import_mode: Option<String>,
    import_configuration: Option<CapturedNativeConfiguration>,
    diagnostic: String,
    /// No override, an explicit reset, or a directory to scan for local SPKs.
    pub(super) native_path: Option<Option<PathBuf>>,
    pub(super) helper_path: Option<PathBuf>,
    /// Explicit main kernel name, distinct from the SPK search directory.
    jpl_file: Option<String>,
}

impl State {
    pub(super) fn new(selection: Selection, import_mode: Option<String>) -> Self {
        Self {
            selection,
            import_mode,
            ..Self::default()
        }
    }

    pub(super) fn capture_import_configuration<'py>(
        &mut self,
        py: Python<'py>,
        finish_logging: impl FnOnce(Bound<'py, PyAny>) -> PyResult<()>,
    ) -> PyResult<()> {
        if let Selection::Import { mode, .. } = &self.selection {
            // The vendor configuration is loaded once per Python runtime. A
            // facade reload can select another mode without re-reading files.
            static CONFIGURATION: PyOnceLock<CapturedNativeConfiguration> = PyOnceLock::new();
            let configuration = CONFIGURATION.get_or_try_init(py, || {
                let home = LebDiscoveryEnv::from_process().home.unwrap_or_default();
                let configuration = CapturedNativeConfiguration::capture(home, mode.as_deref())
                    .map_err(|error| crate::errors::native_error(error, &[]))?;
                for warning in configuration.warnings() {
                    crate::ephe_configuration_typed::native_user_warning(py, &warning)?;
                }
                crate::ephe_calendar::namespace::configure_libephemeris_logger(
                    py,
                    &configuration,
                    finish_logging,
                )?;
                Ok::<_, PyErr>(configuration)
            })?;
            self.import_configuration = Some(
                configuration
                    .for_mode(mode.as_deref())
                    .map_err(|error| crate::errors::native_error(error, &[]))?,
            );
        }
        Ok(())
    }
}

/// Owned metadata captured from the actual selected native facade.
/// No Python namespace or additional backend query is involved.
pub(crate) struct FacadeMetadata {
    pub(crate) engine: &'static str,
    pub(crate) closed: bool,
    pub(crate) native_path: Option<Option<PathBuf>>,
}

/// Restore explicit settings after construction or an SDK close, which clears
/// both the search directory and main filename. Setting a directory discovers
/// local SPKs; opening the main kernel remains deferred until calculation.
fn restore_lib_paths(
    owner: &Bound<'_, PyAny>,
    path: Option<&Option<PathBuf>>,
    filename: Option<&str>,
) -> PyResult<()> {
    if let Some(path) = path {
        crate::session::facade_path(owner, path.as_deref())?;
    }
    if let Some(filename) = filename {
        crate::session::facade_ephemeris_file(owner, filename)?;
    }
    Ok(())
}

impl EphemerisHandle {
    pub(crate) fn import_configuration(&self) -> Option<CapturedNativeConfiguration> {
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .import_configuration
            .clone()
    }

    /// Apply a typed path once, or retain it for the next explicit reopen.
    pub(super) fn apply_ephe_path(&self, py: Python<'_>, path: Option<PathBuf>) -> PyResult<()> {
        {
            let mut state = self.state.lock().expect("native ephemeris configuration");
            if state.closed {
                state.native_path = Some(path);
                return Ok(());
            }
            if state.selection.engine() == "leb"
                && state.native_path.as_ref().is_some_and(|current| {
                    current.as_deref().map(std::path::Path::as_os_str)
                        == path.as_deref().map(std::path::Path::as_os_str)
                })
            {
                return Ok(());
            }
        }
        let owner = self.facade_owner(py)?;
        if self.facade_is_leb() {
            crate::session::facade_path(&owner, path.as_deref())?;
        } else {
            return Err(pyo3::exceptions::PyNotImplementedError::new_err(
                "native Swiss is not compiled",
            ));
        }
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .native_path = Some(path);
        Ok(())
    }

    /// Snapshot the raw native configuration at a public adapter boundary.
    pub(crate) fn raw_configuration(&self) -> FacadeConfiguration {
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .configuration
            .clone()
    }

    /// Store an observer only after its selected native setter succeeds.
    pub(crate) fn store_raw_observer(&self, observer: Option<(f64, f64, f64)>) {
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .configuration
            .set_raw_observer(observer);
    }

    /// Run a subject callback with its site while the caller owns the session.
    /// Raw reads observe that site and the previous observer is restored on exit.
    pub(crate) fn with_callback_observer<T>(
        &self,
        observer: (f64, f64, f64),
        call: impl FnOnce() -> PyResult<T>,
    ) -> PyResult<T> {
        struct RestoreObserver<'a> {
            owner: &'a EphemerisHandle,
            previous: Option<(f64, f64, f64)>,
        }

        impl Drop for RestoreObserver<'_> {
            fn drop(&mut self) {
                self.owner.replace_callback_observer(self.previous);
            }
        }

        let _restore = RestoreObserver {
            owner: self,
            previous: self.replace_callback_observer(Some(observer)),
        };
        call()
    }

    fn replace_callback_observer(
        &self,
        observer: Option<(f64, f64, f64)>,
    ) -> Option<(f64, f64, f64)> {
        std::mem::replace(
            &mut self
                .state
                .lock()
                .expect("native ephemeris configuration")
                .configuration
                .observer,
            observer,
        )
    }

    /// Store the admitted raw sidereal selection after the owner accepts it.
    pub(crate) fn store_raw_sidereal(&self, selection: SiderealSelection) {
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .configuration
            .set_raw_sidereal(selection);
    }

    /// Temporarily expose the request's sidereal operands to a captured callback.
    pub(crate) fn replace_callback_sidereal(
        &self,
        selection: Option<SiderealSelection>,
    ) -> Option<SiderealSelection> {
        std::mem::replace(
            &mut self
                .state
                .lock()
                .expect("native ephemeris configuration")
                .configuration
                .sidereal,
            selection,
        )
    }

    /// Retain the JPL filename accepted by the actual selected native owner.
    pub(crate) fn store_jpl_file(&self, file: String) {
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .jpl_file = Some(file);
    }

    /// Snapshot public metadata before invoking or projecting a service.
    pub(crate) fn metadata_state(&self) -> FacadeMetadata {
        let state = self.state.lock().expect("native ephemeris configuration");
        FacadeMetadata {
            engine: state.selection.engine(),
            closed: state.closed,
            native_path: state.native_path.clone(),
        }
    }

    pub(super) fn uses_import_discovery(&self) -> bool {
        let state = self.state.lock().expect("native ephemeris configuration");
        matches!(&state.selection, Selection::Import { path, .. } if path.as_os_str().is_empty())
    }
}

/// A typed bridge accepts only the actual native facade identity.
pub(crate) fn handle_for<'py>(
    provider: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, EphemerisHandle>> {
    provider
        .cast::<EphemerisHandle>()
        .cloned()
        .map_err(Into::into)
}

impl EphemerisHandle {
    /// Publish the admitted public session frame on the same native handle.
    /// This changes only typed configuration; it performs no Python lookup,
    /// calculation, provider recapture or namespace synchronization.
    pub(crate) fn begin_position_context(&self, options: SessionConfiguration) -> PyResult<()> {
        options
            .validate(true)
            .map_err(pyo3::exceptions::PyValueError::new_err)?;
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .configuration
            .begin_session(options);
        Ok(())
    }

    /// Return the current declared public frame as typed data, once at entry.
    /// No Python configuration object, namespace or mutable reference is read.
    pub(crate) fn current_position_context(&self) -> Option<SessionConfiguration> {
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .configuration
            .active
            .clone()
    }

    /// Snapshot the active public frame and its applied path without Python.
    /// The returned owned values are projected only after the mutex is released.
    pub(crate) fn current_position_context_with_path(
        &self,
    ) -> (Option<SessionConfiguration>, Option<PathBuf>) {
        let state = self.state.lock().expect("native ephemeris configuration");
        (
            state.configuration.active.clone(),
            state.native_path.clone().flatten(),
        )
    }

    /// Clear the per-call native frame while preserving the selected image.
    /// Factory scopes use explicit configurations, so a reset needs no Python
    /// operation or close/reopen cycle.
    pub(crate) fn reset_position_context(&self) {
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .configuration = FacadeConfiguration::default();
    }
    /// Read the selected engine once for argument-only calendar conversion.
    pub(crate) fn facade_is_leb(&self) -> bool {
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .selection
            .engine()
            == "leb"
    }

    /// Capture an open selection, constructing its lazy owner without a call.
    /// Return an owning reference, not a native backend borrow; capture can keep
    /// it alive across a subject while each typed service borrows separately.
    /// Pure calendar operations remain available on a closed facade; actual
    /// calculations retain their public closed-handle error.
    pub(super) fn open_owner<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        if self
            .state
            .lock()
            .expect("native ephemeris configuration")
            .closed
        {
            Ok(None)
        } else {
            self.facade_owner(py).map(Some)
        }
    }

    /// Clone the actual owning reference before any native service executes.
    /// Only an unbound selected owner is constructed; no facade method runs.
    pub(crate) fn facade_owner<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.selected_owner(py, true)
    }

    /// Reuse the same selected owner for public descriptive metadata.
    /// The facade's closed flag is preserved; calculations still require open.
    pub(crate) fn metadata_owner<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.selected_owner(py, false)
    }

    /// Allow a pure calendar read to bind the same explicit configuration
    /// for the call when the retained owner has released its data on close.
    /// The temporary owner is never published and never opens the facade.
    pub(super) fn calendar_owner<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let selection = {
            let state = self.state.lock().expect("native ephemeris configuration");
            state.closed.then(|| state.selection.clone())
        };
        match selection {
            Some(selection) => self.construct_owner(py, &selection),
            None => self.metadata_owner(py),
        }
    }

    /// Refuse a closed handle before acquiring resources for a calculation.
    pub(crate) fn require_open(&self, py: Python<'_>) -> PyResult<()> {
        if self
            .state
            .lock()
            .expect("native ephemeris configuration")
            .closed
        {
            return Err(public_error(
                py,
                "EpheSessionClosedError",
                "The shared ephemeris handle is closed; call ephe.reopen() before calculating again.",
            ));
        }
        Ok(())
    }

    /// Clone or construct the selected owner without retaining either mutex.
    /// Native service borrows belong to individual typed operations, not this
    /// publication/lifecycle boundary or the complete caller invocation.
    fn selected_owner<'py>(
        &self,
        py: Python<'py>,
        require_open: bool,
    ) -> PyResult<Bound<'py, PyAny>> {
        if require_open {
            self.require_open(py)?;
        }
        if let Some(owner) = self
            .owner
            .lock()
            .expect("native ephemeris owner")
            .as_ref()
            .filter(|owner| !owner.is_none(py))
        {
            return Ok(owner.clone_ref(py).into_bound(py));
        }
        let state = self
            .state
            .lock()
            .expect("native ephemeris configuration")
            .clone();
        let owner = self.construct_owner(py, &state.selection)?;
        let previous = self
            .owner
            .lock()
            .expect("native ephemeris owner")
            .replace(owner.clone().unbind());
        drop(previous);
        Ok(owner)
    }

    /// Construct only the selected existing native service and restore manual settings.
    fn construct_owner<'py>(
        &self,
        py: Python<'py>,
        selection: &Selection,
    ) -> PyResult<Bound<'py, PyAny>> {
        let owner = match selection {
            Selection::Swiss | Selection::Analytical => {
                return Err(pyo3::exceptions::PyRuntimeError::new_err(
                    "native Swiss backend is unavailable in this build",
                ));
            }
            Selection::Import { path, cache, .. } if path.as_os_str().is_empty() => {
                match self.import_configuration() {
                    Some(configuration) => {
                        crate::session::facade_captured_owner(py, &configuration, *cache)?
                    }
                    None => crate::session::facade_selection_create(py, selection)?,
                }
            }
            _ => crate::session::facade_selection_create(py, selection)?,
        };
        let (path, file) = {
            let state = self.state.lock().expect("native ephemeris configuration");
            (state.native_path.clone(), state.jpl_file.clone())
        };
        if selection.engine() == "leb" {
            restore_lib_paths(&owner, path.as_ref(), file.as_deref())?;
        }

        Ok(owner)
    }

    /// Retain the import pin separately from later explicit source selections.
    pub(crate) fn import_mode(&self) -> Option<String> {
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .import_mode
            .clone()
    }
    /// Commit an admitted candidate only after the previous owner closes successfully.
    pub(crate) fn replace_selection(
        &self,
        py: Python<'_>,
        selection: Selection,
        candidate: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        let previous = self
            .owner
            .lock()
            .expect("native ephemeris owner")
            .as_ref()
            .map(|owner| owner.clone_ref(py));
        let previous_is_leb = self.facade_is_leb();
        if previous_is_leb && let Some(owner) = previous.as_ref() {
            crate::session::facade_selection_close(owner.bind(py))?;
        }
        let discarded = self.owner.lock().expect("native ephemeris owner").take();
        let mut state = self.state.lock().expect("native ephemeris configuration");
        state.selection = selection;
        state.closed = false;
        state.configuration.active = None;
        state.diagnostic.clear();
        drop(state);
        *self.owner.lock().expect("native ephemeris owner") =
            candidate.map(|owner| owner.clone().unbind());
        drop(discarded);
        Ok(())
    }
    /// Close the actual owner, preserving its existing SDK selection for reopen.
    pub(crate) fn close_owner(&self, py: Python<'_>) -> PyResult<()> {
        let owner = self
            .owner
            .lock()
            .expect("native ephemeris owner")
            .as_ref()
            .map(|owner| owner.clone_ref(py));
        let leb = self.facade_is_leb();
        if leb && let Some(owner) = owner.as_ref() {
            crate::session::facade_selection_close(owner.bind(py))?;
        }
        let discarded = if leb {
            None
        } else {
            self.owner.lock().expect("native ephemeris owner").take()
        };
        let mut state = self.state.lock().expect("native ephemeris configuration");
        state.configuration = FacadeConfiguration::default();
        state.closed = true;
        drop(state);
        drop(discarded);
        Ok(())
    }
    /// Reopen the same SDK owner or construct the retained provider.
    pub(crate) fn reopen_owner(&self, py: Python<'_>) -> PyResult<()> {
        let state = self
            .state
            .lock()
            .expect("native ephemeris configuration")
            .clone();
        if !state.closed {
            return Ok(());
        }
        let retained = self
            .owner
            .lock()
            .expect("native ephemeris owner")
            .as_ref()
            .map(|owner| owner.clone_ref(py));
        let owner = match retained {
            Some(owner) if state.selection.engine() == "leb" => {
                crate::session::facade_selection_reopen(owner.bind(py))?;
                if let Err(error) = restore_lib_paths(
                    owner.bind(py),
                    state.native_path.as_ref(),
                    state.jpl_file.as_deref(),
                ) {
                    let _ = crate::session::facade_selection_close(owner.bind(py));
                    return Err(error);
                }
                owner.into_bound(py)
            }
            Some(owner) => owner.into_bound(py),
            None => self.construct_owner(py, &state.selection)?,
        };
        let previous = self
            .owner
            .lock()
            .expect("native ephemeris owner")
            .replace(owner.unbind());
        let mut state = self.state.lock().expect("native ephemeris configuration");
        state.closed = false;
        drop(state);
        drop(previous);
        Ok(())
    }
    /// Current public module-style name and the latest actual raw diagnostic.
    pub(super) fn selection_name(&self) -> &'static str {
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .selection
            .label()
    }
    pub(super) fn position_diagnostic(&self) -> String {
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .diagnostic
            .clone()
    }
    /// Snapshot owned mode/site once, without consulting Python state.
    pub(super) fn star_configuration(
        &self,
        flags: i32,
    ) -> PyResult<kerykeion_core::backend::session::configuration::PositionConfiguration> {
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .configuration
            .position(Some(flags), &SessionConfiguration::default())
            .map_err(pyo3::exceptions::PyValueError::new_err)
    }

    /// Admit one factory configuration while raw masks keep frame precedence.
    pub(crate) fn positions_configuration(
        &self,
        flags: i32,
        options: &SessionConfiguration,
    ) -> PyResult<kerykeion_core::backend::session::configuration::PositionConfiguration> {
        let mut raw = options.clone();
        raw.zodiac_type = None;
        raw.perspective_type = None;
        self.configured_position(Some(flags), &raw)
    }

    pub(crate) fn configured_position(
        &self,
        flags: Option<i32>,
        options: &SessionConfiguration,
    ) -> PyResult<kerykeion_core::backend::session::configuration::PositionConfiguration> {
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .configuration
            .position(flags, options)
            .map_err(pyo3::exceptions::PyValueError::new_err)
    }

    pub(super) fn facade_calc_ut<'py>(
        &self,
        py: Python<'py>,
        day: f64,
        body: i32,
        flags: Flags,
        options: SessionConfiguration,
    ) -> PyResult<crate::session::NativePositionTuple> {
        let _scope = crate::ephe_session::enter_read(py)?;
        let configuration = self.configured_position(flags.value(), &options)?;
        let owner = self.facade_owner(py)?;

        crate::session::facade_calc_ut(&owner, day, body, &configuration)
    }

    pub(super) fn facade_houses<'py>(
        &self,
        py: Python<'py>,
        day: f64,
        latitude: f64,
        longitude: f64,
        system: u8,
        flags: i32,
    ) -> PyResult<Bound<'py, PyTuple>> {
        let _scope = crate::ephe_session::enter_read(py)?;
        let (configuration, closed) = {
            let state = self.state.lock().expect("native ephemeris configuration");
            (
                state
                    .configuration
                    .position(Some(flags), &SessionConfiguration::default()),
                state.closed,
            )
        };
        let configuration = configuration.map_err(pyo3::exceptions::PyValueError::new_err)?;
        // Configuration errors keep precedence over the closed-owner error.
        // An open handle was already checked under the same state lock, while
        // the closed case retains the existing public error construction.
        let owner = self.selected_owner(py, closed)?;

        crate::session::facade_houses(
            &owner,
            day,
            latitude,
            longitude,
            system,
            flags,
            &configuration,
        )
    }
}

/// Convert a declared native house selector once. Integers retain the existing
/// facade extension; bytes/text must contain one character, without protocols.
pub(super) fn house_system(value: &Bound<'_, PyAny>) -> PyResult<u8> {
    let invalid = |text: &str| {
        pyo3::exceptions::PyTypeError::new_err(format!(
            "house-system identifier must be a single character, not {}",
            kerykeion_core::foundation::utilities::python_repr_str(text)
        ))
    };
    if let Ok(bytes) = value.cast::<PyBytes>() {
        let mut buffer = std::ptr::null_mut();
        let mut length = 0;
        // SAFETY: the attached object is bytes (including subclasses), so C
        // returns its immutable buffer for this live reference. Passing a real
        // length pointer admits embedded NULs without treating them as endings.
        if unsafe { pyo3::ffi::PyBytes_AsStringAndSize(bytes.as_ptr(), &mut buffer, &mut length) }
            != 0
        {
            return Err(PyErr::fetch(value.py()));
        }
        // SAFETY: successful bytes extraction supplies a nonnull buffer and a
        // nonnegative length. The owned bytes reference outlives this slice.
        let bytes = unsafe { std::slice::from_raw_parts(buffer.cast::<u8>(), length as usize) };
        return match bytes {
            [value] => Ok(*value),
            bytes => Err(invalid(
                &bytes.iter().copied().map(char::from).collect::<String>(),
            )),
        };
    }
    if let Ok(value) = value.extract::<i64>() {
        return Ok(u8::try_from(value).unwrap_or(0));
    }
    if value.is_none() {
        return Err(invalid("None"));
    }
    let text = value.extract::<String>()?;
    let mut letters = text.chars();
    match (letters.next(), letters.next()) {
        (Some(value), None) if u32::from(value) <= 255 => Ok(value as u8),
        _ => Err(invalid(&text)),
    }
}

/// Map only declared public exception classes; no policy/global data is read.
pub(crate) fn public_error(py: Python<'_>, class: &str, message: impl Into<String>) -> PyErr {
    match PyModule::import(py, "kerykeion.ephemeris_backend.backend")
        .and_then(|module| module.getattr(class))
        .and_then(|class| class.call1((message.into(),)))
    {
        Ok(error) => PyErr::from_value(error),
        Err(error) => error,
    }
}

#[cfg(test)]
mod house_system_tests {
    use super::*;
    use pyo3::types::{PyDict, PyType};

    #[test]
    fn bytes_house_selectors_preserve_values_and_invalid_length_errors() -> PyResult<()> {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            for byte in [b'P', b'G', b'g', 0, 255] {
                let value = PyBytes::new(py, &[byte]);
                assert_eq!(value.extract::<HouseSystem>()?.0, byte);
            }
            for (bytes, expected) in [
                (
                    &b""[..],
                    "house-system identifier must be a single character, not ''",
                ),
                (
                    &b"PG"[..],
                    "house-system identifier must be a single character, not 'PG'",
                ),
                (
                    &b"P\0"[..],
                    "house-system identifier must be a single character, not 'P\\x00'",
                ),
                (
                    &b"\xff\0"[..],
                    "house-system identifier must be a single character, not 'ÿ\\x00'",
                ),
            ] {
                let value = PyBytes::new(py, bytes);
                let error = house_system(value.as_any()).unwrap_err();
                assert!(error.is_instance_of::<pyo3::exceptions::PyTypeError>(py));
                assert_eq!(error.value(py).to_string(), expected);
            }
            // Bytes subclasses retain their raw stored byte representation.
            // No caller-supplied conversion or string protocol is consulted.
            let subclass = py.get_type::<PyType>().call1((
                "HouseSelectorBytes",
                (py.get_type::<PyBytes>(),),
                PyDict::new(py),
            ))?;
            let value = subclass.call1((PyBytes::new(py, b"g"),))?;
            assert_eq!(value.extract::<HouseSystem>()?.0, b'g');
            Ok(())
        })
    }
}
