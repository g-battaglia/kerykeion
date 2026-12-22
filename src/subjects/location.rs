//! Offline location provider and injectable `GeoNames` service.
//!
//! Port of the pinned `kerykeion.geonames.fetcher` module (`FetchGeonames`,
//! cache-name rules, transient-error filter) and the location half of
//! `kerykeion.astrological_subject.factory` (`LocationData`,
//! `fetch_from_geonames`, `prepare_for_calculation`, the default-username
//! warning and the `from_birth_data` online-resolution block).
//!
//! HTTP exchanges use [`GeonamesTransport`]. The standard client is
//! [`HttpGeonamesTransport`]; offline callers may explicitly use [`SealedTransport`].
//!
//! Units and conventions: latitude/longitude are decimal degrees
//! (north/east positive), timezones are IANA keys, cache TTLs are whole
//! days. Coordinates arrive from `GeoNames` as strings and are parsed to
//! `f64` only in [`LocationData::fetch_from_geonames`], exactly like the
//! source (a non-numeric payload surfaces the source's invalid-coordinates
//! error, not a parse panic).
//!
//! Source defaults preserved here: city `"Greenwich"`, nation `"GB"`,
//! latitude `51.5074`, longitude `0.0`, timezone `"Etc/GMT"`, `GeoNames`
//! username `"century.boy"` (via `KERYKEION_GEONAMES_USERNAME`), cache
//! store `~/.kerykeion/cache/kerykeion_geonames_cache` (via
//! `KERYKEION_GEONAMES_CACHE_NAME`) with a `_<days>d` TTL suffix, 30-day
//! TTL, and the `https://secure.geonames.org` endpoints.
//!
//! The native client uses upstream ureq with rustls and a small file-backed
//! TTL cache. The cache stores Kerykeion JSON records, including stable negative
//! responses; quota, timeout, overload and credential failures are not cached.
//! Its internal format and HTTP session behavior are deliberately independent
//! of the Python source's third-party libraries.
//!
//! # Example
//!
//! ```
//! use kerykeion_core::subjects::location::{LocationData, SealedTransport, resolve_online_location, LocationLookup};
//!
//! // Offline: explicit coordinates never touch the network (the sealed
//! // transport would refuse, so reaching it is a test failure).
//! let location = resolve_online_location(
//!     LocationLookup {
//!         city: None,
//!         nation: None,
//!         lat: Some(41.9028),
//!         lng: Some(12.4964),
//!         tz_str: Some("Europe/Rome"),
//!         online: false,
//!         ..LocationLookup::default()
//!     },
//!     &SealedTransport,
//! )
//! .expect("offline coordinates resolve without a lookup");
//! assert_eq!(location.city, "Greenwich");
//! assert_eq!(location.tz_str, "Europe/Rome");
//! ```

/// Shared decoded response policies for typed and live caller objects.
pub mod geonames_response;

/// Shared cache selection and public session construction/lifecycle policy.
pub mod cache_names;

/// Blocking `GeoNames` client using upstream ureq and its rustls TLS backend.
pub mod client;
pub use client::HttpGeonamesTransport;

/// Shared source birth-location policy over existing native lookup services.
pub mod birth_location;

/// Shared ISO/current location policy over existing clients and preparation.
pub mod time_location;

mod response_cache;

/// Optional caller callback for non-fatal location warnings.
pub(crate) type LocationWarning<'a> = Option<&'a dyn Fn(&str) -> Result<()>>;

use response_cache::ResponseCache;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::Value;

use crate::foundation::error::{KerykeionError, Result};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Default `GeoNames` username, shared by every caller without credentials.
///
/// Using it is rate-limited (2000 requests/hour, shared) and logs the
/// [`GEONAMES_DEFAULT_USERNAME_WARNING`]; register a free account at
/// `https://www.geonames.org/login` instead.
pub const DEFAULT_GEONAMES_USERNAME: &str = "century.boy";

/// Environment variable overriding [`DEFAULT_GEONAMES_USERNAME`].
pub const GEONAMES_USERNAME_ENV_VAR: &str = "KERYKEION_GEONAMES_USERNAME";

/// Default on-disk location of the `GeoNames` HTTP cache.
///
/// A working-directory-relative default would scatter cache files across
/// every directory the library happens to be invoked from, so the default
/// lives under the invoking user's home directory, like the source.
pub const DEFAULT_GEONAMES_CACHE_DIR: &str = ".kerykeion/cache/kerykeion_geonames_cache";

/// Environment variable overriding the cache store location.
pub const GEONAMES_CACHE_ENV_VAR: &str = "KERYKEION_GEONAMES_CACHE_NAME";

/// Default cache time-to-live, in whole days.
pub const DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS: u32 = 30;

/// `GeoNames` city-search endpoint (HTTPS: credentials never travel in
/// cleartext).
pub const GEONAMES_SEARCH_URL: &str = "https://secure.geonames.org/searchJSON";

/// `GeoNames` timezone endpoint (HTTPS).
pub const GEONAMES_TIMEZONE_URL: &str = "https://secure.geonames.org/timezoneJSON";

/// Warning logged when a lookup runs under the shared default username.
///
/// Byte-identical to the source `GEONAMES_DEFAULT_USERNAME_WARNING`.
pub const GEONAMES_DEFAULT_USERNAME_WARNING: &str = "\n********\nNO GEONAMES USERNAME SET!\nUsing the default geonames username is not recommended, please set a custom one!\nYou can get one for free here:\nhttps://www.geonames.org/login\nYou can set the username via the KERYKEION_GEONAMES_USERNAME environment variable\nor by passing the geonames_username parameter.\nKeep in mind that the default username is limited to 2000 requests per hour and is shared with everyone else using this library.\n********";

/// Fallback city when none is given, like the source.
pub const DEFAULT_CITY: &str = "Greenwich";
/// Fallback nation when none is given, like the source.
pub const DEFAULT_NATION: &str = "GB";
/// Fallback latitude (Greenwich) when none is given, like the source.
pub const DEFAULT_LATITUDE: f64 = 51.5074;
/// Fallback longitude (Greenwich) when none is given, like the source.
pub const DEFAULT_LONGITUDE: f64 = 0.0;
/// Fallback timezone when none is given, like the source.
pub const DEFAULT_TZ_STR: &str = "Etc/GMT";

/// `GeoNames` `status.value` codes for transient failures (rate limits,
/// timeouts, overload) that must never be cached: caching them would serve
/// a stale error until the entry expires.
///
/// See `https://www.geonames.org/export/webservice-exception.html`.
pub const TRANSIENT_GEONAMES_ERROR_CODES: [i64; 5] = [
    13, // database timeout
    18, // daily limit of credits exceeded
    19, // hourly limit of credits exceeded
    20, // weekly limit of credits exceeded
    22, // server overloaded exception
];

/// `GeoNames` `status.value` codes for credential failures. Not transient,
/// but caching them would serve a stale auth failure after the credential
/// is fixed.
pub const AUTH_GEONAMES_ERROR_CODES: [i64; 1] = [
    10, // authorization exception (invalid username)
];

/// Offline-mode error, verbatim from `from_birth_data`.
pub const OFFLINE_LOCATION_ERROR: &str =
    "For offline mode, you must provide timezone (tz_str) and coordinates (lat, lng)";

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

/// Resolve the `GeoNames` username: explicit argument, then the
/// `KERYKEION_GEONAMES_USERNAME` environment variable, then the shared
/// default. An explicitly empty username counts as absent, like the
/// source's falsy check.
pub fn resolve_geonames_username(explicit: Option<&str>) -> String {
    resolve_geonames_username_with(explicit, &|key| std::env::var(key).ok())
}

/// [`resolve_geonames_username`] with an injectable environment reader.
///
/// Tests pass a stub mapping instead of mutating the process environment
/// (mutating it is `unsafe` and serializes the whole suite); production
/// callers use [`resolve_geonames_username`].
pub fn resolve_geonames_username_with(
    explicit: Option<&str>,
    getenv: &dyn Fn(&str) -> Option<String>,
) -> String {
    explicit
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .or_else(|| getenv(GEONAMES_USERNAME_ENV_VAR).filter(|name| !name.is_empty()))
        .unwrap_or_else(|| DEFAULT_GEONAMES_USERNAME.to_owned())
}

/// Whether `username` is the shared default (the warning condition).
pub fn is_default_geonames_username(username: &str) -> bool {
    username == DEFAULT_GEONAMES_USERNAME
}

/// Whether the shared-default-username warning fires for one lookup.
///
/// Pure seam over the pin's `factory.py` gate (`geonames_username is None
/// and online and (lat is None or lng is None or not tz_str)`): only an
/// absent username argument (`None`, never an explicit `""`, which the pin
/// resolves via `or` without warning) on a lookup that actually runs, whose
/// resolved credential is the shared default and whose warning is not
/// suppressed. `needs_lookup` is the same online-and-incomplete condition
/// the caller computed; `resolved_is_default` is
/// [`is_default_geonames_username`] on the resolved credential.
pub fn should_warn_default_username(
    explicit: Option<&str>,
    needs_lookup: bool,
    resolved_is_default: bool,
    suppress: bool,
) -> bool {
    explicit.is_none() && needs_lookup && resolved_is_default && !suppress
}

/// Resolve the cache store: explicit argument, then the
/// `KERYKEION_GEONAMES_CACHE_NAME` environment variable, then the
/// per-user default under the home directory.
pub fn resolve_cache_name(explicit: Option<&Path>) -> PathBuf {
    resolve_cache_name_with(explicit, &|key| std::env::var(key).ok())
}

/// [`resolve_cache_name`] with an injectable environment reader (see
/// [`resolve_geonames_username_with`]). The default arm reads the
/// process-global override when one is set (see [`set_default_cache_name`]);
/// tests covering override precedence without touching shared state use
/// [`resolve_cache_name_with_all`].
pub fn resolve_cache_name_with(
    explicit: Option<&Path>,
    getenv: &dyn Fn(&str) -> Option<String>,
) -> PathBuf {
    resolve_cache_name_using(explicit, getenv, &|| {
        default_cache_name_override().unwrap_or_else(default_cache_name)
    })
}

/// Resolve cache configuration using only the supplied environment reader.
/// The existing explicit/environment/shared-default precedence is unchanged;
/// the compiled home fallback reads this provider rather than process HOME.
/// Values remain lazy until the shared cache-selection stage needs them.
pub fn resolve_cache_name_with_environment(
    explicit: Option<&Path>,
    getenv: &dyn Fn(&str) -> Option<String>,
) -> PathBuf {
    resolve_cache_name_using(explicit, getenv, &|| {
        default_cache_name_override().unwrap_or_else(|| default_cache_name_with(getenv("HOME")))
    })
}

/// Share cache selection while leaving the caller's default service lazy.
fn resolve_cache_name_using(
    explicit: Option<&Path>,
    getenv: &dyn Fn(&str) -> Option<String>,
    default: &dyn Fn() -> PathBuf,
) -> PathBuf {
    let selected: std::result::Result<_, std::convert::Infallible> = cache_names::choose_cache_name(
        explicit.map(Path::to_path_buf),
        || {
            Ok(getenv(GEONAMES_CACHE_ENV_VAR)
                .filter(|name| !name.is_empty())
                .map(PathBuf::from))
        },
        || Ok(default()),
    );
    match selected.unwrap_or_else(|error| match error {}) {
        cache_names::CacheName::Convert(value) | cache_names::CacheName::Default(value) => value,
    }
}

/// [`resolve_cache_name`] with an injectable environment reader and an
/// explicitly supplied default override. The process-global override mutex is
/// never read; the final compiled-default arm still reads the host HOME value.
///
/// Mirrors the pin's `_resolve_cache_name` over the mutable
/// `FetchGeonames.default_cache_name` class attribute: an explicit
/// argument wins, then a non-empty environment override, then the global
/// override, then the compiled per-user default. An empty environment
/// value counts as absent, like the source's falsy check.
pub fn resolve_cache_name_with_all(
    explicit: Option<&Path>,
    getenv: &dyn Fn(&str) -> Option<String>,
    global_override: Option<&Path>,
) -> PathBuf {
    let selected: std::result::Result<_, std::convert::Infallible> = cache_names::choose_cache_name(
        explicit.map(Path::to_path_buf),
        || {
            Ok(getenv(GEONAMES_CACHE_ENV_VAR)
                .filter(|name| !name.is_empty())
                .map(PathBuf::from))
        },
        || {
            Ok(global_override
                .map(Path::to_path_buf)
                .unwrap_or_else(default_cache_name))
        },
    );
    match selected.unwrap_or_else(|error| match error {}) {
        cache_names::CacheName::Convert(value) | cache_names::CacheName::Default(value) => value,
    }
}

/// Process-global default-cache override: the source's mutable
/// `FetchGeonames.default_cache_name` class attribute.
///
/// [`set_default_cache_name`] replaces it; the lock serializes concurrent
/// readers and writers, and a poisoned lock is recovered rather than
/// panicking lookups.
static DEFAULT_CACHE_NAME_OVERRIDE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Override the default cache store process-wide, like the source's
/// `FetchGeonames.set_default_cache_name` classmethod.
///
/// The override sits below the explicit argument and the environment in
/// [`resolve_cache_name`] precedence and replaces only the compiled
/// per-user default, so already-configured callers are unaffected. Only
/// `&Path` is accepted (the pin also takes `str`; callers convert).
/// Use [`clear_default_cache_name`] to restore the compiled default.
pub fn set_default_cache_name(cache_name: &Path) {
    let mut guard = DEFAULT_CACHE_NAME_OVERRIDE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = Some(cache_name.to_path_buf());
}

/// Restore the compiled per-user default cache store, undoing
/// [`set_default_cache_name`].
pub fn clear_default_cache_name() {
    let mut guard = DEFAULT_CACHE_NAME_OVERRIDE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = None;
}

/// Read the live process-global override, if one is set (private seam;
/// public callers go through [`resolve_cache_name`]).
fn default_cache_name_override() -> Option<PathBuf> {
    DEFAULT_CACHE_NAME_OVERRIDE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// The compiled default cache store (`~/.kerykeion/cache/...`).
///
/// `std` exposes no home-directory lookup, so `$HOME` is read directly;
/// when it is absent or empty the path falls back to the current
/// directory. This returns the native file-store base without filesystem IO;
/// [`FetchGeonames::new`] adds its TTL suffix. The public live Path.home service
/// has a separately preserved home-lookup contract in [`cache_names`].
pub fn default_cache_name() -> PathBuf {
    default_cache_name_with(std::env::var("HOME").ok())
}

/// [`default_cache_name`] over an explicit home directory (test seam).
pub fn default_cache_name_with(home: Option<String>) -> PathBuf {
    match home.filter(|home| !home.is_empty()) {
        Some(home) => PathBuf::from(home).join(DEFAULT_GEONAMES_CACHE_DIR),
        None => PathBuf::from(DEFAULT_GEONAMES_CACHE_DIR),
    }
}

/// Segregate the store by TTL: the expiry of a cached entry is fixed at
/// write time, so instances with different TTLs must never share entries.
/// Mirrors the source `_<days>d` stem suffix.
pub fn cache_store_name(base: &Path, expire_after_days: u32) -> PathBuf {
    let stem = base
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    base.with_file_name(cache_names::cache_stem_name(
        &stem,
        &expire_after_days.to_string(),
    ))
}

/// Serialize the bounded coordinate fields of a `GeoNames` timezone query.
/// Whole degrees keep one decimal and fractional coordinates use shortest
/// round-trip decimal text to preserve the established request bytes.
fn timezone_query_coordinate(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

/// Whether a decoded `GeoNames` payload may be cached.
///
/// Mirrors `_should_cache_geonames_response`: non-object payloads are never
/// cached (a list or scalar passes the `status` check silently, so it is
/// rejected here); a `status` object carrying a transient or credential
/// error code is never cached; a genuine stable-negative result (code 15,
/// "no result found") stays cacheable. A non-object `status`, or a code
/// that is not numeric is cacheable unless it is an unhashable container.
/// Numeric equality admits integer-valued floating codes like `13.0`, as in
/// the source membership test; no string-to-number conversion occurs.
pub fn should_cache_response(payload: &Value) -> bool {
    geonames_response::cache_decoded(payload)
}

// ---------------------------------------------------------------------------
// Transport
// ---------------------------------------------------------------------------

/// Failure of one `GeoNames` HTTP exchange.
///
/// The message never carries the username (it is a credential): transports
/// must scrub query strings before reporting, like the source logging the
/// endpoint only.
#[derive(Debug, Clone, PartialEq)]
pub struct TransportError {
    /// Human-readable cause (timeout, refused connection, sealed binary...).
    pub message: String,
}

impl TransportError {
    /// Build a transport error from a cause description.
    pub fn new(message: impl Into<String>) -> Self {
        TransportError {
            message: message.into(),
        }
    }

    /// The refusal used where no network exists (offline binaries, tests
    /// that must prove they never call out).
    pub fn sealed() -> Self {
        TransportError {
            message: "online GeoNames lookup is sealed: this binary performs no network requests; pass --lat/--lng/--tz instead (library users supply a GeonamesTransport)".to_owned(),
        }
    }
}

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GeoNames request failed: {}", self.message)
    }
}

impl std::error::Error for TransportError {}

/// City-search query: the pinned `searchJSON` parameters.
///
/// `maxRows` is always 1 and `style` always `SHORT`; `featureClass` travels
/// as the pin's two-element list `["A", "P"]` (places), serialized as
/// repeated query params rather than a single `A,P` value — the
/// native transport consumes [`CitySearchQuery::wire_parameters`]. The
/// canonical cache key below renders it `A,P` for readability; the key is
/// internal and never sent.
#[derive(Debug, Clone, PartialEq)]
pub struct CitySearchQuery {
    /// City name (`q`).
    pub city: String,
    /// Two-letter country code (`country`).
    pub nation: String,
    /// Account for the city search. Do not log this credential.
    pub username: String,
}

impl CitySearchQuery {
    /// Build a raw string query through the shared city field declarations.
    ///
    /// No normalization, transport or cache IO occurs; strings retain contents.
    pub fn from_raw_strings(city: &str, nation: &str, username: &str) -> Self {
        let [(_, city), (_, nation), (_, username), ..] = geonames_response::city_parameters(
            city,
            nation,
            username,
            geonames_response::CITY_MAX_ROWS_TEXT,
            geonames_response::CITY_STYLE,
            geonames_response::CITY_FEATURE_CLASSES[0],
        );
        Self {
            city: city.to_owned(),
            nation: nation.to_owned(),
            username: username.to_owned(),
        }
    }

    /// Supply ordered wire parameters to the existing native HTTP adapter.
    ///
    /// Place classes use repeated keys, preserving the source list encoding.
    /// Credentials remain raw and are never logged. This performs no IO.
    pub fn wire_parameters(&self) -> [(&'static str, &str); 7] {
        let [q, country, username, max_rows, style, feature] = geonames_response::city_parameters(
            self.city.as_str(),
            self.nation.as_str(),
            self.username.as_str(),
            geonames_response::CITY_MAX_ROWS_TEXT,
            geonames_response::CITY_STYLE,
            geonames_response::CITY_FEATURE_CLASSES[0],
        );
        [
            q,
            country,
            username,
            max_rows,
            style,
            feature,
            ("featureClass", geonames_response::CITY_FEATURE_CLASSES[1]),
        ]
    }
}

/// Timezone query: the pinned `timezoneJSON` parameters.
///
/// Coordinates travel as pre-formatted strings: the city path forwards the
/// raw `GeoNames` payload verbatim (even a malformed one — the factory
/// reports it, the service never invents a failure), while the
/// coordinates path formats `f64` Python-style.
#[derive(Debug, Clone, PartialEq)]
pub struct TimezoneQuery {
    /// Latitude (`lat`).
    pub lat: String,
    /// Longitude (`lng`).
    pub lng: String,
    /// Account for the timezone lookup. Do not log this credential.
    pub username: String,
}

impl TimezoneQuery {
    /// Preserve preformatted raw coordinates through shared query ordering.
    ///
    /// Values travel unchanged; no conversion, geometry or network IO occurs.
    pub fn from_raw_strings(lat: &str, lng: &str, username: &str) -> Self {
        let [(_, lat), (_, lng), (_, username)] = geonames_response::timezone_parameters(
            lat.to_owned(),
            lng.to_owned(),
            username.to_owned(),
        );
        Self { lat, lng, username }
    }

    /// Build a query from numeric coordinates, formatting Python-style.
    pub fn from_coordinates(lat: f64, lng: f64, username: &str) -> Self {
        Self::from_raw_strings(
            &timezone_query_coordinate(lat),
            &timezone_query_coordinate(lng),
            username,
        )
    }
}

/// A decoded `GeoNames` reply and whether it came from either cache layer.
#[derive(Debug, Clone, PartialEq)]
pub struct GeonamesReply {
    /// Decoded endpoint body, without normalization or metadata injection.
    pub payload: Value,
    /// True only when the selected cache returned the response without HTTP.
    pub from_cache: bool,
}

/// Injectable `GeoNames` HTTP exchange.
///
/// Implementations perform the two pinned endpoints and return the decoded
/// JSON body. API-level errors (HTTP 200 with a `status` object), empty
/// results and decoded-but-misshapen payloads are NOT transport errors:
/// return the body and let [`FetchGeonames`] apply the source's validation.
/// Only I/O-level failures (timeout, refused connection, sealed binary)
/// become [`TransportError`]. A body that cannot be decoded at all has no
/// `Value` to return, so it surfaces as [`TransportError`] too (the pin
/// folds its `JSONDecodeError` arm into `{}` and then the missing-data
/// error; here the missing-data error stays reserved for decoded payloads).
///
/// Bound every exchange like the pin's `(3.05, 10)` connect/read timeout:
/// without a timeout a slow endpoint blocks the calling thread.
///
/// The transport is synchronous; one caller owns each lookup sequence.
pub trait GeonamesTransport {
    /// Partition cache entries when a transport selects a different service.
    /// Custom transports may retain the default namespace; this reads no IO.
    fn cache_namespace(&self) -> String {
        String::new()
    }

    /// Run the `searchJSON` city lookup, returning the decoded body.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError`] if the request fails or the response cannot be decoded.
    fn search_city(&self, query: &CitySearchQuery) -> std::result::Result<Value, TransportError>;

    /// Run the `timezoneJSON` lookup, returning the decoded body.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError`] if the request fails or the response cannot be decoded.
    fn timezone_for(&self, query: &TimezoneQuery) -> std::result::Result<Value, TransportError>;
}

/// Transport that refuses every lookup explicitly.
///
/// Used by offline binaries and by tests proving a path performs no
/// network call. The refusal surfaces as [`KerykeionError::NetworkError`]
/// (CLI exit 7, the pinned network arm).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SealedTransport;

impl GeonamesTransport for SealedTransport {
    fn search_city(&self, _query: &CitySearchQuery) -> std::result::Result<Value, TransportError> {
        Err(TransportError::sealed())
    }

    fn timezone_for(&self, _query: &TimezoneQuery) -> std::result::Result<Value, TransportError> {
        Err(TransportError::sealed())
    }
}

// ---------------------------------------------------------------------------
// Payloads
// ---------------------------------------------------------------------------

/// City-search result: raw `GeoNames` strings plus the cache flag.
///
/// Coordinates stay strings until [`LocationData::fetch_from_geonames`]
/// parses them, like the source keeping the raw payload in `city_data`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CitySearchData {
    /// `geonames[0].name`.
    pub name: Option<String>,
    /// `geonames[0].lat` (raw string).
    pub lat: Option<String>,
    /// `geonames[0].lng` (raw string).
    pub lng: Option<String>,
    /// `geonames[0].countryCode`.
    pub country_code: Option<String>,
    /// Whether this answer came from the local cache.
    pub from_country_cache: bool,
}

/// Timezone result plus the cache flag.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TimezoneData {
    /// `timezoneId`.
    pub timezonestr: Option<String>,
    /// Whether this answer came from the local cache.
    pub from_tz_cache: bool,
}

/// Merged lookup result of [`FetchGeonames::get_serialized_data`].
///
/// Mirrors the source `{**timezone_response, **city_data_response}` merge:
/// an empty value (all `None`) means the lookup failed and the factory
/// raises the source's missing-data error.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SerializedPlace {
    /// City name from the search response.
    pub name: Option<String>,
    /// Raw latitude string from the search response.
    pub lat: Option<String>,
    /// Raw longitude string from the search response.
    pub lng: Option<String>,
    /// Country code from the search response.
    pub country_code: Option<String>,
    /// Timezone from the timezone response.
    pub timezonestr: Option<String>,
    /// Whether the search leg came from the local cache.
    pub from_country_cache: bool,
    /// Whether the timezone leg came from the local cache.
    pub from_tz_cache: bool,
}

impl SerializedPlace {
    /// The failed-lookup value (every field `None`), like the source `{}`.
    pub fn empty() -> Self {
        SerializedPlace::default()
    }
}

// ---------------------------------------------------------------------------
// FetchGeonames
// ---------------------------------------------------------------------------

/// Cached `GeoNames` client over an injectable [`GeonamesTransport`].
///
/// Mirrors `FetchGeonames`: one client per city/nation pair, a TTL cache
/// shared by the search and timezone legs, and the transient-error filter.
/// The cache key covers the endpoint plus the full parameter set (including
/// the username), so different
/// credentials never share entries. Cache keys and usernames are never
/// logged.
///
/// The cache is two-level: this client's memory, then the shared
/// file-backed store under [`FetchGeonames::cache_store_name`] (one JSON
/// record per entry, write-time TTL, TTL-segregated directories), so
/// rebuilt clients and processes reuse entries. Disk hits keep their original
/// write-time expiry. There is no `close()`/context-manager
/// counterpart: entry files are opened per operation and no handle is held
/// (transports own and release their own resources).
#[derive(Debug)]
pub struct FetchGeonames<'a, T: GeonamesTransport + ?Sized> {
    /// City spelling used for both request and cache identity.
    city_name: String,
    /// Country filter passed to the city endpoint.
    country_code: String,
    /// Account used for both endpoints and their cache keys.
    username: String,
    /// Shared response policy for both lookup legs.
    cache: ResponseCache,
    /// Caller-selected transport, consulted only on misses.
    transport: &'a T,
}

impl<'a, T: GeonamesTransport + ?Sized> FetchGeonames<'a, T> {
    /// Build a client: `city_name`/`country_code` select the search,
    /// `username` is the credential, `cache_expire_after_days` the TTL,
    /// `cache_name` the store override (explicit, else environment, else
    /// the process-global default, else the per-user default — see
    /// [`resolve_cache_name`]; `&Path` only, the pin also accepts `str`,
    /// so callers convert).
    ///
    /// Construction is side-effect-free: the store directory is created
    /// lazily on the first cacheable write (the source creates the parent
    /// eagerly at construction instead).
    pub fn new(
        city_name: &str,
        country_code: &str,
        username: &str,
        cache_expire_after_days: u32,
        cache_name: Option<&Path>,
        transport: &'a T,
    ) -> Self {
        Self::with_resolved_cache(
            city_name,
            country_code,
            username,
            cache_expire_after_days,
            resolve_cache_name(cache_name),
            transport,
        )
    }

    /// Construct the same client with an explicit lazy environment service.
    /// No network or filesystem write occurs. Cache/HOME misses use the existing
    /// literal default and never retry process environment; shared override and
    /// TTL segregation retain their original precedence and errors.
    pub fn new_with_environment(
        city_name: &str,
        country_code: &str,
        username: &str,
        cache_expire_after_days: u32,
        cache_name: Option<&Path>,
        transport: &'a T,
        getenv: &dyn Fn(&str) -> Option<String>,
    ) -> Self {
        Self::with_resolved_cache(
            city_name,
            country_code,
            username,
            cache_expire_after_days,
            resolve_cache_name_with_environment(cache_name, getenv),
            transport,
        )
    }

    /// Construct the native TTL cache using the standard cache-name policy.
    /// No HTTP request runs during construction. The Result is retained for
    /// callers that use a checked location-service construction boundary.
    ///
    /// # Errors
    ///
    /// Currently infallible. Store and transport errors occur at lookup time.
    pub fn new_checked(
        city_name: &str,
        country_code: &str,
        username: &str,
        cache_expire_after_days: u32,
        cache_name: Option<&Path>,
        transport: &'a T,
    ) -> Result<Self> {
        Ok(Self::new(
            city_name,
            country_code,
            username,
            cache_expire_after_days,
            cache_name,
            transport,
        ))
    }

    /// Construct the native cache with a caller-supplied environment reader.
    /// No HTTP request is performed until a lookup is needed.
    ///
    /// # Errors
    ///
    /// Currently infallible. Store and transport errors occur at lookup time.
    pub fn new_with_environment_checked(
        city_name: &str,
        country_code: &str,
        username: &str,
        cache_expire_after_days: u32,
        cache_name: Option<&Path>,
        transport: &'a T,
        getenv: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Self> {
        Ok(Self::new_with_environment(
            city_name,
            country_code,
            username,
            cache_expire_after_days,
            cache_name,
            transport,
            getenv,
        ))
    }

    /// Allocate the existing client fields after cache selection, once.
    fn with_resolved_cache(
        city_name: &str,
        country_code: &str,
        username: &str,
        cache_expire_after_days: u32,
        cache_name: PathBuf,
        transport: &'a T,
    ) -> Self {
        Self {
            city_name: city_name.to_owned(),
            country_code: country_code.to_owned(),
            username: username.to_owned(),
            cache: ResponseCache::new(&cache_name, cache_expire_after_days),
            transport,
        }
    }

    /// The final selected store path, without another lookup or conversion.
    /// Every client retains its TTL-segregated native JSON-store directory.
    pub fn cache_store_name(&self) -> &Path {
        self.cache.store_name()
    }

    /// Canonical cache key for a city search (username included, never logged).
    fn search_key(&self) -> String {
        serde_json::json!([
            "search",
            self.transport.cache_namespace(),
            self.city_name,
            self.country_code,
            self.username
        ])
        .to_string()
    }

    /// Cache identity for the timezone endpoint and its complete parameters.
    fn timezone_key(&self, lat: &str, lng: &str) -> String {
        serde_json::json!([
            "timezone",
            self.transport.cache_namespace(),
            lat,
            lng,
            self.username
        ])
        .to_string()
    }

    /// Extract required first-hit fields atomically through the shared policy.
    ///
    /// Any missing/wrong key or API status empties all fields before timezone
    /// continuation. Accepted JSON values are projected to this typed API's
    /// existing string fields; the public object route retains raw values.
    fn extract_city(body: &Value) -> Option<CitySearchData> {
        let fields = geonames_response::city_decoded(body)?;
        let values = fields.values;
        Some(CitySearchData {
            name: values[0].as_str().map(str::to_owned),
            lat: values[1].as_str().map(str::to_owned),
            lng: values[2].as_str().map(str::to_owned),
            country_code: values[3].as_str().map(str::to_owned),
            from_country_cache: false,
        })
    }

    /// Search for the city, returning `None` fields for API errors or empty results.
    ///
    /// # Errors
    ///
    /// Propagates transport and cache write errors from [`Self::city_reply`].
    pub fn search_city_data(&mut self) -> Result<CitySearchData> {
        let reply = self.city_reply()?;
        Ok(Self::extract_city(&reply.payload)
            .map(|mut data| {
                data.from_country_cache = reply.from_cache;
                data
            })
            .unwrap_or_default())
    }

    /// Fetch the complete city JSON through the native TTL/negative cache.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::NetworkError`] on transport failure or
    /// [`KerykeionError::IoError`] if the shared cache cannot be written.
    pub fn city_reply(&mut self) -> Result<GeonamesReply> {
        self.cache.reply(self.search_key(), || {
            let query = CitySearchQuery::from_raw_strings(
                &self.city_name,
                &self.country_code,
                &self.username,
            );
            self.transport.search_city(&query)
        })
    }

    /// Admit a raw timezone through shared policy before typed string projection.
    ///
    /// Missing/status/false IDs yield None with no cache marker. Truthy
    /// nonstrings keep the public raw view; this typed API retains its existing
    /// optional string projection without coercion or timezone resolution.
    fn extract_timezone(body: &Value) -> Option<TimezoneData> {
        let fields = geonames_response::timezone_decoded(body)?;
        Some(TimezoneData {
            timezonestr: fields.timezone.as_str().map(str::to_owned),
            from_tz_cache: false,
        })
    }

    /// Look up decimal degree coordinates, returning `None` for API errors or missing IDs.
    ///
    /// # Errors
    ///
    /// Propagates transport and cache write errors from [`Self::timezone_reply`].
    pub fn timezone_for_coordinates(&mut self, lat: &str, lng: &str) -> Result<TimezoneData> {
        let reply = self.timezone_reply(lat, lng)?;
        Ok(Self::extract_timezone(&reply.payload)
            .map(|mut data| {
                data.from_tz_cache = reply.from_cache;
                data
            })
            .unwrap_or_default())
    }

    /// Fetch complete timezone JSON using the original decimal degree strings.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::NetworkError`] on transport failure or
    /// [`KerykeionError::IoError`] if the shared cache cannot be written.
    pub fn timezone_reply(&mut self, lat: &str, lng: &str) -> Result<GeonamesReply> {
        self.cache.reply(self.timezone_key(lat, lng), || {
            let query = TimezoneQuery::from_raw_strings(lat, lng, &self.username);
            self.transport.timezone_for(&query)
        })
    }

    /// All data needed for the calculation: the city search merged with
    /// the timezone leg, like `{**timezone_response, **city_data_response}`.
    /// The pin's private `__get_contry_data` typo shim is name-mangled
    /// with no external surface and has no counterpart.
    ///
    /// A failed city leg (no `lat`/`lng`) yields [`SerializedPlace::empty`]
    /// without calling the timezone leg (the source hits the same
    /// `KeyError` arm); a failed timezone leg yields the city fields only,
    /// and the factory reports the missing `timezonestr`.
    ///
    /// # Errors
    ///
    /// Propagates transport and cache write failures from either lookup.
    pub fn get_serialized_data(&mut self) -> Result<SerializedPlace> {
        let city = self.search_city_data()?;
        let (Some(lat), Some(lng)) = (city.lat.as_deref(), city.lng.as_deref()) else {
            return Ok(SerializedPlace::empty());
        };
        let timezone = self.timezone_for_coordinates(lat, lng)?;
        Ok(geonames_response::merge_typed(city, timezone))
    }
}

// ---------------------------------------------------------------------------
// LocationData
// ---------------------------------------------------------------------------

/// Geographical location for astrological calculations.
///
/// Mirrors `LocationData`: city/nation labels, decimal-degree coordinates,
/// IANA timezone, optional observer altitude, and the raw `GeoNames` payload
/// (`city_data`) kept for provenance. Unset fields default to Greenwich,
/// like the source; `city_data` is `None` until a fetch stores a payload
/// (the pin defaults it to an empty dict).
#[derive(Debug, Clone, PartialEq)]
pub struct LocationData {
    /// City or location name.
    pub city: String,
    /// ISO country code (2-letter).
    pub nation: String,
    /// Latitude in decimal degrees (north positive).
    pub lat: f64,
    /// Longitude in decimal degrees (east positive).
    pub lng: f64,
    /// IANA timezone identifier.
    pub tz_str: String,
    /// Altitude above sea level in meters (`None` = sea level).
    pub altitude: Option<f64>,
    /// Raw `GeoNames` payload that produced this location, if any (`None`
    /// until a fetch stores one; the pin defaults this to an empty dict).
    pub city_data: Option<SerializedPlace>,
}

impl Default for LocationData {
    /// Greenwich defaults, like the source field defaults (`city or
    /// "Greenwich"`, `lat if lat is not None else 51.5074`, and the same
    /// shape for `nation`, `lng` and `tz_str` in `from_birth_data`).
    fn default() -> Self {
        LocationData {
            city: DEFAULT_CITY.to_owned(),
            nation: DEFAULT_NATION.to_owned(),
            lat: DEFAULT_LATITUDE,
            lng: DEFAULT_LONGITUDE,
            tz_str: DEFAULT_TZ_STR.to_owned(),
            altitude: None,
            city_data: None,
        }
    }
}

impl LocationData {
    /// Fetch coordinates, timezone and country code from `GeoNames`.
    ///
    /// Mirrors `fetch_from_geonames`: runs the lookup through `service`,
    /// requires `countryCode`/`timezonestr`/`lat`/`lng` (verbatim
    /// missing-data error otherwise), then takes the fetched nation and
    /// parses the raw coordinate strings (verbatim invalid-coordinates
    /// error on non-numeric payloads). The nation is updated before the
    /// coordinate parse, so the error names the fetched nation, like the
    /// source. The username/TTL live on the injected `service` (the pin
    /// takes them as call arguments and builds plus closes a session per
    /// call). Non-finite payloads (`"nan"`/`"inf"`) parse like the
    /// source `float()` and are refused downstream at range validation
    /// with the source spelling (see [`parse_geonames_float`]).
    /// The payload is stored before field validation; longitude is assigned
    /// before latitude conversion and survives a later latitude failure.
    ///
    /// # Errors
    ///
    /// [`KerykeionError::NetworkError`] when required fields are missing
    /// or the coordinates are not valid numbers; the transport's own
    /// failure arrives already mapped by the service.
    pub fn fetch_from_geonames<T: GeonamesTransport + ?Sized>(
        &mut self,
        service: &mut FetchGeonames<'_, T>,
    ) -> Result<()> {
        log::info!(
            "Fetching timezone/coordinates for {}, {} from geonames",
            self.city,
            self.nation
        );
        let data = service.get_serialized_data()?;
        let mut fields = Vec::new();
        for (key, value) in [
            ("countryCode", &data.country_code),
            ("timezonestr", &data.timezonestr),
            ("lat", &data.lat),
            ("lng", &data.lng),
        ] {
            if let Some(value) = value {
                fields.push((key.to_owned(), Value::String(value.clone())));
            }
        }
        self.city_data = Some(data);
        let update = LocationFetch::from_fields(&self.city, &fields);
        if let Some(Value::String(nation)) = update.nation {
            self.nation = nation;
        }
        if let Some(longitude) = update.longitude {
            self.lng = longitude;
        }
        if let Some(latitude) = update.latitude {
            self.lat = latitude;
        }
        if let Some(Value::String(timezone)) = update.timezone {
            self.tz_str = timezone;
        }
        update.result
    }

    /// Final adjustments before calculation.
    ///
    /// Mirrors `prepare_for_calculation`: the latitude is validated but
    /// never clamped (polar latitudes reach the observer, the model and
    /// every house system defined there; quadrant-only systems fall back
    /// locally at the houses call), and an un-normalized longitude wraps
    /// into `[-180, 180)` so the backend never sees an out-of-range value.
    /// The pin gates the wrap on `if self.lng is not None`; `lng` is a
    /// plain `f64` here, so the wrap is unconditional.
    ///
    /// # Errors
    ///
    /// Rejects a non-finite latitude or one outside `[-90, 90]` degrees
    /// before changing either coordinate.
    pub fn prepare_for_calculation(&mut self) -> Result<()> {
        let (latitude, longitude) = prepare_coordinates(self.lat, Some(self.lng))?;
        self.lat = latitude;
        if let Some(longitude) = longitude {
            self.lng = longitude;
        }
        Ok(())
    }
}

/// Admitted updates from a decoded `GeoNames` response.
///
/// The raw response belongs to the caller. Required fields are checked before
/// any update; country, longitude, latitude and timezone are then admitted in
/// that order. Present updates survive a later coordinate error, allowing a
/// mutable public location to retain the same partial result. Coordinates use
/// decimal degrees; no normalization or latitude-range check happens here.
#[derive(Debug)]
pub struct LocationFetch {
    /// Country value, present after all required keys have been found.
    pub nation: Option<Value>,
    /// Parsed east longitude, present after its successful conversion.
    pub longitude: Option<f64>,
    /// Parsed north latitude, present after its successful conversion.
    pub latitude: Option<f64>,
    /// Timezone value, present only after both coordinate conversions.
    pub timezone: Option<Value>,
    /// Existing missing-field or invalid-coordinate diagnostic, if any.
    pub result: Result<()>,
}

impl LocationFetch {
    /// Admit decoded JSON fields without invoking an HTTP or host service.
    ///
    /// Strings use the shared decimal parser; JSON numbers and booleans retain
    /// their numeric values. Missing keys and nonnumeric coordinates return the
    /// public `GeoNames` diagnostic while retaining already admitted updates.
    pub fn from_fields(city: &str, fields: &client::LocationFields) -> Self {
        let mut update = Self {
            nation: None,
            longitude: None,
            latitude: None,
            timezone: None,
            result: Ok(()),
        };
        let get = |key: &str| {
            fields
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value)
        };
        let keys = ["countryCode", "timezonestr", "lat", "lng"];
        let fields = keys.map(get);
        let [
            Some(nation),
            Some(timezone),
            Some(latitude),
            Some(longitude),
        ] = fields
        else {
            let missing: Vec<_> = keys
                .into_iter()
                .zip(fields)
                .filter_map(|(key, value)| value.is_none().then_some(key))
                .collect();
            update.result = Err(KerykeionError::NetworkError(format!(
                "Missing data from geonames: {}. Check your connection or try a different location.",
                missing.join(", ")
            )));
            return update;
        };
        update.nation = Some(nation.clone());
        let number = |value: &Value| match value {
            Value::String(value) => parse_geonames_float(value),
            Value::Number(value) => value.as_f64(),
            Value::Bool(value) => Some(f64::from(u8::from(*value))),
            _ => None,
        };
        update.longitude = number(longitude);
        if update.longitude.is_some() {
            update.latitude = number(latitude);
        }
        if update.latitude.is_none() {
            update.result = Err(KerykeionError::NetworkError(format!(
                "Invalid coordinates from geonames for {city}, {}: lat={}, lng={} are not valid numbers. Check your connection or try a different location.",
                geonames_field_text(nation, false),
                geonames_field_text(latitude, true),
                geonames_field_text(longitude, true),
            )));
        } else {
            update.timezone = Some(timezone.clone());
        }
        update
    }
}

/// Render decoded response data in Kerykeion's existing coordinate diagnostic.
fn geonames_field_text(value: &Value, repr: bool) -> String {
    match value {
        Value::Null => "None".into(),
        Value::Bool(value) => if *value { "True" } else { "False" }.into(),
        Value::String(value) if repr => crate::foundation::utilities::python_repr_str(value),
        Value::String(value) => value.clone(),
        Value::Number(value) => value.to_string(),
        Value::Array(values) => format!(
            "[{}]",
            values
                .iter()
                .map(|value| geonames_field_text(value, true))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Object(values) => format!(
            "{{{}}}",
            values
                .iter()
                .map(|(key, value)| format!(
                    "{}: {}",
                    crate::foundation::utilities::python_repr_str(key),
                    geonames_field_text(value, true)
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Prepare public location coordinates in decimal degrees.
///
/// Latitude is validated without polar clamping. A present longitude is
/// normalized into `[-180, 180)` by the shared angular kernel; an absent public
/// longitude stays absent. Already normalized values retain their exact value.
///
/// # Errors
///
/// Returns the existing impossible-latitude diagnostic before normalization.
/// This operation performs no lookup, timezone resolution or backend call.
pub fn prepare_coordinates(latitude: f64, longitude: Option<f64>) -> Result<(f64, Option<f64>)> {
    let latitude = crate::foundation::angles::validate_latitude(latitude)?;
    Ok((
        latitude,
        longitude.map(crate::foundation::angles::normalize_longitude),
    ))
}

// ---------------------------------------------------------------------------
// Online resolution (the `from_birth_data` location block)
// ---------------------------------------------------------------------------

/// Inputs to [`resolve_online_location`]: the location half of the
/// `from_birth_data` signature. `None` means "not given".
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LocationLookup<'a> {
    /// City name for the lookup.
    pub city: Option<&'a str>,
    /// ISO country code for the lookup.
    pub nation: Option<&'a str>,
    /// Explicit longitude (east positive).
    pub lng: Option<f64>,
    /// Explicit latitude (north positive).
    pub lat: Option<f64>,
    /// Explicit IANA timezone.
    pub tz_str: Option<&'a str>,
    /// Whether to fetch missing pieces online.
    pub online: bool,
    /// `GeoNames` username (`None` = environment, then the shared default).
    pub geonames_username: Option<&'a str>,
    /// Cache TTL in days.
    pub cache_expire_after_days: u32,
    /// Suppress the shared-default-username warning.
    pub suppress_geonames_warning: bool,
    /// Cache store override (else environment, else the per-user default).
    pub cache_name: Option<&'a Path>,
}

impl<'a> LocationLookup<'a> {
    /// The offline shape: explicit coordinates and timezone, no lookup.
    /// City/nation stay unset and resolve to Greenwich/`GB` downstream
    /// (`city or "Greenwich"`, `nation or "GB"`).
    pub fn offline(lat: f64, lng: f64, tz_str: &'a str) -> Self {
        LocationLookup {
            lat: Some(lat),
            lng: Some(lng),
            tz_str: Some(tz_str),
            online: false,
            cache_expire_after_days: DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS,
            ..LocationLookup::default()
        }
    }
}

/// Resolve the calculation location, fetching from `GeoNames` when online
/// and pieces are missing.
///
/// Mirrors the `from_birth_data` location block:
///
/// * offline with a missing timezone or coordinate fails with the
///   verbatim missing-data error (and never touches `transport`); the
///   missing test is `not tz_str` on the empty-filtered timezone but pure
///   `is None` on the coordinates, like the pin (floats have no empty
///   form);
/// * online with everything present performs no lookup (explicit values
///   are never overwritten by a city centroid);
/// * online with explicit coordinates but no city resolves only the
///   timezone, through the `timezoneJSON` endpoint (resolving the default
///   city instead would silently build the chart in the wrong zone); the
///   diagnostic includes the original latitude and longitude;
/// * otherwise the city search runs and explicit inputs win back over the
///   fetched centroid (`lat`/`lng` when given, `tz_str`/`nation` when
///   non-empty — the pin `if tz_str:` / `if nation:` gates — while the
///   requested city label, `city or "Greenwich"`, is kept);
/// * the shared default username is resolved from the environment and
///   warns unless suppressed, but only when a lookup actually runs and the
///   username argument was absent (`None`, the pin `geonames_username is
///   None` gate: an explicit `""` resolves via `or` without ever warning,
///   like passing the default string explicitly).
///   See [`should_warn_default_username`].
///
/// Pin-exact empty-string edge: the pin warns only when the username
/// argument is `None`, so an explicit `""` resolves through the `or` chain
/// without warning; [`should_warn_default_username`] gates on the raw
/// argument for exactly that.
///
/// # Errors
///
/// [`KerykeionError::InvalidDateTime`] for the offline missing-data shape;
/// [`KerykeionError::NetworkError`] for lookup failures, with the source's
/// verbatim texts; [`KerykeionError::IoError`] when the shared cache store
/// cannot be written.
pub fn resolve_online_location<T: GeonamesTransport + ?Sized>(
    request: LocationLookup<'_>,
    transport: &T,
) -> Result<LocationData> {
    resolve_online_location_with_username(request, transport, &|| {
        Ok(resolve_geonames_username(None))
    })
}

/// Resolve birth locations with an injectable lazy credential service.
///
/// Complete or offline requests and nonempty explicit credentials bypass the reader.
///
/// # Errors
///
/// Propagates reader failures before lookup, and the input, transport and
/// cache errors of [`resolve_online_location`].
pub fn resolve_online_location_with_username<T: GeonamesTransport + ?Sized>(
    request: LocationLookup<'_>,
    transport: &T,
    resolve_username: &dyn Fn() -> Result<String>,
) -> Result<LocationData> {
    birth_location::resolve_typed(request, transport, resolve_username)
}

/// Resolve the existing birth-location flow with one explicit environment.
/// Credentials and cache/HOME reads occur only at their existing lookup stages;
/// complete/offline input performs no reads. Missing values never reach process
/// environment.
///
/// # Errors
///
/// Returns the same input, transport and cache errors as [`resolve_online_location`].
pub fn resolve_online_location_with_environment<T: GeonamesTransport + ?Sized>(
    request: LocationLookup<'_>,
    transport: &T,
    getenv: &dyn Fn(&str) -> Option<String>,
) -> Result<LocationData> {
    resolve_online_location_with_services(request, transport, Some(getenv), None)
}

/// Resolve birth data with the caller's environment and fallible warning callback.
pub(crate) fn resolve_online_location_with_services<T: GeonamesTransport + ?Sized>(
    request: LocationLookup<'_>,
    transport: &T,
    getenv: Option<birth_location::EnvironmentReader<'_>>,
    warning: LocationWarning<'_>,
) -> Result<LocationData> {
    birth_location::resolve_typed_with_environment(
        request,
        transport,
        &|| {
            Ok(match getenv {
                Some(read) => resolve_geonames_username_with(None, read),
                None => resolve_geonames_username(None),
            })
        },
        getenv,
        warning,
    )
}

// ---------------------------------------------------------------------------
// ISO/current resolution (the `from_iso_utc_time` / `from_current_time` quirks)
// ---------------------------------------------------------------------------

/// Parse a `GeoNames` coordinate payload the way Python `float()` does.
///
/// Surrounding whitespace is ignored and `nan`/`inf` (any case, with an
/// optional sign and `infinity` spelling) parse, like the source. Accepted
/// non-finite values are refused downstream at range validation with the
/// source spelling (see [`crate::foundation::angles::validate_latitude`]).
///
/// The shared native decimal parser admits Unicode decimal digits and digit
/// separators such as `"1_0"`. Only ASCII signs are accepted; invalid syntax
/// returns None for the caller's existing coordinate-error handling.
pub fn parse_geonames_float(raw: &str) -> Option<f64> {
    crate::foundation::numbers::number_text::parse_py_float(raw)
}

/// Parse a coordinate the ISO/current paths parse raw.
///
/// The birth-data path wraps a bad payload in the invalid-coordinates
/// text; the ISO/current paths call bare `float()`, whose `ValueError`
/// propagates unwrapped with the original diagnostic.
fn raw_geonames_float(raw: &str) -> Result<f64> {
    parse_geonames_float(raw).ok_or_else(|| {
        KerykeionError::value_error(format!(
            "could not convert string to float: {}",
            crate::foundation::utilities::python_repr_str(raw)
        ))
    })
}

/// Resolve the `GeoNames` username for the `from_iso_utc_time` rule.
///
/// Unlike `from_birth_data` (an explicit argument always wins, even the
/// default string), the ISO entry defaults the parameter to the shared
/// default itself and re-resolves through the environment whenever the
/// typed option is omitted or *equal* to the default (`geonames_username
/// if geonames_username != DEFAULT_GEONAMES_USERNAME else
/// _get_geonames_username()`). An explicitly different username, including an
/// empty string, still wins. Public raw None is distinct from this typed omitted
/// option: the live source route forwards it unchanged under inequality.
/// The default-username warning fires whenever the resolved username is the
/// default (no absent-argument gate, unlike the birth path): callers pass
/// `None` as the explicit argument to [`should_warn_default_username`].
pub fn resolve_iso_username_with(
    explicit: Option<&str>,
    getenv: &dyn Fn(&str) -> Option<String>,
) -> String {
    match explicit {
        None | Some(DEFAULT_GEONAMES_USERNAME) => resolve_geonames_username_with(None, getenv),
        Some(value) => value.to_owned(),
    }
}

/// [`resolve_iso_username_with`] reading the process environment.
pub fn resolve_iso_username(explicit: Option<&str>) -> String {
    resolve_iso_username_with(explicit, &|key| std::env::var(key).ok())
}

/// Inputs to [`resolve_iso_online_location`]: the location half of the
/// `from_iso_utc_time` signature. `None` means "not given". There is no
/// timezone member: the ISO path never looks a timezone up (it defaults to
/// `Etc/GMT` at the constructor).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct IsoLocationLookup<'a> {
    /// City name label (`city or "Greenwich"` downstream).
    pub city: Option<&'a str>,
    /// Nation code label (`nation or "GB"` downstream).
    pub nation: Option<&'a str>,
    /// Explicit longitude (east positive).
    pub lng: Option<f64>,
    /// Explicit latitude (north positive).
    pub lat: Option<f64>,
    /// Whether missing coordinates resolve online.
    pub online: bool,
    /// `GeoNames` username under the ISO re-resolution rule
    /// ([`resolve_iso_username`]).
    pub geonames_username: Option<&'a str>,
    /// Suppress the shared-default-username warning.
    pub suppress_geonames_warning: bool,
    /// Cache store override (else environment, else the per-user default).
    pub cache_name: Option<&'a Path>,
}

/// Coordinates resolved by [`resolve_iso_online_location`].
#[derive(Debug, Clone, PartialEq)]
pub struct IsoResolvedLocation {
    /// City label (`city or "Greenwich"`, never fetched on this path).
    pub city: String,
    /// Nation label (`nation or "GB"`, never fetched on this path).
    pub nation: String,
    /// Longitude: explicit, fetched, or Greenwich 0.0.
    pub lng: f64,
    /// Latitude: explicit, fetched, or Greenwich 51.5074.
    pub lat: f64,
}

/// Resolve the calculation coordinates for `from_iso_utc_time`.
///
/// Mirrors the ISO location block, which differs from `from_birth_data` in
/// three places:
///
/// * explicit coordinates win by *skipping* the lookup entirely (same
///   outcome as the birth path, reached directly);
/// * the lookup requires only `lat`/`lng` (no `countryCode`/`timezonestr`
///   gate, no nation/city win-back: labels stay as passed);
/// * the coordinate parse is the raw `float()` shape (no
///   invalid-coordinates wrapper, like the pin's bare `float()`), and the
///   username follows the ISO re-resolution rule
///   ([`resolve_iso_username`]) with the warning firing whenever the
///   resolved username is the default.
///
/// Like [`resolve_online_location`], the result is prepared for calculation
/// (latitude validated, longitude wrapped), so a `float()`-accepted
/// non-finite payload is refused here with the source spelling.
///
/// # Errors
///
/// [`KerykeionError::NetworkError`] for lookup failures, with the source's
/// verbatim missing-data text or the raw-`float()` shape.
pub fn resolve_iso_online_location<T: GeonamesTransport + ?Sized>(
    request: IsoLocationLookup<'_>,
    transport: &T,
) -> Result<IsoResolvedLocation> {
    resolve_iso_online_location_with_username(request, transport, &|| {
        Ok(resolve_geonames_username(None))
    })
}

/// Resolve typed ISO coordinates with an injectable source credential service.
///
/// The reader runs only for a lookup with an absent or default credential.
/// Explicit empty and non-default strings remain explicit.
///
/// # Errors
///
/// Propagates credential, transport and cache errors, missing fields,
/// coordinate conversion failures and invalid latitudes.
pub fn resolve_iso_online_location_with_username<T: GeonamesTransport + ?Sized>(
    request: IsoLocationLookup<'_>,
    transport: &T,
    username: &dyn Fn() -> Result<String>,
) -> Result<IsoResolvedLocation> {
    time_location::iso_typed_with_environment(request, transport, username, None, None)
}

/// Resolve ISO location using the same lazy credential/cache environment.
/// The supplied environment is not retried against the process environment.
///
/// # Errors
///
/// Propagates transport and cache errors, missing fields, coordinate
/// conversion failures and invalid latitudes.
pub fn resolve_iso_online_location_with_environment<T: GeonamesTransport + ?Sized>(
    request: IsoLocationLookup<'_>,
    transport: &T,
    getenv: &dyn Fn(&str) -> Option<String>,
) -> Result<IsoResolvedLocation> {
    resolve_iso_online_location_with_services(request, transport, Some(getenv), None)
}

/// Resolve missing ISO coordinates before calendar conversion, forwarding warnings.
pub(crate) fn resolve_iso_online_location_with_services<T: GeonamesTransport + ?Sized>(
    request: IsoLocationLookup<'_>,
    transport: &T,
    getenv: Option<birth_location::EnvironmentReader<'_>>,
    warning: LocationWarning<'_>,
) -> Result<IsoResolvedLocation> {
    time_location::iso_typed_with_environment(
        request,
        transport,
        &|| {
            Ok(match getenv {
                Some(read) => resolve_geonames_username_with(None, read),
                None => resolve_geonames_username(None),
            })
        },
        getenv,
        warning,
    )
}

/// Timezone/coordinate capture of the `from_current_time` pre-fetch.
///
/// The pin resolves the target timezone *before* reading the instant on
/// every online path without an explicit `tz_str` (forwarding the host's
/// naive wall clock and letting the lookup interpret it downstream would
/// shift the chart by the full host-city offset). The capture carries what
/// the instant read needs; the factory delegates the rest to the shared
/// birth-data path.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CurrentTzCapture {
    /// Timezone: as passed, or resolved by the pre-fetch.
    pub tz_str: Option<String>,
    /// Latitude: as passed, or resolved by the pre-fetch.
    pub lat: Option<f64>,
    /// Longitude: as passed, or resolved by the pre-fetch.
    pub lng: Option<f64>,
    /// Username resolved by the pre-fetch for the downstream factory call
    /// (`None` when no lookup ran: the pin forwards the argument untouched
    /// then).
    pub geonames_username: Option<String>,
}

/// Run the `from_current_time` pre-fetch timezone capture.
///
/// Mirrors the `if not tz_str and online` block: explicit coordinates with
/// no city resolve the timezone from the coordinates themselves (via the
/// `timezoneJSON` endpoint — looking up the default city instead would
/// capture the instant in Greenwich, then attach those coordinates to the
/// wrong zone); every other online shape runs the city search. The missing
/// set is (`timezonestr`, `lat`, `lng`) on the city arm but only
/// (`timezonestr`) on the coordinates arm, with the pin's two distinct
/// error texts. Coordinates fill in raw (`float()`, unwrapped). The
/// username follows the plain `or` chain (empty counts as absent, like
/// `from_birth_data` — *not* the ISO re-resolution rule), warning whenever
/// it resolves to the default.
///
/// The pin constructs its pre-fetch `FetchGeonames` without a TTL argument
/// (session default, 30 days); the TTL member of `request` is therefore
/// ignored on this path, like the source.
///
/// With an explicit timezone, or offline, no lookup runs and the inputs
/// pass through untouched (an offline capture without a timezone fails
/// later at the shared offline refusal, like the pin).
///
/// # Errors
///
/// [`KerykeionError::NetworkError`] for lookup failures, with the source's
/// verbatim texts.
pub fn resolve_current_tz_capture<T: GeonamesTransport + ?Sized>(
    request: LocationLookup<'_>,
    transport: &T,
) -> Result<CurrentTzCapture> {
    resolve_current_tz_capture_with_username(request, transport, &|| {
        Ok(resolve_geonames_username(None))
    })
}

/// Capture a typed current location with an injectable lazy credential service.
///
/// The reader runs only for online requests with no nonempty timezone or username.
///
/// # Errors
///
/// Propagates credential, transport, cache and coordinate conversion errors
/// and rejects responses missing required fields before reading the clock.
pub fn resolve_current_tz_capture_with_username<T: GeonamesTransport + ?Sized>(
    request: LocationLookup<'_>,
    transport: &T,
    username: &dyn Fn() -> Result<String>,
) -> Result<CurrentTzCapture> {
    time_location::current_typed_with_environment(request, transport, username, None, None)
}

/// Capture current location through the same explicit environment service.
/// Credential and cache reads occur only on lookup, before the caller's clock.
///
/// # Errors
///
/// Propagates transport, cache and coordinate conversion errors and rejects
/// missing timezone or required city fields.
pub fn resolve_current_tz_capture_with_environment<T: GeonamesTransport + ?Sized>(
    request: LocationLookup<'_>,
    transport: &T,
    getenv: &dyn Fn(&str) -> Option<String>,
) -> Result<CurrentTzCapture> {
    resolve_current_tz_capture_with_services(request, transport, Some(getenv), None)
}

/// Capture the target timezone using the caller's environment and warning callback.
pub(crate) fn resolve_current_tz_capture_with_services<T: GeonamesTransport + ?Sized>(
    request: LocationLookup<'_>,
    transport: &T,
    getenv: Option<birth_location::EnvironmentReader<'_>>,
    warning: LocationWarning<'_>,
) -> Result<CurrentTzCapture> {
    time_location::current_typed_with_environment(
        request,
        transport,
        &|| {
            Ok(match getenv {
                Some(read) => resolve_geonames_username_with(None, read),
                None => resolve_geonames_username(None),
            })
        },
        getenv,
        warning,
    )
}

// ---------------------------------------------------------------------------
// Place merge (the `subject_resolver.merge_inputs` place subset)
// ---------------------------------------------------------------------------

/// Merged place inputs: coordinates when complete, otherwise the online
/// request the factory resolves. Mirrors the place half of the pinned
/// `subject_resolver.merge_inputs` (profile → inline → `--set` precedence
/// is the caller's job; every flag here is already merged, `None` meaning
/// "not given").
#[derive(Debug, Clone, PartialEq)]
pub struct MergedPlace {
    /// City name for the lookup, if any.
    pub city: Option<String>,
    /// Nation code for the lookup, if any.
    pub nation: Option<String>,
    /// Explicit latitude, if given.
    pub lat: Option<f64>,
    /// Explicit longitude, if given.
    pub lng: Option<f64>,
    /// Explicit timezone, if given.
    pub tz_str: Option<String>,
    /// Whether missing pieces resolve online.
    pub online: bool,
}

/// Merge place inputs with the source's precedence and refusals.
///
/// * A partial coordinate group fails: mixing given values with geocoded
///   defaults would silently blend two places.
/// * `--online` with `--offline` fails (mutually exclusive; `--no-online`
///   arrives here as `Some(false)`).
/// * Without an explicit choice, online is inferred from missing
///   coordinates (explicit flag, else recipe value, else inference — the
///   caller folds inline over recipe before calling).
/// * A city together with coordinates fails (two answers to one place).
/// * A city with an offline request fails (geocoding needs the network).
///
/// Checks run in pin order, so the first failure wins (a partial group
/// together with `--online --offline` reports the partial group).
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] for incomplete coordinates,
/// conflicting online flags, or a city combined with coordinates or offline mode.
pub fn merge_place_inputs(
    city: Option<String>,
    nation: Option<String>,
    lat: Option<f64>,
    lng: Option<f64>,
    tz_str: Option<String>,
    online: Option<bool>,
    offline: bool,
) -> Result<MergedPlace> {
    let partial = [
        ("--lat", lat.is_some()),
        ("--lng", lng.is_some()),
        ("--tz", tz_str.is_some()),
    ];
    let given: Vec<&str> = partial
        .iter()
        .filter(|(_, is_given)| *is_given)
        .map(|(flag, _)| *flag)
        .collect();
    if !given.is_empty() && given.len() < 3 {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "coordinates are all-or-nothing: only {} given. Pass --lat, --lng and --tz together, or none of them (and let the city/geocode default supply the place); a partial group silently mixes your values with geocoded defaults.",
            given.join(", ")
        )));
    }

    if online == Some(true) && offline {
        return Err(KerykeionError::InvalidConfiguration(
            "--online and --offline are mutually exclusive; pass one (or use --no-online, which means the same as --offline).".to_owned(),
        ));
    }
    let online = match online {
        Some(value) => value,
        None if offline => false,
        None => lat.is_none() || lng.is_none() || tz_str.is_none(),
    };

    if city.is_some() && (lat.is_some() || lng.is_some() || tz_str.is_some()) {
        return Err(KerykeionError::InvalidConfiguration(
            "pass either --city or --lat/--lng/--tz, not both: mixing them silently picks one place and drops the other.".to_owned(),
        ));
    }
    if city.is_some() && !online {
        return Err(KerykeionError::InvalidConfiguration(
            "--city cannot be resolved with --offline; drop it (geocoding needs the network) or pass --lat/--lng/--tz for an offline subject.".to_owned(),
        ));
    }

    Ok(MergedPlace {
        city,
        nation,
        lat,
        lng,
        tz_str,
        online,
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Scripted transport: canned bodies per endpoint, call counting, and
    /// an optional hard failure. Panics when constructed via [`PanickingTransport`].
    #[derive(Debug, Default)]
    struct StubTransport {
        search_body: Option<Value>,
        timezone_body: Option<Value>,
        fail_search: Option<String>,
        fail_timezone: Option<String>,
        search_calls: RefCell<usize>,
        timezone_calls: RefCell<usize>,
        seen_search: RefCell<Vec<CitySearchQuery>>,
        seen_timezone: RefCell<Vec<TimezoneQuery>>,
    }

    impl StubTransport {
        fn city_ok() -> Value {
            serde_json::json!({
                "geonames": [
                    {"name": "Rome", "lat": "41.9028", "lng": "12.4964", "countryCode": "IT"}
                ]
            })
        }

        fn timezone_ok() -> Value {
            serde_json::json!({"timezoneId": "Europe/Rome"})
        }
    }

    impl GeonamesTransport for StubTransport {
        fn search_city(
            &self,
            query: &CitySearchQuery,
        ) -> std::result::Result<Value, TransportError> {
            *self.search_calls.borrow_mut() += 1;
            self.seen_search.borrow_mut().push(query.clone());
            if let Some(message) = &self.fail_search {
                return Err(TransportError::new(message.clone()));
            }
            Ok(self.search_body.clone().unwrap_or(Value::Null))
        }

        fn timezone_for(
            &self,
            query: &TimezoneQuery,
        ) -> std::result::Result<Value, TransportError> {
            *self.timezone_calls.borrow_mut() += 1;
            self.seen_timezone.borrow_mut().push(query.clone());
            if let Some(message) = &self.fail_timezone {
                return Err(TransportError::new(message.clone()));
            }
            Ok(self.timezone_body.clone().unwrap_or(Value::Null))
        }
    }

    /// Transport that panics on any call: proves a path is offline.
    #[derive(Debug, Default)]
    struct PanickingTransport;

    impl GeonamesTransport for PanickingTransport {
        fn search_city(
            &self,
            _query: &CitySearchQuery,
        ) -> std::result::Result<Value, TransportError> {
            panic!("network call on an offline path");
        }

        fn timezone_for(
            &self,
            _query: &TimezoneQuery,
        ) -> std::result::Result<Value, TransportError> {
            panic!("network call on an offline path");
        }
    }

    fn rome_stub() -> StubTransport {
        StubTransport {
            search_body: Some(StubTransport::city_ok()),
            timezone_body: Some(StubTransport::timezone_ok()),
            ..StubTransport::default()
        }
    }

    /// Per-test counter backing [`temp_store_base`].
    static CACHE_TEST_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    /// Unique scratch store base per test (parallel-safe): the persistent
    /// layer must never read or write the developer's real `~/.kerykeion`
    /// cache, so every client under test gets an isolated base.
    pub(super) fn temp_store_base() -> PathBuf {
        let id = CACHE_TEST_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "kerykeion-geonames-test-{}-{id}",
            std::process::id()
        ))
    }

    #[test]
    fn offline_path_never_touches_the_network() {
        let location = resolve_online_location(
            LocationLookup::offline(41.9028, 12.4964, "Europe/Rome"),
            &PanickingTransport,
        )
        .expect("offline coordinates resolve");
        assert_eq!(location.city, "Greenwich");
        assert_eq!(location.nation, "GB");
        assert!((location.lat - 41.9028).abs() < 1e-12);
        assert!((location.lng - 12.4964).abs() < 1e-12);
        assert_eq!(location.tz_str, "Europe/Rome");
    }

    #[test]
    fn complete_and_offline_locations_never_resolve_credentials() {
        for online in [false, true] {
            let request = LocationLookup {
                online,
                ..LocationLookup::offline(41.9, 12.5, "Europe/Rome")
            };
            resolve_online_location_with_username(request, &PanickingTransport, &|| {
                panic!("unused credential service")
            })
            .unwrap();
        }
    }

    #[test]
    fn birth_credentials_resolve_only_at_source_absent_and_false_stages() {
        for (explicit, resolved, count) in [
            (Some("user"), "resolved", 0),
            (None, "resolved", 1),
            (Some(""), "resolved", 1),
            (None, "", 2),
        ] {
            let calls = std::cell::Cell::new(0);
            let transport = rome_stub();
            let request = LocationLookup {
                city: Some("Rome"),
                online: true,
                geonames_username: explicit,
                cache_expire_after_days: 0,
                ..LocationLookup::default()
            };
            resolve_online_location_with_username(request, &transport, &|| {
                calls.set(calls.get() + 1);
                Ok(resolved.to_owned())
            })
            .unwrap();
            assert_eq!(calls.get(), count);
            assert_eq!(
                transport.seen_search.borrow()[0].username,
                explicit
                    .filter(|value| !value.is_empty())
                    .unwrap_or(resolved)
            );
        }
    }

    #[test]
    fn online_with_full_coordinates_never_looks_up() {
        let transport = PanickingTransport;
        let location = resolve_online_location(
            LocationLookup {
                lat: Some(41.9028),
                lng: Some(12.4964),
                tz_str: Some("Europe/Rome"),
                online: true,
                city: Some("Rome"),
                nation: Some("IT"),
                ..LocationLookup::default()
            },
            &transport,
        )
        .expect("complete online inputs skip the lookup");
        // Explicit values stand: no fetch overwrites them.
        assert_eq!(location.city, "Rome");
        assert_eq!(location.nation, "IT");
        assert_eq!(location.tz_str, "Europe/Rome");
    }

    #[test]
    fn offline_missing_pieces_match_the_source_error() {
        let error = resolve_online_location(
            LocationLookup {
                lat: Some(41.9),
                online: false,
                ..LocationLookup::default()
            },
            &PanickingTransport,
        )
        .expect_err("offline without tz/lng must fail");
        assert_eq!(
            error.to_string(),
            "Invalid birth date/time component: For offline mode, you must provide timezone (tz_str) and coordinates (lat, lng)"
        );
    }

    #[test]
    fn city_search_merges_timezone_and_reports_provenance() {
        let transport = rome_stub();
        let store = temp_store_base();
        let mut service = FetchGeonames::new(
            "Rome",
            "IT",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        let place = service
            .get_serialized_data()
            .expect("stubbed lookup succeeds");
        assert_eq!(place.name.as_deref(), Some("Rome"));
        assert_eq!(place.lat.as_deref(), Some("41.9028"));
        assert_eq!(place.lng.as_deref(), Some("12.4964"));
        assert_eq!(place.country_code.as_deref(), Some("IT"));
        assert_eq!(place.timezonestr.as_deref(), Some("Europe/Rome"));
        assert!(!place.from_country_cache);
        assert!(!place.from_tz_cache);
        assert_eq!(*transport.search_calls.borrow(), 1);
        assert_eq!(*transport.timezone_calls.borrow(), 1);

        // Repeat calls hit the client cache and report it.
        let place = service
            .get_serialized_data()
            .expect("cached lookup succeeds");
        assert!(place.from_country_cache);
        assert!(place.from_tz_cache);
        assert_eq!(*transport.search_calls.borrow(), 1);
        assert_eq!(*transport.timezone_calls.borrow(), 1);
    }

    #[test]
    fn city_wire_parameters_preserve_order_repeated_features_and_raw_values() {
        let query = CitySearchQuery::from_raw_strings("A & B", "it", "user+raw");
        assert_eq!(
            query.wire_parameters(),
            [
                ("q", "A & B"),
                ("country", "it"),
                ("username", "user+raw"),
                ("maxRows", "1"),
                ("style", "SHORT"),
                ("featureClass", "A"),
                ("featureClass", "P"),
            ]
        );
    }

    #[test]
    fn failed_location_float_keeps_payload_nation_and_prior_longitude_assignment() {
        let mut transport = rome_stub();
        transport.search_body = Some(
            serde_json::json!({"geonames": [{"name":"Rome", "countryCode":"IT", "lng":"12.5", "lat":"bad"}]}),
        );
        let base = temp_store_base();
        let mut service =
            FetchGeonames::new("Rome", "IT", "synthetic-user", 0, Some(&base), &transport);
        let mut location = LocationData::default();
        assert!(location.fetch_from_geonames(&mut service).is_err());
        assert_eq!(location.nation, "IT");
        assert_eq!(location.lng, 12.5);
        assert_eq!(location.lat, DEFAULT_LATITUDE);
        assert_eq!(
            location.city_data.as_ref().unwrap().lat.as_deref(),
            Some("bad")
        );
    }

    #[test]
    fn invalid_location_coordinate_repr_escapes_ascii_controls() {
        let mut transport = rome_stub();
        transport.search_body = Some(
            serde_json::json!({"geonames": [{"name":"Rome", "countryCode":"IT", "lng":"12.5", "lat":"bad\n\t\\\u{0000}"}]}),
        );
        let base = temp_store_base();
        let mut service =
            FetchGeonames::new("Rome", "IT", "synthetic-user", 0, Some(&base), &transport);
        let mut location = LocationData::default();
        let error = location.fetch_from_geonames(&mut service).unwrap_err();
        assert_eq!(
            error.to_string(),
            "Invalid coordinates from geonames for Greenwich, IT: lat='bad\\n\\t\\\\\\x00', lng='12.5' are not valid numbers. Check your connection or try a different location."
        );
    }

    #[test]
    fn decoded_location_fields_preserve_raw_values_and_partial_updates() {
        let fields = vec![
            ("countryCode".into(), Value::String("IT".into())),
            ("timezonestr".into(), Value::String("Europe/Rome".into())),
            ("lng".into(), serde_json::json!(12.5)),
            ("lat".into(), Value::String("bad".into())),
        ];
        let update = LocationFetch::from_fields("Manual", &fields);
        assert_eq!(update.nation, Some(Value::String("IT".into())));
        assert_eq!(update.longitude, Some(12.5));
        assert_eq!(update.latitude, None);
        assert_eq!(update.timezone, None);
        assert_eq!(
            update.result.unwrap_err().to_string(),
            "Invalid coordinates from geonames for Manual, IT: lat='bad', lng=12.5 are not valid numbers. Check your connection or try a different location."
        );
        assert_eq!(fields[2].1, serde_json::json!(12.5));
    }

    #[test]
    fn decoded_location_fields_admit_numbers_strings_and_check_keys_first() {
        let fields = vec![
            ("countryCode".into(), Value::String("IT".into())),
            ("timezonestr".into(), Value::String("Europe/Rome".into())),
            ("lng".into(), Value::String(" 1_2.5 ".into())),
            ("lat".into(), serde_json::json!(45.0)),
        ];
        let update = LocationFetch::from_fields("Manual", &fields);
        assert!(update.result.is_ok());
        assert_eq!(update.longitude, Some(12.5));
        assert_eq!(update.latitude, Some(45.0));
        assert_eq!(update.timezone, Some(Value::String("Europe/Rome".into())));
        let update = LocationFetch::from_fields("Manual", &fields[..1].to_vec());
        assert_eq!(update.nation, None);
        assert_eq!(
            update.result.unwrap_err().to_string(),
            "Missing data from geonames: timezonestr, lat, lng. Check your connection or try a different location."
        );
    }

    #[test]
    fn failed_city_leg_yields_empty_without_touching_timezone() {
        let transport = StubTransport {
            search_body: Some(serde_json::json!({"geonames": []})),
            timezone_body: Some(StubTransport::timezone_ok()),
            ..StubTransport::default()
        };
        let store = temp_store_base();
        let mut service = FetchGeonames::new(
            "Nowhere",
            "XX",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        let place = service
            .get_serialized_data()
            .expect("empty is not an error");
        assert_eq!(place, SerializedPlace::empty());
        assert_eq!(*transport.timezone_calls.borrow(), 0);
    }

    #[test]
    fn status_errors_and_scalars_are_not_cached() {
        for body in [
            serde_json::json!({"status": {"value": 18, "message": "daily limit"}}),
            serde_json::json!({"status": {"value": 10, "message": "invalid user"}}),
            serde_json::json!([1, 2, 3]),
            serde_json::json!("oops"),
            Value::Null,
        ] {
            assert!(!should_cache_response(&body), "must not cache {body}");
        }
        // Stable negatives and successes stay cacheable; a non-object
        // status (or a non-integer code) behaves like code 0.
        for body in [
            serde_json::json!({"status": {"value": 15, "message": "no result"}}),
            serde_json::json!({"geonames": []}),
            serde_json::json!({"status": "broken"}),
            serde_json::json!({"status": {"value": "18"}}),
        ] {
            assert!(should_cache_response(&body), "must cache {body}");
        }
    }

    #[test]
    fn numeric_status_membership_uses_source_equality() {
        for code in [10.0, 13.0, 18.0, 19.0, 20.0, 22.0] {
            assert!(!should_cache_response(
                &serde_json::json!({"status": {"value": code}})
            ));
        }
        assert!(!should_cache_response(
            &serde_json::json!({"status": {"value": []}})
        ));
        assert!(should_cache_response(
            &serde_json::json!({"status": {"value": 13.5}})
        ));
    }

    #[test]
    fn missing_required_city_field_is_atomic_and_stops_timezone() {
        for missing in ["name", "lat", "lng", "countryCode"] {
            let mut body = StubTransport::city_ok();
            body["geonames"][0].as_object_mut().unwrap().remove(missing);
            let transport = StubTransport {
                search_body: Some(body),
                timezone_body: Some(StubTransport::timezone_ok()),
                ..StubTransport::default()
            };
            let store = temp_store_base();
            let mut client =
                FetchGeonames::new("Rome", "IT", "tester", 0, Some(store.as_path()), &transport);
            assert_eq!(
                client.search_city_data().unwrap(),
                CitySearchData::default()
            );
            assert_eq!(
                client.get_serialized_data().unwrap(),
                SerializedPlace::empty()
            );
            assert_eq!(*transport.timezone_calls.borrow(), 0);
        }
    }

    #[test]
    fn cached_missing_city_has_no_partial_fields_or_cache_marker() {
        let mut body = StubTransport::city_ok();
        body["geonames"][0]
            .as_object_mut()
            .unwrap()
            .remove("countryCode");
        let transport = StubTransport {
            search_body: Some(body),
            ..StubTransport::default()
        };
        let store = temp_store_base();
        let mut client =
            FetchGeonames::new("Rome", "IT", "tester", 1, Some(store.as_path()), &transport);
        assert_eq!(
            client.search_city_data().unwrap(),
            CitySearchData::default()
        );
        assert_eq!(
            client.search_city_data().unwrap(),
            CitySearchData::default()
        );
        assert_eq!(
            client.get_serialized_data().unwrap(),
            SerializedPlace::empty()
        );
        assert_eq!(*transport.search_calls.borrow(), 1);
        assert_eq!(*transport.timezone_calls.borrow(), 0);
    }

    #[test]
    fn cached_empty_timezone_has_no_cache_marker() {
        let transport = StubTransport {
            timezone_body: Some(serde_json::json!({"timezoneId": ""})),
            ..StubTransport::default()
        };
        let store = temp_store_base();
        let mut client =
            FetchGeonames::new("Rome", "IT", "tester", 1, Some(store.as_path()), &transport);
        assert_eq!(
            client.timezone_for_coordinates("41.9", "12.5").unwrap(),
            TimezoneData::default()
        );
        assert_eq!(
            client.timezone_for_coordinates("41.9", "12.5").unwrap(),
            TimezoneData::default()
        );
        assert_eq!(*transport.timezone_calls.borrow(), 1);
    }

    #[test]
    fn transient_lookup_failure_is_not_served_from_cache() {
        let transport = StubTransport {
            search_body: Some(serde_json::json!({"status": {"value": 19}})),
            ..StubTransport::default()
        };
        let store = temp_store_base();
        let mut service = FetchGeonames::new(
            "Rome",
            "IT",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        let first = service.search_city_data().expect("error body is data");
        assert!(first.name.is_none());
        assert!(!first.from_country_cache);
        let second = service.search_city_data().expect("error body is data");
        assert!(!second.from_country_cache);
        assert_eq!(*transport.search_calls.borrow(), 2);
    }

    #[test]
    fn transport_failure_maps_to_the_network_error() {
        let transport = StubTransport {
            fail_search: Some("connection refused".to_owned()),
            ..StubTransport::default()
        };
        let store = temp_store_base();
        let mut service = FetchGeonames::new(
            "Rome",
            "IT",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        let error = service
            .search_city_data()
            .expect_err("transport failure propagates");
        assert!(matches!(error, KerykeionError::NetworkError(_)));
        assert!(error.to_string().contains("connection refused"));
        assert!(!error.is_user_error());
    }

    #[test]
    fn sealed_transport_refuses_with_the_offline_text() {
        let store = temp_store_base();
        let error = resolve_online_location(
            LocationLookup {
                city: Some("Rome"),
                nation: Some("IT"),
                online: true,
                suppress_geonames_warning: true,
                cache_name: Some(store.as_path()),
                ..LocationLookup::default()
            },
            &SealedTransport,
        )
        .expect_err("sealed lookup fails");
        assert!(matches!(error, KerykeionError::NetworkError(_)));
        assert!(error.to_string().contains("sealed"));
    }

    #[test]
    fn fetch_validates_required_fields_in_source_order() {
        let transport = StubTransport {
            search_body: Some(serde_json::json!({"geonames": []})),
            timezone_body: Some(serde_json::json!({"timezoneId": "Europe/Rome"})),
            ..StubTransport::default()
        };
        let mut location = LocationData {
            city: "Rome".to_owned(),
            nation: "IT".to_owned(),
            ..LocationData::default()
        };
        let store = temp_store_base();
        let mut service = FetchGeonames::new(
            "Rome",
            "IT",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        let error = location
            .fetch_from_geonames(&mut service)
            .expect_err("empty payload fails");
        // An empty city leg short-circuits the timezone leg (the source
        // hits the same `KeyError` arm), so every field is missing, in the
        // source's required order: countryCode, timezonestr, lat, lng.
        assert_eq!(
            error.to_string(),
            "Missing data from geonames: countryCode, timezonestr, lat, lng. Check your connection or try a different location."
        );
    }

    #[test]
    fn fetch_reports_non_numeric_coordinates_verbatim() {
        let transport = StubTransport {
            search_body: Some(serde_json::json!({
                "geonames": [
                    {"name": "Rome", "lat": "north", "lng": "east", "countryCode": "IT"}
                ]
            })),
            timezone_body: Some(StubTransport::timezone_ok()),
            ..StubTransport::default()
        };
        let mut location = LocationData {
            city: "Rome".to_owned(),
            nation: "XX".to_owned(),
            ..LocationData::default()
        };
        let store = temp_store_base();
        let mut service = FetchGeonames::new(
            "Rome",
            "IT",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        let error = location
            .fetch_from_geonames(&mut service)
            .expect_err("non-numeric coordinates fail");
        // The nation is updated before the parse, so the error names the
        // fetched nation, like the source.
        assert_eq!(
            error.to_string(),
            "Invalid coordinates from geonames for Rome, IT: lat='north', lng='east' are not valid numbers. Check your connection or try a different location."
        );
        assert_eq!(location.nation, "IT");
    }

    #[test]
    fn coordinates_only_resolve_the_timezone_endpoint() {
        let transport = StubTransport {
            timezone_body: Some(StubTransport::timezone_ok()),
            ..StubTransport::default()
        };
        let store = temp_store_base();
        let location = resolve_online_location(
            LocationLookup {
                lat: Some(41.9028),
                lng: Some(12.4964),
                online: true,
                suppress_geonames_warning: true,
                cache_name: Some(store.as_path()),
                ..LocationLookup::default()
            },
            &transport,
        )
        .expect("coordinates resolve the timezone");
        assert_eq!(location.tz_str, "Europe/Rome");
        assert_eq!(*transport.search_calls.borrow(), 0);
        assert_eq!(*transport.timezone_calls.borrow(), 1);
        // The query forwards Python-formatted coordinates.
        let seen = transport.seen_timezone.borrow();
        assert_eq!(seen[0].lat, "41.9028");
        assert_eq!(seen[0].lng, "12.4964");
    }

    #[test]
    fn coordinates_only_report_an_empty_timezone_payload() {
        let transport = StubTransport {
            timezone_body: Some(serde_json::json!({"status": {"value": 15}})),
            ..StubTransport::default()
        };
        let store = temp_store_base();
        let error = resolve_online_location(
            LocationLookup {
                lat: Some(41.0),
                lng: Some(12.0),
                online: true,
                suppress_geonames_warning: true,
                cache_name: Some(store.as_path()),
                ..LocationLookup::default()
            },
            &transport,
        )
        .expect_err("empty timezone payload fails");
        // Whole floats render Python-style (`41.0`, not `41`).
        assert_eq!(
            error.to_string(),
            "Could not resolve the timezone for coordinates lat=41, lng=12: the GeoNames timezoneJSON response did not contain a timezoneId. Check your connection or provide tz_str explicitly."
        );
    }

    #[test]
    fn explicit_inputs_win_over_the_fetched_centroid() {
        let transport = rome_stub();
        let store = temp_store_base();
        let location = resolve_online_location(
            LocationLookup {
                city: Some("Rome"),
                nation: Some("US"),
                lat: Some(40.0),
                online: true,
                suppress_geonames_warning: true,
                cache_name: Some(store.as_path()),
                ..LocationLookup::default()
            },
            &transport,
        )
        .expect("lookup with overrides succeeds");
        // tz was missing so the city search ran; explicit lat/nation win
        // back, and the requested city label is kept.
        assert_eq!(location.city, "Rome");
        assert_eq!(location.nation, "US");
        assert!((location.lat - 40.0).abs() < 1e-12);
        assert!((location.lng - 12.4964).abs() < 1e-12);
        assert_eq!(location.tz_str, "Europe/Rome");
    }

    #[test]
    fn username_resolution_prefers_explicit_then_environment() {
        let env = |key: &str| match key {
            "KERYKEION_GEONAMES_USERNAME" => Some("env-user".to_owned()),
            _ => None,
        };
        assert_eq!(
            resolve_geonames_username_with(Some("explicit"), &env),
            "explicit"
        );
        assert_eq!(resolve_geonames_username_with(Some(""), &env), "env-user");
        assert_eq!(resolve_geonames_username_with(None, &env), "env-user");
        let empty_env = |_: &str| None;
        assert_eq!(
            resolve_geonames_username_with(None, &empty_env),
            DEFAULT_GEONAMES_USERNAME
        );
        assert!(is_default_geonames_username("century.boy"));
        assert!(!is_default_geonames_username("env-user"));
    }

    #[test]
    fn default_username_warning_fires_only_for_absent_usernames() {
        // Pin `geonames_username is None` gate: absent + lookup + default +
        // unsuppressed warns; every other arm stays silent.
        assert!(should_warn_default_username(None, true, true, false));
        // An explicit `""` resolves via `or` without warning, like the pin.
        assert!(!should_warn_default_username(Some(""), true, true, false));
        assert!(!should_warn_default_username(
            Some("operator"),
            true,
            true,
            false
        ));
        assert!(!should_warn_default_username(
            Some("century.boy"),
            true,
            true,
            false
        ));
        assert!(!should_warn_default_username(None, false, true, false));
        assert!(!should_warn_default_username(None, true, false, false));
        assert!(!should_warn_default_username(None, true, true, true));
    }

    #[test]
    fn cache_name_resolution_prefers_explicit_then_environment() {
        let env = |key: &str| match key {
            "KERYKEION_GEONAMES_CACHE_NAME" => Some("/tmp/env-cache".to_owned()),
            _ => None,
        };
        let explicit = Path::new("/tmp/explicit-cache");
        assert_eq!(resolve_cache_name_with(Some(explicit), &env), explicit);
        assert_eq!(
            resolve_cache_name_with(None, &env),
            PathBuf::from("/tmp/env-cache")
        );
        let empty_env = |_: &str| None;
        // Without overrides the per-user default applies (HOME-dependent,
        // so only the tail is asserted here).
        assert!(resolve_cache_name_with(None, &empty_env).ends_with(DEFAULT_GEONAMES_CACHE_DIR));
        assert_eq!(
            default_cache_name_with(Some("/home/tester".to_owned())),
            PathBuf::from("/home/tester").join(DEFAULT_GEONAMES_CACHE_DIR)
        );
        assert_eq!(
            default_cache_name_with(None),
            PathBuf::from(DEFAULT_GEONAMES_CACHE_DIR)
        );
        // The TTL suffix segregates stores.
        let base = Path::new("/tmp/cache/kerykeion_geonames_cache");
        assert_eq!(
            cache_store_name(base, 30),
            PathBuf::from("/tmp/cache/kerykeion_geonames_cache_30d")
        );
        assert_eq!(
            cache_store_name(base, 1),
            PathBuf::from("/tmp/cache/kerykeion_geonames_cache_1d")
        );
    }

    #[test]
    fn merge_refuses_partial_groups_and_city_conflicts() {
        // Partial coordinate group.
        let error = merge_place_inputs(None, None, Some(41.9), None, None, None, false)
            .expect_err("partial group fails");
        assert!(
            error
                .to_string()
                .contains("all-or-nothing: only --lat given")
        );
        assert!(error.to_string().contains("silently mixes"));
        // --online with --offline.
        let error = merge_place_inputs(None, None, None, None, None, Some(true), true)
            .expect_err("online+offline fails");
        assert!(error.to_string().contains("mutually exclusive"));
        // City with coordinates.
        let error = merge_place_inputs(
            Some("Rome".to_owned()),
            None,
            Some(41.9),
            Some(12.5),
            Some("Europe/Rome".to_owned()),
            None,
            false,
        )
        .expect_err("city+coords fails");
        assert!(error.to_string().contains("not both"));
        // City offline.
        let error = merge_place_inputs(
            Some("Rome".to_owned()),
            None,
            None,
            None,
            None,
            Some(false),
            false,
        )
        .expect_err("city+offline fails");
        assert!(error.to_string().contains("--offline"));
    }

    #[test]
    fn merge_infers_online_from_missing_coordinates() {
        let merged =
            merge_place_inputs(None, None, None, None, None, None, false).expect("empty merges");
        assert!(merged.online);
        let merged = merge_place_inputs(
            None,
            None,
            Some(41.9),
            Some(12.5),
            Some("Europe/Rome".to_owned()),
            None,
            false,
        )
        .expect("complete merges offline");
        assert!(!merged.online);
        // Explicit flags win over inference, both ways.
        let merged = merge_place_inputs(None, None, None, None, None, Some(false), false)
            .expect("explicit offline wins");
        assert!(!merged.online);
        let merged = merge_place_inputs(
            None,
            None,
            Some(41.9),
            Some(12.5),
            Some("Europe/Rome".to_owned()),
            Some(true),
            false,
        )
        .expect("explicit online wins");
        assert!(merged.online);
    }

    #[test]
    fn prepare_wraps_longitude_and_validates_latitude() {
        let mut location = LocationData {
            lng: 370.0,
            ..LocationData::default()
        };
        location.prepare_for_calculation().expect("wrap succeeds");
        assert!((location.lng - 10.0).abs() < 1e-12);
        location.lat = 91.0;
        location
            .prepare_for_calculation()
            .expect_err("impossible latitude fails");
    }

    #[test]
    fn timezone_query_coordinates_preserve_the_decimal_request_format() {
        assert_eq!(timezone_query_coordinate(41.0), "41.0");
        assert_eq!(timezone_query_coordinate(-0.0), "-0.0");
        assert_eq!(timezone_query_coordinate(41.9028), "41.9028");
        assert_eq!(timezone_query_coordinate(12.5), "12.5");
    }

    #[test]
    fn empty_place_strings_count_as_absent_like_the_source() {
        // The source treats empty strings as absent (`city or DEFAULT`,
        // `not city` on the coordinates-only arm, `if tz_str:` /
        // `if nation:` on the wins-back): an empty city never selects the
        // city search, and empty values never overwrite a default.
        let transport = StubTransport::default();
        let store = temp_store_base();
        let error = resolve_online_location(
            LocationLookup {
                city: Some(""),
                nation: Some(""),
                lat: Some(41.9028),
                lng: Some(12.4964),
                tz_str: Some(""),
                online: true,
                cache_expire_after_days: DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS,
                cache_name: Some(store.as_path()),
                ..LocationLookup::default()
            },
            &transport,
        )
        .expect_err("empty tz still needs a timezone lookup");
        assert_eq!(*transport.search_calls.borrow(), 0);
        assert_eq!(*transport.timezone_calls.borrow(), 1);
        assert!(
            error.to_string().contains(
                "Could not resolve the timezone for coordinates lat=41.9028, lng=12.4964"
            ),
            "unexpected error: {error}"
        );

        // A complete offline request with empty labels keeps the
        // Greenwich defaults instead of the empty strings.
        let location = resolve_online_location(
            LocationLookup {
                city: Some(""),
                nation: Some(""),
                lat: Some(41.9028),
                lng: Some(12.4964),
                tz_str: Some("Europe/Rome"),
                online: false,
                ..LocationLookup::default()
            },
            &PanickingTransport,
        )
        .expect("empty labels fall back to defaults offline");
        assert_eq!(location.city, DEFAULT_CITY);
        assert_eq!(location.nation, DEFAULT_NATION);
        assert_eq!(location.tz_str, "Europe/Rome");

        // Empty strings do not satisfy the offline requirement either
        // (`not tz_str` is missing in the source).
        resolve_online_location(
            LocationLookup {
                lat: Some(41.9),
                lng: Some(12.5),
                tz_str: Some(""),
                online: false,
                ..LocationLookup::default()
            },
            &PanickingTransport,
        )
        .expect_err("empty tz is still missing offline");
    }

    #[test]
    fn cache_name_override_precedence() {
        let explicit = PathBuf::from("/tmp/explicit-cache");
        let global = PathBuf::from("/tmp/global-cache");
        let env = |_: &str| Some("/tmp/env-cache".to_owned());
        let empty_env = |_: &str| None;
        // Explicit beats everything, environment beats the global
        // override, an empty environment value falls through to it.
        assert_eq!(
            resolve_cache_name_with_all(Some(&explicit), &env, Some(&global)),
            explicit
        );
        assert_eq!(
            resolve_cache_name_with_all(None, &env, Some(&global)),
            PathBuf::from("/tmp/env-cache")
        );
        let blank_env = |_: &str| Some(String::new());
        assert_eq!(
            resolve_cache_name_with_all(None, &blank_env, Some(&global)),
            global
        );
        // Without an override the compiled default applies.
        assert_eq!(
            resolve_cache_name_with_all(None, &empty_env, Some(&global)),
            global
        );
        assert_eq!(
            resolve_cache_name_with_all(None, &empty_env, None),
            default_cache_name()
        );
    }

    #[test]
    fn shared_store_serves_rebuilt_clients() {
        let transport = rome_stub();
        let store = temp_store_base();
        let mut first = FetchGeonames::new(
            "Rome",
            "IT",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        let place = first
            .get_serialized_data()
            .expect("stubbed lookup succeeds");
        assert!(!place.from_country_cache);
        assert!(!place.from_tz_cache);
        drop(first);

        // A rebuilt client over the same base reuses both legs from the
        // shared store without touching the transport, like the source's
        // shared native cache file.
        let mut second = FetchGeonames::new(
            "Rome",
            "IT",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        let place = second
            .get_serialized_data()
            .expect("shared-store lookup succeeds");
        assert_eq!(place.name.as_deref(), Some("Rome"));
        assert_eq!(place.timezonestr.as_deref(), Some("Europe/Rome"));
        assert!(place.from_country_cache);
        assert!(place.from_tz_cache);
        assert_eq!(*transport.search_calls.borrow(), 1);
        assert_eq!(*transport.timezone_calls.borrow(), 1);
    }

    #[test]
    fn shared_store_entries_expire_at_their_write_time_ttl() {
        let transport = rome_stub();
        let store = temp_store_base();
        let mut first = FetchGeonames::new(
            "Rome",
            "IT",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        first
            .get_serialized_data()
            .expect("stubbed lookup warms the store");
        drop(first);

        // Backdate every entry file beyond the 30-day TTL (epoch write
        // time): the next client must miss and fetch again.
        let store_dir = cache_store_name(&store, 30);
        let mut backdated = 0;
        for entry in std::fs::read_dir(&store_dir).expect("store dir exists") {
            let path = entry.expect("dir entry reads").path();
            let bytes = std::fs::read(&path).expect("entry file reads");
            let mut record: Value = serde_json::from_slice(&bytes).expect("entry file parses");
            record["written_unix"] = Value::from(0u64);
            std::fs::write(
                &path,
                serde_json::to_vec(&record).expect("entry re-encodes"),
            )
            .expect("entry file rewrites");
            backdated += 1;
        }
        assert_eq!(backdated, 2, "search + timezone legs are both stored");

        let mut second = FetchGeonames::new(
            "Rome",
            "IT",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        let place = second
            .get_serialized_data()
            .expect("expired entries refetch");
        assert!(!place.from_country_cache);
        assert!(!place.from_tz_cache);
        assert_eq!(*transport.search_calls.borrow(), 2);
        assert_eq!(*transport.timezone_calls.borrow(), 2);
    }

    #[test]
    fn zero_ttl_disables_the_shared_store() {
        let transport = rome_stub();
        let store = temp_store_base();
        let mut first =
            FetchGeonames::new("Rome", "IT", "tester", 0, Some(store.as_path()), &transport);
        let place = first
            .get_serialized_data()
            .expect("zero-TTL lookup succeeds");
        assert!(!place.from_country_cache);
        drop(first);

        // Nothing was persisted (the pin's `expire_after=0` means "do not
        // cache"), so a rebuilt client fetches again.
        assert!(
            !cache_store_name(&store, 0).exists(),
            "zero-TTL lookups leave no store behind"
        );
        let mut second =
            FetchGeonames::new("Rome", "IT", "tester", 0, Some(store.as_path()), &transport);
        let place = second
            .get_serialized_data()
            .expect("zero-TTL lookup succeeds again");
        assert!(!place.from_country_cache);
        assert!(!place.from_tz_cache);
        assert_eq!(*transport.search_calls.borrow(), 2);
        assert_eq!(*transport.timezone_calls.borrow(), 2);
    }

    #[test]
    fn shared_store_segregates_ttls() {
        let transport = rome_stub();
        let store = temp_store_base();
        let mut long = FetchGeonames::new(
            "Rome",
            "IT",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        long.get_serialized_data()
            .expect("30-day client warms its store");
        drop(long);

        // Same base, different TTL: a different store directory, so the
        // 1-day client misses and fetches again.
        assert_ne!(cache_store_name(&store, 30), cache_store_name(&store, 1));
        let mut short =
            FetchGeonames::new("Rome", "IT", "tester", 1, Some(store.as_path()), &transport);
        let place = short
            .get_serialized_data()
            .expect("segregated store misses");
        assert!(!place.from_country_cache);
        assert!(!place.from_tz_cache);
        assert_eq!(*transport.search_calls.borrow(), 2);
        assert_eq!(*transport.timezone_calls.borrow(), 2);
    }

    #[test]
    fn transient_bodies_never_reach_disk() {
        let transport = StubTransport {
            search_body: Some(serde_json::json!({"status": {"value": 19}})),
            timezone_body: Some(StubTransport::timezone_ok()),
            ..StubTransport::default()
        };
        let store = temp_store_base();
        for _ in 0..2 {
            let mut service = FetchGeonames::new(
                "Rome",
                "IT",
                "tester",
                30,
                Some(store.as_path()),
                &transport,
            );
            let place = service.get_serialized_data().expect("error body is data");
            assert!(!place.from_country_cache);
        }
        assert_eq!(*transport.search_calls.borrow(), 2);
        assert!(
            !cache_store_name(&store, 30).exists(),
            "uncacheable bodies leave no store behind"
        );
    }

    #[test]
    fn corrupt_store_entry_is_a_miss_and_repairs() {
        let transport = rome_stub();
        let store = temp_store_base();
        let mut first = FetchGeonames::new(
            "Rome",
            "IT",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        first
            .get_serialized_data()
            .expect("stubbed lookup warms the store");
        drop(first);

        // Corrupt every entry file: the next client misses, refetches and
        // repairs the store, like a cache that never poisons callers.
        let store_dir = cache_store_name(&store, 30);
        for entry in std::fs::read_dir(&store_dir).expect("store dir exists") {
            let path = entry.expect("dir entry reads").path();
            std::fs::write(&path, b"not json").expect("entry file corrupts");
        }
        let mut second = FetchGeonames::new(
            "Rome",
            "IT",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        let place = second
            .get_serialized_data()
            .expect("corrupt entries refetch");
        assert!(!place.from_country_cache);
        assert!(!place.from_tz_cache);
        assert_eq!(*transport.search_calls.borrow(), 2);
        assert_eq!(*transport.timezone_calls.borrow(), 2);
        drop(second);

        let mut third = FetchGeonames::new(
            "Rome",
            "IT",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        let place = third.get_serialized_data().expect("repaired store serves");
        assert!(place.from_country_cache);
        assert!(place.from_tz_cache);
        assert_eq!(*transport.search_calls.borrow(), 2);
        assert_eq!(*transport.timezone_calls.borrow(), 2);
    }

    /// A failed disk write must not turn a retry into a memory hit.
    #[test]
    fn unwritable_store_fails_loudly() {
        let store = temp_store_base();
        let blocked = cache_store_name(&store, 30);
        if let Some(parent) = blocked.parent() {
            std::fs::create_dir_all(parent).expect("parent creates");
        }
        // A regular file where the store directory must go.
        std::fs::write(&blocked, b"blocking file").expect("blocker writes");
        let transport = rome_stub();
        let mut service = FetchGeonames::new(
            "Rome",
            "IT",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        let error = service
            .search_city_data()
            .expect_err("unwritable store must fail loudly");
        assert!(
            matches!(&error, KerykeionError::IoError { path, .. } if path == &blocked.display().to_string()),
            "unexpected error: {error}"
        );
        assert!(error.is_user_error());

        std::fs::remove_file(&blocked).expect("remove the test blocker");
        let retry = service.city_reply().expect("retry with a writable store");
        assert!(!retry.from_cache);
        assert!(
            service
                .city_reply()
                .expect("read the saved reply")
                .from_cache
        );
        assert_eq!(*transport.search_calls.borrow(), 2);
        std::fs::remove_dir_all(&blocked).expect("remove the test store");
    }

    #[test]
    fn geonames_float_coordinates_accept_decimal_separators_and_unicode_digits() {
        for (raw, expected) in [
            ("  4_1.9028\t", 41.9028),
            ("1_2.4964", 12.4964),
            ("٤١.٩٠٢٨", 41.9028),
            ("１.２e+３", 1200.0),
        ] {
            assert_eq!(parse_geonames_float(raw), Some(expected), "{raw}");
        }
        for raw in ["_12", "12_", "1__2", "1_.2", "1e_2", "1e+_2"] {
            assert!(parse_geonames_float(raw).is_none(), "{raw}");
        }
    }

    #[test]
    fn geonames_float_coordinates_reach_fetched_and_iso_locations() {
        for (lat, lng) in [(" 4_1.9028 ", "1_2.4964"), ("٤١.٩٠٢٨", "١٢.٤٩٦٤")] {
            let transport = StubTransport {
                search_body: Some(serde_json::json!({
                    "geonames": [{"name": "Rome", "lat": lat, "lng": lng, "countryCode": "IT"}]
                })),
                timezone_body: Some(StubTransport::timezone_ok()),
                ..StubTransport::default()
            };
            let store = temp_store_base();
            let mut service = FetchGeonames::new(
                "Rome",
                "IT",
                "tester",
                30,
                Some(store.as_path()),
                &transport,
            );
            let mut location = LocationData::default();
            location
                .fetch_from_geonames(&mut service)
                .expect("source float spellings parse");
            assert_eq!((location.lat, location.lng), (41.9028, 12.4964));
            assert_eq!(location.nation, "IT");
            assert_eq!(location.tz_str, "Europe/Rome");
            assert_eq!(
                (
                    transport.seen_timezone.borrow()[0].lat.as_str(),
                    transport.seen_timezone.borrow()[0].lng.as_str()
                ),
                (lat, lng)
            );

            let iso_store = temp_store_base();
            let resolved = resolve_iso_online_location(
                IsoLocationLookup {
                    city: Some("Rome"),
                    nation: Some("IT"),
                    online: true,
                    geonames_username: Some("tester"),
                    suppress_geonames_warning: true,
                    cache_name: Some(iso_store.as_path()),
                    ..IsoLocationLookup::default()
                },
                &transport,
            )
            .expect("raw ISO coordinate conversion uses the same float grammar");
            assert_eq!((resolved.lat, resolved.lng), (41.9028, 12.4964));
        }
    }

    #[test]
    fn geonames_float_parses_like_the_source_float() {
        // Surrounding whitespace is ignored; `nan`/`inf` spellings parse
        // like `float()` (refused downstream at range validation, not here).
        for (raw, expected) in [
            ("41.9028", 41.9028),
            ("  41.9028\t", 41.9028),
            ("+12.5", 12.5),
            ("1e3", 1000.0),
            ("1_0", 10.0),
            ("nan", f64::NAN),
            ("NAN", f64::NAN),
            ("inf", f64::INFINITY),
            ("-Infinity", f64::NEG_INFINITY),
        ] {
            let parsed = parse_geonames_float(raw).expect("parses");
            if expected.is_nan() {
                assert!(parsed.is_nan(), "{raw}");
            } else {
                assert_eq!(parsed, expected, "{raw}");
            }
        }
        for raw in ["", "abc", "12.5.6", "12,5"] {
            assert!(parse_geonames_float(raw).is_none(), "{raw}");
        }
    }

    #[test]
    fn fetch_accepts_non_finite_then_range_validation_refuses() {
        // `float("nan")` parses, so the fetch stores it; the refusal comes
        // from range validation with the source spelling.
        let store = temp_store_base();
        let transport = StubTransport {
            search_body: Some(serde_json::json!({
                "geonames": [
                    {"name": "Nowhere", "lat": "nan", "lng": "12.5", "countryCode": "XX"}
                ]
            })),
            timezone_body: Some(StubTransport::timezone_ok()),
            ..StubTransport::default()
        };
        let mut service = FetchGeonames::new(
            "Nowhere",
            "XX",
            "tester",
            30,
            Some(store.as_path()),
            &transport,
        );
        let mut location = LocationData::default();
        location
            .fetch_from_geonames(&mut service)
            .expect("nan parses like float()");
        assert!(location.lat.is_nan());
        let error = location
            .prepare_for_calculation()
            .expect_err("nan latitude fails range validation");
        assert_eq!(
            error.to_string(),
            "Latitude NaN is out of range; it must be between -90 and 90 degrees."
        );
    }

    #[test]
    fn iso_empty_username_is_explicit_and_never_reads_environment() {
        assert_eq!(
            resolve_iso_username_with(Some(""), &|_| panic!("unused ISO credential reader")),
            ""
        );
    }

    #[test]
    fn iso_username_re_resolves_an_explicit_default() {
        // The ISO entry defaults the parameter to the shared default
        // itself, so an explicit default re-resolves through the
        // environment — unlike the birth path, where explicit always wins.
        let env = |key: &str| match key {
            "KERYKEION_GEONAMES_USERNAME" => Some("env-user".to_owned()),
            _ => None,
        };
        assert_eq!(
            resolve_iso_username_with(Some("century.boy"), &env),
            "env-user"
        );
        assert_eq!(resolve_iso_username_with(None, &env), "env-user");
        assert_eq!(resolve_iso_username_with(Some(""), &env), "");
        assert_eq!(
            resolve_iso_username_with(Some("operator"), &env),
            "operator"
        );
        let empty_env = |_: &str| None;
        assert_eq!(
            resolve_iso_username_with(Some("century.boy"), &empty_env),
            DEFAULT_GEONAMES_USERNAME
        );
        assert_eq!(
            resolve_iso_username_with(None, &empty_env),
            DEFAULT_GEONAMES_USERNAME
        );
    }

    #[test]
    fn time_location_complete_and_offline_inputs_never_read_credentials() {
        for online in [false, true] {
            resolve_iso_online_location_with_username(
                IsoLocationLookup {
                    lat: Some(20.),
                    lng: Some(10.),
                    online,
                    ..IsoLocationLookup::default()
                },
                &PanickingTransport,
                &|| panic!("unused ISO reader"),
            )
            .unwrap();
        }
        for (online, tz) in [
            (true, Some("Europe/Rome")),
            (false, None),
            (false, Some("")),
        ] {
            let capture = resolve_current_tz_capture_with_username(
                LocationLookup {
                    online,
                    tz_str: tz,
                    ..LocationLookup::default()
                },
                &PanickingTransport,
                &|| panic!("unused current reader"),
            )
            .unwrap();
            assert_eq!(capture.tz_str.as_deref(), tz);
        }
    }

    #[test]
    fn iso_lookup_keeps_explicit_empty_credential_and_existing_transport() {
        let store = temp_store_base();
        let transport = rome_stub();
        resolve_iso_online_location_with_username(
            IsoLocationLookup {
                online: true,
                geonames_username: Some(""),
                cache_name: Some(&store),
                ..IsoLocationLookup::default()
            },
            &transport,
            &|| panic!("unused ISO reader"),
        )
        .unwrap();
        assert_eq!(transport.seen_search.borrow()[0].username, "");
    }

    #[test]
    fn iso_resolution_skips_lookup_for_explicit_coordinates() {
        // Explicit coordinates win by skipping the lookup entirely (the
        // transport panics on any call); labels default like the pin.
        let resolved = resolve_iso_online_location(
            IsoLocationLookup {
                lng: Some(12.5),
                lat: Some(41.9),
                online: true,
                ..IsoLocationLookup::default()
            },
            &PanickingTransport,
        )
        .expect("explicit coordinates never look up");
        assert_eq!(resolved.city, "Greenwich");
        assert_eq!(resolved.nation, "GB");
        assert_eq!((resolved.lat, resolved.lng), (41.9, 12.5));
    }

    #[test]
    fn iso_resolution_fills_only_coordinates_raw() {
        let store = temp_store_base();
        // The city search runs, but only lat/lng are required or filled:
        // a missing timezone leg is not a failure on this path.
        let transport = StubTransport {
            search_body: Some(StubTransport::city_ok()),
            timezone_body: None,
            ..StubTransport::default()
        };
        let resolved = resolve_iso_online_location(
            IsoLocationLookup {
                city: Some("Rome"),
                nation: Some("IT"),
                online: true,
                suppress_geonames_warning: true,
                cache_name: Some(store.as_path()),
                ..IsoLocationLookup::default()
            },
            &transport,
        )
        .expect("city search fills coordinates");
        assert_eq!(resolved.city, "Rome");
        assert_eq!(resolved.nation, "IT");
        assert_eq!((resolved.lat, resolved.lng), (41.9028, 12.4964));
        assert_eq!(*transport.search_calls.borrow(), 1);
        assert_eq!(*transport.timezone_calls.borrow(), 1);

        // A missing coordinate key fails with the verbatim missing-data
        // text naming only lat/lng.
        let store = temp_store_base();
        let transport = StubTransport {
            search_body: Some(serde_json::json!({"geonames": [{"name": "X"}]})),
            ..StubTransport::default()
        };
        let error = resolve_iso_online_location(
            IsoLocationLookup {
                online: true,
                suppress_geonames_warning: true,
                cache_name: Some(store.as_path()),
                ..IsoLocationLookup::default()
            },
            &transport,
        )
        .expect_err("missing coordinates fail");
        assert_eq!(
            error.to_string(),
            "Missing data from geonames: lat, lng. Check your connection or try a different location."
        );

        // A non-numeric payload fails with the raw-`float()` shape (no
        // invalid-coordinates wrapper, like the pin's bare `float()`).
        let store = temp_store_base();
        let transport = StubTransport {
            search_body: Some(serde_json::json!({
                "geonames": [
                    {"name": "X", "lat": "41.9", "lng": "east", "countryCode": "XX"}
                ]
            })),
            timezone_body: Some(StubTransport::timezone_ok()),
            ..StubTransport::default()
        };
        let error = resolve_iso_online_location(
            IsoLocationLookup {
                online: true,
                suppress_geonames_warning: true,
                cache_name: Some(store.as_path()),
                ..IsoLocationLookup::default()
            },
            &transport,
        )
        .expect_err("garbage coordinate fails raw");
        assert_eq!(
            error.to_string(),
            "could not convert string to float: 'east'"
        );
    }

    #[test]
    fn current_capture_resolves_before_the_instant_read() {
        // An explicit timezone (or offline mode) performs no lookup: the
        // transport panics on any call and inputs pass through untouched.
        let capture = resolve_current_tz_capture(
            LocationLookup {
                tz_str: Some("Europe/Rome"),
                lat: Some(41.9),
                lng: Some(12.5),
                online: true,
                geonames_username: Some("operator"),
                ..LocationLookup::default()
            },
            &PanickingTransport,
        )
        .expect("explicit timezone never looks up");
        assert_eq!(capture.tz_str.as_deref(), Some("Europe/Rome"));
        assert_eq!(capture.geonames_username.as_deref(), Some("operator"));

        let capture = resolve_current_tz_capture(
            LocationLookup {
                online: false,
                ..LocationLookup::default()
            },
            &PanickingTransport,
        )
        .expect("offline never looks up");
        assert!(capture.tz_str.is_none());
        assert!(capture.geonames_username.is_none());

        // Coordinates without a city resolve the timezone from the
        // coordinates themselves (never the default-city lookup).
        let store = temp_store_base();
        let transport = StubTransport {
            timezone_body: Some(StubTransport::timezone_ok()),
            ..StubTransport::default()
        };
        let capture = resolve_current_tz_capture(
            LocationLookup {
                lat: Some(41.9),
                lng: Some(12.5),
                online: true,
                geonames_username: Some("operator"),
                suppress_geonames_warning: true,
                cache_name: Some(store.as_path()),
                ..LocationLookup::default()
            },
            &transport,
        )
        .expect("coordinates resolve their timezone");
        assert_eq!(capture.tz_str.as_deref(), Some("Europe/Rome"));
        assert_eq!(capture.lat, Some(41.9));
        assert_eq!(capture.lng, Some(12.5));
        assert_eq!(capture.geonames_username.as_deref(), Some("operator"));
        assert_eq!(*transport.search_calls.borrow(), 0);
        assert_eq!(*transport.timezone_calls.borrow(), 1);
        let seen = transport.seen_timezone.borrow();
        assert_eq!(seen[0].lat, "41.9");
        assert_eq!(seen[0].lng, "12.5");

        // A missing timezone id on the coordinates arm fails with the
        // coordinates text (Python float rendering).
        let store = temp_store_base();
        let transport = StubTransport::default();
        let error = resolve_current_tz_capture(
            LocationLookup {
                lat: Some(41.9),
                lng: Some(12.5),
                online: true,
                suppress_geonames_warning: true,
                cache_name: Some(store.as_path()),
                ..LocationLookup::default()
            },
            &transport,
        )
        .expect_err("missing timezone id fails");
        assert!(
            error
                .to_string()
                .contains("Could not resolve the timezone for coordinates lat=41.9, lng=12.5"),
            "unexpected error: {error}"
        );

        // The city arm fills every missing piece and forwards the
        // resolved username downstream.
        let store = temp_store_base();
        let transport = rome_stub();
        let capture = resolve_current_tz_capture(
            LocationLookup {
                city: Some("Rome"),
                online: true,
                suppress_geonames_warning: true,
                cache_name: Some(store.as_path()),
                ..LocationLookup::default()
            },
            &transport,
        )
        .expect("city search fills the capture");
        assert_eq!(capture.tz_str.as_deref(), Some("Europe/Rome"));
        assert_eq!(capture.lat, Some(41.9028));
        assert_eq!(capture.lng, Some(12.4964));
        assert!(capture.geonames_username.is_some());
    }
}
