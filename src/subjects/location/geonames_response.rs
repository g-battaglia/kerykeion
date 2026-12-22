//! Kerykeion's GeoNames JSON field and negative-cache rules.
//! HTTP libraries supply decoded JSON; no third-party response objects or
//! mutable session protocols are reproduced here.
use serde_json::Value;

/// City fields in public dictionary insertion order.
pub const CITY_KEYS: [&str; 4] = ["name", "lat", "lng", "countryCode"];
/// Maximum city result count sent to GeoNames.
pub const CITY_MAX_ROWS_TEXT: &str = "1";
/// Compact GeoNames response style.
pub const CITY_STYLE: &str = "SHORT";
/// Administrative areas and populated places, sent as repeated query keys.
pub const CITY_FEATURE_CLASSES: [&str; 2] = ["A", "P"];

/// Complete raw city fields, admitted atomically.
#[derive(Debug)]
pub struct CityFields<V> {
    /// Name, latitude, longitude and country code.
    pub values: Vec<V>,
}
/// A present, nonempty GeoNames timezone value.
#[derive(Debug)]
pub struct TimezoneFields<V> {
    /// The original decoded timezone value.
    pub timezone: V,
}

/// Cache only JSON objects; quota, timeout, overload and credential errors
/// remain misses. Stable negative responses (including code15) are cacheable.
pub fn cache_decoded(payload: &Value) -> bool {
    let Some(payload) = payload.as_object() else {
        return false;
    };
    let Some(status) = payload.get("status").and_then(Value::as_object) else {
        return true;
    };
    let Some(code) = status.get("value") else {
        return true;
    };
    if code.is_array() || code.is_object() {
        return false;
    }
    !code.as_f64().is_some_and(|value| {
        super::TRANSIENT_GEONAMES_ERROR_CODES
            .iter()
            .chain(super::AUTH_GEONAMES_ERROR_CODES.iter())
            .any(|code| value == *code as f64)
    })
}

fn api_error(payload: &Value, family: &str) -> bool {
    let Some(status) = payload.as_object().and_then(|p| p.get("status")) else {
        return false;
    };
    let code = status.get("value").unwrap_or(&Value::Null);
    let message = status
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("unknown error");
    log::error!("GeoNames {family} API error (code {code}): {message}");
    true
}

/// Preserve all four original city values, or reject the whole record.
pub fn city_decoded(payload: &Value) -> Option<CityFields<Value>> {
    if api_error(payload, "search") {
        return None;
    }
    let first = payload.get("geonames")?.as_array()?.first()?;
    Some(CityFields {
        values: CITY_KEYS
            .iter()
            .map(|key| first.get(*key).cloned())
            .collect::<Option<Vec<_>>>()?,
    })
}

fn truth(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(value) => value.as_f64().is_some_and(|value| value != 0.0),
        Value::String(value) => !value.is_empty(),
        Value::Array(value) => !value.is_empty(),
        Value::Object(value) => !value.is_empty(),
    }
}
/// Select a nonempty timezoneId after the Kerykeion API-error check.
pub fn timezone_decoded(payload: &Value) -> Option<TimezoneFields<Value>> {
    if api_error(payload, "timezone") {
        return None;
    }
    let timezone = payload.get("timezoneId")?;
    truth(timezone).then(|| TimezoneFields {
        timezone: timezone.clone(),
    })
}

/// Merge the admitted typed timezone and city views without JSON roundtrips.
pub fn merge_typed(
    city: super::CitySearchData,
    timezone: super::TimezoneData,
) -> super::SerializedPlace {
    super::SerializedPlace {
        name: city.name,
        lat: city.lat,
        lng: city.lng,
        country_code: city.country_code,
        timezonestr: timezone.timezonestr,
        from_country_cache: city.from_country_cache,
        from_tz_cache: timezone.from_tz_cache,
    }
}
/// Ordered timezone query names and unchanged values.
pub fn timezone_parameters<V>(lat: V, lng: V, username: V) -> [(&'static str, V); 3] {
    [("lat", lat), ("lng", lng), ("username", username)]
}
/// Ordered city query names and unchanged values.
pub fn city_parameters<V>(
    city: V,
    nation: V,
    username: V,
    max_rows: V,
    style: V,
    features: V,
) -> [(&'static str, V); 6] {
    [
        ("q", city),
        ("country", nation),
        ("username", username),
        ("maxRows", max_rows),
        ("style", style),
        ("featureClass", features),
    ]
}
