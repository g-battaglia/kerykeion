//! Existing native range/frame/sampling services for the shared command stages.
//!
//! Requests retain the current core configuration and selected backend. Sampling
//! and transit calculations stay in their established factory owners.

use super::{SeriesArgs, SeriesCommand, series_bound, series_stride};
use crate::{
    CliBackend, EphemerisRequest, EphemerisStep, GlobalFlags, IsoMoment, Outcome, StepType,
    Subject, TransitsFactory, TransitsRequest, ZodiacType, cast_stored_subject,
    check_transits_flags, choose, create_series_subjects, current_backend, fail_with,
    get_ephemeris_data, map_series_error, opt_int, resolve_house_system, resolve_sidereal_mode,
    sampling_kwargs, series_range, sky_coord,
};

/// A command's actual computed model; no display snapshot is prepared here.
pub(crate) enum Model {
    Ephemeris(Vec<kerykeion_core::techniques::ephemeris::EphemerisSample>),
    Moments(kerykeion_core::techniques::transits::TransitsRange),
    Events(Box<kerykeion_core::techniques::transits::TransitEventsRange>),
}

/// Profile diagnostics, traceback and presentation for one invocation.
pub(super) struct SeriesServices<'a> {
    pub(super) profiles: &'a crate::profiles::StoredProfiles<'a>,
    pub(super) stdout_is_tty: bool,
    pub(super) env_format: Option<&'a str>,
    pub(super) globals: GlobalFlags,
}

type Range = (IsoMoment, IsoMoment, StepType, i64);

impl SeriesServices<'_> {
    pub(super) fn run(
        &self,
        command: SeriesCommand<'_>,
        flags: &SeriesArgs,
    ) -> Result<Outcome, Outcome> {
        if matches!(command, SeriesCommand::Transits { .. }) {
            self.transit_flags(flags)?;
        }
        let range = self.range(flags, command.name())?;
        match command {
            SeriesCommand::Ephemeris => {
                let request = self.ephemeris_request(flags, range)?;
                let backend = current_backend(self.globals.traceback)?;
                let model = self.ephemeris(&backend, &request)?;
                Ok(self.emit(flags, &model, None))
            }
            SeriesCommand::Transits { store } => {
                let backend = current_backend(self.globals.traceback)?;
                let natal = cast_stored_subject(
                    self.profiles,
                    &backend,
                    store,
                    flags.profile.as_deref(),
                    "transits",
                    "-s",
                    self.globals.traceback,
                )?;
                let request = self.transit_request(flags, range, &natal)?;
                let factory = self.transit_factory(&backend, &request, &natal)?;
                let model = if flags.events {
                    self.transit_events(flags, &backend, &factory)?
                } else {
                    self.transit_moments(flags, &factory)?
                };
                Ok(self.emit(flags, &model, Some(&natal)))
            }
        }
    }

    fn transit_flags(&self, flags: &SeriesArgs) -> Result<(), Outcome> {
        check_transits_flags(
            flags.refine,
            flags.events,
            flags.include_subjects,
            flags.calculate_dignities,
        )
        .map_err(|error| fail_with(&error, self.globals.traceback))
    }
    fn range(&self, flags: &SeriesArgs, command: &str) -> Result<Range, Outcome> {
        let step = opt_int(flags.step.as_deref(), "--step", self.globals.traceback)?;
        series_range(
            command,
            flags.from.as_deref(),
            flags.to.as_deref(),
            flags.step_type.as_deref(),
            step,
        )
        .map_err(|error| fail_with(&error, self.globals.traceback))
    }
    fn transit_request(
        &self,
        flags: &SeriesArgs,
        range: Range,
        natal: &Subject,
    ) -> Result<EphemerisRequest, Outcome> {
        let (start_moment, end_moment, step_kind, step_n) = range;
        let sampling = sampling_kwargs(step_kind, step_n, flags.no_limit);
        let start = series_bound(start_moment)
            .map_err(|error| fail_with(&error, self.globals.traceback))?;
        let end =
            series_bound(end_moment).map_err(|error| fail_with(&error, self.globals.traceback))?;
        let step =
            series_stride(step_n).map_err(|error| fail_with(&error, self.globals.traceback))?;
        let mut request = EphemerisRequest {
            start,
            end,
            step_type: native_step(step_kind),
            step,
            lat: natal.lat,
            lng: natal.lng,
            tz_str: natal.tz_str.clone(),
            zodiac_type: natal.zodiac_type,
            sidereal_mode: natal.sidereal_mode,
            houses_system: natal.houses_system_identifier,
            perspective_type: natal.perspective_type,
            custom_ayanamsa_t0: natal.custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0: natal.custom_ayanamsa_ayan_t0,
            calculate_dignities: flags.calculate_dignities,
            ..EphemerisRequest::default()
        };
        if sampling.lift_ceiling {
            request.max_days = None;
            request.max_hours = None;
            request.max_minutes = None;
        }
        Ok(request)
    }

    fn ephemeris_request(
        &self,
        flags: &SeriesArgs,
        range: Range,
    ) -> Result<EphemerisRequest, Outcome> {
        let (start_moment, end_moment, step_kind, step_n) = range;
        let sampling = sampling_kwargs(step_kind, step_n, flags.no_limit);
        let lat = sky_coord(flags.lat.as_deref(), "--lat", self.globals.traceback)?;
        let lng = sky_coord(flags.lng.as_deref(), "--lng", self.globals.traceback)?;
        let zodiac = choose(flags.zodiac.as_deref(), &["Tropical", "Sidereal"], "zodiac")
            .map_err(|error| fail_with(&error, self.globals.traceback))?;
        let zodiac_type = match zodiac.as_deref() {
            Some("Sidereal") => ZodiacType::Sidereal,
            _ => ZodiacType::Tropical,
        };
        let sidereal_mode = resolve_sidereal_mode(flags.sidereal_mode.as_deref())
            .map_err(|error| fail_with(&error, self.globals.traceback))?;
        let houses = resolve_house_system(flags.houses.as_deref())
            .map_err(|error| fail_with(&error, self.globals.traceback))?;
        let start = series_bound(start_moment)
            .map_err(|error| fail_with(&error, self.globals.traceback))?;
        let end =
            series_bound(end_moment).map_err(|error| fail_with(&error, self.globals.traceback))?;
        let step =
            series_stride(step_n).map_err(|error| fail_with(&error, self.globals.traceback))?;
        let mut request = EphemerisRequest {
            start,
            end,
            step_type: native_step(step_kind),
            step,
            zodiac_type,
            sidereal_mode,
            calculate_dignities: flags.calculate_dignities,
            ..EphemerisRequest::default()
        };
        if let Some(lat) = lat {
            request.lat = lat;
        }
        if let Some(lng) = lng {
            request.lng = lng;
        }
        if let Some(tz) = flags.tz.clone() {
            request.tz_str = tz;
        }
        if let Some(houses) = houses {
            request.houses_system = houses;
        }
        if sampling.lift_ceiling {
            request.max_days = None;
            request.max_hours = None;
            request.max_minutes = None;
        }
        Ok(request)
    }
    /// Compute the prepared interval and retain canonical ephemeris models.
    ///
    /// Preserve sampler dates, units, order and diagnostics, then materialize
    /// each model's absent fixed-star ring as an empty list. Existing rings
    /// remain intact. Sampler failures use the command's checked error mapping.
    fn ephemeris(
        &self,
        backend: &CliBackend,
        request: &EphemerisRequest,
    ) -> Result<Model, Outcome> {
        get_ephemeris_data(backend, request)
            .map(|mut samples| {
                // The command requests canonical models, like as_model=true.
                for sample in &mut samples {
                    sample.apply_model_defaults();
                }
                Model::Ephemeris(samples)
            })
            .map_err(|error| map_series_error(&error, self.globals.traceback))
    }
    fn transit_factory(
        &self,
        backend: &CliBackend,
        request: &EphemerisRequest,
        natal: &Subject,
    ) -> Result<TransitsFactory, Outcome> {
        let points = create_series_subjects(backend, request)
            .map_err(|error| map_series_error(&error, self.globals.traceback))?;
        TransitsFactory::new_with_warnings(
            natal.clone(),
            points,
            TransitsRequest::default(),
            &mut |message| self.profiles.diagnostic(&format!("WARNING:root:{message}")),
        )
        .map_err(|error| fail_with(&error, self.globals.traceback))
    }
    fn transit_events(
        &self,
        flags: &SeriesArgs,
        backend: &CliBackend,
        factory: &TransitsFactory,
    ) -> Result<Model, Outcome> {
        let refinement_backend = flags
            .refine
            .then_some(backend as &dyn kerykeion_core::backend::PositionService);
        let result = factory.transit_events_with_log(refinement_backend, 21, &|level, message| {
            self.profiles.transit_log(level, message)
        });
        result
            .map(|model| Model::Events(Box::new(model)))
            .map_err(|error| fail_with(&error, self.globals.traceback))
    }
    fn transit_moments(
        &self,
        flags: &SeriesArgs,
        factory: &TransitsFactory,
    ) -> Result<Model, Outcome> {
        let log = |level, message: &str| self.profiles.transit_log(level, message);
        let runtime = kerykeion_core::techniques::transits::TransitRuntime {
            log: Some(&log),
            ..Default::default()
        };
        factory
            .transit_moments_with(flags.include_subjects, &runtime)
            .map(Model::Moments)
            .map_err(|error| fail_with(&error, self.globals.traceback))
    }
    fn emit(&self, flags: &SeriesArgs, model: &Model, natal: Option<&Subject>) -> Outcome {
        super::rendering::emit(
            model,
            natal,
            flags,
            self.stdout_is_tty,
            self.env_format,
            self.globals,
        )
    }
}

/// Project the already validated step spelling to the existing sampler enum.
fn native_step(step: StepType) -> EphemerisStep {
    match step {
        StepType::Days => EphemerisStep::Days,
        StepType::Hours => EphemerisStep::Hours,
        StepType::Minutes => EphemerisStep::Minutes,
    }
}
