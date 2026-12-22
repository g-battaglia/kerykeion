//! Blocking GeoNames HTTP transport. TLS, redirects and HTTP parsing are owned
//! by upstream ureq; Kerykeion owns only endpoint parameters and JSON admission.

use std::io::Read;
use std::time::Duration;

use super::{
    CitySearchQuery, GEONAMES_SEARCH_URL, GEONAMES_TIMEZONE_URL, GeonamesTransport, TimezoneQuery,
    TransportError,
};
use serde_json::Value;

/// Prepare a public client's cache path and signed whole-day TTL.
/// Nonpositive TTL disables storage. Invalid filenames and out-of-capacity
/// positive TTLs are configuration errors; directory creation retains IO errors.
/// No HTTP request or third-party cache format is involved.
pub fn prepare_cache(path: &std::path::Path, days: i64) -> super::Result<u32> {
    if path.file_name().is_none() {
        return Err(super::KerykeionError::InvalidConfiguration(
            "cache_name must include a filename stem".into(),
        ));
    }
    let days = if days <= 0 {
        0
    } else {
        u32::try_from(days).map_err(|_| {
            super::KerykeionError::InvalidConfiguration("cache expiration is too large".into())
        })?
    };
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent).map_err(|error| {
            super::KerykeionError::from_io(parent.display().to_string(), error.to_string(), error)
        })?;
    }
    Ok(days)
}

/// One reusable blocking client for the GeoNames search/timezone endpoints.
/// Requests have bounded connect/read times. Diagnostic messages never include
/// the query string because it contains the caller's GeoNames credential.
#[derive(Clone, Debug)]
pub struct HttpGeonamesTransport {
    agent: ureq::Agent,
    search_url: String,
    timezone_url: String,
}

impl Default for HttpGeonamesTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpGeonamesTransport {
    /// Use GeoNames' HTTPS endpoints with rustls and trusted public roots.
    pub fn new() -> Self {
        Self::with_endpoints(GEONAMES_SEARCH_URL, GEONAMES_TIMEZONE_URL)
    }

    /// Select endpoints, primarily for private deployments and offline tests.
    /// HTTP is permitted for a local fixture server; default traffic uses HTTPS.
    pub fn with_endpoints(search: &str, timezone: &str) -> Self {
        Self {
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_millis(3050))
                .timeout_read(Duration::from_secs(10))
                .timeout_write(Duration::from_secs(10))
                .build(),
            search_url: search.to_owned(),
            timezone_url: timezone.to_owned(),
        }
    }

    /// Reuse this client's connection pool while selecting endpoint URLs.
    pub fn with_request_endpoints(&self, search: &str, timezone: &str) -> Self {
        Self {
            agent: self.agent.clone(),
            search_url: search.into(),
            timezone_url: timezone.into(),
        }
    }

    /// Open a native response reader for non-GeoNames resource consumers.
    /// Only upstream HTTP behavior is provided; no response-object emulation.
    pub fn open_reader(&self, url: &str) -> Result<Box<dyn Read + Send + Sync>, TransportError> {
        self.agent
            .get(url)
            .call()
            .map(|response| response.into_reader())
            .map_err(|_| TransportError::new("HTTP resource could not be opened"))
    }

    fn request(
        &self,
        endpoint: &str,
        parameters: &[(&str, &str)],
    ) -> Result<Value, TransportError> {
        let mut request = self.agent.get(endpoint);
        for (name, value) in parameters {
            request = request.query(name, value);
        }
        let response = request.call().map_err(|error| match error {
            ureq::Error::Status(code, _) => TransportError::new(format!("HTTP status {code}")),
            ureq::Error::Transport(_) => {
                TransportError::new("GeoNames service could not be reached")
            }
        })?;
        // GeoNames responses contain one city or one timezone. Bound malformed
        // peers before allocating an unbounded document.
        let mut bytes = Vec::new();
        response
            .into_reader()
            .take(2 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| TransportError::new("GeoNames response could not be read"))?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err(TransportError::new("GeoNames response exceeds 2 MiB"));
        }
        serde_json::from_slice(&bytes)
            .map_err(|_| TransportError::new("GeoNames response is not valid JSON"))
    }
}

impl GeonamesTransport for HttpGeonamesTransport {
    fn cache_namespace(&self) -> String {
        serde_json::json!([self.search_url, self.timezone_url]).to_string()
    }
    fn search_city(&self, query: &CitySearchQuery) -> Result<Value, TransportError> {
        self.request(&self.search_url, &query.wire_parameters())
    }
    fn timezone_for(&self, query: &TimezoneQuery) -> Result<Value, TransportError> {
        self.request(
            &self.timezone_url,
            &[
                ("lat", &query.lat),
                ("lng", &query.lng),
                ("username", &query.username),
            ],
        )
    }
}

/// Ordered public response fields, preserving the original dictionary order.
pub type LocationFields = Vec<(String, Value)>;

/// Select the complete first-city fields and real native cache marker.
/// API errors, missing fields and malformed result shapes yield no fields.
pub fn city_fields(reply: &super::GeonamesReply) -> LocationFields {
    let Some(fields) = super::geonames_response::city_decoded(&reply.payload) else {
        return Vec::new();
    };
    let mut result: LocationFields = super::geonames_response::CITY_KEYS
        .into_iter()
        .zip(fields.values)
        .map(|(key, value)| (key.into(), value))
        .collect();
    result.push(("from_country_cache".into(), Value::Bool(reply.from_cache)));
    result
}

/// Select a truthy timezone ID and the actual native cache marker.
/// GeoNames status errors, missing IDs and empty IDs yield no fields.
pub fn timezone_fields(reply: &super::GeonamesReply) -> LocationFields {
    let Some(fields) = super::geonames_response::timezone_decoded(&reply.payload) else {
        return Vec::new();
    };
    vec![
        ("timezonestr".into(), fields.timezone),
        ("from_tz_cache".into(), Value::Bool(reply.from_cache)),
    ]
}

impl<T: GeonamesTransport + ?Sized> super::FetchGeonames<'_, T> {
    /// Return the public serialized location fields in their original order.
    /// A failed city query stops before the timezone request. A missing timezone
    /// retains the city fields, leaving the subject owner to report that error.
    pub fn get_serialized_fields(&mut self) -> super::Result<LocationFields> {
        self.serialized_fields(&mut |_, message| {
            Err(super::KerykeionError::NetworkError(message.to_owned()))
        })
    }

    /// Fetch public location fields, reporting recoverable service failures.
    ///
    /// Network failures yield an empty response for that leg, as the public
    /// GeoNames client does. A failed timezone request retains the city fields.
    /// The reporter receives the leg name and credential-free diagnostic; cache
    /// IO and other native errors still propagate. No alternate endpoint runs.
    pub fn get_serialized_fields_with_errors(
        &mut self,
        report: &mut dyn FnMut(&str, &str),
    ) -> super::Result<LocationFields> {
        self.serialized_fields(&mut |family, message| {
            report(family, message);
            Ok(())
        })
    }

    fn serialized_fields(
        &mut self,
        report: &mut dyn FnMut(&str, &str) -> super::Result<()>,
    ) -> super::Result<LocationFields> {
        let mut response = |family, result: super::Result<super::GeonamesReply>| match result {
            Ok(reply) => Ok(Some(reply)),
            Err(super::KerykeionError::NetworkError(message)) => {
                report(family, &message)?;
                Ok(None)
            }
            Err(error) => Err(error),
        };
        let Some(reply) = response("search", self.city_reply())? else {
            return Ok(Vec::new());
        };
        let city = city_fields(&reply);
        let coordinate = |key| {
            city.iter().find(|(name, _)| name == key).map(|(_, value)| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| value.to_string())
            })
        };
        let (Some(lat), Some(lng)) = (coordinate("lat"), coordinate("lng")) else {
            return Ok(Vec::new());
        };
        let mut result = response("timezone", self.timezone_reply(&lat, &lng))?
            .map_or_else(Vec::new, |reply| timezone_fields(&reply));
        result.extend(city);
        Ok(result)
    }

    /// Return the public timezone fields for already formatted coordinates.
    pub fn get_timezone_fields(&mut self, lat: &str, lng: &str) -> super::Result<LocationFields> {
        Ok(timezone_fields(&self.timezone_reply(lat, lng)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        net::TcpListener,
        sync::{
            atomic::{AtomicUsize, Ordering},
            mpsc,
        },
        thread,
    };

    fn fixture(
        bodies: Vec<(u16, &'static str)>,
    ) -> (String, mpsc::Receiver<String>, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (send, receive) = mpsc::channel();
        let task = thread::spawn(move || {
            for (status, body) in bodies {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    stream.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                }
                send.send(String::from_utf8(request).unwrap()).unwrap();
                write!(stream, "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        (address, receive, task)
    }

    #[test]
    fn upstream_http_and_native_cache_preserve_public_fields_and_parameters() {
        let (address, requests, task) = fixture(vec![
            (
                200,
                r#"{"geonames":[{"name":"Rome","lat":"41.9","lng":"12.5","countryCode":"IT"}]}"#,
            ),
            (200, r#"{"timezoneId":"Europe/Rome"}"#),
        ]);
        let transport = HttpGeonamesTransport::with_endpoints(
            &format!("{address}/searchJSON"),
            &format!("{address}/timezoneJSON"),
        );
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let cache = std::env::temp_dir().join(format!(
            "kerykeion-native-geo-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut client = super::super::FetchGeonames::new(
            "Rome & Roma",
            "IT",
            "owned",
            1,
            Some(&cache),
            &transport,
        );
        let first = client.get_serialized_fields().unwrap();
        assert_eq!(
            first
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>(),
            [
                "timezonestr",
                "from_tz_cache",
                "name",
                "lat",
                "lng",
                "countryCode",
                "from_country_cache"
            ]
        );
        assert_eq!(first[1].1, false);
        assert_eq!(first[6].1, false);
        let second = client.get_serialized_fields().unwrap();
        assert_eq!(second[1].1, true);
        assert_eq!(second[6].1, true);
        task.join().unwrap();
        let rows = requests.try_iter().collect::<Vec<_>>();
        assert_eq!(rows.len(), 2);
        assert!(rows[0].starts_with("GET /searchJSON?"));
        assert!(rows[0].contains("featureClass=A&featureClass=P"));
        assert!(rows[1].starts_with("GET /timezoneJSON?lat=41.9&lng=12.5&username=owned"));
        let _ = std::fs::remove_dir_all(client.cache_store_name());
    }

    #[test]
    fn http_and_invalid_json_failures_have_credential_free_messages() {
        for (status, body) in [(503, "{}"), (200, "{invalid")] {
            let (address, _requests, task) = fixture(vec![(status, body)]);
            let transport = HttpGeonamesTransport::with_endpoints(&address, &address);
            let error = transport
                .search_city(&CitySearchQuery::from_raw_strings("x", "IT", "secret-user"))
                .unwrap_err();
            assert!(!error.to_string().contains("secret-user"));
            assert!(!error.to_string().contains(&address));
            task.join().unwrap();
        }
    }
}
