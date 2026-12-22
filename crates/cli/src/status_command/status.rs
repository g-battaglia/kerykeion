//! Collect deployment diagnostics, run optional checks and render the selected report.

mod checks;
mod collection;
mod presentation;
mod report;
mod services;

pub(crate) use services::NativeServices;
use services::{Services, core_class};

use crate::{KerykeionError, Outcome};
#[cfg(test)]
use serde_json::Value as Json;

/// The selected output, before optional wrapping and delivery to stdout.
pub(crate) enum Payload<'a> {
    /// A complete text report, including any requested check summaries.
    Text(String),
    /// A borrowed snapshot whose field order survives envelope serialization.
    Json(report::Report<'a>),
}

/// A failed probe may be shown in the report; a failed emission must propagate.
#[derive(Debug)]
enum Error {
    /// An error from a Core service or format selection.
    Core(KerykeionError),
    /// The public diagnostic class and message of a failing primitive.
    Primitive(&'static str, String),
    /// An already classified CLI failure, not a report field.
    Output(Outcome),
}

impl From<KerykeionError> for Error {
    /// Keep the original error until its use as a field or an exit is known.
    fn from(error: KerykeionError) -> Self {
        Self::Core(error)
    }
}

impl Error {
    /// Apply the CLI error policy once, preserving any pre-existing outcome.
    fn into_outcome(self, traceback: bool) -> Outcome {
        match self {
            Self::Core(error) => crate::fail_with(&error, traceback),
            Self::Primitive(_, message) => {
                crate::fail_with(&KerykeionError::InvalidConfiguration(message), traceback)
            }
            Self::Output(outcome) => outcome,
        }
    }

    /// Describe a failed probe without swallowing an output failure.
    fn diagnostic(self) -> Result<(&'static str, String)> {
        match self {
            Self::Core(error) => Ok((core_class(&error), error.to_string())),
            Self::Primitive(class, message) => Ok((class, message)),
            output @ Self::Output(_) => Err(output),
        }
    }
}

/// Probe and report failures before selecting a CLI exit code.
type Result<T> = std::result::Result<T, Error>;

/// Environment variables exposed by both status formats, in display order.
const KNOWN_ENV: [&str; 7] = [
    "KERYKEION_BACKEND",
    "KERYKEION_LEB_MODE",
    "KERYKEION_EPHE_PATH",
    "LIBEPHEMERIS_MODE",
    "LIBEPHEMERIS_DATA_DIR",
    "LIBEPHEMERIS_LEB",
    "LIBEPHEMERIS_PRECISION",
];

/// Probe once and emit the selected view before applying any failed-check exit.
fn run_with_services(
    format: Option<&str>,
    check: bool,
    resolve: &dyn Fn(Option<&str>) -> std::result::Result<String, KerykeionError>,
    services: &dyn Services,
    emit: &dyn Fn(Payload<'_>) -> Outcome,
    traceback: bool,
) -> Outcome {
    let run = || -> Result<Outcome> {
        let format = resolve(format)?;
        let state = collection::gather(services)?;
        let checks = if check {
            Some(checks::run(services, &state)?)
        } else {
            None
        };
        let failures = checks.as_deref().map_or(0, checks::failed_count);
        let payload = match format.as_str() {
            "text" => {
                let mut text = presentation::status(&state);
                if let Some(checks) = &checks {
                    text.push_str(&presentation::checks(checks, failures));
                }
                Payload::Text(text)
            }
            "json" => Payload::Json(report::Report {
                state: &state,
                checks: checks.as_deref(),
                ok: failures == 0,
            }),
            _ => {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "status renders text or json, not {}",
                    crate::help::py_repr(&format)
                ))
                .into());
            }
        };
        let mut outcome = emit(payload);
        if outcome.code == 0 && failures != 0 {
            outcome.code = crate::EXIT_EPHEMERIS;
        }
        Ok(outcome)
    };
    run().unwrap_or_else(|error| error.into_outcome(traceback))
}

/// Resolve the output format before collecting system facts. An install-check
/// failure changes the exit code only after successful output delivery.
pub(crate) fn run(
    format: Option<&str>,
    check: bool,
    resolve: &dyn Fn(Option<&str>) -> std::result::Result<String, KerykeionError>,
    services: &NativeServices<'_>,
    emit: &dyn Fn(Payload<'_>) -> Outcome,
    traceback: bool,
) -> Outcome {
    run_with_services(format, check, resolve, services, emit, traceback)
}

/// Render a synthetic status snapshot without opening a native backend.
#[cfg(test)]
pub(crate) fn format_state(state: Json) -> std::result::Result<String, String> {
    state
        .as_object()
        .map(presentation::status)
        .ok_or_else(|| "invalid diagnostic fixture".into())
}

/// Project a supplied inventory through the production readiness logic.
#[cfg(test)]
pub(crate) fn inventory_state(
    inventory: kerykeion_core::backend::diagnostics::LebInventory,
) -> Json {
    collection::inventory_details(inventory).expect("valid diagnostic inventory fixture")
}

/// Exercise check decisions with deterministic store and sample services.
#[cfg(test)]
pub(crate) fn checks_state(state: Json) -> Json {
    let state = state.as_object().expect("diagnostic fixture has a mapping");
    let checks =
        checks::run(&services::Fixture::new(), state).expect("valid diagnostic checks fixture");
    serde_json::json!(checks)
}

#[cfg(test)]
mod tests {
    //! Ensure probe failures stay visible without masking output errors.
    use super::*;

    /// A present null inventory error is not equivalent to an absent error.
    #[test]
    fn collection_present_null_error_and_unknown_backend_keep_source_failures() {
        let rows = checks_state(
            serde_json::json!({"backend":"unknown","ephemeris":{"error":null},"env":{}}),
        );
        let rows = rows.as_array().expect("native shared check rows");
        assert_eq!(
            rows[0],
            serde_json::json!({"check":"backend","status":"fail","detail":"active backend: unknown"})
        );
        assert_eq!(
            rows[1],
            serde_json::json!({"check":"ephemeris data","status":"fail","detail":"inventory error: None"})
        );
        assert_eq!(
            rows.last().expect("sample row"),
            &serde_json::json!({"check":"sample calculation","status":"pass","detail":"2000-01-01 natal: Sun in Cap"})
        );
    }

    /// Keep a failed probe, explicit nulls and additional diagnostics in partial reports.
    #[test]
    fn json_preserves_partial_diagnostics_without_unrequested_checks() {
        let state = serde_json::json!({
            "backend": "libephemeris",
            "ephemeris": {"_error": "OSError: unavailable"},
            "env": {"KERYKEION_BACKEND": null, "_cwd_env_present": true},
            "extra": {"reason": "not ready"},
        });
        let report = report::Report {
            state: state.as_object().expect("fixture is an object"),
            checks: None,
            ok: true,
        };
        assert_eq!(serde_json::to_value(report).expect("valid report"), state);
    }

    /// File detail keeps its two public fields first and reports failed checks before exit 6.
    #[test]
    fn checked_swiss_json_preserves_requested_and_effective_sources() {
        let mut services = services::Fixture::new();
        services.fail_sample = true;
        let emit = |payload: Payload<'_>| {
            let Payload::Json(report) = payload else {
                panic!("expected a JSON report");
            };
            Outcome::ok(
                serde_json::to_string(&report).expect("valid report"),
                String::new(),
            )
        };
        let output = run_with_services(None, true, &|_| Ok("json".into()), &services, &emit, false);
        assert_eq!(output.code, crate::EXIT_EPHEMERIS);
        assert!(
            output
                .stdout
                .contains(r#""ephemeris":{"data_path":null,"se1_count":0,"engine":"swiss""#)
        );
        let state: Json = serde_json::from_str(&output.stdout).expect("valid report");
        assert_eq!(state["ephemeris"]["source"], "other");
        assert_eq!(state["ephemeris"]["requested_source"], "analytical");
        assert_eq!(state["ok"], false);
        assert!(
            state["checks"]
                .as_array()
                .expect("check rows")
                .iter()
                .any(|row| row["status"] == "fail")
        );
    }

    /// Check and output side effects must occur in the same order on failure.
    #[test]
    fn render_collects_before_refusal_and_emits_before_failed_exit() {
        let mut services = services::Fixture::new();
        services.fail_sample = true;
        let events = &services.events;
        let emit = |payload: Payload<'_>| {
            events.borrow_mut().push("emit");
            let Payload::Text(text) = payload else {
                panic!("expected a text report");
            };
            Outcome::ok(text, String::new())
        };
        let resolve = |value: Option<&str>| {
            events.borrow_mut().push("resolve");
            Ok(value.expect("explicit format").into())
        };
        let output = run_with_services(Some("text"), true, &resolve, &services, &emit, false);
        assert_eq!(output.code, 6);
        assert!(output.stdout.contains("Python:   unknown (unknown) on "));
        assert!(output.stdout.ends_with("1 check(s) failed.\n"));
        assert_eq!(*events.borrow(), ["resolve", "gather", "checks", "emit"]);
        events.borrow_mut().clear();
        let output = run_with_services(Some("xml"), true, &resolve, &services, &emit, false);
        assert_eq!(output.code, 4);
        assert!(output.stdout.is_empty());
        assert!(
            output
                .stderr
                .contains("status renders text or json, not 'xml'")
        );
        assert_eq!(*events.borrow(), ["resolve", "gather", "checks"]);
    }
}
