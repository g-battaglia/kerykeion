//! Selected techniques over stored subjects and their typed Core options.

use super::{GlobalFlags, KerykeionError, Outcome, TechniqueFlags, opt_int, opt_number};
use crate::call::cli_handlers::{aspect_names, choose, parse_aspects, split_csv};
use crate::call::cli_technique::{
    check_directions_aspects, check_relocate_place, check_solar_arc_targets, check_zr_levels,
};
use crate::output::subject_json::PlanetaryNodesJson;
use crate::{
    CliBackend, Path, PlanetaryNodesFactory, Subject, cast_stored_subject,
    compute_primary_directions, compute_solar_arc, fail_with, relocate_subject,
};
use kerykeion_core::analysis::house_comparison::{HouseComparison, HouseComparisonFactory};
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::sky::planetary_nodes::PlanetaryNodesCollection;
use kerykeion_core::techniques::primary_directions::{
    PrimaryDirection, PrimaryDirectionOptions, RateKey,
};
use kerykeion_core::techniques::progressions::{SolarArcOptions, SolarArcResult};
use kerykeion_core::techniques::zodiacal_releasing::{ZodiacalReleasing, ZodiacalReleasingFactory};

/// Actual checked factory results, retaining their canonical native owners.
pub(crate) enum Model {
    Zr(ZodiacalReleasing),
    Nodes(PlanetaryNodesCollection),
    SolarArc(SolarArcResult),
    House(HouseComparison),
    Directions(Vec<PrimaryDirection>),
}
#[derive(Clone, Copy)]
pub(super) enum Command {
    Zr,
    Nodes,
    SolarArc,
    HouseComparison,
    Directions,
    Relocate,
}

impl Command {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Zr => "zr",
            Self::Nodes => "nodes",
            Self::SolarArc => "solar-arc",
            Self::HouseComparison => "house-comparison",
            Self::Directions => "directions",
            Self::Relocate => "relocate",
        }
    }
}

pub(super) struct Args<'a> {
    flags: &'a TechniqueFlags,
    levels: Option<i64>,
    life_cap_years: Option<i64>,
    target_year: Option<i64>,
    aspect_orb: Option<f64>,
    max_years: Option<f64>,
    new_lat: Option<f64>,
    new_lng: Option<f64>,
}

pub(super) enum Payload {
    Model(Model),
    Subject(Box<Subject>),
}

impl<'a> Args<'a> {
    pub(super) fn parse(flags: &'a TechniqueFlags, globals: GlobalFlags) -> Result<Self, Outcome> {
        let traceback = globals.traceback;
        Ok(Self {
            flags,
            levels: opt_int(flags.levels.as_deref(), "--levels", traceback)?,
            life_cap_years: opt_int(
                flags.life_cap_years.as_deref(),
                "--life-cap-years",
                traceback,
            )?,
            target_year: opt_int(flags.target_year.as_deref(), "--target-year", traceback)?,
            aspect_orb: opt_number(flags.aspect_orb.as_deref(), "--aspect-orb", traceback)?,
            max_years: opt_number(flags.max_years.as_deref(), "--max-years", traceback)?,
            new_lat: opt_number(flags.new_lat.as_deref(), "--new-lat", traceback)?,
            new_lng: opt_number(flags.new_lng.as_deref(), "--new-lng", traceback)?,
        })
    }

    pub(super) fn calculate(
        self,
        command: Command,
        backend: &CliBackend,
        profiles: &crate::profiles::StoredProfiles<'_>,
        store: &Path,
        globals: GlobalFlags,
    ) -> Result<Payload, Outcome> {
        let fail = |error| fail_with(&error, globals.traceback);
        let invalid =
            |message: &str| fail(KerykeionError::InvalidConfiguration(message.to_owned()));
        let subject = cast_stored_subject(
            profiles,
            backend,
            store,
            self.flags.profile.as_deref(),
            command.name(),
            "-s",
            globals.traceback,
        )?;
        let model = match command {
            Command::Zr => {
                let levels = check_zr_levels(self.levels).map_err(invalid)?.unwrap_or(2);
                let lot = choose(self.flags.lot.as_deref(), &["fortune", "spirit"], "lot")
                    .map_err(fail)?;
                Model::Zr(
                    ZodiacalReleasingFactory::from_subject(
                        &subject,
                        lot.as_deref().unwrap_or("fortune"),
                        levels,
                        self.flags.target_date.as_deref(),
                        self.life_cap_years.unwrap_or(100),
                    )
                    .map_err(fail)?,
                )
            }
            Command::Nodes => {
                let method = choose(
                    self.flags.method.as_deref(),
                    &["mean", "osculating"],
                    "method",
                )
                .map_err(fail)?;
                let points = split_csv(Some(&self.flags.planets));
                let names = points
                    .as_ref()
                    .map(|names| names.iter().map(String::as_str).collect::<Vec<_>>());
                Model::Nodes(
                    PlanetaryNodesFactory::from_subject(
                        backend,
                        &subject,
                        method.as_deref().unwrap_or("mean"),
                        names.as_deref(),
                    )
                    .map_err(fail)?,
                )
            }
            Command::SolarArc => {
                let target = self.flags.target_iso.as_deref();
                check_solar_arc_targets(self.target_year.is_some() || target.is_some())
                    .map_err(invalid)?;
                let active_points = split_csv(Some(&self.flags.planets));
                let parsed = parse_aspects(Some(&self.flags.aspects)).map_err(fail)?;
                let aspects = aspect_names(parsed.as_deref(), "solar arc").map_err(fail)?;
                let year = self
                    .target_year
                    .map(|value| {
                        i32::try_from(value).map_err(|_| {
                            invalid(&format!(
                                "subject flag \"--target-year\" expects a year, got {value:?}"
                            ))
                        })
                    })
                    .transpose()?;
                let defaults = SolarArcOptions::default();
                let options = SolarArcOptions {
                    active_points,
                    compute_aspects: self
                        .flags
                        .compute_aspects
                        .unwrap_or(defaults.compute_aspects),
                    aspect_orb: self.aspect_orb.unwrap_or(defaults.aspect_orb),
                    aspects,
                    ..defaults
                };
                Model::SolarArc(
                    compute_solar_arc(backend, &subject, target, year, &options).map_err(fail)?,
                )
            }
            Command::HouseComparison => {
                let second = cast_stored_subject(
                    profiles,
                    backend,
                    store,
                    self.flags.subject2.as_deref(),
                    command.name(),
                    "-S",
                    globals.traceback,
                )?;
                let points = split_csv(Some(&self.flags.planets))
                    .map(|points| {
                        points
                            .iter()
                            .map(|name| AstrologicalPoint::parse(name))
                            .collect::<kerykeion_core::foundation::error::Result<Vec<_>>>()
                    })
                    .transpose()
                    .map_err(fail)?;
                let factory =
                    HouseComparisonFactory::new(&subject, &second, points).map_err(fail)?;
                Model::House(factory.get_house_comparison().map_err(fail)?)
            }
            Command::Directions => {
                let parsed = parse_aspects(Some(&self.flags.aspects)).map_err(fail)?;
                let aspects =
                    aspect_names(parsed.as_deref(), "primary directions").map_err(fail)?;
                check_directions_aspects(aspects.as_deref()).map_err(fail)?;
                let rate = choose(self.flags.rate.as_deref(), &["ptolemy", "naibod"], "rate")
                    .map_err(fail)?;
                let defaults = PrimaryDirectionOptions::default();
                let rate_key = rate
                    .as_deref()
                    .map(RateKey::parse)
                    .transpose()
                    .map_err(fail)?
                    .unwrap_or(defaults.rate_key);
                let options = PrimaryDirectionOptions {
                    max_years: self.max_years.unwrap_or(defaults.max_years),
                    rate_key,
                    aspects,
                };
                Model::Directions(
                    compute_primary_directions(backend, &subject, &options).map_err(fail)?,
                )
            }
            Command::Relocate => {
                let coordinates = self.new_lat.zip(self.new_lng);
                check_relocate_place(coordinates.is_some()).map_err(invalid)?;
                let (lat, lng) =
                    coordinates.expect("the coordinate check requires both relocation coordinates");
                let city = self
                    .flags
                    .new_city
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Relocated");
                let nation = self.flags.new_nation.as_deref().unwrap_or("");
                let subject = relocate_subject(
                    backend,
                    &subject,
                    lat,
                    lng,
                    city,
                    Some(nation),
                    self.flags.new_tz.as_deref(),
                )
                .map_err(fail)?;
                return Ok(Payload::Subject(Box::new(subject)));
            }
        };
        Ok(Payload::Model(model))
    }
}

pub(crate) struct Renderer {
    pub(crate) envelope: bool,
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
            Model::Zr(value) => crate::chart_output::typed_json_output(value, self.envelope, &[]),
            Model::Nodes(value) => crate::chart_output::typed_json_output(
                &PlanetaryNodesJson(value),
                self.envelope,
                &[],
            ),
            Model::SolarArc(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, &[])
            }
            Model::House(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, &[])
            }
            Model::Directions(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, &[])
            }
        }
        .map_err(|failure| failure.into_refusal(error))
    }
    fn text_service(&self, model: &Model, _: &()) -> Result<String, crate::RenderRefusal> {
        if let Model::Directions(values) = model {
            return super::list_text(values, "PrimaryDirectionModel");
        }
        if let Model::Zr(value) = model {
            return crate::ReportGenerator::with_defaults(crate::ReportModel::ZodiacalReleasing(
                value,
            ))
            .generate_report(None, None)
            .map(crate::ensure_trailing_newline)
            .map_err(|error| {
                let error = crate::output::report_error(error);
                crate::RenderRefusal {
                    cause: None,
                    message: error.to_string(),
                    code: crate::exit_code_for(&error),
                }
            });
        }
        Self { envelope: false }.json_service(model)
    }
    fn xml_service(&self, model: &Model) -> Result<String, crate::RenderRefusal> {
        match model {
            Model::Directions(_) => Err(crate::RenderRefusal {
                cause: None,
                message: crate::xml_refusal("list"),
                code: crate::EXIT_INVALID_INPUT,
            }),
            Model::House(value) => Ok(crate::ensure_trailing_newline(crate::to_context(
                crate::ContextValue::HouseComparison(value),
            ))),
            Model::SolarArc(value) => Ok(crate::ensure_trailing_newline(crate::to_context(
                crate::ContextValue::SolarArc(value),
            ))),
            Model::Zr(_) => Err(crate::RenderRefusal {
                cause: None,
                message: crate::xml_refusal("ZodiacalReleasingModel"),
                code: crate::EXIT_INVALID_INPUT,
            }),
            Model::Nodes(_) => Err(crate::RenderRefusal {
                cause: None,
                message: crate::xml_refusal("PlanetaryNodesCollectionModel"),
                code: crate::EXIT_INVALID_INPUT,
            }),
        }
    }
    fn svg_service(&self, _: &Model, _: &()) -> Result<String, crate::RenderRefusal> {
        Err(crate::svg_refusal())
    }
}
