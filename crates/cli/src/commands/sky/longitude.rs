//! Translate sky command arguments to a native longitude condition.
use super::rendering::{Payload, emit};
use crate::{
    BackendPairSpeeds, EXIT_USAGE, GlobalFlags, Outcome, SkyFlags, collect_sky_flags,
    current_backend, fail_with, range_query,
};
use kerykeion_core::sky::longitude_events::{Condition, LongitudeEvents, Target};
use kerykeion_core::sky::mundane_aspects::validate_zodiac;

impl Payload for LongitudeEvents {
    /// Keep the native field names and the standard CLI envelope.
    fn json_output(&self, envelope: bool) -> Result<String, crate::profiles::EnvelopeError> {
        crate::chart_output::typed_json_output(self, envelope, &[])
    }
    /// Name the public model in unsupported-format diagnostics.
    fn class(&self) -> &'static str {
        "LongitudeEventsModel"
    }
}

/// Refuse absent or malformed numerical operands rather than treating them as zero.
fn degrees(value: Option<&str>, flag: &str) -> Result<f64, Outcome> {
    value
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| Outcome::fail(&format!("{flag} requires degrees"), EXIT_USAGE))
}

/// One target operand makes fixed and moving targets mutually exclusive.
fn condition(leaf: &str, flags: &SkyFlags) -> Result<Condition, Outcome> {
    let target = flags
        .target
        .as_deref()
        .ok_or_else(|| Outcome::fail("--target is required", EXIT_USAGE))?;
    Ok(match leaf {
        "crossings" => Condition::Crossing {
            longitude: degrees(Some(target), "--target")?,
        },
        "longitude-windows" => Condition::Arc {
            start: degrees(Some(target), "--target")?,
            end: degrees(flags.end_longitude.as_deref(), "--end-longitude")?,
        },
        _ => Condition::Aspect {
            target: target
                .parse()
                .map(Target::Fixed)
                .unwrap_or_else(|_| Target::Moving(target.into())),
            angle: degrees(flags.angle.as_deref(), "--angle")?,
            orb: degrees(Some(flags.orb.as_deref().unwrap_or("0")), "--orb")?,
        },
    })
}

/// Run one geocentric search using the same backend selection as `sky mundane`.
pub(crate) fn run(
    leaf: &str,
    args: &[String],
    tty: bool,
    format: Option<&str>,
    globals: GlobalFlags,
) -> Result<Outcome, Outcome> {
    let flags = collect_sky_flags(leaf, args)?;
    let query = condition(leaf, &flags)?;
    let source = flags
        .source
        .as_deref()
        .ok_or_else(|| Outcome::fail("--source is required", EXIT_USAGE))?;
    let range = range_query(
        leaf,
        flags.from.as_deref(),
        flags.to.as_deref(),
        flags.zodiac.as_deref(),
        flags.sidereal_mode.as_deref(),
    )
    .map_err(|e| fail_with(&e, globals.traceback))?;
    let (zodiac, mode) = super::sky_provider_config(
        range.zodiac_type.as_deref().unwrap_or("Tropical"),
        range.sidereal_mode.as_deref(),
        globals.traceback,
    )?;
    let config = validate_zodiac(zodiac, mode).map_err(|e| fail_with(&e, globals.traceback))?;
    let backend = current_backend(globals.traceback)?;
    let sky = BackendPairSpeeds::new(&backend, config.zodiac, config.sidereal);
    let events = query
        .from_iso_range(&sky, source, &range.start, &range.end)
        .map_err(|e| fail_with(&e, globals.traceback))?;
    Ok(emit(&events, &flags, tty, format, globals))
}
