//! Owned technique results and late, selected presentation for callable targets.
//!
//! No model is serialized during acquisition. Existing technique and moment
//! renderers handle their own models; the remaining actual result types borrow
//! the established report/context/serde services only in the selected branch.
use crate::cmd_sky::moment;
use crate::cmd_techniques::{search, selected, simple};
use crate::output::subject_json::{
    EphemerisSampleJson, EphemerisSamplesJson, MoonOverviewJson, SecondaryProgressionsJson,
    SubjectsJson,
};
use crate::render_dispatch::RenderPayload;
use crate::{CallArgs, CliBackend, GlobalFlags, Outcome, RenderRefusal, Subject};

/// Actual factory results, never frozen JSON projections of those models.
pub(crate) enum Model {
    Simple(simple::Model),
    Selected(selected::Model),
    Search(search::Model),
    Moment(moment::Model),
    Events(crate::call_events::EventModel),
    ChartData(Box<crate::ChartData>),
    Text(String),
    None,
    Moon(Box<kerykeion_core::sky::moon_phase::MoonPhaseOverview>),
    Methods(Vec<&'static str>),
    Dominants(kerykeion_core::analysis::dominants::Dominants),
    Directions(Vec<kerykeion_core::techniques::primary_directions::PrimaryDirection>),
    Speculum(Vec<kerykeion_core::techniques::primary_directions::SpeculumEntry>),
    Progressions(kerykeion_core::techniques::progressions::SecondaryProgressionsResult),
    VoidState(kerykeion_core::sky::void_of_course::VoidOfCourseState),
    VoidWindows(kerykeion_core::sky::void_of_course::VoidWindows),
    Samples {
        samples: Vec<kerykeion_core::techniques::ephemeris::EphemerisSample>,
        as_model: bool,
    },
    SampleIterator,
    Subjects(Vec<Subject>),
    Subject(Subject),
    SubjectsFamily(Box<crate::call_subjects::payload::Model>),
}
/// Completed factory result with its original host diagnostic context.
pub(crate) struct Product {
    model: Box<Model>,
    diagnostics: crate::profiles::HostProfileContext,
    stdout: String,
}
impl Product {
    /// Retain an ordinary model without introducing a host lookup.
    pub(crate) fn plain(model: Model) -> Self {
        Self::diagnostic(model, Default::default())
    }
    /// Preserve diagnostics already observed by the actual subject constructor.
    /// Canonical sample defaults are applied once before retention when the
    /// caller requested models; raw rows keep their intentional key omission.
    pub(crate) fn diagnostic(
        mut model: Model,
        diagnostics: crate::profiles::HostProfileContext,
    ) -> Self {
        if let Model::Samples {
            samples,
            as_model: true,
        } = &mut model
        {
            for sample in samples {
                sample.apply_model_defaults();
            }
        }
        Self {
            model: Box::new(model),
            diagnostics,
            stdout: String::new(),
        }
    }
    /// Retain stdout already produced by an invoked method, before later output
    /// admission, rendering or file failures. Empty prefixes add no side effect.
    pub(crate) fn with_stdout(mut self, stdout: String) -> Self {
        self.stdout = stdout;
        self
    }
    /// Apply captured method stdout and host diagnostics once to any later
    /// outcome, including format, envelope, renderer and filesystem errors.
    pub(crate) fn forward(&self, mut outcome: Outcome) -> Outcome {
        outcome.stdout.insert_str(0, &self.stdout);
        self.diagnostics.forward(outcome)
    }
    /// Select output only after acquisition; warnings and writes use the existing
    /// funnel. Subject results retain their native natal renderer and backend.
    pub(crate) fn emit(
        &self,
        backend: Option<&CliBackend>,
        format: &str,
        flags: &CallArgs,
        globals: GlobalFlags,
    ) -> Outcome {
        let model = self.model.as_ref();
        if let Model::ChartData(data) = model {
            let Some(backend) = backend else {
                return self.forward(crate::fail_with(
                    &crate::KerykeionError::InternalError(
                        "chart-data result has no backend".into(),
                    ),
                    globals.traceback,
                ));
            };
            return self.forward(crate::emit_chart_data(
                backend,
                data,
                format,
                flags.envelope,
                flags.output.as_deref(),
                globals,
                &crate::ResolvedRender::default(),
            ));
        }
        let outcome = if let Model::Subject(subject) = model {
            crate::emit_call_subject(
                backend.expect("subject backend"),
                subject,
                format,
                flags.output.as_deref(),
                flags.envelope,
                globals,
            )
        } else {
            let warnings = match model {
                Model::SubjectsFamily(model) => model.warnings(),
                Model::Samples { samples, .. } => crate::sample_warning_lines(samples),
                Model::Subjects(subjects) => {
                    crate::warning_lines_many(&subjects.iter().collect::<Vec<_>>())
                }
                _ => Vec::new(),
            };
            if flags.envelope && format != "json" {
                return self.forward(crate::fail_with(
                    &crate::KerykeionError::InvalidConfiguration(
                        crate::envelope_refusal(format).message,
                    ),
                    globals.traceback,
                ));
            }
            let warning_strings = crate::strip_warning_prefix(&warnings);
            let rendered = crate::render_dispatch::render(
                &Renderer {
                    backend,
                    envelope: flags.envelope,
                    warning_strings: &warning_strings,
                },
                model,
                format,
                &(),
            );
            crate::output::emit(
                rendered,
                warnings,
                flags.output.as_deref(),
                crate::EmitOpts {
                    envelope: flags.envelope,
                    warnings_as_errors: globals.warnings_as_errors,
                    traceback: globals.traceback,
                },
            )
        };
        self.forward(outcome)
    }
}
/// One actual model and the already selected backend retained through output.
pub(crate) struct Acquired {
    product: Product,
    backend: Option<CliBackend>,
}
impl Acquired {
    /// Move the existing result/backend without running an output service.
    pub(crate) fn new(product: Product, backend: CliBackend) -> Self {
        Self {
            product,
            backend: Some(backend),
        }
    }
    /// The methods-list target never resolves a profile store or backend.
    pub(crate) fn without_backend(product: Product) -> Self {
        Self {
            product,
            backend: None,
        }
    }
    /// Apply the product's already captured effects to a later output error.
    pub(crate) fn forward(&self, outcome: Outcome) -> Outcome {
        self.product.forward(outcome)
    }
    /// Borrow the existing product/backend through the shared selected renderer.
    pub(crate) fn emit(&self, format: &str, flags: &CallArgs, globals: GlobalFlags) -> Outcome {
        self.product
            .emit(self.backend.as_ref(), format, flags, globals)
    }
}
/// The four existing output capabilities over borrowed native model owners.
struct Renderer<'a> {
    backend: Option<&'a CliBackend>,
    envelope: bool,
    warning_strings: &'a [String],
}
/// Preserve checked serialization failures through the original output funnel.
/// Bootstrap failures retain their cause; only JSON errors use this projection.
fn serialization(error: impl Into<crate::profiles::EnvelopeError>) -> RenderRefusal {
    error.into().into_refusal(|error| RenderRefusal {
        cause: None,
        message: error.to_string(),
        code: crate::EXIT_UNEXPECTED,
    })
}
/// Existing report failures retain their specific public exit role.
fn report_error(error: kerykeion_core::KerykeionError) -> RenderRefusal {
    RenderRefusal {
        cause: None,
        message: error.to_string(),
        code: crate::exit_code_for(&error),
    }
}
fn sample_iterator_refusal() -> RenderRefusal {
    RenderRefusal {
        cause: None,
        message: "The CLI cannot serialize an ephemeris sample iterator. Use EphemerisDataFactory.get_ephemeris_data for a list of samples.".into(),
        code: crate::EXIT_INVALID_INPUT,
    }
}

impl Model {
    #[cfg(test)]
    fn json(&self) -> Result<serde_json::Value, RenderRefusal> {
        match self {
            Self::Text(value) => serde_json::to_value(value),
            Self::None => serde_json::to_value(()),
            Self::SampleIterator => return Err(sample_iterator_refusal()),
            Self::Moon(value) => serde_json::to_value(MoonOverviewJson(value)),
            Self::Methods(value) => serde_json::to_value(value),
            Self::Dominants(value) => serde_json::to_value(value),
            Self::Directions(value) => serde_json::to_value(value),
            Self::Speculum(value) => serde_json::to_value(value),
            Self::Progressions(value) => serde_json::to_value(SecondaryProgressionsJson(value)),
            Self::VoidState(value) => serde_json::to_value(value),
            Self::VoidWindows(value) => serde_json::to_value(value),
            Self::Samples { samples, .. } => serde_json::to_value(EphemerisSamplesJson(samples)),
            Self::Subjects(value) => serde_json::to_value(SubjectsJson(value)),
            Self::Search(value) => value.json(),
            Self::Simple(_)
            | Self::Selected(_)
            | Self::Moment(_)
            | Self::Subject(_)
            | Self::Events(_)
            | Self::ChartData(_)
            | Self::SubjectsFamily(_) => {
                unreachable!("existing renderer handles this native model")
            }
        }
        .map_err(serialization)
    }
    /// Canonical class selection for models without a supported XML context.
    fn class(&self) -> &'static str {
        match self {
            Self::Methods(_)
            | Self::Directions(_)
            | Self::Speculum(_)
            | Self::Samples { .. }
            | Self::Subjects(_)
            | Self::Search(_) => "list",
            Self::Text(_) => "str",
            Self::None => "NoneType",
            Self::SampleIterator => "generator",
            Self::Dominants(_) => "DominantsModel",
            Self::Progressions(_) => "SecondaryProgressionsResultModel",
            Self::VoidState(_) => "VoidOfCourseMoonModel",
            Self::VoidWindows(_) => "VoidOfCourseWindowsCollectionModel",
            _ => unreachable!("existing renderer handles native model class"),
        }
    }
}
impl RenderPayload for Renderer<'_> {
    type Error = RenderRefusal;
    type Payload = Model;
    type Options = ();
    fn json_service(&self, model: &Model) -> Result<String, RenderRefusal> {
        match model {
            Model::SubjectsFamily(value) => {
                return crate::call_subjects::payload::Renderer {
                    backend: self.backend.expect("subject family backend"),
                    envelope: self.envelope,
                    warning_strings: self.warning_strings,
                }
                .json_service(value);
            }
            Model::Events(value) => {
                return crate::call_events::Renderer {
                    envelope: self.envelope,
                    warning_strings: self.warning_strings,
                }
                .json_service(value);
            }
            Model::Simple(value) => {
                return simple::Renderer {
                    envelope: self.envelope,
                }
                .json_service(value);
            }
            Model::Selected(value) => {
                return selected::Renderer {
                    envelope: self.envelope,
                }
                .json_service(value);
            }
            Model::Moment(value) => {
                return moment::MomentRender {
                    envelope: self.envelope,
                }
                .json_service(value);
            }
            _ => {}
        }
        match model {
            Model::Text(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            Model::Moon(value) => crate::chart_output::typed_json_output(
                &MoonOverviewJson(value),
                self.envelope,
                self.warning_strings,
            ),
            Model::Methods(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            Model::Dominants(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            Model::Directions(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            Model::Speculum(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            Model::Progressions(value) => crate::chart_output::typed_json_output(
                &SecondaryProgressionsJson(value),
                self.envelope,
                self.warning_strings,
            ),
            Model::VoidState(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            Model::VoidWindows(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            Model::Subjects(value) => crate::chart_output::typed_json_output(
                &SubjectsJson(value),
                self.envelope,
                self.warning_strings,
            ),
            Model::Subject(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            Model::SampleIterator => return Err(sample_iterator_refusal()),
            Model::None => {
                crate::chart_output::typed_json_output(&(), self.envelope, self.warning_strings)
            }
            Model::Samples { samples, .. } => crate::chart_output::typed_json_output(
                &EphemerisSamplesJson(samples),
                self.envelope,
                self.warning_strings,
            ),
            Model::Search(value) => value.json_output(self.envelope, self.warning_strings),
            Model::Simple(_)
            | Model::Selected(_)
            | Model::Moment(_)
            | Model::Events(_)
            | Model::ChartData(_)
            | Model::SubjectsFamily(_) => {
                unreachable!("existing renderer handles this native model")
            }
        }
        .map_err(serialization)
    }
    fn text_service(&self, model: &Model, _: &()) -> Result<String, RenderRefusal> {
        match model {
            Model::SubjectsFamily(value) => {
                return crate::call_subjects::payload::Renderer {
                    backend: self.backend.expect("subject family backend"),
                    envelope: self.envelope,
                    warning_strings: self.warning_strings,
                }
                .text_service(value, &());
            }
            Model::Events(value) => {
                return crate::call_events::Renderer {
                    envelope: self.envelope,
                    warning_strings: self.warning_strings,
                }
                .text_service(value, &());
            }
            Model::Simple(value) => {
                return simple::Renderer {
                    envelope: self.envelope,
                }
                .text_service(value, &());
            }
            Model::Selected(value) => {
                return selected::Renderer {
                    envelope: self.envelope,
                }
                .text_service(value, &());
            }
            Model::Moment(value) => {
                return moment::MomentRender {
                    envelope: self.envelope,
                }
                .text_service(value, &());
            }
            Model::Text(value) => return Ok(crate::ensure_trailing_newline(value.clone())),
            Model::Moon(value) => {
                return crate::ReportGenerator::with_defaults(
                    crate::ReportModel::MoonPhaseOverview(value),
                )
                .generate_report(None, None)
                .map(crate::ensure_trailing_newline)
                .map_err(|error| report_error(crate::output::report_error(error)));
            }
            Model::Methods(names) => return Ok(crate::ensure_trailing_newline(names.join("\n"))),
            Model::Dominants(value) => {
                return crate::ReportGenerator::with_defaults(crate::ReportModel::Dominants(value))
                    .generate_report(None, None)
                    .map(crate::ensure_trailing_newline)
                    .map_err(|error| report_error(crate::output::report_error(error)));
            }
            Model::Subjects(subjects) => {
                let blocks = subjects
                    .iter()
                    .map(|subject| {
                        crate::output::configured_report(
                            self.backend.expect("series backend"),
                            crate::ReportGenerator::with_defaults(crate::ReportModel::Subject(
                                subject,
                            )),
                        )
                        .map(|report| format!("# AstrologicalSubjectModel\n{report}"))
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(report_error)?;
                return Ok(crate::ensure_trailing_newline(blocks.join("\n\n")));
            }
            _ => {}
        }
        match model {
            Model::Directions(items) => crate::list_text(items, "PrimaryDirectionModel"),
            Model::Speculum(items) => crate::list_text(items, "SpeculumEntry"),
            Model::Search(value) => search::Renderer { envelope: false }.text_service(value, &()),
            Model::Samples {
                samples,
                as_model: true,
            } => crate::list_text(
                samples.iter().map(EphemerisSampleJson),
                "EphemerisDictModel",
            ),
            _ => Self {
                envelope: false,
                warning_strings: &[],
                backend: self.backend,
            }
            .json_service(model),
        }
    }
    #[expect(
        clippy::needless_return,
        reason = "Retain the explicit early-return boundary around the borrowed subject renderer."
    )]
    fn xml_service(&self, model: &Model) -> Result<String, RenderRefusal> {
        match model {
            Model::SubjectsFamily(value) => {
                return crate::call_subjects::payload::Renderer {
                    backend: self.backend.expect("subject family backend"),
                    envelope: self.envelope,
                    warning_strings: self.warning_strings,
                }
                .xml_service(value);
            }
            Model::Moon(value) => Ok(crate::ensure_trailing_newline(crate::to_context(
                crate::ContextValue::MoonPhaseOverview(value),
            ))),
            Model::Events(value) => crate::call_events::Renderer {
                envelope: self.envelope,
                warning_strings: self.warning_strings,
            }
            .xml_service(value),
            Model::Simple(value) => simple::Renderer {
                envelope: self.envelope,
            }
            .xml_service(value),
            Model::Selected(value) => selected::Renderer {
                envelope: self.envelope,
            }
            .xml_service(value),
            Model::Moment(value) => moment::MomentRender {
                envelope: self.envelope,
            }
            .xml_service(value),
            _ => Err(RenderRefusal {
                cause: None,
                message: crate::xml_refusal(model.class()),
                code: crate::EXIT_INVALID_INPUT,
            }),
        }
    }
    fn svg_service(&self, _: &Model, _: &()) -> Result<String, RenderRefusal> {
        Err(crate::svg_refusal())
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// Actual call output and event services retain Source JSON presentation.
    /// Synthetic text and an empty collection require no ephemeris or IO.
    #[test]
    fn selected_json_uses_source_order_ascii_and_envelope() {
        let product = Product::plain(Model::Text("é🙂\u{7f}".into()));
        let outcome = product.emit(None, "json", &CallArgs::default(), GlobalFlags::default());
        assert_eq!(outcome.code, 0, "{}", outcome.stderr);
        assert_eq!(outcome.stdout, "\"\\u00e9\\ud83d\\ude42\\u007f\"\n");

        let model = crate::call_events::EventModel::Lunations(
            kerykeion_core::sky::lunations::LunationsCollection {
                start_jd: 0.0,
                end_jd: 1.0,
                lunations: Vec::new(),
            },
        );
        let warnings = vec!["été".to_owned()];
        for envelope in [false, true] {
            let output = crate::render_dispatch::render(
                &crate::call_events::Renderer {
                    envelope,
                    warning_strings: &warnings,
                },
                &model,
                "json",
                &(),
            )
            .unwrap_or_else(|error| panic!("{}", error.message));
            let start = output.find("\"start_jd\"").unwrap();
            let end = output.find("\"end_jd\"").unwrap();
            let entries = output.find("\"lunations\"").unwrap();
            assert!(start < end && end < entries, "canonical declaration order");
            assert!(output.ends_with('\n'));
            if envelope {
                assert!(output.contains("\\u00e9t\\u00e9"));
                let provenance = output.find("\"kerykeion\"").expect("provenance");
                let warnings = output.find("\"warnings\"").expect("warnings");
                let data = output.find("\"data\"").expect("data");
                assert!(provenance < warnings && warnings < data);
            }
        }
    }
}

#[cfg(test)]
mod stored_progression_output_admission {
    use super::{Model, Renderer};
    use crate::render_dispatch::RenderPayload;
    use kerykeion_core::foundation::models::{ChartPoint, Subject};
    use kerykeion_core::techniques::progressions::SecondaryProgressionsResult;
    use serde_json::{Value, json};

    fn stored_result() -> Box<SecondaryProgressionsResult> {
        let mut subject: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../validation/references/reference-report/subject_enriched.input.json"
        )))
        .unwrap();
        subject["is_diurnal"] = json!("TrUe");
        let raw = json!({"natal_name":"owned natal","target_iso_utc_datetime":"owned target",
            "ephemeris_iso_utc_datetime":"owned ephemeris","progressed_subject":subject,
            "progressed_points":[{"name":"owned point","natal_abs_pos":"12.5","progressed_abs_pos":true,
                "natal_sign":"free sign","progressed_sign":"other sign","sign_changed":"on"}],
            "progressed_to_natal_aspects":[{"progressed_point":"owned moving","natal_point":"owned natal",
                "progressed_abs_pos":"12.5","natal_abs_pos":false,"aspect":"free aspect","aspect_degrees":"2147483648","orb":"1.25"}]});
        serde_json::from_value(raw).expect("stored progression result")
    }

    fn synthetic_point(name: &str) -> ChartPoint {
        serde_json::from_value(json!({
            "name": name, "quality": "Cardinal", "element": "Fire", "sign": "Ari",
            "sign_num": 0, "position": 0.0, "abs_pos": -0.0, "emoji": "♈",
            "point_type": "AstrologicalPoint", "speed": 1e-7
        }))
        .expect("synthetic stored point")
    }

    fn prepare_subject(subject: &mut Subject, name: &str) {
        subject.name = name.into();
        subject.altitude = None;
        subject.moon = None;
        subject.sun = Some(synthetic_point("synthetic Sun"));
        subject.fixed_stars = vec![synthetic_point("second"), synthetic_point("first")];
    }

    fn assert_retained_data(actual: &Value, stored: &Value) {
        match stored {
            Value::Object(fields) => {
                for (key, value) in fields {
                    assert_retained_data(actual.get(key).expect("retained record field"), value);
                }
            }
            Value::Array(items) => {
                let presented = actual.as_array().expect("retained sequence");
                assert_eq!(presented.len(), items.len());
                for (value, original) in presented.iter().zip(items) {
                    assert_retained_data(value, original);
                }
            }
            _ => assert_eq!(actual, stored),
        }
    }

    fn assert_subject_projection(actual: &Value, stored: &Value) {
        // Assert retained storage data without constructing an expected view.
        // The separate literal checks below own the public null expectations.
        assert_retained_data(actual, stored);
        for field in ["altitude", "moon"] {
            assert!(stored.get(field).is_none(), "storage omits {field}");
            assert_eq!(actual.get(field), Some(&Value::Null), "public {field}");
        }
        for (key, value) in stored["sun"].as_object().expect("stored point") {
            assert_eq!(actual["sun"].get(key), Some(value), "point data {key}");
        }
        for field in ["house", "source_reviewed", "declination"] {
            assert!(stored["sun"].get(field).is_none(), "storage point {field}");
            assert_eq!(
                actual["sun"].get(field),
                Some(&Value::Null),
                "public point {field}"
            );
        }
        assert_eq!(
            actual["sun"]["abs_pos"]
                .as_f64()
                .expect("stored longitude")
                .to_bits(),
            (-0.0_f64).to_bits()
        );
        assert_eq!(
            actual["sun"]["speed"]
                .as_f64()
                .expect("stored speed")
                .to_bits(),
            (1e-7_f64).to_bits()
        );
        let stars = actual["fixed_stars"].as_array().expect("public point list");
        assert_eq!(stars.len(), 2);
        assert_eq!(stars[0]["name"], "second");
        assert_eq!(stars[1]["name"], "first");
        for (point, original) in stars.iter().zip(stored["fixed_stars"].as_array().unwrap()) {
            for (key, value) in original.as_object().unwrap() {
                assert_eq!(point.get(key), Some(value), "list point data {key}");
            }
            assert_eq!(point.get("house"), Some(&Value::Null));
        }
    }

    #[test]
    fn admitted_stored_progressions_reaches_existing_call_renderer() {
        let mut result = stored_result();
        prepare_subject(&mut result.progressed_subject, "synthetic progressed");
        let expected = serde_json::to_value(&result).unwrap();
        assert_eq!(
            expected["progressed_to_natal_aspects"][0]["aspect_degrees"],
            json!(2147483648_i64)
        );
        let model = Box::new(Model::Progressions(*result));
        let renderer = Renderer {
            backend: None,
            envelope: false,
            warning_strings: &[],
        };
        let json = renderer
            .json_service(&model)
            .unwrap_or_else(|error| panic!("{}", error.message));
        let text = renderer
            .text_service(&model, &())
            .unwrap_or_else(|error| panic!("{}", error.message));
        let fields = [
            "natal_name",
            "target_iso_utc_datetime",
            "ephemeris_iso_utc_datetime",
            "progressed_subject",
            "progressed_points",
            "progressed_to_natal_aspects",
        ];
        let offsets = fields.map(|field| json.find(&format!("\"{field}\"")).expect("outer field"));
        assert!(
            offsets.windows(2).all(|pair| pair[0] < pair[1]),
            "outer declaration order"
        );
        for actual in [
            model
                .json()
                .unwrap_or_else(|error| panic!("{}", error.message)),
            serde_json::from_str::<Value>(&json).unwrap(),
            serde_json::from_str::<Value>(&text).unwrap(),
        ] {
            assert_eq!(actual.as_object().expect("public full result").len(), 6);
            for field in fields
                .into_iter()
                .filter(|field| *field != "progressed_subject")
            {
                assert_eq!(actual[field], expected[field], "outer data {field}");
            }
            assert_subject_projection(
                &actual["progressed_subject"],
                &expected["progressed_subject"],
            );
        }
        let Model::Progressions(result) = model.as_ref() else {
            unreachable!()
        };
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            expected,
            "Core storage remains unchanged"
        );
        let refusal = renderer.xml_service(&model).unwrap_err();
        assert_eq!(refusal.code, crate::EXIT_INVALID_INPUT);
        assert!(
            refusal
                .message
                .contains("Unsupported model type: SecondaryProgressionsResultModel")
        );
    }

    #[test]
    fn subject_lists_retain_public_nulls_data_and_item_order() {
        let mut first = stored_result().progressed_subject;
        let mut second = stored_result().progressed_subject;
        prepare_subject(&mut first, "second subject");
        prepare_subject(&mut second, "first subject");
        let subjects = vec![first, second];
        let expected = serde_json::to_value(&subjects).unwrap();
        let model = Model::Subjects(subjects);
        let renderer = Renderer {
            backend: None,
            envelope: false,
            warning_strings: &[],
        };
        let encoded = renderer
            .json_service(&model)
            .unwrap_or_else(|error| panic!("{}", error.message));
        for actual in [
            model
                .json()
                .unwrap_or_else(|error| panic!("{}", error.message)),
            serde_json::from_str::<Value>(&encoded).unwrap(),
        ] {
            let items = actual.as_array().expect("public subject list");
            assert_eq!(items.len(), 2);
            assert_eq!(items[0]["name"], "second subject");
            assert_eq!(items[1]["name"], "first subject");
            for (item, stored) in items.iter().zip(expected.as_array().unwrap()) {
                assert_subject_projection(item, stored);
            }
        }
        let Model::Subjects(subjects) = &model else {
            unreachable!()
        };
        assert_eq!(
            serde_json::to_value(subjects).unwrap(),
            expected,
            "Core list storage unchanged"
        );
    }
}

#[cfg(test)]
mod stored_primary_output_admission {
    use super::{Model, Renderer};
    use crate::render_dispatch::RenderPayload;
    use kerykeion_core::techniques::primary_directions::{PrimaryDirection, SpeculumEntry};
    use serde_json::{Value, json};

    #[test]
    fn admitted_primary_and_speculum_lists_reach_existing_call_renderers() {
        let directions: Vec<PrimaryDirection> = serde_json::from_value(json!([
            {"promissor":"owned moving","significator":"owned receiving","aspect":"free aspect",
                "arc":"12.5","direction_years":true,"rate_key":"owned rate"}
        ]))
        .expect("stored directions");
        let speculum: Vec<SpeculumEntry> = serde_json::from_value(json!([
            {"name":"owned point","ecliptic_longitude":"361.5","right_ascension":"12.5",
                "declination":"-1.25","meridian_distance":false,"semi_arc":true,
                "is_above_horizon":"on","pole":"2.5","oblique_ascension":"25"}
        ]))
        .expect("stored speculum");
        let renderer = Renderer {
            backend: None,
            envelope: false,
            warning_strings: &[],
        };
        for (model, expected, header, label) in [
            (
                Box::new(Model::Directions(directions.clone())),
                serde_json::to_value(directions).unwrap(),
                "# PrimaryDirectionModel",
                "owned rate",
            ),
            (
                Box::new(Model::Speculum(speculum.clone())),
                serde_json::to_value(speculum).unwrap(),
                "# SpeculumEntry",
                "owned point",
            ),
        ] {
            let json = renderer
                .json_service(&model)
                .unwrap_or_else(|error| panic!("{}", error.message));
            assert_eq!(serde_json::from_str::<Value>(&json).unwrap(), expected);
            let text = renderer
                .text_service(&model, &())
                .unwrap_or_else(|error| panic!("{}", error.message));
            assert!(text.contains(header) && text.contains(label));
            let refusal = renderer.xml_service(&model).unwrap_err();
            assert_eq!(refusal.code, crate::EXIT_INVALID_INPUT);
            assert!(refusal.message.contains("Unsupported model type: list"));
        }
    }
}

#[cfg(test)]
mod stored_ephemeris_model_default_output {
    use super::{Model, Product};
    use crate::{CallArgs, GlobalFlags};
    use kerykeion_core::techniques::ephemeris::EphemerisSample;
    use serde_json::{Value, json};

    #[test]
    fn sample_model_defaults_are_retained_before_selected_rendering() {
        let raw = || EphemerisSample {
            date: "owned sample".into(),
            planets: Vec::new(),
            houses: Vec::new(),
            fixed_stars: None,
            ephemeris_warnings: Vec::new(),
            polar_house_fallbacks: Vec::new(),
        };
        for (as_model, requested) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut sample = raw();
            if requested {
                sample.fixed_stars = Some(Vec::new());
            }
            let product = Product::plain(Model::Samples {
                samples: vec![sample],
                as_model,
            });
            let Model::Samples {
                samples,
                as_model: retained_flag,
            } = product.model.as_ref()
            else {
                panic!("actual sample result");
            };
            assert_eq!(*retained_flag, as_model);
            assert_eq!(
                samples[0].fixed_stars.is_some(),
                requested || as_model,
                "model defaults belong to acquisition, before rendering"
            );
            let output = product.emit(None, "json", &CallArgs::default(), GlobalFlags::default());
            assert_eq!(output.code, 0, "{}", output.stderr);
            let value: Value = serde_json::from_str(&output.stdout).unwrap();
            assert_eq!(value[0]["date"], "owned sample");
            assert_eq!(
                value[0].get("fixed_stars"),
                (requested || as_model).then_some(&json!([]))
            );
            let text = product.emit(None, "text", &CallArgs::default(), GlobalFlags::default());
            assert_eq!(text.code, 0, "{}", text.stderr);
            if as_model {
                assert!(text.stdout.contains("# EphemerisDictModel"));
                assert!(text.stdout.contains("fixed_stars"));
            } else {
                let raw_text: Value = serde_json::from_str(&text.stdout).unwrap();
                assert_eq!(raw_text, value);
            }
            let xml = product.emit(None, "xml", &CallArgs::default(), GlobalFlags::default());
            assert_eq!(xml.code, crate::EXIT_INVALID_INPUT);
            assert!(xml.stderr.contains("Unsupported model type: list"));
        }
    }
}
