//! One Python logging bridge and access to structured Python logger callbacks.

use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;

/// Install the Rust log bridge once for the imported extension.
pub(crate) fn install_native_bridge(py: Python<'_>) -> PyResult<()> {
    static INSTALLED: PyOnceLock<()> = PyOnceLock::new();
    INSTALLED.get_or_try_init(py, || {
        // Python subject diagnostics use callbacks that preserve the public
        // logger and arguments. Keep the parallel Rust subject log separate.
        let off = "off".parse().expect("the log crate defines the Off filter");
        let bridge = pyo3_log::Logger::new(py, pyo3_log::Caching::Loggers)?
            .filter_target("kerykeion_core::subjects::subject".to_owned(), off);
        // An embedding application's preinstalled Rust logger keeps precedence.
        let _ = bridge.install();
        Ok::<_, PyErr>(())
    })?;
    Ok(())
}

/// Access the named Python logger when callers supply format arguments or
/// exception information. This keeps the original LogRecord fields and lets
/// failures raised by Python handlers propagate to the emitting operation.
pub(crate) fn python_logger<'py>(py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
    py.import("logging")?.call_method1("getLogger", (name,))
}
