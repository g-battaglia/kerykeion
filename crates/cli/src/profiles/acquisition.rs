//! Invocation-local stored-profile acquisition and ordered diagnostic ownership.
//!
//! Preparation transfers its diagnostics before invoking a caller's executor;
//! nested command packets and synchronous warning writers retain their lifetimes.

use kerykeion_core::subjects::subject::HostSubjectError;

use super::host::{
    HostProfileContext, host_profile_failure, recipe_to_birth_data_host_with_warning_output,
};
use super::storage::{read_profile_text, resolve_profile_path};
use crate::{BirthData, CliBackend, Outcome, Path, Subject, check_stored_subject_spec, fail_with};

/// Ordered host and calculation diagnostics owned by one command invocation.
///
/// Each profile prepares and calculates with its existing host context. Native
/// command stages can also deliver already formatted diagnostic lines here;
/// buffered lines survive later model/body/format/output failures. No
/// borrow spans file, environment, clock, location, backend or caller callbacks.
/// The command's outer owner consumes the packet once through
/// [`with_stored_profiles_and_output`]; nested commands own independent packets.
#[derive(Default)]
pub(crate) struct StoredProfiles<'output> {
    /// Current invocation writer, borrowed only while this command is running.
    warning_output: Option<&'output dyn crate::warning_output::WarningOutput>,
    diagnostics: std::cell::RefCell<HostProfileContext>,
}

impl<'output> StoredProfiles<'output> {
    /// Borrow the current synchronous output without reading configuration or
    /// retaining it in a source session; callers release it at command return.
    pub(crate) fn warning_output(
        &self,
    ) -> Option<&'output dyn crate::warning_output::WarningOutput> {
        self.warning_output
    }

    /// Deliver one complete diagnostic line through the invocation's own sink.
    ///
    /// `line` excludes its trailing newline. With no live writer it is retained
    /// for the final outcome, including failure. A live writer first consumes
    /// earlier buffered host diagnostics, then this line, without holding a
    /// collector borrow across callbacks. Failed writes propagate immediately;
    /// no partially written line is replayed by the outcome formatter.
    pub(crate) fn diagnostic(&self, line: &str) -> kerykeion_core::Result<()> {
        if let Some(output) = self.warning_output {
            let earlier = std::mem::take(&mut self.diagnostics.borrow_mut().diagnostics);
            for message in earlier {
                output.emit(&format!("{message}\n"))?;
            }
            output.emit(&format!("{line}\n"))
        } else {
            self.diagnostics
                .borrow_mut()
                .diagnostics
                .push(line.to_owned());
            Ok(())
        }
    }

    /// Move already observed host lines into this invocation before execution.
    ///
    /// This performs no lookup or output callback. The next synchronous event
    /// flushes earlier lines first; final outcome delivery retains them if no
    /// later event occurs. Removing them from the context prevents replay.
    pub(crate) fn retain_host_diagnostics(&self, context: &mut HostProfileContext) {
        self.diagnostics
            .borrow_mut()
            .diagnostics
            .append(&mut context.diagnostics);
    }

    /// Forward transit warnings with the standalone CLI's root-logger format.
    /// Informational refinement notices remain below its default warning level;
    /// no process-global logger is installed or reconfigured by this adapter.
    pub(crate) fn transit_log(
        &self,
        level: kerykeion_core::techniques::transits::TransitLogLevel,
        message: &str,
    ) -> kerykeion_core::Result<()> {
        match level {
            kerykeion_core::techniques::transits::TransitLogLevel::Warning => {
                self.diagnostic(&format!("WARNING:root:{message}"))
            }
            kerykeion_core::techniques::transits::TransitLogLevel::Info => Ok(()),
        }
    }

    /// Read and prepare one stored recipe, then invoke its existing executor.
    ///
    /// Missing spec/path/UTF-8/schema errors retain the old order and outcome.
    /// Host preparation happens once, after profile parsing, and its diagnostics
    /// survive both preparation and calculation errors. The callback consumes
    /// no profile/context ownership and runs without a collector borrow.
    pub(super) fn cast_using<T>(
        &self,
        dir: &Path,
        spec: Option<&str>,
        cmd: &str,
        flag: &str,
        traceback: bool,
        calculate: impl FnOnce(&HostProfileContext, &BirthData) -> Result<T, HostSubjectError>,
    ) -> Result<T, Outcome> {
        check_stored_subject_spec(spec, cmd, flag).map_err(|error| fail_with(&error, traceback))?;
        let spec = spec.unwrap_or_default();
        let path = resolve_profile_path(dir, spec).map_err(|error| fail_with(&error, traceback))?;
        let text = read_profile_text(&path).map_err(|error| fail_with(&error, traceback))?;
        let mut profile =
            crate::profile_schema::parse(&text).map_err(|error| fail_with(&error, traceback))?;
        let mut context = HostProfileContext::default();
        let prepared = recipe_to_birth_data_host_with_warning_output(
            spec,
            &mut profile.input,
            None,
            false,
            &mut context,
            self.warning_output,
        );
        // Preparation observed these lines before the executor (which can reenter
        // another command/profile). Transfer them now, releasing the borrow before
        // that callback, so nested effects cannot reverse their original order.
        self.retain_host_diagnostics(&mut context);
        let data = prepared.map_err(|error| error.into_outcome(traceback))?;
        calculate(&context, &data).map_err(|error| host_profile_failure(error, traceback))
    }

    /// Consume this command's diagnostic owner at its existing outcome boundary.
    /// Existing stdout, exit role and later warning/error bytes remain unchanged;
    /// acquired-profile lines precede later model/body/render/delivery effects.
    fn finish(self, outcome: Outcome) -> Outcome {
        self.diagnostics.into_inner().forward(outcome)
    }
}

/// Run one command with ordered profile diagnostics and an optional warning writer.
///
/// The supplied operation owns every admission/acquisition/output stage. The
/// packet performs no lookup and is consumed exactly once after that operation,
/// including an early error. It owns only diagnostics and a synchronous writer
/// reference; preparation, lookup, nested callbacks and output run without a
/// packet borrow. Nested commands retain independent packets, and neither the
/// writer nor its encoder is stored in a cache session, model or invocation TLS.
pub(crate) fn with_stored_profiles_and_output<'output>(
    warning_output: Option<&'output dyn crate::warning_output::WarningOutput>,
    operation: impl FnOnce(&StoredProfiles<'output>) -> Outcome,
) -> Outcome {
    let profiles = StoredProfiles {
        warning_output,
        ..Default::default()
    };
    let outcome = operation(&profiles);
    profiles.finish(outcome)
}

/// Cast the stored subject a command names with `-s`/`-S`.
///
/// Mirrors `_stored_subject` through the same read-only profile/name/UTF-8/schema
/// owners. One invocation-local host context prepares eligible civil/current/ISO
/// recipes and executes their already-selected offset or civil paths; ISO success
/// retains the existing round-trip guard. Other recipes keep their resolver.
/// The explicit command packet forwards observed diagnostics once even if a
/// later profile, model, body, format or write fails. No profile/location is
/// resolved twice, and no model or public command API gains transient fields.
pub(crate) fn cast_stored_subject(
    profiles: &StoredProfiles<'_>,
    backend: &CliBackend,
    dir: &Path,
    spec: Option<&str>,
    cmd: &str,
    flag: &str,
    traceback: bool,
) -> Result<Subject, Outcome> {
    profiles.cast_using(dir, spec, cmd, flag, traceback, |context, data| {
        // Construct the same transport only after recipe preparation. Offline
        // inputs never invoke it; recipe/environment credentials keep their owner.
        let transport = context.source_transport(data);
        transport.with_warning_output(profiles.warning_output(), |transport| {
            context.calculate_with_diagnostics(backend, data, transport, &mut |message| {
                profiles.diagnostic(message)
            })
        })
    })
}

#[cfg(test)]
mod diagnostic_tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn buffered_diagnostics_survive_a_later_command_error() {
        let output = with_stored_profiles_and_output(None, |profiles| {
            profiles.diagnostic("first").unwrap();
            profiles.diagnostic("second").unwrap();
            Outcome::fail("later failure", 4)
        });
        assert!(output.stderr.starts_with("first\nsecond\n"));
        assert!(output.stderr.contains("later failure"));
        assert_eq!(output.code, 4);
    }

    #[test]
    fn live_writer_flushes_earlier_lines_once_without_holding_a_borrow() {
        let lines = RefCell::new(Vec::new());
        let writer = |line: &str| {
            lines.borrow_mut().push(line.to_owned());
            Ok(())
        };
        let profiles = StoredProfiles {
            warning_output: Some(&writer),
            ..Default::default()
        };
        profiles
            .diagnostics
            .borrow_mut()
            .diagnostics
            .push("host".into());
        profiles.diagnostic("calculation").unwrap();
        profiles.diagnostic("later").unwrap();
        let output = profiles.finish(Outcome::ok("body".into(), String::new()));
        assert_eq!(*lines.borrow(), ["host\n", "calculation\n", "later\n"]);
        assert!(output.stderr.is_empty());
        assert_eq!(output.stdout, "body");
    }

    #[test]
    fn failed_live_write_is_not_buffered_for_replay() {
        let count = std::cell::Cell::new(0);
        let writer = |_: &str| {
            count.set(count.get() + 1);
            Err(kerykeion_core::KerykeionError::ApplicationError(
                "owned sink failure".into(),
            ))
        };
        let profiles = StoredProfiles {
            warning_output: Some(&writer),
            ..Default::default()
        };
        assert!(profiles.diagnostic("warning").is_err());
        let output = profiles.finish(Outcome::ok(String::new(), String::new()));
        assert_eq!(count.get(), 1);
        assert!(output.stderr.is_empty());
    }
}
