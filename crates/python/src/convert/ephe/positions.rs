//! Captured typed position calls and the documented ephemeris cleanup seam.
use super::{CapturedEphe, EphemerisHandle};
use kerykeion_core::LibEphemerisBackend;
use kerykeion_core::backend::session::configuration::{
    PositionConfiguration, SessionConfiguration, SessionScope,
};
use pyo3::{
    Bound, Py, PyAny, PyErr, PyResult, Python,
    exceptions::{PyAttributeError, PyNotImplementedError, PyValueError},
    types::PyAnyMethods,
};
use std::path::{Path, PathBuf};

/// Native values stay inline; callback values are admitted once at their boundary.
pub(crate) enum PositionWords {
    /// The six components returned by the native calculation.
    Native([f64; 6]),
    /// The coordinate sequence returned by the caller's provider.
    Callback(Vec<f64>),
}

/// Expose both coordinate representations without copying the native array.
impl std::ops::Deref for PositionWords {
    type Target = [f64];

    /// Borrow the components in the order supplied by the provider.
    fn deref(&self) -> &[f64] {
        match self {
            Self::Native(values) => values,
            Self::Callback(values) => values,
        }
    }
}

/// One captured cleanup boundary, either native Lib ownership or public callbacks.
/// The import-mode snapshot is retained before configuration or calculation;
/// unmodified built-in cleanup never invokes a Python method.
pub(crate) enum CapturedCleanup {
    /// A caller replacement retains the exact reset-or-close and mode callbacks.
    Callback {
        /// One public `reset_session` or `close` callable captured at entry.
        reset: Py<PyAny>,
        /// Missing required setters remain errors raised after reset.
        mode: Option<(PyResult<Py<PyAny>>, String)>,
    },
    /// The original Lib handle keeps its actual Runtime owner and import pin.
    Native {
        /// The same handle whose typed per-call frame must be released.
        handle: Py<PyAny>,
        /// Its already selected Lib session, not a Python facade or new owner.
        owner: Py<PyAny>,
        /// Admitted Rust import-mode snapshot; no environment is read at cleanup.
        mode: Option<String>,
        /// An actual public setter override, or its entry-time lookup error.
        /// None retains the original typed native setter.
        mode_callback: Option<PyResult<Py<PyAny>>>,
    },
}

impl CapturedCleanup {
    /// Reset and reapply Lib mode in finally order, retaining callback failures.
    pub(crate) fn finish(self, py: Python<'_>) -> PyResult<()> {
        self.finish_with_context(py, None)
    }

    /// Preserve an application failure beneath any cleanup callback failures.
    /// A failing mode setter replaces a failing reset with that reset as context;
    /// neither failure prevents the captured mode callback from being called.
    pub(crate) fn finish_with_context(self, py: Python<'_>, prior: Option<PyErr>) -> PyResult<()> {
        match self {
            Self::Callback { reset, mode } => {
                finish_reset_mode(py, reset.call0(py).map(|_| ()), prior, || {
                    mode.map(|(setter, mode)| {
                        setter
                            .and_then(|setter| setter.call1(py, (mode,)))
                            .map(|_| ())
                    })
                })
            }
            Self::Native {
                handle,
                owner,
                mode,
                mode_callback,
            } => {
                let reset = native_cleanup_call(owner.bind(py), |backend| backend.reset_session());
                handle
                    .bind(py)
                    .cast::<EphemerisHandle>()?
                    .get()
                    .reset_position_context();
                finish_reset_mode(py, reset, prior, || {
                    mode.map(|mode| match mode_callback {
                        Some(setter) => setter
                            .and_then(|setter| setter.call1(py, (mode,)))
                            .map(|_| ()),
                        None => native_cleanup_call(owner.bind(py), |backend| {
                            backend.set_calc_mode(Some(&mode))
                        }),
                    })
                })
            }
        }
    }

    /// Native cleanup already clears the facade frame; callback cleanup leaves
    /// that typed frame to its existing scope owner.
    fn clears_native_context(&self) -> bool {
        matches!(self, Self::Native { .. })
    }
}

/// Keep reset-before-mode finally order and the original application context.
/// Calling the mode closure is unconditional, including a failed reset.
fn finish_reset_mode(
    py: Python<'_>,
    reset: PyResult<()>,
    prior: Option<PyErr>,
    mode: impl FnOnce() -> Option<PyResult<()>>,
) -> PyResult<()> {
    let reset = reset.inspect_err(|error| {
        if let Some(prior) = &prior {
            error.set_context(py, Some(prior.clone_ref(py)));
        }
    });
    match mode() {
        None | Some(Ok(())) => reset,
        Some(Err(error)) => {
            if let Err(reset) = reset {
                error.set_context(py, Some(reset));
            } else if let Some(prior) = prior {
                error.set_context(py, Some(prior));
            }
            Err(error)
        }
    }
}

/// Release the exclusive owner borrow before projecting a native cleanup error.
/// The same Runtime is used for reset and re-pin, with no Session acquisition.
fn native_cleanup_call(
    owner: &Bound<'_, PyAny>,
    call: impl FnOnce(
        &mut kerykeion_core::backend::libephemeris::LibEphemerisBackend,
    ) -> kerykeion_core::Result<()>,
) -> PyResult<()> {
    crate::session::with_captured_backend(owner, call)
        .ok_or_else(|| {
            pyo3::exceptions::PyTypeError::new_err("the owner is not native LibEphemeris")
        })??
        .map_err(|error| crate::errors::native_error(error, &[]))
}

/// One public calculation scope over the already captured provider and owner.
/// Keeping references and a scope lease does not retain a native backend borrow;
/// each service releases that borrow before callbacks or Python projection.
pub(crate) struct CapturedPositions<'a, 'py> {
    /// Provider and native owner selected at the public call boundary.
    captured: &'a CapturedEphe<'py>,
    /// Default calculation flags for reads without an explicit mask.
    flags: i32,
    /// Native frame, absent when the caller supplies the position service.
    configuration: Option<PositionConfiguration>,

    /// Reset and mode reapplication, consumed exactly once at scope exit.
    cleanup: Option<CapturedCleanup>,
    /// Restoration record for a temporary native directory change.
    path: Option<ScopedNativePath>,
    /// Whether the facade still needs a reset after the captured cleanup.
    reset_native_context: bool,
    /// Own the declared session scope, not an SDK borrow across its callbacks.
    scope: Option<SessionScope>,
}

/// Owned session lease for a documented public context manager.
/// It retains only captured cleanup/owner references and the native scope.
pub(crate) struct CapturedScope {
    /// Reset and mode reapplication transferred from the position reader.
    cleanup: Option<CapturedCleanup>,
    /// Directory to restore after the reset.
    path: Option<ScopedNativePath>,
    /// Handle whose frame is not cleared by the captured reset itself.
    native: Option<Py<PyAny>>,
    /// Session lease held until cleanup and path restoration finish.
    scope: Option<SessionScope>,
}

/// The original manual path on the same public owner.
struct ScopedNativePath {
    /// Owner that received the temporary directory.
    handle: Py<EphemerisHandle>,
    /// Facade choice: implicit, explicitly cleared or explicitly set.
    previous: Option<Option<PathBuf>>,
    /// Effective SDK directory to restore, including implicit discovery.
    original: Option<PathBuf>,
    /// Implicit directory the SDK may keep after a successful factory call.
    retained_default: Option<PathBuf>,
}

impl ScopedNativePath {
    /// Restore the public selection, retaining a matching SDK default only on success.
    fn restore(self, py: Python<'_>, completed: bool) -> PyResult<()> {
        let handle = self.handle.bind(py).get();
        if let Some(retained) = &self.retained_default
            && completed
            && handle.uses_import_discovery()
        {
            let mut state = handle.state.lock().expect("native ephemeris configuration");
            if state
                .native_path
                .as_ref()
                .and_then(Option::as_deref)
                .map(Path::as_os_str)
                == Some(retained.as_os_str())
            {
                // The SDK reset retains the already admitted default path. Keep
                // the facade's implicit configuration for the next public call.
                state.native_path = self.previous;
                return Ok(());
            }
        }
        handle.apply_ephe_path(py, self.original)?;
        handle
            .state
            .lock()
            .expect("native ephemeris configuration")
            .native_path = self.previous;
        Ok(())
    }
}

/// Attempt restoration even on failure, giving reset errors precedence.
fn restore_path(
    py: Python<'_>,
    path: Option<ScopedNativePath>,
    cleanup: PyResult<()>,
    prior: Option<PyErr>,
) -> PyResult<()> {
    let completed = cleanup.is_ok() && prior.is_none();
    let restored = path
        .map(|path| path.restore(py, completed))
        .transpose()
        .map(|_| ());
    match cleanup {
        Err(error) => Err(error),
        Ok(()) => restored.inspect_err(|error| {
            if let Some(prior) = prior {
                error.set_context(py, Some(prior));
            }
        }),
    }
}

impl CapturedScope {
    /// Finish the captured reset-or-close before releasing the native lease.
    pub(crate) fn finish(mut self, py: Python<'_>, prior: Option<PyErr>) -> PyResult<()> {
        let result = self
            .cleanup
            .take()
            .map(|cleanup| {
                cleanup.finish_with_context(py, prior.as_ref().map(|error| error.clone_ref(py)))
            })
            .transpose()
            .map(|_| ());
        if let Some(native) = self.native.take() {
            native
                .bind(py)
                .cast::<EphemerisHandle>()?
                .get()
                .reset_position_context();
        }
        let result = restore_path(py, self.path.take(), result, prior);
        self.scope.take();
        result
    }
}

/// Release abandoned contexts without repeating an explicit exit.
impl Drop for CapturedScope {
    /// Attempt cleanup before the lease drops, even when no caller can receive errors.
    fn drop(&mut self) {
        if self.cleanup.is_some() || self.native.is_some() || self.path.is_some() {
            Python::attach(|py| {
                if let Some(cleanup) = self.cleanup.take() {
                    let _ = cleanup.finish(py);
                }
                if let Some(native) = self.native.take()
                    && let Ok(handle) = native.bind(py).cast::<EphemerisHandle>()
                {
                    handle.get().reset_position_context();
                }
                if let Some(path) = self.path.take() {
                    let _ = path.restore(py, false);
                }
            });
        }
    }
}

impl<'a, 'py> CapturedEphe<'py> {
    /// Capture reset-or-close and the required Lib mode callback once per scope.
    /// Unmodified native Lib selects its typed reset/re-pin with zero Python
    /// calls. A public mode-setter replacement is captured once; None preserves
    /// the built-in cleanup path. A replaced
    /// provider receives the Rust-held import mode after reset, even when reset
    /// fails. A missing LibEphemeris setter remains a captured public attribute error.
    pub(crate) fn session_cleanup(&self) -> PyResult<Option<CapturedCleanup>> {
        let py = self.provider.py();
        let reset = match self.provider.getattr("reset_session") {
            Ok(value)
                if super::original_native_operation(&self.provider, &value, "reset_session") =>
            {
                None
            }
            Ok(value) if value.is_truthy()? => Some(value),
            Ok(_) => Some(self.provider.getattr("close")?),
            Err(error) if error.is_instance_of::<PyAttributeError>(py) => {
                if self.provider.is_instance_of::<EphemerisHandle>() {
                    None
                } else {
                    Some(self.provider.getattr("close")?)
                }
            }
            Err(error) => return Err(error),
        };
        let Some(reset) = reset else {
            let Ok(handle) = self.provider.cast::<EphemerisHandle>() else {
                return Ok(None);
            };
            // Closed native owners have no serving state to reset or re-pin.
            // Retain any caller-supplied reset callback handled above.
            if !handle.get().facade_is_leb() || handle.get().metadata_state().closed {
                return Ok(None);
            }
            let owner = match &self.owner {
                Some(owner) => owner.clone(),
                None => handle.get().metadata_owner(py)?,
            };
            let mode = super::published_import_mode(py)?;
            let mode_callback = if mode.is_some() {
                match self.provider.getattr("set_calc_mode") {
                    Ok(setter)
                        if super::original_native_operation(
                            &self.provider,
                            &setter,
                            "set_calc_mode",
                        ) =>
                    {
                        None
                    }
                    setter => Some(setter.map(Bound::unbind)),
                }
            } else {
                None
            };
            return Ok(Some(CapturedCleanup::Native {
                handle: self.provider.clone().unbind(),
                owner: owner.unbind(),
                mode,
                mode_callback,
            }));
        };
        let mode = super::published_import_mode(py)?.map(|mode| {
            (
                self.provider.getattr("set_calc_mode").map(Bound::unbind),
                mode,
            )
        });
        Ok(Some(CapturedCleanup::Callback {
            reset: reset.unbind(),
            mode,
        }))
    }

    /// Borrow the current selected frame without creating an application session.
    /// Utility scans may run inside an existing factory session and introduce
    /// no path setter, configuration callback or cleanup of their own.
    pub(crate) fn current_positions(&'a self, flags: i32) -> PyResult<CapturedPositions<'a, 'py>> {
        let configuration = if self.provider.is_instance_of::<EphemerisHandle>() {
            Some(
                self.provider
                    .cast::<EphemerisHandle>()?
                    .get()
                    .positions_configuration(flags, &SessionConfiguration::default())?,
            )
        } else {
            None
        };
        Ok(CapturedPositions {
            captured: self,
            flags,
            configuration,

            cleanup: None,
            path: None,
            reset_native_context: false,
            scope: None,
        })
    }

    /// Capture the typed session and callback cleanup before the first probe.
    /// Built-in calls use scoped configuration on the same selected native owner.
    pub(crate) fn positions(
        &'a self,
        flags: i32,
        options: SessionConfiguration,
    ) -> PyResult<CapturedPositions<'a, 'py>> {
        self.positions_scope(flags, options, None, true)
    }

    /// Open a typed scope with an explicit public path, including an unset path.
    /// The caller has already captured this configuration at its public boundary.
    pub(crate) fn positions_with_path(
        &'a self,
        flags: i32,
        options: SessionConfiguration,
        path: Option<&Path>,
    ) -> PyResult<CapturedPositions<'a, 'py>> {
        self.positions_scope(flags, options, path, false)
    }

    /// Acquire the lease before changing the path or frame and unwind failed entries.
    fn positions_scope(
        &'a self,
        flags: i32,
        mut options: SessionConfiguration,
        path: Option<&Path>,
        implicit_factory_scope: bool,
    ) -> PyResult<CapturedPositions<'a, 'py>> {
        let py = self.provider.py();
        let scope = py
            .detach(SessionScope::enter)
            .map_err(|error| crate::convert::core_error(py, error))?;
        let native = self.original("calc_ut");
        let cleanup = self.session_cleanup()?;
        let reset_native_context = self.provider.is_instance_of::<EphemerisHandle>()
            && !cleanup
                .as_ref()
                .is_some_and(CapturedCleanup::clears_native_context);
        let mut positions = CapturedPositions {
            captured: self,
            flags,
            configuration: None,

            cleanup,
            path: None,
            reset_native_context,
            scope: Some(scope),
        };
        let prepared = (|| -> PyResult<()> {
            options.apply_default_sidereal_mode();
            options.validate(true).map_err(PyValueError::new_err)?;
            if let Ok(handle) = self.provider.cast::<EphemerisHandle>() {
                handle.get().require_open(py)?;
                positions.configuration =
                    Some(handle.get().positions_configuration(flags, &options)?);
            }
            positions.path = self.session_path(
                path,
                implicit_factory_scope,
                native,
                positions.cleanup.as_ref(),
            )?;
            if !native {
                self.apply_provider_frame(&options)?;
            }
            Ok(())
        })();
        match prepared {
            Ok(()) => Ok(positions),
            Err(original) => Err(positions.finish_after(original)),
        }
    }

    /// Select the path before the observer and return any native restoration work.
    fn session_path(
        &self,
        path: Option<&Path>,
        implicit_factory_scope: bool,
        native_positions: bool,
        cleanup: Option<&CapturedCleanup>,
    ) -> PyResult<Option<ScopedNativePath>> {
        let py = self.provider.py();
        let native_handle = self
            .original("set_ephe_path")
            .then(|| self.provider.cast::<EphemerisHandle>())
            .transpose()?;
        let metadata = native_handle.map(|handle| handle.get().metadata_state());
        // Built-in Swiss factories use the imported module default. Public
        // session scopes and mixed-import owners retain a configured path.
        let use_swiss_module_path = implicit_factory_scope
            && metadata
                .as_ref()
                .is_some_and(|state| state.engine == "swisseph")
            && !self
                .provider
                .is_instance_of::<super::lib_time::LibTimeHandle>();
        let previous = metadata.and_then(|state| state.native_path);
        let default_path;
        let path = if let Some(path) = path {
            Some(path)
        } else if !use_swiss_module_path && let Some(Some(previous)) = &previous {
            Some(previous.as_path())
        } else {
            default_path = py
                .import("kerykeion.ephemeris_backend.backend")?
                .getattr("EPHE_DATA_PATH")?
                .extract::<Option<std::ffi::OsString>>()?
                .map(PathBuf::from);
            default_path.as_deref()
        };
        let Some(handle) = native_handle else {
            // A blank LibEphemeris directory leaves a replacement provider's
            // external selection alone. Swiss still receives the literal path.
            if path.is_some_and(|path| !path.as_os_str().is_empty())
                || super::published_import_mode(py)?.is_none()
            {
                self.set_native_path(path, false)?;
            }
            return Ok(None);
        };
        if previous.as_ref().is_some_and(|current| {
            current.as_deref().map(Path::as_os_str) == path.map(Path::as_os_str)
        }) {
            return Ok(None);
        }
        let scoped_default = path.filter(|path| {
            implicit_factory_scope
                && native_positions
                && handle.get().uses_import_discovery()
                && matches!(
                    cleanup,
                    Some(CapturedCleanup::Native { mode: Some(mode), mode_callback: None, .. })
                        if mode == "leb" || (mode == "auto" && path.as_os_str().is_empty())
                )
        });
        let (original, retain) = match &previous {
            Some(original) => (original.clone(), false),
            None => self.initial_native_path(scoped_default)?,
        };
        // The SDK uses the same configured readers when an implicit empty
        // directory leaves native discovery in place.
        // A public callback can still observe the original scope.
        let use_discovery = retain
            && original.is_none()
            && scoped_default.is_some_and(|path| path.as_os_str().is_empty())
            && self
                .operations
                .iter()
                .all(|(_, callable, original)| callable.is_none() || *original);
        if use_discovery {
            return Ok(None);
        }
        let retained_default = scoped_default
            .filter(|path| retain && !path.as_os_str().is_empty())
            .map(Path::to_path_buf);
        handle
            .get()
            .apply_ephe_path(py, path.map(Path::to_path_buf))?;
        Ok(Some(ScopedNativePath {
            handle: handle.clone().unbind(),
            previous,
            original,
            retained_default,
        }))
    }

    /// Apply the validated observer before looking up the provider's sidereal mode.
    ///
    /// # Panics
    /// The caller must have filled the default mode and validated the observer
    /// and both `USER` parameters before invoking any provider callback.
    fn apply_provider_frame(&self, options: &SessionConfiguration) -> PyResult<()> {
        let py = self.provider.py();
        if options.perspective_type.as_deref() == Some("Topocentric") {
            let setter = self.provider.getattr("set_topo")?;
            let observer = options.topo.expect("validated observer");
            setter.call1(observer)?;
        }
        if options.zodiac_type.as_deref() != Some("Sidereal") {
            return Ok(());
        }
        let name = options
            .sidereal_mode
            .as_deref()
            .expect("captured default mode");
        let mode = match self.provider.getattr(format!("SIDM_{name}")) {
            Ok(value) => value.extract::<i32>()?,
            Err(error) if error.is_instance_of::<PyAttributeError>(py) => {
                let missing = PyValueError::new_err(
                    kerykeion_core::backend::session::configuration::missing_sidereal_constant(
                        name,
                    ),
                );
                missing.set_context(py, Some(error));
                missing.set_cause(py, None);
                return Err(missing);
            }
            Err(error) => return Err(error),
        };
        let setter = self.provider.getattr("set_sid_mode")?;
        if name == "USER" {
            setter.call1((
                mode,
                options.custom_ayanamsa_t0.expect("validated epoch"),
                options.custom_ayanamsa_ayan_t0.expect("validated offset"),
            ))?;
        } else {
            setter.call1((mode,))?;
        }
        Ok(())
    }

    /// Read the captured SDK's actual path before a temporary override.
    fn initial_native_path(&self, candidate: Option<&Path>) -> PyResult<(Option<PathBuf>, bool)> {
        if let Some(path) = self.with_native_leb(|backend| backend.scoped_ephe_path(candidate)) {
            return path;
        }

        Ok((None, false))
    }
}

impl CapturedPositions<'_, '_> {
    /// Transfer the same captured cleanup and lease to a public context object.
    /// No provider read, Python computation or new session occurs here.
    pub(crate) fn into_scope(mut self) -> CapturedScope {
        let scope = CapturedScope {
            cleanup: self.cleanup.take(),
            path: self.path.take(),
            native: self
                .reset_native_context
                .then(|| self.captured.provider.clone().unbind()),
            scope: self.scope.take(),
        };
        self.reset_native_context = false;
        scope
    }

    /// Read one actual raw position with the factory's already admitted flags.
    pub(crate) fn calc_ut(&self, jd: f64, body: i32) -> PyResult<(PositionWords, Option<i32>)> {
        self.calc_ut_with_flags(jd, body, self.flags)
    }

    /// Keep an explicit solver mask independent of the chart's configured frame.
    /// Returned flags are only read when supplied by the native call; application
    /// callbacks need only the coordinate sequence actually consumed by the kernel.
    pub(crate) fn calc_ut_with_flags(
        &self,
        jd: f64,
        body: i32,
        flags: i32,
    ) -> PyResult<(PositionWords, Option<i32>)> {
        self.read_ut(
            jd,
            body,
            flags,
            LibEphemerisBackend::facade_calc_ut,
            crate::convert::core_error,
        )
    }

    /// Preserve the public ephemeris exception for factories that chain it as a cause.
    pub(crate) fn calc_ut_observed(
        &self,
        jd: f64,
        body: i32,
    ) -> PyResult<(PositionWords, Option<i32>)> {
        self.read_ut(
            jd,
            body,
            self.flags,
            LibEphemerisBackend::facade_calc_ut_observed,
            crate::session::position_error,
        )
    }

    /// Project a native failure after releasing the session. Callbacks raise their own errors.
    fn read_ut<E>(
        &self,
        jd: f64,
        body: i32,
        flags: i32,
        read: impl FnOnce(
            &mut LibEphemerisBackend,
            f64,
            i32,
            &PositionConfiguration,
        ) -> Result<([f64; 6], i32), E>,
        project: impl FnOnce(Python<'_>, E) -> PyErr,
    ) -> PyResult<(PositionWords, Option<i32>)> {
        if self.captured.original("calc_ut")
            && let Some(configuration) = self.configuration
        {
            let configuration = PositionConfiguration {
                flags: Some(flags),
                ..configuration
            };
            if let Some(result) = self
                .captured
                .with_native_leb(|backend| read(backend, jd, body, &configuration))
            {
                let (values, returned_flags) =
                    result?.map_err(|error| project(self.captured.provider.py(), error))?;
                return Ok((PositionWords::Native(values), Some(returned_flags)));
            }
            return Err(PyNotImplementedError::new_err(
                "the captured owner has no typed native position service",
            ));
        }
        let values = self
            .captured
            .operation("calc_ut")?
            .call1((jd, body, flags))?
            .get_item(0)?
            .extract::<Vec<f64>>()?;
        Ok((PositionWords::Callback(values), None))
    }

    /// Read only the five actual physical-phenomena slots consumed by Core.
    pub(crate) fn pheno_ut(&self, jd: f64, body: i32) -> PyResult<[f64; 5]> {
        if self.captured.original("pheno_ut")
            && let Some(configuration) = self.configuration
        {
            if let Some(result) = self.captured.with_native_leb(|backend| {
                backend.facade_pheno_ut(jd, body, self.flags, &configuration)
            }) {
                let (_, values) = result?.map_err(|error| {
                    crate::convert::core_error(self.captured.provider.py(), error)
                })?;
                return Ok([values[0], values[1], values[2], values[3], values[4]]);
            }
            return Err(PyNotImplementedError::new_err(
                "the captured owner has no typed native phenomena service",
            ));
        }
        let values = self
            .captured
            .operation("pheno_ut")?
            .call1((jd, body, self.flags))?;
        Ok([
            values.get_item(0)?.extract()?,
            values.get_item(1)?.extract()?,
            values.get_item(2)?.extract()?,
            values.get_item(3)?.extract()?,
            values.get_item(4)?.extract()?,
        ])
    }

    /// Read the longitude from each real node/apsis vector, in Source order.
    pub(crate) fn nod_aps_ut(
        &self,
        jd: f64,
        body: i32,
        method: i32,
        flags: i32,
    ) -> PyResult<[f64; 4]> {
        if self.captured.original("nod_aps_ut")
            && let Some(configuration) = self.configuration
        {
            if let Some(result) = self.captured.with_native_leb(|backend| {
                backend.facade_nod_aps_ut(jd, body, method, flags, &configuration)
            }) {
                let values = result?.map_err(|error| {
                    crate::convert::core_error(self.captured.provider.py(), error)
                })?;
                return Ok([values[0][0], values[1][0], values[2][0], values[3][0]]);
            }
            return Err(PyNotImplementedError::new_err(
                "the captured owner has no typed native nodes service",
            ));
        }
        let values = self
            .captured
            .operation("nod_aps_ut")?
            .call1((jd, body, method, flags))?;
        Ok([
            values.get_item(0)?.get_item(0)?.extract()?,
            values.get_item(1)?.get_item(0)?.extract()?,
            values.get_item(2)?.get_item(0)?.extract()?,
            values.get_item(3)?.get_item(0)?.extract()?,
        ])
    }

    /// Read extended ayanamsa once in the factory's captured frame and flags.
    pub(crate) fn ayanamsa_ex_ut(&self, jd: f64) -> PyResult<f64> {
        if self.captured.original("get_ayanamsa_ex_ut")
            && let Some(configuration) = self.configuration
        {
            if let Some(result) = self.captured.with_native_leb(|backend| {
                backend.facade_ayanamsa_extended(jd, self.flags, &configuration, false)
            }) {
                return result?.map(|(_, offset)| offset).map_err(|error| {
                    crate::convert::core_error(self.captured.provider.py(), error)
                });
            }
            return Err(PyNotImplementedError::new_err(
                "the captured owner has no typed native ayanamsa service",
            ));
        }
        self.captured
            .operation("get_ayanamsa_ex_ut")?
            .call1((jd, self.flags))?
            .get_item(1)?
            .extract()
    }

    /// Execute the captured public cleanup exactly once, preserving errors.
    pub(crate) fn finish(self) -> PyResult<()> {
        self.finish_in_context(None)
    }

    /// Keep a failed entry beneath any reset/mode failure, without retrying it.
    pub(crate) fn finish_after(self, original: PyErr) -> PyErr {
        let py = self.captured.provider.py();
        match self.finish_in_context(Some(original.clone_ref(py))) {
            Ok(()) => original,
            Err(cleanup) => cleanup,
        }
    }

    /// Finish callbacks and native state before releasing the same lease.
    /// A supplied application error becomes context beneath cleanup failures.
    fn finish_in_context(mut self, prior: Option<PyErr>) -> PyResult<()> {
        let py = self.captured.provider.py();
        let result = self
            .cleanup
            .take()
            .map(|cleanup| {
                cleanup.finish_with_context(py, prior.as_ref().map(|error| error.clone_ref(py)))
            })
            .transpose()
            .map(|_| ());
        if self.reset_native_context {
            self.captured
                .provider
                .cast::<EphemerisHandle>()?
                .get()
                .reset_position_context();
            self.reset_native_context = false;
        }
        let result = restore_path(py, self.path.take(), result, prior);
        self.scope.take();
        result
    }
}

/// Protect the provider if a reader is dropped before its explicit finish.
impl Drop for CapturedPositions<'_, '_> {
    /// Release any remaining frame and directory before the session lease.
    fn drop(&mut self) {
        // Normal/error paths use finish so cleanup failures remain observable.
        // This only protects backend resources while unwinding an internal panic.
        if let Some(cleanup) = self.cleanup.take() {
            let _ = cleanup.finish(self.captured.provider.py());
        }
        if self.reset_native_context
            && let Ok(handle) = self.captured.provider.cast::<EphemerisHandle>()
        {
            handle.get().reset_position_context();
        }
        if let Some(path) = self.path.take() {
            let _ = path.restore(self.captured.provider.py(), false);
        }
    }
}
