//! Internal cli cmd sky implementation.

pub(crate) mod moment;

use crate::{
    GlobalFlags, Outcome, Path, ZodiacType, collect_sky_flags, current_backend, fail_with,
    resolve_sidereal_mode, sky_format, sky_moment, sky_place,
};

pub(crate) mod longitude;
mod range;
mod rendering;

mod selection;

/// The typed chart configuration a `BackendEclipses`/`BackendPairSpeeds`
/// provider needs: the normalised zodiac string plus the validated sidereal
/// mode (factory-invalid modes stay invalid input, like the core scans).
pub(crate) fn sky_provider_config(
    zodiac: &str,
    sidereal_mode: Option<&str>,
    traceback: bool,
) -> Result<
    (
        ZodiacType,
        Option<kerykeion_core::foundation::systems::SiderealMode>,
    ),
    Outcome,
> {
    let zodiac_value = match zodiac {
        "Tropical" => ZodiacType::Tropical,
        _ => ZodiacType::Sidereal,
    };
    match resolve_sidereal_mode(sidereal_mode) {
        Ok(mode) => Ok((zodiac_value, mode)),
        Err(error) => Err(fail_with(&error, traceback)),
    }
}

/// Run `sky sun-times` from already-split argv.
///
/// Mirrors `commands/sky.py::sun_times`: the place resolves inline-first
/// (a fully inline place never reads the profile), the `--from` moment reads
/// as wall-clock in that zone, and only the date reaches
/// `SunTimesFactory::from_date`.
pub(crate) fn run_sky_sun_times(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_sky_sun_times_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Run `sky sun-times` from already-split argv.
///
/// Mirrors `commands/sky.py::sun_times`: the place resolves inline-first
/// (a fully inline place never reads the profile), the `--from` moment reads
/// as wall-clock in that zone, and only the date reaches
/// `SunTimesFactory::from_date`.
///
/// Execute `run_sky_sun_times` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_sky_sun_times_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    moment::run(
        moment::Command::SunTimes,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `sky hours` from already-split argv.
///
/// Mirrors `commands/sky.py::hours`: same place/moment resolution as
/// `sun-times`, with the hour and minute reaching
/// `PlanetaryHoursFactory::from_datetime`.
pub(crate) fn run_sky_hours(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_sky_hours_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Run `sky hours` from already-split argv.
///
/// Mirrors `commands/sky.py::hours`: same place/moment resolution as
/// `sun-times`, with the hour and minute reaching
/// `PlanetaryHoursFactory::from_datetime`.
///
/// Execute `run_sky_hours` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_sky_hours_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    moment::run(
        moment::Command::Hours,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `sky voc` from already-split argv.
///
/// Mirrors `commands/sky.py::voc`: `--zodiac`/`--sidereal-mode` validate
/// first; with `--to` the range scans (`--from` required, naive bounds read
/// in the profile/`--tz` zone); without it the moment state needs `--tz`
/// (or a profile carrying one).
pub(crate) fn run_sky_voc(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_sky_voc_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Run `sky voc` from already-split argv.
///
/// Mirrors `commands/sky.py::voc`: `--zodiac`/`--sidereal-mode` validate
/// first; with `--to` the range scans (`--from` required, naive bounds read
/// in the profile/`--tz` zone); without it the moment state needs `--tz`
/// (or a profile carrying one).
///
/// Execute `run_sky_voc` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_sky_voc_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    selection::run_with_warning_output(
        selection::Command::Voc,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `sky eclipses` from already-split argv.
///
/// Mirrors `commands/sky.py::eclipses`: a half-given place is a typo (both
/// `--lat` and `--lng`, or neither); any `--lat` or `-s` selects the local
/// search, otherwise the search is global. Counts default to 5 local and 10
/// global, like the pinned factory defaults.
pub(crate) fn run_sky_eclipses(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_sky_eclipses_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Run `sky eclipses` from already-split argv.
///
/// Mirrors `commands/sky.py::eclipses`: a half-given place is a typo (both
/// `--lat` and `--lng`, or neither); any `--lat` or `-s` selects the local
/// search, otherwise the search is global. Counts default to 5 local and 10
/// global, like the pinned factory defaults.
///
/// Execute `run_sky_eclipses` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_sky_eclipses_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    selection::run_with_warning_output(
        selection::Command::Eclipses,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `sky lunations` from already-split argv.
///
/// Mirrors `commands/sky.py::lunations`: the validated `--from`/`--to`
/// bounds plus the optional `--phase` CSV reach
/// `LunationFinderFactory::from_iso_range`.
pub(crate) fn run_sky_lunations(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    range::run(
        range::RangeCommand::Lunations,
        args,
        stdout_is_tty,
        env_format,
        globals,
    )
}

/// Run `sky ingresses` from already-split argv.
///
/// Mirrors `commands/sky.py::ingresses`: `--periods` switches from the
/// ingress events to the sign stays (`sign_periods_from_iso_range`).
pub(crate) fn run_sky_ingresses(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    range::run(
        range::RangeCommand::Ingresses,
        args,
        stdout_is_tty,
        env_format,
        globals,
    )
}

/// Run `sky stations` from already-split argv.
///
/// Mirrors `commands/sky.py::stations`: `--periods` switches from the
/// station events to the retrograde spans
/// (`retrograde_periods_from_iso_range`).
pub(crate) fn run_sky_stations(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    range::run(
        range::RangeCommand::Stations,
        args,
        stdout_is_tty,
        env_format,
        globals,
    )
}

/// Run `sky mundane` from already-split argv.
///
/// Mirrors `commands/sky.py::mundane`: `--aspects` takes plain names (a
/// `:orb` suffix is refused by name, like `_aspect_names`), and the scan
/// runs over the pair-speeds provider in the requested zodiac.
pub(crate) fn run_sky_mundane(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    range::run(
        range::RangeCommand::Mundane,
        args,
        stdout_is_tty,
        env_format,
        globals,
    )
}

/// Run `sky phenomena` from already-split argv.
///
/// Mirrors `commands/sky.py::phenomena`: the `-s` profile fixes the moment
/// to describe (required), and the optional `--planets` CSV restricts the
/// bodies.
pub(crate) fn run_sky_phenomena(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_sky_phenomena_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Run `sky phenomena` from already-split argv.
///
/// Mirrors `commands/sky.py::phenomena`: the `-s` profile fixes the moment
/// to describe (required), and the optional `--planets` CSV restricts the
/// bodies.
///
/// Execute `run_sky_phenomena` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_sky_phenomena_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    selection::run_with_warning_output(
        selection::Command::Phenomena,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}

/// Run `sky occultations` from already-split argv.
///
/// Mirrors `commands/sky.py::occultations`: the `-s` profile fixes the
/// moment to search from (required) and lends `--lat`/`--lng` unless the
/// flags override them; explicit flags select the local search. `--planet`
/// travels verbatim (the factory resolves names; a numeric string is an
/// unknown name there, like the pinned `Str` option).
pub(crate) fn run_sky_occultations(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    run_sky_occultations_with_warning_output(args, store, stdout_is_tty, env_format, globals, None)
}

/// Run `sky occultations` from already-split argv.
///
/// Mirrors `commands/sky.py::occultations`: the `-s` profile fixes the
/// moment to search from (required) and lends `--lat`/`--lng` unless the
/// flags override them; explicit flags select the local search. `--planet`
/// travels verbatim (the factory resolves names; a numeric string is an
/// unknown name there, like the pinned `Str` option).
///
/// Execute `run_sky_occultations` through its original stages with a synchronous warning writer.
/// The borrow is forwarded only to actual Source-cache acquisitions, never retained
/// in a manager or model. Original validation, lookup, callback, diagnostics and
/// output order/errors stay with the same body; absent output keeps compatibility.
pub(crate) fn run_sky_occultations_with_warning_output(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    selection::run_with_warning_output(
        selection::Command::Occultations,
        args,
        store,
        stdout_is_tty,
        env_format,
        globals,
        warning_output,
    )
}
