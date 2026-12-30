//! Publication and per-call capture of the root ephemeris handle's identity.
//!
//! Publication retains only the factory-created handle. Capture reads the public
//! seam once, acquires that provider's owner once and retains the requested
//! callables in order. Retained owner references are not backend borrows: typed
//! service closures borrow only for their individual operation, never across a
//! full subject calculation or a caller callback.

use super::{
    CapturedEphe, EphemerisHandle, SUBJECT_OPERATIONS, facade, lib_time, original_native_operation,
};
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyAnyMethods, PyModule, PyString};
use pyo3::{Bound, Py, PyAny, PyResult, Python};
use std::sync::Mutex;

/// One default native identity owned by the backend factory in this interpreter.
/// Re-publication replaces the previous handle rather than accumulating owners.
/// Caller-supplied providers are never retained here. Parent visibility preserves
/// the existing root-owned tests without exposing the slot to other consumers.
pub(super) static DEFAULT: PyOnceLock<Mutex<Option<Py<EphemerisHandle>>>> = PyOnceLock::new();

/// Clone the published identity before entering a typed publication bridge.
/// The publication mutex is released before any service uses that identity.
pub(super) fn published_handle(py: Python<'_>) -> PyResult<Py<EphemerisHandle>> {
    DEFAULT
        .get_or_init(py, || Mutex::new(None))
        .lock()
        .expect("native ephemeris handle")
        .as_ref()
        .map(|handle| handle.clone_ref(py))
        .ok_or_else(|| {
            pyo3::exceptions::PyRuntimeError::new_err("native ephemeris handle is not published")
        })
}

/// Snapshot the admitted import calculation mode from the published Rust owner.
/// This reads no Python configuration or environment and opens no data/session.
/// Explicit later selections do not replace this original import policy.
/// An unpublished owning handle returns the existing publication error.
pub(crate) fn published_import_mode(py: Python<'_>) -> PyResult<Option<String>> {
    Ok(published_handle(py)?.bind(py).get().import_mode())
}

pub(crate) fn published_import_configuration(
    py: Python<'_>,
) -> Option<kerykeion_core::backend::libephemeris::CapturedNativeConfiguration> {
    published_handle(py)
        .ok()?
        .bind(py)
        .get()
        .import_configuration()
}

/// Thin transport for the original public solar-altitude seam identity.
pub(crate) fn published_sun_altitude(
    py: Python<'_>,
    day: f64,
    latitude: f64,
    longitude: f64,
    altitude: f64,
) -> PyResult<f64> {
    let handle = published_handle(py)?;
    crate::ephe_horizon_typed::sun_altitude(
        py,
        handle.bind(py).get(),
        day,
        latitude,
        longitude,
        altitude,
    )
}

/// Thin transport for the original public horizontal-coordinate seam identity.
pub(crate) fn published_azalt(
    py: Python<'_>,
    day: f64,
    flag: i32,
    site: crate::ephe_horizon_typed::Site,
    pressure: f64,
    temperature: f64,
    input: crate::ephe_horizon_typed::Angles,
) -> PyResult<(f64, f64, f64)> {
    let handle = published_handle(py)?;
    crate::ephe_horizon_typed::azalt(
        py,
        handle.bind(py).get(),
        day,
        flag,
        site,
        (pressure, temperature),
        input,
    )
}

/// Typed publication bridge for public path configuration consumers.
pub(crate) fn published_ephe_path(
    py: Python<'_>,
) -> PyResult<Option<Bound<'_, pyo3::types::PyString>>> {
    let handle = published_handle(py)?;
    crate::ephe_metadata_typed::ephe_path(py, handle.bind(py).get())
}

/// Allocate the actual public owner directly from the admitted selection.
/// The public facade publishes its declarations on the returned handle.
pub(crate) fn create_handle<'py>(
    py: Python<'py>,
    selection: kerykeion_core::backend::session::selection::Selection,
    import_mode: Option<String>,
    lib_calendar: bool,
    finish_logging: impl FnOnce(Bound<'py, PyAny>) -> PyResult<()>,
) -> PyResult<Bound<'py, EphemerisHandle>> {
    let mut state = facade::State::new(selection, import_mode);
    state.capture_import_configuration(py, finish_logging)?;
    let base = EphemerisHandle {
        owner: Mutex::new(None),
        state: Mutex::new(state),
    };
    // The validated import selects the public signature dialect explicitly.
    // A base view retains the same allocation, state, attributes and owner.
    let handle = if lib_calendar {
        Py::new(py, (lib_time::LibTimeHandle, base))?
            .into_bound(py)
            .into_super()
    } else {
        Py::new(py, base)?.into_bound(py)
    };
    let previous = DEFAULT
        .get_or_init(py, || Mutex::new(None))
        .lock()
        .expect("native ephemeris handle")
        .replace(handle.clone().unbind());
    drop(previous);
    Ok(handle)
}

#[cfg(test)]
pub(super) fn create_test_handle<'py>(
    py: Python<'py>,
    selection: kerykeion_core::backend::session::selection::Selection,
    import_mode: Option<String>,
    lib_calendar: bool,
) -> PyResult<Bound<'py, EphemerisHandle>> {
    create_handle(py, selection, import_mode, lib_calendar, |logger| {
        logger.setattr("propagate", false)
    })
}

impl<'py> CapturedEphe<'py> {
    /// Read backend.ephe exactly once, then snapshot its public operations.
    /// A replacement provider never inherits the built-in owner's identity.
    pub(crate) fn capture(py: Python<'py>) -> PyResult<Self> {
        Self::capture_operations(py, SUBJECT_OPERATIONS)
    }

    /// Retain the public ephemeris provider once without opening its owner.
    /// Import/attribute errors and module-import I/O remain unchanged; this
    /// unitless boundary requests no calculation, ephemeris files or setters.
    /// Empty or invalid calls can return without inspecting provider operations.
    pub(crate) fn capture_provider(py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        PyModule::import(py, "kerykeion.ephemeris_backend.backend")?.getattr("ephe")
    }

    /// Capture only the public operations consumed by one typed calculation.
    /// The provider and native owner are still acquired once at entry. Every
    /// requested callback is retained until the public call finishes, so no
    /// operation lookup is repeated during a search or result construction.
    pub(crate) fn capture_operations(
        py: Python<'py>,
        names: &'static [&'static str],
    ) -> PyResult<Self> {
        Self::capture_provider_operations(Self::capture_provider(py)?, names)
    }

    /// Open the retained provider's owner and capture its required operations.
    /// This unitless boundary never rereads the seam or invokes a captured
    /// operation. Lazy owner acquisition retains its existing configuration and
    /// file effects. Acquisition/attribute errors propagate except absent
    /// optional operations.
    pub(crate) fn capture_provider_operations(
        provider: Bound<'py, PyAny>,
        names: &'static [&'static str],
    ) -> PyResult<Self> {
        let py = provider.py();
        let builtin = provider.cast::<EphemerisHandle>().ok();
        let owner = match builtin {
            Some(handle) => handle.get().open_owner(py)?,
            None => None,
        };
        let operations = names
            .iter()
            .map(|name| {
                let operation = provider.getattr(*name);
                let operation = match operation {
                    Ok(operation) => Some(operation),
                    Err(error)
                        if error.is_instance_of::<pyo3::exceptions::PyAttributeError>(py) =>
                    {
                        None
                    }
                    Err(error) => return Err(error),
                };
                let original = builtin.is_some()
                    && operation.as_ref().is_some_and(|operation| {
                        original_native_operation(&provider, operation, name)
                    });
                Ok((*name, operation, original))
            })
            .collect::<PyResult<Vec<_>>>()?;
        Ok(Self {
            provider,
            owner,
            operations,
        })
    }

    /// The original native service may be used only for an unchanged callable.
    pub(crate) fn original(&self, name: &str) -> bool {
        self.owner.is_some()
            && self
                .operations
                .iter()
                .any(|(key, _, original)| *key == name && *original)
    }

    /// Whether every captured operation is the unchanged native service.
    pub(crate) fn is_original(&self) -> bool {
        self.owner.is_some()
            && self
                .operations
                .iter()
                .all(|(_, operation, original)| *original || operation.is_none())
    }

    /// Read an optional documented public attribute once at the call boundary.
    /// The native handle has no Python resolver on its unchanged built-in path.
    pub(crate) fn public_optional(&self, name: &str) -> PyResult<Option<Bound<'py, PyAny>>> {
        let py = self.provider.py();
        let value = if self.provider.is_instance_of::<EphemerisHandle>() {
            let name = PyString::intern(py, name);
            // SAFETY: the attached provider and interned Unicode name remain
            // live for the stable-ABI generic attribute lookup. Its new owned
            // reference (or pending exception) is transferred directly to Bound.
            // Keep this intrinsic path for native handles, including subclasses;
            // replaced providers retain their normal public getattr below.
            unsafe {
                Bound::<PyAny>::from_owned_ptr_or_err(
                    py,
                    pyo3::ffi::PyObject_GenericGetAttr(self.provider.as_ptr(), name.as_ptr()),
                )
            }
        } else {
            self.provider.getattr(name)
        };
        match value {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.is_instance_of::<pyo3::exceptions::PyAttributeError>(py) => {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    /// Return a captured public callback without another provider lookup.
    pub(crate) fn operation(&self, name: &str) -> PyResult<&Bound<'py, PyAny>> {
        self.operations
            .iter()
            .find(|(key, _, _)| *key == name)
            .and_then(|(_, operation, _)| operation.as_ref())
            .ok_or_else(|| {
                pyo3::exceptions::PyAttributeError::new_err(format!(
                    "ephemeris provider has no public operation {name:?}"
                ))
            })
    }

    /// Use the actual typed native owner, without acquiring a Python method.
    /// The service closure must end its borrow before any caller callback.
    pub(crate) fn with_native<T>(
        &self,
        call: impl FnOnce(&dyn kerykeion_core::backend::EphemerisBackend) -> T,
    ) -> Option<T> {
        let owner = self.owner.as_ref()?;

        crate::session::with_subject_backend(owner, call)
    }

    /// Proof of the native owner that a search may skip reads over `range`.
    /// The caller has checked that it uses only unchanged native operations.
    pub(crate) fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<kerykeion_core::backend::ContinuousMotion> {
        self.with_native(|backend| backend.continuous_motion(range, complete_reads))
            .flatten()
    }

    /// Borrow the same captured LibEphemeris owner for a typed native service.
    /// The borrow ends before callbacks or public result/error construction.
    pub(crate) fn with_native_leb<T>(
        &self,
        call: impl FnOnce(&mut kerykeion_core::backend::libephemeris::LibEphemerisBackend) -> T,
    ) -> Option<PyResult<T>> {
        crate::session::with_captured_backend(self.owner.as_ref()?, call)
    }
}
