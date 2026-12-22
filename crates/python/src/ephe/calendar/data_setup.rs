//! Typed setup inputs, public console IO and result/error projection.
use kerykeion_core::backend::data_setup::{
    self, NativeSetupIo, SetupFailure, SetupInvocation, SetupIo,
};
use pyo3::{
    exceptions::{PyEOFError, PyKeyboardInterrupt, PyOSError, PySystemExit},
    prelude::*,
    types::PyDict,
};
use std::{
    io::{self, Write},
    path::PathBuf,
};

/// Request-local public output methods and their first original Python error.
struct Output {
    write: Py<PyAny>,
    flush: Py<PyAny>,
    error: Option<PyErr>,
}
impl Output {
    fn capture(value: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            write: value.getattr("write")?.unbind(),
            flush: value.getattr("flush")?.unbind(),
            error: None,
        })
    }
    fn failed(&mut self, error: PyErr) -> io::Error {
        self.error = Some(error);
        io::Error::other("setup output failed")
    }
}
impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let text = std::str::from_utf8(bytes)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        match Python::attach(|py| self.write.bind(py).call1((text,)).map(|_| ())) {
            Ok(()) => Ok(bytes.len()),
            Err(error) => Err(self.failed(error)),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match Python::attach(|py| self.flush.bind(py).call0().map(|_| ())) {
            Ok(()) => Ok(()),
            Err(error) => Err(self.failed(error)),
        }
    }
}
struct Input {
    stream: Py<PyAny>,
    error: Option<PyErr>,
}
impl Input {
    fn read(&mut self) -> Result<Option<String>, SetupFailure> {
        match Python::attach(|py| {
            self.stream
                .bind(py)
                .call_method0("readline")?
                .extract::<String>()
        }) {
            Ok(line) if line.is_empty() => Ok(None),
            Ok(line) => Ok(Some(line)),
            Err(error)
                if Python::attach(|py| {
                    error.is_instance_of::<PyEOFError>(py)
                        || error.is_instance_of::<PyKeyboardInterrupt>(py)
                }) =>
            {
                Ok(None)
            }
            Err(error) => {
                self.error = Some(error);
                Err(SetupFailure::Service("setup input failed".into()))
            }
        }
    }
}

/// One native IO run with the GIL released except while writing public output.
#[pyfunction]
#[pyo3(signature = (*, target, skip_asteroids, output))]
fn data_setup_download<'py>(
    py: Python<'py>,
    target: PathBuf,
    skip_asteroids: bool,
    output: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let output = Output::capture(output)?;
    let (result, mut output) = py.detach(move || {
        let mut io = NativeSetupIo::new(output);
        let result = data_setup::download_swisseph_data(&target, skip_asteroids, &mut io);
        (result, io.into_output())
    });
    if let Some(error) = output.error.take() {
        return Err(error);
    }
    let report = result.map_err(PyOSError::new_err)?;
    let result = PyDict::new(py);
    result.set_item("main", report.main)?;
    result.set_item("asteroids", report.asteroids)?;
    result.set_item("existing", report.existing)?;
    result.set_item("failed", report.failed)?;
    Ok(result)
}

/// Parse current public argv and run the shared native license/download owner.
/// Console callbacks are captured once; their original failures escape unchanged.
#[pyfunction]
#[pyo3(signature = (*, argv, default_target, input, output))]
fn data_setup_main(
    py: Python<'_>,
    argv: Vec<String>,
    default_target: PathBuf,
    input: &Bound<'_, PyAny>,
    output: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let mut input = Input {
        stream: input.clone().unbind(),
        error: None,
    };
    let output = Output::capture(output)?;
    let (result, mut input, mut output) = py.detach(move || {
        let mut io = NativeSetupIo::new(output);
        let result = (|| -> Result<Option<i32>, String> {
            let invocation = match data_setup::parse_setup_arguments(&argv, &default_target) {
                Ok(value) => value,
                Err(error) => {
                    // Argument-parser diagnostic layout is not emulated. The CLI
                    // still reports an invalid invocation on stderr with exit 2.
                    data_setup::write_argument_error(&error).map_err(|e| e.to_string())?;
                    return Ok(Some(2));
                }
            };
            let options = match invocation {
                SetupInvocation::Help => {
                    io.emit_progress_checked(&data_setup::setup_help(&default_target))
                        .map_err(|e| e.to_string())?;
                    return Ok(Some(0));
                }
                SetupInvocation::Run(options) => options,
            };
            match data_setup::main_with_default_and_prompt(
                &options,
                &default_target,
                &mut io,
                |io| {
                    io.emit_progress_checked(data_setup::LICENSE_PROMPT)?;
                    input.read()
                },
            )? {
                Ok(summary) => {
                    summary
                        .write_lines(|line| io.emit_checked(line))
                        .map_err(|e| e.to_string())?;
                    Ok(None)
                }
                Err(data_setup::LicenseDecision::Cancelled) => Ok(Some(0)),
                Err(data_setup::LicenseDecision::Aborted) => Ok(Some(1)),
                Err(data_setup::LicenseDecision::Proceed) => {
                    Err("setup licence decision did not produce a report".into())
                }
            }
        })();
        (result, input, io.into_output())
    });
    if let Some(error) = input.error.take().or_else(|| output.error.take()) {
        return Err(error);
    }
    match result.map_err(PyOSError::new_err)? {
        Some(code) => Err(PySystemExit::new_err(code)),
        None => Ok(()),
    }
}

/// Preserve the module's public logger identity without Python initialization logic.
#[pyfunction]
fn data_setup_logger(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    crate::diagnostics::python_logger(py, "kerykeion.swisseph_setup.download")
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(data_setup_download, module)?)?;
    module.add_function(wrap_pyfunction!(data_setup_main, module)?)?;
    module.add_function(wrap_pyfunction!(data_setup_logger, module)?)
}
