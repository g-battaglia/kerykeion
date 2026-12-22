//! Pure calendar method and capture-once callable identity controls.

use super::capture::create_test_handle as create_handle;
use super::optional_methods::install_for_test as install_optional_methods;
use super::*;
use kerykeion_core::backend::session::selection::Selection;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::types::PyDict;
use pyo3::{pyfunction, wrap_pyfunction};
use std::sync::atomic::{AtomicUsize, Ordering};

static REPLACEMENT_CALLS: AtomicUsize = AtomicUsize::new(0);

fn handle(py: Python<'_>, lib: bool) -> PyResult<Bound<'_, EphemerisHandle>> {
    install_optional_methods(py)?;
    let selection = if lib {
        Selection::Import {
            path: std::path::PathBuf::new(),
            cache: None,
            mode: Some("leb".into()),
        }
    } else {
        Selection::Swiss
    };
    let base = EphemerisHandle {
        owner: Mutex::new(None),
        state: Mutex::new(facade::State::new(selection, lib.then(|| "leb".into()))),
    };
    if lib {
        Py::new(py, (lib_time::LibTimeHandle, base)).map(|value| value.into_bound(py).into_super())
    } else {
        Py::new(py, base).map(|value| value.into_bound(py))
    }
}

// Public calendar consumers pass the civil fields and flag positionally.
#[pyfunction]
#[pyo3(signature = (year, month, day, hour, cal, /))]
fn replacement_calendar(year: i32, month: u8, day: u8, hour: f64, cal: i32) -> f64 {
    assert_eq!((year, month, day, cal), (2026, 1, 1, 1));
    REPLACEMENT_CALLS.fetch_add(1, Ordering::SeqCst);
    hour
}

fn neutral_julday(year: i32, month: u8, day: u8, hour: f64, cal: i32) -> PyResult<f64> {
    let calendar = if cal == 0 { "julian" } else { "gregorian" };
    kerykeion_core::backend::calendar::julday(year, month, day, hour, calendar)
        .map_err(|error| PyValueError::new_err(error.to_string()))
}

#[test]
fn julday_static_preserves_instance_signature_defaults_keywords_and_errors() {
    let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        for lib in [false, true] {
            let provider = handle(py, lib)?;
            let operation = provider.getattr("julday")?;
            let signature = py
                .import("inspect")?
                .getattr("signature")?
                .call1((&operation,))?
                .str()?
                .to_string_lossy()
                .into_owned();
            assert_eq!(signature, "(year, month, day, hour=12.0, cal=1)");
            let expected = neutral_julday(2000, 1, 1, 12.0, 1)?;
            assert!(
                operation.call1((2000, 1, 1))?.extract::<f64>()?.to_bits() == expected.to_bits()
            );
            for (year, month, day, hour, cal) in [
                (2026, 1, 1, 12.0, 1),
                (-44, 7, 15, -0.0, 0),
                (2000, 2, 29, 6.25, 1),
            ] {
                let expected = neutral_julday(year, month, day, hour, cal)?;
                let positional = operation
                    .call1((year, month, day, hour, cal))?
                    .extract::<f64>()?;
                let fields = PyDict::new(py);
                fields.set_item("year", year)?;
                fields.set_item("month", month)?;
                fields.set_item("day", day)?;
                fields.set_item("hour", hour)?;
                fields.set_item("cal", cal)?;
                let keywords = operation.call((), Some(&fields))?.extract::<f64>()?;
                assert!(positional.to_bits() == expected.to_bits());
                assert!(keywords.to_bits() == expected.to_bits());
                let tail = PyDict::new(py);
                tail.set_item("hour", hour)?;
                tail.set_item("cal", cal)?;
                let mixed = operation
                    .call((year, month, day), Some(&tail))?
                    .extract::<f64>()?;
                assert!(mixed.to_bits() == expected.to_bits());
            }
            for (hour, cal) in [(12.0, 9), (f64::NAN, 1)] {
                let error = operation.call1((2000, 1, 1, hour, cal)).unwrap_err();
                assert!(error.is_instance_of::<PyValueError>(py));
            }
            assert!(
                operation
                    .call1(("year", 1, 1))
                    .unwrap_err()
                    .is_instance_of::<PyTypeError>(py)
            );
            // Even a selected unavailable Swiss engine needs no owner for this
            // pure calendar entry, including errors and Lib subclass dispatch.
            assert!(provider.get().owner.lock().unwrap().is_none());
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn julday_static_keeps_original_and_captured_replacement_paths_distinct() {
    let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        REPLACEMENT_CALLS.store(0, Ordering::SeqCst);
        let provider = handle(py, true)?;
        let original = provider.getattr("julday")?;
        assert!(original_native_operation(
            provider.as_any(),
            &original,
            "julday"
        ));
        assert!(!original_native_operation(
            provider.as_any(),
            &original,
            "revjul"
        ));
        let captured =
            CapturedEphe::capture_provider_operations(provider.clone().into_any(), &["julday"])?;
        assert!(captured.original("julday"));
        assert!(
            captured.julday(2026, 1, 1, 6.25, true)?.to_bits()
                == neutral_julday(2026, 1, 1, 6.25, 1)?.to_bits()
        );
        assert_eq!(REPLACEMENT_CALLS.load(Ordering::SeqCst), 0);

        let replacement = wrap_pyfunction!(replacement_calendar, py)?;
        provider.setattr("julday", &replacement)?;
        // Re-entering the publication hook must not overwrite a caller callback.
        install_optional_methods(py)?;
        assert!(provider.getattr("julday")?.is(&replacement));
        assert!(!original_native_operation(
            provider.as_any(),
            replacement.as_any(),
            "julday"
        ));
        let replaced =
            CapturedEphe::capture_provider_operations(provider.clone().into_any(), &["julday"])?;
        assert!(!replaced.original("julday"));
        provider.delattr("julday")?;
        // The already captured public callback survives restoration of the
        // provider attribute; the typed call does not perform another lookup.
        assert_eq!(replaced.julday(2026, 1, 1, 6.25, true)?, 6.25);
        assert_eq!(REPLACEMENT_CALLS.load(Ordering::SeqCst), 1);
        assert!(original_native_operation(
            provider.as_any(),
            &provider.getattr("julday")?,
            "julday"
        ));

        let generic = PyModule::new(py, "public_calendar_provider")?;
        generic.add("julday", &original)?;
        assert!(!original_native_operation(
            generic.as_any(),
            &original,
            "julday"
        ));
        let other = handle(py, true)?;
        let other_inverse = other.getattr("revjul")?;
        assert!(!original_native_operation(
            provider.as_any(),
            &other_inverse,
            "revjul"
        ));
        assert!(original_native_operation(
            other.as_any(),
            &other_inverse,
            "revjul"
        ));
        Ok(())
    })
    .unwrap();
}

/// Immutable declaration lookup must never retain a public callable override.
#[test]
fn operation_metadata_warm_lookup_preserves_per_handle_public_identity() {
    let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        let replacement = wrap_pyfunction!(replacement_calendar, py)?;
        // Both class orders and repeated lookups exercise the base declaration
        // table and the Lib-only keyword overrides without calling astronomy.
        for order in [[true, false], [false, true]] {
            for lib in order {
                let provider = handle(py, lib)?;
                let other = handle(py, lib)?;
                for name in ["julday", "revjul", "sidtime", "calc_ut"] {
                    for _ in 0..3 {
                        let native = provider.getattr(name)?;
                        assert!(original_native_operation(provider.as_any(), &native, name));
                        assert!(!original_native_operation(
                            provider.as_any(),
                            &native,
                            "unknown_operation"
                        ));
                    }
                    provider.setattr(name, &replacement)?;
                    assert!(provider.getattr(name)?.is(&replacement));
                    assert!(!original_native_operation(
                        provider.as_any(),
                        &provider.getattr(name)?,
                        name
                    ));
                    assert!(original_native_operation(
                        other.as_any(),
                        &other.getattr(name)?,
                        name
                    ));
                    provider.delattr(name)?;
                    assert!(original_native_operation(
                        provider.as_any(),
                        &provider.getattr(name)?,
                        name
                    ));
                }
                // A compiled pointer/name match still cannot replace receiver
                // identity for any bound operation after the registry is warm.
                let foreign = other.getattr("revjul")?;
                assert!(!original_native_operation(
                    provider.as_any(),
                    &foreign,
                    "revjul"
                ));
                assert!(provider.get().owner.lock().unwrap().is_none());
                assert!(other.get().owner.lock().unwrap().is_none());
            }
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn julday_declarations_preserve_static_metadata_and_backend_admission() {
    let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        for lib in [false, true] {
            let provider = handle(py, lib)?;
            let operation = provider.getattr("julday")?;
            assert!(provider.get_type().getattr("julday")?.is(&operation));
            // SAFETY: operation is live and the C-function check precedes
            // the stable-ABI readers of its receiver and method flags.
            unsafe {
                assert_ne!(pyo3::ffi::PyCFunction_Check(operation.as_ptr()), 0);
                let flags = pyo3::ffi::PyCFunction_GetFlags(operation.as_ptr());
                assert_ne!(flags & pyo3::ffi::METH_STATIC, 0);
                if lib {
                    assert_ne!(flags & pyo3::ffi::METH_FASTCALL, 0);
                }
                assert!(pyo3::ffi::PyCFunction_GetSelf(operation.as_ptr()).is_null());
            }
            assert!(original_native_operation(
                provider.as_any(),
                &operation,
                "julday"
            ));
            let error = operation.call0().unwrap_err();
            let missing = if lib {
                "julday() missing 3 required positional arguments: 'year', 'month', and 'day'"
            } else {
                "function missing required argument 'year' (pos 1)"
            };
            assert!(error.is_instance_of::<PyTypeError>(py));
            assert_eq!(error.value(py).str()?.to_str()?, missing);
            let overflow = operation.call1((i64::MAX, 1, 1)).unwrap_err();
            assert!(overflow.is_instance_of::<pyo3::exceptions::PyOverflowError>(py));
            if lib {
                assert_eq!(operation.call1((2000, 1, -1))?.extract::<f64>()?, 2451543.0);
                assert_eq!(operation.call1((2000, 0, 1))?.extract::<f64>()?, 2451514.0);
            }
            assert!(provider.get().owner.lock().unwrap().is_none());
        }
        Ok(())
    })
    .unwrap();
}

/// Restore the published test owner even if a public callable assertion fails.
struct RestorePublishedOwner<'a> {
    slot: &'a Mutex<Option<Py<EphemerisHandle>>>,
    previous: Option<Py<EphemerisHandle>>,
}

impl Drop for RestorePublishedOwner<'_> {
    fn drop(&mut self) {
        let published = {
            let mut slot = self.slot.lock().expect("published test owner");
            std::mem::replace(&mut *slot, self.previous.take())
        };
        drop(published);
    }
}

#[test]
fn julday_published_instance_keeps_static_metadata_and_capture_replacements() {
    let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        install_optional_methods(py)?;
        let slot = DEFAULT.get_or_init(py, || Mutex::new(None));
        let _restore = RestorePublishedOwner {
            slot,
            previous: slot
                .lock()
                .expect("published test owner")
                .as_ref()
                .map(|owner| owner.clone_ref(py)),
        };
        REPLACEMENT_CALLS.store(0, Ordering::SeqCst);
        for lib in [false, true] {
            let selection = if lib {
                Selection::Import {
                    path: std::path::PathBuf::new(),
                    cache: None,
                    mode: Some("leb".into()),
                }
            } else {
                Selection::Swiss
            };
            let provider = create_handle(py, selection, lib.then(|| "leb".into()), lib)?;
            let operation = provider.getattr("julday")?;
            let class_operation = provider.get_type().getattr("julday")?;
            assert!(operation.is(&class_operation));
            assert!(original_native_operation(
                provider.as_any(),
                &operation,
                "julday"
            ));
            for name in ["__name__", "__doc__", "__text_signature__"] {
                assert_eq!(
                    operation.getattr(name)?.extract::<String>()?,
                    class_operation.getattr(name)?.extract::<String>()?
                );
            }
            let expected = neutral_julday(2026, 1, 1, 6.25, 1)?;
            let actual = operation.call1((2026, 1, 1, 6.25, 1))?.extract::<f64>()?;
            assert!(actual.to_bits() == expected.to_bits());
            // Publication and a direct pure calendar call stay lazy. Capturing
            // a provider separately acquires its selected native owner.
            assert!(provider.get().owner.lock().unwrap().is_none());
            let published = published_handle(py)?;
            assert!(published.bind(py).is(&provider));

            let captured = if lib {
                let captured = CapturedEphe::capture_provider_operations(
                    provider.clone().into_any(),
                    &["julday"],
                )?;
                assert!(captured.original("julday"));
                assert!(captured.julday(2026, 1, 1, 6.25, true)?.to_bits() == expected.to_bits());
                assert!(provider.get().owner.lock().unwrap().is_some());
                Some(captured)
            } else {
                let error = CapturedEphe::capture_provider_operations(
                    provider.clone().into_any(),
                    &["julday"],
                )
                .err()
                .expect("unavailable selected Swiss owner must fail explicitly");
                assert!(error.is_instance_of::<pyo3::exceptions::PyRuntimeError>(py));
                assert_eq!(
                    error.to_string(),
                    "RuntimeError: native Swiss backend is unavailable in this build"
                );
                None
            };

            let replacement = wrap_pyfunction!(replacement_calendar, py)?;
            provider.setattr("julday", &replacement)?;
            let replaced = captured
                .as_ref()
                .map(|_| {
                    CapturedEphe::capture_provider_operations(
                        provider.clone().into_any(),
                        &["julday"],
                    )
                })
                .transpose()?;
            if let Some(replaced) = &replaced {
                assert!(!replaced.original("julday"));
            }
            assert!(provider.getattr("julday")?.is(&replacement));
            assert!(provider.get_type().getattr("julday")?.is(&class_operation));
            provider.delattr("julday")?;
            assert!(provider.getattr("julday")?.is(&class_operation));
            assert!(original_native_operation(
                provider.as_any(),
                &provider.getattr("julday")?,
                "julday"
            ));
            if let (Some(captured), Some(replaced)) = (captured, replaced) {
                // A captured replacement survives deleting its instance slot.
                assert_eq!(replaced.julday(2026, 1, 1, 6.25, true)?, 6.25);
                assert!(captured.julday(2026, 1, 1, 6.25, true)?.to_bits() == expected.to_bits());
            }
        }
        assert_eq!(REPLACEMENT_CALLS.load(Ordering::SeqCst), 1);
        Ok(())
    })
    .unwrap();
}
