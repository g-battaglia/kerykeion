//! Only the selected presentation of actual sky-range collections.
//!
//! Typed JSON, existing checked text, context refusals, SVG refusal and output
//! funnel stay selected. No view is materialized for an unselected branch.

#[cfg(test)]
use super::range::Model;
use crate::render_dispatch::RenderPayload;
use crate::{
    EmitOpts, GlobalFlags, KerykeionError, Outcome, RenderRefusal, SkyFlags, envelope_refusal,
    fail_with, sky_format, svg_refusal, xml_refusal,
};

/// Actual native sky payload primitives observed only by a selected renderer.
/// Collection and list shapes retain their existing class/refusal contracts.
pub(super) trait Payload {
    /// Plain collections have no dedicated report. Only list results override this.
    fn text_output(&self) -> Result<String, RenderRefusal> {
        self.json_output(false).map_err(serialization)
    }
    /// Encode the selected original model through the shared JSON service.
    /// No intermediate Value can reorder the model's declared fields.
    fn json_output(&self, envelope: bool) -> Result<String, crate::profiles::EnvelopeError>;
    /// Canonical class spelling for the existing context refusal.
    fn class(&self) -> &'static str;
}

/// Existing JSON envelope service; these collection models contain no subjects.
struct NativeRender<'a> {
    envelope: bool,
    payload_lifetime: std::marker::PhantomData<&'a dyn Payload>,
}
/// Preserve checked serialization errors instead of substituting Null or `{}`.
/// Bootstrap failures retain their cause; only JSON errors use this projection.
pub(super) fn serialization(error: impl Into<crate::profiles::EnvelopeError>) -> RenderRefusal {
    error.into().into_refusal(|error| RenderRefusal {
        cause: None,
        message: error.to_string(),
        code: crate::EXIT_UNEXPECTED,
    })
}
impl<'a> RenderPayload for NativeRender<'a> {
    type Error = RenderRefusal;
    type Payload = dyn Payload + 'a;
    type Options = ();
    fn json_service(&self, model: &Self::Payload) -> Result<String, RenderRefusal> {
        model.json_output(self.envelope).map_err(serialization)
    }
    fn text_service(&self, model: &Self::Payload, _: &()) -> Result<String, RenderRefusal> {
        model.text_output()
    }
    fn xml_service(&self, model: &Self::Payload) -> Result<String, RenderRefusal> {
        Err(RenderRefusal {
            cause: None,
            message: xml_refusal(model.class()),
            code: crate::EXIT_INVALID_INPUT,
        })
    }
    fn svg_service(&self, _: &Self::Payload, _: &()) -> Result<String, RenderRefusal> {
        Err(svg_refusal())
    }
}

/// Resolve output after acquisition and keep envelope refusal outside emission.
///
/// These native collections have no embedded subjects or ephemeris warnings.
/// The early non-JSON envelope guard precedes the selected render/write funnel,
/// while ordinary render failures retain their original exit categories.
pub(super) fn emit(
    model: &dyn Payload,
    flags: &SkyFlags,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    let format = match sky_format(flags, stdout_is_tty, env_format, globals.traceback) {
        Ok(format) => format,
        Err(outcome) => return outcome,
    };
    if flags.envelope && format != "json" {
        return fail_with(
            &KerykeionError::InvalidConfiguration(envelope_refusal(format).message),
            globals.traceback,
        );
    }
    let rendered = crate::render_dispatch::render(
        &NativeRender {
            envelope: flags.envelope,
            payload_lifetime: std::marker::PhantomData,
        },
        model,
        format,
        &(),
    );
    crate::output::emit(
        rendered,
        Vec::new(),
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
    fn selected_collections_keep_refusals_and_early_envelope_guard() {
        let models = [
            Model::Lunations(kerykeion_core::sky::lunations::LunationsCollection {
                start_jd: 0.0,
                end_jd: 0.0,
                lunations: vec![],
            }),
            Model::Ingresses(kerykeion_core::sky::ingresses::SignIngressesCollection {
                start_jd: 0.0,
                end_jd: 0.0,
                ingresses: vec![],
            }),
            Model::SignPeriods(kerykeion_core::sky::ingresses::SignPeriodsCollection {
                start_jd: 0.0,
                end_jd: 0.0,
                periods: vec![],
            }),
            Model::Stations(kerykeion_core::sky::stations::StationsCollection {
                start_jd: 0.0,
                end_jd: 0.0,
                stations: vec![],
            }),
            Model::RetrogradePeriods(kerykeion_core::sky::stations::RetrogradePeriodsCollection {
                start_jd: 0.0,
                end_jd: 0.0,
                periods: vec![],
            }),
            Model::Mundane(
                kerykeion_core::sky::mundane_aspects::MundaneAspectsCollection {
                    start_jd: 0.0,
                    end_jd: 0.0,
                    aspects: vec![],
                },
            ),
        ];
        for model in models {
            let mut flags = SkyFlags {
                format: Some("json".into()),
                ..SkyFlags::default()
            };
            let outcome = emit(&model, &flags, false, None, GlobalFlags::default());
            assert_eq!(outcome.code, 0);
            assert!(outcome.stdout.ends_with('\n'));
            let value: serde_json::Value = serde_json::from_str(&outcome.stdout).unwrap();
            assert!(value["start_jd"].is_number());
            flags.format = Some("xml".into());
            let outcome = emit(&model, &flags, false, None, GlobalFlags::default());
            assert_eq!(outcome.code, crate::EXIT_INVALID_INPUT);
            assert!(outcome.stderr.contains(model.class()));
            flags.envelope = true;
            flags.output = Some("/missing-parent/never-created/out.xml".into());
            let outcome = emit(
                &model,
                &flags,
                false,
                None,
                GlobalFlags {
                    warnings_as_errors: true,
                    traceback: false,
                },
            );
            assert_eq!(outcome.code, crate::EXIT_INVALID_INPUT);
            assert!(outcome.stderr.contains("--envelope"));
            assert!(!outcome.stderr.contains("missing-parent"));
        }
    }
}
