//! Typed sky-bound timezone conversion through the existing host TZif service.
use super::{IsoMoment, KerykeionError};
use kerykeion_core::foundation::{error::Result, host_timezone::HostTimezonePaths};

fn invalid(message: impl Into<String>) -> KerykeionError {
    KerykeionError::InvalidConfiguration(message.into())
}

/// Attach the host offset only to a naive bound with a supplied timezone.
pub(super) fn typed_attach(value: &str, zone: Option<&str>, command: &str) -> Result<String> {
    typed_attach_with_paths(value, zone, command, HostTimezonePaths::from_environment)
}

/// Resolve timezone paths lazily, after parsing and the aware-input shortcut.
/// Missing or malformed keys retain the command's attachment diagnostic;
/// corrupt timezone data and IO failures propagate from their existing service.
pub(super) fn typed_attach_with_paths(
    value: &str,
    zone: Option<&str>,
    command: &str,
    paths: impl Fn() -> HostTimezonePaths,
) -> Result<String> {
    let Some(key) = zone else {
        return Ok(value.into());
    };
    let moment = super::parse_iso_dt(value)?;
    if moment.is_aware() {
        return Ok(value.into());
    }
    let zone = paths().resolve(key).map_err(|error| {
        let error = super::sky_zone_error(error, command, key);
        if matches!(error, KerykeionError::InvalidConfiguration(_)) {
            invalid(format!(
                "{command}: unknown timezone {}",
                crate::call::cli_validation::py_repr(key)
            ))
        } else {
            error
        }
    })?;
    let offset = zone
        .wall_offsets(super::naive_of(moment))
        .map_err(|error| KerykeionError::BackendFailure(error.to_string()))?
        .first
        .seconds;
    let sign = if offset < 0 { '-' } else { '+' };
    let seconds = offset.unsigned_abs();
    let suffix = if seconds % 60 == 0 {
        format!("{sign}{:02}:{:02}", seconds / 3600, seconds / 60 % 60)
    } else {
        format!(
            "{sign}{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    };
    Ok(format!("{}{suffix}", moment.isoformat()))
}

/// Parse the bound and convert aware input only for a nonempty target timezone.
pub(super) fn typed_moment(
    value: Option<&str>,
    command: &str,
    zone: Option<&str>,
) -> Result<IsoMoment> {
    typed_moment_with_paths(value, command, zone, HostTimezonePaths::from_environment)
}

/// Preserve civil fields and reject the second reading of a DST fold.
pub(super) fn typed_moment_with_paths(
    value: Option<&str>,
    command: &str,
    zone: Option<&str>,
    paths: impl Fn() -> HostTimezonePaths,
) -> Result<IsoMoment> {
    let value = value
        .ok_or_else(|| invalid(format!("{command} needs --from (an ISO date or datetime)")))?;
    let moment = super::parse_iso_dt(value)?;
    let Some(key) = zone
        .filter(|key| !key.is_empty())
        .filter(|_| moment.is_aware())
    else {
        return Ok(moment);
    };
    let zone = paths()
        .resolve(key)
        .map_err(|error| super::sky_zone_error(error, command, key))?;
    let offset = moment.offset_minutes.expect("aware input");
    let (local, fold) =
        kerykeion_core::foundation::time::clock::civil_at(&zone, super::utc_of(moment, offset))
            .map_err(|error| KerykeionError::BackendFailure(error.to_string()))?;
    if fold != 0 {
        return Err(invalid(format!(
            "{command}: {} falls on an ambiguous wall time in {} (the second reading of a DST fall-back). The moment factories take wall-clock components without DST disambiguation; use a non-ambiguous moment or drop the UTC offset.",
            crate::call::cli_validation::py_repr(value),
            crate::call::cli_validation::py_repr(key)
        )));
    }
    let (year, month, day, hour, minute, second, micros) =
        super::naive_fields(local.naive_local(), moment.micros);
    Ok(IsoMoment {
        year,
        month,
        day,
        hour,
        minute,
        second,
        micros,
        offset_minutes: None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{attach_tz_offset, sky_moment};

    /// Empty timezone truth skips conversion for aware values, while None-only
    /// attachment gates keep the original bound without parser/zone admission.
    #[test]
    fn aware_empty_zone_keeps_original_fields_and_attachment_short_circuits() {
        let moment = sky_moment(Some("2026-01-01T12:30:45.250000Z"), "cmd", Some(""))
            .expect("Source returns the original aware datetime");
        assert_eq!(
            (moment.hour, moment.minute, moment.second, moment.micros),
            (12, 30, 45, 250_000)
        );
        assert_eq!(moment.offset_minutes, Some(0));
        assert_eq!(attach_tz_offset("not ISO", None, "cmd").unwrap(), "not ISO");
        let aware = "2026-01-01T12:30:45Z";
        assert_eq!(
            attach_tz_offset(aware, Some("missing-zone"), "cmd").unwrap(),
            aware
        );
    }
}
