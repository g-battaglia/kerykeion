//! Heliacal visibility events: first/last appearances of planets and stars.
//!
//! Port of `kerykeion/heliacal/factory.py` at the pinned Kerykeion 6.0.3
//! source (`HeliacalFactory`, `HeliacalEventModel`, the event-type
//! constants, the default atmosphere/observer tuples, `PLANETS` /
//! `INNER_PLANETS`, and every private helper: `_resolve_geopos`,
//! `_is_finite_real`, `_validate_numeric_tuple`, `_normalize_event_types`,
//! `_find_event`, plus the two public searches). Date stamps reuse the
//! shared predictive `jd_to_iso_utc` convention (proleptic Gregorian,
//! nearest-second rollover, extended BCE years) truncated to the date
//! part.
//!
//! # Backend contracts
//!
//! Event primitives arrive through the neutral [`HeliacalEphemeris`] trait
//! so the factory never touches engine types: the start-of-visibility
//! instant of the next event of one (body, type) combination.
//! [`BackendHeliacal`] adapts any backend implementing
//! [`crate::backend::HeliacalService`].
//!
//! # Semantics preserved
//!
//! * `next_heliacal_rising` accepts planets *and* fixed-star names: an
//!   unrecognised body is a benign no-event (the source "No heliacal
//!   rising found ..." message owns both the misspelling and the
//!   genuinely-empty window), while a date/window outside the ephemeris
//!   range is a hard search error. The benign/hard classification lives
//!   in the backend adapter (mirroring the source
//!   `_NO_EVENT_ERRORS` / `_BACKEND_HARD_ERRORS` split); the factory only
//!   renders.
//! * `search_events` hard-validates its planet set up front (planets
//!   only — never fixed stars — so it can): unknown names fail with the
//!   verbatim text instead of being silently omitted as benign
//!   no-events. Matching is case-insensitive and canonicalizes to the
//!   `PLANETS` spelling for consistent output; duplicates collapse
//!   preserving order.
//! * Inner planets (Mercury, Venus) support all four event types; outer
//!   planets only rising/setting (source combo filter).
//! * The multi-planet search interleaves per-combo next events, always
//!   emitting the globally earliest and advancing only that combination
//!   past the emitted event (`+ 1.0` day, safely inside any synodic gap),
//!   then sorts defensively and trims to `count`.
//! * A zero `count` returns `[]`, but only after the planet/event-type
//!   validation (source order). Counts above 200 fail upfront — each
//!   event costs a full ephemeris search — with the verbatim source
//!   `ValueError` text, retained as a neutral typed primitive exception.
//! * The observer position is either `geopos` (longitude-first
//!   order, easy to pass inverted — hence the keyword alternative) or
//!   the `lat`/`lng`/`altitude` keywords, never both, never neither; the
//!   verbatim source texts cover every shape violation. Non-finite
//!   coordinates reach the original longitude/latitude range validators before
//!   the altitude finiteness check (the source `bool`/`Real` guards are
//!   type-level in Rust: only `f64` arrives here).
//! * `atmo`/`observer` length violations carry the verbatim source texts
//!   (slices keep both the length and the finiteness arms reachable, as
//!   in Python); non-finite entries fail with the finite-values text.
//!   `None` selects the source default tuples.
//! * The result echoes the requested body name verbatim (no
//!   canonicalization in the single-event path) and the `datestamp` is
//!   the date part of the shared ISO formatter (split on `T`, never a
//!   fixed slice, so a BCE leading minus survives).
//! * The factory constructor takes no ephemeris path (source
//!   `HeliacalFactory(ephe_path)`): engine/data selection is
//!   backend-owned in Rust, configured on the adapter.
//! * The class-docstring usage example needs a live backend and has no
//!   doctest counterpart here.
//!
//! # Known gaps
//!
//! * Full fixed-star-name validation is a tracked source evolution (the
//!   single-event path cannot hard-validate names it also accepts); an
//!   unrecognised star stays a benign no-event.

mod search;

pub use search::{
    EventCode, EventSelection, HeliacalDiagnostic, HeliacalDiagnosticSink, HeliacalRequest,
    HeliacalSearch, HeliacalSearchQuery, HeliacalSettings, NumericSequence, ObserverInput,
    PlanetName, next_heliacal_rising, next_prepared, prepare_request, prepare_search,
    resolve_input, search_events, search_prepared, search_selection,
};

use serde::{Deserialize, Serialize};

use crate::backend::{
    HeliacalAtmosphere, HeliacalEventKind, HeliacalObserver, HeliacalService, HeliacalViewer,
};
use crate::foundation::error::{KerykeionError, Result};

// ---------------------------------------------------------------------------
// Event-type constants (source `HELIACAL_RISING` / ...; mirrors Swiss)
// ---------------------------------------------------------------------------

/// Morning first: first visibility before sunrise (source value 1).
pub const HELIACAL_RISING: i32 = 1;
/// Evening last: last visibility after sunset (source value 2).
pub const HELIACAL_SETTING: i32 = 2;
/// Evening first: first visibility after sunset (source value 3).
pub const EVENING_FIRST: i32 = 3;
/// Morning last: last visibility before sunrise (source value 4).
pub const MORNING_LAST: i32 = 4;

// ---------------------------------------------------------------------------
// Defaults (source `DEFAULT_ATMO` / `DEFAULT_OBSERVER`)
// ---------------------------------------------------------------------------

/// Default atmospheric pressure, mbar (hPa).
pub const DEFAULT_PRESSURE: f64 = 1013.25;
/// Default temperature, Celsius.
pub const DEFAULT_TEMPERATURE: f64 = 15.0;
/// Default relative humidity, percent.
pub const DEFAULT_HUMIDITY: f64 = 40.0;
/// Default extinction coefficient.
pub const DEFAULT_EXTINCTION: f64 = 0.2;

/// Default atmosphere `(pressure, temperature, humidity, extinction)`.
pub const DEFAULT_ATMO: [f64; 4] = [
    DEFAULT_PRESSURE,
    DEFAULT_TEMPERATURE,
    DEFAULT_HUMIDITY,
    DEFAULT_EXTINCTION,
];

/// Default observer `(age, snellen, binocular, magnification, aperture,
/// transmission)`: 36 years old, normal vision, naked eye.
pub const DEFAULT_OBSERVER: [f64; 6] = [36.0, 1.0, 0.0, 0.0, 0.0, 0.0];

/// Planets supported by the multi-event search (source `PLANETS`).
pub const PLANETS: [&str; 5] = ["Mercury", "Venus", "Mars", "Jupiter", "Saturn"];

/// Planets supporting all four event types (source `INNER_PLANETS`).
const INNER_PLANETS: [&str; 2] = ["Mercury", "Venus"];

/// Backstop on events per multi-event search (source
/// `_MAX_HELIACAL_EVENTS`).
const MAX_HELIACAL_EVENTS: i64 = 200;

/// Day step past an emitted event before re-searching its combination
/// (source `+ 1.0`: safely inside any body's synodic gap, so a
/// non-advancing cursor can never re-find the same event).
const RESUME_STEP_DAYS: f64 = 1.0;

/// Planets tuple exactly as the source renders it in error messages:
/// `('Mercury', 'Venus', 'Mars', 'Jupiter', 'Saturn')`.
#[cfg(test)]
fn planets_tuple() -> String {
    format!(
        "({})",
        PLANETS
            .iter()
            .map(|name| format!("'{name}'"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

// ---------------------------------------------------------------------------
// Source-faithful float rendering + coordinate validation
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Observer / parameter validation (source `_resolve_geopos` /
// `_validate_numeric_tuple` / `_normalize_event_types`)
// ---------------------------------------------------------------------------

/// Resolve the observer position from `geopos` or the keyword form
/// (source `_resolve_geopos`).
///
/// `geopos` uses the order `(longitude,
/// latitude, altitude_m)` — longitude FIRST. The two forms are mutually
/// exclusive. Returns the resolved triple in the same longitude-first
/// order.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] for both/neither forms, a
/// wrong-length `geopos`, or non-finite coordinates/altitude (all with
/// the verbatim source texts); [`KerykeionError::InvalidCoordinates`]
/// for an out-of-range latitude/longitude.
pub fn resolve_observer_position(
    geopos: Option<&[f64]>,
    lat: Option<f64>,
    lng: Option<f64>,
    altitude: Option<f64>,
) -> Result<[f64; 3]> {
    search::resolve(geopos, lat, lng, altitude)
}

/// Validate a fixed-width backend parameter slice before any fast return
/// (source `_validate_numeric_tuple`).
///
/// `None` selects the source defaults downstream; a wrong-length or
/// non-finite slice fails with the verbatim source text.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source
/// texts (the source raises `KerykeionException`).
pub fn validate_numeric_tuple(values: Option<&[f64]>, name: &str, length: usize) -> Result<()> {
    search::numeric(values, name, length)
}

/// Convert a raw source event-type constant to its kind.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] for a value outside 1–4
/// (used while normalizing lists; the source reports the whole invalid
/// set at once — see [`normalize_event_types`]).
fn event_kind_from_raw(value: i32) -> Result<HeliacalEventKind> {
    match value {
        HELIACAL_RISING => Ok(HeliacalEventKind::Rising),
        HELIACAL_SETTING => Ok(HeliacalEventKind::Setting),
        EVENING_FIRST => Ok(HeliacalEventKind::EveningFirst),
        MORNING_LAST => Ok(HeliacalEventKind::MorningLast),
        _ => Err(KerykeionError::InvalidConfiguration(format!(
            "Unknown heliacal event_types: [{value}]. Valid values: [1, 2, 3, 4]."
        ))),
    }
}

/// Validate and de-duplicate heliacal event types while preserving order
/// (source `_normalize_event_types`).
///
/// `None` selects `[HELIACAL_RISING, HELIACAL_SETTING]`. A non-sequence
/// input is a Rust type error (the source raises `KerykeionException`
/// for a string), as are non-integer or `bool` members (the source
/// rejects non-`int` and `bool` entries before the validity check);
/// only `i32` values arrive here.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source
/// text listing every invalid entry (the source raises
/// `KerykeionException`).
pub fn normalize_event_types(event_types: Option<&[i32]>) -> Result<Vec<HeliacalEventKind>> {
    search::normalize(event_types)
}

// ---------------------------------------------------------------------------
// Output model (source `HeliacalEventModel`, field order preserved)
// ---------------------------------------------------------------------------

/// Heliacal event data (source `HeliacalEventModel`, field order
/// preserved).
///
/// Stored Julian Days use the shared non-strict float field reader without
/// executing a search. All four fields remain required; names, event labels and
/// date stamps are free text, while factory-generated values keep their checks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeliacalEvent {
    /// Human-readable event type, e.g. `"heliacal_rising"`.
    pub event_type: String,
    /// Julian Day (UT) of the start of visibility.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub julian_day: f64,
    /// Name of the planet or star (echoed verbatim from the request).
    pub planet_name: String,
    /// Date part of the shared ISO formatter (`YYYY-MM-DD`, extended
    /// years for BCE) for quick reference.
    pub datestamp: String,
}

// ---------------------------------------------------------------------------
// Neutral ephemeris contract (backend-agnostic factory input)
// ---------------------------------------------------------------------------

/// Application classification supplied by a typed provider error adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeliacalFailureKind {
    /// An expected empty visibility window.
    NoEvent,
    /// A declared backend range/data/configuration refusal.
    Hard,
    /// An original extension failure outside the handled classes.
    Original,
}

/// Neutral heliacal-search primitive behind [`next_heliacal_rising`] and
/// [`search_events`].
///
/// Returning `Ok(None)` means the backend found no such event in its
/// search window (or rejects the body as a benign no-event): the single
/// search renders the source no-result message, the multi search skips
/// the combination. Returning `Err` is a hard failure (date/window
/// outside the ephemeris range, missing data, bad configuration) and
/// surfaces as a hard search error. A non-positive instant is treated
/// like `Ok(None)` (the source `result_jd <= 0.0` guard against
/// backends signalling "no event" with a zero JD).
pub trait HeliacalEphemeris {
    /// Start-of-visibility Julian Day (UT) of the next `event` for
    /// `body_name` at or after `julian_day` (UT), or `None` for a benign
    /// no-event.
    fn find_event(
        &self,
        julian_day: f64,
        body_name: &str,
        event: HeliacalEventKind,
        observer: [f64; 3],
        atmosphere: [f64; 4],
        viewer: [f64; 6],
    ) -> Result<Option<f64>>;

    /// Dispatch a public event code through the same owning provider.
    /// Default native providers retain their checked declared event domain.
    fn find_event_code(
        &self,
        jd: f64,
        body: &str,
        code: i32,
        observer: [f64; 3],
        atmosphere: [f64; 4],
        viewer: [f64; 6],
    ) -> Result<Option<f64>> {
        self.find_event(
            jd,
            body,
            event_kind_from_raw(code)?,
            observer,
            atmosphere,
            viewer,
        )
    }

    /// Keep benign empty windows separate from hard backend and original callback failures.
    fn classify_error(&self, error: &KerykeionError) -> HeliacalFailureKind {
        if matches!(error, KerykeionError::InvalidValue(_))
            || error.callback_kind() == Some(crate::foundation::error::CallbackKind::InvalidValue)
        {
            HeliacalFailureKind::NoEvent
        } else {
            HeliacalFailureKind::Hard
        }
    }
}

/// [`HeliacalEphemeris`] over the neutral backend service.
///
/// Forwards resolved observer/atmosphere/viewer triples to
/// [`HeliacalService`].
pub struct BackendHeliacal<'a, B: ?Sized> {
    /// Engine answering the lookups.
    pub backend: &'a B,
}

impl<'a, B: ?Sized> BackendHeliacal<'a, B> {
    /// Build a provider over `backend`.
    pub fn new(backend: &'a B) -> BackendHeliacal<'a, B> {
        BackendHeliacal { backend }
    }
}

impl<B> HeliacalEphemeris for BackendHeliacal<'_, B>
where
    B: HeliacalService,
{
    fn find_event(
        &self,
        julian_day: f64,
        body_name: &str,
        event: HeliacalEventKind,
        observer: [f64; 3],
        atmosphere: [f64; 4],
        viewer: [f64; 6],
    ) -> Result<Option<f64>> {
        self.backend.next_heliacal_event(
            julian_day,
            body_name,
            event,
            HeliacalObserver {
                longitude: observer[0],
                latitude: observer[1],
                altitude_m: observer[2],
            },
            HeliacalAtmosphere {
                pressure_mbar: atmosphere[0],
                temperature_c: atmosphere[1],
                humidity_pct: atmosphere[2],
                extinction: atmosphere[3],
            },
            HeliacalViewer {
                age_years: viewer[0],
                snellen_ratio: viewer[1],
                binocular: viewer[2],
                magnification: viewer[3],
                aperture_mm: viewer[4],
                transmission: viewer[5],
            },
        )
    }
}

// ---------------------------------------------------------------------------
// Single-event lookup (source `_find_event`)
// ---------------------------------------------------------------------------
// Factories (source `HeliacalFactory::next_heliacal_rising` /
// `search_events`)
// ---------------------------------------------------------------------------

/// Supplied observer and instrument settings for a heliacal event search.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeliacalObservation<'a> {
    /// Observer tuple in longitude/latitude degree and altitude metre order.
    pub geopos: Option<&'a [f64]>,
    /// Pressure mbar, temperature Celsius, humidity percent and extinction.
    pub atmosphere: Option<&'a [f64]>,
    /// Age, Snellen ratio, binocular flag, magnification, aperture mm and transmission.
    pub viewer: Option<&'a [f64]>,
    /// North-positive latitude in degrees in the separate coordinate form.
    pub latitude: Option<f64>,
    /// East-positive longitude in degrees in the separate coordinate form.
    pub longitude: Option<f64>,
    /// Altitude in metres in the separate coordinate form, defaulting to zero.
    pub altitude: Option<f64>,
}

// ---------------------------------------------------------------------------
// Unit tests (closed-form stub proofs; no backend)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Deterministic stub: scripted next-event JDs per (body, kind),
    /// consumed in order, so every factory rule is proven without an
    /// engine. `hard_fail` bodies raise instead (hard backend failure).
    struct Stub {
        script: HashMap<(String, HeliacalEventKind), Vec<f64>>,
        hard_fail: Vec<String>,
        calls: std::cell::RefCell<Vec<(String, HeliacalEventKind, f64)>>,
    }

    impl Stub {
        fn new(script: Vec<((&str, HeliacalEventKind), Vec<f64>)>) -> Self {
            Stub {
                script: script
                    .into_iter()
                    .map(|((body, kind), jds)| ((body.to_owned(), kind), jds))
                    .collect(),
                hard_fail: Vec::new(),
                calls: std::cell::RefCell::new(Vec::new()),
            }
        }
    }

    impl HeliacalEphemeris for Stub {
        fn find_event(
            &self,
            julian_day: f64,
            body_name: &str,
            event: HeliacalEventKind,
            _observer: [f64; 3],
            _atmosphere: [f64; 4],
            _viewer: [f64; 6],
        ) -> Result<Option<f64>> {
            self.calls
                .borrow_mut()
                .push((body_name.to_owned(), event, julian_day));
            if self.hard_fail.iter().any(|name| name == body_name) {
                return Err(KerykeionError::BackendFailure("boom".to_owned()));
            }
            Ok(self
                .script
                .get(&(body_name.to_owned(), event))
                .and_then(|jds| jds.iter().find(|jd| **jd >= julian_day).copied()))
        }
    }

    fn rome() -> [f64; 3] {
        // Longitude-first, like the source `geopos`.
        [12.5, 41.9, 50.0]
    }

    fn rising(ephemeris: &Stub, julian_day: f64, body: &str) -> Result<HeliacalEvent> {
        next_heliacal_rising(
            ephemeris,
            julian_day,
            body,
            HeliacalObservation {
                geopos: Some(&rome()),
                ..HeliacalObservation::default()
            },
        )
    }

    #[test]
    fn checked_timestamp_failure_propagates_from_heliacal_hit() {
        let provider = Stub::new(vec![(("Venus", HeliacalEventKind::Rising), vec![f64::MAX])]);
        assert!(
            next_heliacal_rising(
                &provider,
                2451544.5,
                "Venus",
                HeliacalObservation {
                    geopos: Some(&rome()),
                    ..HeliacalObservation::default()
                }
            )
            .is_err()
        );
        let provider = Stub::new(vec![(
            ("Venus", HeliacalEventKind::Rising),
            vec![2451545.0],
        )]);
        assert_eq!(
            next_heliacal_rising(
                &provider,
                2451544.5,
                "Venus",
                HeliacalObservation {
                    geopos: Some(&rome()),
                    ..HeliacalObservation::default()
                }
            )
            .unwrap()
            .datestamp,
            "2000-01-01"
        );
    }

    #[test]
    fn constants_match_source() {
        assert_eq!(HELIACAL_RISING, 1);
        assert_eq!(HELIACAL_SETTING, 2);
        assert_eq!(EVENING_FIRST, 3);
        assert_eq!(MORNING_LAST, 4);
        assert_eq!(HeliacalEventKind::Rising.raw_value(), HELIACAL_RISING);
        assert_eq!(HeliacalEventKind::Setting.raw_value(), HELIACAL_SETTING);
        assert_eq!(HeliacalEventKind::EveningFirst.raw_value(), EVENING_FIRST);
        assert_eq!(HeliacalEventKind::MorningLast.raw_value(), MORNING_LAST);
        assert_eq!(HeliacalEventKind::Rising.label(), "heliacal_rising");
        assert_eq!(HeliacalEventKind::Setting.label(), "heliacal_setting");
        assert_eq!(HeliacalEventKind::EveningFirst.label(), "evening_first");
        assert_eq!(HeliacalEventKind::MorningLast.label(), "morning_last");
        assert_eq!(
            planets_tuple(),
            "('Mercury', 'Venus', 'Mars', 'Jupiter', 'Saturn')"
        );
    }

    #[test]
    fn single_event_shape_and_date_only_datestamp() {
        let stub = Stub::new(vec![(
            ("Venus", HeliacalEventKind::Rising),
            vec![2_460_757.690_824_5],
        )]);
        let found = rising(&stub, 2_460_310.5, "Venus").unwrap();
        assert_eq!(found.event_type, "heliacal_rising");
        assert_eq!(found.julian_day, 2_460_757.690_824_5);
        // The name echoes verbatim; the datestamp is the date part only.
        assert_eq!(found.planet_name, "Venus");
        assert_eq!(found.datestamp, "2025-03-23");
        assert!(!found.datestamp.contains('T'));
    }

    #[test]
    fn name_echo_is_verbatim() {
        let stub = Stub::new(vec![(
            ("venus", HeliacalEventKind::Rising),
            vec![2_460_757.690_824_5],
        )]);
        let found = rising(&stub, 2_460_310.5, "venus").unwrap();
        assert_eq!(found.planet_name, "venus");
    }

    #[test]
    fn no_event_message() {
        let stub = Stub::new(vec![]);
        let err = rising(&stub, 2_460_310.5, "NoSuchStarXYZ").unwrap_err();
        assert_eq!(
            err.to_string(),
            "No heliacal rising found for 'NoSuchStarXYZ' after JD 2460310.50000. If this is unexpected, verify it is a supported planet ('Mercury', 'Venus', 'Mars', 'Jupiter', 'Saturn') or a recognized fixed-star name, and try widening the search window."
        );
    }

    #[test]
    fn zero_jd_is_no_event() {
        let stub = Stub::new(vec![(("Venus", HeliacalEventKind::Rising), vec![0.0])]);
        let err = rising(&stub, 2_460_310.5, "Venus").unwrap_err();
        assert!(
            err.to_string()
                .starts_with("No heliacal rising found for 'Venus'")
        );
    }

    #[test]
    fn hard_failure_message() {
        let mut stub = Stub::new(vec![]);
        stub.hard_fail.push("Venus".to_owned());
        let err = rising(&stub, 2_460_310.5, "Venus").unwrap_err();
        assert_eq!(
            err.to_string(),
            "Heliacal rising search for 'Venus' could not complete: the date is outside the available ephemeris range or the body/config is invalid; narrow the date range or check inputs: Ephemeris backend failure: boom"
        );
    }

    #[test]
    fn observer_resolution() {
        // Longitude-first tuple and keyword form agree.
        assert_eq!(
            resolve_observer_position(Some(&[12.5, 41.9, 50.0]), None, None, None).unwrap(),
            [12.5, 41.9, 50.0]
        );
        assert_eq!(
            resolve_observer_position(None, Some(41.9), Some(12.5), Some(50.0)).unwrap(),
            [12.5, 41.9, 50.0]
        );
        // Altitude defaults to 0 m in keyword form.
        assert_eq!(
            resolve_observer_position(None, Some(41.9), Some(12.5), None).unwrap(),
            [12.5, 41.9, 0.0]
        );
        // Every shape violation carries the verbatim source text.
        assert_eq!(
            resolve_observer_position(Some(&[12.5, 41.9, 50.0]), Some(41.9), None, None)
                .unwrap_err()
                .to_string(),
            "Provide either geopos=(lng, lat, altitude_m) or the lat=/lng=/altitude= keywords, not both."
        );
        assert_eq!(
            resolve_observer_position(Some(&[12.5, 41.9]), None, None, None)
                .unwrap_err()
                .to_string(),
            "geopos must contain exactly (longitude, latitude, altitude_m)."
        );
        assert_eq!(
            resolve_observer_position(None, None, None, None)
                .unwrap_err()
                .to_string(),
            "Observer position required: pass geopos=(lng, lat, altitude_m) or both lat= and lng= (with optional altitude=, defaulting to 0 m)."
        );
        assert_eq!(
            resolve_observer_position(None, Some(41.9), None, None)
                .unwrap_err()
                .to_string(),
            "Observer position required: pass geopos=(lng, lat, altitude_m) or both lat= and lng= (with optional altitude=, defaulting to 0 m)."
        );
        assert_eq!(
            resolve_observer_position(Some(&[f64::NAN, 41.9, 0.0]), None, None, None)
                .unwrap_err()
                .to_string(),
            "Longitude NaN is out of range; it must be between -180 and 180 degrees."
        );
        assert_eq!(
            resolve_observer_position(Some(&[200.0, 41.9, 0.0]), None, None, None)
                .unwrap_err()
                .to_string(),
            "Longitude 200 is out of range; it must be between -180 and 180 degrees."
        );
        assert_eq!(
            resolve_observer_position(Some(&[12.5, 139.69, 0.0]), None, None, None)
                .unwrap_err()
                .to_string(),
            "Latitude 139.69 is out of range; it must be between -90 and 90 degrees."
        );
        assert_eq!(
            resolve_observer_position(Some(&[12.5, 41.9, f64::INFINITY]), None, None, None)
                .unwrap_err()
                .to_string(),
            "Observer altitude must be a finite number of metres."
        );
    }

    #[test]
    fn numeric_tuple_validation() {
        assert!(validate_numeric_tuple(None, "atmo", 4).is_ok());
        assert!(validate_numeric_tuple(Some(&[1.0, 2.0, 3.0, 4.0]), "atmo", 4).is_ok());
        assert_eq!(
            validate_numeric_tuple(Some(&[1.0, 2.0, 3.0]), "atmo", 4)
                .unwrap_err()
                .to_string(),
            "atmo must contain exactly 4 numeric values."
        );
        assert_eq!(
            validate_numeric_tuple(Some(&[1.0, 2.0, 3.0, f64::NAN]), "atmo", 4)
                .unwrap_err()
                .to_string(),
            "atmo must contain exactly 4 finite numeric values."
        );
        assert_eq!(
            validate_numeric_tuple(Some(&[1.0; 5]), "observer", 6)
                .unwrap_err()
                .to_string(),
            "observer must contain exactly 6 numeric values."
        );
    }

    #[test]
    fn event_type_normalization() {
        assert_eq!(
            normalize_event_types(None).unwrap(),
            vec![HeliacalEventKind::Rising, HeliacalEventKind::Setting]
        );
        // Order-preserving de-duplication.
        assert_eq!(
            normalize_event_types(Some(&[2, 1, 2, 1])).unwrap(),
            vec![HeliacalEventKind::Setting, HeliacalEventKind::Rising]
        );
        assert_eq!(
            normalize_event_types(Some(&[5, 9]))
                .unwrap_err()
                .to_string(),
            "Unknown heliacal event_types: [5, 9]. Valid values: [1, 2, 3, 4]."
        );
    }

    #[test]
    fn planet_canonicalization() {
        for (planets, expected) in [
            (None, vec!["Mercury", "Venus", "Mars", "Jupiter", "Saturn"]),
            (Some(&["venus", "Mars", "Venus"][..]), vec!["Venus", "Mars"]),
        ] {
            let provider = Stub::new(vec![]);
            search_events(
                &provider,
                2451545.0,
                1,
                planets,
                Some(&[HELIACAL_RISING]),
                HeliacalObservation {
                    geopos: Some(&rome()),
                    ..HeliacalObservation::default()
                },
            )
            .unwrap();
            assert_eq!(
                provider
                    .calls
                    .borrow()
                    .iter()
                    .map(|(name, _, _)| name.as_str())
                    .collect::<Vec<_>>(),
                expected
            );
        }
        assert_eq!(
            search_events(
                &Stub::new(vec![]),
                2451545.0,
                0,
                Some(&["Vulcan"]),
                None,
                HeliacalObservation {
                    geopos: Some(&rome()),
                    ..HeliacalObservation::default()
                }
            )
            .unwrap_err()
            .to_string(),
            "Unknown planet 'Vulcan'; heliacal search supports ('Mercury', 'Venus', 'Mars', 'Jupiter', 'Saturn')."
        );
    }

    #[test]
    fn multi_event_count_and_planet_guards() {
        let stub = Stub::new(vec![]);
        let events = |count: i64, planets: Option<&[&str]>, event_types: Option<&[i32]>| {
            search_events(
                &stub,
                2_460_310.5,
                count,
                planets,
                event_types,
                HeliacalObservation {
                    geopos: Some(&rome()),
                    ..HeliacalObservation::default()
                },
            )
        };
        assert_eq!(
            events(-1, None, None).unwrap_err().to_string(),
            "count must be non-negative"
        );
        assert_eq!(
            events(201, None, None).unwrap_err().to_string(),
            "count too large (201 > 200); each heliacal event requires a full ephemeris search. Request fewer events."
        );
        // Validation runs even for count = 0 (source order).
        assert!(events(0, None, None).unwrap().is_empty());
        assert!(
            events(0, Some(&["Vulcan"]), None)
                .unwrap_err()
                .to_string()
                .starts_with("Unknown planet 'Vulcan'")
        );
        assert!(
            events(0, None, Some(&[7]))
                .unwrap_err()
                .to_string()
                .starts_with("Unknown heliacal event_types: [7]")
        );
        assert_eq!(
            events(3, None, None).unwrap(),
            Vec::new(),
            "no scripted events: empty, not an error"
        );
    }

    #[test]
    fn multi_event_interleave_and_outer_filter() {
        let stub = Stub::new(vec![
            (
                ("Venus", HeliacalEventKind::Rising),
                vec![2_460_400.0, 2_460_900.0],
            ),
            (("Venus", HeliacalEventKind::Setting), vec![2_460_350.0]),
            (
                ("Venus", HeliacalEventKind::EveningFirst),
                vec![2_460_320.0],
            ),
            (("Mars", HeliacalEventKind::EveningFirst), vec![2_460_315.0]),
            (("Mars", HeliacalEventKind::Rising), vec![2_460_500.0]),
        ]);
        // Evening-first is inner-only: the Mars script never fires, and the
        // backend is never even asked for it.
        let found = search_events(
            &stub,
            2_460_310.5,
            4,
            Some(&["Venus", "Mars"]),
            Some(&[1, 2, 3]),
            HeliacalObservation {
                geopos: Some(&rome()),
                ..HeliacalObservation::default()
            },
        )
        .unwrap();
        assert_eq!(found.len(), 4);
        let jds: Vec<f64> = found.iter().map(|event| event.julian_day).collect();
        assert_eq!(
            jds,
            vec![2_460_320.0, 2_460_350.0, 2_460_400.0, 2_460_500.0]
        );
        assert_eq!(found[0].event_type, "evening_first");
        assert_eq!(found[0].planet_name, "Venus");
        // The second Venus rising advances past the first (+1 day resume).
        assert_eq!(found[2].planet_name, "Venus");
        // Evening-first is inner-only: the backend is never asked for the
        // Mars evening-first combination.
        let mars_evening_calls = stub
            .calls
            .borrow()
            .iter()
            .filter(|(body, event, _)| body == "Mars" && *event == HeliacalEventKind::EveningFirst)
            .count();
        assert_eq!(mars_evening_calls, 0);
    }

    #[test]
    fn multi_event_hard_failure_aborts() {
        let mut stub = Stub::new(vec![(
            ("Venus", HeliacalEventKind::Rising),
            vec![2_460_400.0],
        )]);
        stub.hard_fail.push("Mars".to_owned());
        let err = search_events(
            &stub,
            2_460_310.5,
            3,
            Some(&["Venus", "Mars"]),
            None,
            HeliacalObservation {
                geopos: Some(&rome()),
                ..HeliacalObservation::default()
            },
        )
        .unwrap_err();
        assert!(
            err.to_string()
                .starts_with("Heliacal search for 'Mars' could not complete:"),
            "{err}"
        );
    }

    #[test]
    fn serialization_round_trip() {
        let stub = Stub::new(vec![(
            ("Sirius", HeliacalEventKind::Rising),
            vec![2_460_535.654_566_4],
        )]);
        let found = rising(&stub, 2_460_310.5, "Sirius").unwrap();
        let value = serde_json::to_value(&found).unwrap();
        let back: HeliacalEvent = serde_json::from_value(value).unwrap();
        assert_eq!(back, found);
        // Field order preserved: event_type, julian_day, planet_name,
        // datestamp.
        let text = serde_json::to_string(&found).unwrap();
        let pos = |key: &str| text.find(key).unwrap();
        assert!(pos("event_type") < pos("julian_day"));
        assert!(pos("julian_day") < pos("planet_name"));
        assert!(pos("planet_name") < pos("datestamp"));
    }
}

#[cfg(test)]
mod stored_model_admission {
    use super::HeliacalEvent;
    use serde_json::{Value, json};

    #[test]
    fn stored_heliacal_event_admits_declared_float_and_preserves_free_text() {
        for (day, expected) in [
            (json!(" 1_2.5 "), 12.5_f64),
            (json!(true), 1.0),
            (json!(false), 0.0),
            (json!("-0.25"), -0.25),
            (json!(-0.0), -0.0),
            (json!("1e2"), 100.0),
        ] {
            let document = json!({
                "event_type":" owned event ", "julian_day":day,
                "planet_name":"1.0", "datestamp":"not an ISO date"
            });
            let event: HeliacalEvent = serde_json::from_value(document).unwrap();
            assert_eq!(event.julian_day.to_bits(), expected.to_bits());
            assert_eq!(event.event_type, " owned event ");
            assert_eq!(event.planet_name, "1.0");
            assert_eq!(event.datestamp, "not an ISO date");
            let canonical = serde_json::to_value(&event).unwrap();
            assert_eq!(canonical["julian_day"], json!(expected));
            assert_eq!(
                serde_json::from_value::<HeliacalEvent>(canonical).unwrap(),
                event
            );
        }
    }

    #[test]
    fn stored_heliacal_event_keeps_required_null_and_shape_boundaries() {
        let document = json!({
            "event_type":"", "julian_day":0.0, "planet_name":"", "datestamp":""
        });
        let event: HeliacalEvent = serde_json::from_value(document.clone()).unwrap();
        assert!(event.event_type.is_empty());
        assert!(event.planet_name.is_empty());
        assert!(event.datestamp.is_empty());
        for field in ["event_type", "julian_day", "planet_name", "datestamp"] {
            let mut missing = document.clone();
            missing.as_object_mut().unwrap().remove(field);
            let error = serde_json::from_value::<HeliacalEvent>(missing).unwrap_err();
            assert!(error.to_string().contains(field), "{field}: {error}");
            let mut null = document.clone();
            null[field] = Value::Null;
            assert!(
                serde_json::from_value::<HeliacalEvent>(null).is_err(),
                "{field}"
            );
        }
        for (field, value) in [
            ("julian_day", json!("not a number")),
            ("julian_day", json!("1e")),
            ("julian_day", json!([])),
            ("julian_day", json!({})),
            ("event_type", json!(1)),
            ("planet_name", json!(true)),
            ("datestamp", json!([])),
        ] {
            let mut invalid = document.clone();
            invalid[field] = value;
            assert!(
                serde_json::from_value::<HeliacalEvent>(invalid).is_err(),
                "{field}"
            );
        }
        for root in [Value::Null, json!([]), json!("event")] {
            assert!(serde_json::from_value::<HeliacalEvent>(root).is_err());
        }
    }

    #[test]
    fn stored_heliacal_event_lists_retain_order_duplicates_and_numeric_output() {
        let first = json!({
            "event_type":"free event", "julian_day":"1.25",
            "planet_name":"owned body", "datestamp":"owned stamp"
        });
        let second = json!({
            "event_type":"another event", "julian_day":false,
            "planet_name":"unlisted body", "datestamp":""
        });
        let events: Vec<HeliacalEvent> =
            serde_json::from_value(json!([first.clone(), second, first])).unwrap();
        assert_eq!(events.len(), 3);
        assert_eq!(events[0], events[2]);
        assert_eq!(events[0].planet_name, "owned body");
        assert_eq!(events[1].planet_name, "unlisted body");
        assert_eq!(events[1].julian_day, 0.0);
        let canonical = serde_json::to_value(&events).unwrap();
        assert_eq!(canonical[0]["julian_day"], json!(1.25));
        assert_eq!(canonical[1]["julian_day"], json!(0.0));
        assert_eq!(
            serde_json::from_value::<Vec<HeliacalEvent>>(canonical).unwrap(),
            events
        );
        assert!(
            serde_json::from_value::<Vec<HeliacalEvent>>(json!([]))
                .unwrap()
                .is_empty()
        );
        assert!(serde_json::from_value::<Vec<HeliacalEvent>>(Value::Null).is_err());
        assert!(
            serde_json::from_value::<Vec<HeliacalEvent>>(json!([{
                "event_type":"owned", "planet_name":"owned", "datestamp":"owned"
            }]))
            .is_err()
        );
    }
}
