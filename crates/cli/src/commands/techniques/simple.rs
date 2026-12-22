//! Stored-subject calculations and presentation for direct techniques.

use super::{GlobalFlags, Outcome, TechniqueFlags, opt_int, opt_number};
use crate::call::cli_handlers::split_csv;
use crate::output::subject_json::{PointJson, PointList};
use crate::{CliBackend, Subject, fail_with, find_prominent_stars};

/// Existing reportable direct-factory results, retaining their canonical owners.
pub(crate) enum Model {
    Profections(kerykeion_core::techniques::profections::Profections),
    Firdaria(kerykeion_core::techniques::firdaria::Firdaria),
    Receptions(kerykeion_core::analysis::receptions::MutualReceptions),
    Horary(kerykeion_core::analysis::horary::HoraryIndicators),
    Midpoints(Vec<kerykeion_core::analysis::midpoints::Midpoint>),
    Stars(Vec<kerykeion_core::foundation::models::ChartPoint>),
}
#[derive(Clone, Copy)]
pub(super) enum Command {
    Profections,
    Firdaria,
    Receptions,
    Horary,
    Midpoints,
    FixedStars,
}

impl Command {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Profections => "profections",
            Self::Firdaria => "firdaria",
            Self::Receptions => "receptions",
            Self::Horary => "horary",
            Self::Midpoints => "midpoints",
            Self::FixedStars => "fixed-stars",
        }
    }
}

pub(super) struct Args<'a> {
    flags: &'a TechniqueFlags,
    years_before: Option<i64>,
    years_after: Option<i64>,
    life_cap_years: Option<i64>,
    orb: Option<f64>,
}

impl<'a> Args<'a> {
    pub(super) fn parse(flags: &'a TechniqueFlags, globals: GlobalFlags) -> Result<Self, Outcome> {
        let traceback = globals.traceback;
        Ok(Self {
            flags,
            years_before: opt_int(flags.years_before.as_deref(), "--years-before", traceback)?,
            years_after: opt_int(flags.years_after.as_deref(), "--years-after", traceback)?,
            life_cap_years: opt_int(
                flags.life_cap_years.as_deref(),
                "--life-cap-years",
                traceback,
            )?,
            orb: opt_number(flags.orb.as_deref(), "--orb", traceback)?,
        })
    }

    pub(super) fn calculate(
        self,
        command: Command,
        subject: &Subject,
        backend: &CliBackend,
        profiles: &crate::profiles::StoredProfiles<'_>,
        globals: GlobalFlags,
    ) -> Result<Model, Outcome> {
        let fail = |error| fail_with(&error, globals.traceback);
        let target = self.flags.target_date.as_deref();
        Ok(match command {
            Command::Profections => Model::Profections(
                super::ProfectionsFactory::from_subject_with_clock(
                    subject,
                    target,
                    self.years_before.unwrap_or(3),
                    self.years_after.unwrap_or(4),
                    crate::invocation_services::now_utc,
                )
                .map_err(fail)?,
            ),
            Command::Firdaria => Model::Firdaria(
                super::FirdariaFactory::from_subject_with_clock(
                    subject,
                    target,
                    self.life_cap_years.unwrap_or(120),
                    crate::invocation_services::now_utc,
                )
                .map_err(fail)?,
            ),
            Command::Receptions => Model::Receptions(
                super::MutualReceptionsFactory::from_subject(subject).map_err(fail)?,
            ),
            Command::Horary => Model::Horary(
                super::HoraryIndicatorsFactory::from_subject(subject, self.flags.moon_void)
                    .map_err(fail)?,
            ),
            Command::Midpoints => {
                let points = split_csv(Some(&self.flags.planets));
                Model::Midpoints(
                    super::MidpointFactory::compute(
                        subject,
                        points.as_deref(),
                        true,
                        self.orb.unwrap_or(1.0),
                        None,
                    )
                    .map_err(fail)?,
                )
            }
            Command::FixedStars => {
                let catalog = backend.discovery_catalog().map_err(fail)?;
                Model::Stars(
                    find_prominent_stars(
                        subject,
                        &catalog,
                        backend,
                        self.orb.unwrap_or(1.0),
                        profiles,
                    )
                    .map_err(fail)?,
                )
            }
        })
    }
}

/// Render the selected existing report model only after format admission.
pub(crate) struct Renderer {
    pub(crate) envelope: bool,
}
impl Model {
    /// Existing canonical report class used for the Source XML refusal.
    fn class(&self) -> &'static str {
        match self {
            Self::Profections(_) => "ProfectionsModel",
            Self::Firdaria(_) => "FirdariaModel",
            Self::Receptions(_) => "MutualReceptionsModel",
            Self::Horary(_) => "HoraryIndicatorsModel",
            Self::Midpoints(_) | Self::Stars(_) => "list",
        }
    }
    /// Borrow the already-computed model through the existing report union.
    fn report(&self) -> Option<crate::ReportModel<'_>> {
        Some(match self {
            Self::Profections(v) => crate::ReportModel::Profections(v),
            Self::Firdaria(v) => crate::ReportModel::Firdaria(v),
            Self::Receptions(v) => crate::ReportModel::Receptions(v),
            Self::Horary(v) => crate::ReportModel::Horary(v),
            Self::Midpoints(_) | Self::Stars(_) => return None,
        })
    }
}
impl crate::render_dispatch::RenderPayload for Renderer {
    type Error = crate::RenderRefusal;
    type Payload = Model;
    type Options = ();
    fn json_service(&self, model: &Model) -> Result<String, crate::RenderRefusal> {
        let error = |error: serde_json::Error| crate::RenderRefusal {
            cause: None,
            message: error.to_string(),
            code: crate::EXIT_UNEXPECTED,
        };
        match model {
            Model::Profections(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, &[])
            }
            Model::Firdaria(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, &[])
            }
            Model::Receptions(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, &[])
            }
            Model::Horary(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, &[])
            }
            Model::Midpoints(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, &[])
            }
            Model::Stars(value) => {
                crate::chart_output::typed_json_output(&PointList(value), self.envelope, &[])
            }
        }
        .map_err(|failure| failure.into_refusal(error))
    }
    fn text_service(&self, model: &Model, _: &()) -> Result<String, crate::RenderRefusal> {
        if let Model::Midpoints(values) = model {
            return super::list_text(values, "MidpointModel");
        }
        if let Model::Stars(values) = model {
            return super::list_text(values.iter().map(PointJson), "KerykeionPointModel");
        }
        crate::ReportGenerator::with_defaults(model.report().expect("report variant"))
            .generate_report(None, None)
            .map(crate::ensure_trailing_newline)
            .map_err(|error| {
                let error = crate::output::report_error(error);
                crate::RenderRefusal {
                    cause: None,
                    message: error.to_string(),
                    code: crate::exit_code_for(&error),
                }
            })
    }
    fn xml_service(&self, model: &Model) -> Result<String, crate::RenderRefusal> {
        if let Model::Midpoints(values) = model {
            if !values.is_empty() {
                return Ok(crate::ensure_trailing_newline(crate::to_context(
                    crate::ContextValue::Midpoints(values),
                )));
            }
            return Err(crate::RenderRefusal {
                cause: None,
                message: crate::xml_refusal("empty-list"),
                code: crate::EXIT_INVALID_INPUT,
            });
        }
        Err(crate::RenderRefusal {
            cause: None,
            message: crate::xml_refusal(model.class()),
            code: crate::EXIT_INVALID_INPUT,
        })
    }
    fn svg_service(&self, _: &Model, _: &()) -> Result<String, crate::RenderRefusal> {
        Err(crate::svg_refusal())
    }
}
