//! Mechanical ownership operations on the existing optional native session.
use super::*;
use kerykeion_core::backend::session::selection::Selection;

/// Construct exactly the selected existing owner; no alternative is attempted.
pub(crate) fn create<'py>(py: Python<'py>, selection: &Selection) -> PyResult<Bound<'py, PyAny>> {
    let owner = match selection {
        Selection::File { path, cache } => LebSession::new(path.clone(), *cache)?,
        Selection::Directory { path, tier, cache } => {
            LebSession::from_directory(path.clone(), tier, *cache)?
        }
        Selection::Setup {
            directory,
            tier,
            toml,
            cache,
            cumulative,
            mode,
            ..
        } => LebSession::from_setup(
            directory.clone(),
            tier.clone(),
            toml.clone(),
            *cache,
            *cumulative,
            mode,
        )?,
        Selection::Import { path, cache, mode } => {
            return facade_owner(py, Some(path.clone()), *cache, mode.as_deref());
        }
        Selection::Swiss | Selection::Analytical => {
            return Err(pyo3::exceptions::PyTypeError::new_err(
                "the selection is not a binary ephemeris owner",
            ));
        }
    };
    Ok(Py::new(py, owner)?.into_bound(py).into_any())
}
/// Close the actual retained owner, preserving its admitted SDK selection.
pub(crate) fn close(owner: &Bound<'_, PyAny>) -> PyResult<()> {
    owner.cast::<LebSession>()?.try_borrow_mut()?.close();
    Ok(())
}
/// Reopen that same owner using its existing retained setup and cache budget.
pub(crate) fn reopen(owner: &Bound<'_, PyAny>) -> PyResult<()> {
    owner.cast::<LebSession>()?.try_borrow_mut()?.reopen()
}
