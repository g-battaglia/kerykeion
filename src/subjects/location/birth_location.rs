//! Typed birth-location resolution over the shared GeoNames/cache services.

use super::{
    FetchGeonames, GeonamesTransport, LocationData, LocationLookup, LocationWarning, TimezoneQuery,
};
use crate::foundation::error::{KerykeionError, Result};
use std::path::Path;

/// One caller-owned environment snapshot service, read only for a real lookup.
pub(super) type EnvironmentReader<'a> = &'a dyn Fn(&str) -> Option<String>;

pub(super) fn warn_default_username(
    username: &str,
    suppress: bool,
    warning: LocationWarning<'_>,
) -> Result<()> {
    if username == super::DEFAULT_GEONAMES_USERNAME && !suppress {
        let message = super::GEONAMES_DEFAULT_USERNAME_WARNING;
        if let Some(warning) = warning {
            return warning(message);
        }
        log::warn!("{message}");
    }
    Ok(())
}

/// Construct the existing client with its one cache/environment precedence owner.
/// Arguments are owned by the client except the transport; no lookup runs here.
pub(super) fn client<'a, T: GeonamesTransport + ?Sized>(
    city: &str,
    nation: &str,
    username: &str,
    days: u32,
    cache: Option<&Path>,
    transport: &'a T,
    environment: Option<EnvironmentReader<'_>>,
) -> Result<FetchGeonames<'a, T>> {
    match environment {
        Some(getenv) => FetchGeonames::new_with_environment_checked(
            city, nation, username, days, cache, transport, getenv,
        ),
        None => FetchGeonames::new_checked(city, nation, username, days, cache, transport),
    }
}

pub(super) fn resolve_typed<T: GeonamesTransport + ?Sized>(
    request: LocationLookup<'_>,
    transport: &T,
    username: &dyn Fn() -> Result<String>,
) -> Result<LocationData> {
    resolve_typed_with_environment(request, transport, username, None, None)
}

/// Resolve declared location inputs before the shared coordinate preparation.
/// Explicit coordinates, nonempty timezone and nation win over fetched fields.
/// Credentials/cache services stay unused for complete or offline inputs.
pub(super) fn resolve_typed_with_environment<T: GeonamesTransport + ?Sized>(
    request: LocationLookup<'_>,
    transport: &T,
    username: &dyn Fn() -> Result<String>,
    environment: Option<EnvironmentReader<'_>>,
    warning: LocationWarning<'_>,
) -> Result<LocationData> {
    let needs_lookup = request.online
        && (request.lat.is_none()
            || request.lng.is_none()
            || request.tz_str.is_none_or(str::is_empty));
    let mut user = request.geonames_username.map(str::to_owned);
    if user.is_none() && needs_lookup {
        let resolved = username()?;
        warn_default_username(&resolved, request.suppress_geonames_warning, warning)?;
        user = Some(resolved);
    }
    let mut location = LocationData {
        city: request
            .city
            .filter(|value| !value.is_empty())
            .unwrap_or(super::DEFAULT_CITY)
            .to_owned(),
        nation: request
            .nation
            .filter(|value| !value.is_empty())
            .unwrap_or(super::DEFAULT_NATION)
            .to_owned(),
        lat: request.lat.unwrap_or(super::DEFAULT_LATITUDE),
        lng: request.lng.unwrap_or(super::DEFAULT_LONGITUDE),
        tz_str: request
            .tz_str
            .filter(|value| !value.is_empty())
            .unwrap_or(super::DEFAULT_TZ_STR)
            .to_owned(),
        ..LocationData::default()
    };
    if !request.online
        && (request.tz_str.is_none_or(str::is_empty)
            || request.lat.is_none()
            || request.lng.is_none())
    {
        return Err(KerykeionError::InvalidDateTime(
            super::OFFLINE_LOCATION_ERROR.to_owned(),
        ));
    }
    if needs_lookup {
        let user = match user.filter(|value| !value.is_empty()) {
            Some(value) => value,
            None => username()?,
        };
        let mut service = client(
            &location.city,
            &location.nation,
            &user,
            request.cache_expire_after_days,
            request.cache_name,
            transport,
            environment,
        )?;
        if let (Some(lat), Some(lng)) = (request.lat, request.lng)
            && request.city.is_none_or(str::is_empty)
        {
            let query = TimezoneQuery::from_coordinates(lat, lng, &user);
            let data = service.timezone_for_coordinates(&query.lat, &query.lng)?;
            location.tz_str = data.timezonestr.ok_or_else(|| coordinate_error(lat, lng))?;
        } else {
            location.fetch_from_geonames(&mut service)?;
            if let Some(lat) = request.lat {
                location.lat = lat;
            }
            if let Some(lng) = request.lng {
                location.lng = lng;
            }
            if let Some(timezone) = request.tz_str.filter(|value| !value.is_empty()) {
                location.tz_str = timezone.to_owned();
            }
            if let Some(nation) = request.nation.filter(|value| !value.is_empty()) {
                location.nation = nation.to_owned();
            }
        }
    }
    location.prepare_for_calculation()?;
    Ok(location)
}

/// The shared coordinates-only lookup refusal, with native scalar presentation.
pub(super) fn coordinate_error(lat: f64, lng: f64) -> KerykeionError {
    KerykeionError::NetworkError(format!(
        "Could not resolve the timezone for coordinates lat={lat}, lng={lng}: the GeoNames timezoneJSON response did not contain a timezoneId. Check your connection or provide tz_str explicitly."
    ))
}
