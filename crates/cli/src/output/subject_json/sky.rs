//! Complete public Sun-times and eclipse records, borrowing computed values.
//!
//! Optional events remain explicit nulls. Durations keep the Core ISO-8601
//! serializer; eclipse type aliases, units and record/list order are unchanged.

use super::OptionalDurationJson;
use kerykeion_core::sky::eclipses::{EclipseSearchResult, LunarEclipse, SolarEclipse};
use kerykeion_core::sky::sun_times::SunTimes;
use serde::ser::{SerializeSeq, SerializeStruct};
use serde::{Serialize, Serializer};

record_view! {
    /// Borrow all civil-day event fields, including absent twilight and polar events.
    pub(crate) struct SunTimesJson(SunTimes), "SunTimesModel", |value| {
        date: &value.date,
        timezone: &value.timezone,
        latitude: &value.latitude,
        longitude: &value.longitude,
        sunrise: &value.sunrise,
        sunset: &value.sunset,
        solar_noon: &value.solar_noon,
        day_length: OptionalDurationJson(&value.day_length),
        is_polar_day: &value.is_polar_day,
        is_polar_night: &value.is_polar_night,
        civil_dawn: &value.civil_dawn,
        civil_dusk: &value.civil_dusk,
        nautical_dawn: &value.nautical_dawn,
        nautical_dusk: &value.nautical_dusk,
        astronomical_dawn: &value.astronomical_dawn,
        astronomical_dusk: &value.astronomical_dusk,
    }
}
record_view! {
    /// Borrow solar eclipse metadata, retaining the public `type` key and nulls.
    struct SolarEclipseJson(SolarEclipse), "SolarEclipseModel", |value| {
        type: &value.eclipse_type,
        maximum_jd: &value.maximum_jd,
        datestamp: &value.datestamp,
        magnitude: &value.magnitude,
        obscuration: &value.obscuration,
        sun_altitude: &value.sun_altitude,
        ecliptic_longitude: &value.ecliptic_longitude,
        sign: &value.sign,
        sign_num: &value.sign_num,
        degree: &value.degree,
        saros: &value.saros,
        inex: &value.inex,
        gamma: &value.gamma,
        duration_minutes: &value.duration_minutes,
    }
}
record_view! {
    /// Borrow lunar eclipse metadata without supplying unobserved series labels.
    struct LunarEclipseJson(LunarEclipse), "LunarEclipseModel", |value| {
        type: &value.eclipse_type,
        maximum_jd: &value.maximum_jd,
        datestamp: &value.datestamp,
        magnitude_umbral: &value.magnitude_umbral,
        magnitude_penumbral: &value.magnitude_penumbral,
        ecliptic_longitude: &value.ecliptic_longitude,
        sign: &value.sign,
        sign_num: &value.sign_num,
        degree: &value.degree,
        saros: &value.saros,
        inex: &value.inex,
    }
}
sequence_view!(SolarEclipsesJson, SolarEclipse, SolarEclipseJson);
sequence_view!(LunarEclipsesJson, LunarEclipse, LunarEclipseJson);
record_view! {
    /// Borrow both eclipse lists and preserve null coordinates for global searches.
    pub(crate) struct EclipsesJson(EclipseSearchResult), "EclipseSearchResultModel", |value| {
        solar_eclipses: SolarEclipsesJson(&value.solar_eclipses),
        lunar_eclipses: LunarEclipsesJson(&value.lunar_eclipses),
        latitude: &value.latitude,
        longitude: &value.longitude,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn sun_times_keep_null_events_and_the_existing_duration_encoding() {
        let mut times: SunTimes = serde_json::from_value(json!({
            "date": "2000-01-01", "timezone": "UTC", "latitude": 0.0, "longitude": -0.0
        }))
        .unwrap();
        let value = serde_json::to_value(SunTimesJson(&times)).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 16);
        for field in [
            "sunrise",
            "sunset",
            "day_length",
            "civil_dawn",
            "astronomical_dusk",
        ] {
            assert!(value.get(field).is_some_and(Value::is_null), "{field}");
        }
        times.day_length = Some(chrono::Duration::seconds(3601));
        let stored = serde_json::to_value(&times).unwrap();
        let value = serde_json::to_value(SunTimesJson(&times)).unwrap();
        assert_eq!(value["day_length"], stored["day_length"]);
        assert_eq!(
            value["longitude"].as_f64().unwrap().to_bits(),
            (-0.0_f64).to_bits()
        );
    }

    #[test]
    fn eclipse_views_keep_aliases_and_absent_optional_metadata() {
        let input = json!({"type": "synthetic", "maximum_jd": 0.0, "datestamp": "synthetic"});
        let result = EclipseSearchResult {
            solar_eclipses: vec![serde_json::from_value(input.clone()).unwrap()],
            lunar_eclipses: vec![serde_json::from_value(input).unwrap()],
            latitude: None,
            longitude: None,
        };
        let value = serde_json::to_value(EclipsesJson(&result)).unwrap();
        assert_eq!(value["solar_eclipses"][0].as_object().unwrap().len(), 14);
        assert_eq!(value["lunar_eclipses"][0].as_object().unwrap().len(), 11);
        for field in ["solar_eclipses", "lunar_eclipses"] {
            let eclipse = &value[field][0];
            assert_eq!(eclipse["type"], "synthetic");
            assert!(eclipse.get("eclipse_type").is_none());
            assert!(eclipse.get("inex").is_some_and(Value::is_null));
        }
        assert!(value.get("latitude").is_some_and(Value::is_null));
        let encoded = serde_json::to_string(&EclipsesJson(&result)).unwrap();
        assert!(encoded.starts_with(
            "{\"solar_eclipses\":[{\"type\":\"synthetic\",\"maximum_jd\":0.0,\"datestamp\":"
        ));
    }
}
