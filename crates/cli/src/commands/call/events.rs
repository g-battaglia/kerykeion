//! Actual event-factory acquisition before shared selected call presentation.
//! Search algorithms retain their established engine owners. This module only
//! binds checked command operands and moves original results to late output.

mod payload;
use crate::call_techniques::payload::{Acquired, Model, Product};
use kerykeion_core::foundation::systems::parse_search_zodiac;
use kerykeion_core::sky::heliacal::HeliacalObservation;
use kerykeion_core::sky::mundane_aspects::MundaneSearchOptions;
pub(crate) use payload::{EventModel, Renderer};

use crate::{
    BackendEclipses, BackendOccultations, BackendPairSpeeds, CallArgValue, CallArgs, CliBackend,
    GlobalFlags, KerykeionError, LunationFinderFactory, MundaneAspectFactory, Outcome, Path,
    PlanetaryPhenomenaFactory, RetrogradeStationFactory, SignIngressFactory, ZodiacType,
    call_int_or, call_occulted_body, call_opt_float, call_opt_float_tuple, call_opt_i32,
    call_opt_int_list, call_opt_string, call_opt_string_list, call_opt_thresholds,
    call_required_float, call_required_string, call_subject_slot, fail_with, resolve_sidereal_mode,
    search_eclipses_global, search_from_location, search_occultations_global,
    search_occultations_local, sky_provider_config,
};

/// Mirrors `commands/call.py`'s `needs_instance` arm for the heliacal pair:
/// the init `ephe_path` reaches the selected engine's native path setter,
/// like `HeliacalFactory(ephe_path)`, or retains its configuration when absent.
/// The method then runs on only the given `--param`
/// values. Emission follows the pinned `_emit` routing for these payloads:
/// a single `HeliacalEventModel` has neither a report nor a `to_context`
/// arm, so text is the pretty JSON and xml names the pinned refusal; an
/// event list renders one `# HeliacalEventModel` block per item (like
/// `technique heliacal`) with the pinned list refusal for xml.
fn acquire_heliacal(
    auto_backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<EventModel, Outcome> {
    let spec = invoked.spec.as_str();
    let backend = auto_backend;
    let julian_day = match call_required_float(spec, &invoked.kwargs, "julian_day") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let geopos = match call_opt_float_tuple(spec, &invoked.kwargs, "geopos", 3) {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let atmo = match call_opt_float_tuple(spec, &invoked.kwargs, "atmo", 4) {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let observer = match call_opt_float_tuple(spec, &invoked.kwargs, "observer", 6) {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let lat = match call_opt_float(spec, &invoked.kwargs, "lat") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let lng = match call_opt_float(spec, &invoked.kwargs, "lng") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let altitude = match call_opt_float(spec, &invoked.kwargs, "altitude") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let provider = kerykeion_core::sky::heliacal::BackendHeliacal::new(backend);
    if spec == "HeliacalFactory.next_heliacal_rising" {
        let body = call_required_string(spec, &invoked.kwargs, "planet_name_or_star")
            .map_err(|error| fail_with(&error, globals.traceback))?;
        let event = match kerykeion_core::sky::heliacal::next_heliacal_rising(
            &provider,
            julian_day,
            body.as_str(),
            HeliacalObservation {
                geopos: geopos.as_deref(),
                atmosphere: atmo.as_deref(),
                viewer: observer.as_deref(),
                latitude: lat,
                longitude: lng,
                altitude,
            },
        ) {
            Ok(event) => event,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        Ok(EventModel::Heliacal(event))
    } else {
        debug_assert_eq!(spec, "HeliacalFactory.search_events");
        let count = match call_int_or(spec, &invoked.kwargs, "count", 5) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let planets = match call_opt_string_list(spec, &invoked.kwargs, "planets") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let planet_refs: Option<Vec<&str>> = planets
            .as_deref()
            .map(|names| names.iter().map(String::as_str).collect());
        let event_types = match call_opt_int_list(spec, &invoked.kwargs, "event_types") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        // Absence and an explicit null both travel as `None` (the factory
        // default), like the pin passing its `None` through; only a given
        // list filters.
        let mut type_codes: Option<Vec<i32>> = None;
        if let Some(codes) = event_types {
            let mut converted = Vec::with_capacity(codes.len());
            for code in codes {
                match i32::try_from(code) {
                    Ok(code) => converted.push(code),
                    Err(_) => {
                        return Err(fail_with(
                            &KerykeionError::InvalidConfiguration(format!(
                                "{spec}: parameter \"event_types\" expects a list of integers, got {code:?}"
                            )),
                            globals.traceback,
                        ));
                    }
                }
            }
            type_codes = Some(converted);
        }
        let events = match kerykeion_core::sky::heliacal::search_events(
            &provider,
            julian_day,
            count,
            planet_refs.as_deref(),
            type_codes.as_deref(),
            HeliacalObservation {
                geopos: geopos.as_deref(),
                atmosphere: atmo.as_deref(),
                viewer: observer.as_deref(),
                latitude: lat,
                longitude: lng,
                altitude,
            },
        ) {
            Ok(events) => events,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        Ok(EventModel::HeliacalMany(events))
    }
}

/// Mirrors `commands/call.py`'s `needs_instance` arm for the occultation
/// pair: `OccultationFactory()` takes no init parameters (the factory is
/// stateless, like the pin), so both searches run on only the given method
/// `--param` values over the shared auto backend. Neither method takes a
/// subject slot, so any `-s`/`-S` already refused in `plan_call`.
/// Emission follows the pinned `_emit` routing for these payloads: the
/// event list renders one `# OccultationModel` block per item (like `sky
/// occultations`) with the pinned list refusal for xml.
fn acquire_occultation(
    auto_backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<EventModel, Outcome> {
    let spec = invoked.spec.as_str();
    let julian_day = match call_required_float(spec, &invoked.kwargs, "julian_day") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let target = match call_occulted_body(spec, &invoked.kwargs, "planet_id") {
        Ok(target) => target,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let count = match call_int_or(spec, &invoked.kwargs, "count", 5) {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let provider = BackendOccultations::new(auto_backend);
    let events = if spec == "OccultationFactory.search_global" {
        search_occultations_global(&provider, julian_day, &target, count)
    } else {
        debug_assert_eq!(spec, "OccultationFactory.search_local");
        let lat = match call_required_float(spec, &invoked.kwargs, "lat") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let lng = match call_required_float(spec, &invoked.kwargs, "lng") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        search_occultations_local(&provider, julian_day, &target, lat, lng, count)
    };
    let events = match events {
        Ok(events) => events,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(EventModel::Occultations(events))
}

/// Resolve the `--param zodiac_type=` / `--param sidereal_mode=` pair for
/// the eclipse `call` targets into the typed chart configuration plus the
/// verbatim strings the search factories take.
///
/// Defaults are the pinned ones (`"Tropical"` with no sidereal mode, like
/// `sky eclipses`). A non-literal zodiac string keeps the factory's
/// verbatim unknown-mode text (the `--param` coercion already refuses
/// spellings outside the pinned literal, so this arm is a backstop); an
/// unknown sidereal spelling keeps the shared CLI resolver text, so `call`
/// and `sky eclipses` refuse it identically.
pub(crate) fn call_eclipse_config(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
) -> Result<
    (
        ZodiacType,
        Option<kerykeion_core::foundation::systems::SiderealMode>,
        String,
        Option<String>,
    ),
    KerykeionError,
> {
    let zodiac_name = match call_opt_string(spec, kwargs, "zodiac_type")? {
        None => "Tropical".to_owned(),
        Some(name) => name,
    };
    let zodiac = match zodiac_name.as_str() {
        "Tropical" => ZodiacType::Tropical,
        "Sidereal" => ZodiacType::Sidereal,
        _ => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "Unknown zodiac_type: {zodiac_name:?} (expected 'Tropical' or 'Sidereal')."
            )));
        }
    };
    let sidereal_name = call_opt_string(spec, kwargs, "sidereal_mode")?;
    let sidereal = resolve_sidereal_mode(sidereal_name.as_deref())?;
    Ok((zodiac, sidereal, zodiac_name, sidereal_name))
}

/// Mirrors `commands/call.py`'s static arm for the eclipse pair:
/// `EclipseFactory` takes no init parameters and neither search takes a
/// subject slot (both are `@staticmethod`s, like the pin), so both searches
/// run on only the given method `--param` values over the shared auto
/// backend; any `-s`/`-S` already refused in `plan_call`. `start_year`
/// defaults to `None` (the search ages with the clock, like the pin),
/// `count` to 5 local / 10 global. Emission follows the pinned `_emit`
/// routing for this payload: text is the pretty JSON (like `sky eclipses`)
/// with the pinned model refusal for xml.
fn acquire_eclipse(
    auto_backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<EventModel, Outcome> {
    let spec = invoked.spec.as_str();
    let (zodiac_value, sidereal_value, zodiac_name, sidereal_name) =
        match call_eclipse_config(spec, &invoked.kwargs) {
            Ok(config) => config,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
    let start_year = match call_opt_i32(spec, &invoked.kwargs, "start_year") {
        Ok(year) => year,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let (_, admitted_mode) = parse_search_zodiac(&zodiac_name, sidereal_name.as_deref())
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let provider = BackendEclipses::new(auto_backend, zodiac_value, sidereal_value);
    let model = if spec == "EclipseFactory.search_global" {
        let count = match call_int_or(spec, &invoked.kwargs, "count", 10) {
            Ok(count) => count,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        search_eclipses_global(&provider, start_year, count, zodiac_value, admitted_mode)
    } else {
        debug_assert_eq!(spec, "EclipseFactory.search_from_location");
        let lat = match call_required_float(spec, &invoked.kwargs, "lat") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let lng = match call_required_float(spec, &invoked.kwargs, "lng") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let count = match call_int_or(spec, &invoked.kwargs, "count", 5) {
            Ok(count) => count,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        search_from_location(
            &provider,
            lat,
            lng,
            start_year,
            count,
            zodiac_value,
            admitted_mode,
        )
    };
    let model = match model {
        Ok(model) => model,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(EventModel::Eclipses(model))
}

/// Mirrors `commands/call.py`'s static arm for the lunation pair:
/// `LunationFinderFactory` takes no init parameters and neither search takes
/// a subject slot (both are `@staticmethod`s, like the pin), so both run on
/// only the given method `--param` values over the shared auto backend; any
/// `-s`/`-S` already refused in `plan_call`. `from_iso_range` needs the
/// `start_date=`/`end_date=` ISO bounds (like `sky lunations --from/--to`),
/// `from_julian_day` the `start_jd=`/`end_jd=` floats; `phases=` filters
/// (absent/null scans all four, like the pin), `zodiac_type=` defaults to
/// `"Tropical"` with the verbatim `sidereal_mode=` carried to the factory —
/// the same strings `sky lunations` passes, so `call` matches `sky`
/// byte-for-byte on agreed spellings. Emission follows the pinned `_emit`
/// routing for this payload: text is the pretty JSON (like `sky lunations`)
/// with the pinned model refusal for xml.
fn acquire_lunation(
    auto_backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<EventModel, Outcome> {
    let spec = invoked.spec.as_str();
    let phases = match call_opt_string_list(spec, &invoked.kwargs, "phases") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let phase_refs: Option<Vec<&str>> = phases
        .as_deref()
        .map(|names| names.iter().map(String::as_str).collect());
    let zodiac = match call_opt_string(spec, &invoked.kwargs, "zodiac_type") {
        Ok(None) => "Tropical".to_owned(),
        Ok(Some(name)) => name,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let sidereal = match call_opt_string(spec, &invoked.kwargs, "sidereal_mode") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let (zodiac, sidereal) =
        parse_search_zodiac(&zodiac, sidereal.as_deref()).map_err(|error| {
            fail_with(
                &KerykeionError::ApplicationError(error.to_string()),
                globals.traceback,
            )
        })?;
    let model = if spec == "LunationFinderFactory.from_iso_range" {
        let start = match call_required_string(spec, &invoked.kwargs, "start_date") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let end = match call_required_string(spec, &invoked.kwargs, "end_date") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        LunationFinderFactory::from_iso_range(
            auto_backend,
            start.as_str(),
            end.as_str(),
            phase_refs.as_deref(),
            zodiac,
            sidereal,
        )
    } else {
        debug_assert_eq!(spec, "LunationFinderFactory.from_julian_day");
        let start_jd = match call_required_float(spec, &invoked.kwargs, "start_jd") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let end_jd = match call_required_float(spec, &invoked.kwargs, "end_jd") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        LunationFinderFactory::from_julian_day(
            auto_backend,
            start_jd,
            end_jd,
            phase_refs.as_deref(),
            zodiac,
            sidereal,
        )
    };
    let model = match model {
        Ok(model) => model,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(EventModel::Lunations(model))
}

/// Mirrors `commands/call.py`'s static arm for the station quartet:
/// `RetrogradeStationFactory` takes no init parameters and none of the four
/// searches takes a subject slot (all are `@staticmethod`s, like the pin),
/// so every search runs on only the given method `--param` values over the
/// shared auto backend; any `-s`/`-S` already refused in `plan_call`.
/// `from_iso_range` / `retrograde_periods_from_iso_range` need the
/// `start_date=`/`end_date=` ISO bounds (like `sky stations --from/--to`),
/// `from_julian_day` / `retrograde_periods_from_julian_day` the
/// `start_jd=`/`end_jd=` floats; `planets=` filters (absent/null scans the
/// default Mercury..Pluto set, like the pin), `zodiac_type=` defaults to
/// `"Tropical"` with the verbatim `sidereal_mode=` carried to the factory —
/// the same strings `sky stations` passes, so `call` matches `sky`
/// byte-for-byte on agreed spellings. Emission follows the pinned `_emit`
/// routing for these payloads: text is the pretty JSON (like
/// `sky stations`) with the pinned model refusal for xml.
fn acquire_stations(
    auto_backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<EventModel, Outcome> {
    let spec = invoked.spec.as_str();
    let planets = match call_opt_string_list(spec, &invoked.kwargs, "planets") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let planet_refs: Option<Vec<&str>> = planets
        .as_deref()
        .map(|names| names.iter().map(String::as_str).collect());
    let zodiac = match call_opt_string(spec, &invoked.kwargs, "zodiac_type") {
        Ok(None) => "Tropical".to_owned(),
        Ok(Some(name)) => name,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let sidereal = match call_opt_string(spec, &invoked.kwargs, "sidereal_mode") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let (zodiac, sidereal) = parse_search_zodiac(&zodiac, sidereal.as_deref())
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let is_periods = spec == "RetrogradeStationFactory.retrograde_periods_from_iso_range"
        || spec == "RetrogradeStationFactory.retrograde_periods_from_julian_day";
    let is_iso = spec == "RetrogradeStationFactory.from_iso_range"
        || spec == "RetrogradeStationFactory.retrograde_periods_from_iso_range";
    if is_iso {
        let start = match call_required_string(spec, &invoked.kwargs, "start_date") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let end = match call_required_string(spec, &invoked.kwargs, "end_date") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        if is_periods {
            let model = match RetrogradeStationFactory::retrograde_periods_from_iso_range(
                auto_backend,
                start.as_str(),
                end.as_str(),
                planet_refs.as_deref(),
                zodiac,
                sidereal,
            ) {
                Ok(model) => model,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            return Ok(EventModel::RetrogradePeriods(model));
        }
        let model = match RetrogradeStationFactory::from_iso_range(
            auto_backend,
            start.as_str(),
            end.as_str(),
            planet_refs.as_deref(),
            zodiac,
            sidereal,
        ) {
            Ok(model) => model,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        return Ok(EventModel::Stations(model));
    }
    debug_assert!(
        spec == "RetrogradeStationFactory.from_julian_day"
            || spec == "RetrogradeStationFactory.retrograde_periods_from_julian_day"
    );
    let start_jd = match call_required_float(spec, &invoked.kwargs, "start_jd") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let end_jd = match call_required_float(spec, &invoked.kwargs, "end_jd") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    if is_periods {
        let model = match RetrogradeStationFactory::retrograde_periods_from_julian_day(
            auto_backend,
            start_jd,
            end_jd,
            planet_refs.as_deref(),
            zodiac,
            sidereal,
        ) {
            Ok(model) => model,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        return Ok(EventModel::RetrogradePeriods(model));
    }
    let model = match RetrogradeStationFactory::from_julian_day(
        auto_backend,
        start_jd,
        end_jd,
        planet_refs.as_deref(),
        zodiac,
        sidereal,
    ) {
        Ok(model) => model,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(EventModel::Stations(model))
}

/// Mirrors `commands/call.py`'s static arm for the ingress quartet:
/// `SignIngressFactory` takes no init parameters and none of the four
/// searches takes a subject slot (all are `@staticmethod`s, like the pin),
/// so every search runs on only the given method `--param` values over the
/// shared auto backend; any `-s`/`-S` already refused in `plan_call`.
/// `from_iso_range` / `sign_periods_from_iso_range` need the
/// `start_date=`/`end_date=` ISO bounds (like `sky ingresses --from/--to`),
/// `from_julian_day` / `sign_periods_from_julian_day` the
/// `start_jd=`/`end_jd=` floats; `planets=` filters (absent/null scans the
/// default Sun..Pluto set with the opt-in Moon, like the pin),
/// `zodiac_type=` defaults to `"Tropical"` with the verbatim
/// `sidereal_mode=` carried to the factory — the same strings
/// `sky ingresses` passes, so `call` matches `sky` byte-for-byte on agreed
/// spellings (a sidereal scan shifts both the signs and the instants, like
/// the pin, since the boundary moves ~24°). Emission follows the pinned
/// `_emit` routing for these payloads: text is the pretty JSON (like
/// `sky ingresses`) with the pinned model refusal for xml.
fn acquire_ingresses(
    auto_backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<EventModel, Outcome> {
    let spec = invoked.spec.as_str();
    let planets = match call_opt_string_list(spec, &invoked.kwargs, "planets") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let planet_refs: Option<Vec<&str>> = planets
        .as_deref()
        .map(|names| names.iter().map(String::as_str).collect());
    let zodiac = match call_opt_string(spec, &invoked.kwargs, "zodiac_type") {
        Ok(None) => "Tropical".to_owned(),
        Ok(Some(name)) => name,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let sidereal = match call_opt_string(spec, &invoked.kwargs, "sidereal_mode") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let (zodiac, sidereal) = parse_search_zodiac(&zodiac, sidereal.as_deref())
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let is_periods = spec == "SignIngressFactory.sign_periods_from_iso_range"
        || spec == "SignIngressFactory.sign_periods_from_julian_day";
    let is_iso = spec == "SignIngressFactory.from_iso_range"
        || spec == "SignIngressFactory.sign_periods_from_iso_range";
    if is_iso {
        let start = match call_required_string(spec, &invoked.kwargs, "start_date") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let end = match call_required_string(spec, &invoked.kwargs, "end_date") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        if is_periods {
            let model = match SignIngressFactory::sign_periods_from_iso_range(
                auto_backend,
                start.as_str(),
                end.as_str(),
                planet_refs.as_deref(),
                zodiac,
                sidereal,
            ) {
                Ok(model) => model,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            return Ok(EventModel::SignPeriods(model));
        }
        let model = match SignIngressFactory::from_iso_range(
            auto_backend,
            start.as_str(),
            end.as_str(),
            planet_refs.as_deref(),
            zodiac,
            sidereal,
        ) {
            Ok(model) => model,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        return Ok(EventModel::Ingresses(model));
    }
    debug_assert!(
        spec == "SignIngressFactory.from_julian_day"
            || spec == "SignIngressFactory.sign_periods_from_julian_day"
    );
    let start_jd = match call_required_float(spec, &invoked.kwargs, "start_jd") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let end_jd = match call_required_float(spec, &invoked.kwargs, "end_jd") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    if is_periods {
        let model = match SignIngressFactory::sign_periods_from_julian_day(
            auto_backend,
            start_jd,
            end_jd,
            planet_refs.as_deref(),
            zodiac,
            sidereal,
        ) {
            Ok(model) => model,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        return Ok(EventModel::SignPeriods(model));
    }
    let model = match SignIngressFactory::from_julian_day(
        auto_backend,
        start_jd,
        end_jd,
        planet_refs.as_deref(),
        zodiac,
        sidereal,
    ) {
        Ok(model) => model,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(EventModel::Ingresses(model))
}

/// Mirrors `commands/call.py`'s static arm for the mundane pair:
/// `MundaneAspectFactory` takes no init parameters and neither search takes
/// a subject slot (both are `@staticmethod`s, like the pin), so both run on
/// only the given method `--param` values over the shared auto backend; any
/// `-s`/`-S` already refused in `plan_call`. `from_iso_range` needs the
/// `start_date=`/`end_date=` ISO bounds (like `sky mundane --from/--to`),
/// `from_julian_day` the `start_jd=`/`end_jd=` floats; `points=` filters the
/// bodies (absent/null scans the default Sun..Pluto set with the opt-in
/// Moon, like the pin — the pinned name is `points`, not `planets`),
/// `aspects=` filters the longitude aspects (absent/null scans the five
/// Ptolemaic majors), `zodiac_type=` defaults to `"Tropical"` with the
/// verbatim `sidereal_mode=` carried to the factory — the same strings
/// `sky mundane` passes, so `call` matches `sky` byte-for-byte on agreed
/// spellings (event times are zodiac-independent, like the pin, so a
/// sidereal run keeps the instants and only shifts the longitudes/signs).
/// Emission follows the pinned `_emit` routing for these payloads: text is
/// the pretty JSON (like `sky mundane`) with the pinned model refusal
/// for xml.
fn acquire_mundane(
    auto_backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<EventModel, Outcome> {
    let spec = invoked.spec.as_str();
    let points = match call_opt_string_list(spec, &invoked.kwargs, "points") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let point_refs: Option<Vec<&str>> = points
        .as_deref()
        .map(|names| names.iter().map(String::as_str).collect());
    let aspects = match call_opt_string_list(spec, &invoked.kwargs, "aspects") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let aspect_refs: Option<Vec<&str>> = aspects
        .as_deref()
        .map(|names| names.iter().map(String::as_str).collect());
    let zodiac = match call_opt_string(spec, &invoked.kwargs, "zodiac_type") {
        Ok(None) => "Tropical".to_owned(),
        Ok(Some(name)) => name,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let sidereal = match call_opt_string(spec, &invoked.kwargs, "sidereal_mode") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let (zodiac_value, sidereal_value) =
        sky_provider_config(zodiac.as_str(), sidereal.as_deref(), globals.traceback)?;
    let provider = BackendPairSpeeds::new(auto_backend, zodiac_value, sidereal_value);
    let (_, admitted_mode) =
        parse_search_zodiac(zodiac.as_str(), sidereal.as_deref()).map_err(|error| {
            fail_with(
                &KerykeionError::ApplicationError(error.to_string()),
                globals.traceback,
            )
        })?;
    let options = MundaneSearchOptions {
        points: point_refs.as_deref(),
        aspects: aspect_refs.as_deref(),
        zodiac: zodiac_value,
        sidereal: admitted_mode,
    };
    let is_iso = spec == "MundaneAspectFactory.from_iso_range";
    if is_iso {
        let start = match call_required_string(spec, &invoked.kwargs, "start_date") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let end = match call_required_string(spec, &invoked.kwargs, "end_date") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let model = match MundaneAspectFactory::from_iso_range(
            &provider,
            start.as_str(),
            end.as_str(),
            options,
        ) {
            Ok(model) => model,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        return Ok(EventModel::Mundane(model));
    }
    debug_assert!(spec == "MundaneAspectFactory.from_julian_day");
    let start_jd = match call_required_float(spec, &invoked.kwargs, "start_jd") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let end_jd = match call_required_float(spec, &invoked.kwargs, "end_jd") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let model = match MundaneAspectFactory::from_julian_day(&provider, start_jd, end_jd, options) {
        Ok(model) => model,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(EventModel::Mundane(model))
}

/// Mirrors `commands/call.py`'s static arm for the phenomena pair:
/// `PlanetaryPhenomenaFactory` takes no init parameters (both are
/// `@staticmethod`s, like the pin). `from_subject` takes the `-s` subject
/// slot (or a `--param subject=` model-document file, like every other
/// subject slot); `from_julian_day` takes none, so any `-s`/`-S` already
/// refused in `plan_call` (like the mundane pair). Both run on only the
/// given method `--param` values over the shared auto backend: `planets=`
/// filters the nine-body vocabulary (absent/null scans all nine, like the
/// pin), and an optional `solar_phase_thresholds=` model document replaces
/// the classical 0.2833° / 8.5° / 17° defaults. Emission
/// follows the pinned `_emit` routing for this payload: text is the pretty
/// JSON (like `sky phenomena`) with the pinned model refusal for xml, so
/// `call` matches `sky` byte-for-byte on agreed spellings.
fn acquire_phenomena(
    profiles: &crate::profiles::StoredProfiles<'_>,
    auto_backend: &CliBackend,
    store: Option<&Path>,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<EventModel, Outcome> {
    let spec = invoked.spec.as_str();
    // Profile resolution precedes method binding and body operands. Keep the
    // actual resolved owner once; supplied invalid/null values still go through
    // the original subject reader, never an unwrap or a synthesized subject.
    let subject = if spec == "PlanetaryPhenomenaFactory.from_subject" {
        let store = store.ok_or_else(|| {
            fail_with(
                &KerykeionError::InternalError("phenomena subject store was not acquired".into()),
                globals.traceback,
            )
        })?;
        Some(Box::new(call_subject_slot(
            profiles,
            auto_backend,
            store,
            crate::CallSubjectSlot {
                spec,
                name: "subject",
                profile_flag: "-s",
                kwargs: &invoked.kwargs,
            },
            globals.traceback,
        )?))
    } else {
        None
    };
    if invoked
        .kwargs
        .iter()
        .any(|(_, value)| matches!(value, CallArgValue::Subject(_)))
    {
        crate::call_charts::call_required_arguments(invoked, false)
            .map_err(|error| fail_with(&error, globals.traceback))?;
    }
    let planets = match call_opt_string_list(spec, &invoked.kwargs, "planets") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let planet_refs: Option<Vec<&str>> = planets
        .as_deref()
        .map(|names| names.iter().map(String::as_str).collect());
    let thresholds = match call_opt_thresholds(spec, &invoked.kwargs) {
        Ok(thresholds) => thresholds,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    if spec == "PlanetaryPhenomenaFactory.from_julian_day" {
        let julian_day = match call_required_float(spec, &invoked.kwargs, "julian_day") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let model = match PlanetaryPhenomenaFactory::from_julian_day(
            auto_backend,
            julian_day,
            planet_refs.as_deref(),
            thresholds,
        ) {
            Ok(model) => model,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        return Ok(EventModel::Phenomena(model));
    }
    debug_assert!(spec == "PlanetaryPhenomenaFactory.from_subject");
    let subject = subject.ok_or_else(|| {
        fail_with(
            &KerykeionError::InternalError("phenomena subject owner was not acquired".into()),
            globals.traceback,
        )
    })?;
    let model = match PlanetaryPhenomenaFactory::from_subject(
        auto_backend,
        &subject,
        planet_refs.as_deref(),
        thresholds,
    ) {
        Ok(model) => model,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(EventModel::Phenomena(model))
}

/// Finite existing event owners; no prefix or unknown-target admission is added.
#[derive(Clone, Copy)]
enum Family {
    Heliacal,
    Occultation,
    Eclipse,
    Lunation,
    Stations,
    Ingresses,
    Mundane,
    Phenomena,
}
/// Select only the actual event targets already present in the native registry.
fn family(spec: &str) -> Option<Family> {
    Some(match spec {
        "HeliacalFactory.next_heliacal_rising" | "HeliacalFactory.search_events" => {
            Family::Heliacal
        }
        "OccultationFactory.search_global" | "OccultationFactory.search_local" => {
            Family::Occultation
        }
        "EclipseFactory.search_global" | "EclipseFactory.search_from_location" => Family::Eclipse,
        "LunationFinderFactory.from_iso_range" | "LunationFinderFactory.from_julian_day" => {
            Family::Lunation
        }
        "RetrogradeStationFactory.from_iso_range"
        | "RetrogradeStationFactory.from_julian_day"
        | "RetrogradeStationFactory.retrograde_periods_from_iso_range"
        | "RetrogradeStationFactory.retrograde_periods_from_julian_day" => Family::Stations,
        "SignIngressFactory.from_iso_range"
        | "SignIngressFactory.from_julian_day"
        | "SignIngressFactory.sign_periods_from_iso_range"
        | "SignIngressFactory.sign_periods_from_julian_day" => Family::Ingresses,
        "MundaneAspectFactory.from_iso_range" | "MundaneAspectFactory.from_julian_day" => {
            Family::Mundane
        }
        "PlanetaryPhenomenaFactory.from_subject" | "PlanetaryPhenomenaFactory.from_julian_day" => {
            Family::Phenomena
        }
        _ => return None,
    })
}
/// Whether this invocation belongs to the complete existing event-call family.
pub(crate) fn supports(spec: &str) -> bool {
    family(spec).is_some()
}

/// One actual plan and its original native resolution/output services.
struct Invocation<'a> {
    profiles: &'a crate::profiles::StoredProfiles<'a>,
    invoked: &'a crate::call::cli_call::InvokePlan,
    flags: &'a CallArgs,
    globals: GlobalFlags,
    stdout_is_tty: bool,
    env_format: Option<&'a str>,
    store_override: Option<&'a Path>,
}
impl Invocation<'_> {
    /// Preserve checked factory/admission errors without output preparation.
    fn fail(&self, error: KerykeionError) -> Outcome {
        fail_with(&error, self.globals.traceback)
    }

    fn run(&self) -> Result<Outcome, Outcome> {
        let model = self.acquire()?;
        self.emit(model)
    }

    fn acquire(&self) -> Result<Acquired, Outcome> {
        let spec = self.invoked.spec.as_str();
        let kind = family(spec).ok_or_else(|| {
            self.fail(KerykeionError::InternalError(
                "unsupported event-call family".into(),
            ))
        })?;
        if self.invoked.needs_instance {
            crate::call_charts::call_required_arguments(self.invoked, true)
                .map_err(|error| self.fail(error))?;
        }
        // With no supplied profile there is no earlier resolution stage.
        // Stateless/static method binding precedes backend and store services;
        // heliacal's constructor admission must complete before its method.
        if !matches!(kind, Family::Heliacal)
            && !self
                .invoked
                .kwargs
                .iter()
                .any(|(_, value)| matches!(value, CallArgValue::Subject(_)))
        {
            crate::call_charts::call_required_arguments(self.invoked, false)
                .map_err(|error| self.fail(error))?;
        }
        let mut backend = crate::current_backend(self.globals.traceback)?;
        // The instance constructor's current path precedes all method operands.
        // Its selected backend remains owned until the late emitter completes.
        if matches!(kind, Family::Heliacal)
            && let Some(path) = call_opt_string(spec, &self.invoked.kwargs, "ephe_path")
                .map_err(|e| self.fail(e))?
        {
            backend = backend
                .with_ephe_path_override(path.into())
                .map_err(|e| self.fail(e))?;
        }
        if matches!(kind, Family::Heliacal) {
            crate::call_charts::call_required_arguments(self.invoked, false)
                .map_err(|error| self.fail(error))?;
        }
        let store = if spec == "PlanetaryPhenomenaFactory.from_subject" {
            Some(crate::resolve_store(
                self.store_override,
                self.globals.traceback,
            )?)
        } else {
            None
        };
        let model = match kind {
            Family::Heliacal => acquire_heliacal(&backend, self.invoked, self.globals)?,
            Family::Occultation => acquire_occultation(&backend, self.invoked, self.globals)?,
            Family::Eclipse => acquire_eclipse(&backend, self.invoked, self.globals)?,
            Family::Lunation => acquire_lunation(&backend, self.invoked, self.globals)?,
            Family::Stations => acquire_stations(&backend, self.invoked, self.globals)?,
            Family::Ingresses => acquire_ingresses(&backend, self.invoked, self.globals)?,
            Family::Mundane => acquire_mundane(&backend, self.invoked, self.globals)?,
            Family::Phenomena => acquire_phenomena(
                self.profiles,
                &backend,
                store.as_deref(),
                self.invoked,
                self.globals,
            )?,
        };
        Ok(Acquired::new(Product::plain(Model::Events(model)), backend))
    }
    fn emit(&self, model: Acquired) -> Result<Outcome, Outcome> {
        let format = crate::resolve_format(
            self.flags.format.as_deref(),
            self.flags.output.as_deref(),
            self.env_format,
            self.stdout_is_tty,
        )
        .map_err(|error| model.forward(self.fail(error)))?;
        Ok(model.emit(format, self.flags, self.globals))
    }
}
/// Acquire the real factory result before selecting format, context or output.
/// Existing search engines, parser/casters and source error wording retain their
/// owners. Only the actual checked result and backend move to selected emission.
pub(crate) fn run(
    profiles: &crate::profiles::StoredProfiles<'_>,
    invoked: &crate::call::cli_call::InvokePlan,
    flags: &CallArgs,
    globals: GlobalFlags,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    store_override: Option<&Path>,
) -> Outcome {
    match (Invocation {
        profiles,
        invoked,
        flags,
        globals,
        stdout_is_tty,
        env_format,
        store_override,
    })
    .run()
    {
        Ok(outcome) | Err(outcome) => outcome,
    }
}
