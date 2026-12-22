//! CLI argument admission, configuration, command execution and owned output.
//!
//! All entry points accept already-split Unicode arguments **without** the program
//! name. The standalone equivalent of `run(&["--help".into()], false)` is:
//!
//! ```sh
//! kerykeion --help
//! ```
//!
//! The integer-parser service is captured for the invocation and
//! `KERYKEION_CLI_FORMAT` is read before syntax admission. Only admitted commands
//! enter backend configuration and routing. Commands use current invocation
//! services (host environment/clock/input by default), and acquire backend,
//! network/data and profile-store resources as their handlers require. Parsing
//! help/version does not itself construct a subject or require ephemeris data.
//!
//! Profile commands use the caller's explicit store override when supplied,
//! bypassing home/XDG lookup. Otherwise, nonempty `XDG_CONFIG_HOME` selects
//! `<config-home>/kerykeion/subjects`; the default is the shared path resolver's
//! `~/.config/kerykeion/subjects`. Unicode paths retain that resolver's tilde
//! rules; non-Unicode XDG paths retain their filesystem bytes. Resolving a store
//! does not create it. Location and other command-specific network/data needs
//! remain with the selected handler rather than the dispatcher as a whole.
//!
//! Results own stdout/stderr text and an exit code; dispatch does not terminate
//! the process or catch panics/signals. Console delivery owns final stream writes
//! and parser-specific write-error suppression. An explicitly supplied warning
//! output service is the exception to buffered delivery: it can write warnings
//! synchronously before the command outcome is returned.

use super::{
    CliBackend, Outcome, Path, exit_code_for, fail_with, require_served_engine, resolve_engine,
};

mod admission;
mod routing;
mod store;

// Keep existing crate-internal parser and store paths stable for their callers.
pub(super) use admission::root_optional;
pub(super) use store::{resolve_store, store_dir};

/// Parse and execute a command without delivering its final console streams.
///
/// # Arguments
///
/// * `argv`: already-tokenized arguments excluding the executable name. No shell
///   splitting, quoting expansion or process-argument collection occurs here.
/// * `stdout_is_tty`: caller-supplied stdout terminal status used by existing
///   format defaults, not an instruction to write to stdout. Explicit command
///   format options and `KERYKEION_CLI_FORMAT` remain part of format resolution.
///
/// Uses the default presentation profile and HOME/XDG profile-store resolution.
/// Current invocation services supply environment, clock and file input, using
/// host services when none were installed by a service-aware entry point. Commands
/// retain their own backend/data and online/offline requirements; dispatch does
/// not make every command offline or substitute a missing backend.
///
/// # Returns
///
/// An owned outcome containing stdout text, stderr diagnostics and the existing
/// exit code, including parser/configuration/command failures. No stream delivery,
/// process exit, panic interception or signal handling is performed. Use
/// [`crate::run_command_with_store`] for an isolated profile directory and
/// [`run_console_with_metadata`] when the caller also owns console write policy.
pub fn run(argv: &[String], stdout_is_tty: bool) -> Outcome {
    run_impl(argv, stdout_is_tty, None)
}

/// Execute a command and report whether its outcome came from syntax admission.
///
/// `argv` excludes the executable name and `stdout_is_tty` has the meaning given
/// in [`run`]. Uses the same services, default presentation and output ownership.
///
/// # Returns
///
/// `(outcome, parser_action)`: the boolean remains `true` for parser actions
/// (including help/version) and refusals, and becomes `false` immediately after
/// successful admission, even if subsequent configuration fails. Console delivery
/// uses this provenance to suppress parser write failures; it must not infer it
/// from payload text or an exit code. This function performs no final terminal
/// writes or process exit. Use [`run_console_with_metadata`] to retain traceback
/// provenance as well.
pub fn run_console(argv: &[String], stdout_is_tty: bool) -> (Outcome, bool) {
    let (outcome, parser_action, _) = run_console_with_metadata(argv, stdout_is_tty);
    (outcome, parser_action)
}

/// Execute a command while retaining parser and traceback provenance.
///
/// Arguments, services and buffered output have the same contract as [`run`].
/// No argument is rescanned and no process-global presentation state is installed.
///
/// # Returns
///
/// `(outcome, parser_action, traceback)`, where `parser_action` is described in
/// [`run_console`] and `traceback` is the admitted command's parsed `--traceback`
/// flag. Before admission the third value is always `false`, even if such a token
/// appears in `argv`. After admission it remains the parsed flag even when backend
/// configuration or execution fails. Neither boolean is inferred from error text.
/// The caller owns final stream delivery, its errors and process exit.
///
/// ```rust
/// use kerykeion_cli::run_console_command_with_metadata;
///
/// let argv = vec!["--help".to_owned()]; // No "kerykeion" prefix.
/// let (outcome, parser_action, traceback) =
///     run_console_command_with_metadata(&argv, false);
/// assert_eq!(outcome.code, 0);
/// assert!(parser_action); // Help returns before command admission.
/// assert!(!traceback);
/// ```
pub fn run_console_with_metadata(argv: &[String], stdout_is_tty: bool) -> (Outcome, bool, bool) {
    let mut parser_action = true;
    let mut traceback = false;
    let outcome = run_impl_with_emission(
        argv,
        stdout_is_tty,
        None,
        crate::PresentationProfile::default(),
        &mut parser_action,
        &mut traceback,
    );
    (outcome, parser_action, traceback)
}

/// Execute a command with a borrowed, synchronous warning-output service.
///
/// # Arguments
///
/// * `argv`: command arguments without the executable name, as in [`run`].
/// * `stdout_is_tty`: caller's terminal status for format-default selection.
/// * `output`: live warning writer borrowed only for this invocation, serving
///   selected vendor-configuration warnings and GeoNames calls. It is not stored
///   in invocation thread-local state or a cache manager.
///
/// Without this service, configuration warnings prefix the returned stderr.
/// Here they go to `output` synchronously instead; the same service is forwarded
/// to handlers rather than replaced with a configuration-only capture closure.
/// A write failure reaches the responsible stage before later construction,
/// warnings or command work. Already delivered warnings are not rolled back or
/// duplicated as captured configuration stderr.
///
/// # Returns
///
/// The same `(outcome, parser_action, traceback)` as
/// [`run_console_with_metadata`]. Final stdout/stderr delivery, write-error policy,
/// panic/signal handling and process exit remain with the caller; only the
/// explicitly supplied warning service may perform live console writes here.
pub fn run_console_with_warning_output(
    argv: &[String],
    stdout_is_tty: bool,
    output: &dyn crate::warning_output::WarningOutput,
) -> (Outcome, bool, bool) {
    let mut parser_action = true;
    let mut traceback = false;
    let outcome = run_impl_with_emission_and_output(
        argv,
        stdout_is_tty,
        None,
        crate::PresentationProfile::default(),
        &mut parser_action,
        &mut traceback,
        Some(output),
    );
    (outcome, parser_action, traceback)
}

/// Refuse an engine request this binary cannot serve, without substitution.
///
/// An absent or blank `KERYKEION_BACKEND` selects LibEphemeris.
/// Unknown names are invalid input (exit 4). Help and
/// version return before this gate. `env_value = None` is an absent request,
/// distinct from an explicit unsupported engine; neither case triggers fallback
/// to another engine. Returns `None` when the selected engine is available, or
/// `Some(failed_outcome)` with the existing mapped error text/exit code otherwise.
/// Taking the raw request instead of reading environment here preserves the
/// selected configuration scope's read order; this gate does not construct it.
pub(super) fn engine_gate(env_value: Option<&str>) -> Option<Outcome> {
    match resolve_engine(env_value).and_then(require_served_engine) {
        Ok(_) => None,
        Err(error) => Some(Outcome::fail(&error.to_string(), exit_code_for(&error))),
    }
}

/// Construct the backend serving the current request.
///
/// Second refusal point after [`engine_gate`]: resolution is re-checked, never
/// defaulted to another engine. The standalone application import is checked
/// before construction, so its original path/configuration error stops acquisition.
/// `traceback` controls the existing error presentation, not backend selection.
/// Returns a backend on success or the mapped failed outcome; no alternate engine
/// is attempted and no final terminal streams are delivered here.
pub(super) fn current_backend(traceback: bool) -> Result<CliBackend, Outcome> {
    CliBackend::for_current_request().map_err(|error| fail_with(&error, traceback))
}

/// Dispatch with an optional borrowed profile-store directory override.
///
/// `argv`/`stdout_is_tty` follow [`run`]. `Some(path)` replaces HOME/XDG store
/// resolution; `None` retains it. The path is not created merely by supplying it:
/// commands acquire/write store resources when required. Uses the default
/// presentation profile and returns the same owned failure/success outcome.
pub(super) fn run_impl(
    argv: &[String],
    stdout_is_tty: bool,
    store_override: Option<&Path>,
) -> Outcome {
    run_impl_with_presentation(
        argv,
        stdout_is_tty,
        store_override,
        crate::PresentationProfile::default(),
    )
}

/// Dispatch with explicit parser presentation and optional profile-store override.
///
/// `argv`, terminal status and store lifetime follow [`run_impl`]. `profile`
/// selects the supported interpreter parser-presentation policy; command routing
/// and output ownership remain shared. No parser/traceback metadata is returned
/// to this caller; console-aware entry points retain those flags separately.
pub(super) fn run_impl_with_presentation(
    argv: &[String],
    stdout_is_tty: bool,
    store_override: Option<&Path>,
    profile: crate::PresentationProfile,
) -> Outcome {
    run_impl_with_emission(
        argv,
        stdout_is_tty,
        store_override,
        profile,
        &mut true,
        &mut false,
    )
}

/// Dispatch without a live warning writer, retaining admission flags by reference.
///
/// The caller initializes `parser_action` to `true` and `traceback` to `false`.
/// Syntax refusal/action returns without changing either; successful admission
/// sets them to `false` and the parsed traceback flag before configuration begins.
/// Configuration warnings are captured into the final stderr. Backend/store/clock
/// command work remains after admission, while format/integer-parser acquisition
/// retains the earlier order described by this module.
fn run_impl_with_emission(
    argv: &[String],
    stdout_is_tty: bool,
    store_override: Option<&Path>,
    profile: crate::PresentationProfile,
    parser_action: &mut bool,
    traceback: &mut bool,
) -> Outcome {
    run_impl_with_emission_and_output(
        argv,
        stdout_is_tty,
        store_override,
        profile,
        parser_action,
        traceback,
        None,
    )
}

/// Capture one integer-parser service for admission and execution.
///
/// The optional `warning_output` is borrowed only for this invocation: `None`
/// selects buffered configuration diagnostics, `Some` retains synchronous warning
/// delivery. Other arguments/flag preconditions follow [`run_impl_with_emission`].
/// The wrapper does not rescan arguments or retain a caller's warning service
/// beyond dispatch.
fn run_impl_with_emission_and_output(
    argv: &[String],
    stdout_is_tty: bool,
    store_override: Option<&Path>,
    profile: crate::PresentationProfile,
    parser_action: &mut bool,
    traceback: &mut bool,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::invocation_services::with_integer_parser(|| {
        run_impl_with_integer_parser(
            argv,
            stdout_is_tty,
            store_override,
            profile,
            parser_action,
            traceback,
            warning_output,
        )
    })
}

/// Admit syntax, configure the selected backend, route and finish diagnostics.
///
/// Reads the format environment value before parsing; parser outcomes return
/// before backend configuration. On admission, records parser/traceback provenance,
/// then enters the backend option scope, reads its engine request, applies
/// [`engine_gate`] and routes with the original warning service and store override.
/// Configuration failures use the admitted command's traceback setting. With no
/// live writer, captured configuration warnings prefix outcome stderr exactly once;
/// payload formatting and final console delivery remain with their owners.
fn run_impl_with_integer_parser(
    argv: &[String],
    stdout_is_tty: bool,
    store_override: Option<&Path>,
    profile: crate::PresentationProfile,
    parser_action: &mut bool,
    traceback: &mut bool,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    let env_format = crate::invocation_services::var("KERYKEION_CLI_FORMAT").ok();
    let admission::AdmittedInvocation {
        command,
        backend_options,
    } = match admission::parse(argv, profile) {
        Ok(admitted) => admitted,
        Err(outcome) => return outcome,
    };

    // Parser-write suppression ends at this exact boundary, even if subsequent
    // backend configuration refuses the request. Never infer it from the result.
    *parser_action = false;
    *traceback = command.globals.traceback;
    let command_traceback = command.globals.traceback;

    // Without a live writer, configuration warnings prefix the final stderr.
    // A supplied writer is used synchronously and is also the handler's writer;
    // the capture service must never be passed to later command warning stages.
    let config_warnings = std::cell::RefCell::new(String::new());
    let capture_warning = |warning: &str| {
        config_warnings.borrow_mut().push_str(warning);
        Ok(())
    };
    let config_output = warning_output.unwrap_or(&capture_warning);
    let mut outcome = backend_options
        .configured_with_warning_output(Some(config_output), |request| {
            let engine_request = request.read();
            if let Some(refusal) = engine_gate(engine_request.as_deref()) {
                return refusal;
            }
            routing::execute(
                command,
                stdout_is_tty,
                env_format.as_deref(),
                store_override,
                profile,
                warning_output,
            )
        })
        .unwrap_or_else(|error| error.outcome(command_traceback));

    // Present only captured configuration diagnostics here. Payload formatting
    // stays with handlers, and terminal writes stay with console delivery.
    if warning_output.is_none() {
        outcome.stderr.insert_str(0, &config_warnings.into_inner());
    }
    outcome
}
