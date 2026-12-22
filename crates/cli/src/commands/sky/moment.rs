//! Sunrise, sunset and planetary-hour calculations at a resolved place.

use crate::output::subject_json::SunTimesJson;
use crate::{GlobalFlags, KerykeionError, Outcome, Path, SkyFlags, fail_with};
use kerykeion_core::sky::{
    planetary_hours::{PlanetaryHours, PlanetaryHoursFactory, PlanetaryHoursInput},
    sun_times::{SunTimes, SunTimesFactory, SunTimesInput},
};

/// Original typed numerical model, without a serialization snapshot.
pub(crate) enum Model {
    Sun(SunTimes),
    Hours(PlanetaryHours),
}
impl Model {
    /// Existing canonical class used by the XML refusal owner.
    fn class(&self) -> &'static str {
        match self {
            Self::Sun(_) => "SunTimesModel",
            Self::Hours(_) => "PlanetaryHoursModel",
        }
    }
}
/// Selected renderer services; the shared owner retains format decisions.
pub(crate) struct MomentRender {
    pub(crate) envelope: bool,
}
/// Preserve the actual checked encoder failure through the output funnel.
/// Bootstrap failures retain their cause; only JSON errors use this projection.
fn serialization(error: impl Into<crate::profiles::EnvelopeError>) -> crate::RenderRefusal {
    error.into().into_refusal(|error| crate::RenderRefusal {
        cause: None,
        message: error.to_string(),
        code: crate::EXIT_UNEXPECTED,
    })
}
impl crate::render_dispatch::RenderPayload for MomentRender {
    type Error = crate::RenderRefusal;
    type Payload = Model;
    type Options = ();
    fn json_service(&self, model: &Model) -> Result<String, crate::RenderRefusal> {
        match model {
            Model::Sun(value) => {
                crate::chart_output::typed_json_output(&SunTimesJson(value), self.envelope, &[])
            }
            Model::Hours(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, &[])
            }
        }
        .map_err(serialization)
    }
    fn text_service(&self, model: &Model, _: &()) -> Result<String, crate::RenderRefusal> {
        Self { envelope: false }.json_service(model)
    }
    fn xml_service(&self, model: &Model) -> Result<String, crate::RenderRefusal> {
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
/// Admit output after model acquisition, then invoke only its selected service.
/// Early envelope refusal precedes rendering and the existing warning/write
/// funnel; no unused view or fallback JSON value is constructed.
fn emit(
    model: &Model,
    flags: &SkyFlags,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    let format = match super::sky_format(flags, stdout_is_tty, env_format, globals.traceback) {
        Ok(v) => v,
        Err(outcome) => return outcome,
    };
    if flags.envelope && format != "json" {
        return crate::fail_with(
            &KerykeionError::InvalidConfiguration(crate::envelope_refusal(format).message),
            globals.traceback,
        );
    }
    let rendered = crate::render_dispatch::render(
        &MomentRender {
            envelope: flags.envelope,
        },
        model,
        format,
        &(),
    );
    crate::output::emit(
        rendered,
        Vec::new(),
        flags.output.as_deref(),
        crate::EmitOpts {
            envelope: flags.envelope,
            warnings_as_errors: globals.warnings_as_errors,
            traceback: globals.traceback,
        },
    )
}
#[derive(Clone, Copy)]
pub(super) enum Command {
    SunTimes,
    Hours,
}

impl Command {
    fn name(self) -> &'static str {
        match self {
            Self::SunTimes => "sun-times",
            Self::Hours => "hours",
        }
    }
}

/// Resolve the place and civil time before calling Core. Complete inline
/// coordinates and timezone take precedence over a stored profile.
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
            let name = command.name();
            let fail = |error| fail_with(&error, globals.traceback);
            let flags = super::collect_sky_flags(name, argv)?;
            let backend = super::current_backend(globals.traceback)?;
            let place = super::sky_place(
                profiles,
                &backend,
                store,
                &flags,
                name,
                true,
                globals.traceback,
            )?;
            let moment = super::sky_moment(flags.from.as_deref(), name, place.tz.as_deref())
                .map_err(fail)?;
            let tz = place.tz.as_deref().ok_or_else(|| {
                fail(KerykeionError::InternalError(
                    "native sky moment adapter: absent timezone".into(),
                ))
            })?;
            let model = match command {
                Command::SunTimes => SunTimesFactory::from_date_with_paths(
                    SunTimesInput {
                        date: [moment.year, moment.month as i32, moment.day as i32],
                        latitude: place.lat,
                        longitude: place.lng,
                        timezone: tz,
                    },
                    &backend,
                    crate::invocation_services::timezone_paths,
                )
                .map(Model::Sun),
                Command::Hours => PlanetaryHoursFactory::from_datetime_using(
                    PlanetaryHoursInput {
                        site: SunTimesInput {
                            date: [moment.year, moment.month as i32, moment.day as i32],
                            latitude: place.lat,
                            longitude: place.lng,
                            timezone: tz,
                        },
                        hour: moment.hour as i32,
                        minute: moment.minute as i32,
                    },
                    &backend,
                    crate::invocation_services::timezone_paths,
                )
                .map(Model::Hours),
            }
            .map_err(fail)?;
            Ok(emit(&model, &flags, stdout_is_tty, env_format, globals))
        };
        match run() {
            Ok(outcome) | Err(outcome) => outcome,
        }
    })
}

#[cfg(test)]
mod stored_planetary_hours_output_admission {
    use super::{Model, MomentRender};
    use crate::render_dispatch::RenderPayload;
    use kerykeion_core::sky::planetary_hours::PlanetaryHours;
    use serde_json::{Value, json};

    #[test]
    fn admitted_stored_planetary_hours_reaches_existing_moment_renderer() {
        let raw = json!({
            "date":"owned date","timezone":"owned zone","latitude":"91.5","longitude":true,
            "day_ruler":"Moon","current_index":"2147483648","current_ruler":"Sun",
            "sunrise":"2000-01-01T06:00:00Z","sunset":"2000-01-01T18:00:00Z",
            "next_sunrise":"2000-01-02T06:00:00Z",
            "hours":[{"index":"-2147483649","ruler":"Sun","is_diurnal":"off",
                "start":"2000-01-01T06:00:00Z","end":"2000-01-01T07:00:00Z"}]
        });
        let hours: PlanetaryHours = serde_json::from_value(raw).expect("stored day admission");
        let canonical = serde_json::to_value(&hours).unwrap();
        assert_eq!(canonical["current_index"], json!(2147483648_i64));
        assert_eq!(canonical["hours"][0]["index"], json!(-2147483649_i64));
        assert_eq!(canonical["hours"][0]["is_diurnal"], json!(false));
        let model = Model::Hours(hours);
        let renderer = MomentRender { envelope: false };
        for rendered in [
            renderer.json_service(&model),
            renderer.text_service(&model, &()),
        ] {
            let rendered = rendered.unwrap_or_else(|error| panic!("{}", error.message));
            assert_eq!(serde_json::from_str::<Value>(&rendered).unwrap(), canonical);
        }
        let refusal = renderer.xml_service(&model).unwrap_err();
        assert_eq!(refusal.code, crate::EXIT_INVALID_INPUT);
        assert!(
            refusal
                .message
                .contains("Unsupported model type: PlanetaryHoursModel")
        );
    }
}

#[cfg(test)]
mod stored_planetary_hours_datetime_output {
    use super::{Model, MomentRender};
    use crate::render_dispatch::RenderPayload;
    use kerykeion_core::sky::planetary_hours::PlanetaryHours;
    use serde_json::{Value, json};

    #[test]
    fn stored_plain_datetimes_reach_existing_moment_renderer_without_utc_rewrite() {
        let raw = json!({
            "date":"stored date","timezone":"stored zone","latitude":0.0,"longitude":0.0,
            "day_ruler":"Moon","current_index":1,"current_ruler":"Sun",
            "sunrise":"2000-01-01T06:00:00","sunset":"2000-01-01T18:00:00+05:45",
            "next_sunrise":946771200,
            "hours":[{"index":1,"ruler":"Sun","is_diurnal":true,
                "start":"2000-01-01","end":"2000-01-01T07:00:00-03:30"}]
        });
        let hours: PlanetaryHours = serde_json::from_value(raw).expect("stored plain datetimes");
        let canonical = serde_json::to_value(&hours).unwrap();
        assert_eq!(canonical["sunrise"], "2000-01-01T06:00:00");
        assert_eq!(canonical["sunset"], "2000-01-01T18:00:00+05:45");
        assert_eq!(canonical["next_sunrise"], "2000-01-02T00:00:00Z");
        assert_eq!(canonical["hours"][0]["start"], "2000-01-01T00:00:00");
        assert_eq!(canonical["hours"][0]["end"], "2000-01-01T07:00:00-03:30");
        let model = Model::Hours(hours);
        let renderer = MomentRender { envelope: false };
        for rendered in [
            renderer.json_service(&model),
            renderer.text_service(&model, &()),
        ] {
            let rendered = rendered.unwrap_or_else(|error| panic!("{}", error.message));
            assert_eq!(serde_json::from_str::<Value>(&rendered).unwrap(), canonical);
        }
        let refusal = renderer.xml_service(&model).unwrap_err();
        assert_eq!(refusal.code, crate::EXIT_INVALID_INPUT);
        assert!(
            refusal
                .message
                .contains("Unsupported model type: PlanetaryHoursModel")
        );
    }
}

#[cfg(test)]
mod stored_sun_times_datetime_output {
    use super::{Model, MomentRender};
    use crate::render_dispatch::RenderPayload;
    use kerykeion_core::sky::sun_times::SunTimes;
    use serde_json::{Value, json};

    #[test]
    fn stored_plain_datetimes_reach_existing_sun_renderer_without_utc_rewrite() {
        let raw = json!({
            "date":"stored date","timezone":"stored zone","latitude":0.0,"longitude":0.0,
            "sunrise":"2000-01-01T06:00:00","sunset":"2000-01-01T18:00:00+05:45",
            "solar_noon":0,"civil_dawn":"2000-01-01",
            "civil_dusk":"2000-01-01T19:00:00.123456",
            "nautical_dawn":0.25,"nautical_dusk":"2000-01-01T20:00:00-03:30",
            "astronomical_dawn":"2000-01-01T04:00:00+01:00",
            "astronomical_dusk":"2000-01-01T21:00:00Z"
        });
        let sun: SunTimes = serde_json::from_value(raw).expect("stored plain datetimes");
        let mut canonical = serde_json::to_value(&sun).unwrap();
        // Public SunTimesModel includes an absent duration explicitly; compact
        // Core serde omits it. Keep every supplied datetime spelling unchanged.
        canonical["day_length"] = Value::Null;
        for (field, expected) in [
            ("sunrise", "2000-01-01T06:00:00"),
            ("sunset", "2000-01-01T18:00:00+05:45"),
            ("solar_noon", "1970-01-01T00:00:00Z"),
            ("civil_dawn", "2000-01-01T00:00:00"),
            ("civil_dusk", "2000-01-01T19:00:00.123456"),
            ("nautical_dawn", "1970-01-01T00:00:00.250000Z"),
            ("nautical_dusk", "2000-01-01T20:00:00-03:30"),
            ("astronomical_dawn", "2000-01-01T04:00:00+01:00"),
            ("astronomical_dusk", "2000-01-01T21:00:00Z"),
        ] {
            assert_eq!(canonical[field], expected, "{field}");
        }
        let model = Model::Sun(sun);
        let renderer = MomentRender { envelope: false };
        for rendered in [
            renderer.json_service(&model),
            renderer.text_service(&model, &()),
        ] {
            let rendered = rendered.unwrap_or_else(|error| panic!("{}", error.message));
            assert_eq!(serde_json::from_str::<Value>(&rendered).unwrap(), canonical);
        }
        let refusal = renderer.xml_service(&model).unwrap_err();
        assert_eq!(refusal.code, crate::EXIT_INVALID_INPUT);
        assert!(
            refusal
                .message
                .contains("Unsupported model type: SunTimesModel")
        );
    }
}
