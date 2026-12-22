//! Lunar occultation searches: global and location-based.
//!
//! Port of `kerykeion/occultations/factory.py` at the pinned Kerykeion 6.0.3
//! source (`OccultationFactory`, `OccultationModel` and every private
//! helper: `_ensure_scannable`, `_classify_occultation`,
//! `_resolve_planet_id`, `_search_failure`, plus the two scan loops).
//! Timestamps reuse the shared predictive `jd_to_iso_utc` convention
//! (proleptic Gregorian, nearest-second rollover, extended BCE years).
//!
//! # Backend contracts
//!
//! Scan primitives arrive through the neutral [`OccultationEphemeris`]
//! trait so the factory never touches engine types: next global/local
//! maximum with its classification flags. [`BackendOccultations`] adapts
//! any backend implementing [`crate::backend::OccultationService`].
//!
//! # Semantics preserved
//!
//! * Only physically real bodies are occultable: the classical planets
//!   plus the resolvable minor planets (source `_OCCULTABLE_BODY_NAMES`).
//!   Calculated points (lunar nodes, Lilith variants, Uranian
//!   hypotheticals) and the Moon/Earth are rejected before any backend
//!   call — feeding them to the occultation primitive would fabricate a
//!   plausible-looking but meaningless event. `planet_id` accepts a numeric
//!   body number (`int`) or a planet name (`str`); anything else is a
//!   type-level error in Rust (the source `TypeError`), as is a `bool`
//!   body number (the source rejects `bool` explicitly).
//! * Name lookup is case-sensitive and goes through the project-wide
//!   name → ID table: an unknown name fails with the verbatim source
//!   text, and a known but non-occultable name fails with the verbatim
//!   calculated-point text (never a backend call).
//! * `count` is the number of events per search; `count = 0` returns an
//!   empty list. Counts above [`MAX_COUNT`] (1000) or below zero fail
//!   upfront with the verbatim source `ValueError` texts (surfaced as
//!   [`KerykeionError::InvalidConfiguration`], the crate's mapping for
//!   source `ValueError`s).
//! * The scan resumes one day past each found maximum (source `+ 1.0`,
//!   not the eclipse family's `+ 10`).
//! * A backend failure aborts the whole search with the source template
//!   (`{Kind} occultation search failed at JD {jd:.5f}: {detail}. ...`);
//!   the search never returns silently truncated results. The `{detail}`
//!   tail is engine-specific and intentionally not reproduced verbatim. A
//!   backend that reports no further occultation (the source zero-`tret[0]`
//!   guard) ends the scan with the events found so far.
//! * The model carries the backend-resolved canonical body name (source
//!   `ephe.get_planet_name`); the domain owns that name table, so the
//!   name never depends on engine string conventions.
//! * The stateless factory methods become free functions over
//!   `&impl OccultationEphemeris` (there is no `OccultationFactory`
//!   struct); the source `ephemeris_session()` per-search context is
//!   backend-owned (the adapter resolves explicit per-call engine
//!   contexts, so the factory takes no session or path). The class
//!   docstring quick-start needs a live backend and has no doctest
//!   counterpart here.
//! * Latitude/longitude validation mirrors the shared
//!   [`crate::foundation::angles::validate_latitude`] / `validate_longitude_strict`
//!   range contracts, with values rendered through `python_float` so the
//!   messages reproduce the source texts exactly (the `sun_times`
//!   precedent: the shared validators predate it and print integral
//!   floats as `200`, where the source prints `200.0`).

use serde::{Deserialize, Serialize};

use crate::backend::{OccultationKind, OccultationService};
use crate::configuration::settings::BodyId;
use crate::foundation::error::{KerykeionError, Result};

mod search;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Backstop on events per search (source `_MAX_COUNT`).
///
/// Each event costs a single backend call, so this still allows centuries
/// of coverage; absurd requests are rejected upfront rather than left to
/// fail mid-scan or silently truncate.
pub const MAX_COUNT: u32 = 1_000;

// ---------------------------------------------------------------------------
// Source-faithful float rendering + coordinate validation
// ---------------------------------------------------------------------------

/// Reject a non-finite Julian Day before the scan (source
/// `predictive/utils.py::validate_julian_day`).
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source
/// text (the source raises `ValueError`).
fn validate_julian_day(julian_day: f64) -> Result<()> {
    crate::techniques::predictive::validate_julian_day(julian_day, "julian_day")
}

// ---------------------------------------------------------------------------
// Occultable bodies (source `_OCCULTABLE_BODY_NAMES` / `_OCCULTABLE_BODY_IDS`)
// ---------------------------------------------------------------------------

/// Physically occultable bodies as `(name, body number)` pairs
/// (source `_OCCULTABLE_BODY_NAMES` resolved through the project-wide
/// `STANDARD_PLANETS` map).
const OCCULTABLE_BODIES: [(&str, i32); 15] = [
    ("Sun", 0),
    ("Mercury", 2),
    ("Venus", 3),
    ("Mars", 4),
    ("Jupiter", 5),
    ("Saturn", 6),
    ("Uranus", 7),
    ("Neptune", 8),
    ("Pluto", 9),
    ("Chiron", 15),
    ("Pholus", 16),
    ("Ceres", 17),
    ("Pallas", 18),
    ("Juno", 19),
    ("Vesta", 20),
];

/// Occultable names in Python `sorted()` order, for the verbatim
/// `Valid names:` / `accepts:` / `accepts IDs for:` error tails.
const OCCULTABLE_NAMES_SORTED: [&str; 15] = [
    "Ceres", "Chiron", "Juno", "Jupiter", "Mars", "Mercury", "Neptune", "Pallas", "Pholus",
    "Pluto", "Saturn", "Sun", "Uranus", "Venus", "Vesta",
];

/// Comma-joined sorted occultable names, exactly as the source
/// `', '.join(sorted(_OCCULTABLE_BODY_NAMES))` renders it.
///
/// This is public for the CLI `call` dispatcher, which reports the same
/// not-occultable tail for integers outside the `i32` body-number range
/// (the source checks membership on an arbitrary-precision integer).
#[must_use]
pub fn occultable_names_list() -> String {
    OCCULTABLE_NAMES_SORTED.join(", ")
}

/// Body selector for an occultation search (source `planet_id:
/// Union[int, str]`).
///
/// A raw body number or a planet name. Any other input shape is a
/// Rust type error (the source raises `TypeError`); `bool` in
/// particular cannot arrive here (the source rejects it explicitly).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OccultedBody {
    /// Raw ephemeris body number (e.g. `3` for Venus).
    Id(i32),
    /// Planet name (e.g. `"Venus"`; case-sensitive, like the source).
    Name(String),
    /// An integer outside the native body-number range, retained for refusal.
    InvalidId(i64),
    /// A refused boundary type, represented by its diagnostic name only.
    InvalidType(String),
}

impl From<i32> for OccultedBody {
    fn from(id: i32) -> Self {
        OccultedBody::Id(id)
    }
}

impl From<&str> for OccultedBody {
    fn from(name: &str) -> Self {
        OccultedBody::Name(name.to_owned())
    }
}

/// Resolve an [`OccultedBody`] to a `(body number, canonical name)`
/// pair (source `_resolve_planet_id` plus the `get_planet_name` read).
///
/// String names resolve case-sensitively through the project-wide table,
/// then are restricted to the physically occultable bodies; raw IDs are
/// restricted the same way. No backend call happens here.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source
/// texts (the source raises `KerykeionException`).
pub fn resolve_occulted_body(target: &OccultedBody) -> Result<(i32, String)> {
    search::resolve(target)
}

/// Resolve a body against one captured public name/identifier table.
/// Raw identifiers retain the fixed physical-body restriction; named bodies
/// use the supplied table after validating the physical name.
///
/// # Errors
/// Returns the same unknown/calculated-body and type errors as
/// [`resolve_occulted_body`]. No backend lookup or calculation occurs.
pub fn resolve_occulted_body_with_planets(
    target: &OccultedBody,
    planets: &[(String, i32)],
) -> Result<(i32, String)> {
    search::resolve_using(target, &|name| {
        planets
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, id)| *id)
    })
}

/// Attach Kerykeion search context to an actual failed acquisition.
/// `jd` is UT; the original cause and its unprefixed diagnostic are retained.
pub fn search_failure(kind: &str, jd: f64, detail: &str, cause: KerykeionError) -> KerykeionError {
    KerykeionError::ApplicationWithCause {
        message: format!(
            "{kind} occultation search failed at JD {jd:.5}: {detail}. This usually means the search reached a date outside the available ephemeris range; use a julian_day/count combination covered by the installed ephemeris data."
        ),
        cause: Box::new(cause),
    }
}

// ---------------------------------------------------------------------------
// Output model (source `OccultationModel`, field order preserved)
// ---------------------------------------------------------------------------

/// Occultation type vocabulary.
///
/// Source: the `type` strings of `OccultationModel` (`"Total"`,
/// `"Annular"`, `"Partial"`, `"Unknown"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OccultationType {
    /// Total occultation.
    Total,
    /// Annular occultation.
    Annular,
    /// Partial occultation.
    Partial,
    /// The engine reported no recognised type bits.
    Unknown,
}

impl OccultationType {
    /// Source `type` string.
    pub fn as_str(self) -> &'static str {
        match self {
            OccultationType::Total => "Total",
            OccultationType::Annular => "Annular",
            OccultationType::Partial => "Partial",
            OccultationType::Unknown => "Unknown",
        }
    }

    /// Classify from a neutral search kind (source `_classify_occultation`
    /// order: total → annular → partial → unknown).
    pub fn classify(kind: OccultationKind) -> OccultationType {
        match kind {
            OccultationKind::Total => OccultationType::Total,
            OccultationKind::Annular => OccultationType::Annular,
            OccultationKind::Partial => OccultationType::Partial,
            OccultationKind::Other => OccultationType::Unknown,
        }
    }
}

/// Lunar occultation data (source `OccultationModel`, field order
/// preserved). Stored Julian Days reuse the shared non-strict float reader;
/// the three labels remain required free text. Factory calculations and their
/// date/body constraints are unchanged by stored-model admission.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Occultation {
    /// Name of the occulted body (e.g. `"Venus"`).
    pub planet_name: String,
    /// Human-readable occultation type (`"Total"`, `"Partial"`, ...).
    #[serde(rename = "type")]
    pub occultation_type: String,
    /// Julian Day of the moment of maximum occultation.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub maximum_jd: f64,
    /// ISO-8601 UTC datestamp of the maximum moment.
    pub datestamp: String,
}

// ---------------------------------------------------------------------------
// Count guard (source `_ensure_scannable`)
// ---------------------------------------------------------------------------

/// Reject absurd event counts upfront (source `_ensure_scannable`).
///
/// A caller never receives a silently truncated result and never waits on
/// a scan that cannot finish.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the verbatim source text
/// (the source raises `ValueError`).
pub fn ensure_scannable(count: i64) -> Result<usize> {
    search::ensure(count)
}

// ---------------------------------------------------------------------------
// ISO timestamp (source `predictive/utils.py::jd_to_iso_utc`)
// ---------------------------------------------------------------------------

/// Format a Julian Day (UT) as an ISO 8601 UTC string with seconds.
///
/// Proleptic Gregorian fields for every instant (the source decomposes with
/// `ephe.revjul` in `GREG_CAL`, never the Julian branch). Rounds to the
/// nearest second; an instant that rounds up to 24:00:00 rolls over to
/// 00:00:00 of the next calendar day rather than clamping. Negative (BCE)
/// years carry an extended-year sign; the suffix is always `Z`.
///
/// # Errors
/// Propagates the canonical calendar failure for nonfinite UT Julian days or
/// dates whose civil year exceeds native i32 capacity; no fallback is emitted.
fn jd_to_iso_utc(jd: f64) -> Result<String> {
    crate::techniques::predictive::jd_to_iso_utc(jd)
}

// ---------------------------------------------------------------------------
// Neutral ephemeris contract (backend-agnostic factory input)
// ---------------------------------------------------------------------------

/// One occultation scan hit: classification plus maximum instant.
///
/// Both search modes publish the same shape: the source model carries
/// only the maximum and the type in global and in local mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OccultationScanHit {
    /// Search classification.
    pub kind: OccultationKind,
    /// Julian Day (UT) of maximum occultation.
    pub time_maximum_jd: f64,
}

/// Neutral occultation-scan primitives behind [`search_global`] and
/// [`search_local`].
///
/// Returning `Ok(None)` means the backend reports no further occultation
/// (the source zero-`tret[0]` guard): the scan ends with the events found
/// so far. Returning `Err` aborts the whole search via the
/// `search_failure` message.
pub trait OccultationEphemeris {
    /// Resolve one declared body selector using the canonical public table.
    /// A caller may snapshot a documented mutable table at its boundary.
    fn resolve_body(&self, target: &OccultedBody) -> Result<(i32, String)> {
        resolve_occulted_body(target)
    }
    /// Canonical backend name, or a typed caller-supplied public provider name.
    fn body_name(&self, _body: BodyId, canonical: &str) -> Result<String> {
        Ok(canonical.into())
    }
    /// UTC model timestamp through the same captured public calendar.
    fn iso_utc(&self, jd: f64) -> Result<String> {
        jd_to_iso_utc(jd)
    }
    /// Acquisition errors gain search context; later result admission does not.
    fn wrap_search_error(&self) -> bool {
        true
    }
    /// Next occultation of `body` by the Moon anywhere on Earth at or
    /// after `julian_day` (UT).
    fn next_global(&self, julian_day: f64, body: BodyId) -> Result<Option<OccultationScanHit>>;

    /// Next occultation of `body` by the Moon visible from (`latitude`,
    /// `longitude`) at or after `julian_day` (UT).
    fn next_local(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<OccultationScanHit>>;
}

/// [`OccultationEphemeris`] over the neutral backend service.
///
/// Issues geocentric global searches and observer-based local searches
/// through [`OccultationService`].
pub struct BackendOccultations<'a, B: ?Sized> {
    /// Engine answering the lookups.
    pub backend: &'a B,
}

impl<'a, B: ?Sized> BackendOccultations<'a, B> {
    /// Build a provider over `backend`.
    pub fn new(backend: &'a B) -> BackendOccultations<'a, B> {
        BackendOccultations { backend }
    }
}

impl<B> OccultationEphemeris for BackendOccultations<'_, B>
where
    B: OccultationService,
{
    fn next_global(&self, julian_day: f64, body: BodyId) -> Result<Option<OccultationScanHit>> {
        Ok(self
            .backend
            .next_occultation_global(julian_day, body)?
            .map(|found| OccultationScanHit {
                kind: found.kind,
                time_maximum_jd: found.time_maximum_jd,
            }))
    }

    fn next_local(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<OccultationScanHit>> {
        Ok(self
            .backend
            .next_occultation_local(julian_day, body, latitude, longitude)?
            .map(|found| OccultationScanHit {
                kind: found.kind,
                time_maximum_jd: found.time_maximum_jd,
            }))
    }
}

// ---------------------------------------------------------------------------
// Factories (source `OccultationFactory::search_global` / `search_local`)
// ---------------------------------------------------------------------------

/// Find the next `count` global lunar occultations of `target`.
///
/// Source `OccultationFactory::search_global`: answers "when does an
/// occultation of this body happen *anywhere* on Earth?", ordered by date.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] for a non-finite start, a
/// negative or oversized `count`, an unknown or non-occultable target, or
/// a backend failure mid-search (most often a date outside the available
/// ephemeris range — the search never returns silently truncated
/// results); [`KerykeionError::InvalidCoordinates`] is unreachable here
/// (no observer involved).
pub fn search_global<E: OccultationEphemeris + ?Sized>(
    ephemeris: &E,
    julian_day: f64,
    target: &OccultedBody,
    count: i64,
) -> Result<Vec<Occultation>> {
    search::search(ephemeris, julian_day, target, count, None)
}

/// Find the next `count` lunar occultations of `target` visible from a
/// location.
///
/// Source `OccultationFactory::search_local`: answers "when is an
/// occultation of this body visible from *this* place on Earth?", ordered
/// by date. Validation runs upfront in source order (start JD, count,
/// latitude, longitude, body) before any backend call.
///
/// # Errors
///
/// Same as [`search_global`], plus [`KerykeionError::InvalidCoordinates`]
/// for an impossible latitude/longitude (e.g. an accidental lat/lng swap,
/// made easy by the longitude-first backend geopos convention).
pub fn search_local<E: OccultationEphemeris + ?Sized>(
    ephemeris: &E,
    julian_day: f64,
    target: &OccultedBody,
    latitude: f64,
    longitude: f64,
    count: i64,
) -> Result<Vec<Occultation>> {
    search::search(
        ephemeris,
        julian_day,
        target,
        count,
        Some((latitude, longitude)),
    )
}

/// Search with one deferred, typed application context after argument admission.
/// The context callback does not implement an algorithm; it owns only backend
/// setup and is called once even for an empty admitted count.
///
/// # Errors
/// Preserves the same validation, acquisition and calendar failures as
/// [`search_global`] and [`search_local`].
pub fn search_with_context<E: OccultationEphemeris + ?Sized>(
    provider: &E,
    julian_day: f64,
    target: &OccultedBody,
    count: i64,
    site: Option<(f64, f64)>,
    configure: &dyn Fn() -> Result<()>,
) -> Result<Vec<Occultation>> {
    search::search_with_context(provider, julian_day, target, count, site, configure)
}

// ---------------------------------------------------------------------------
// Unit tests (closed-form stub proofs; no backend)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::EngineId;

    /// Deterministic stub: scripted scan hits, so every factory rule is
    /// proven without an engine.
    struct Stub {
        hits: Vec<OccultationScanHit>,
        fail_at: Option<f64>,
    }

    impl OccultationEphemeris for Stub {
        fn next_global(
            &self,
            julian_day: f64,
            _body: BodyId,
        ) -> Result<Option<OccultationScanHit>> {
            if self.fail_at == Some(julian_day) {
                return Err(KerykeionError::BackendFailure("boom".to_owned()));
            }
            Ok(self
                .hits
                .iter()
                .find(|hit| hit.time_maximum_jd >= julian_day)
                .copied())
        }

        fn next_local(
            &self,
            julian_day: f64,
            body: BodyId,
            _latitude: f64,
            _longitude: f64,
        ) -> Result<Option<OccultationScanHit>> {
            self.next_global(julian_day, body)
        }
    }

    fn stub() -> Stub {
        Stub {
            hits: vec![
                OccultationScanHit {
                    kind: OccultationKind::Total,
                    time_maximum_jd: 2_460_408.179_287_7,
                },
                OccultationScanHit {
                    kind: OccultationKind::Partial,
                    time_maximum_jd: 2_460_435.5,
                },
            ],
            fail_at: None,
        }
    }

    #[test]
    fn checked_timestamp_failure_propagates_from_scan_hit() {
        let mut provider = stub();
        provider.hits[0].time_maximum_jd = f64::MAX;
        assert!(search_global(&provider, 2451544.5, &OccultedBody::Id(2), 1).is_err());
        provider.hits[0].time_maximum_jd = 2451545.0;
        let result = search_global(&provider, 2451544.5, &OccultedBody::Id(2), 1).unwrap();
        assert_eq!(result[0].datestamp, "2000-01-01T12:00:00Z");
    }

    #[test]
    fn sorted_names_match_table() {
        let mut names: Vec<&str> = OCCULTABLE_BODIES.iter().map(|(name, _)| *name).collect();
        names.sort_unstable();
        assert_eq!(names, OCCULTABLE_NAMES_SORTED);
        assert_eq!(
            occultable_names_list(),
            "Ceres, Chiron, Juno, Jupiter, Mars, Mercury, Neptune, Pallas, Pholus, Pluto, Saturn, Sun, Uranus, Venus, Vesta"
        );
    }

    #[test]
    fn resolve_names_and_ids() {
        assert_eq!(
            resolve_occulted_body(&OccultedBody::Name("Venus".to_owned())).unwrap(),
            (3, "Venus".to_owned())
        );
        assert_eq!(
            resolve_occulted_body(&OccultedBody::Id(3)).unwrap(),
            (3, "Venus".to_owned())
        );
        assert_eq!(
            resolve_occulted_body(&OccultedBody::Name("Sun".to_owned())).unwrap(),
            (0, "Sun".to_owned())
        );
        // Case-sensitive: lowercase is unknown, like the source.
        let err = resolve_occulted_body(&OccultedBody::Name("venus".to_owned())).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Unknown planet name for occultation search: 'venus'. Valid names: Ceres, Chiron, Juno, Jupiter, Mars, Mercury, Neptune, Pallas, Pholus, Pluto, Saturn, Sun, Uranus, Venus, Vesta."
        );
    }

    #[test]
    fn resolve_rejects_calculated_points() {
        // Known project-wide names that are not physically occultable.
        for name in ["Moon", "Mean_Lilith", "True_North_Lunar_Node", "Earth"] {
            let err = resolve_occulted_body(&OccultedBody::Name(name.to_owned())).unwrap_err();
            assert_eq!(
                err.to_string(),
                format!(
                    "'{name}' is not a physically occultable body (it is a calculated point). Occultation search accepts: {}.",
                    occultable_names_list(),
                ),
                "{name}"
            );
        }
        let err = resolve_occulted_body(&OccultedBody::Id(1)).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!(
                "Swiss Ephemeris body ID 1 is not a physically occultable body. Occultation search accepts IDs for: {}.",
                occultable_names_list(),
            )
        );
        let err = resolve_occulted_body(&OccultedBody::Id(40)).unwrap_err();
        assert!(err.to_string().starts_with("Swiss Ephemeris body ID 40"));
    }

    #[test]
    fn count_guard_texts() {
        assert_eq!(
            search_global(&stub(), 2_460_000.0, &OccultedBody::Id(3), -1)
                .unwrap_err()
                .to_string(),
            "count must be non-negative"
        );
        assert_eq!(
            search_global(&stub(), 2_460_000.0, &OccultedBody::Id(3), 1_001)
                .unwrap_err()
                .to_string(),
            "count too large (> 1000 events per search). Request fewer events per search."
        );
        assert!(
            search_global(&stub(), 2_460_000.0, &OccultedBody::Id(3), 0)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn julian_day_and_coordinate_guards() {
        assert_eq!(
            search_global(&stub(), f64::NAN, &OccultedBody::Id(3), 1)
                .unwrap_err()
                .to_string(),
            "julian_day must be a finite number"
        );
        assert_eq!(
            search_local(&stub(), 2_460_000.0, &OccultedBody::Id(3), 139.69, 12.5, 1)
                .unwrap_err()
                .to_string(),
            "Latitude 139.69 is out of range; it must be between -90 and 90 degrees."
        );
        assert_eq!(
            search_local(&stub(), 2_460_000.0, &OccultedBody::Id(3), 41.9, 200.0, 1)
                .unwrap_err()
                .to_string(),
            "Longitude 200 is out of range; it must be between -180 and 180 degrees."
        );
    }

    #[test]
    fn global_scan_shape_and_resume() {
        let found = search_global(&stub(), 2_460_000.0, &OccultedBody::Id(3), 5).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].planet_name, "Venus");
        assert_eq!(found[0].occultation_type, "Total");
        assert_eq!(found[1].occultation_type, "Partial");
        assert!(found[0].maximum_jd < found[1].maximum_jd);
        assert!(found[0].datestamp.contains('T') && found[0].datestamp.ends_with('Z'));

        // Opening past the first event skips it (one-day resume).
        let found = search_global(&stub(), 2_460_409.5, &OccultedBody::Id(3), 5).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].occultation_type, "Partial");
    }

    #[test]
    fn classify_matrix() {
        assert_eq!(
            OccultationType::classify(OccultationKind::Total).as_str(),
            "Total"
        );
        assert_eq!(
            OccultationType::classify(OccultationKind::Annular).as_str(),
            "Annular"
        );
        assert_eq!(
            OccultationType::classify(OccultationKind::Partial).as_str(),
            "Partial"
        );
        assert_eq!(
            OccultationType::classify(OccultationKind::Other).as_str(),
            "Unknown"
        );
    }

    #[test]
    fn mid_scan_failure_aborts() {
        let failing = Stub {
            hits: stub().hits,
            fail_at: Some(2_460_000.0),
        };
        let err = search_global(&failing, 2_460_000.0, &OccultedBody::Id(3), 2).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Global occultation search failed at JD 2460000.00000: Ephemeris backend failure: boom. This usually means the search reached a date outside the available ephemeris range; use a julian_day/count combination covered by the installed ephemeris data."
        );
    }

    #[test]
    fn no_further_occultation_ends_scan() {
        let empty = Stub {
            hits: Vec::new(),
            fail_at: None,
        };
        assert!(
            search_global(&empty, 2_460_000.0, &OccultedBody::Id(3), 3)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn zero_jd_guard() {
        let zero = Stub {
            hits: vec![OccultationScanHit {
                kind: OccultationKind::Total,
                time_maximum_jd: 0.0,
            }],
            fail_at: None,
        };
        assert!(
            search_global(&zero, 2_460_000.0, &OccultedBody::Id(3), 3)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn serialization_round_trip() {
        let found = search_global(
            &stub(),
            2_460_000.0,
            &OccultedBody::Name("Venus".to_owned()),
            1,
        )
        .unwrap();
        let value = serde_json::to_value(&found[0]).unwrap();
        assert_eq!(
            value.get("type").unwrap().as_str().unwrap(),
            found[0].occultation_type
        );
        let back: Occultation = serde_json::from_value(value).unwrap();
        assert_eq!(back, found[0]);
        // Field order preserved: planet_name, type, maximum_jd, datestamp.
        let text = serde_json::to_string(&found[0]).unwrap();
        let pos = |key: &str| text.find(key).unwrap();
        assert!(pos("planet_name") < pos("\"type\""));
        assert!(pos("\"type\"") < pos("maximum_jd"));
        assert!(pos("maximum_jd") < pos("datestamp"));
    }

    #[test]
    fn engine_id_is_swiss() {
        // The neutral service reports its engine; the domain never touches
        // engine types, but the contract is engine-labelled.
        assert_eq!(EngineId::Swiss.as_str(), "swiss");
    }
}

#[cfg(test)]
mod stored_model_admission {
    use super::Occultation;
    use serde_json::{Value, json};

    #[test]
    fn stored_occultation_admits_declared_float_and_keeps_free_labels() {
        for (raw, expected) in [
            (json!(" 1_2.5 "), 12.5_f64),
            (json!(true), 1.0),
            (json!(false), 0.0),
            (json!("-0.25"), -0.25),
            (json!("1e2"), 100.0),
        ] {
            let document = json!({
                "planet_name":" unlisted body ", "type":"free event",
                "maximum_jd":raw, "datestamp":"owned stamp"
            });
            let event: Occultation = serde_json::from_value(document).unwrap();
            assert_eq!(event.maximum_jd, expected);
            assert_eq!(event.planet_name, " unlisted body ");
            assert_eq!(event.occultation_type, "free event");
            assert_eq!(event.datestamp, "owned stamp");
            let canonical = serde_json::to_value(&event).unwrap();
            assert_eq!(canonical["maximum_jd"], json!(expected));
            assert_eq!(
                serde_json::from_value::<Occultation>(canonical).unwrap(),
                event
            );
        }
    }

    #[test]
    fn stored_occultation_keeps_required_null_and_shape_boundaries() {
        let document = json!({"planet_name":"", "type":"", "maximum_jd":0.0, "datestamp":""});
        let event: Occultation = serde_json::from_value(document.clone()).unwrap();
        assert!(
            event.planet_name.is_empty()
                && event.occultation_type.is_empty()
                && event.datestamp.is_empty()
        );
        for field in ["planet_name", "type", "maximum_jd", "datestamp"] {
            let mut missing = document.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<Occultation>(missing)
                    .unwrap_err()
                    .to_string()
                    .contains(field)
            );
            let mut null = document.clone();
            null[field] = Value::Null;
            assert!(serde_json::from_value::<Occultation>(null).is_err());
        }
        for (field, invalid) in [
            ("maximum_jd", json!("bad number")),
            ("maximum_jd", json!("1e")),
            ("maximum_jd", json!([])),
            ("maximum_jd", json!({})),
            ("planet_name", json!(true)),
            ("type", json!(1)),
            ("datestamp", json!([])),
        ] {
            let mut invalid_document = document.clone();
            invalid_document[field] = invalid;
            assert!(serde_json::from_value::<Occultation>(invalid_document).is_err());
        }
    }

    #[test]
    fn stored_occultation_lists_retain_order_duplicates_and_numeric_output() {
        let first = json!({"planet_name":"owned body", "type":"first event", "maximum_jd":"1.25", "datestamp":"owned stamp"});
        let second = json!({"planet_name":"another body", "type":"second event", "maximum_jd":false, "datestamp":""});
        let events: Vec<Occultation> =
            serde_json::from_value(json!([first.clone(), second, first])).unwrap();
        assert_eq!(events.len(), 3);
        assert_eq!(events[0], events[2]);
        assert_eq!(events[1].planet_name, "another body");
        let canonical = serde_json::to_value(&events).unwrap();
        assert_eq!(canonical[0]["maximum_jd"], json!(1.25));
        assert_eq!(canonical[1]["maximum_jd"], json!(0.0));
        assert_eq!(
            serde_json::from_value::<Vec<Occultation>>(canonical).unwrap(),
            events
        );
        assert!(
            serde_json::from_value::<Vec<Occultation>>(json!([]))
                .unwrap()
                .is_empty()
        );
        assert!(serde_json::from_value::<Vec<Occultation>>(Value::Null).is_err());
    }
}
