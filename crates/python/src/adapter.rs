//! In-process binding for a downstream `PyO3` module owning its own engine.

use kerykeion_core::backend::adapter::Adapter;
use kerykeion_core::{KerykeionError, foundation::error::ErrorKind};
use pyo3::exceptions::{PyNotImplementedError, PyRuntimeError, PyTypeError, PyValueError};
use pyo3::prelude::*;

// Standalone modules cannot rely on the kerykeion Python package being installed.
/// Translate a typed failure without importing a Python package.
fn adapter_error(error: KerykeionError) -> PyErr {
    let message = error.to_string();
    match error.kind() {
        ErrorKind::Unsupported => PyNotImplementedError::new_err(message),
        ErrorKind::InvalidType => PyTypeError::new_err(message),
        _ if error.is_user_error() => PyValueError::new_err(message),
        _ => PyRuntimeError::new_err(message),
    }
}

/// Python handle confined to the thread that created its backend.
#[pyclass(unsendable, frozen)]
struct BoundAdapter {
    /// Backend supplied by the embedding module.
    inner: Adapter,
}

#[pymethods]
impl BoundAdapter {
    /// Case-sensitive engine label required by both methods.
    #[getter]
    fn name(&self) -> &'static str {
        self.inner.name()
    }

    /// Apparent geocentric tropical position at JD UT, in degrees and AU.
    #[pyo3(signature = (*, backend, julian_day, point))]
    fn position<'py>(
        &self,
        py: Python<'py>,
        backend: &str,
        julian_day: f64,
        point: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        let value = self
            .inner
            .position(backend, julian_day, point)
            .map_err(adapter_error)?;
        Ok(pythonize::pythonize(py, &value)?)
    }

    /// Offline subject at an ISO UTC instant, in degrees north and east.
    #[pyo3(signature = (*, backend, utc, latitude, longitude))]
    fn natal<'py>(
        &self,
        py: Python<'py>,
        backend: &str,
        utc: &str,
        latitude: f64,
        longitude: f64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let subject = self
            .inner
            .natal(backend, utc, latitude, longitude)
            .map_err(adapter_error)?;
        Ok(pythonize::pythonize(py, &subject)?)
    }
}

/// Bind a thread-local `adapter` object in the caller's Python module.
/// Both operations return dictionaries. Invalid inputs raise `ValueError` or
/// `TypeError`, missing capabilities raise `NotImplementedError` and failed
/// calculations raise `RuntimeError`. No Python package import is required.
/// This never changes the installed Kerykeion module or its default engine.
///
/// # Errors
/// Returns an exception if the engine label is invalid, the handle cannot be
/// allocated, or the module refuses the `adapter` attribute.
pub fn register(module: &Bound<'_, PyModule>, adapter: Adapter) -> PyResult<()> {
    adapter.select(adapter.name()).map_err(adapter_error)?;
    module.add(
        "adapter",
        Py::new(module.py(), BoundAdapter { inner: adapter })?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use pyo3::types::PyDict;

    #[test]
    fn module_binding_uses_keywords_and_builtin_exceptions() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let module = PyModule::new(py, "custom").unwrap();
            let backend = kerykeion_core::LibEphemerisBackend::with_default_leb_file().unwrap();
            register(&module, Adapter::Positions(Box::new(backend))).unwrap();
            let adapter = module.getattr("adapter").unwrap();
            let options = PyDict::new(py);
            options.set_item("backend", "libephemeris").unwrap();
            options.set_item("point", "Sun").unwrap();
            options.set_item("julian_day", 2451545.0).unwrap();
            let position = adapter.call_method("position", (), Some(&options)).unwrap();
            assert!(
                position
                    .get_item("longitude")
                    .unwrap()
                    .extract::<f64>()
                    .unwrap()
                    .is_finite()
            );
            options.set_item("julian_day", f64::NAN).unwrap();
            let failure = adapter
                .call_method("position", (), Some(&options))
                .unwrap_err();
            assert!(failure.is_instance_of::<PyValueError>(py));
            options.set_item("backend", "missing").unwrap();
            let failure = adapter
                .call_method("position", (), Some(&options))
                .unwrap_err();
            assert!(failure.is_instance_of::<PyNotImplementedError>(py));
        });
    }
}
