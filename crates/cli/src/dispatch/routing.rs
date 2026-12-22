//! Execute admitted command arguments inside the selected backend configuration.
//!
//! This layer selects existing handlers; it does not parse flags, select a second
//! engine or discover shared services. Store lookup remains at each original
//! command boundary, while group handlers keep ownership of their own lookups.

use std::path::Path;

use super::{admission::CommandArguments, resolve_store};
use crate::warning_output::WarningOutput;
use crate::{
    CliCommand, CliRoute, CommandGroup, EXIT_INVALID_INPUT, GlobalFlags, Outcome,
    PresentationProfile,
};

/// Buffered handler for commands whose store resolves before their own admission.
type StoredHandler = fn(&[String], &Path, bool, Option<&str>, GlobalFlags) -> Outcome;

/// The same stored-command entry with its synchronous warning destination.
type LiveStoredHandler =
    fn(&[String], &Path, bool, Option<&str>, GlobalFlags, Option<&dyn WarningOutput>) -> Outcome;

/// Borrowed inputs shared only by the stored chart, analysis and transit routes.
/// Constructing this packet reads no store, backend or file. Group commands,
/// inline subjects and subject-free series retain their different boundaries.
struct StoredInvocation<'a> {
    args: &'a [String],
    stdout_is_tty: bool,
    env_format: Option<&'a str>,
    globals: GlobalFlags,
    store_override: Option<&'a Path>,
    warning_output: Option<&'a dyn WarningOutput>,
}

impl StoredInvocation<'_> {
    /// Resolve the store at the selected route, then invoke exactly one handler.
    /// Store errors precede handler admission and neither warning path runs on
    /// failure. The live writer is borrowed only for the selected invocation.
    fn run(&self, buffered: StoredHandler, live: LiveStoredHandler) -> Outcome {
        let store = match resolve_store(self.store_override, self.globals.traceback) {
            Ok(store) => store,
            Err(outcome) => return outcome,
        };
        match self.warning_output {
            Some(output) => live(
                self.args,
                &store,
                self.stdout_is_tty,
                self.env_format,
                self.globals,
                Some(output),
            ),
            None => buffered(
                self.args,
                &store,
                self.stdout_is_tty,
                self.env_format,
                self.globals,
            ),
        }
    }
}

#[cfg(test)]
mod tests;

/// Route an admitted invocation without repeating syntax or settings reads.
/// Ordinary calls retain their existing wrappers; live-output calls retain their
/// warning-aware handlers. The writer is borrowed only for this execution, never
/// stored in a shared context or substituted with the configuration capture.
pub(super) fn execute(
    command: CommandArguments,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    store_override: Option<&Path>,
    profile: PresentationProfile,
    warning_output: Option<&dyn WarningOutput>,
) -> Outcome {
    let CommandArguments {
        argv,
        route,
        globals,
        info_flags,
    } = command;
    let args = &argv[1..];

    // Keep group dispatch ahead of the top-level route match. The retained route
    // names the group, not the leaf, and its handler still receives that leaf.
    if argv[0] == CommandGroup::Technique.name() {
        return match warning_output {
            Some(output) => crate::cmd_techniques::run_technique_with_warning_output(
                args,
                stdout_is_tty,
                env_format,
                globals,
                store_override,
                Some(output),
            ),
            None => crate::run_technique(args, stdout_is_tty, env_format, globals, store_override),
        };
    }
    if argv[0] == CommandGroup::Info.name() {
        return crate::run_info(
            args,
            stdout_is_tty,
            env_format,
            globals,
            profile,
            info_flags,
        );
    }
    if argv[0] == CommandGroup::Sky.name() {
        return match warning_output {
            Some(output) => crate::cmd_info::run_sky_with_warning_output(
                args,
                stdout_is_tty,
                env_format,
                globals,
                store_override,
                Some(output),
            ),
            None => crate::run_sky(args, stdout_is_tty, env_format, globals, store_override),
        };
    }
    if argv[0] == CommandGroup::Subject.name() {
        return match warning_output {
            Some(output) => crate::cmd_subject::run_subject_with_warning_output(
                args,
                stdout_is_tty,
                env_format,
                globals,
                store_override,
                Some(output),
            ),
            None => crate::run_subject(args, stdout_is_tty, env_format, globals, store_override),
        };
    }
    let stored = StoredInvocation {
        args,
        stdout_is_tty,
        env_format,
        globals,
        store_override,
        warning_output,
    };
    match route {
        CliRoute::RootHelp => Outcome::ok(crate::help::root_help_profile(profile), String::new()),
        CliRoute::GroupHelp(group) => Outcome::ok(crate::help::group_help(group), String::new()),
        CliRoute::Command(CliCommand::Natal) => match warning_output {
            Some(output) => crate::cmd_subject::run_natal_with_warning_output(
                args,
                stdout_is_tty,
                env_format,
                globals,
                store_override,
                Some(output),
            ),
            None => crate::run_natal(args, stdout_is_tty, env_format, globals, store_override),
        },
        CliRoute::Command(CliCommand::Now) => match warning_output {
            Some(output) => crate::cmd_subject::run_now_with_warning_output(
                args,
                stdout_is_tty,
                env_format,
                globals,
                Some(output),
            ),
            None => crate::run_now(args, stdout_is_tty, env_format, globals),
        },
        CliRoute::Command(CliCommand::Synastry) => stored.run(
            crate::run_chart_synastry,
            crate::cmd_charts::run_chart_synastry_with_warning_output,
        ),
        CliRoute::Command(CliCommand::Transit) => stored.run(
            crate::run_chart_transit,
            crate::cmd_charts::run_chart_transit_with_warning_output,
        ),
        CliRoute::Command(CliCommand::Composite) => stored.run(
            crate::run_chart_composite,
            crate::cmd_charts::run_chart_composite_with_warning_output,
        ),
        CliRoute::Command(CliCommand::ReturnChart) => stored.run(
            crate::run_chart_return,
            crate::cmd_charts::run_chart_return_with_warning_output,
        ),
        CliRoute::Command(CliCommand::Progression) => stored.run(
            crate::run_chart_progression,
            crate::cmd_charts::run_chart_progression_with_warning_output,
        ),
        CliRoute::Command(CliCommand::Aspects) => stored.run(
            crate::run_aspects,
            crate::cmd_analysis::run_aspects_with_warning_output,
        ),
        CliRoute::Command(CliCommand::Dominants) => stored.run(
            crate::run_dominants,
            crate::cmd_analysis::run_dominants_with_warning_output,
        ),
        CliRoute::Command(CliCommand::Moon) => stored.run(
            crate::run_moon,
            crate::cmd_analysis::run_moon_with_warning_output,
        ),
        CliRoute::Command(CliCommand::RelationshipScore) => stored.run(
            crate::run_relationship_score,
            crate::cmd_analysis::run_relationship_score_with_warning_output,
        ),
        CliRoute::Command(CliCommand::Ephemeris) => match warning_output {
            Some(output) => crate::cmd_series::run_series_ephemeris_with_warning_output(
                args,
                stdout_is_tty,
                env_format,
                globals,
                Some(output),
            ),
            None => crate::run_series_ephemeris(args, stdout_is_tty, env_format, globals),
        },
        CliRoute::Command(CliCommand::Transits) => stored.run(
            crate::run_series_transits,
            crate::cmd_series::run_series_transits_with_warning_output,
        ),
        CliRoute::Command(CliCommand::Status) => {
            crate::run_status(args, stdout_is_tty, env_format, globals, store_override)
        }
        CliRoute::Command(CliCommand::Call) => match warning_output {
            Some(output) => crate::call_support::run_call_with_warning_output(
                args,
                stdout_is_tty,
                env_format,
                globals,
                store_override,
                Some(output),
            ),
            None => crate::run_call(args, stdout_is_tty, env_format, globals, store_override),
        },
        CliRoute::Command(other) => Outcome::fail(
            &format!(
                "`{}` is not wired yet: natal, now, the five chart commands, the analysis commands, `technique`, `info`, `sky`, `subject`, `status`, `call` and the series commands run; the {} handler lands with a later slice.",
                other.invocation(),
                other.leaf_name()
            ),
            EXIT_INVALID_INPUT,
        ),
    }
}
