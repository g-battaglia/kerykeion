//! Secondary progression and sampled-ephemeris acquisition over one backend.
//! Keep profile binding, constructor requiredness and sampling-ceiling errors
//! in their original stages; results remain native payload models.

use chrono::TimeZone;

use super::missing_method_args;
use super::payload::{Model, Product};
use crate::call_charts::call_required_arguments;
use crate::{
    AstrologicalPoint, CallArgValue, CliBackend, CoercedValue, EphemerisRequest, EphemerisStep,
    FixedOffset, GlobalFlags, KerykeionError, NaiveDateTime, OrbAdjustmentStrategy, Outcome, Path,
    ProgressionOptions, SeriesBound, Utc, ZodiacType, call_bool_or, call_float_or, call_int_or,
    call_kw, call_literal_or, call_opt_float, call_opt_i32, call_opt_string, call_opt_string_list,
    call_point_orb_adjustments, call_subject_slot, compute_progressed_subject,
    compute_secondary_full, create_series_subjects, fail_with, get_ephemeris_data,
    map_series_error, resolve_house_system, resolve_perspective, resolve_sidereal_mode,
};

/// Static mirror: `SecondaryProgressionFactory` takes no init parameters
/// and its `natal_subject` slot binds `-s` (a missing `-s` names the slot,
/// like every other subject slot; `plan_call` already refused a `-S`).
/// `compute` casts the progressed subject at the requested target moment
/// (exactly one of `target_iso_utc_datetime=` / `target_year=`, like the
/// pin — the factory reports the both/neither texts); `compute_full` adds
/// the progressed-to-natal cross-aspects over the same option matrix as
/// `SolarArcFactory.compute` (`active_points=`, `compute_aspects=`,
/// `aspect_orb=`, `aspects=`, `point_orb_adjustments=`,
/// `point_orb_adjustment_strategy=`), so only given params travel and
/// absent params take the library defaults. Emission follows the pinned
/// `_emit` routing for these payloads: the progressed subject renders
/// through the natal path (like `technique relocate`), while the full
/// result's text is the pretty JSON with the pinned model refusal for xml
/// (`SecondaryProgressionsResultModel` is outside the pinned
/// `to_context` supported-type list) and the chart-model refusal for svg.
pub(super) fn run_call_progressions(
    profiles: &crate::profiles::StoredProfiles<'_>,
    auto_backend: &CliBackend,
    store: &Path,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Product, Outcome> {
    let spec = invoked.spec.as_str();
    let subject = call_subject_slot(
        profiles,
        auto_backend,
        store,
        crate::CallSubjectSlot {
            spec,
            name: "natal_subject",
            profile_flag: "-s",
            kwargs: &invoked.kwargs,
        },
        globals.traceback,
    )?;
    if invoked
        .kwargs
        .iter()
        .any(|(_, value)| matches!(value, CallArgValue::Subject(_)))
    {
        call_required_arguments(invoked, false)
            .map_err(|error| fail_with(&error, globals.traceback))?;
    }
    let target_iso = match call_opt_string(spec, &invoked.kwargs, "target_iso_utc_datetime") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let target_year = match call_opt_i32(spec, &invoked.kwargs, "target_year") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let progressed_name = match call_opt_string(spec, &invoked.kwargs, "progressed_subject_name") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    if spec == "SecondaryProgressionFactory.compute" {
        let progressed = match compute_progressed_subject(
            auto_backend,
            &subject,
            target_iso.as_deref(),
            target_year,
            progressed_name.as_deref(),
        ) {
            Ok(progressed) => progressed,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        return Ok(Product::plain(Model::Subject(progressed)));
    }
    debug_assert_eq!(spec, "SecondaryProgressionFactory.compute_full");
    let points = match call_opt_string_list(spec, &invoked.kwargs, "active_points") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let compute_aspects = match call_bool_or(spec, &invoked.kwargs, "compute_aspects", true) {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let orb = match call_float_or(spec, &invoked.kwargs, "aspect_orb", 3.0) {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let aspects = match call_opt_string_list(spec, &invoked.kwargs, "aspects") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let adjustments =
        match call_point_orb_adjustments(spec, &invoked.kwargs, "point_orb_adjustments") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
    let strategy_name = match call_literal_or(
        spec,
        &invoked.kwargs,
        "point_orb_adjustment_strategy",
        "max_explicit",
    ) {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let strategy = match OrbAdjustmentStrategy::parse(strategy_name.as_str()) {
        Ok(strategy) => strategy,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let model = match compute_secondary_full(
        auto_backend,
        &subject,
        target_iso.as_deref(),
        target_year,
        progressed_name.as_deref(),
        &ProgressionOptions {
            active_points: points,
            compute_aspects,
            aspect_orb: orb,
            aspects,
            point_orb_adjustments: adjustments,
            point_orb_adjustment_strategy: strategy,
        },
    ) {
        Ok(model) => model,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(Product::plain(Model::Progressions(model)))
}

/// One required series bound from its normalized `--param` datetime
/// spelling: `plan_call` already coerced `start_datetime=`/`end_datetime=`
/// through the pin's `datetime.fromisoformat` grammar, so only the naive
/// wall-clock and the offset-aware instant spellings arrive here (a missing
/// entry is refused by the caller with the missing-argument text; any other
/// shape is invalid input, never a silent bound).
fn call_series_bound(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<SeriesBound, KerykeionError> {
    fn invalid(spec: &str, name: &str, value: &CoercedValue) -> KerykeionError {
        KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects an ISO datetime, got {value:?}"
        ))
    }
    match call_kw(kwargs, name) {
        Some(CallArgValue::Param(CoercedValue::Datetime(text))) => {
            NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f")
                .or_else(|_| NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S"))
                .map(SeriesBound::Wall)
                .map_err(|_| invalid(spec, name, &CoercedValue::Datetime(text.clone())))
        }
        Some(CallArgValue::Param(CoercedValue::AwareDatetime(text))) => {
            let body = text.as_str();
            let split = body.rfind(['+', '-']).filter(|index| *index > 10);
            let Some(index) = split else {
                return Err(invalid(
                    spec,
                    name,
                    &CoercedValue::AwareDatetime(text.clone()),
                ));
            };
            let (naive_text, offset_text) = body.split_at(index);
            let naive = NaiveDateTime::parse_from_str(naive_text, "%Y-%m-%dT%H:%M:%S%.f")
                .or_else(|_| NaiveDateTime::parse_from_str(naive_text, "%Y-%m-%dT%H:%M:%S"))
                .map_err(|_| invalid(spec, name, &CoercedValue::AwareDatetime(text.clone())))?;
            let (hours, minutes) = offset_text[1..]
                .split_once(':')
                .ok_or_else(|| invalid(spec, name, &CoercedValue::AwareDatetime(text.clone())))?;
            let sign: i32 = if offset_text.starts_with('-') { -1 } else { 1 };
            let seconds = hours
                .parse::<i32>()
                .and_then(|hours| {
                    minutes.parse::<i32>().map(|minutes| {
                        sign * (hours.checked_mul(3600).unwrap_or(0)
                            + minutes.checked_mul(60).unwrap_or(0))
                    })
                })
                .map_err(|_| invalid(spec, name, &CoercedValue::AwareDatetime(text.clone())))?;
            let offset = FixedOffset::east_opt(seconds)
                .ok_or_else(|| invalid(spec, name, &CoercedValue::AwareDatetime(text.clone())))?;
            offset
                .from_local_datetime(&naive)
                .single()
                .map(|instant| SeriesBound::Instant(instant.with_timezone(&Utc)))
                .ok_or_else(|| invalid(spec, name, &CoercedValue::AwareDatetime(text.clone())))
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Err(missing_method_args(
            "EphemerisDataFactory.__init__",
            &[name],
            crate::call::cli_targets::ParamKind::PositionalOrKeyword,
        )),
        Some(CallArgValue::Param(other)) => Err(invalid(spec, name, other)),
    }
}

/// An optional sampling-ceiling `--param` (`Some(default)` when not given,
/// `None` on explicit null which lifts that ceiling, like the pin's `None`
/// caps; a negative spelling is invalid input — the core request takes
/// `u64`, so the pin's overdrawn-cap refusal has no spelling here).
fn call_max_or(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
    default: u64,
) -> Result<Option<u64>, KerykeionError> {
    match call_kw(kwargs, name) {
        None => Ok(Some(default)),
        Some(CallArgValue::Param(CoercedValue::Null)) => Ok(None),
        Some(CallArgValue::Param(CoercedValue::Int(value))) => {
            u64::try_from(*value).map(Some).map_err(|_| {
                KerykeionError::InvalidConfiguration(format!(
                    "{spec}: parameter {name:?} expects a non-negative integer, got {value:?}"
                ))
            })
        }
        Some(CallArgValue::Param(CoercedValue::Float(value)))
            if value.fract() == 0.0 && *value >= 0.0 && *value <= u64::MAX as f64 =>
        {
            Ok(Some(*value as u64))
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a non-negative integer, got {other:?}"
        ))),
    }
}

/// Static mirror: `EphemerisDataFactory` builds from its init `--param`
/// datetimes plus only the given init values (the pin's `needs_instance`
/// arm with no subject slot, so any `-s`/`-S` already refused in
/// `plan_call`). `get_ephemeris_data` emits the lightweight per-sample
/// payloads exactly like `series ephemeris` (`# EphemerisDictModel` text
/// blocks with `as_model=true`, the whole-list JSON dump without it — the
/// pin's `render_text` list/model split — and the pinned `list` xml
/// refusal); `get_ephemeris_data_as_astrological_subjects` emits one
/// `# AstrologicalSubjectModel` report block per sample (the pin renders
/// each subject through `ReportGenerator`, like `render_payload` renders
/// one) with the same `list` refusal. Sampling ceilings keep exit 8
/// through `map_series_error`, like the series commands; a missing
/// `start_datetime=`/`end_datetime=` keeps the pin's missing-argument
/// `TypeError` text (exit 4). Numerics ride on the ephemeris series
/// conformance, no new vectors stored.
pub(super) fn run_call_ephemeris(
    auto_backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Product, Outcome> {
    let spec = invoked.spec.as_str();
    // Coercion and profile binding have already completed. Read required
    // constructor keys from the same target metadata as the invocation plan.
    let target = crate::call::cli_targets::resolve_target(spec)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    if let Some((kind, missing)) =
        crate::call::cli_call::missing_required_arguments(target.init_params, invoked)
    {
        return Err(fail_with(
            &missing_method_args(&format!("{}.__init__", target.owner), &missing, kind),
            globals.traceback,
        ));
    }
    let start = match call_series_bound(spec, &invoked.kwargs, "start_datetime") {
        Ok(bound) => bound,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let end = match call_series_bound(spec, &invoked.kwargs, "end_datetime") {
        Ok(bound) => bound,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let step_kind = match call_literal_or(spec, &invoked.kwargs, "step_type", "days") {
        Ok(kind) => kind,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let step_type = match EphemerisStep::parse(step_kind.as_str()) {
        Ok(step) => step,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let step_raw = match call_int_or(spec, &invoked.kwargs, "step", 1) {
        Ok(step) => step,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let step = match u32::try_from(step_raw).ok().filter(|step| *step > 0) {
        Some(step) => step,
        None => {
            return Err(fail_with(
                &KerykeionError::InvalidDateTime(format!(
                    "step must be a positive integer, got {step_raw}."
                )),
                globals.traceback,
            ));
        }
    };
    let lat = match call_float_or(spec, &invoked.kwargs, "lat", 51.4769) {
        Ok(lat) => lat,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let lng = match call_float_or(spec, &invoked.kwargs, "lng", 0.0005) {
        Ok(lng) => lng,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let tz = match call_opt_string(spec, &invoked.kwargs, "tz_str") {
        Ok(tz) => tz.unwrap_or_else(|| "Etc/UTC".to_owned()),
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let is_dst = match call_bool_or(spec, &invoked.kwargs, "is_dst", false) {
        Ok(flag) => flag,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let zodiac = match call_literal_or(spec, &invoked.kwargs, "zodiac_type", "Tropical") {
        Ok(zodiac) => zodiac,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let zodiac_value = match zodiac.as_str() {
        "Sidereal" => ZodiacType::Sidereal,
        _ => ZodiacType::Tropical,
    };
    let sidereal = match call_opt_string(spec, &invoked.kwargs, "sidereal_mode") {
        Ok(mode) => mode,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let sidereal_mode = match resolve_sidereal_mode(sidereal.as_deref()) {
        Ok(mode) => mode,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let houses = match call_literal_or(spec, &invoked.kwargs, "houses_system_identifier", "P") {
        Ok(houses) => houses,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let house_system = match resolve_house_system(Some(houses.as_str())) {
        Ok(system) => system,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let perspective = match call_literal_or(
        spec,
        &invoked.kwargs,
        "perspective_type",
        "Apparent Geocentric",
    ) {
        Ok(perspective) => perspective,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let perspective_value = match resolve_perspective(Some(perspective.as_str())) {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let max_days = match call_max_or(spec, &invoked.kwargs, "max_days", 730) {
        Ok(cap) => cap,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let max_hours = match call_max_or(spec, &invoked.kwargs, "max_hours", 8760) {
        Ok(cap) => cap,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let max_minutes = match call_max_or(spec, &invoked.kwargs, "max_minutes", 525600) {
        Ok(cap) => cap,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let custom_t0 = match call_opt_float(spec, &invoked.kwargs, "custom_ayanamsa_t0") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let custom_ayan_t0 = match call_opt_float(spec, &invoked.kwargs, "custom_ayanamsa_ayan_t0") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let point_names = match call_opt_string_list(spec, &invoked.kwargs, "active_points") {
        Ok(names) => names,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let active_points = match point_names {
        None => None,
        Some(names) => {
            let mut parsed = Vec::with_capacity(names.len());
            for name in &names {
                match AstrologicalPoint::parse(name) {
                    Ok(point) => parsed.push(point),
                    Err(error) => return Err(fail_with(&error, globals.traceback)),
                }
            }
            Some(parsed)
        }
    };
    let active_fixed_stars = match call_opt_string_list(spec, &invoked.kwargs, "active_fixed_stars")
    {
        Ok(stars) => stars,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let altitude = match call_opt_float(spec, &invoked.kwargs, "altitude") {
        Ok(altitude) => altitude,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let calculate_dignities =
        match call_bool_or(spec, &invoked.kwargs, "calculate_dignities", false) {
            Ok(flag) => flag,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
    let as_model = match call_bool_or(spec, &invoked.kwargs, "as_model", false) {
        Ok(flag) => flag,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let mut request = EphemerisRequest {
        start,
        end,
        step_type,
        step,
        is_dst,
        calculate_dignities,
        ..EphemerisRequest::default()
    };
    request.lat = lat;
    request.lng = lng;
    request.tz_str = tz;
    request.zodiac_type = zodiac_value;
    request.sidereal_mode = sidereal_mode;
    if let Some(system) = house_system {
        request.houses_system = system;
    }
    if let Some(perspective) = perspective_value {
        request.perspective_type = perspective;
    }
    request.max_days = max_days;
    request.max_hours = max_hours;
    request.max_minutes = max_minutes;
    request.custom_ayanamsa_t0 = custom_t0;
    request.custom_ayanamsa_ayan_t0 = custom_ayan_t0;
    request.active_points = active_points;
    request.active_fixed_stars = active_fixed_stars;
    request.altitude = altitude;
    if spec == "EphemerisDataFactory.iter_ephemeris_data" {
        kerykeion_core::techniques::ephemeris::build_series(&request)
            .map_err(|error| map_series_error(&error, globals.traceback))?;
        return Ok(Product::plain(Model::SampleIterator));
    }
    if spec == "EphemerisDataFactory.get_ephemeris_data" {
        let samples = match get_ephemeris_data(auto_backend, &request) {
            Ok(samples) => samples,
            Err(error) => return Err(map_series_error(&error, globals.traceback)),
        };
        return Ok(Product::plain(Model::Samples { samples, as_model }));
    }
    debug_assert_eq!(
        spec,
        "EphemerisDataFactory.get_ephemeris_data_as_astrological_subjects"
    );
    let subjects = match create_series_subjects(auto_backend, &request) {
        Ok(subjects) => subjects,
        Err(error) => return Err(map_series_error(&error, globals.traceback)),
    };
    Ok(Product::plain(Model::Subjects(subjects)))
}
