//! Standalone terminal, panic and process-exit owner for the native CLI.

use std::env;
use std::io::IsTerminal;
use std::process::ExitCode;

/// Run one standalone CLI invocation and return its process exit status.
///
/// The shared console owner prepares startup and warning IO before collecting
/// Unicode process arguments without the executable name and stdout's terminal
/// state. Native command dispatch returns its outcome, parser provenance and
/// traceback setting; the same owner delivers the streams before this entry
/// converts the resulting status to the process's `u8` exit status.
///
/// Unwinding during command dispatch produces the fixed unexpected-error
/// outcome while leaving the panic hook active. Startup, argument collection
/// (including non-Unicode arguments) and final stream delivery are outside this
/// catch; their existing failures, aborting panics and signals remain governed
/// by the runtime and console owner.
fn main() -> ExitCode {
    #[cfg(target_os = "macos")]
    kerykeion_cli_accelerate_loader::retain();
    let code =
        kerykeion_cli::invocation_io::run_standard_console_with_warning_output(|warning_output| {
            let argv: Vec<String> = env::args().skip(1).collect();
            let stdout_is_tty = std::io::stdout().is_terminal();
            // Preserve the fixed unexpected-failure outcome after unwinding.
            // The payload is not interpolated into the application message;
            // catch_unwind does not suppress the process's existing panic hook.
            let (outcome, parser_action, traceback) =
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    kerykeion_cli::run_console_command_with_warning_output(
                        &argv,
                        stdout_is_tty,
                        warning_output,
                    )
                })) {
                    Ok(outcome) => outcome,
                    Err(_) => (
                        kerykeion_cli::CommandOutcome {
                            stdout: String::new(),
                            stderr: "kerykeion: error: unexpected internal failure\n\
                     kerykeion: rerun with --traceback to see the full error.\n"
                                .to_owned(),
                            code: kerykeion_cli::EXIT_UNEXPECTED,
                        },
                        false,
                        false,
                    ),
                };
            (outcome, parser_action, traceback)
        });
    ExitCode::from(code as u8)
}
