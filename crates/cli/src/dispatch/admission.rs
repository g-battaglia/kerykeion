//! Syntax admission without backend configuration, store lookup or execution.
//!
//! Root, group and leaf parsers keep their original precedence. An early outcome
//! may be help/version or a refusal; only a fully parsed invocation is admitted.

use crate::{
    CliRoute, CommandGroup, GlobalFlags, InfoFlags, Outcome, PresentationProfile, route_segments,
    strip_global_flags, version_line,
};

/// Parsed command arguments, including the original top-level routing decision.
/// Group handlers still receive their leaf name as the first argument.
pub(super) struct CommandArguments {
    pub(super) argv: Vec<String>,
    pub(super) route: CliRoute,
    pub(super) globals: GlobalFlags,
    pub(super) info_flags: Option<InfoFlags>,
}

/// Syntax admitted for execution; backend inputs are still inert.
pub(super) struct AdmittedInvocation {
    pub(super) command: CommandArguments,
    pub(super) backend_options: crate::root_options::BackendOptions,
}

/// Parse once, returning early presentation outcomes without acquiring services.
/// Extras retain root-before-group-before-leaf order. The `Err` arm deliberately
/// includes successful parser actions so callers retain parser-write provenance.
pub(super) fn parse(
    argv: &[String],
    profile: PresentationProfile,
) -> Result<AdmittedInvocation, Outcome> {
    let RootPrefix {
        argv: root_argv,
        extras: mut root_extras,
        end_marker,
        backend_options,
    } = root_prefix(argv, profile)?;
    let (globals, mut argv) = match strip_global_flags(&root_argv) {
        Ok(parsed) => parsed,
        Err(mut outcome) => {
            let help = crate::help::root_help_profile(profile);
            let usage = help.split("\n\n").next().unwrap();
            outcome.stderr = format!("{usage}\n{}", outcome.stderr);
            return Err(outcome);
        }
    };
    let mut group_extra_storage = Vec::new();
    if let Ok(CliRoute::GroupHelp(group)) = route_segments(argv[..argv.len().min(1)].iter()) {
        let (group_argv, extras) = group_prefix(group, &argv[1..], profile)?;
        group_extra_storage = extras;
        let mut selected = vec![argv[0].clone()];
        selected.extend(group_argv);
        argv = selected;
    }
    root_extras.extend(group_extra_storage.iter().map(String::as_str));
    if end_marker && !argv.is_empty() && route_segments(argv[..1].iter()).is_err() {
        return Err(crate::help::root_choice_error(&argv[0], profile));
    }
    if argv.is_empty() {
        if !root_extras.is_empty() {
            return Err(crate::help::root_extra_error(&root_extras, profile));
        }
        return Err(Outcome::ok(
            crate::help::root_help_profile(profile),
            String::new(),
        ));
    }
    if argv[0] == "-h" || argv[0] == "--help" {
        return Err(Outcome::ok(
            crate::help::root_help_profile(profile),
            String::new(),
        ));
    }
    if argv[0] == "-V" || argv[0] == "--version" {
        return Err(Outcome::ok(version_line(), String::new()));
    }
    let route = match route_segments(argv[0..1].iter()) {
        Ok(route) => route,
        Err(_) => return Err(crate::help::root_choice_error(&argv[0], profile)),
    };
    if let CliRoute::GroupHelp(group) = route {
        if argv.len() == 1 {
            if !root_extras.is_empty() {
                return Err(crate::help::root_extra_error(&root_extras, profile));
            }
            return Err(Outcome::ok(
                crate::help::group_help_profile(group, profile),
                String::new(),
            ));
        }
        if route_segments(argv[..2].iter()).is_err() {
            return Err(crate::help::group_choice_error(group, &argv[1], profile));
        }
    }
    let segments = if matches!(route, CliRoute::GroupHelp(_)) {
        2
    } else {
        1
    };
    let info_flags = if argv[0] == CommandGroup::Info.name() && argv.len() > 1 {
        Some(crate::cmd_info::collect_info_flags_with_extras(
            &argv[1],
            &argv[2..],
            profile,
            &root_extras,
        )?)
    } else {
        if let Ok(CliRoute::Command(command)) = route_segments(argv[..segments].iter()) {
            let rest =
                crate::leaf_arguments::collect(command, &argv[segments..], &root_extras, profile)?;
            argv = argv[..segments]
                .iter()
                .cloned()
                .chain(rest)
                .collect::<Vec<_>>();
        }
        None
    };
    Ok(AdmittedInvocation {
        command: CommandArguments {
            argv,
            route,
            globals,
            info_flags,
        },
        backend_options,
    })
}

/// Scan a group's options before its required command choice.
///
/// Unknown options retain root-extra order without consuming the next positional
/// leaf. Help actions and explicit-value errors use the group's usage before any
/// backend work. A consumed end marker makes its next token a literal choice;
/// arguments after that choice belong to the leaf's independent parser.
fn group_prefix(
    group: CommandGroup,
    args: &[String],
    profile: PresentationProfile,
) -> Result<(Vec<String>, Vec<String>), Outcome> {
    let mut extras = Vec::new();
    for (index, token) in args.iter().enumerate() {
        if token == "--" {
            if index + 1 == args.len() {
                extras.push(token.clone());
                return Ok((Vec::new(), extras));
            }
            return Ok((args[index + 1..].to_vec(), extras));
        }
        if root_action(token).is_some_and(|(action, _)| action == "--help") {
            if let Some((_, value)) = token.split_once('=') {
                return Err(crate::help::group_argument_error(
                    group,
                    &format!(
                        "argument -h/--help: ignored explicit argument {}",
                        crate::help::py_repr(value)
                    ),
                    profile,
                ));
            }
            return Err(Outcome::ok(
                crate::help::group_help_profile(group, profile),
                String::new(),
            ));
        }
        if root_optional(token, profile) {
            extras.push(token.clone());
        } else {
            return Ok((args[index..].to_vec(), extras));
        }
    }
    Ok((Vec::new(), extras))
}

/// Root scan result retaining borrowed extras and owned command arguments.
/// Backend inputs remain inert until parsing admits the command handler.
struct RootPrefix<'a> {
    argv: Vec<String>,
    extras: Vec<&'a str>,
    end_marker: bool,
    backend_options: crate::root_options::BackendOptions,
}

/// Separate root extras while retaining actions and the command's argv intact.
/// Unknown options do not consume a positional command. A lone hyphen and the
/// selected profile's negative numbers remain positional choices. The end marker
/// is consumed only when followed by a command; earlier extras retain their order.
/// Help/version actions stop root scanning; explicit values return usage errors.
/// No command is executed here.
fn root_prefix(argv: &[String], profile: PresentationProfile) -> Result<RootPrefix<'_>, Outcome> {
    let mut retained = Vec::new();
    let mut extras = Vec::new();
    let mut index = 0;
    let mut end_marker = false;
    let mut backend_options = crate::root_options::BackendOptions::default();
    while index < argv.len() {
        let token = &argv[index];
        if token == "--" {
            if index + 1 == argv.len() {
                extras.push(token.as_str());
            } else {
                retained.extend_from_slice(&argv[index + 1..]);
                end_marker = true;
            }
            break;
        }
        if let Some((action, label)) = root_action(token) {
            if let Some((_, value)) = token.split_once('=') {
                return Err(crate::help::root_parser_error(
                    &format!(
                        "argument {label}: ignored explicit argument {}",
                        crate::help::py_repr(value)
                    ),
                    profile,
                ));
            }
            retained.push(action.to_owned());
            retained.extend_from_slice(&argv[index + 1..]);
            break;
        }
        if let Some(name) = crate::root_options::BackendOptions::name(token) {
            backend_options.take(argv, &mut index, name, profile)?;
        } else if crate::cmd_charts::root_switch_name(token).is_some() {
            retained.push(token.clone());
            if token.contains('=') {
                break;
            }
        } else if root_optional(token, profile) {
            extras.push(token.as_str());
        } else {
            retained.extend_from_slice(&argv[index..]);
            break;
        }
        index += 1;
    }
    Ok(RootPrefix {
        argv: retained,
        extras,
        end_marker,
        backend_options,
    })
}

/// Recognize root help/version actions and their unique long abbreviations.
/// Combined option labels preserve explicit-value diagnostics.
fn root_action(token: &str) -> Option<(&'static str, &'static str)> {
    let name = token.split_once('=').map_or(token, |(name, _)| name);
    if name == "-h" || (name.starts_with("--") && name.len() > 2 && "--help".starts_with(name)) {
        Some(("--help", "-h/--help"))
    } else if name == "-V"
        || (name.starts_with("--") && name.len() > 2 && "--version".starts_with(name))
    {
        Some(("--version", "-V/--version"))
    } else {
        None
    }
}

/// Recognize option-shaped root tokens, excluding argparse negative numbers.
/// Python3.12/3.13 use Unicode decimal digits with a required fractional tail;
/// Python3.14 accepts the shared float grammar, including exponents and specials.
/// Crate visibility permits the existing dispatch facade re-export; the module
/// itself stays private, keeping callers on their original compatibility path.
pub(crate) fn root_optional(token: &str, _profile: PresentationProfile) -> bool {
    let Some(number) = token.strip_prefix('-') else {
        return false;
    };
    if number.is_empty() {
        return false;
    }
    if token.contains(' ') {
        return false;
    }
    let integer = |word: &str| {
        !word.is_empty()
            && !word.contains('_')
            && !word.starts_with(['+', '-'])
            && !word.chars().any(char::is_whitespace)
            && matches!(
                crate::call::cli_introspect::parse_integer_checked(word),
                Ok(_) | Err(crate::call::cli_introspect::IntegerParseError::Capacity)
            )
    };
    let negative = match number.split_once('.') {
        Some((whole, fraction)) => (whole.is_empty() || integer(whole)) && integer(fraction),
        None => integer(number),
    };
    !negative
}
