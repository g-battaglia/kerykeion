//! Canonical calculation order over a complete request.
//!
//! No civil-time, clock, environment or location resolution occurs here.
//! The caller owns the trace scope; adapters own explicitly selected data IO.

use super::assembly::{assemble_subject, classify_all_motion_states, finalize_active_points};
use super::effects::{CalculationEffect, CalculationOutcome};
use super::enrichment::{
    enrich_dignities, enrich_gauquelin, enrich_local_space, enrich_nakshatras, enrich_nutation,
    enrich_out_of_bounds,
};
use super::houses::calculate_houses;
use super::points::{
    StarMagnitudeReader, SubjectStarReader, apply_trace_provenance, calculate_arabic_parts,
    calculate_fixed_stars, calculate_opposite_points, calculate_planets, calculate_vertex,
    calculate_white_moon, completed_point_metadata, refresh_derived_provenance, trace_rows,
};
use super::preparation::{
    CalculationHooks, LiveSubjectHooks, LuminaryProjector, SubjectMappingProjector, SubjectProducer,
};
use super::request::{EnrichmentOptions, ResolvedSubjectRequest};
use super::workspace::Calculation;
use crate::backend::EphemerisBackend;
use crate::foundation::angles::calculate_moon_phase;
use crate::foundation::enums::ZodiacType;

impl Calculation {
    /// Initialize an empty result workspace from owned, resolved input.
    ///
    /// Geometry and output labels use the same configuration/instant. Defaults
    /// here are uncomputed workspace slots, never fallback astronomical values.
    fn from_request(request: ResolvedSubjectRequest) -> Self {
        let location = request.location;
        let civil = request.civil;
        let moment = request.moment;
        let config = request.config;
        // Selection retains duplicates; cap the storage hint at the finite
        // catalog. Omissions and prerequisites still follow the same pipeline.
        let point_capacity = request
            .active_points
            .len()
            .min(crate::foundation::points::AstrologicalPoint::ALL_NAMES.len());
        Self {
            name: request.name,
            city: location.city,
            nation: location.nation,
            lng: location.lng,
            lat: location.lat,
            altitude: location.altitude,
            tz_str: location.tz_str,
            year: civil.year,
            month: civil.month,
            day: civil.day,
            hour: civil.hour,
            minute: civil.minute,
            local_iso: moment.local_iso,
            utc_iso: moment.utc_iso,
            julian_day: moment.julian_day,
            day_of_week: civil.day_of_week,
            perspective: config.perspective,
            zodiac: config.zodiac_type,
            houses_system: config.houses_system,
            config,
            active_points: request.active_points,
            fixed_stars: request.fixed_stars,
            cusps: [0.0; 12],
            house_inputs: Default::default(),
            angle_houses: Vec::new(),
            vertex_longitude: 0.0,
            points: std::collections::HashMap::with_capacity(point_capacity),
            calculated: Vec::with_capacity(point_capacity),
            fixed_star_results: Vec::new(),
            warnings: Vec::new(),
            fallbacks: Vec::new(),
            is_diurnal: true,
            ayanamsa_value: None,
            gauquelin_sector_cusps: None,
            lunar_phase: None,
            ordinary_models: false,
            luminary_updates: Vec::new(),
            nutation: None,
            nakshatra_ayanamsa: None,
            nakshatra_ayanamsa_value: None,
        }
    }
}

/// Execute houses, sect, primary/derived points, stars and enrichments in order.
///
/// Houses and required positions propagate their existing failures. Sect
/// failure retains its cause while projecting the legacy diurnal assumption.
/// Effects remain available if a subsequent required calculation fails. Optional
/// points and enrichments retain their existing warning/omission rules.
/// Sidereal metadata logs at the original facade target, not this child path.
pub(super) fn execute<B: EphemerisBackend + ?Sized>(
    backend: &B,
    request: ResolvedSubjectRequest,
) -> CalculationOutcome {
    let mut observer = |_: &CalculationEffect| Ok(());
    let mut magnitude_reader = |_: &str, native| Ok(native);
    execute_configured(
        backend,
        request,
        Execution::new(&mut observer, &mut magnitude_reader),
    )
}

/// Synchronous, call-local callback configuration, never calculation state.
///
/// Each entry supplies only its exposed hooks. All absent hooks retain native
/// behavior. The caller owns the trace scope, request and backend; callbacks
/// cannot outlive this execution and no backend lock may span their invocation.
/// Configurators narrow independent borrows fieldwise, without tying their
/// public lifetimes together through invariant mutable hook aggregates.
pub struct Execution<'call> {
    observer: &'call mut (dyn FnMut(&CalculationEffect) -> crate::Result<()> + 'call),
    magnitude_reader: &'call mut StarMagnitudeReader<'call>,
    star_reader: Option<&'call mut SubjectStarReader<'call>>,
    hooks: CalculationHooks<'call, 'call, 'call>,
    live: LiveSubjectHooks<'call, 'call, 'call, 'call>,
    mapping: Option<&'call mut SubjectMappingProjector<'call>>,
    producers: Option<&'call mut (dyn SubjectProducer + 'call)>,
}

impl<'call> Execution<'call> {
    /// Start with native star sampling and no optional projection hooks.
    pub fn new(
        observer: &'call mut (dyn FnMut(&CalculationEffect) -> crate::Result<()> + 'call),
        magnitude_reader: &'call mut StarMagnitudeReader<'call>,
    ) -> Self {
        Self {
            observer,
            magnitude_reader,
            star_reader: None,
            hooks: CalculationHooks::default(),
            live: LiveSubjectHooks::default(),
            mapping: None,
            producers: None,
        }
    }

    /// Replace native star sampling only when a reader is supplied.
    pub fn with_star_reader<'reader: 'call, 'callback: 'call>(
        mut self,
        star_reader: Option<&'reader mut SubjectStarReader<'callback>>,
    ) -> Self {
        self.star_reader = star_reader.map(|reader| reader as &mut SubjectStarReader<'call>);
        self
    }

    /// Selection, cleanup and ayanamsa retain their existing stage boundaries.
    pub fn with_hooks<'selection: 'call, 'completion: 'call, 'projection: 'call>(
        mut self,
        hooks: CalculationHooks<'selection, 'completion, 'projection>,
    ) -> Self {
        self.hooks = CalculationHooks {
            star_selector: hooks
                .star_selector
                .map(|select| select as &mut (dyn FnMut() -> crate::Result<Vec<String>> + 'call)),
            star_completion: hooks
                .star_completion
                .map(|complete| complete as &mut (dyn FnMut() -> crate::Result<()> + 'call)),
            ayanamsa: hooks
                .ayanamsa
                .map(|project| project as &mut (dyn FnMut() -> crate::Result<()> + 'call)),
        };
        self
    }

    /// Preserve hook presence and flags independently of callback lifetimes.
    pub fn with_live<'points: 'call, 'callback: 'call, 'lunar: 'call, 'copy: 'call>(
        mut self,
        live: LiveSubjectHooks<'points, 'callback, 'lunar, 'copy>,
    ) -> Self {
        self.live = LiveSubjectHooks {
            luminaries: live
                .luminaries
                .map(|project| project as &mut LuminaryProjector<'call>),
            lunar: live
                .lunar
                .map(|project| project as &mut (dyn FnMut() -> crate::Result<()> + 'call)),
            model_copy: live
                .model_copy
                .map(|copy| copy as &mut super::preparation::LuminaryCopier<'call>),
            ordinary_models: live.ordinary_models,
            nakshatras: live.nakshatras,
            raw_motion: live.raw_motion,
        };
        self
    }

    /// Observe actual mapping writes, never a final fallback fill.
    pub fn with_mapping<'mapping: 'call, 'callback: 'call>(
        mut self,
        mapping: Option<&'mapping mut SubjectMappingProjector<'callback>>,
    ) -> Self {
        self.mapping = mapping.map(|project| project as &mut SubjectMappingProjector<'call>);
        self
    }

    /// Supply immediate production callbacks, including their trace protocol.
    pub fn with_producers<'producer: 'call>(
        mut self,
        producers: Option<&'producer mut dyn SubjectProducer>,
    ) -> Self {
        self.producers = producers.map(|producer| producer as &mut (dyn SubjectProducer + 'call));
        self
    }
}

/// Own effect recording for one calculation, including observer refusal.
///
/// Store each effect before notifying the caller so a failed observer cannot
/// erase the cause already delivered by the backend. The slice supplied to
/// producer trace completion is the same ordered history, not a replay buffer.
struct EffectRecorder<'call> {
    recorded: Vec<CalculationEffect>,
    observer: &'call mut (dyn FnMut(&CalculationEffect) -> crate::Result<()> + 'call),
}

impl EffectRecorder<'_> {
    fn record(&mut self, effect: CalculationEffect) -> crate::Result<()> {
        self.recorded.push(effect);
        // A successful push always leaves this final element available, even
        // when the observer subsequently returns an error.
        (self.observer)(self.recorded.last().expect("effect just recorded"))
    }
}

/// Establish house geometry and sect before selection or point production.
///
/// Project houses first. A supplied sect result bypasses the altitude lookup;
/// an ordinary altitude failure records the existing diurnal assumption before
/// observing it. Cancellation-like failures and observer errors still abort.
/// Each callback borrow ends at its original stage.
fn prepare_geometry_and_sect<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    projector: &mut Option<&mut LuminaryProjector<'_>>,
    mapping: Option<&mut SubjectMappingProjector<'_>>,
    producers: &mut Option<&mut dyn SubjectProducer>,
    ordinary_models: bool,
    effects: &mut EffectRecorder<'_>,
) -> crate::Result<()> {
    calculate_houses(backend, calc, projector, mapping, producers)?;
    if let Some(project) = projector.as_deref_mut() {
        project(&super::preparation::LuminaryEvent::Houses(calc.cusps))?;
    }
    let supplied_sect = match producers.as_deref_mut() {
        Some(producer) => producer.is_diurnal([
            calc.julian_day,
            calc.lat,
            calc.lng,
            calc.altitude.unwrap_or(0.0),
        ])?,
        None => None,
    };
    calc.is_diurnal = if let Some(diurnal) = supplied_sect {
        diurnal
    } else {
        super::preparation::sect::classify(
            || {
                // A geocentric Sun used for sect is not evidence about the
                // planetocentric Sun. Restore the point trace even on error.
                let _sect_trace = super::points::planetocentric_center_id(calc.perspective)
                    .and_then(|_| backend.begin_trace_scope());
                backend.sun_altitude(
                    calc.julian_day,
                    calc.lat,
                    calc.lng,
                    calc.altitude.unwrap_or(0.0),
                )
            },
            |sun| Ok(sun.altitude >= 0.0),
            |error| {
                if error.is_interruption() {
                    return Err(error);
                }
                effects.record(CalculationEffect::AssumedDiurnal(error))?;
                Ok(true)
            },
        )?
    };
    if ordinary_models && let Some(project) = projector.as_deref_mut() {
        project(&super::preparation::LuminaryEvent::Sect(calc.is_diurnal))?;
    }
    Ok(())
}

/// Borrow only callbacks consumed by point/star production, not the workspace.
/// Later enrichment hooks stay with the executor; producer ownership remains a
/// separate borrow because trace completion and enrichment still need it.
struct PointPhase<'call> {
    projector: Option<&'call mut LuminaryProjector<'call>>,
    magnitude_reader: &'call mut StarMagnitudeReader<'call>,
    star_reader: Option<&'call mut SubjectStarReader<'call>>,
    mapping: Option<&'call mut SubjectMappingProjector<'call>>,
    nakshatras: bool,
    observes_stars: bool,
    raw_metadata: bool,
}

/// Produce the required/derived points, stars, selection and immediate metadata.
///
/// This function returns the entire group's result without deciding whether it
/// is fatal. The executor offers that result to an entered producer trace before
/// running completion hooks; suppressing a failure never resumes skipped work
/// inside this phase. Point arithmetic and acquisition order remain local here.
fn calculate_points_and_stars<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    producers: &mut Option<&mut dyn SubjectProducer>,
    effects: &mut EffectRecorder<'_>,
    phase: PointPhase<'_>,
) -> crate::Result<()> {
    let PointPhase {
        mut projector,
        magnitude_reader,
        star_reader,
        mapping,
        nakshatras,
        observes_stars,
        raw_metadata,
    } = phase;
    let lot_filter = calc.active_points.clone();
    calculate_planets(backend, calc, &mut projector, producers)?;
    calculate_arabic_parts(backend, calc, &mut projector, producers, &lot_filter)?;
    calculate_vertex(calc, backend, &mut projector)?;
    calculate_white_moon(calc, backend, &mut projector, producers)?;
    calculate_opposite_points(calc, backend, &mut projector, producers)?;
    if nakshatras && let Some(project) = projector.as_deref_mut() {
        project(&super::preparation::LuminaryEvent::StarsBegin)?;
    }
    let (attempted, calculated) = calculate_fixed_stars(
        calc,
        backend,
        magnitude_reader,
        star_reader,
        &mut projector,
        nakshatras,
        producers,
    )?;
    if observes_stars && calculated < attempted {
        effects.record(CalculationEffect::FixedStarsIncomplete {
            attempted,
            calculated,
        })?;
    }
    if nakshatras && let Some(project) = projector {
        project(&super::preparation::LuminaryEvent::StarsComplete)?;
    }
    if let Some(project) = mapping {
        finalize_active_points(calc);
        project(&super::preparation::SubjectMappingEvent::Selection(
            calc.active_points.clone(),
        ))?;
    }
    if raw_metadata {
        complete_trace_provenance(backend, calc, producers)?;
        if let Some(producer) = producers.as_deref_mut() {
            let records = completed_point_metadata(calc);
            producer.metadata_complete(&records)?;
        }
    }
    Ok(())
}

fn complete_trace_provenance<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    producers: &mut Option<&mut dyn SubjectProducer>,
) -> crate::Result<()> {
    let trace = apply_trace_provenance(backend, calc, producers)?;
    if let (Some(trace), Some(producer)) = (trace.as_ref(), producers.as_deref_mut()) {
        producer.trace_debug(&calc.name, &mut trace_rows(calc, trace))?;
    }
    refresh_derived_provenance(calc, producers.as_deref());
    Ok(())
}

/// Execute the canonical pipeline with only the configured synchronous hooks.
///
/// Observer errors retain the recorded effect and stop the current phase.
/// Producer trace completion owns the planet-group error: it may propagate,
/// replace or suppress it. No deferred replay or callback buffering occurs.
pub(super) fn execute_configured<B: EphemerisBackend + ?Sized>(
    backend: &B,
    request: ResolvedSubjectRequest,
    execution: Execution<'_>,
) -> CalculationOutcome {
    let Execution {
        observer,
        magnitude_reader,
        star_reader,
        hooks,
        mut live,
        mut mapping,
        mut producers,
    } = execution;
    let projects_ayanamsa = hooks.ayanamsa.is_some();
    let projects_lunar = live.lunar.is_some();
    let copies_models = live.model_copy.is_some();
    let projects_mapping = mapping.is_some();
    let mut projector = live.luminaries.take();
    let observes_stars = star_reader.is_some()
        || producers
            .as_deref()
            .is_some_and(|producer| producer.presents_fixed_star_warnings());
    let options = request.enrichments.clone();
    let mut calc = Calculation::from_request(request);
    calc.ordinary_models = live.ordinary_models;
    let mut effects = EffectRecorder {
        recorded: Vec::new(),
        observer,
    };
    let result = (|| {
        // 1. Establish houses and day/night before any point or star selection.
        prepare_geometry_and_sect(
            backend,
            &mut calc,
            &mut projector,
            mapping.as_deref_mut(),
            &mut producers,
            live.ordinary_models,
            &mut effects,
        )?;
        // 2. Produce points/stars within the caller's existing trace boundary.
        if let Some(select) = hooks.star_selector {
            calc.fixed_stars = select()?;
        }
        if let Some(project) = projector.as_deref_mut() {
            project(&super::preparation::LuminaryEvent::Begin)?;
        }
        super::preparation::notify_producer(
            &mut producers,
            super::preparation::SubjectProducerEvent::WarningsBegin,
        )?;
        let raw_metadata = live.ordinary_models && producers.is_some();
        let trace_entered = if let Some(producer) = producers.as_deref_mut() {
            producer.trace_begin()?
        } else {
            false
        };
        let point_result = calculate_points_and_stars(
            backend,
            &mut calc,
            &mut producers,
            &mut effects,
            PointPhase {
                projector,
                magnitude_reader,
                star_reader,
                mapping,
                nakshatras: live.nakshatras,
                observes_stars,
                raw_metadata,
            },
        );
        if trace_entered {
            producers
                .as_deref_mut()
                .expect("entered producer trace")
                .trace_finish(point_result.err(), &effects.recorded)?;
        } else {
            point_result?;
        }
        // 3. Complete presentation callbacks before native enrichment.
        if let Some(complete) = hooks.star_completion {
            complete()?;
        }
        if let Some(project) = hooks.ayanamsa {
            project()?;
        }
        if let Some(project) = live.lunar {
            project()?;
        }
        // 4. Enrich the actual positions in their established numerical order.
        // A trace-suppressed failure never replays skipped point calculations.
        if !raw_metadata {
            complete_trace_provenance(backend, &mut calc, &mut producers)?;
        }
        if !live.ordinary_models {
            enrich_dignities(&mut calc, options.calculate_dignities)?;
        }
        if !live.nakshatras {
            enrich_nakshatras(backend, &mut calc, &options, &mut producers)?;
        }
        if !projects_mapping {
            finalize_active_points(&mut calc);
        }

        if calc.zodiac == ZodiacType::Sidereal && !projects_ayanamsa {
            calculate_sidereal_offset(backend, &mut calc, &mut effects)?;
        }
        enrich_observer_geometry(backend, &mut calc, &options, &mut producers)?;
        enrich_motion_and_copy_models(
            backend,
            &mut calc,
            &options,
            &mut producers,
            live.raw_motion,
            live.model_copy,
        )?;

        if !projects_lunar {
            calculate_lunar_summary(&mut calc, &options);
        }
        // 5. Finish motion, apply the presentation contract and assemble once.
        if !copies_models {
            classify_all_motion_states(&mut calc, backend);
        }
        clear_unpresented_provenance(&mut calc, producers.as_deref());
        Ok(assemble_subject(calc))
    })();
    CalculationOutcome {
        result,
        effects: effects.recorded,
    }
}

/// Store the sidereal rotation in degrees, or record its existing warning.
/// Cancellation and observer failures remain fatal; ordinary lookup failure
/// leaves the optional field absent. This runs after point-selection cleanup.
///
/// # Panics
/// The caller must have selected a sidereal chart, whose validated configuration
/// always contains sidereal parameters.
fn calculate_sidereal_offset<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    effects: &mut EffectRecorder<'_>,
) -> crate::Result<()> {
    let params = calc
        .config
        .sidereal_params()
        .expect("sidereal chart carries sidereal params");
    calc.ayanamsa_value = match backend.ayanamsa_in_frame(calc.julian_day, params, calc.perspective)
    {
        Ok(value) => Some(value),
        Err(error) if error.is_interruption() => return Err(error),
        Err(error) => {
            let prefix = super::preparation::effect_warnings::AYANAMSA_PREFIX;
            log::warn!(target: "kerykeion_core::subjects::subject", "{prefix}{error}");
            effects.record(CalculationEffect::AyanamsaUnavailable(error))?;
            None
        }
    };
    Ok(())
}

/// Enrich the established positions with diurnal sectors and horizon geometry.
/// The producer's current Gauquelin request is read at this stage, before local
/// space. Options are cloned only to apply that per-call selection.
fn enrich_observer_geometry<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    options: &EnrichmentOptions,
    producers: &mut Option<&mut dyn SubjectProducer>,
) -> crate::Result<()> {
    let mut gauquelin_options = options.clone();
    if let Some(producer) = producers.as_deref_mut() {
        gauquelin_options.calculate_gauquelin = producer.gauquelin_requested()?;
    }
    enrich_gauquelin(backend, calc, &gauquelin_options, producers)?;
    enrich_local_space(backend, calc, options, producers)?;
    Ok(())
}

/// Apply declination/motion fields, copy completed models, then finish nutation.
///
/// `delegate_motion` preserves the presentation path's existing ownership.
/// The model-copy callback runs after native motion classification and before
/// nutation. Its error stops the sequence without undoing earlier writes.
fn enrich_motion_and_copy_models<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    options: &EnrichmentOptions,
    producers: &mut Option<&mut dyn SubjectProducer>,
    delegate_motion: bool,
    model_copy: Option<&mut super::preparation::LuminaryCopier<'_>>,
) -> crate::Result<()> {
    let nutation_cache = if delegate_motion {
        None
    } else if producers.is_some() {
        super::enrichment::out_of_bounds_nutation_cache(backend, calc)
    } else {
        enrich_out_of_bounds(backend, calc);
        None
    };
    if model_copy.is_some() && !delegate_motion {
        classify_all_motion_states(calc, backend);
    }
    if let Some(copy) = model_copy {
        copy(&calc.luminary_updates)?;
    }
    if !delegate_motion {
        if let Some(producer) = producers.as_deref_mut() {
            super::enrichment::enrich_nutation_producing(backend, calc, nutation_cache, producer)?;
        } else {
            enrich_nutation(backend, calc, options);
        }
    }
    Ok(())
}

/// Derive the requested geocentric phase from already computed Moon/Sun degrees.
/// Missing luminaries leave the summary absent; this makes no backend call.
fn calculate_lunar_summary(calc: &mut Calculation, options: &EnrichmentOptions) {
    if options.calculate_lunar_phase
        && calc.perspective.is_earth_centred()
        && let Some(moon) = calc.get("moon")
        && let Some(sun) = calc.get("sun")
    {
        calc.lunar_phase = Some(calculate_moon_phase(moon.abs_pos, sun.abs_pos));
    }
}

/// Remove only provenance the selected public presentation does not expose.
/// Positions, ordering and computed values stay intact before model assembly.
fn clear_unpresented_provenance(calc: &mut Calculation, producer: Option<&dyn SubjectProducer>) {
    if producer.is_some_and(|producer| !producer.presents_provenance()) {
        for point in calc
            .points
            .values_mut()
            .chain(calc.fixed_star_results.iter_mut())
        {
            point.source = None;
            point.precision_class = None;
            point.ephemeris_coverage_start_jd = None;
            point.ephemeris_coverage_end_jd = None;
            point.source_reviewed = None;
        }
    }
}
