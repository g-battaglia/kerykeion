//! Typed ISO-coordinate and current-time location capture before clock work.

use super::birth_location::{self, EnvironmentReader, warn_default_username};
use super::{
    CurrentTzCapture, GeonamesTransport, IsoLocationLookup, IsoResolvedLocation, LocationData,
    LocationLookup, LocationWarning, SerializedPlace, TimezoneQuery,
};
use crate::foundation::error::{KerykeionError, Result};

fn missing(fields: &[(&str, &Option<String>)]) -> Result<()> {
    let absent: Vec<_> = fields
        .iter()
        .filter(|(_, value)| value.is_none())
        .map(|(name, _)| *name)
        .collect();
    if absent.is_empty() {
        Ok(())
    } else {
        Err(KerykeionError::NetworkError(format!(
            "Missing data from geonames: {}. Check your connection or try a different location.",
            absent.join(", ")
        )))
    }
}

/// Fill only missing ISO coordinates; retain original city/nation labels.
/// Default credentials resolve lazily for a real lookup. Payload admission and
/// longitude/latitude conversion use the same client and scalar parser owners.
pub(super) fn iso_typed_with_environment<T: GeonamesTransport + ?Sized>(
    request: IsoLocationLookup<'_>,
    transport: &T,
    username: &dyn Fn() -> Result<String>,
    environment: Option<EnvironmentReader<'_>>,
    warning: LocationWarning<'_>,
) -> Result<IsoResolvedLocation> {
    let city = request
        .city
        .filter(|value| !value.is_empty())
        .unwrap_or(super::DEFAULT_CITY);
    let nation = request
        .nation
        .filter(|value| !value.is_empty())
        .unwrap_or(super::DEFAULT_NATION);
    let mut lng = request.lng;
    let mut lat = request.lat;
    if request.online && (lng.is_none() || lat.is_none()) {
        let user = match request.geonames_username {
            None | Some(super::DEFAULT_GEONAMES_USERNAME) => username()?,
            Some(value) => value.to_owned(),
        };
        warn_default_username(&user, request.suppress_geonames_warning, warning)?;
        let mut service = birth_location::client(
            city,
            nation,
            &user,
            super::DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS,
            request.cache_name,
            transport,
            environment,
        )?;
        let data = service.get_serialized_data()?;
        missing(&[("lat", &data.lat), ("lng", &data.lng)])?;
        if lng.is_none() {
            lng = Some(super::raw_geonames_float(
                data.lng.as_deref().expect("admitted longitude"),
            )?);
        }
        if lat.is_none() {
            lat = Some(super::raw_geonames_float(
                data.lat.as_deref().expect("admitted latitude"),
            )?);
        }
    }
    let mut location = LocationData {
        city: city.to_owned(),
        nation: nation.to_owned(),
        lat: lat.unwrap_or(super::DEFAULT_LATITUDE),
        lng: lng.unwrap_or(super::DEFAULT_LONGITUDE),
        ..LocationData::default()
    };
    location.prepare_for_calculation()?;
    Ok(IsoResolvedLocation {
        city: location.city,
        nation: location.nation,
        lat: location.lat,
        lng: location.lng,
    })
}

/// Capture only timezone/coordinates needed before the public current-time call.
/// Explicit values survive. This stage uses the client's default TTL, no clock,
/// coordinate preparation or timezone conversion; those remain with birth work.
pub(super) fn current_typed_with_environment<T: GeonamesTransport + ?Sized>(
    request: LocationLookup<'_>,
    transport: &T,
    username: &dyn Fn() -> Result<String>,
    environment: Option<EnvironmentReader<'_>>,
    warning: LocationWarning<'_>,
) -> Result<CurrentTzCapture> {
    let mut capture = CurrentTzCapture {
        tz_str: request.tz_str.map(str::to_owned),
        lat: request.lat,
        lng: request.lng,
        geonames_username: request.geonames_username.map(str::to_owned),
    };
    if request.tz_str.is_some_and(|value| !value.is_empty()) || !request.online {
        return Ok(capture);
    }
    let user = match request.geonames_username.filter(|value| !value.is_empty()) {
        Some(value) => value.to_owned(),
        None => username()?,
    };
    warn_default_username(&user, request.suppress_geonames_warning, warning)?;
    let city = request
        .city
        .filter(|value| !value.is_empty())
        .unwrap_or(super::DEFAULT_CITY);
    let nation = request
        .nation
        .filter(|value| !value.is_empty())
        .unwrap_or(super::DEFAULT_NATION);
    let mut service = birth_location::client(
        city,
        nation,
        &user,
        super::DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS,
        request.cache_name,
        transport,
        environment,
    )?;
    let data = if let (Some(lat), Some(lng)) = (request.lat, request.lng)
        && request.city.is_none_or(str::is_empty)
    {
        let query = TimezoneQuery::from_coordinates(lat, lng, &user);
        let timezone = service.timezone_for_coordinates(&query.lat, &query.lng)?;
        if timezone.timezonestr.is_none() {
            return Err(birth_location::coordinate_error(lat, lng));
        }
        SerializedPlace {
            timezonestr: timezone.timezonestr,
            ..SerializedPlace::default()
        }
    } else {
        let data = service.get_serialized_data()?;
        missing(&[
            ("timezonestr", &data.timezonestr),
            ("lat", &data.lat),
            ("lng", &data.lng),
        ])?;
        data
    };
    capture.tz_str = data.timezonestr;
    if capture.lat.is_none() {
        capture.lat = Some(super::raw_geonames_float(
            data.lat.as_deref().expect("admitted latitude"),
        )?);
    }
    if capture.lng.is_none() {
        capture.lng = Some(super::raw_geonames_float(
            data.lng.as_deref().expect("admitted longitude"),
        )?);
    }
    capture.geonames_username = Some(user);
    Ok(capture)
}
