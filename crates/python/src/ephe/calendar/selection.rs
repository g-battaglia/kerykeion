//! Typed public lifecycle over the actual selected native owner.
use crate::convert::ephe::EphemerisHandle;
use kerykeion_core::backend::session::{configuration::SessionScope, selection::Selection};
use pyo3::prelude::*;
use std::path::PathBuf;

/// Reject an unavailable engine selection before replacing any owner.
/// LibEphemeris resources and failures never select another engine implicitly.
pub(crate) fn require_swiss() -> PyResult<()> {
    {
        Err(pyo3::exceptions::PyRuntimeError::new_err(
            "native Swiss backend is unavailable in this build",
        ))
    }
}

fn lifecycle_scope(py: Python<'_>) -> PyResult<SessionScope> {
    py.detach(SessionScope::enter_lifecycle_mutation)
        .map_err(|error| crate::convert::core_error(py, error))
}
/// Admit an explicit selection before replacing the existing native owner.
fn select(py: Python<'_>, handle: &EphemerisHandle, mut selection: Selection) -> PyResult<()> {
    let _scope = lifecycle_scope(py)?;
    let candidate = match selection {
        Selection::Swiss | Selection::Analytical => {
            require_swiss()?;
            None
        }
        _ => Some(crate::session::facade_selection_create(py, &selection)?),
    };
    if let Selection::Setup { resolved_path, .. } = &mut selection {
        let identity =
            crate::session::facade_metadata_identity(candidate.as_ref().expect("setup candidate"))?;
        *resolved_path = identity.data_path.as_deref().map(PathBuf::from);
    }
    handle.replace_selection(py, selection, candidate.as_ref())
}
pub(crate) fn swiss(py: Python<'_>, handle: &EphemerisHandle) -> PyResult<()> {
    select(py, handle, Selection::Swiss)
}
pub(crate) fn analytical(py: Python<'_>, handle: &EphemerisHandle) -> PyResult<()> {
    select(py, handle, Selection::Analytical)
}
pub(crate) fn file(
    py: Python<'_>,
    handle: &EphemerisHandle,
    path: PathBuf,
    cache: Option<usize>,
) -> PyResult<()> {
    select(py, handle, Selection::File { path, cache })
}
pub(crate) fn directory(
    py: Python<'_>,
    handle: &EphemerisHandle,
    path: PathBuf,
    tier: String,
    cache: Option<usize>,
) -> PyResult<()> {
    select(py, handle, Selection::Directory { path, tier, cache })
}
pub(crate) fn setup(
    py: Python<'_>,
    handle: &EphemerisHandle,
    directory: Option<PathBuf>,
    tier: Option<String>,
    toml: Option<PathBuf>,
    cache: Option<usize>,
    cumulative: bool,
) -> PyResult<()> {
    select(
        py,
        handle,
        Selection::Setup {
            directory,
            tier,
            toml,
            cache,
            cumulative,
            mode: handle.import_mode().unwrap_or_else(|| "leb".into()),
            resolved_path: None,
        },
    )
}
pub(crate) fn close(py: Python<'_>, handle: &EphemerisHandle) -> PyResult<()> {
    let _scope = lifecycle_scope(py)?;
    handle.close_owner(py)
}
pub(crate) fn reopen(py: Python<'_>, handle: &EphemerisHandle) -> PyResult<()> {
    let _scope = lifecycle_scope(py)?;
    handle.reopen_owner(py)
}
