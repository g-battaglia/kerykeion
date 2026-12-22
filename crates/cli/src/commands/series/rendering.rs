//! Selected presentation of actual computed series models, without eager views.
//!
//! Typed JSON output, existing list text, context XML and refusal owners are
//! selected lazily. No sampling, report fallback adaptation or encoder lives here.
use super::model::Model;
use super::{SeriesArgs, sample_warning_lines, series_format};
use crate::output::subject_json::{
    EphemerisSampleJson, EphemerisSamplesJson, TransitEventsJson, TransitsRangeJson,
};
use crate::render_dispatch::RenderPayload;
use crate::{
    ContextValue, EmitOpts, GlobalFlags, KerykeionError, Outcome, RenderRefusal, Subject,
    ensure_trailing_newline, envelope_refusal, fail_with, list_text, strip_warning_prefix,
    svg_refusal, to_context, warning_lines, warning_lines_many, xml_refusal,
};

/// Only the chosen JSON service observes envelope configuration/provenance.
pub(crate) struct NativeRender<'a> {
    pub(crate) envelope: bool,
    pub(crate) warning_strings: &'a [String],
}
/// Transport serializer failure rather than substituting Null or empty output.
/// Bootstrap failures retain their cause; only JSON errors use this projection.
fn serialization_error(error: impl Into<crate::profiles::EnvelopeError>) -> RenderRefusal {
    error.into().into_refusal(|error| RenderRefusal {
        cause: None,
        message: error.to_string(),
        code: crate::EXIT_UNEXPECTED,
    })
}
impl RenderPayload for NativeRender<'_> {
    type Error = RenderRefusal;
    type Payload = Model;
    type Options = ();
    fn json_service(&self, model: &Model) -> Result<String, RenderRefusal> {
        match model {
            Model::Ephemeris(value) => crate::chart_output::typed_json_output(
                &EphemerisSamplesJson(value),
                self.envelope,
                self.warning_strings,
            ),
            Model::Moments(value) => crate::chart_output::typed_json_output(
                &TransitsRangeJson(value),
                self.envelope,
                self.warning_strings,
            ),
            Model::Events(value) => crate::chart_output::typed_json_output(
                &TransitEventsJson(value),
                self.envelope,
                self.warning_strings,
            ),
        }
        .map_err(serialization_error)
    }
    fn text_service(&self, model: &Model, _: &()) -> Result<String, RenderRefusal> {
        if let Model::Ephemeris(samples) = model {
            return list_text(
                samples.iter().map(EphemerisSampleJson),
                "EphemerisDictModel",
            );
        }
        Self {
            envelope: false,
            warning_strings: &[],
        }
        .json_service(model)
    }
    fn xml_service(&self, model: &Model) -> Result<String, RenderRefusal> {
        if let Model::Moments(model) = model {
            return Ok(ensure_trailing_newline(to_context(
                ContextValue::TransitsRange(model),
            )));
        }
        Err(RenderRefusal {
            cause: None,
            message: xml_refusal(match model {
                Model::Ephemeris(_) => "list",
                Model::Events(_) => "TransitEventsTimeRangeModel",
                Model::Moments(_) => unreachable!("moments have a context owner"),
            }),
            code: crate::EXIT_INVALID_INPUT,
        })
    }
    fn svg_service(&self, _: &Model, _: &()) -> Result<String, RenderRefusal> {
        Err(svg_refusal())
    }
}

/// Collect the existing sample/transit subject warnings without model rendering.
/// The original natal requirement and carried-subject order are unchanged.
pub(crate) fn warnings(model: &Model, natal: Option<&Subject>) -> Vec<String> {
    match model {
        Model::Ephemeris(samples) => sample_warning_lines(samples),
        Model::Events(_) => {
            warning_lines(natal.expect("event model retains the transit natal subject"))
        }
        Model::Moments(model) => {
            let mut subjects = vec![natal.expect("moment model retains the transit natal subject")];
            for moment in &model.transits {
                if let Some(subject) = moment.subject.as_deref() {
                    subjects.push(subject);
                }
            }
            warning_lines_many(&subjects)
        }
    }
}

/// Resolve presentation only after the actual series model was acquired.
///
/// Format errors precede warning collection, like the current shared emitter.
/// Collection precedes the early envelope guard; that guard bypasses the
/// render/write/warning funnel. Selected render failures keep warning escalation
/// and output handling. The natal model remains borrowed from its original plan.
pub(super) fn emit(
    model: &Model,
    natal: Option<&Subject>,
    flags: &SeriesArgs,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    let format = match series_format(flags, stdout_is_tty, env_format, globals.traceback) {
        Ok(format) => format,
        Err(outcome) => return outcome,
    };
    let warnings = warnings(model, natal);
    if flags.envelope && format != "json" {
        return fail_with(
            &KerykeionError::InvalidConfiguration(envelope_refusal(format).message),
            globals.traceback,
        );
    }
    let warning_texts = strip_warning_prefix(&warnings);
    let rendered = crate::render_dispatch::render(
        &NativeRender {
            envelope: flags.envelope,
            warning_strings: &warning_texts,
        },
        model,
        format,
        &(),
    );
    crate::output::emit(
        rendered,
        warnings,
        flags.output.as_deref(),
        EmitOpts {
            envelope: flags.envelope,
            warnings_as_errors: globals.warnings_as_errors,
            traceback: globals.traceback,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_series_models_keep_lazy_context_and_early_envelope_warning_order() {
        let mut natal: Subject = serde_json::from_str(include_str!(
            "../../../../../validation/references/reference-chartdata/first_subject.json"
        ))
        .unwrap();
        natal
            .ephemeris_warnings
            .push(kerykeion_core::foundation::models::EphemerisWarning {
                code: "synthetic".into(),
                point_name: "Sun".into(),
                body_id: 0,
                requested_jd: natal.julian_day,
                message: "synthetic series warning".into(),
                coverage_start_jd: None,
                coverage_end_jd: None,
            });
        let models = [
            Model::Ephemeris(vec![]),
            Model::Moments(kerykeion_core::techniques::transits::TransitsRange {
                transits: vec![],
                subject: Some(Box::new(natal.clone())),
                dates: Some(vec![]),
            }),
            Model::Events(Box::new(
                kerykeion_core::techniques::transits::TransitEventsRange {
                    events: vec![],
                    subject: Some(natal.clone()),
                },
            )),
        ];
        for model in &models {
            let flags = SeriesArgs {
                format: Some("json".into()),
                ..SeriesArgs::default()
            };
            let outcome = emit(
                model,
                Some(&natal),
                &flags,
                false,
                None,
                GlobalFlags::default(),
            );
            assert_eq!(outcome.code, 0, "{}", outcome.stderr);
            serde_json::from_str::<serde_json::Value>(&outcome.stdout).unwrap();
            assert!(outcome.stdout.ends_with('\n'));
        }
        let events = &models[2];
        let flags = SeriesArgs {
            format: Some("text".into()),
            envelope: true,
            ..SeriesArgs::default()
        };
        let globals = GlobalFlags {
            warnings_as_errors: true,
            traceback: false,
        };
        let outcome = emit(events, Some(&natal), &flags, false, None, globals);
        assert_eq!(outcome.code, 4);
        assert!(outcome.stdout.is_empty());
        assert!(outcome.stderr.contains("not 'text'."));
        assert!(!outcome.stderr.contains("synthetic series warning"));
        let flags = SeriesArgs {
            format: Some("xml".into()),
            ..SeriesArgs::default()
        };
        let outcome = emit(events, Some(&natal), &flags, false, None, globals);
        assert_eq!(outcome.code, 9);
        assert!(outcome.stderr.contains("TransitEventsTimeRangeModel"));
        assert!(outcome.stderr.contains("synthetic series warning"));
    }
}
