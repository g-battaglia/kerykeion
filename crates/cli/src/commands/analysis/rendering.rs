//! Borrowed analysis rendering services behind the common selected-format owner.
//!
//! Models are already computed. Only the chosen service serializes, reports or
//! builds context; warnings are collected before the envelope guard by caller.
use super::{ContextValue, ReportGenerator, ReportModel, to_context};
use crate::cmd_analysis::model::Model;
use crate::output::subject_json::{
    DualAspectsJson, MoonOverviewJson, RelationshipScoreJson, SingleAspectsJson,
};
use crate::render_dispatch::RenderPayload;
use crate::{RenderRefusal, ensure_trailing_newline, profiles, svg_refusal, xml_refusal};

/// Per-emission envelope configuration and original warning strings.
pub(crate) struct NativeAnalysisRender<'a> {
    pub(crate) envelope: bool,
    pub(crate) warning_strings: &'a [String],
}

/// Translate a checked serialization error without inventing an empty payload.
/// Bootstrap failures retain their cause; only JSON errors use this projection.
fn serialize_error(error: impl Into<crate::profiles::EnvelopeError>) -> RenderRefusal {
    error.into().into_refusal(|error| RenderRefusal {
        cause: None,
        message: error.to_string(),
        code: crate::EXIT_UNEXPECTED,
    })
}

/// Borrow the selected canonical model through the shared JSON output service.
/// Declaration order and Source ASCII presentation survive without a Value
/// snapshot; provenance, warnings and serializer errors use their existing owners.
fn json<T: serde::Serialize>(
    value: &T,
    options: &NativeAnalysisRender<'_>,
) -> Result<String, RenderRefusal> {
    crate::chart_output::typed_json_output(value, options.envelope, options.warning_strings)
        .map_err(serialize_error)
}

impl RenderPayload for NativeAnalysisRender<'_> {
    type Error = RenderRefusal;
    type Payload = Model;
    type Options = ();
    fn json_service(&self, model: &Model) -> Result<String, RenderRefusal> {
        match model {
            Model::Dominants(value) => json(value, self),
            Model::Moon(value) => json(&MoonOverviewJson(value), self),
            Model::Relationship(value) => json(&RelationshipScoreJson(value), self),
            Model::Declination(value) => json(value, self),
            Model::Dual(value) => json(&DualAspectsJson(value), self),
            Model::Single(value) => json(&SingleAspectsJson(value), self),
        }
    }
    fn text_service(&self, model: &Model, _: &()) -> Result<String, RenderRefusal> {
        let report = match model {
            Model::Dominants(value) => Some(ReportModel::Dominants(value)),
            Model::Moon(value) => Some(ReportModel::MoonPhaseOverview(value)),
            _ => None,
        };
        if let Some(report) = report {
            return ReportGenerator::with_defaults(report)
                .generate_report(None, None)
                .map(ensure_trailing_newline)
                .map_err(|error| {
                    let error = crate::output::report_error(error);
                    RenderRefusal {
                        cause: None,
                        code: crate::help::exit_code_for(&error),
                        message: error.to_string(),
                    }
                });
        }
        if let Model::Declination(values) = model {
            return crate::list_text(values, "AspectModel");
        }
        Self {
            envelope: false,
            warning_strings: &[],
        }
        .json_service(model)
    }
    fn xml_service(&self, model: &Model) -> Result<String, RenderRefusal> {
        if let Model::Moon(value) = model {
            return Ok(ensure_trailing_newline(to_context(
                ContextValue::MoonPhaseOverview(value),
            )));
        }
        let name = match model {
            Model::Dominants(_) => "DominantsModel",
            Model::Relationship(_) => "RelationshipScoreModel",
            Model::Single(_) => "SingleChartAspectsModel",
            Model::Dual(_) => "DualChartAspectsModel",
            Model::Declination(values) if values.is_empty() => "empty-list",
            Model::Declination(_) => "list",
            Model::Moon(_) => unreachable!("moon handled above"),
        };
        Err(RenderRefusal {
            cause: None,
            message: xml_refusal(name),
            code: crate::EXIT_INVALID_INPUT,
        })
    }
    fn svg_service(&self, _: &Model, _: &()) -> Result<String, RenderRefusal> {
        Err(svg_refusal())
    }
}

/// Collect the same model-owned subject warnings without rendering the model.
/// Subjectless models retain no warnings; no model projection or astronomy runs.
pub(crate) fn warnings(model: &Model) -> Vec<String> {
    match model {
        Model::Relationship(value) => {
            let subjects: Vec<_> = value.subjects.iter().collect();
            profiles::warning_lines_many(&subjects)
        }
        Model::Dual(value) => {
            profiles::warning_lines_many(&[&value.first_subject, &value.second_subject])
        }
        Model::Single(value) => profiles::warning_lines_many(&[&value.subject]),
        Model::Dominants(_) | Model::Moon(_) | Model::Declination(_) => Vec::new(),
    }
}
