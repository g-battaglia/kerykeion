//! Standalone sky-place primitives for the shared raw/typed decision policies.
//! Profile IO stays in the existing subject service and is invoked only when
//! the shared policy admits a truthy spec. Coordinates are already parsed by
//! the CLI boundary; no calendar, timezone lookup or additional validation runs.

use crate::call::cli_sky::{ProfilePlace, ResolvedPlace, resolve_location};
use crate::{CliBackend, Outcome, Path, SkyFlags, cast_stored_subject, fail_with};

/// Parse coordinates in their existing order, then select the shared place path.
/// A fully inline place avoids subject IO; false profile specs never reach it.
pub(super) fn location(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    flags: &SkyFlags,
    command: &str,
    require_tz: bool,
    traceback: bool,
) -> Result<ResolvedPlace, Outcome> {
    let lat = super::sky_coord(flags.lat.as_deref(), "--lat", traceback)?;
    let lng = super::sky_coord(flags.lng.as_deref(), "--lng", traceback)?;
    let inline = lat.is_some() && lng.is_some() && (flags.tz.is_some() || !require_tz);
    let profile = if !inline {
        flags
            .profile
            .as_deref()
            .filter(|spec| !spec.is_empty())
            .map(|spec| {
                cast_stored_subject(
                    profiles,
                    backend,
                    store,
                    Some(spec),
                    command,
                    "-s",
                    traceback,
                )
            })
            .transpose()?
    } else {
        None
    };
    let place = profile.as_ref().map(|subject| ProfilePlace {
        lat: Some(subject.lat),
        lng: Some(subject.lng),
        tz: Some(&subject.tz_str),
    });
    resolve_location(
        place.as_ref(),
        lat,
        lng,
        flags.tz.as_deref(),
        command,
        require_tz,
    )
    .map_err(|error| fail_with(&error, traceback))
}

/// Explicit zones, including empty text, win before any profile-spec truth read.
pub(super) fn profile_zone(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    flags: &SkyFlags,
    command: &str,
    traceback: bool,
) -> Result<Option<String>, Outcome> {
    if let Some(zone) = flags.tz.as_ref() {
        return Ok(Some(zone.clone()));
    }
    let Some(spec) = flags.profile.as_deref().filter(|spec| !spec.is_empty()) else {
        return Ok(None);
    };
    let subject = cast_stored_subject(
        profiles,
        backend,
        store,
        Some(spec),
        command,
        "-s",
        traceback,
    )?;
    Ok(Some(subject.metadata.tz_str))
}
