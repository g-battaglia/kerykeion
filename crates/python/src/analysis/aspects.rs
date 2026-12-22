//! Typed public aspect boundaries and shared result projection.
use pyo3::prelude::*;

mod entries;
pub(crate) use entries::{aspect_models, settings};

/// Register the typed aspect entry points shared with the native factories.
pub(crate) fn register(module: &Bound<'_, pyo3::types::PyModule>) -> PyResult<()> {
    entries::register(module)
}
