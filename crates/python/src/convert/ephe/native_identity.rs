//! Recognition of original native callables from immutable compiled metadata.
//!
//! Only declaration names, function pointers and static-method flags are shared.
//! Public callable/receiver identity is checked on every request; no provider,
//! mutable Python attribute or calculation result is retained by these tables.

use super::{EphemerisHandle, lib_time};
use pyo3::exceptions::PyRuntimeError;
use pyo3::impl_::{pyclass::PyClassImpl, pymethods::PyMethodDefType};
use pyo3::types::{PyAnyMethods, PyCFunction};
use pyo3::{Bound, PyAny, PyResult};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Recognize the actual compiled native callable on a public handle.
/// Bound methods require that same receiver. The pure static calendar entry
/// instead requires its compiled static flag/function and a native provider.
/// No Python callable metadata, descriptor or callback is consulted.
pub(crate) fn original_native_operation(
    provider: &Bound<'_, PyAny>,
    operation: &Bound<'_, PyAny>,
    name: &str,
) -> bool {
    // SAFETY: both Bound references keep live objects in the attached
    // interpreter. PyCFunction_Check admits the callable before the stable-ABI
    // accessors inspect its function pointer, receiver and method flags; no
    // Python object layout or caller conversion protocol is accessed.
    let (pointer, receiver, static_method) = unsafe {
        if pyo3::ffi::PyCFunction_Check(operation.as_ptr()) == 0 {
            return false;
        }
        (
            pyo3::ffi::PyCFunction_GetFunction(operation.as_ptr())
                .map(|function| function as usize),
            pyo3::ffi::PyCFunction_GetSelf(operation.as_ptr()),
            pyo3::ffi::PyCFunction_GetFlags(operation.as_ptr()) & pyo3::ffi::METH_STATIC != 0,
        )
    };
    let Some(pointer) = pointer else {
        return false;
    };
    if static_method {
        if name != "julday" || !receiver.is_null() || !provider.is_instance_of::<EphemerisHandle>()
        {
            return false;
        }
        if LIB_JULDAY_OPERATION.get() == Some(&pointer) {
            return provider.is_instance_of::<lib_time::LibTimeHandle>();
        }
    } else if receiver != provider.as_ptr() {
        return false;
    }
    (provider.is_instance_of::<lib_time::LibTimeHandle>()
        && compiled_native_operation::<lib_time::LibTimeHandle>(
            &LIB_TIME_NATIVE_OPERATIONS,
            name,
            pointer,
            static_method,
        ))
        || compiled_native_operation::<EphemerisHandle>(
            &EPHE_NATIVE_OPERATIONS,
            name,
            pointer,
            static_method,
        )
}

/// Immutable compiled names and their function-pointer/static-kind alternatives.
/// Only Rust declaration metadata is retained; no provider or Python object is
/// stored. Duplicate compiled names retain all original matching alternatives.
type NativeOperationRegistry = HashMap<Vec<u8>, Vec<(usize, bool)>>;

/// Base-handle declarations are shared across calls and Python interpreters.
static EPHE_NATIVE_OPERATIONS: OnceLock<NativeOperationRegistry> = OnceLock::new();
/// Lib keyword overrides have their own table, independent of base initialization.
static LIB_TIME_NATIVE_OPERATIONS: OnceLock<NativeOperationRegistry> = OnceLock::new();
/// The generated free function published as the Lib time class attribute.
static LIB_JULDAY_OPERATION: OnceLock<usize> = OnceLock::new();

/// Register the compiled function before its class attribute is published.
pub(super) fn register_lib_julday(operation: &Bound<'_, PyCFunction>) -> PyResult<()> {
    // SAFETY: this typed reference owns the generated CPython function for the
    // duration of the stable-ABI read. Only the compiled address is retained.
    let pointer = unsafe { pyo3::ffi::PyCFunction_GetFunction(operation.as_ptr()) }
        .ok_or_else(|| PyRuntimeError::new_err("native julday has no compiled function"))?
        as usize;
    if *LIB_JULDAY_OPERATION.get_or_init(|| pointer) != pointer {
        return Err(PyRuntimeError::new_err("native julday function changed"));
    }
    Ok(())
}

/// Snapshot the actual compiled method declarations once without calling Python.
/// Names are copied from their static C strings; pointer values and binding kind
/// remain those of the loaded native library. This does not read a type's mutable
/// public dictionary, acquire an owner or invoke an ephemeris operation.
fn compiled_native_operations<T: PyClassImpl>() -> NativeOperationRegistry {
    let mut registry = NativeOperationRegistry::new();
    for items in T::items_iter() {
        for definition in items.methods {
            if let PyMethodDefType::Method(definition) = definition {
                let raw = definition.into_raw();
                // SAFETY: generated names are NUL-terminated static C strings.
                let name = unsafe { std::ffi::CStr::from_ptr(raw.ml_name).to_bytes() };
                // SAFETY: PyO3 stores every generated method's function pointer
                // in this C-compatible union. Its address is compared only,
                // never invoked through a potentially different signature.
                let pointer = unsafe { raw.ml_meth.PyCFunction as usize };
                registry
                    .entry(name.to_vec())
                    .or_default()
                    .push((pointer, raw.ml_flags & pyo3::ffi::METH_STATIC != 0));
            }
        }
    }
    registry
}

/// Compare compiled metadata after the per-call receiver/callable admission.
/// Separate explicit registries prevent a generic-local static from sharing one
/// class's declarations with another. Runtime callback lookups remain uncached.
fn compiled_native_operation<T: PyClassImpl>(
    registry: &OnceLock<NativeOperationRegistry>,
    name: &str,
    pointer: usize,
    static_method: bool,
) -> bool {
    registry
        .get_or_init(compiled_native_operations::<T>)
        .get(name.as_bytes())
        .is_some_and(|definitions| definitions.contains(&(pointer, static_method)))
}
