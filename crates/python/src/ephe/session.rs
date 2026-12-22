//! Typed public ephemeris configuration and context-manager boundary.
use pyo3::prelude::*;
mod context;
pub(crate) use context::{TraceCleanup, configuration_model, enter_read, session, trace};
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    context::register(module)
}
