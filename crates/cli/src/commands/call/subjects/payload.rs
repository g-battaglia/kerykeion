//! Actual subject-family models behind existing selected renderers.
//!
//! Owned models retain natal/parent state needed for warning and report services.
//! No JSON snapshot is created at acquisition. Existing analysis, series and
//! selected-technique renderers keep their own model/output policies unchanged.
use crate::cmd_analysis::model::Model as AnalysisModel;
use crate::cmd_analysis::rendering::{NativeAnalysisRender, warnings as analysis_warnings};
use crate::cmd_series::{
    model::Model as SeriesModel,
    rendering::{NativeRender, warnings as series_warnings},
};
use crate::cmd_techniques::selected::{Model as SelectedModel, Renderer as SelectedRender};
use crate::output::subject_json::{CompositeSubjectJson, ReturnSubjectJson};
use crate::render_dispatch::RenderPayload;
use crate::{CliBackend, RenderRefusal, Subject};

/// Completed native results with original retained subjects, never projections.
pub(crate) enum Model {
    Selected(Box<SelectedModel>),
    Analysis(Box<AnalysisModel>),
    Transit {
        model: Box<SeriesModel>,
        natal: Box<Subject>,
    },
    Composite(Box<kerykeion_core::subjects::composite::CompositeSubject>),
    Return {
        model: Box<kerykeion_core::techniques::returns::ReturnSubject>,
        natal: Box<Subject>,
    },
}
impl Model {
    /// Reuse model-owned warning selection in its existing subject order.
    /// Composite and return models use their existing parent/natal references.
    pub(crate) fn warnings(&self) -> Vec<String> {
        match self {
            Self::Selected(_) => Vec::new(),
            Self::Analysis(model) => analysis_warnings(model),
            Self::Transit { model, natal } => series_warnings(model, Some(natal)),
            Self::Composite(model) => {
                crate::warning_lines_many(&[&model.first_subject, &model.second_subject])
            }
            Self::Return { model, natal } => crate::profiles::warning_lines_for(
                natal
                    .ephemeris_warnings
                    .iter()
                    .chain(&model.subject.ephemeris_warnings),
                natal
                    .polar_house_fallbacks
                    .iter()
                    .chain(&model.subject.polar_house_fallbacks),
            ),
        }
    }
}
/// Actual renderer services borrow only the completed model and selected owner.
pub(crate) struct Renderer<'a> {
    pub(crate) backend: &'a CliBackend,
    pub(crate) envelope: bool,
    pub(crate) warning_strings: &'a [String],
}
/// Forward checked serde failures without substituting Null or an empty body.
/// Bootstrap failures retain their cause; only JSON errors use this projection.
fn serialization(error: impl Into<crate::profiles::EnvelopeError>) -> RenderRefusal {
    error.into().into_refusal(|error| RenderRefusal {
        cause: None,
        message: error.to_string(),
        code: crate::EXIT_UNEXPECTED,
    })
}
impl RenderPayload for Renderer<'_> {
    type Error = RenderRefusal;
    type Payload = Model;
    type Options = ();
    fn json_service(&self, model: &Model) -> Result<String, RenderRefusal> {
        match model {
            Model::Selected(value) => {
                return SelectedRender {
                    envelope: self.envelope,
                }
                .json_service(value);
            }
            Model::Analysis(value) => {
                return NativeAnalysisRender {
                    envelope: self.envelope,
                    warning_strings: self.warning_strings,
                }
                .json_service(value);
            }
            Model::Transit { model, .. } => {
                return NativeRender {
                    envelope: self.envelope,
                    warning_strings: self.warning_strings,
                }
                .json_service(model);
            }
            Model::Composite(value) => crate::chart_output::typed_json_output(
                &CompositeSubjectJson::new(value),
                self.envelope,
                self.warning_strings,
            ),
            Model::Return { model, .. } => crate::chart_output::typed_json_output(
                &ReturnSubjectJson::new(model),
                self.envelope,
                self.warning_strings,
            ),
        }
        .map_err(serialization)
    }
    fn text_service(&self, model: &Model, _: &()) -> Result<String, RenderRefusal> {
        let report = match model {
            Model::Selected(value) => {
                return SelectedRender {
                    envelope: self.envelope,
                }
                .text_service(value, &());
            }
            Model::Analysis(value) => {
                return NativeAnalysisRender {
                    envelope: self.envelope,
                    warning_strings: self.warning_strings,
                }
                .text_service(value, &());
            }
            Model::Transit { model, .. } => {
                return NativeRender {
                    envelope: self.envelope,
                    warning_strings: self.warning_strings,
                }
                .text_service(model, &());
            }
            Model::Composite(value) => crate::ReportModel::Composite(value),
            Model::Return { model, .. } => crate::ReportModel::Return(model),
        };
        crate::output::configured_report(
            self.backend,
            crate::ReportGenerator::with_defaults(report),
        )
        .map(crate::ensure_trailing_newline)
        .map_err(|error| RenderRefusal {
            cause: None,
            code: crate::exit_code_for(&error),
            message: error.to_string(),
        })
    }
    fn xml_service(&self, model: &Model) -> Result<String, RenderRefusal> {
        let context = match model {
            Model::Selected(value) => {
                return SelectedRender {
                    envelope: self.envelope,
                }
                .xml_service(value);
            }
            Model::Analysis(value) => {
                return NativeAnalysisRender {
                    envelope: self.envelope,
                    warning_strings: self.warning_strings,
                }
                .xml_service(value);
            }
            Model::Transit { model, .. } => {
                return NativeRender {
                    envelope: self.envelope,
                    warning_strings: self.warning_strings,
                }
                .xml_service(model);
            }
            Model::Composite(value) => crate::ContextValue::Composite(value),
            Model::Return { model, .. } => crate::ContextValue::Return(model),
        };
        Ok(crate::ensure_trailing_newline(crate::to_context(context)))
    }
    fn svg_service(&self, _: &Model, _: &()) -> Result<String, RenderRefusal> {
        Err(crate::svg_refusal())
    }
}
