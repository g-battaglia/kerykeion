//! Void-of-course, eclipse, phenomena and occultation calculations.

use crate::call::cli_sky::{
    check_eclipses_place, check_occultation_place, check_occultation_planet,
    check_occultation_spec, check_phenomena_spec, check_voc_moment, check_voc_range,
};
use crate::{
    BackendEclipses, BackendOccultations, GlobalFlags, KerykeionError, OccultedBody, Outcome, Path,
    PlanetaryPhenomenaFactory, SkyFlags, VoidOfCourseMoonFactory, attach_tz_offset,
    cast_stored_subject, collect_sky_flags, current_backend, fail_with, opt_int,
    search_eclipses_global, search_from_location, search_occultations_local, sky_coord, sky_moment,
    sky_place, sky_profile_tz, split_csv_opt, zodiac_kwargs,
};
use kerykeion_core::foundation::systems::parse_search_zodiac;
use kerykeion_core::sky::void_of_course::VoidOfCourseLocalMoment;

/// Actual acquired model variants; their inputs remain retained by shared stages.
enum Model {
    Voc(kerykeion_core::sky::void_of_course::VoidOfCourseState),
    Windows(kerykeion_core::sky::void_of_course::VoidWindows),
    Eclipses(kerykeion_core::sky::eclipses::EclipseSearchResult),
    Phenomena(kerykeion_core::sky::phenomena::PlanetaryPhenomenaCollection),
    Occultations(Vec<kerykeion_core::sky::occultations::Occultation>),
}
impl super::rendering::Payload for Model {
    /// Serialize the borrowed selected collection with Source JSON defaults.
    fn json_output(&self, envelope: bool) -> Result<String, crate::profiles::EnvelopeError> {
        match self {
            Self::Voc(model) => crate::chart_output::typed_json_output(model, envelope, &[]),
            Self::Windows(model) => crate::chart_output::typed_json_output(model, envelope, &[]),
            Self::Eclipses(model) => crate::chart_output::typed_json_output(
                &crate::output::subject_json::EclipsesJson(model),
                envelope,
                &[],
            ),
            Self::Phenomena(model) => crate::chart_output::typed_json_output(model, envelope, &[]),
            Self::Occultations(model) => {
                crate::chart_output::typed_json_output(model, envelope, &[])
            }
        }
    }
    fn class(&self) -> &'static str {
        match self {
            Self::Voc(_) => "VoidOfCourseMoonModel",
            Self::Windows(_) => "VoidOfCourseWindowsCollectionModel",
            Self::Eclipses(_) => "EclipseSearchResultModel",
            Self::Phenomena(_) => "PlanetaryPhenomenaCollectionModel",
            Self::Occultations(_) => "list",
        }
    }
    /// Label individual occultations and print other collections as ordered JSON.
    fn text_output(&self) -> Result<String, crate::RenderRefusal> {
        match self {
            Self::Occultations(items) => crate::list_text(items, "OccultationModel"),
            _ => self
                .json_output(false)
                .map_err(super::rendering::serialization),
        }
    }
}
#[derive(Clone, Copy)]
pub(super) enum Command {
    Voc,
    Eclipses,
    Phenomena,
    Occultations,
}

impl Command {
    fn name(self) -> &'static str {
        match self {
            Self::Voc => "voc",
            Self::Eclipses => "eclipses",
            Self::Phenomena => "phenomena",
            Self::Occultations => "occultations",
        }
    }
}

struct Services<'a> {
    profiles: &'a crate::profiles::StoredProfiles<'a>,
    store: &'a Path,
    stdout_is_tty: bool,
    env_format: Option<&'a str>,
    globals: GlobalFlags,
}

impl Services<'_> {
    fn fail(&self, error: KerykeionError) -> Outcome {
        fail_with(&error, self.globals.traceback)
    }

    fn invalid(&self, message: &str) -> Outcome {
        self.fail(KerykeionError::InvalidConfiguration(message.to_owned()))
    }

    fn emit(&self, flags: &SkyFlags, model: &Model) -> Outcome {
        super::rendering::emit(
            model,
            flags,
            self.stdout_is_tty,
            self.env_format,
            self.globals,
        )
    }

    fn voc(&self, flags: &SkyFlags) -> Result<Outcome, Outcome> {
        let options = zodiac_kwargs(flags.zodiac.as_deref(), flags.sidereal_mode.as_deref())
            .map_err(|error| self.fail(error))?;
        let zodiac = options.zodiac_type.as_deref().unwrap_or("Tropical");
        let (zodiac, sidereal) = parse_search_zodiac(zodiac, options.sidereal_mode.as_deref())
            .map_err(|error| self.fail(KerykeionError::ApplicationError(error.to_string())))?;
        let backend = current_backend(self.globals.traceback)?;
        let zone = sky_profile_tz(
            self.profiles,
            &backend,
            self.store,
            flags,
            "voc",
            self.globals.traceback,
        )?;
        let tz = zone.as_deref();
        let model = if let Some(end) = flags.to.as_deref() {
            check_voc_range(flags.from.is_some(), true).map_err(|message| self.invalid(message))?;
            let start = flags
                .from
                .as_deref()
                .expect("a VOC range requires its start bound");
            let start = attach_tz_offset(start, tz, "voc").map_err(|error| self.fail(error))?;
            let end = attach_tz_offset(end, tz, "voc").map_err(|error| self.fail(error))?;
            VoidOfCourseMoonFactory::from_iso_range(&backend, &start, &end, zodiac, sidereal)
                .map(Model::Windows)
        } else {
            check_voc_moment(tz.is_some()).map_err(|message| self.invalid(message))?;
            let moment =
                sky_moment(flags.from.as_deref(), "voc", tz).map_err(|error| self.fail(error))?;
            let tz = tz.expect("a VOC moment requires a timezone");
            VoidOfCourseMoonFactory::from_datetime(
                &backend,
                VoidOfCourseLocalMoment {
                    year: moment.year,
                    month: moment.month as i32,
                    day: moment.day as i32,
                    hour: moment.hour as i32,
                    minute: moment.minute as i32,
                    zone: tz,
                },
                zodiac,
                sidereal,
            )
            .map(Model::Voc)
        }
        .map_err(|error| self.fail(error))?;
        Ok(self.emit(flags, &model))
    }

    fn eclipses(&self, flags: &SkyFlags) -> Result<Outcome, Outcome> {
        check_eclipses_place(flags.lat.is_some(), flags.lng.is_some())
            .map_err(|message| self.invalid(message))?;
        let options = zodiac_kwargs(flags.zodiac.as_deref(), flags.sidereal_mode.as_deref())
            .map_err(|error| self.fail(error))?;
        let zodiac = options.zodiac_type.as_deref().unwrap_or("Tropical");
        let sidereal = options.sidereal_mode.as_deref();
        let backend = current_backend(self.globals.traceback)?;
        let place = if flags.lat.is_some() || flags.profile.is_some() {
            let place_flags = SkyFlags {
                profile: flags.profile.clone(),
                lat: flags.lat.clone(),
                lng: flags.lng.clone(),
                ..SkyFlags::default()
            };
            Some(sky_place(
                self.profiles,
                &backend,
                self.store,
                &place_flags,
                "eclipses",
                false,
                self.globals.traceback,
            )?)
        } else {
            None
        };
        let raw_year = flags.start_year.as_deref();
        let year = opt_int(raw_year, "--start-year", self.globals.traceback)?
            .map(i32::try_from)
            .transpose()
            .map_err(|_| {
                Outcome::fail(
                    &format!(
                        "subject flag {:?} expects a 32-bit year, got {:?}",
                        "--start-year",
                        raw_year.unwrap_or_default()
                    ),
                    crate::EXIT_INVALID_INPUT,
                )
            })?;
        let count = opt_int(flags.count.as_deref(), "--count", self.globals.traceback)?;
        let (zodiac_value, mode) =
            super::sky_provider_config(zodiac, sidereal, self.globals.traceback)?;
        let provider = BackendEclipses::new(&backend, zodiac_value, mode);
        let model = if let Some(place) = place {
            search_from_location(
                &provider,
                place.lat,
                place.lng,
                year,
                count.unwrap_or(5),
                zodiac_value,
                mode,
            )
        } else {
            search_eclipses_global(&provider, year, count.unwrap_or(10), zodiac_value, mode)
        }
        .map(Model::Eclipses)
        .map_err(|error| self.fail(error))?;
        Ok(self.emit(flags, &model))
    }

    fn phenomena(&self, flags: &SkyFlags) -> Result<Outcome, Outcome> {
        let profile = flags.profile.as_deref();
        check_phenomena_spec(profile.is_some_and(|profile| !profile.is_empty()))
            .map_err(|msg| self.invalid(msg))?;
        let backend = current_backend(self.globals.traceback)?;
        let subject = cast_stored_subject(
            self.profiles,
            &backend,
            self.store,
            profile,
            "phenomena",
            "-s",
            self.globals.traceback,
        )?;
        let points = split_csv_opt(&flags.planets);
        let names = points
            .as_ref()
            .map(|names| names.iter().map(String::as_str).collect::<Vec<_>>());
        let model =
            PlanetaryPhenomenaFactory::from_subject(&backend, &subject, names.as_deref(), None)
                .map(Model::Phenomena)
                .map_err(|error| self.fail(error))?;
        Ok(self.emit(flags, &model))
    }

    fn occultations(&self, flags: &SkyFlags) -> Result<Outcome, Outcome> {
        let profile = flags.profile.as_deref();
        let planet = flags.planet.as_deref();
        check_occultation_spec(profile.is_some_and(|profile| !profile.is_empty()))
            .map_err(|msg| self.invalid(msg))?;
        check_occultation_planet(planet.is_some()).map_err(|msg| self.invalid(msg))?;
        check_occultation_place(flags.lat.is_some(), flags.lng.is_some())
            .map_err(|msg| self.invalid(msg))?;
        let backend = current_backend(self.globals.traceback)?;
        let subject = cast_stored_subject(
            self.profiles,
            &backend,
            self.store,
            profile,
            "occultations",
            "-s",
            self.globals.traceback,
        )?;
        let target = OccultedBody::from(planet.expect("an occultation requires a planet"));
        // Both components may be supplied by the already resolved subject.
        let lat = sky_coord(flags.lat.as_deref(), "--lat", self.globals.traceback)?
            .unwrap_or(subject.lat);
        let lng = sky_coord(flags.lng.as_deref(), "--lng", self.globals.traceback)?
            .unwrap_or(subject.lng);
        let count =
            opt_int(flags.count.as_deref(), "--count", self.globals.traceback)?.unwrap_or(5);
        let model = search_occultations_local(
            &BackendOccultations::new(&backend),
            subject.julian_day,
            &target,
            lat,
            lng,
            count,
        )
        .map(Model::Occultations)
        .map_err(|error| self.fail(error))?;
        Ok(self.emit(flags, &model))
    }
}

/// Parse command arguments and keep profile diagnostics attached to output.
pub(super) fn run_with_warning_output(
    command: Command,
    argv: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        let flags = match collect_sky_flags(command.name(), argv) {
            Ok(flags) => flags,
            Err(outcome) => return outcome,
        };
        let services = Services {
            profiles,
            store,
            stdout_is_tty,
            env_format,
            globals,
        };
        let result = match command {
            Command::Voc => services.voc(&flags),
            Command::Eclipses => services.eclipses(&flags),
            Command::Phenomena => services.phenomena(&flags),
            Command::Occultations => services.occultations(&flags),
        };
        match result {
            Ok(outcome) | Err(outcome) => outcome,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admission_precedes_format_and_profile_acquisition() {
        let store = std::env::temp_dir().join("unread-sky-selection-profile-home");
        for (command, extra, expected) in [
            (Command::Voc, vec![], "voc at a moment needs --tz"),
            (
                Command::Eclipses,
                vec!["--lat", "1"],
                "eclipses needs both --lat and --lng",
            ),
            (Command::Phenomena, vec![], "phenomena needs -s <profile>"),
            (
                Command::Occultations,
                vec![],
                "occultations needs -s <profile>",
            ),
            (
                Command::Occultations,
                vec!["-s", "absent"],
                "occultations needs --planet",
            ),
        ] {
            let mut args = vec!["--format".to_owned(), "wat".to_owned()];
            args.extend(extra.into_iter().map(str::to_owned));
            let name = command.name();
            let outcome = run_with_warning_output(
                command,
                &args,
                &store,
                false,
                None,
                GlobalFlags::default(),
                None,
            );
            assert_eq!(
                outcome.code,
                crate::EXIT_INVALID_INPUT,
                "{name}: {}",
                outcome.stderr
            );
            assert!(
                outcome.stderr.contains(expected),
                "{name}: {}",
                outcome.stderr
            );
            assert!(!outcome.stderr.contains("unknown format"));
            assert!(!outcome.stderr.contains("not found"));
        }
    }

    #[test]
    fn actual_occultation_list_keeps_selected_presentation_contract() {
        let model = Model::Occultations(vec![]);
        let flags = SkyFlags {
            format: Some("json".into()),
            ..SkyFlags::default()
        };
        let outcome =
            super::super::rendering::emit(&model, &flags, false, None, GlobalFlags::default());
        assert_eq!(outcome.code, 0);
        assert_eq!(outcome.stdout, "[]\n");
        let flags = SkyFlags {
            format: Some("xml".into()),
            ..SkyFlags::default()
        };
        let outcome =
            super::super::rendering::emit(&model, &flags, false, None, GlobalFlags::default());
        assert_eq!(outcome.code, crate::EXIT_INVALID_INPUT);
        assert!(outcome.stderr.contains("list"));
        let flags = SkyFlags {
            format: Some("text".into()),
            envelope: true,
            output: Some("/missing-parent/never-created/out.txt".into()),
            ..SkyFlags::default()
        };
        let outcome =
            super::super::rendering::emit(&model, &flags, false, None, GlobalFlags::default());
        assert_eq!(outcome.code, crate::EXIT_INVALID_INPUT);
        assert!(outcome.stderr.contains("--envelope"));
        assert!(!outcome.stderr.contains("missing-parent"));
    }
}
