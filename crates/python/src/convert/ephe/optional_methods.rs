//! Native declarations for the selected owner's three optional capabilities.
//!
//! Only these names need a capability check. Ordinary facade methods retain
//! Python's native method lookup, and public instance overrides take precedence.
use super::EphemerisHandle;
use kerykeion_core::backend::session::optional_services::{Channel, require_leb};
use pyo3::{prelude::*, sync::PyOnceLock, types::PyType};

/// Binding slot of the generated native method descriptor.
type BindMethod = unsafe extern "C" fn(
    *mut pyo3::ffi::PyObject,
    *mut pyo3::ffi::PyObject,
    *mut pyo3::ffi::PyObject,
) -> *mut pyo3::ffi::PyObject;

/// A non-data descriptor preserves ordinary public callable overrides.
/// No setter is defined: the actual handle's public dictionary retains its
/// normal priority over this declaration. It stores no owner or shadow state.
#[pyclass(frozen)]
struct OptionalMethod {
    channel: Channel,
    descriptor: Py<PyAny>,
    bind: BindMethod,
}

#[pymethods]
impl OptionalMethod {
    fn __get__<'py>(
        &self,
        py: Python<'py>,
        instance: Option<Bound<'py, EphemerisHandle>>,
        _owner: Option<Bound<'py, PyType>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let Some(instance) = instance else {
            return Ok(self.descriptor.bind(py).clone());
        };
        require_leb(instance.get().metadata_state().engine, self.channel)
            .map_err(pyo3::exceptions::PyAttributeError::new_err)?;
        // SAFETY: publication captured this slot from the same descriptor.
        // The descriptor, typed receiver and its type are all still owned.
        unsafe {
            Bound::from_owned_ptr_or_err(
                py,
                (self.bind)(
                    self.descriptor.as_ptr(),
                    instance.as_ptr(),
                    instance.get_type().as_ptr(),
                ),
            )
        }
    }

    fn __traverse__(&self, visit: pyo3::PyVisit<'_>) -> Result<(), pyo3::PyTraverseError> {
        visit.call(&self.descriptor)
    }
}

static INSTALLED: PyOnceLock<()> = PyOnceLock::new();

/// Wrap only the three existing compiled declarations once at initialization.
/// The original methods, signatures, documentation, function pointers and
/// typed calculation services are unchanged. No provider is opened or queried.
pub(crate) fn publish<'py>(
    py: Python<'py>,
    publish: impl FnOnce(Bound<'py, PyType>, [Bound<'py, PyAny>; 3]) -> PyResult<()>,
) -> PyResult<()> {
    INSTALLED.get_or_try_init(py, || {
        let class = py.get_type::<EphemerisHandle>();
        let wrap = |channel: Channel| {
            let descriptor = class.getattr(channel.name())?;
            // SAFETY: the public stable-ABI accessor reads the binding slot
            // of the freshly generated native descriptor.
            let slot = unsafe {
                pyo3::ffi::PyType_GetSlot(
                    pyo3::ffi::Py_TYPE(descriptor.as_ptr()),
                    pyo3::ffi::Py_tp_descr_get,
                )
            };
            if slot.is_null() {
                return Err(pyo3::exceptions::PyRuntimeError::new_err(
                    "native optional method has no binding slot",
                ));
            }
            // SAFETY: Py_tp_descr_get has the BindMethod signature.
            let bind = unsafe { std::mem::transmute::<*mut std::ffi::c_void, BindMethod>(slot) };
            Py::new(
                py,
                OptionalMethod {
                    channel,
                    descriptor: descriptor.unbind(),
                    bind,
                },
            )
            .map(|method| method.into_bound(py).into_any())
        };
        let methods = [
            wrap(Channel::Saros)?,
            wrap(Channel::Maximum)?,
            wrap(Channel::Duration)?,
        ];
        publish(class, methods)
    })?;
    Ok(())
}

#[cfg(test)]
pub(super) fn install_for_test(py: Python<'_>) -> PyResult<()> {
    publish(py, |class, methods| {
        for (channel, method) in [Channel::Saros, Channel::Maximum, Channel::Duration]
            .into_iter()
            .zip(methods)
        {
            class.setattr(channel.name(), method)?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::ephe::{facade, original_native_operation};
    use kerykeion_core::backend::session::selection::Selection;
    use std::sync::Mutex;

    fn handle(py: Python<'_>, selection: Selection) -> PyResult<Bound<'_, EphemerisHandle>> {
        Py::new(
            py,
            EphemerisHandle {
                owner: Mutex::new(None),
                state: Mutex::new(facade::State::new(selection, None)),
            },
        )
        .map(|handle| handle.into_bound(py))
    }

    #[pyfunction]
    fn replacement() -> u8 {
        11
    }

    #[test]
    fn optional_declarations_preserve_native_binding_without_acquiring_an_owner() {
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            install_for_test(py)?;
            let capable = handle(
                py,
                Selection::File {
                    path: "unopened.leb".into(),
                    cache: None,
                },
            )?;
            let swiss = handle(py, Selection::Swiss)?;
            for name in [
                "get_saros_number",
                "sol_eclipse_max_time",
                "calc_solar_eclipse_duration",
            ] {
                let callable = capable.getattr(name)?;
                assert!(original_native_operation(capable.as_any(), &callable, name));
                let error = swiss.getattr(name).unwrap_err();
                assert!(error.is_instance_of::<pyo3::exceptions::PyAttributeError>(py));
            }
            let ordinary = swiss.getattr("julday")?;
            assert!(original_native_operation(
                swiss.as_any(),
                &ordinary,
                "julday"
            ));
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn public_callback_overrides_shadow_optional_declarations_on_each_selection() {
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            install_for_test(py)?;
            let replacement = wrap_pyfunction!(replacement, py)?;
            for selection in [
                Selection::Swiss,
                Selection::File {
                    path: "unopened.leb".into(),
                    cache: None,
                },
            ] {
                let instance = handle(py, selection)?;
                for name in [
                    "get_saros_number",
                    "sol_eclipse_max_time",
                    "calc_solar_eclipse_duration",
                    "julday",
                ] {
                    instance.setattr(name, &replacement)?;
                    assert!(instance.getattr(name)?.is(&replacement));
                    assert!(!original_native_operation(
                        instance.as_any(),
                        replacement.as_any(),
                        name
                    ));
                    instance.delattr(name)?;
                }
            }
            Ok(())
        })
        .unwrap();
    }
}
