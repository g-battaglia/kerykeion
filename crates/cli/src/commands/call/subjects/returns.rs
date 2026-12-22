//! Solar, lunar, heliocentric and lunar-node return acquisition.

use crate::call_charts::call_required_arguments;
use crate::{
    CallArgValue, CliBackend, CoercedValue, GlobalFlags, KerykeionError, Outcome, Path,
    ReturnFactory, ReturnLocation, ReturnOptions, call_bool_or, call_int_or, call_kw,
    call_opt_float, call_opt_string, call_opt_string_list, call_required_float, call_required_i32,
    call_required_string, fail_with, resolve_sidereal_mode,
};

use super::{payload::Model, supplied_subject};

/// Read the required, case-sensitive `Solar` or `Lunar` method parameter.
/// Missing/null values and invalid spellings retain their invalid-input errors;
/// a subject bound to this non-subject slot remains an internal error.
fn call_required_return_type(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
) -> Result<String, KerykeionError> {
    match call_kw(kwargs, "return_type") {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => {
            Err(KerykeionError::InvalidConfiguration(format!(
                "{spec} needs --param return_type=<Solar|Lunar> for required parameter 'return_type'"
            )))
        }
        Some(CallArgValue::Param(CoercedValue::Str(kind)))
            if kind == "Solar" || kind == "Lunar" =>
        {
            Ok(kind.clone())
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter \"return_type\""
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter \"return_type\" expects one of Solar, Lunar, got {other:?}"
        ))),
    }
}

/// Read a required civil month in 1–12 without truncating an out-of-range value.
/// Missing, non-integer and range failures retain the parameter-specific errors.
fn call_required_month(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
) -> Result<u8, KerykeionError> {
    let month_raw = call_required_i32(spec, kwargs, "month")?;
    match u8::try_from(month_raw) {
        Ok(month) if (1..=12).contains(&month) => Ok(month),
        _ => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter \"month\" expects a month 1-12, got {month_raw:?}"
        ))),
    }
}

/// Resolve the natal chart, construct its return factory, then bind the search.
///
/// The existing offline-location and enrichment options are admitted in order.
/// Online resolution is refused with its existing default; custom ayanamsa
/// epochs come from the natal chart. Absent nakshatra ayanamsa inherits that
/// chart's setting, while explicit null selects the uncorrected division.
/// Solar/lunar searches require a return type, heliocentric searches require a
/// planet name, and lunar-node searches take neither. Date, ISO and Julian-day
/// entry points retain their original factory calls, seed values and defaults.
/// The result keeps the natal chart for its existing warning/rendering owner.
///
/// # Errors
/// Profile and constructor failures precede method-requiredness failures,
/// including the date method's separate keyword-only return-type requirement.
/// Unsupported online/enrichment options and search errors keep their messages.
pub(super) fn acquire_returns(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Model, Outcome> {
    let spec = invoked.spec.as_str();
    let natal = supplied_subject(profiles, backend, store, invoked, "subject", "-s", globals)?;
    call_required_arguments(invoked, true).map_err(|error| fail_with(&error, globals.traceback))?;
    let natal = natal.expect("required subject acquired before return constructor binding");
    match call_bool_or(spec, &invoked.kwargs, "online", true) {
        Ok(false) => {}
        Ok(true) => {
            return Err(fail_with(
                &KerykeionError::InvalidConfiguration(
                    "online resolution needs the network: the injectable GeoNames service is sealed in this binary; rerun offline with explicit coordinates.".to_owned(),
                ),
                globals.traceback,
            ));
        }
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    }
    let city = match call_opt_string(spec, &invoked.kwargs, "city") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let nation = match call_opt_string(spec, &invoked.kwargs, "nation") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let lng = match call_opt_float(spec, &invoked.kwargs, "lng") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let lat = match call_opt_float(spec, &invoked.kwargs, "lat") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let tz_str = match call_opt_string(spec, &invoked.kwargs, "tz_str") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let altitude = match call_opt_float(spec, &invoked.kwargs, "altitude") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let location =
        match ReturnLocation::offline(lng, lat, tz_str.as_deref(), city, nation, altitude) {
            Ok(location) => location,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
    for key in ["custom_ayanamsa_t0", "custom_ayanamsa_ayan_t0"] {
        if !matches!(
            call_kw(&invoked.kwargs, key),
            None | Some(CallArgValue::Param(CoercedValue::Null))
        ) {
            return Err(fail_with(
                &KerykeionError::InvalidConfiguration(format!(
                    "{spec} takes {key} from the -s natal subject; pass it at profile creation instead."
                )),
                globals.traceback,
            ));
        }
    }
    let active_fixed_stars = match call_opt_string_list(spec, &invoked.kwargs, "active_fixed_stars")
    {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let calculate_dignities =
        match call_bool_or(spec, &invoked.kwargs, "calculate_dignities", false) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
    let calculate_nakshatra =
        match call_bool_or(spec, &invoked.kwargs, "calculate_nakshatra", false) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
    // Absent inherits the natal setting; only an explicit null opts into
    // the legacy uncorrected division, like the pin's sentinel.
    let nakshatra_ayanamsa: Option<Option<kerykeion_core::foundation::systems::SiderealMode>> =
        match call_kw(&invoked.kwargs, "nakshatra_ayanamsa") {
            None => None,
            Some(CallArgValue::Param(CoercedValue::Null)) => Some(None),
            Some(CallArgValue::Param(CoercedValue::Str(mode))) => {
                match resolve_sidereal_mode(Some(mode.as_str())) {
                    Ok(resolved) => Some(resolved),
                    Err(error) => return Err(fail_with(&error, globals.traceback)),
                }
            }
            Some(CallArgValue::Subject(_)) => {
                return Err(fail_with(
                    &KerykeionError::InternalError(format!(
                        "call target {spec} bound a subject to non-subject parameter \"nakshatra_ayanamsa\""
                    )),
                    globals.traceback,
                ));
            }
            Some(other) => {
                return Err(fail_with(
                    &KerykeionError::InvalidConfiguration(format!(
                        "{spec}: parameter \"nakshatra_ayanamsa\" expects a sidereal mode, got {other:?}"
                    )),
                    globals.traceback,
                ));
            }
        };
    for key in [
        "calculate_gauquelin",
        "calculate_nutation",
        "calculate_local_space",
    ] {
        match call_bool_or(spec, &invoked.kwargs, key, false) {
            Ok(false) => {}
            Ok(true) => {
                return Err(fail_with(
                    &KerykeionError::InvalidConfiguration(format!(
                        "{spec} enables {key}: that enrichment has no offline construction path; drop the parameter."
                    )),
                    globals.traceback,
                ));
            }
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        }
    }
    let factory = match ReturnFactory::new(
        natal.as_ref().clone(),
        location,
        false,
        ReturnOptions {
            active_fixed_stars,
            calculate_dignities,
            calculate_nakshatra,
            nakshatra_ayanamsa,
        },
    ) {
        Ok(factory) => factory,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    call_required_arguments(invoked, false)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let is_helio = spec == "PlanetaryReturnFactory.next_heliocentric_return_from_year"
        || spec == "PlanetaryReturnFactory.next_heliocentric_return_from_date"
        || spec == "PlanetaryReturnFactory.next_heliocentric_return"
        || spec == "PlanetaryReturnFactory.next_heliocentric_return_from_iso_formatted_time";
    let is_node = spec == "PlanetaryReturnFactory.next_lunar_node_crossing"
        || spec == "PlanetaryReturnFactory.next_lunar_node_crossing_from_year"
        || spec == "PlanetaryReturnFactory.next_lunar_node_crossing_from_date"
        || spec == "PlanetaryReturnFactory.next_lunar_node_crossing_from_iso_formatted_time";
    // Solar/lunar searches take `return_type=`; heliocentric ones take
    // `planet_name=` instead (the pin has no `return_type` there), and the
    // lunar-node searches take neither (like the pin), so the unused
    // spellings stay empty and never reach the factory.
    let return_type = if is_helio || is_node {
        String::new()
    } else {
        match call_required_return_type(spec, &invoked.kwargs) {
            Ok(kind) => kind,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        }
    };
    let planet_name = if is_helio {
        match call_required_string(spec, &invoked.kwargs, "planet_name") {
            Ok(name) => Some(name),
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        }
    } else {
        None
    };
    let model = if spec == "PlanetaryReturnFactory.next_return_from_year" {
        let year = match call_required_i32(spec, &invoked.kwargs, "year") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        factory.next_return_from_year(backend, year, return_type.as_str())
    } else if spec == "PlanetaryReturnFactory.next_return_from_month_and_year" {
        let year = match call_required_i32(spec, &invoked.kwargs, "year") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let month = match call_required_month(spec, &invoked.kwargs) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        factory.next_return_from_month_and_year(backend, year, month, return_type.as_str())
    } else if spec == "PlanetaryReturnFactory.next_return_from_iso_formatted_time" {
        let iso = match call_required_string(spec, &invoked.kwargs, "iso_formatted_time") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let backwards = match call_bool_or(spec, &invoked.kwargs, "backwards", false) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        factory.next_return_from_iso(backend, iso.as_str(), return_type.as_str(), backwards)
    } else if spec == "PlanetaryReturnFactory.next_heliocentric_return_from_year" {
        let year = match call_required_i32(spec, &invoked.kwargs, "year") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let planet = planet_name.as_deref().unwrap_or("");
        factory.next_heliocentric_return_from_year(backend, planet, year)
    } else if spec == "PlanetaryReturnFactory.next_heliocentric_return" {
        let start_jd = match call_required_float(spec, &invoked.kwargs, "start_jd") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let backwards = match call_bool_or(spec, &invoked.kwargs, "backwards", false) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let planet = planet_name.as_deref().unwrap_or("");
        factory.next_heliocentric_return(backend, planet, start_jd, backwards)
    } else if spec == "PlanetaryReturnFactory.next_heliocentric_return_from_iso_formatted_time" {
        let iso = match call_required_string(spec, &invoked.kwargs, "iso_formatted_time") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let backwards = match call_bool_or(spec, &invoked.kwargs, "backwards", false) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let planet = planet_name.as_deref().unwrap_or("");
        factory.next_heliocentric_return_from_iso(backend, planet, iso.as_str(), backwards)
    } else if spec == "PlanetaryReturnFactory.next_heliocentric_return_from_date" {
        let year = match call_required_i32(spec, &invoked.kwargs, "year") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let month = match call_required_month(spec, &invoked.kwargs) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let day_raw = match call_int_or(spec, &invoked.kwargs, "day", 1) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let day: u8 = match u8::try_from(day_raw) {
            Ok(day) if (1..=31).contains(&day) => day,
            _ => {
                return Err(fail_with(
                    &KerykeionError::InvalidConfiguration(format!(
                        "{spec}: parameter \"day\" expects a day 1-31, got {day_raw:?}"
                    )),
                    globals.traceback,
                ));
            }
        };
        let backwards = match call_bool_or(spec, &invoked.kwargs, "backwards", false) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let planet = planet_name.as_deref().unwrap_or("");
        factory.next_heliocentric_return_from_date(backend, planet, year, month, day, backwards)
    } else if spec == "PlanetaryReturnFactory.next_lunar_node_crossing" {
        let start_jd = match call_required_float(spec, &invoked.kwargs, "start_jd") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let backwards = match call_bool_or(spec, &invoked.kwargs, "backwards", false) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        factory.next_lunar_node_crossing(backend, start_jd, backwards)
    } else if spec == "PlanetaryReturnFactory.next_lunar_node_crossing_from_year" {
        let year = match call_required_i32(spec, &invoked.kwargs, "year") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        factory.next_lunar_node_crossing_from_year(backend, year)
    } else if spec == "PlanetaryReturnFactory.next_lunar_node_crossing_from_iso_formatted_time" {
        let iso = match call_required_string(spec, &invoked.kwargs, "iso_formatted_time") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let backwards = match call_bool_or(spec, &invoked.kwargs, "backwards", false) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        factory.next_lunar_node_crossing_from_iso(backend, iso.as_str(), backwards)
    } else if spec == "PlanetaryReturnFactory.next_lunar_node_crossing_from_date" {
        let year = match call_required_i32(spec, &invoked.kwargs, "year") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let month = match call_required_month(spec, &invoked.kwargs) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let day_raw = match call_int_or(spec, &invoked.kwargs, "day", 1) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let day: u8 = match u8::try_from(day_raw) {
            Ok(day) if (1..=31).contains(&day) => day,
            _ => {
                return Err(fail_with(
                    &KerykeionError::InvalidConfiguration(format!(
                        "{spec}: parameter \"day\" expects a day 1-31, got {day_raw:?}"
                    )),
                    globals.traceback,
                ));
            }
        };
        let backwards = match call_bool_or(spec, &invoked.kwargs, "backwards", false) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        factory.next_lunar_node_crossing_from_date(backend, year, month, day, backwards)
    } else {
        debug_assert_eq!(spec, "PlanetaryReturnFactory.next_return_from_date");
        let year = match call_required_i32(spec, &invoked.kwargs, "year") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let month = match call_required_month(spec, &invoked.kwargs) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let day_raw = match call_int_or(spec, &invoked.kwargs, "day", 1) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let day: u8 = match u8::try_from(day_raw) {
            Ok(day) if (1..=31).contains(&day) => day,
            _ => {
                return Err(fail_with(
                    &KerykeionError::InvalidConfiguration(format!(
                        "{spec}: parameter \"day\" expects a day 1-31, got {day_raw:?}"
                    )),
                    globals.traceback,
                ));
            }
        };
        let backwards = match call_bool_or(spec, &invoked.kwargs, "backwards", false) {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        factory.next_return_from_date(backend, year, month, day, return_type.as_str(), backwards)
    };
    let mut model = match model {
        Ok(model) => model,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    crate::subject_presentation::recast(backend, &mut model.subject);
    Ok(Model::Return {
        model: Box::new(model),
        natal,
    })
}
