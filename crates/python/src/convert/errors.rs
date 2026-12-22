//! Public exception projection for typed Core calls.

use kerykeion_core::KerykeionError;
use pyo3::exceptions::{PyAttributeError, PyOverflowError, PyTypeError, PyValueError};
use pyo3::prelude::*;

/// Carry an original extension exception through an existing typed Core error.
///
/// Core owns the application decision and readable diagnostic. The Python error
/// is backing ownership, recovered unchanged at the binding boundary (including
/// subclasses, args and explicit causes); it is never reconstructed from text.
pub(crate) fn callback_error(error: PyErr) -> KerykeionError {
    use kerykeion_core::foundation::error::CallbackKind;
    let (kind, message) = Python::attach(|py| {
        let kind = if !error.is_instance_of::<pyo3::exceptions::PyException>(py) {
            CallbackKind::Interrupted
        } else if error.is_instance_of::<PyTypeError>(py) {
            CallbackKind::InvalidType
        } else if error.is_instance_of::<PyValueError>(py) {
            CallbackKind::InvalidValue
        } else if error.is_instance_of::<PyOverflowError>(py) {
            CallbackKind::OutOfRange
        } else if error.is_instance_of::<PyAttributeError>(py) {
            CallbackKind::MissingField
        } else {
            CallbackKind::Failed
        };
        let message = error
            .value(py)
            .str()
            .and_then(|text| text.extract::<String>())
            .unwrap_or_else(|_| error.to_string());
        (kind, message)
    });
    KerykeionError::from_callback(kind, message, error)
}

/// Convert a typed application error using the shared Python projection.
pub(crate) fn core_error(py: Python<'_>, error: KerykeionError) -> PyErr {
    crate::errors::application_boundary_error(py, error)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extension_error_transport_returns_the_original_exception() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let original = PyValueError::new_err(("original callback", 7));
            let returned = core_error(py, callback_error(original.clone_ref(py)));
            assert!(original.value(py).is(returned.value(py)));
            assert!(returned.is_instance_of::<PyValueError>(py));
        });
    }

    #[test]
    fn typed_error_mapping_keeps_public_category_message_and_cause() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let error = core_error(
                py,
                KerykeionError::ApplicationWithCause {
                    message: "invalid subject input".into(),
                    cause: Box::new(KerykeionError::InvalidType("expected coordinates".into())),
                },
            );
            assert!(
                error
                    .value(py)
                    .is_instance(
                        &py.import("kerykeion.schemas.exceptions")
                            .unwrap()
                            .getattr("KerykeionException")
                            .unwrap()
                    )
                    .unwrap()
            );
            assert_eq!(
                error.value(py).str().unwrap().to_str().unwrap(),
                "invalid subject input"
            );
            let cause = error.cause(py).unwrap();
            assert!(cause.is_instance_of::<PyTypeError>(py));
            assert_eq!(
                cause.value(py).str().unwrap().to_str().unwrap(),
                "expected coordinates"
            );
        });
    }
}
