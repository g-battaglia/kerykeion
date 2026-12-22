//! UTF-8 delivery for the native command line.
use crate::CommandOutcome;
use std::io::{self, Write};

fn deliver(outcome: &CommandOutcome, stdout: &mut impl Write, stderr: &mut impl Write) -> i32 {
    let result = (|| -> io::Result<()> {
        if !outcome.stderr.is_empty() {
            stderr.write_all(outcome.stderr.as_bytes())?;
            stderr.flush()?;
        }
        if !outcome.stdout.is_empty() {
            stdout.write_all(outcome.stdout.as_bytes())?;
            stdout.flush()?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => outcome.code,
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => 0,
        Err(error) => {
            let _ = writeln!(stderr, "kerykeion: {error}");
            crate::EXIT_UNEXPECTED
        }
    }
}
pub(super) fn deliver_supplied(
    outcome: &CommandOutcome,
    _parser: bool,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    deliver(outcome, stdout, stderr)
}
pub(super) fn deliver_supplied_with_traceback(
    outcome: &CommandOutcome,
    _parser: bool,
    _traceback: bool,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> i32 {
    deliver(outcome, stdout, stderr)
}
pub(super) fn deliver_standard(outcome: &CommandOutcome, _parser: bool) -> i32 {
    deliver(outcome, &mut io::stdout().lock(), &mut io::stderr().lock())
}
pub(super) fn deliver_standard_with_traceback(
    outcome: &CommandOutcome,
    _parser: bool,
    _traceback: bool,
) -> i32 {
    deliver_standard(outcome, false)
}
pub(super) fn run_standard_with_startup(
    dispatch: impl FnOnce() -> (CommandOutcome, bool, bool),
) -> i32 {
    let (outcome, _, _) = dispatch();
    deliver_standard(&outcome, false)
}
pub(super) fn run_standard_with_warning_output(
    dispatch: impl FnOnce(&dyn crate::warning_output::WarningOutput) -> (CommandOutcome, bool, bool),
) -> i32 {
    let output = |message: &str| {
        io::stderr()
            .lock()
            .write_all(message.as_bytes())
            .map_err(crate::invocation_io::io_error)
    };
    let (outcome, _, _) = dispatch(&output);
    deliver_standard(&outcome, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FailedWriter(io::ErrorKind);
    impl Write for FailedWriter {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(self.0, "owned output failure"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn console_writes_unicode_payloads_as_utf8() {
        let outcome = CommandOutcome {
            stdout: "München — ☽\n".into(),
            stderr: "kerykeion: warning: café\n".into(),
            code: 9,
        };
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        assert_eq!(deliver(&outcome, &mut stdout, &mut stderr), 9);
        assert_eq!(stdout, "München — ☽\n".as_bytes());
        assert_eq!(stderr, "kerykeion: warning: café\n".as_bytes());
    }

    #[test]
    fn broken_pipe_is_a_successful_early_consumer_close() {
        let outcome = CommandOutcome {
            stdout: "owned\n".into(),
            stderr: String::new(),
            code: 0,
        };
        assert_eq!(
            deliver(
                &outcome,
                &mut FailedWriter(io::ErrorKind::BrokenPipe),
                &mut Vec::new()
            ),
            0
        );
    }

    #[test]
    fn ordinary_write_error_keeps_a_clear_native_failure() {
        let outcome = CommandOutcome {
            stdout: "owned\n".into(),
            stderr: String::new(),
            code: 0,
        };
        let mut stderr = Vec::new();
        assert_eq!(
            deliver(
                &outcome,
                &mut FailedWriter(io::ErrorKind::PermissionDenied),
                &mut stderr
            ),
            1
        );
        assert_eq!(stderr, b"kerykeion: owned output failure\n");
    }
}
