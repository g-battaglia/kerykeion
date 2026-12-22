//! Stored profile reads and live subject verification.

use super::{GlobalFlags, Outcome, Path, StoredProfile, SubjectReadFlags, VerifySummary};
use crate::render_dispatch::RenderPayload;
use crate::{EmitOpts, KerykeionError, RenderRefusal, Subject};

pub(super) enum ReadCommand<'a> {
    Show(&'a str),
    List,
    Path(&'a str),
    Verify(&'a str),
}

/// Actual payloads handed to the existing selected output services.
enum Model<'a> {
    Document(&'a StoredProfile),
    Names(&'a [String]),
    Summary(VerifySummary),
}
/// Borrowed selected presentation options and original warning strings.
struct Renderer<'a> {
    envelope: bool,
    warning_strings: &'a [String],
}
/// Convert transport errors without substituting empty JSON or Null.
fn serialization_error(error: serde_json::Error) -> RenderRefusal {
    RenderRefusal {
        cause: None,
        message: error.to_string(),
        code: crate::EXIT_UNEXPECTED,
    }
}
impl<'a> RenderPayload for Renderer<'a> {
    type Error = RenderRefusal;
    type Payload = Model<'a>;
    type Options = ();
    fn json_service(&self, model: &Self::Payload) -> Result<String, RenderRefusal> {
        match model {
            Model::Document(profile) => {
                super::render_profile_document(profile, "json", self.envelope)
            }
            Model::Names(names) => {
                if self.envelope {
                    return crate::envelope_value(
                        serde_json::to_value(names).map_err(serialization_error)?,
                        self.warning_strings,
                    )
                    .map_err(crate::profiles::EnvelopeError::bootstrap_refusal);
                }
                serde_json::to_string_pretty(names)
                    .map(crate::ensure_trailing_newline)
                    .map_err(serialization_error)
            }
            Model::Summary(summary) => {
                if self.envelope {
                    // Preserve the verification fields in declaration order, like bare JSON.
                    return crate::profiles::typed_envelope(summary, self.warning_strings)
                        .map_err(|error| error.into_refusal(serialization_error));
                }
                serde_json::to_string_pretty(summary)
                    .map(crate::ensure_trailing_newline)
                    .map_err(serialization_error)
            }
        }
    }
    fn text_service(&self, model: &Self::Payload, _: &()) -> Result<String, RenderRefusal> {
        match model {
            Model::Document(profile) => super::render_profile_document(profile, "text", false),
            Model::Names(names) => Ok(crate::ensure_trailing_newline(names.join("\n"))),
            Model::Summary(summary) => serde_json::to_string_pretty(summary)
                .map(crate::ensure_trailing_newline)
                .map_err(serialization_error),
        }
    }
    fn xml_service(&self, model: &Self::Payload) -> Result<String, RenderRefusal> {
        Err(RenderRefusal {
            cause: None,
            message: crate::xml_refusal(match model {
                Model::Document(_) => "Profile",
                Model::Names(_) => "list",
                Model::Summary(_) => "dict",
            }),
            code: crate::EXIT_INVALID_INPUT,
        })
    }
    fn svg_service(&self, _: &Self::Payload, _: &()) -> Result<String, RenderRefusal> {
        Err(crate::svg_refusal())
    }
}

struct Presentation<'a> {
    args: &'a SubjectReadFlags,
    terminal: bool,
    environment: Option<&'a str>,
    globals: GlobalFlags,
}

impl Presentation<'_> {
    fn emit(
        &self,
        model: Model<'_>,
        output: Option<&str>,
        warning_source: Option<&Subject>,
    ) -> Outcome {
        let failure = |error| crate::fail_with(&error, self.globals.traceback);
        let format = match crate::resolve_format(
            self.args.format.as_deref(),
            output,
            self.environment,
            self.terminal,
        ) {
            Ok(format) => format,
            Err(error) => return failure(error),
        };
        let warnings = warning_source.map_or_else(Vec::new, crate::warning_lines);
        if self.args.envelope && format != "json" {
            return failure(KerykeionError::InvalidConfiguration(
                crate::envelope_refusal(format).message,
            ));
        }
        let warning_strings = crate::strip_warning_prefix(&warnings);
        let rendered = crate::render_dispatch::render(
            &Renderer {
                envelope: self.args.envelope,
                warning_strings: &warning_strings,
            },
            &model,
            format,
            &(),
        );
        crate::output::emit(
            rendered,
            warnings,
            output,
            EmitOpts {
                envelope: self.args.envelope,
                warnings_as_errors: self.globals.warnings_as_errors,
                traceback: self.globals.traceback,
            },
        )
    }
}

/// Load the selected profile or calculate its verification subject before
/// resolving output format. Keep any acquisition diagnostics on the invocation.
pub(super) fn run(
    command: ReadCommand<'_>,
    args: &SubjectReadFlags,
    store: &Path,
    terminal: bool,
    environment: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    let failure = |error| crate::fail_with(&error, globals.traceback);
    let output = args.output.as_deref();
    let presentation = Presentation {
        args,
        terminal,
        environment,
        globals,
    };
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        let deliver = || -> Result<Outcome, Outcome> {
            Ok(match command {
                ReadCommand::Show(spec) => {
                    let path = crate::resolve_profile_path(store, spec).map_err(failure)?;
                    let document = super::load_profile_document(&path).map_err(failure)?;
                    presentation.emit(Model::Document(&document), output, None)
                }
                ReadCommand::List => {
                    let names = crate::list_store_names(store);
                    presentation.emit(Model::Names(&names), None, None)
                }
                ReadCommand::Path(spec) => {
                    let path = crate::resolve_profile_path(store, spec).map_err(failure)?;
                    Outcome::ok(format!("{}\n", path.display()), String::new())
                }
                ReadCommand::Verify(spec) => {
                    let backend = crate::current_backend(globals.traceback)?;
                    let subject = crate::cast_stored_subject(
                        profiles,
                        &backend,
                        store,
                        Some(spec),
                        "verify",
                        "-s",
                        globals.traceback,
                    )?;
                    let summary = VerifySummary {
                        ok: true,
                        name: subject.name.clone(),
                        zodiac_type: subject.zodiac_type.as_str().into(),
                        sun: subject.sun.as_ref().map(|point| point.sign.code().into()),
                        moon: subject.moon.as_ref().map(|point| point.sign.code().into()),
                        ascendant: subject.first_house.sign.code().into(),
                    };
                    presentation.emit(Model::Summary(summary), output, Some(&subject))
                }
            })
        };
        match deliver() {
            Ok(outcome) | Err(outcome) => outcome,
        }
    })
}
