//! ACG and heliacal calculations using the selected subject and backend.

use super::{GlobalFlags, Outcome, TechniqueFlags};
use crate::call::cli_handlers::split_csv;
use crate::call::cli_technique::parse_acg_lat_range;
use crate::{CliBackend, Path, Subject, fail_with};
use kerykeion_core::sky::{
    astro_cartography::{AcgLine, AcgOptions},
    heliacal::{BackendHeliacal, HeliacalEvent, HeliacalObservation},
};

/// Existing typed factory results, retaining their native model owners.
pub(crate) enum Model {
    Acg(Vec<AcgLine>),
    Heliacal(Vec<HeliacalEvent>),
}
impl Model {
    #[cfg(test)]
    pub(crate) fn json(&self) -> Result<serde_json::Value, serde_json::Error> {
        match self {
            Self::Acg(v) => serde_json::to_value(v),
            Self::Heliacal(v) => serde_json::to_value(v),
        }
    }
    /// Borrow the actual list through the selected shared JSON output service.
    pub(crate) fn json_output(
        &self,
        envelope: bool,
        warnings: &[String],
    ) -> Result<String, crate::profiles::EnvelopeError> {
        match self {
            Self::Acg(value) => crate::chart_output::typed_json_output(value, envelope, warnings),
            Self::Heliacal(value) => {
                crate::chart_output::typed_json_output(value, envelope, warnings)
            }
        }
    }
    /// Existing canonical item class for text presentation.
    pub(crate) fn class(&self) -> &'static str {
        match self {
            Self::Acg(_) => "ACGLineModel",
            Self::Heliacal(_) => "HeliacalEventModel",
        }
    }
}
/// Selected services over the same completed ACG/heliacal list.
/// No serialization runs merely by retaining this renderer or its model.
pub(crate) struct Renderer {
    pub(crate) envelope: bool,
}
/// Preserve the existing unexpected-error category for checked serialization.
/// Bootstrap failures retain their cause; only JSON errors use this projection.
fn serialization(error: impl Into<crate::profiles::EnvelopeError>) -> crate::RenderRefusal {
    error.into().into_refusal(|error| crate::RenderRefusal {
        cause: None,
        message: error.to_string(),
        code: crate::EXIT_UNEXPECTED,
    })
}
impl crate::render_dispatch::RenderPayload for Renderer {
    type Error = crate::RenderRefusal;
    type Payload = Model;
    type Options = ();
    fn json_service(&self, model: &Model) -> Result<String, Self::Error> {
        model.json_output(self.envelope, &[]).map_err(serialization)
    }
    fn text_service(&self, model: &Model, _: &()) -> Result<String, Self::Error> {
        match model {
            Model::Acg(items) => super::list_text(items, model.class()),
            Model::Heliacal(items) => super::list_text(items, model.class()),
        }
    }
    fn xml_service(&self, _: &Model) -> Result<String, Self::Error> {
        Err(crate::RenderRefusal {
            cause: None,
            message: crate::xml_refusal("list"),
            code: crate::EXIT_INVALID_INPUT,
        })
    }
    fn svg_service(&self, _: &Model, _: &()) -> Result<String, Self::Error> {
        Err(crate::svg_refusal())
    }
}
#[derive(Clone, Copy)]
pub(super) enum Command {
    Acg,
    Heliacal,
}

impl Command {
    fn name(self) -> &'static str {
        match self {
            Self::Acg => "acg",
            Self::Heliacal => "heliacal",
        }
    }
}

struct Args<'a> {
    flags: &'a TechniqueFlags,
    step: Option<f64>,
    count: Option<i64>,
}

struct HeliacalRequest {
    day: f64,
    latitude: f64,
    longitude: f64,
    altitude: f64,
    count: i64,
    planets: Option<Vec<String>>,
}

impl<'a> Args<'a> {
    fn parse(flags: &'a TechniqueFlags, traceback: bool) -> Result<Self, Outcome> {
        Ok(Self {
            flags,
            step: super::opt_number(flags.step.as_deref(), "--step", traceback)?,
            count: super::opt_int(flags.count.as_deref(), "--count", traceback)?,
        })
    }

    fn acg_options(&self) -> kerykeion_core::foundation::error::Result<AcgOptions> {
        let band = parse_acg_lat_range(self.flags.lat_range.as_deref())?;
        let defaults = AcgOptions::default();
        Ok(AcgOptions {
            step: self.step.unwrap_or(defaults.step),
            lat_range: band.unwrap_or(defaults.lat_range),
            planets: split_csv(Some(&self.flags.planets)),
            ..defaults
        })
    }

    fn heliacal_request(&self, subject: &Subject) -> HeliacalRequest {
        HeliacalRequest {
            day: subject.julian_day,
            latitude: subject.lat,
            longitude: subject.lng,
            altitude: subject.altitude.filter(|value| *value != 0.).unwrap_or(0.),
            count: self.count.unwrap_or(5),
            planets: split_csv(Some(&self.flags.planets)),
        }
    }

    fn calculate(
        &self,
        command: Command,
        subject: &Subject,
        backend: &CliBackend,
    ) -> kerykeion_core::foundation::error::Result<Model> {
        match command {
            Command::Acg => {
                let options = self.acg_options()?;
                super::AstroCartographyFactory::compute(backend, subject, &options).map(Model::Acg)
            }
            Command::Heliacal => {
                let request = self.heliacal_request(subject);
                let provider = BackendHeliacal::new(backend);
                let names = request
                    .planets
                    .as_ref()
                    .map(|names| names.iter().map(String::as_str).collect::<Vec<_>>());
                super::search_heliacal_events(
                    &provider,
                    request.day,
                    request.count,
                    names.as_deref(),
                    None,
                    HeliacalObservation {
                        latitude: Some(request.latitude),
                        longitude: Some(request.longitude),
                        altitude: Some(request.altitude),
                        ..HeliacalObservation::default()
                    },
                )
                .map(Model::Heliacal)
            }
        }
    }
}

/// Acquire the profile before validating search geometry. Format resolution
/// follows computation, and acquisition diagnostics remain on the invocation.
pub(super) fn run(
    command: Command,
    argv: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        let run = || -> Result<Outcome, Outcome> {
            let flags = super::collect_technique_flags(command.name(), argv)?;
            let args = Args::parse(&flags, globals.traceback)?;
            let backend = super::current_backend(globals.traceback)?;
            let subject = super::cast_stored_subject(
                profiles,
                &backend,
                store,
                flags.profile.as_deref(),
                command.name(),
                "-s",
                globals.traceback,
            )?;
            let model = args
                .calculate(command, &subject, &backend)
                .map_err(|error| fail_with(&error, globals.traceback))?;
            let format =
                super::technique_format(&flags, stdout_is_tty, env_format, globals.traceback)?;
            Ok(super::emit_technique(
                &model,
                format,
                &flags,
                globals,
                Vec::new(),
            ))
        };
        match run() {
            Ok(outcome) | Err(outcome) => outcome,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A canonical synthetic subject; neither construction nor consumers query ephemerides.
    fn subject() -> Subject {
        let mut value = serde_json::json!({
            "name":"Synthetic","city":"Test","nation":"XX","lng":12.5,"lat":41.9,
            "altitude":-5.,"tz_str":"Etc/UTC","iso_formatted_local_datetime":"2000-01-01T12:00:00",
            "iso_formatted_utc_datetime":"2000-01-01T12:00:00+00:00","julian_day":2451545.,
            "day_of_week":"Saturday","zodiac_type":"Tropical","houses_system_identifier":"P",
            "houses_system_name":"Placidus","perspective_type":"Apparent Geocentric",
            "year":2000,"month":1,"day":1,"hour":12,"minute":0,
            "houses_names_list":[],"active_points":[]
        });
        for (number, name) in [
            "first_house",
            "second_house",
            "third_house",
            "fourth_house",
            "fifth_house",
            "sixth_house",
            "seventh_house",
            "eighth_house",
            "ninth_house",
            "tenth_house",
            "eleventh_house",
            "twelfth_house",
        ]
        .iter()
        .enumerate()
        {
            let point = kerykeion_core::foundation::angles::point_from_degree(
                number as f64 * 30.,
                name,
                kerykeion_core::foundation::points::PointType::House,
            )
            .unwrap();
            value[*name] = serde_json::to_value(point).unwrap();
        }
        serde_json::from_value(value).unwrap()
    }
    #[test]
    fn search_requests_preserve_geometry_zero_count_and_point_order() {
        let flags = TechniqueFlags {
            step: Some("2".into()),
            lat_range: Some("-1_0,20".into()),
            count: Some("0".into()),
            planets: vec!["Sun, Moon".into()],
            ..Default::default()
        };
        let args = Args::parse(&flags, false).unwrap();
        let acg = args.acg_options().unwrap();
        let expected = ["Sun".to_owned(), "Moon".to_owned()];
        assert_eq!((acg.step, acg.lat_range), (2., (-10., 20.)));
        assert_eq!(acg.planets.as_deref(), Some(expected.as_slice()));
        let heliacal = args.heliacal_request(&subject());
        assert_eq!(
            (
                heliacal.day,
                heliacal.count,
                heliacal.latitude,
                heliacal.longitude,
                heliacal.altitude
            ),
            (2451545., 0, 41.9, 12.5, -5.)
        );
        assert_eq!(heliacal.planets.as_deref(), Some(expected.as_slice()));
    }

    #[test]
    fn invalid_latitude_band_retains_the_command_diagnostic() {
        for raw in ["1,2,bad", "1,2,3", "1,", "bad,2"] {
            let flags = TechniqueFlags {
                lat_range: Some(raw.into()),
                ..Default::default()
            };
            let args = Args::parse(&flags, false).unwrap();
            let outcome = fail_with(&args.acg_options().unwrap_err(), false);
            assert_eq!(outcome.code, crate::EXIT_INVALID_INPUT);
            assert!(
                outcome
                    .stderr
                    .contains(&format!("--lat-range needs 'min,max', got '{raw}'"))
            );
        }
    }
}
