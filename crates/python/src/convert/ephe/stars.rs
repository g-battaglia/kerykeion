//! Direct raw-star boundaries over the existing configured native owner.
//!
//! No catalog, astronomy, query grammar or clock algorithm is implemented here.
//! The native entry returns its own six words/name/flags or magnitude/name;
//! exception projection runs only after releasing the native owner borrow.

use super::{EphemerisHandle, facade};
use pyo3::prelude::*;

/// Native entry version and declared time scale, selected by the public name.
#[derive(Clone, Copy)]
pub(crate) enum StarEntry {
    V1Ut,
    V2Ut,
    V1Tt,
    V2Tt,
}

fn query(value: &str) -> PyResult<()> {
    if value.contains('\0') {
        return Err(pyo3::exceptions::PyValueError::new_err(
            "embedded null character",
        ));
    }
    Ok(())
}

impl EphemerisHandle {
    /// Read one UT or TT place, retaining the selected engine's coverage error.
    pub(super) fn facade_star(
        &self,
        py: Python<'_>,
        star: &str,
        day: f64,
        flags: i32,
        entry: StarEntry,
    ) -> PyResult<crate::session::NativeStarTuple> {
        query(star)?;
        let _scope = crate::ephe_session::enter_read(py)?;
        let configuration = self.star_configuration(flags)?;
        let owner = self.facade_owner(py)?;

        let result = crate::session::with_captured_backend(&owner, |backend| match entry {
            StarEntry::V1Ut => backend.facade_fixstar_ut(star, day, flags, &configuration),
            StarEntry::V2Ut => backend.facade_fixstar2_ut(star, day, flags, &configuration),
            StarEntry::V1Tt => backend.facade_fixstar(star, day, flags, &configuration),
            StarEntry::V2Tt => backend.facade_fixstar2(star, day, flags, &configuration),
        })
        .ok_or_else(|| {
            pyo3::exceptions::PyNotImplementedError::new_err(
                "the captured owner has no typed native star service",
            )
        })?;
        result?
            .map(crate::session::native_star_tuple)
            .map_err(|cause| crate::errors::facade_star_error(py, cause))
            .map_err(|error| experimental_error(py, error, star))
    }

    pub(super) fn facade_star_magnitude(
        &self,
        py: Python<'_>,
        star: &str,
        v2: bool,
    ) -> PyResult<(f64, String)> {
        if self.facade_is_leb() {
            let result = if v2 {
                crate::session::fixed_star_magnitude_v2(star)
            } else {
                crate::session::fixed_star_magnitude_v1(star)
            };
            return result.map_err(|error| experimental_error(py, error, star));
        }
        query(star)?;
        let owner = self.facade_owner(py)?;

        let _ = &owner;

        Err(pyo3::exceptions::PyNotImplementedError::new_err(
            "the selected owner has no native star magnitude service",
        ))
    }
}

/// Preserve the already declared experimental star exception transport only.
pub(crate) fn experimental_error(py: Python<'_>, error: PyErr, star: &str) -> PyErr {
    if !error.is_instance_of::<crate::errors::NativeStarQueryError>(py) {
        return error;
    }
    let projected = (|| -> PyResult<PyErr> {
        let (message, search): (String, String) = error.value(py).getattr("args")?.extract()?;
        if search == "observer_location" {
            return Ok(super::facade_error(py, message));
        }
        let class = py
            .import("kerykeion.ephemeris_backend.backend")?
            .getattr("StarNotFoundError")?;
        Ok(PyErr::from_value(class.call1((message, star, search))?))
    })();
    projected.unwrap_or_else(|error| error)
}

/// Transitional declaration delegate to the identical raw native handle entry.
#[pyfunction]
#[pyo3(signature = (*, provider, star, tjdut, flags = 2))]
fn ephe_fixstar_ut_typed(
    provider: Bound<'_, PyAny>,
    star: &str,
    tjdut: f64,
    flags: i32,
) -> PyResult<crate::session::NativeStarTuple> {
    facade::handle_for(&provider)?.get().facade_star(
        provider.py(),
        star,
        tjdut,
        flags,
        StarEntry::V1Ut,
    )
}

/// Transitional declaration delegate to the identical raw native handle entry.
#[pyfunction]
#[pyo3(signature = (*, provider, star, tjdut, flags = 2))]
fn ephe_fixstar2_ut_typed(
    provider: Bound<'_, PyAny>,
    star: &str,
    tjdut: f64,
    flags: i32,
) -> PyResult<crate::session::NativeStarTuple> {
    facade::handle_for(&provider)?.get().facade_star(
        provider.py(),
        star,
        tjdut,
        flags,
        StarEntry::V2Ut,
    )
}

/// Transitional declaration delegate to the identical raw native handle entry.
#[pyfunction]
#[pyo3(signature = (*, provider, star, tjdet, flags = 2))]
fn ephe_fixstar_typed(
    provider: Bound<'_, PyAny>,
    star: &str,
    tjdet: f64,
    flags: i32,
) -> PyResult<crate::session::NativeStarTuple> {
    facade::handle_for(&provider)?.get().facade_star(
        provider.py(),
        star,
        tjdet,
        flags,
        StarEntry::V1Tt,
    )
}

/// Transitional declaration delegate to the identical raw native handle entry.
#[pyfunction]
#[pyo3(signature = (*, provider, star, tjdet, flags = 2))]
fn ephe_fixstar2_typed(
    provider: Bound<'_, PyAny>,
    star: &str,
    tjdet: f64,
    flags: i32,
) -> PyResult<crate::session::NativeStarTuple> {
    facade::handle_for(&provider)?.get().facade_star(
        provider.py(),
        star,
        tjdet,
        flags,
        StarEntry::V2Tt,
    )
}

/// Transitional declaration delegate to the same native magnitude entry.
#[pyfunction]
#[pyo3(signature = (*, provider, star))]
fn ephe_fixstar_mag_typed(provider: Bound<'_, PyAny>, star: &str) -> PyResult<(f64, String)> {
    facade::handle_for(&provider)?
        .get()
        .facade_star_magnitude(provider.py(), star, false)
}

/// Transitional declaration delegate to the same native magnitude entry.
#[pyfunction]
#[pyo3(signature = (*, provider, star))]
fn ephe_fixstar2_mag_typed(provider: Bound<'_, PyAny>, star: &str) -> PyResult<(f64, String)> {
    facade::handle_for(&provider)?
        .get()
        .facade_star_magnitude(provider.py(), star, true)
}

/// Register only typed declaration delegates; public handles call Rust directly.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(ephe_fixstar_ut_typed, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_fixstar2_ut_typed, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_fixstar_typed, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_fixstar2_typed, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_fixstar_mag_typed, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_fixstar2_mag_typed, module)?)?;
    Ok(())
}
