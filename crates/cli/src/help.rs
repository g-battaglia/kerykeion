//! Internal cli help implementation.

use super::{
    CliCommand, CommandGroup, EXIT_UNEXPECTED, EXIT_WARNINGS_AS_ERRORS, KerykeionError, Outcome,
};

// Option parking note: anything starting with `--` that no arm accepts is
// a usage error (exit 2). `--city`/`--nation`/`--online`/`--offline`/
// `--no-online` parse on `natal`/`now` (resolved through
// the composed GeoNames transport — sealed exit 7 without a credential,
// real HTTPS lookup with a recipe `geonames_username` or
// `KERYKEION_GEONAMES_USERNAME`) and on the `transit`/`return`
// relocation (same composed transport; `--nation` travels
// as a label on `transit` and is dropped on the `return` coordinate arm,
// like the pin). Technique/sky commands take no inline place flags
// upstream, so there is nothing to wire there.

/// Render profile and help diagnostics with the shared native string repr.
/// [`kerykeion_core::foundation::utilities::python_repr_str`] owns quote selection, escaping and
/// the locked Unicode printability profile. This delegate performs no parsing,
/// validation or IO; the original callers retain their error stages.
pub(super) fn py_repr(value: &str) -> String {
    kerykeion_core::foundation::utilities::python_repr_str(value)
}

/// Select the stable exit code for a failed command.
pub(super) fn exit_code_for(error: &KerykeionError) -> i32 {
    use crate::error_categories::{Boundary, role_for};
    role_for(error, Boundary::Command).code()
}

/// Report a domain error on stderr with its exit role.
///
/// Mirrors `errors.handle_uncaught` without the process exit: the clean
/// one-line `kerykeion: error: …` message by default, the full debug detail
/// with `--traceback` (the Rust adaptation of the Python traceback — there
/// is no interpreter stack to print), always for unexpected failures (exit
/// 1), plus the pinned rerun hint when the detail was withheld.
pub(super) fn fail_with(error: &KerykeionError, traceback: bool) -> Outcome {
    fail_typed_with_code(error, traceback, exit_code_for(error))
}

/// Present an actual canonical native constructor failure with its native role.
/// Keep the original cause/message and common trace/hint writer; no error is
/// recast as a generic configuration or internal-error string.
pub(super) fn fail_native_constructor(error: &KerykeionError, traceback: bool) -> Outcome {
    fail_typed_with_code(
        error,
        traceback,
        crate::error_categories::native_constructor_role(error).code(),
    )
}

/// Preserve the common first-error and semantic-trace presentation for either
/// typed or raw model input. The retained record owns location and message;
/// the trace closure is evaluated only when requested. Empty carriers retain
/// the existing explicit internal-error outcome, never an invented first issue.
fn fail_model_validation<I>(
    errors: &[kerykeion_core::foundation::error::ModelFieldError<I>],
    traceback: bool,
    code: i32,
    trace: impl FnOnce() -> String,
) -> Outcome {
    let Some(first) = errors.first() else {
        return fail_with_code(
            &KerykeionError::InternalError(
                "native model validation has no retained field errors".into(),
            ),
            traceback,
            EXIT_UNEXPECTED,
        );
    };
    Outcome {
        stdout: String::new(),
        stderr: if traceback {
            format!("{}\n", trace())
        } else {
            format!(
                "kerykeion: error: {}\n",
                crate::error_presentation::native_model_validation(
                    &first.location_text(),
                    &first.message,
                )
            )
        },
        code,
    }
}

/// Present retained ordinary exception identity through the existing exit owner.
/// Selected unexpected AttributeError uses the shared class/message/hint writer;
/// TypeError stays a clean input diagnostic unless traceback was requested.
/// Retained primitive handler context and explicit application causes are rendered
/// only on the original trace path. Backing native sources are not Python causes;
/// no Python frames are fabricated. Legacy errors keep their original writer.
fn fail_typed_with_code(error: &KerykeionError, traceback: bool, code: i32) -> Outcome {
    fail_typed_without_bootstrap(error, traceback, code)
}

/// Render an already classified error without bootstrap or command reentry.
/// This is the shared leaf for ordinary classification and its own import
/// failure, so error formatting cannot turn a failed import into a retry.
fn fail_typed_without_bootstrap(error: &KerykeionError, traceback: bool, code: i32) -> Outcome {
    if code == crate::EXIT_OK {
        return Outcome {
            stdout: String::new(),
            stderr: String::new(),
            code,
        };
    }
    if let KerykeionError::ModelValidation { location, message } = error {
        let message = crate::error_presentation::native_model_validation(location, message);
        return fail_message_with_code(error, &message, traceback, code);
    }
    match error {
        KerykeionError::ModelValidationErrors { model, errors } => {
            return fail_model_validation(errors, traceback, code, || {
                crate::error_presentation::native_model_validation_errors(model, errors)
            });
        }
        KerykeionError::ModelValidationRawErrors { model, errors } => {
            return fail_model_validation(errors, traceback, code, || {
                crate::error_presentation::native_raw_model_validation_errors(model, errors)
            });
        }
        _ => {}
    }
    let Some(class) = crate::error_categories::diagnostic_label(error) else {
        return fail_with_code(error, traceback, code);
    };
    if matches!(error, KerykeionError::ApplicationWithCause { .. }) && traceback {
        return Outcome {
            stdout: String::new(),
            stderr: format!(
                "{}\n",
                crate::error_presentation::native_application_chain(error)
            ),
            code,
        };
    }
    fail_exception_with_code(error, class, traceback, code)
}

/// Preserve a parser's Source ValueError without changing its owned diagnostic.
/// Both recipe and inline date/time inputs use the existing parser and input
/// exit role; this adds only nominal presentation to its returned error text.
/// No message is parsed and no Python cause or physical frame is fabricated.
pub(super) fn fail_value_error(error: &str, traceback: bool) -> Outcome {
    fail_exception_with_code(error, "ValueError", traceback, crate::EXIT_INVALID_INPUT)
}

/// Render a selected ordinary exception with the existing trace/hint policy.
/// The consuming owner supplies class, unchanged Display text and exit role;
/// this writer performs no validation, classification, stream IO or process exit.
fn fail_exception_with_code<E: std::fmt::Display + ?Sized>(
    error: &E,
    class: &str,
    traceback: bool,
    code: i32,
) -> Outcome {
    let message = error.to_string();
    let exception = if message.is_empty() {
        class.to_owned()
    } else {
        format!("{class}: {message}")
    };
    let stderr = if code == EXIT_UNEXPECTED {
        crate::error_presentation::native_unexpected(&exception, traceback)
    } else if traceback {
        format!("{exception}\n")
    } else {
        format!("kerykeion: error: {error}\n")
    };
    Outcome {
        stdout: String::new(),
        stderr,
        code,
    }
}

/// Common error stream construction after the original role has been selected.
/// Native diagnostics replace Python traceback frames; messages and exit/hint
/// stages retain their existing owner. This performs no stream writes or exit.
pub(super) fn fail_with_code(
    error: &(impl std::fmt::Display + std::fmt::Debug),
    traceback: bool,
    code: i32,
) -> Outcome {
    fail_message_with_code(error, &error.to_string(), traceback, code)
}

/// Present an already selected clean message while retaining original debug data.
/// The common traceback/hint policy is unchanged; only retained model-validation
/// fields use a message different from the neutral library Display form.
fn fail_message_with_code(
    error: &(impl std::fmt::Display + std::fmt::Debug),
    message: &str,
    traceback: bool,
    code: i32,
) -> Outcome {
    let mut stderr = format!("kerykeion: error: {message}\n");
    if crate::error_presentation::show_traceback(traceback, || {
        Ok::<_, std::convert::Infallible>(code == EXIT_UNEXPECTED)
    })
    .unwrap()
    {
        stderr.push_str(&format!("{error:?}\n"));
    }
    if crate::error_presentation::rerun_hint(code == EXIT_UNEXPECTED, || {
        Ok::<_, std::convert::Infallible>(traceback)
    })
    .unwrap()
    {
        stderr.push_str("kerykeion: rerun with --traceback to see the full error.\n");
    }
    Outcome {
        stdout: String::new(),
        stderr,
        code,
    }
}

/// Decide the final exit once the payload is out and warnings are known.
///
/// Mirrors the tail of `warnings.output_with_warnings`: with
/// `--warnings-as-errors` any collected warning turns the exit into 9,
/// keeping the already-written payload and stderr. Pure so the precedence
/// (payload out first, exit 9 over render errors) is unit-pinned.
pub(super) fn exit_after_warnings(
    has_warnings: bool,
    warnings_as_errors: bool,
    prior: Outcome,
) -> Outcome {
    if crate::emission::escalates(has_warnings, warnings_as_errors) {
        Outcome {
            code: EXIT_WARNINGS_AS_ERRORS,
            ..prior
        }
    } else {
        prior
    }
}

/// Render the root menu from the shared Source registry and description.
/// COLUMNS selects the current terminal width (minus argparse's two columns);
/// the stable catalog has ASCII labels and descriptions. Registry order, help
/// indentation and continuation lines match the pinned default HelpFormatter.
/// Backend/data configuration remains separate from this presentation boundary.
pub(super) fn root_help_profile(profile: crate::PresentationProfile) -> String {
    root_help_at(env_columns(), profile)
}

/// Current configured width with the same80-column environment fallback.
fn env_columns() -> usize {
    crate::invocation_services::var("COLUMNS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|width| *width > 0)
        .unwrap_or(80)
        .saturating_sub(2)
}

/// Wrap catalog words at a fixed content width, preserving Source indentation.
/// Whitespace is collapsed as HelpFormatter does. This registry-only primitive
/// receives immutable catalog metadata, never arbitrary user text or model data.
fn help_lines(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let mut pieces = Vec::new();
        let mut start = 0;
        for (index, byte) in word.bytes().enumerate() {
            if byte == b'-'
                && index > 0
                && index + 1 < word.len()
                && word.as_bytes()[index - 1].is_ascii_alphabetic()
                && word.as_bytes()[index + 1].is_ascii_alphabetic()
            {
                pieces.push(&word[start..=index]);
                start = index + 1;
            }
        }
        pieces.push(&word[start..]);
        let mut first = true;
        for piece in pieces {
            let separator = usize::from(first && !line.is_empty());
            if !line.is_empty()
                && piece.chars().count() <= width
                && line.chars().count() + separator + piece.chars().count() > width
            {
                lines.push(std::mem::take(&mut line).trim_end().to_owned());
            }
            if first && !line.is_empty() {
                line.push(' ');
            }
            let mut remaining = piece;
            if remaining.chars().count() > width && !line.is_empty() {
                let count = width.saturating_sub(line.chars().count());
                let boundary = remaining
                    .char_indices()
                    .nth(count)
                    .map_or(remaining.len(), |(i, _)| i);
                line.push_str(&remaining[..boundary]);
                remaining = &remaining[boundary..];
                lines.push(std::mem::take(&mut line).trim_end().to_owned());
            }
            while remaining.chars().count() > width {
                let count = width.saturating_sub(line.chars().count()).max(1);
                let boundary = remaining
                    .char_indices()
                    .nth(count)
                    .map_or(remaining.len(), |(i, _)| i);
                line.push_str(&remaining[..boundary]);
                remaining = &remaining[boundary..];
                lines.push(std::mem::take(&mut line).trim_end().to_owned());
            }
            line.push_str(remaining);
            first = false;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Root parser choices in the existing registry's Source mounting order.
pub(super) fn root_choices() -> Vec<&'static str> {
    CliCommand::ALL[..11]
        .iter()
        .map(|command| command.leaf_name())
        .chain([CommandGroup::Technique.name(), CommandGroup::Sky.name()])
        .chain([
            CliCommand::Ephemeris.leaf_name(),
            CliCommand::Transits.leaf_name(),
        ])
        .chain([CommandGroup::Subject.name(), CommandGroup::Info.name()])
        .chain([CliCommand::Status.leaf_name(), CliCommand::Call.leaf_name()])
        .collect()
}

/// Render an unknown root command using Source usage and interpreter choices.
/// Classification remains usage2; no backend is selected before parsing fails.
pub(super) fn root_choice_error(word: &str, profile: crate::PresentationProfile) -> Outcome {
    let choices = root_choices().join(", ");
    let usage = root_help_profile(profile)
        .split("\n\n")
        .next()
        .unwrap()
        .to_owned();
    Outcome {
        stdout: String::new(),
        stderr: format!(
            "{usage}\nkerykeion: error: argument <command>: invalid choice: {} (choose from {choices})\n",
            py_repr(word)
        ),
        code: super::EXIT_USAGE,
    }
}

/// Report ordered root extras with the same usage as the command-choice arm.
/// Help and version actions are resolved before this final parser check.
pub(super) fn root_extra_error(words: &[&str], profile: crate::PresentationProfile) -> Outcome {
    root_parser_error(
        &format!("unrecognized arguments: {}", words.join(" ")),
        profile,
    )
}

/// Render a root parser diagnostic with current usage and usage exit.
/// The message excludes the program prefix and final newline.
pub(super) fn root_parser_error(message: &str, profile: crate::PresentationProfile) -> Outcome {
    let help = root_help_profile(profile);
    let usage = help.split("\n\n").next().unwrap();
    Outcome {
        stdout: String::new(),
        stderr: format!("{usage}\nkerykeion: error: {message}\n"),
        code: super::EXIT_USAGE,
    }
}

/// Write a Source help entry with its label and hanging continuation indentation.
fn help_entry(out: &mut String, label: &str, help: &str, indent: usize, width: usize) {
    help_entry_position(out, label, help, indent, width, 24);
}

/// Write an entry using its section's measured longest label.
fn help_entry_position(
    out: &mut String,
    label: &str,
    help: &str,
    indent: usize,
    width: usize,
    max_position: usize,
) {
    let position = max_position.min(width.saturating_sub(20).max(4));
    let lines = help_lines(help, width.saturating_sub(position).max(11));
    out.push_str(&" ".repeat(indent));
    out.push_str(label);
    if label.len() + indent + 2 > position {
        out.push('\n');
        out.push_str(&" ".repeat(position));
    } else {
        out.push_str(&" ".repeat(position - label.len() - indent));
    }
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            out.push_str(&" ".repeat(position));
        }
        out.push_str(line);
        out.push('\n');
    }
}

/// Render a leaf from the existing command/signature and option catalogs.
///
/// Compact usage, complete description, positional labels, named option groups
/// and render flags follow Source declaration order. Labels use the selected
/// interpreter's alias layout; current terminal width controls shared wrapping.
/// The renderer reads documentation metadata only and performs no backend work.
pub(super) fn leaf_help(command: CliCommand, _profile: crate::PresentationProfile) -> String {
    use crate::call::cli_options::{CliOption, CliOptionKind};
    let signature = crate::call::cli_signatures::command_signature(command);
    let width = env_columns();
    let positionals = signature
        .positionals
        .iter()
        .map(|p| (p.dest, p.required))
        .collect::<Vec<_>>();
    let usage = crate::call::cli_introspect::command_usage(&command.invocation(), &positionals);
    let mut sections = vec![(
        None,
        vec![("-h, --help".to_owned(), "show this help message and exit")],
    )];
    let mut add = |option: CliOption| {
        let names = option.names();
        let label = if option.kind() == CliOptionKind::Boolean {
            if option.is_paired_bool() {
                let positive = names[0].split('/').next().unwrap();
                format!("{positive}, --no-{}", positive.trim_start_matches("--"))
            } else {
                names.join(", ")
            }
        } else {
            let value = names
                .iter()
                .max_by_key(|name| name.len())
                .unwrap()
                .trim_start_matches('-')
                .replace('-', "_")
                .to_uppercase();
            names
                .iter()
                .map(|name| format!("{name} {value}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let group = option.group();
        let section = if let Some(index) = sections.iter().position(|(name, _)| *name == group) {
            index
        } else {
            sections.push((group, Vec::new()));
            sections.len() - 1
        };
        sections[section].1.push((label, option.help()));
    };
    for param in signature.params {
        add(param.option);
    }
    if signature.takes_render_flags {
        for flag in crate::call::cli_signatures::RENDER_FLAGS {
            add(flag.option);
        }
    }
    if signature.takes_envelope {
        add(CliOption::EnvelopeFlag);
    }
    for flag in signature.local_flags {
        let index = sections[0].1.len() - usize::from(signature.takes_envelope);
        sections[0]
            .1
            .insert(index, (flag.names.join(", "), flag.help));
    }
    let position = sections
        .iter()
        .flat_map(|(_, entries)| entries.iter().map(|(label, _)| label.chars().count() + 4))
        .chain(signature.positionals.iter().map(|p| p.dest.len() + 4))
        .max()
        .unwrap_or(4)
        .min(24);
    let mut out = format!("usage: {usage}\n\n");
    for line in help_lines(command.description(), width.max(11)) {
        out.push_str(&line);
        out.push('\n');
    }
    if !signature.positionals.is_empty() {
        out.push_str("\npositional arguments:\n");
        for positional in signature.positionals {
            help_entry_position(
                &mut out,
                positional.dest,
                positional.help,
                2,
                width,
                position,
            );
        }
    }
    for (group, entries) in sections {
        if entries.is_empty() {
            continue;
        }
        out.push('\n');
        out.push_str(group.unwrap_or("options"));
        out.push_str(":\n");
        for (label, help) in entries {
            help_entry_position(&mut out, &label, help, 2, width, position);
        }
    }
    out
}

/// Render one root schema at an explicit width, without reading process state.
fn root_help_at(width: usize, _profile: crate::PresentationProfile) -> String {
    let mut out = String::new();
    let mut usage = String::from("usage: kerykeion");
    // The parser also recognizes unsupported values to explain why they fail.
    let backend = "libephemeris";
    let options = [
        "[-h]".to_owned(),
        "[-V]".to_owned(),
        "[--traceback]".to_owned(),
        "[--warnings-as-errors]".to_owned(),
        format!("[--backend {backend}]"),
        "[--ephe-path EPHE_PATH]".to_owned(),
        "[--leb-file LEB_FILE]".to_owned(),
    ];
    let single = format!("usage: kerykeion {} <command> ...", options.join(" "));
    if single.len() <= width {
        usage = single;
    } else {
        let indent = if width >= 20 { 17 } else { 7 };
        if indent == 7 {
            out.push_str(&usage);
            out.push('\n');
            usage = " ".repeat(indent);
        }
        for token in options {
            let separator = usize::from(!usage.trim().is_empty());
            if usage.len() + separator + token.len() > width && !usage.trim().is_empty() {
                out.push_str(&usage);
                out.push('\n');
                usage = " ".repeat(indent);
            } else if !usage.trim().is_empty() {
                usage.push(' ');
            }
            usage.push_str(&token);
        }
        out.push_str(&usage);
        out.push('\n');
        usage = format!("{}<command>", " ".repeat(indent));
        if usage.len() + 4 > width {
            out.push_str(&usage);
            out.push('\n');
            usage = format!("{}...", " ".repeat(indent));
        } else {
            usage.push_str(" ...");
        }
    }
    out.push_str(&usage);
    out.push_str("\n\n");
    for line in help_lines(crate::call::cli::CLI_DESCRIPTION, width.max(11)) {
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("\npositional arguments:\n  <command>\n");
    for command in &CliCommand::ALL[..11] {
        help_entry(&mut out, command.leaf_name(), command.summary(), 4, width);
    }
    for group in [CommandGroup::Technique, CommandGroup::Sky] {
        help_entry(&mut out, group.name(), group.help(), 4, width);
    }
    for command in [CliCommand::Ephemeris, CliCommand::Transits] {
        help_entry(&mut out, command.leaf_name(), command.summary(), 4, width);
    }
    for group in [CommandGroup::Subject, CommandGroup::Info] {
        help_entry(&mut out, group.name(), group.help(), 4, width);
    }
    for command in [CliCommand::Status, CliCommand::Call] {
        help_entry(&mut out, command.leaf_name(), command.summary(), 4, width);
    }
    out.push_str("\noptions:\n");
    for (label, text) in [
        ("-h, --help", "show this help message and exit"),
        ("-V, --version", "Print the kerykeion-cli version and exit."),
        (
            "--traceback",
            "Show a full traceback on error (default: a one-line message).",
        ),
        (
            "--warnings-as-errors",
            "Exit 9 when any ephemeris warning or house fallback occurs.",
        ),
    ] {
        help_entry(&mut out, label, text, 2, width);
    }
    for option in crate::root_options::BACKEND_OPTIONS {
        let metavar = if option.name == "--backend" {
            backend.to_owned()
        } else {
            option
                .name
                .trim_start_matches("--")
                .replace('-', "_")
                .to_uppercase()
        };
        help_entry(
            &mut out,
            &format!("{} {metavar}", option.name),
            option.help,
            2,
            width,
        );
    }
    out
}

/// Group menu through the supported standalone presentation profile.
pub(super) fn group_help(group: CommandGroup) -> String {
    group_help_profile(group, crate::PresentationProfile::default())
}

/// Render one registry group using Source section/order/indentation metadata.
/// Current COLUMNS controls wrapping; only the help action is declared here.
pub(super) fn group_help_profile(
    group: CommandGroup,
    profile: crate::PresentationProfile,
) -> String {
    let width = env_columns();
    let commands: Vec<_> = CliCommand::ALL
        .into_iter()
        .filter(|command| command.group() == Some(group))
        .collect();
    let position = commands
        .iter()
        .map(|command| command.leaf_name().len() + 6)
        .max()
        .unwrap_or(14)
        .clamp(14, 24);
    let mut out = group_usage(group, profile, width);
    out.push('\n');
    for line in help_lines(group.help(), width.max(11)) {
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("\npositional arguments:\n  <command>\n");
    for command in commands {
        help_entry_position(
            &mut out,
            command.leaf_name(),
            command.summary(),
            4,
            width,
            position,
        );
    }
    out.push_str("\noptions:\n");
    help_entry_position(
        &mut out,
        "-h, --help",
        "show this help message and exit",
        2,
        width,
        position,
    );
    out
}

/// Format a group's compact usage with profile-specific subparser token width.
fn group_usage(group: CommandGroup, _profile: crate::PresentationProfile, width: usize) -> String {
    let prog = format!("kerykeion {}", group.name());
    let single = format!("usage: {prog} [-h] <command> ...");
    if single.len() <= width {
        return format!("{single}\n");
    }
    let indent = if 7 + prog.len() <= width.saturating_mul(3) / 4 {
        8 + prog.len()
    } else {
        7
    };
    let mut out = format!("usage: {prog}");
    if indent == 7 {
        out.push('\n');
        out.push_str(&" ".repeat(indent));
    } else {
        out.push(' ');
    }
    if indent == 7 && indent + "[-h] <command> ...".len() <= width {
        out.push_str("[-h] <command> ...\n");
        return out;
    }
    out.push_str("[-h]\n");
    out.push_str(&" ".repeat(indent));
    out.push_str("<command>");
    if indent + 13 > width {
        out.push('\n');
        out.push_str(&" ".repeat(indent));
        out.push_str("...");
    } else {
        out.push_str(" ...");
    }
    out.push('\n');
    out
}

/// Render one leaf-owned parser diagnostic from its existing compact usage.
/// The message is selected before command/backend work; positional metadata and
/// presentation stay identical to the shared help catalog.
pub(super) fn leaf_argument_error(
    command: CliCommand,
    message: &str,
    profile: crate::PresentationProfile,
) -> Outcome {
    let help = leaf_help(command, profile);
    let usage = help.split("\n\n").next().unwrap();
    Outcome {
        stdout: String::new(),
        stderr: format!("{usage}\n{}: error: {message}\n", command.invocation()),
        code: super::EXIT_USAGE,
    }
}

/// Report a group-owned option error with its current compact usage.
///
/// The supplied message is an already selected parser diagnostic; no command,
/// backend, file or profile work occurs. Layout follows the selected interpreter
/// presentation and current COLUMNS using the existing group usage primitive.
pub(super) fn group_argument_error(
    group: CommandGroup,
    message: &str,
    profile: crate::PresentationProfile,
) -> Outcome {
    Outcome {
        stdout: String::new(),
        stderr: format!(
            "{}kerykeion {}: error: {message}\n",
            group_usage(group, profile, env_columns()),
            group.name()
        ),
        code: super::EXIT_USAGE,
    }
}

/// Unknown subcommands fail as parser usage before backend or profile access.
pub(super) fn group_choice_error(
    group: CommandGroup,
    word: &str,
    profile: crate::PresentationProfile,
) -> Outcome {
    let choices = CliCommand::ALL
        .into_iter()
        .filter(|command| command.group() == Some(group))
        .map(CliCommand::leaf_name)
        .collect::<Vec<_>>()
        .join(", ");
    Outcome {
        stdout: String::new(),
        stderr: format!(
            "{}kerykeion {}: error: argument <command>: invalid choice: {} (choose from {choices})\n",
            group_usage(group, profile, env_columns()),
            group.name(),
            py_repr(word)
        ),
        code: super::EXIT_USAGE,
    }
}

/// `kerykeion natal --help`.
pub(super) fn natal_help() -> String {
    leaf_help(CliCommand::Natal, crate::PresentationProfile::default())
}

/// `kerykeion now --help`.
pub(super) fn now_help() -> String {
    leaf_help(CliCommand::Now, crate::PresentationProfile::default())
}

/// `kerykeion aspects --help`.
pub(super) fn aspects_help() -> String {
    leaf_help(CliCommand::Aspects, crate::PresentationProfile::default())
}

/// `kerykeion dominants --help`.
pub(super) fn dominants_help() -> String {
    leaf_help(CliCommand::Dominants, crate::PresentationProfile::default())
}

/// `kerykeion moon --help`.
pub(super) fn moon_help() -> String {
    leaf_help(CliCommand::Moon, crate::PresentationProfile::default())
}

/// `kerykeion relationship-score --help`.
pub(super) fn relationship_score_help() -> String {
    leaf_help(
        CliCommand::RelationshipScore,
        crate::PresentationProfile::default(),
    )
}

/// Parse `YYYY-MM-DD` with the `subject_resolver.parse_date` grammar:
/// optional `-` BCE year of up to five digits, month/day range-checked here
/// (calendar validity is the factory's job, like upstream).
pub(super) fn parse_date(value: &str) -> Result<(i32, u32, u32), String> {
    crate::call::cli_validation::parse_date(value).map_err(|error| match error {
        kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(message) => message,
        other => other.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::{leaf_help, natal_help, now_help};
    use crate::{CliCommand, PresentationProfile};

    #[test]
    fn shared_help_retains_source_location_options_and_descriptions() {
        for help in [
            natal_help(),
            now_help(),
            leaf_help(CliCommand::Transit, PresentationProfile::default()),
            leaf_help(CliCommand::ReturnChart, PresentationProfile::default()),
        ] {
            assert!(help.starts_with("usage: kerykeion"));
            assert!(help.contains("--lat LAT"));
            assert!(help.contains("--lng LNG"));
            assert!(help.contains("GeoNames"));
        }
    }
}
