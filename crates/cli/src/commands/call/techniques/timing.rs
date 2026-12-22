//! Subject-free solar timing, planetary hours and void-of-course acquisition.
//! The dispatcher supplies the already selected backend; factories retain their
//! existing argument order, timezone services and calculation policies.

use super::payload::{Model, Product};
use crate::cmd_sky::moment::Model as MomentModel;
use crate::{
    CliBackend, GlobalFlags, KerykeionError, Outcome, PlanetaryHoursFactory, SunTimesFactory,
    VoidOfCourseMoonFactory, call_int_or, call_opt_string, call_required_float, call_required_i32,
    call_required_string, fail_with,
};
use kerykeion_core::foundation::systems::parse_search_zodiac;
use kerykeion_core::sky::{
    planetary_hours::PlanetaryHoursInput, sun_times::SunTimesInput,
    void_of_course::VoidOfCourseLocalMoment,
};

/// Static mirror: `SunTimesFactory.from_date` takes no init parameters and
/// no subject slot (a `@classmethod`, like the pin), so it runs on only the
/// given method `--param` values over the shared auto backend; any `-s`/`-S`
/// already refused in `plan_call`. `year=`/`month=`/`day=` are required
/// integers and `latitude=`/`longitude=`/`tz_str=` required values (like the
/// pin's missing-argument `TypeError` arm). Emission follows the pinned
/// `_emit` routing for this payload: text is the pretty JSON (like
/// `sky sun-times`) with the pinned model refusal for xml, so `call`
/// matches `sky` byte-for-byte on agreed spellings.
pub(super) fn run_call_sun_times(
    auto_backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Product, Outcome> {
    let spec = invoked.spec.as_str();
    debug_assert!(spec == "SunTimesFactory.from_date");
    let year = match call_required_i32(spec, &invoked.kwargs, "year") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let month = match call_required_i32(spec, &invoked.kwargs, "month") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let day = match call_required_i32(spec, &invoked.kwargs, "day") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let latitude = match call_required_float(spec, &invoked.kwargs, "latitude") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let longitude = match call_required_float(spec, &invoked.kwargs, "longitude") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let tz_str = match call_required_string(spec, &invoked.kwargs, "tz_str") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let model = match SunTimesFactory::from_date_with_paths(
        SunTimesInput {
            date: [year, month, day],
            latitude,
            longitude,
            timezone: tz_str.as_str(),
        },
        auto_backend,
        crate::invocation_services::timezone_paths,
    ) {
        Ok(model) => model,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(Product::plain(Model::Moment(MomentModel::Sun(model))))
}

/// Static mirror: `PlanetaryHoursFactory.from_datetime` takes no init
/// parameters and no subject slot (a `@classmethod`, like the pin), so it
/// runs on only the given method `--param` values over the shared auto
/// backend; any `-s`/`-S` already refused in `plan_call`.
/// `year=`/`month=`/`day=`/`hour=` are required integers (like the pin's
/// missing-argument `TypeError` arm), `minute=` defaults to `0`,
/// `latitude=`/`longitude=`/`tz_str=` are required values. Emission follows
/// the pinned `_emit` routing for this payload: text is the pretty JSON
/// (like `sky hours`) with the pinned model refusal for xml, so `call`
/// matches `sky` byte-for-byte on agreed spellings.
pub(super) fn run_call_hours(
    auto_backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Product, Outcome> {
    let spec = invoked.spec.as_str();
    debug_assert!(spec == "PlanetaryHoursFactory.from_datetime");
    let year = match call_required_i32(spec, &invoked.kwargs, "year") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let month = match call_required_i32(spec, &invoked.kwargs, "month") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let day = match call_required_i32(spec, &invoked.kwargs, "day") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let hour = match call_required_i32(spec, &invoked.kwargs, "hour") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let minute = match call_int_or(spec, &invoked.kwargs, "minute", 0) {
        Ok(value) => match i32::try_from(value) {
            Ok(number) => number,
            Err(_) => {
                return Err(fail_with(
                    &KerykeionError::InvalidConfiguration(format!(
                        "{spec}: parameter \"minute\" expects an integer, got {value:?}"
                    )),
                    globals.traceback,
                ));
            }
        },
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let latitude = match call_required_float(spec, &invoked.kwargs, "latitude") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let longitude = match call_required_float(spec, &invoked.kwargs, "longitude") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let tz_str = match call_required_string(spec, &invoked.kwargs, "tz_str") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let model = match PlanetaryHoursFactory::from_datetime_using(
        PlanetaryHoursInput {
            site: SunTimesInput {
                date: [year, month, day],
                latitude,
                longitude,
                timezone: tz_str.as_str(),
            },
            hour,
            minute,
        },
        auto_backend,
        crate::invocation_services::timezone_paths,
    ) {
        Ok(model) => model,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(Product::plain(Model::Moment(MomentModel::Hours(model))))
}

/// Static mirror: `VoidOfCourseMoonFactory` takes no init parameters and
/// no subject slot (both searches are `@classmethod`s, like the pin), so
/// both run on only the given method `--param` values over the shared auto
/// backend; any `-s`/`-S` already refused in `plan_call`. `from_datetime`
/// needs the `year=`/`month=`/`day=`/`hour=` integers (`minute=` defaults
/// to `0`, like the pin) plus the required `tz_str=` clock zone;
/// `from_iso_range` needs the `start_date=`/`end_date=` ISO bounds (like
/// `sky voc --from`/`--to`); `zodiac_type=` defaults to `"Tropical"` with
/// the verbatim `sidereal_mode=` carried to the factory — the same strings
/// `sky voc` passes, so `call` matches `sky` byte-for-byte on agreed
/// spellings. Emission follows the pinned `_emit` routing for these
/// payloads: text is the pretty JSON (like `sky voc`) with the pinned
/// model refusal for xml.
pub(super) fn run_call_voc(
    auto_backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Product, Outcome> {
    let spec = invoked.spec.as_str();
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
    if spec == "VoidOfCourseMoonFactory.from_datetime" {
        let year = match call_required_i32(spec, &invoked.kwargs, "year") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let month = match call_required_i32(spec, &invoked.kwargs, "month") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let day = match call_required_i32(spec, &invoked.kwargs, "day") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let hour = match call_required_i32(spec, &invoked.kwargs, "hour") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let minute = match call_int_or(spec, &invoked.kwargs, "minute", 0) {
            Ok(value) => match i32::try_from(value) {
                Ok(number) => number,
                Err(_) => {
                    return Err(fail_with(
                        &KerykeionError::InvalidConfiguration(format!(
                            "{spec}: parameter \"minute\" expects an integer, got {value:?}"
                        )),
                        globals.traceback,
                    ));
                }
            },
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let tz_str = match call_required_string(spec, &invoked.kwargs, "tz_str") {
            Ok(value) => value,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        let model = match VoidOfCourseMoonFactory::from_datetime(
            auto_backend,
            VoidOfCourseLocalMoment {
                year,
                month,
                day,
                hour,
                minute,
                zone: &tz_str,
            },
            zodiac,
            sidereal,
        ) {
            Ok(model) => model,
            Err(error) => return Err(fail_with(&error, globals.traceback)),
        };
        return Ok(Product::plain(Model::VoidState(model)));
    }
    debug_assert_eq!(spec, "VoidOfCourseMoonFactory.from_iso_range");
    let start = match call_required_string(spec, &invoked.kwargs, "start_date") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let end = match call_required_string(spec, &invoked.kwargs, "end_date") {
        Ok(value) => value,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    let model = match VoidOfCourseMoonFactory::from_iso_range(
        auto_backend,
        start.as_str(),
        end.as_str(),
        zodiac,
        sidereal,
    ) {
        Ok(model) => model,
        Err(error) => return Err(fail_with(&error, globals.traceback)),
    };
    Ok(Product::plain(Model::VoidWindows(model)))
}
