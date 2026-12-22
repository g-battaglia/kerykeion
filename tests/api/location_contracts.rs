//! Typed GeoNames responses, cache/credential selection and current location.

use kerykeion_core::KerykeionError;
use kerykeion_core::subjects::location::cache_names::{CacheName, choose_cache_name};
use kerykeion_core::subjects::location::client::HttpGeonamesTransport as ClientHttpTransport;
use kerykeion_core::subjects::location::{
    CitySearchQuery, DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS, DEFAULT_GEONAMES_USERNAME,
    FetchGeonames, GEONAMES_DEFAULT_USERNAME_WARNING, GEONAMES_USERNAME_ENV_VAR, GeonamesTransport,
    HttpGeonamesTransport, IsoLocationLookup, LocationLookup, TimezoneQuery, TransportError,
    cache_store_name, merge_place_inputs, resolve_current_tz_capture_with_environment,
    resolve_geonames_username, resolve_iso_online_location_with_environment, resolve_iso_username,
    resolve_online_location_with_environment,
};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

struct CacheFixture(PathBuf);

impl CacheFixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "kerykeion-rust-location-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}

impl Drop for CacheFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct GeonamesFixture {
    namespace: Option<&'static str>,
    search_error: bool,
    timezone_error: bool,
    calls: RefCell<Vec<(&'static str, String)>>,
}

impl GeonamesTransport for GeonamesFixture {
    fn cache_namespace(&self) -> String {
        self.namespace.unwrap_or("").into()
    }

    fn search_city(&self, query: &CitySearchQuery) -> Result<Value, TransportError> {
        self.calls
            .borrow_mut()
            .push(("search", query.username.clone()));
        assert_eq!(query.city, "Fixture city");
        assert_eq!(query.nation, "FR");
        if self.search_error {
            return Err(TransportError::new("search fixture refused"));
        }
        Ok(
            json!({"geonames": [{"name": "Returned city", "lat": "41.25", "lng": "12.5", "countryCode": "IT"}]}),
        )
    }

    fn timezone_for(&self, query: &TimezoneQuery) -> Result<Value, TransportError> {
        self.calls
            .borrow_mut()
            .push(("timezone", query.username.clone()));
        assert_eq!(query.lat, "41.25");
        assert_eq!(query.lng, "12.5");
        if self.timezone_error {
            return Err(TransportError::new("timezone fixture refused"));
        }
        Ok(json!({"timezoneId": self.namespace.unwrap_or("Europe/Rome")}))
    }
}

#[test]
fn serialized_geo_fields_report_failed_leg_and_propagate_cache_io() {
    let cache = CacheFixture::new();
    let base = cache.0.join("responses");
    for (search_error, timezone_error) in [(true, false), (false, true), (false, false)] {
        let transport = GeonamesFixture {
            search_error,
            timezone_error,
            ..GeonamesFixture::default()
        };
        let mut client = FetchGeonames::new(
            "Fixture city",
            "FR",
            "fixture-user",
            0,
            Some(&base),
            &transport,
        );
        let mut reports = Vec::new();
        let fields = client
            .get_serialized_fields_with_errors(&mut |family, message| {
                reports.push((family.to_owned(), message.to_owned()));
            })
            .unwrap();
        let expected: [(String, Value); 5] = [
            ("name".into(), json!("Returned city")),
            ("lat".into(), json!("41.25")),
            ("lng".into(), json!("12.5")),
            ("countryCode".into(), json!("IT")),
            ("from_country_cache".into(), json!(false)),
        ];
        let mut calls = vec![("search", "fixture-user".to_owned())];
        if search_error {
            assert!(fields.is_empty());
            assert_eq!(
                reports,
                [(
                    "search".to_owned(),
                    "GeoNames request failed: search fixture refused".to_owned()
                )]
            );
        } else {
            calls.push(("timezone", "fixture-user".to_owned()));
            if timezone_error {
                assert_eq!(
                    reports,
                    [(
                        "timezone".to_owned(),
                        "GeoNames request failed: timezone fixture refused".to_owned()
                    )]
                );
                assert_eq!(fields, expected);
            } else {
                assert!(reports.is_empty());
                assert_eq!(
                    &fields[..2],
                    [
                        ("timezonestr".to_owned(), json!("Europe/Rome")),
                        ("from_tz_cache".to_owned(), json!(false)),
                    ]
                );
                assert_eq!(&fields[2..], expected);
            }
        }
        assert_eq!(transport.calls.into_inner(), calls);
    }

    let blocked = cache_store_name(&base, 1);
    fs::write(&blocked, b"occupies the selected store path").unwrap();
    let transport = GeonamesFixture::default();
    let mut client = FetchGeonames::new(
        "Fixture city",
        "FR",
        "fixture-user",
        1,
        Some(&base),
        &transport,
    );
    let error = client
        .get_serialized_fields_with_errors(&mut |_, _| panic!("cache IO is not reportable"))
        .unwrap_err();
    assert!(
        matches!(error, KerykeionError::IoError { path, .. } if path == blocked.display().to_string())
    );
    assert_eq!(
        transport.calls.into_inner(),
        [("search", "fixture-user".to_owned())]
    );
}

#[test]
fn transport_namespace_partitions_the_same_coordinate_cache() {
    struct DefaultNamespace;
    impl GeonamesTransport for DefaultNamespace {
        fn search_city(&self, _: &CitySearchQuery) -> Result<Value, TransportError> {
            panic!("reading the default namespace must not search")
        }
        fn timezone_for(&self, _: &TimezoneQuery) -> Result<Value, TransportError> {
            panic!("reading the default namespace must not resolve timezone")
        }
    }
    assert_eq!(DefaultNamespace.cache_namespace(), "");

    let cache = CacheFixture::new();
    let base = cache.0.join("namespaces");
    let zones = ["Europe/Rome", "Etc/UTC"];
    let transports = zones.map(|name| GeonamesFixture {
        namespace: Some(name),
        ..GeonamesFixture::default()
    });
    for (index, from_cache) in [(0, false), (1, false), (0, true), (1, true)] {
        let mut service = FetchGeonames::new(
            "Fixture city",
            "FR",
            "fixture-user",
            1,
            Some(&base),
            &transports[index],
        );
        let reply = service.timezone_reply("41.25", "12.5").unwrap();
        assert_eq!(reply.payload, json!({"timezoneId": zones[index]}));
        assert_eq!(reply.from_cache, from_cache);
    }
    for transport in transports {
        assert_eq!(
            transport.calls.into_inner(),
            [("timezone", "fixture-user".to_owned())]
        );
    }
}

#[test]
fn opening_an_http_resource_streams_raw_bytes_and_sanitizes_refusal() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let fixture = std::thread::spawn(move || {
        for (path, status, body) in [
            ("/payload", "200 OK", &b"\x00native raw bytes\xff"[..]),
            (
                "/missing?username=fixture-secret",
                "404 Not Found",
                &b""[..],
            ),
        ] {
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
            assert!(
                String::from_utf8(request)
                    .unwrap()
                    .starts_with(&format!("GET {path} HTTP/1.1\r\n"))
            );
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(body).unwrap();
        }
    });

    let public = HttpGeonamesTransport::new();
    let mut bytes = Vec::new();
    public
        .open_reader(&format!("{address}/payload"))
        .unwrap()
        .read_to_end(&mut bytes)
        .unwrap();
    assert_eq!(bytes, b"\x00native raw bytes\xff");
    let error = ClientHttpTransport::open_reader(
        &public,
        &format!("{address}/missing?username=fixture-secret"),
    )
    .err()
    .unwrap();
    assert_eq!(
        error.to_string(),
        "GeoNames request failed: HTTP resource could not be opened"
    );
    fixture.join().unwrap();
}

#[test]
fn lookup_fields_select_cache_lifetime_and_shared_warning_in_both_paths() {
    struct WarningLog;
    thread_local! {
        static WARNINGS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }
    impl log::Log for WarningLog {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.level() == log::Level::Warn
        }
        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata()) {
                let message = record.args().to_string();
                if message == GEONAMES_DEFAULT_USERNAME_WARNING {
                    WARNINGS.with_borrow_mut(|warnings| warnings.push(message));
                }
            }
        }
        fn flush(&self) {}
    }
    log::set_logger(&WarningLog).unwrap();
    log::set_max_level(log::LevelFilter::Warn);

    let cache = CacheFixture::new();
    let birth = cache.0.join("birth");
    let iso = cache.0.join("iso");
    let environment = |key: &str| {
        assert_eq!(
            key, GEONAMES_USERNAME_ENV_VAR,
            "explicit cache path bypasses cache environment"
        );
        None
    };
    let birth_service = GeonamesFixture::default();
    for (days, suppressed) in [(1, false), (1, true), (0, true), (0, true)] {
        let location = resolve_online_location_with_environment(
            LocationLookup {
                city: Some("Fixture city"),
                nation: Some("FR"),
                online: true,
                cache_expire_after_days: days,
                cache_name: Some(&birth),
                suppress_geonames_warning: suppressed,
                ..LocationLookup::default()
            },
            &birth_service,
            &environment,
        )
        .unwrap();
        assert_eq!(location.lng, 12.5);
        assert_eq!(location.tz_str, "Europe/Rome");
        assert_eq!(location.nation, "FR");
    }
    assert_eq!(
        birth_service.calls.into_inner(),
        (0..3)
            .flat_map(|_| [
                ("search", DEFAULT_GEONAMES_USERNAME.to_owned()),
                ("timezone", DEFAULT_GEONAMES_USERNAME.to_owned()),
            ])
            .collect::<Vec<_>>()
    );
    assert!(cache_store_name(&birth, 1).is_dir());
    assert!(!cache_store_name(&birth, 0).exists());
    WARNINGS.with_borrow_mut(|warnings| {
        assert_eq!(*warnings, [GEONAMES_DEFAULT_USERNAME_WARNING]);
        warnings.clear();
    });

    let iso_service = GeonamesFixture::default();
    for suppressed in [false, true] {
        let location = resolve_iso_online_location_with_environment(
            IsoLocationLookup {
                city: Some("Fixture city"),
                nation: Some("FR"),
                lng: Some(55.25),
                online: true,
                geonames_username: Some(DEFAULT_GEONAMES_USERNAME),
                suppress_geonames_warning: suppressed,
                cache_name: Some(&iso),
                ..IsoLocationLookup::default()
            },
            &iso_service,
            &environment,
        )
        .unwrap();
        assert_eq!(location.lat, 41.25);
        assert_eq!(location.lng, 55.25);
        assert_eq!(location.city, "Fixture city");
        assert_eq!(location.nation, "FR");
    }
    assert_eq!(
        iso_service.calls.into_inner(),
        [
            ("search", DEFAULT_GEONAMES_USERNAME.to_owned()),
            ("timezone", DEFAULT_GEONAMES_USERNAME.to_owned()),
        ]
    );
    assert!(cache_store_name(&iso, DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS).is_dir());
    WARNINGS.with_borrow(|warnings| assert_eq!(*warnings, [GEONAMES_DEFAULT_USERNAME_WARNING]));
}

#[test]
fn current_capture_reads_credential_lazily_and_retains_raw_coordinates() {
    let cache = CacheFixture::new();
    let selected = cache.0.join("current");
    let environment = RefCell::new(Vec::new());
    let getenv = |key: &str| {
        environment.borrow_mut().push(key.to_owned());
        assert_eq!(key, GEONAMES_USERNAME_ENV_VAR);
        Some("fixture-current".into())
    };
    let transport = GeonamesFixture::default();
    let request = LocationLookup {
        lat: Some(41.25),
        lng: Some(12.5),
        online: true,
        cache_name: Some(&selected),
        ..LocationLookup::default()
    };
    let captured =
        resolve_current_tz_capture_with_environment(request.clone(), &transport, &getenv).unwrap();
    assert_eq!(captured.tz_str.as_deref(), Some("Europe/Rome"));
    assert_eq!(captured.lat, Some(41.25));
    assert_eq!(captured.lng, Some(12.5));
    assert_eq!(
        captured.geonames_username.as_deref(),
        Some("fixture-current")
    );
    assert_eq!(*environment.borrow(), [GEONAMES_USERNAME_ENV_VAR]);
    assert_eq!(
        *transport.calls.borrow(),
        [("timezone", "fixture-current".to_owned())]
    );

    let idle = resolve_current_tz_capture_with_environment(
        LocationLookup {
            tz_str: Some("provided-zone"),
            ..request
        },
        &transport,
        &|_| panic!("complete timezone must bypass credential and cache environment"),
    )
    .unwrap();
    assert_eq!(idle.tz_str.as_deref(), Some("provided-zone"));
    assert_eq!(idle.geonames_username, None);
    assert_eq!(transport.calls.into_inner().len(), 1);
}

#[test]
fn credential_and_raw_cache_name_precedence_preserve_owned_values() {
    let selected_env = std::env::var(GEONAMES_USERNAME_ENV_VAR)
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_GEONAMES_USERNAME.to_owned());
    assert_eq!(resolve_geonames_username(Some("explicit")), "explicit");
    assert_eq!(resolve_geonames_username(Some("")), selected_env);
    assert_eq!(resolve_geonames_username(None), selected_env);
    assert_eq!(resolve_iso_username(Some("explicit")), "explicit");
    assert_eq!(resolve_iso_username(Some("")), "");
    assert_eq!(
        resolve_iso_username(Some(DEFAULT_GEONAMES_USERNAME)),
        selected_env
    );
    assert_eq!(resolve_iso_username(None), selected_env);

    let from_explicit = choose_cache_name::<_, ()>(
        Some(String::from("explicit-path")),
        || panic!("explicit selection bypasses the environment"),
        || panic!("explicit selection bypasses the default"),
    )
    .unwrap();
    let CacheName::Convert(value) = from_explicit else {
        panic!("explicit name requires conversion")
    };
    assert_eq!(value, "explicit-path");

    let from_environment = choose_cache_name(
        None,
        || Ok::<_, ()>(Some("environment-path".to_owned())),
        || panic!("environment selection bypasses the default"),
    )
    .unwrap();
    let CacheName::Convert(value) = from_environment else {
        panic!("environment name requires conversion")
    };
    assert_eq!(value, "environment-path");

    let from_default =
        choose_cache_name(None, || Ok::<_, ()>(None), || Ok("live default".to_owned())).unwrap();
    let CacheName::Default(value) = from_default else {
        panic!("live default remains untouched")
    };
    assert_eq!(value, "live default");
    assert!(matches!(
        choose_cache_name::<String, _>(
            None,
            || Err("original cache environment error"),
            || panic!("environment failure bypasses the default")
        ),
        Err("original cache environment error")
    ));
}

#[test]
fn merged_place_keeps_declared_nation_and_the_raw_longitude_word() {
    let coordinate = merge_place_inputs(
        None,
        Some("FR".into()),
        Some(10.0),
        Some(-0.0),
        Some("Etc/UTC".into()),
        None,
        false,
    )
    .unwrap();
    assert_eq!(coordinate.nation.as_deref(), Some("FR"));
    assert_eq!(coordinate.lng.unwrap().to_bits(), (-0.0_f64).to_bits());
    assert!(!coordinate.online);
    let city = merge_place_inputs(
        Some("Fixture city".into()),
        Some("IT".into()),
        None,
        None,
        None,
        None,
        false,
    )
    .unwrap();
    assert_eq!(city.nation.as_deref(), Some("IT"));
    assert_eq!(city.lng, None);
    assert!(city.online);
}
