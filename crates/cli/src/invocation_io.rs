//! Lazy file input and supplied console streams for the native command service.
//!
//! Profile and chart-settings reads preserve their existing path admission,
//! strict UTF-8 decoder and error presentation. Supplied writers share the
//! binary's terminal encoder and final-flush policy; no parser, renderer or
//! filesystem-output implementation is selected here.

pub use crate::warning_output::WarningOutput;
use crate::{CommandOutcome, invocation_services::CommandServices};
use std::{
    io::{self, Read, Write},
    path::Path,
    sync::Arc,
};

/// Byte input requested by an admitted native command at its original read stage.
///
/// This service replaces profile and chart-settings file reads, without changing
/// their path checks or adding stdin syntax. Core `call` model-file coercion
/// receives the same bytes through its optional text-reader seam. A supplied
/// error is final and never triggers a retry against the host filesystem.
pub trait CommandInput: Send + Sync {
    /// Read the selected path's bytes without decoding or parsing them.
    /// The existing consumer applies its original UTF-8 and error policy.
    fn read_file(&self, path: &Path) -> io::Result<Vec<u8>>;
}

/// Existing host byte-read primitive for callers that explicitly retain it.
#[derive(Clone, Copy, Default)]
pub struct HostCommandInput;

impl CommandInput for HostCommandInput {
    fn read_file(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path).map_err(|cause| host_path_error(path, cause))
    }
}

/// Retain one intrinsic host-path refusal separately from supplied IO failures.
/// The original host error still owns IO kind/text/source. The checked NUL owner
/// is available only to a consumer that projects this path-open ValueError;
/// no filename, guessed errno or Python explicit cause is attached here.
#[derive(Debug)]
struct HostPathNul {
    host: io::Error,
    nul: std::ffi::NulError,
}
impl std::fmt::Display for HostPathNul {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.host, formatter)
    }
}
impl std::error::Error for HostPathNul {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        std::error::Error::source(&self.host)
    }
}

/// Tag only a failed intrinsic host read with its actual NUL pathname operand.
/// Other failures return the identical owned IO error, without allocation or
/// text classification. The host still performs its one ordinary read; this
/// adds no retry, filename decoding, supplied-reader precheck or error policy.
fn host_path_error(path: &Path, cause: io::Error) -> io::Error {
    let bytes = path.as_os_str().as_encoded_bytes();
    if !bytes.contains(&0) {
        return cause;
    }
    match std::ffi::CString::new(bytes) {
        Err(nul) => io::Error::new(cause.kind(), HostPathNul { host: cause, nul }),
        Ok(_) => cause,
    }
}

/// Report a null byte rejected by the host reader as invalid input, retaining
/// the original `NulError`. Supplied readers keep their own I/O classification.
pub(crate) fn host_path_value_error(
    cause: &io::Error,
) -> Option<kerykeion_core::foundation::error::KerykeionError> {
    use kerykeion_core::KerykeionError;
    let cause = cause.get_ref()?.downcast_ref::<HostPathNul>()?;
    Some(KerykeionError::value_error_with_source(
        "The input path contains a null byte",
        cause.nul.clone(),
    ))
}

/// Capture the current owned input before calling it, outside any frame borrow.
/// Missing service retains the existing host primitive; explicit errors pass
/// unchanged to the consumer's original error and strict-decoding boundaries.
pub(crate) fn read_file(path: &Path) -> io::Result<Vec<u8>> {
    let input = crate::invocation_services::current().and_then(|frame| frame.input.clone());
    match input {
        Some(input) => input.read_file(path),
        None => HostCommandInput.read_file(path),
    }
}

/// Serve the existing call-model loader with the same selected input bytes.
/// Host reads retain `fs::read_to_string` unchanged; supplied bytes use the
/// standard `Read::read_to_string` strict UTF-8/error primitive. No JSON parsing
/// or path admission is moved out of the existing core coercion owner.
pub(crate) fn read_text(path: &Path) -> io::Result<String> {
    let input = crate::invocation_services::current().and_then(|frame| frame.input.clone());
    match input {
        Some(input) => {
            let mut text = String::new();
            io::Cursor::new(input.read_file(path)?).read_to_string(&mut text)?;
            Ok(text)
        }
        None => std::fs::read_to_string(path),
    }
}

/// Execute the existing console command and deliver to caller-owned byte streams.
///
/// Arguments exclude the program name. Both dispatch and delivery retain the
/// supplied invocation services, including environment-selected encoding and
/// buffering. Writers are treated as nonseekable, present streams; their current
/// bytes are not inspected or truncated. Nonempty output uses the existing
/// ordered writes and flushes, and write/encoding failures return the existing
/// console exit code. Parser-action metadata comes directly from the dispatcher.
/// Panics, signals and process exit remain the caller's responsibility.
pub fn run_console_command_with_io(
    argv: &[String],
    stdout_is_tty: bool,
    services: Arc<CommandServices>,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    crate::invocation_services::with_services(services, || {
        let (outcome, parser_action, traceback) =
            crate::dispatch::run_console_with_metadata(argv, stdout_is_tty);
        crate::terminal::deliver_supplied_with_traceback(
            &outcome,
            parser_action,
            traceback,
            stdout,
            stderr,
        )
    })
}

/// Deliver an already completed command through the existing console writer.
///
/// `parser_action` must be the unchanged provenance from the console dispatcher,
/// rather than inferred from output or exit code. Current invocation services
/// select encoding/buffering. Writers are present, nonseekable byte streams;
/// diagnostics precede output and empty streams are not written or flushed.
/// The return value includes existing console encoding and final-flush failures.
pub fn deliver_console_outcome(
    outcome: &CommandOutcome,
    parser_action: bool,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    crate::terminal::deliver_supplied(outcome, parser_action, stdout, stderr)
}

/// Deliver a completed standalone outcome through its actual standard descriptors.
///
/// Descriptor duplication occurs only now, after command completion. Startup
/// absence, current seek position, encoding, partial OS writes and final flush
/// retain the existing console policy. This function does not exit the process,
/// handle panics or change the original descriptors.
pub fn deliver_standard_console_outcome(outcome: &CommandOutcome, parser_action: bool) -> i32 {
    crate::terminal::deliver_standard(outcome, parser_action)
}

/// Deliver a standalone outcome with its already parsed traceback setting.
/// The third value must come from [`crate::run_console_command_with_metadata`].
/// The compatibility delivery API defaults it to false; no argument rescan,
/// process-global flag, exception-frame synthesis or command execution occurs.
pub fn deliver_standard_console_outcome_with_traceback(
    outcome: &CommandOutcome,
    parser_action: bool,
    traceback: bool,
) -> i32 {
    crate::terminal::deliver_standard_with_traceback(outcome, parser_action, traceback)
}

/// Own ordinary console startup, native dispatch and final stream delivery.
///
/// This is the standalone executable boundary. It emits admitted macOS locale
/// warnings before invoking `dispatch` exactly once, while retaining the same
/// stdout/stderr encoder state through final delivery. The continuation returns
/// the existing outcome, parser provenance and already parsed traceback setting;
/// no parser or handler is replaced. Warning IO failures do not become command
/// failures. No environment/locale mutation or process exit occurs here.
/// Embedded Python routes must use the existing command/delivery APIs: their
/// interpreter already owns startup. Panics/signals remain the caller's concern.
pub fn run_standard_console_with_startup(
    dispatch: impl FnOnce() -> (CommandOutcome, bool, bool),
) -> i32 {
    crate::terminal::run_standard_with_startup(dispatch)
}

/// Run standalone dispatch with a borrowed current warning writer.
/// The writer shares the startup stderr encoder until final delivery and cannot
/// escape the synchronous continuation. Hosted Python startup remains unchanged.
/// Actual output errors propagate through the consuming cache boundary before
/// later cookie work; this does not replace panic or process-exit ownership.
pub fn run_standard_console_with_warning_output(
    dispatch: impl FnOnce(&dyn WarningOutput) -> (CommandOutcome, bool, bool),
) -> i32 {
    crate::terminal::run_standard_with_warning_output(dispatch)
}

/// Preserve an actual native I/O failure without runtime exception emulation.
pub(crate) fn io_error(error: io::Error) -> kerykeion_core::KerykeionError {
    kerykeion_core::KerykeionError::from_io(String::new(), error.to_string(), error)
}
