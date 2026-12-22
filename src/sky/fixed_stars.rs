//! Fixed-star metadata, canonical catalog lookup and conjunction discovery.
//!
//! Catalog metadata is independent of the positional backend. Discovery uses
//! ecliptic positions in the chart frame, requests equatorial declination only
//! for conjunctions, and uses catalog magnitudes. The shared typed scan serves
//! Rust and Python callers without a host-object policy layer.

use std::collections::HashSet;

use log::{debug, warn};
use serde::{Deserialize, Serialize};

use crate::backend::{EngineId, EphemerisSource, PositionRequest, StarService};
use crate::configuration::settings::BodyId;
use crate::foundation::angles::{planet_house, point_from_degree};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::{ChartPoint, Subject};
use crate::foundation::points::{AstrologicalPoint, PointType};

/// Shared catalog text and short-circuit search over neutral object services.
pub mod catalog_projection;

// ---------------------------------------------------------------------------
// Catalog metadata
// ---------------------------------------------------------------------------

/// Metadata for a single fixed-star catalog entry.
///
/// Mirrors `FixedStarMetadataModel`: the IAU canonical name, the
/// URL-safe slug (spaces/hyphens become underscores, case preserved), the
/// Hipparcos number, the Bayer/Flamsteed nomenclature, the visual magnitude
/// and the full IAU constellation name derived from the nomenclature
/// suffix. Entries are plain data: callers obtain slices from the active
/// backend's catalog service, never from a vendored table.
///
/// Stored integer/float fields reuse schema-directed scalar admission. Integer
/// metadata retains the checked signed i64 domain; optional null/default and
/// unnormalized text remain declaration-owned. Catalog producers keep their
/// existing i32 identifier inputs and widen them only when storing metadata.
///
/// Subscript access on the source model (`entry["name"]` via
/// `SubscriptableBaseModel`) has no typed equivalent: use field access
/// (same disposition as the aspect and ACG models).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FixedStarMetadata {
    /// IAU canonical name (e.g. `"Vindemiatrix"`, `"Deneb Algedi"`).
    pub name: String,
    /// URL/identifier-safe slug (spaces become underscores).
    pub slug: String,
    /// Hipparcos catalog number, when catalogued.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub hip_number: Option<i64>,
    /// Bayer/Flamsteed nomenclature (e.g. `"alLeo"`, `"epVir"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nomenclature: Option<String>,
    /// Visual magnitude (lower = brighter).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub magnitude: Option<f64>,
    /// Full IAU constellation name (e.g. `"Eridanus"`), derived from the
    /// nomenclature suffix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constellation: Option<String>,
}

impl FixedStarMetadata {
    /// Build an entry, deriving `slug` and `constellation` with the source
    /// rules ([`star_slug`], [`constellation_from_nomenclature`]).
    pub fn new(
        name: &str,
        hip_number: Option<i32>,
        nomenclature: Option<&str>,
        magnitude: Option<f64>,
    ) -> Self {
        Self::with_constellations(
            name,
            hip_number,
            nomenclature,
            magnitude,
            &CONSTELLATION_NAMES,
        )
    }

    /// Build neutral metadata with a public constellation table captured at entry.
    /// The table affects descriptive metadata only, never a positional engine.
    pub fn with_constellations(
        name: &str,
        hip_number: Option<i32>,
        nomenclature: Option<&str>,
        magnitude: Option<f64>,
        constellations: &[(&str, &str)],
    ) -> Self {
        catalog_projection::project_metadata(
            name,
            &hip_number,
            &nomenclature,
            &magnitude,
            |name| Ok::<_, std::convert::Infallible>(star_slug(name)),
            |nomenclature| {
                Ok(nomenclature.and_then(|value| constellation_with_table(value, constellations)))
            },
            |name, slug, hip, nomenclature, magnitude, constellation| {
                Ok(Self {
                    name: name.to_owned(),
                    slug,
                    hip_number: hip.map(i64::from),
                    nomenclature: nomenclature.map(str::to_owned),
                    magnitude: *magnitude,
                    constellation,
                })
            },
        )
        .unwrap()
    }
}

/// IAU three-letter constellation abbreviations mapped to full names.
///
/// Ported verbatim from `CONSTELLATION_NAMES`: the Bayer/Flamsteed
/// nomenclature always ends with one of these abbreviations (`"alLeo"` →
/// Leo), so the constellation is factual catalog data derived once here.
pub const CONSTELLATION_NAMES: [(&str, &str); 88] = [
    ("And", "Andromeda"),
    ("Ant", "Antlia"),
    ("Aps", "Apus"),
    ("Aqr", "Aquarius"),
    ("Aql", "Aquila"),
    ("Ara", "Ara"),
    ("Ari", "Aries"),
    ("Aur", "Auriga"),
    ("Boo", "Boötes"),
    ("Cae", "Caelum"),
    ("Cam", "Camelopardalis"),
    ("Cnc", "Cancer"),
    ("CVn", "Canes Venatici"),
    ("CMa", "Canis Major"),
    ("CMi", "Canis Minor"),
    ("Cap", "Capricornus"),
    ("Car", "Carina"),
    ("Cas", "Cassiopeia"),
    ("Cen", "Centaurus"),
    ("Cep", "Cepheus"),
    ("Cet", "Cetus"),
    ("Cha", "Chamaeleon"),
    ("Cir", "Circinus"),
    ("Col", "Columba"),
    ("Com", "Coma Berenices"),
    ("CrA", "Corona Australis"),
    ("CrB", "Corona Borealis"),
    ("Crv", "Corvus"),
    ("Crt", "Crater"),
    ("Cru", "Crux"),
    ("Cyg", "Cygnus"),
    ("Del", "Delphinus"),
    ("Dor", "Dorado"),
    ("Dra", "Draco"),
    ("Equ", "Equuleus"),
    ("Eri", "Eridanus"),
    ("For", "Fornax"),
    ("Gem", "Gemini"),
    ("Gru", "Grus"),
    ("Her", "Hercules"),
    ("Hor", "Horologium"),
    ("Hya", "Hydra"),
    ("Hyi", "Hydrus"),
    ("Ind", "Indus"),
    ("Lac", "Lacerta"),
    ("Leo", "Leo"),
    ("LMi", "Leo Minor"),
    ("Lep", "Lepus"),
    ("Lib", "Libra"),
    ("Lup", "Lupus"),
    ("Lyn", "Lynx"),
    ("Lyr", "Lyra"),
    ("Men", "Mensa"),
    ("Mic", "Microscopium"),
    ("Mon", "Monoceros"),
    ("Mus", "Musca"),
    ("Nor", "Norma"),
    ("Oct", "Octans"),
    ("Oph", "Ophiuchus"),
    ("Ori", "Orion"),
    ("Pav", "Pavo"),
    ("Peg", "Pegasus"),
    ("Per", "Perseus"),
    ("Phe", "Phoenix"),
    ("Pic", "Pictor"),
    ("Psc", "Pisces"),
    ("PsA", "Piscis Austrinus"),
    ("Pup", "Puppis"),
    ("Pyx", "Pyxis"),
    ("Ret", "Reticulum"),
    ("Sge", "Sagitta"),
    ("Sgr", "Sagittarius"),
    ("Sco", "Scorpius"),
    ("Scl", "Sculptor"),
    ("Sct", "Scutum"),
    ("Ser", "Serpens"),
    ("Sex", "Sextans"),
    ("Tau", "Taurus"),
    ("Tel", "Telescopium"),
    ("Tri", "Triangulum"),
    ("TrA", "Triangulum Australe"),
    ("Tuc", "Tucana"),
    ("UMa", "Ursa Major"),
    ("UMi", "Ursa Minor"),
    ("Vel", "Vela"),
    ("Vir", "Virgo"),
    ("Vol", "Volans"),
    ("Vul", "Vulpecula"),
];

/// Full constellation name from a Bayer/Flamsteed designation, or `None`.
///
/// Handles multiple-star component suffixes too (`"th01OriA"` → Orion).
/// Entries whose nomenclature merely echoes the proper name (e.g.
/// `"Bharani"`) legitimately resolve to `None`. Mirrors
/// `_constellation_from_nomenclature`, including the case-insensitive
/// fallback for mixed-case abbreviations.
/// Character length and suffix slices accept arbitrary UTF-8 text without
/// byte-boundary panics. This immutable entry uses the built-in IAU names;
/// live callers use the same policy with their current lookup services.
///
/// ```
/// assert_eq!(kerykeion_core::sky::fixed_stars::constellation_from_nomenclature("😀alLeo"), Some("Leo".into()));
/// assert_eq!(kerykeion_core::sky::fixed_stars::constellation_from_nomenclature("a😀"), None);
/// ```
pub fn constellation_from_nomenclature(nomenclature: &str) -> Option<String> {
    constellation_with_table(nomenclature, &CONSTELLATION_NAMES)
}

fn constellation_with_table(nomenclature: &str, names: &[(&str, &str)]) -> Option<String> {
    catalog_projection::constellation(
        &nomenclature.to_owned(),
        |value| Ok::<_, std::convert::Infallible>(!value.is_empty()),
        |value| Ok(value.chars().count() < 4),
        |value, start, stop| Ok(catalog_projection::character_slice(value, start, stop)),
        |value| {
            Ok(value.chars().last().is_some_and(char::is_uppercase) && value.chars().count() >= 5)
        },
        |suffix| {
            Ok(names
                .iter()
                .find(|(abbr, _)| *abbr == suffix)
                .or_else(|| {
                    names
                        .iter()
                        .find(|(abbr, _)| abbr.eq_ignore_ascii_case(suffix))
                })
                .map(|(_, full)| (*full).to_owned()))
        },
        |found| Ok(found.as_ref().is_some_and(|v| !v.is_empty())),
    )
    .unwrap()
    .flatten()
}

/// Canonical slug for a fixed-star name: stripped, spaces/hyphens become
/// underscores, case preserved. Mirrors `star_slug` (lowercase the result
/// for case-insensitive lookups).
/// Trims Unicode whitespace and the four additional C0 separators recognized
/// by the string strip primitive. No catalog, position or case conversion is
/// involved.
///
/// ```
/// assert_eq!(kerykeion_core::sky::fixed_stars::star_slug("\u{1c}Deneb-Algedi\u{1f}"), "Deneb_Algedi");
/// ```
pub fn star_slug(name: &str) -> String {
    catalog_projection::slug(
        &name.to_owned(),
        |value| {
            Ok::<_, std::convert::Infallible>(
                value
                    .trim_matches(|c: char| c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}'))
                    .to_owned(),
            )
        },
        |value, from, to| Ok(value.replace(from, to)),
    )
    .unwrap()
}

/// Normalize a star name for lookup: slugified and lowercased.
fn lookup_key(name: &str) -> String {
    star_slug(name).to_ascii_lowercase()
}

/// Look up a catalog entry by IAU name or slug: case-insensitive and
/// `-`/`_`/`space-insensitive for the query. Stored slugs are only lowercased,
/// preserving caller-supplied spaces and separators. Uses Unicode lowercase,
/// not casefolding, with first-match and borrowed-result identity preserved.
/// Rust's Unicode tables govern this typed string primitive; differences from
/// another interpreter's Unicode version require separate compatibility proof.
pub fn find_star<'a>(
    catalog: &'a [FixedStarMetadata],
    name: &str,
) -> Option<&'a FixedStarMetadata> {
    find_star_index(catalog, name).map(|index| &catalog[index])
}

/// Return the first matching catalog row without copying its public metadata.
/// Normalization, Unicode lowercase and ordering match [`find_star`].
pub fn find_star_index(catalog: &[FixedStarMetadata], name: &str) -> Option<usize> {
    let target = star_slug(name).to_lowercase();
    let lowered_name = name.to_lowercase();
    catalog_projection::find_first(
        catalog
            .iter()
            .enumerate()
            .map(Ok::<_, std::convert::Infallible>),
        |(_, entry)| Ok(entry.slug.to_lowercase() == target),
        |(_, entry)| Ok(entry.name.to_lowercase() == lowered_name),
    )
    .unwrap()
    .map(|(index, _)| index)
}

/// Test a normalized query against raw lowercased stored slug/name sets.
/// Implements `FixedStarCatalog.is_known_name` without the process-wide
/// lookup cache; callers holding a hot loop should precompute
/// [`catalog_lookup_sets`]). This uncached convenience entry builds both
/// raw lowercased sets before applying the shared slug/name short circuit.
/// Rust's Unicode tables govern typed lower; wider version parity is unproved.
pub fn is_known_star_name(catalog: &[FixedStarMetadata], name: &str) -> bool {
    is_known_star_name_with_lookup(&catalog_lookup_sets(catalog), name)
}

/// Query precomputed immutable slug/name membership sets with the catalog rules.
/// The sets come from [`catalog_lookup_sets`]; no positional backend is acquired.
pub fn is_known_star_name_with_lookup(
    lookup: &(HashSet<String>, HashSet<String>),
    name: &str,
) -> bool {
    let (slugs, names) = lookup;
    catalog_projection::known_name(
        name,
        |name| Ok::<_, std::convert::Infallible>(slugs.contains(&star_slug(name).to_lowercase())),
        |name| Ok(names.contains(&name.to_lowercase())),
    )
    .unwrap()
}

/// Every slug identifier available in `catalog`. Mirrors
/// `FixedStarCatalog.known_slugs`.
pub fn known_star_slugs(catalog: &[FixedStarMetadata]) -> HashSet<String> {
    catalog.iter().map(|entry| entry.slug.clone()).collect()
}

// ---------------------------------------------------------------------------
// Discovery
// ---------------------------------------------------------------------------

/// Source label for a discovered star, shared with the subject fixed-star
/// channel. This is the engine label (for example, `"LEB"`). It does not trace
/// the individual call.
fn discovery_source_label(engine: EngineId, source: EphemerisSource) -> String {
    match (engine, source) {
        (EngineId::Swiss, EphemerisSource::Analytical) => "Moshier".to_owned(),
        (EngineId::Swiss, EphemerisSource::SwissFiles) => "Swiss".to_owned(),
        (EngineId::Swiss, EphemerisSource::Jpl) => "JPL".to_owned(),
        (EngineId::Swiss, _) => "Swiss".to_owned(),
        (EngineId::LibEphemeris, EphemerisSource::Leb) => "LEB".to_owned(),
        (EngineId::LibEphemeris, EphemerisSource::Spk) => "SPK".to_owned(),
        (EngineId::LibEphemeris, _) => "LibEphemeris".to_owned(),
        (EngineId::External(label), _) => label.to_owned(),
    }
}

/// Calculated active-point positions for the conjunction scan.
///
/// Mirrors `_collect_planet_positions`: every active point that resolved to
/// a calculated position contributes its canonical name and `abs_pos`.
fn collect_planet_positions<M>(subject: &Subject<M>) -> Vec<(String, f64)> {
    subject
        .active_points
        .iter()
        .filter_map(|point| {
            subject
                .point(*point)
                .map(|chart| (point.as_str().to_owned(), chart.abs_pos))
        })
        .collect()
}

/// Nearest conjunct point within `orb` of `star_deg`, or `None`.
///
/// Shortest-arc separation (`diff > 180` wraps to `360 - diff`); ties keep
/// the first point in chart order. Mirrors `_nearest_conjunction`.
fn nearest_conjunction(
    star_deg: f64,
    planet_positions: &[(String, f64)],
    orb: f64,
) -> Option<(String, f64)> {
    let mut nearest: Option<(String, f64)> = None;
    for (point_name, planet_pos) in planet_positions {
        let mut diff = (star_deg - planet_pos).abs();
        if diff > 180.0 {
            diff = 360.0 - diff;
        }
        if diff <= orb && nearest.as_ref().is_none_or(|best| diff < best.1) {
            nearest = Some((point_name.clone(), diff));
        }
    }
    nearest
}

/// A typed ecliptic star sample, with optional actual producer provenance.
/// Angles are degrees, speed is degrees/day; absent optional values stay absent.
#[derive(Debug, Clone)]
pub struct DiscoveryPosition {
    /// Ecliptic longitude in the chart's zodiac frame, degrees.
    pub longitude: f64,
    /// Ecliptic latitude, when supplied by the backend.
    pub latitude: Option<f64>,
    /// Daily longitude speed, defaulting to zero for a short callback result.
    pub speed: f64,
    /// Actual trace label, never inferred from requested or returned flags.
    pub source: Option<String>,
}

/// Typed backend operations needed by the conjunction scan.
/// Configuration is captured by the adapter once; no host value crosses Core.
pub trait DiscoveryProvider {
    /// Acquire one ecliptic sample in the subject's current zodiac frame.
    fn ecliptic(&mut self, name: &str) -> Result<DiscoveryPosition>;
    /// Acquire physical equatorial declination only for a surviving conjunction.
    fn declination(&mut self, name: &str) -> Result<Option<f64>>;
    /// Finish the per-star acquisition, including skipped or failed reads.
    /// Providers with scoped provenance can replace the provisional source
    /// after both position reads. Other providers retain the sample's source.
    fn finish_star(&mut self, source: Option<String>) -> Result<Option<String>> {
        Ok(source)
    }
    /// Whether the failure belongs to the per-star recoverable error boundary.
    fn recoverable(&self, _error: &KerykeionError) -> bool {
        true
    }
}

/// Completed discovery values and application diagnostics.
#[derive(Debug, Default)]
pub struct DiscoveryResult {
    /// Brightest-first points, with stable catalog ordering for equal magnitudes.
    pub points: Vec<ChartPoint>,
    /// Per-star debug messages in encounter order.
    pub skipped: Vec<String>,
    /// Number of distinct catalog names attempted.
    pub scanned: usize,
    /// Number of attempts rejected by the per-star handler.
    pub unresolved: usize,
}

/// Validate the public orb and optional subject instant before empty fast paths.
/// A missing or nonfinite date is never converted into an empty search result.
///
/// # Errors
/// Returns the Kerykeion application error and, for nonfinite dates, the
/// original finite-day validation cause.
pub fn discovery_day(day: Option<f64>, orb: f64) -> Result<f64> {
    if !orb.is_finite() || orb < 0.0 {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "orb must be a finite number >= 0, got {orb}"
        )));
    }
    let day = day.ok_or_else(|| KerykeionError::ApplicationError(
        "Subject is missing Julian Day — cannot search fixed stars (composite subjects are not supported here).".into()
    ))?;
    if !day.is_finite() {
        return Err(KerykeionError::ApplicationWithCause {
            message: format!("Subject Julian Day must be a finite number, got {day}."),
            cause: Box::new(KerykeionError::InvalidConfiguration(
                "julian_day must be a finite number".into(),
            )),
        });
    }
    Ok(day)
}

/// Typed chart inputs consumed by discovery, independent of unused natal fields.
#[derive(Debug, Clone)]
pub struct DiscoveryChart {
    /// Active calculated point names and longitudes in public encounter order.
    pub points: Vec<(String, f64)>,
    /// Ordered house cusp longitudes, degrees.
    pub cusps: Option<[f64; 12]>,
}
impl DiscoveryChart {
    /// Borrow only the chart fields used by the star conjunction scan.
    pub fn from_subject<M>(subject: &Subject<M>) -> Self {
        Self {
            points: collect_planet_positions(subject),
            cusps: Some(subject.cusp_longitudes()),
        }
    }
}

/// Run the shared conjunction algorithm with typed positions and catalog values.
/// Calls the equatorial service only after the nearest-point test succeeds.
/// Catalog names are deduplicated by exact name; ties retain encounter order.
///
/// # Errors
/// Rejects an invalid orb and propagates backend errors outside the provider's
/// recoverable boundary. Recoverable per-star failures become debug messages.
pub fn discover<M, P: DiscoveryProvider + ?Sized>(
    subject: &Subject<M>,
    catalog: &[FixedStarMetadata],
    provider: &mut P,
    orb: f64,
) -> Result<DiscoveryResult> {
    discover_chart(
        &DiscoveryChart::from_subject(subject),
        catalog,
        provider,
        orb,
    )
}

/// Scan typed chart operands through the same conjunction kernel.
///
/// # Errors
/// Invalid orbs and nonrecoverable provider failures propagate unchanged.
pub fn discover_chart<P: DiscoveryProvider + ?Sized>(
    chart: &DiscoveryChart,
    catalog: &[FixedStarMetadata],
    provider: &mut P,
    orb: f64,
) -> Result<DiscoveryResult> {
    if !orb.is_finite() || orb < 0.0 {
        return discovery_day(Some(0.0), orb).map(|_| DiscoveryResult::default());
    }
    let positions = &chart.points;
    if positions.is_empty() || catalog.is_empty() {
        return Ok(DiscoveryResult::default());
    }
    let cusps = &chart.cusps;
    let mut output = DiscoveryResult::default();
    let mut seen = HashSet::new();
    for entry in catalog {
        if !seen.insert(entry.name.as_str()) {
            continue;
        }
        output.scanned += 1;
        let mut source = None;
        let attempt = (|| {
            let sample = provider.ecliptic(&entry.name)?;
            source = sample.source;
            let Some((near, distance)) = nearest_conjunction(sample.longitude, positions, orb)
            else {
                return Ok(None);
            };
            let declination = provider.declination(&entry.name)?;
            let mut point =
                point_from_degree(sample.longitude, &entry.name, PointType::AstrologicalPoint)?;
            point.speed = Some(sample.speed);
            point.declination = declination;
            point.magnitude = entry.magnitude;
            if let Some(cusps) = cusps {
                point.house = Some(planet_house(sample.longitude, cusps)?);
            }
            point.retrograde = Some(false);
            point.near_point = Some(near);
            point.orb = Some(distance);
            point.aspect = Some("conjunction".into());
            point.longitude = Some(sample.longitude);
            point.latitude = sample.latitude;
            point.degree = Some(point.position);
            Ok(Some(point))
        })();
        let finished = provider.finish_star(source);
        let attempt = finished.and_then(|source| {
            attempt.map(|point| {
                point.map(|mut point| {
                    if let Some(source) = source {
                        point.precision_class = Some(
                            crate::backend::diagnostics::precision_class_for_source_label(&source)
                                .into(),
                        );
                        point.source = Some(source);
                    }
                    point
                })
            })
        });
        match attempt {
            Ok(Some(point)) => output.points.push(point),
            Ok(None) => {}
            Err(error) if provider.recoverable(&error) => {
                output.unresolved += 1;
                output
                    .skipped
                    .push(format!("Skipping star {}: {error}", entry.name));
            }
            Err(error) => return Err(error),
        }
    }
    output.points.sort_by(|a, b| {
        a.magnitude
            .unwrap_or(99.0)
            .partial_cmp(&b.magnitude.unwrap_or(99.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(output)
}

static SWISS_WARNING_EMITTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Select the Kerykeion catalog warning, once per process for partial failures.
/// Complete inability to resolve the catalog warns on every call. This is
/// application state, independent of Python's warning filters or registries.
pub fn swiss_discovery_warning(
    result: &DiscoveryResult,
    data_path: Option<&str>,
) -> Option<String> {
    use std::sync::atomic::Ordering;
    if result.unresolved == 0 {
        return None;
    }
    let previous = SWISS_WARNING_EMITTED.swap(true, Ordering::Relaxed);
    if result.unresolved != result.scanned && previous {
        return None;
    }
    let share = result.unresolved as f64 / result.scanned as f64 * 100.0;
    Some(format!(
        "FixedStarDiscoveryFactory could not resolve {} of {} catalog stars ({share:.0}%) on the swisseph backend; the returned list is incomplete. Most catalog names are Bayer abbreviations that swisseph does not address, and the catalog file 'sefstars.txt' is not bundled with kerykeion due to licensing. Download it from https://github.com/aloistr/swisseph/tree/master/ephe and place it in KERYKEION_EPHE_PATH ({}). Alternatively use KERYKEION_BACKEND=libephemeris (ships its own catalog).",
        result.unresolved,
        result.scanned,
        data_path
            .filter(|path| !path.is_empty())
            .unwrap_or("<unset>")
    ))
}

/// Find stars through an existing typed backend using the shared scan.
/// The backend's bundled star service may acquire a combined sample; this
/// adapter retains it for the later declination read without recalculation.
///
/// # Errors
/// Invalid dates/orbs fail before scanning. Per-star service failures are
/// logged and skipped; successful values retain their catalog magnitude.
pub fn find_prominent_stars<B: StarService + ?Sized>(
    subject: &Subject,
    catalog: &[FixedStarMetadata],
    backend: &B,
    orb: f64,
) -> Result<Vec<ChartPoint>> {
    find_prominent_stars_with_warnings(subject, catalog, backend, orb, None, &mut |message| {
        warn!("{message}");
        Ok(())
    })
}

/// Discover the same stars with a call-local incomplete-catalog warning sink.
///
/// Inputs and angular units follow [`find_prominent_stars`]. `data_path` is only
/// the configured resource label in a catalog warning. It triggers no lookup.
/// A partial warning appears once per process. Skipped stars remain in debug
/// logs. The supplied sink replaces the warning logger.
///
/// # Errors
/// Preserves scan/configuration errors. A sink failure propagates after the
/// scan without repeating backend calls or replaying the warning.
pub fn find_prominent_stars_with_warnings<B: StarService + ?Sized>(
    subject: &Subject,
    catalog: &[FixedStarMetadata],
    backend: &B,
    orb: f64,
    data_path: Option<&str>,
    warning: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<Vec<ChartPoint>> {
    discovery_day(Some(subject.julian_day), orb)?;
    struct Adapter<'a, B: ?Sized> {
        backend: &'a B,
        request: PositionRequest,
        completed_declination: Option<f64>,
    }
    impl<B: StarService + ?Sized> DiscoveryProvider for Adapter<'_, B> {
        fn ecliptic(&mut self, name: &str) -> Result<DiscoveryPosition> {
            self.completed_declination = None;
            let star = self.backend.star_ecliptic(name, &self.request)?;
            let sample = DiscoveryPosition {
                longitude: star.longitude,
                latitude: Some(star.latitude),
                speed: star.speed,
                source: (self.backend.engine() == EngineId::LibEphemeris)
                    .then(|| discovery_source_label(self.backend.engine(), star.source)),
            };
            self.completed_declination = star.declination;
            Ok(sample)
        }
        fn declination(&mut self, name: &str) -> Result<Option<f64>> {
            match self.completed_declination.take() {
                Some(declination) => Ok(Some(declination)),
                None => self.backend.star_declination(name, &self.request).map(Some),
            }
        }
    }
    let mut provider = Adapter {
        backend,
        request: PositionRequest {
            julian_day: subject.julian_day,
            body: BodyId(-1),
            point: AstrologicalPoint::Regulus,
            zodiac: subject.zodiac_type,
            sidereal: subject.sidereal_mode,
            custom_ayanamsa_t0: subject.custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0: subject.custom_ayanamsa_ayan_t0,
            // Discovery opens its own geocentric session in the subject's zodiac.
            perspective: crate::foundation::systems::Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        },
        completed_declination: None,
    };
    let output = discover(subject, catalog, &mut provider, orb)?;
    for message in &output.skipped {
        debug!("{message}");
    }
    if backend.engine() == EngineId::Swiss
        && let Some(message) = swiss_discovery_warning(&output, data_path)
    {
        warning(&message)?;
    }
    Ok(output.points)
}

/// Distinct catalog names shared by both subjects, for composite/Davison
/// star inheritance. (The factories in `composite.rs` implement their own
/// name matching; this helper is kept for discovery-side reuse.)
///
/// No direct pin counterpart: the source computes the Davison inheritance
/// inline as `sorted({names} & {names})` with exact-name matching
/// (`composite_subject/factory.py`), while this helper folds case and
/// separators through `lookup_key` and preserves first-catalog order.
pub fn shared_catalog_names(
    first: &[FixedStarMetadata],
    second: &[FixedStarMetadata],
) -> Vec<String> {
    let second_keys: HashSet<String> = second.iter().map(|entry| lookup_key(&entry.name)).collect();
    let mut shared = Vec::new();
    let mut seen = HashSet::new();
    for entry in first {
        let key = lookup_key(&entry.name);
        if second_keys.contains(&key) && seen.insert(key) {
            shared.push(entry.name.clone());
        }
    }
    shared
}

/// Build raw lowercased slug/name sets for O(1) hot-path detection.
///
/// Mirrors the source's cached `_lookup_sets`; callers that resolve many
/// names (subject construction, aspect expansion) precompute once.
/// Stored separators and whitespace are preserved. Rust's Unicode lowercase
/// tables govern this typed primitive; cross-version Unicode equivalence is
/// limited to separately verified inputs. No process cache is introduced here.
pub fn catalog_lookup_sets(catalog: &[FixedStarMetadata]) -> (HashSet<String>, HashSet<String>) {
    catalog
        .iter()
        .map(|entry| (entry.slug.to_lowercase(), entry.name.to_lowercase()))
        .unzip()
}

/// Build the same lookup directly from a native inventory's canonical names.
///
/// Derive each slug using [`star_slug`] without constructing descriptive rows
/// or opening any ephemeris data. Names retain their original separators.
pub fn catalog_lookup_sets_from_names<'a>(
    names: impl IntoIterator<Item = &'a str>,
) -> (HashSet<String>, HashSet<String>) {
    names
        .into_iter()
        .map(|name| (star_slug(name).to_lowercase(), name.to_lowercase()))
        .unzip()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{EngineId, PrecisionClass, StarPosition};
    use crate::foundation::enums::ZodiacType;
    use crate::foundation::points::PointType;
    use crate::foundation::systems::{HouseSystem, Perspective};
    use std::collections::HashMap;

    /// Closed-form stub backend: star longitude = 100 + index degrees.
    struct StubStars {
        positions: HashMap<String, (f64, f64, f64, f64, Option<f64>)>,
        failures: HashSet<String>,
    }

    impl StubStars {
        fn new(entries: &[(&str, f64, Option<f64>)]) -> Self {
            let positions = entries
                .iter()
                .map(|(name, lon, mag)| ((*name).to_owned(), (*lon, 2.5, 0.000_014, 12.0, *mag)))
                .collect();
            Self {
                positions,
                failures: HashSet::new(),
            }
        }

        fn failing(mut self, name: &str) -> Self {
            self.failures.insert(name.to_owned());
            self
        }
    }

    impl StarService for StubStars {
        fn engine(&self) -> EngineId {
            EngineId::LibEphemeris
        }

        fn star(&self, catalog_name: &str, _request: &PositionRequest) -> Result<StarPosition> {
            if self.failures.contains(catalog_name) {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "unknown star {catalog_name}"
                )));
            }
            let (longitude, latitude, speed, declination, magnitude) = self
                .positions
                .get(catalog_name)
                .copied()
                .unwrap_or((150.0, 1.0, 0.0, 5.0, None));
            Ok(StarPosition {
                name: catalog_name.to_owned(),
                longitude,
                latitude,
                speed,
                declination,
                magnitude,
                source: EphemerisSource::Leb,
                precision_class: PrecisionClass::Ephemeris,
                source_is_requested: true,
            })
        }
    }

    #[test]
    fn incomplete_native_catalog_uses_only_the_explicit_warning_sink() {
        struct Unresolved;
        impl StarService for Unresolved {
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }
            fn star(&self, _: &str, _: &PositionRequest) -> Result<StarPosition> {
                Err(KerykeionError::ApplicationError(
                    "synthetic unresolved star".into(),
                ))
            }
        }
        // Complete inability to resolve warns every time, so this test does not
        // reset or depend on the process-wide partial-warning suppression state.
        let catalog = catalog(&[("synthetic", Some(1.0))]);
        let mut messages = Vec::new();
        let points = find_prominent_stars_with_warnings(
            &test_subject(),
            &catalog,
            &Unresolved,
            1.0,
            Some("/selected/stars"),
            &mut |message| {
                messages.push(message.to_owned());
                Ok(())
            },
        )
        .unwrap();
        assert!(points.is_empty());
        assert_eq!(messages.len(), 1);
        assert!(messages[0].contains("1 of 1 catalog stars"));
        assert!(messages[0].contains("(/selected/stars)"));
        let failure = KerykeionError::ApplicationError("owned discovery failure".into());
        let result = find_prominent_stars_with_warnings(
            &test_subject(),
            &catalog,
            &Unresolved,
            1.0,
            None,
            &mut |_| Err(failure.clone()),
        );
        assert_eq!(result.unwrap_err(), failure);
    }

    fn catalog(entries: &[(&str, Option<f64>)]) -> Vec<FixedStarMetadata> {
        entries
            .iter()
            .map(|(name, mag)| FixedStarMetadata::new(name, None, None, *mag))
            .collect()
    }

    fn cusp(name: &str, abs_pos: f64) -> ChartPoint {
        point_from_degree(abs_pos, name, PointType::House).expect("finite test cusp")
    }

    fn point(name: &str, abs_pos: f64) -> ChartPoint {
        point_from_degree(abs_pos, name, PointType::AstrologicalPoint).expect("finite test point")
    }

    /// Minimal tropical subject: Sun at 100°, Moon at 200°, whole-sign cusps.
    fn test_subject() -> Subject {
        let mut sun = point("Sun", 100.0);
        sun.house = Some(crate::foundation::enums::HouseName::FirstHouse);
        let mut moon = point("Moon", 200.0);
        moon.house = Some(crate::foundation::enums::HouseName::FirstHouse);
        Subject {
            name: "Test".to_owned(),
            metadata: crate::foundation::models::DatedMetadata {
                city: "Test".to_owned(),
                nation: "XX".to_owned(),
                lng: 0.0,
                lat: 0.0,
                tz_str: "Etc/UTC".to_owned(),
                iso_formatted_local_datetime: "2000-01-01T00:00:00".to_owned(),
                iso_formatted_utc_datetime: "2000-01-01T00:00:00+00:00".to_owned(),
                julian_day: 2451544.5,
                day_of_week: "Saturday".to_owned(),
                year: 2000,
                month: 1,
                day: 1,
                hour: 0,
                minute: 0,
            },
            altitude: None,
            zodiac_type: ZodiacType::Tropical,
            sidereal_mode: None,
            houses_system_identifier: HouseSystem::Placidus,
            houses_system_name: "Placidus".to_owned(),
            perspective_type: Perspective::ApparentGeocentric,
            ayanamsa_value: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            nakshatra_ayanamsa: None,
            nakshatra_ayanamsa_value: None,
            is_diurnal: Some(false),
            sun: Some(sun),
            moon: Some(moon),
            mercury: None,
            venus: None,
            mars: None,
            jupiter: None,
            saturn: None,
            uranus: None,
            neptune: None,
            pluto: None,
            ascendant: None,
            descendant: None,
            medium_coeli: None,
            imum_coeli: None,
            chiron: None,
            earth: None,
            pholus: None,
            mean_lilith: None,
            true_lilith: None,
            interpolated_lilith: None,
            mean_priapus: None,
            true_priapus: None,
            interpolated_perigee: None,
            white_moon: None,
            ceres: None,
            pallas: None,
            juno: None,
            vesta: None,
            eris: None,
            sedna: None,
            haumea: None,
            makemake: None,
            ixion: None,
            orcus: None,
            quaoar: None,
            cupido: None,
            hades: None,
            zeus: None,
            kronos: None,
            apollon: None,
            admetos: None,
            vulkanus: None,
            poseidon: None,
            fixed_stars: Vec::new(),
            active_midpoints: Vec::new(),
            pars_fortunae: None,
            pars_spiritus: None,
            pars_amoris: None,
            pars_fidei: None,
            vertex: None,
            anti_vertex: None,
            first_house: cusp("First_House", 100.0),
            second_house: cusp("Second_House", 130.0),
            third_house: cusp("Third_House", 160.0),
            fourth_house: cusp("Fourth_House", 190.0),
            fifth_house: cusp("Fifth_House", 220.0),
            sixth_house: cusp("Sixth_House", 250.0),
            seventh_house: cusp("Seventh_House", 280.0),
            eighth_house: cusp("Eighth_House", 310.0),
            ninth_house: cusp("Ninth_House", 340.0),
            tenth_house: cusp("Tenth_House", 10.0),
            eleventh_house: cusp("Eleventh_House", 40.0),
            twelfth_house: cusp("Twelfth_House", 70.0),
            mean_north_lunar_node: None,
            true_north_lunar_node: None,
            mean_south_lunar_node: None,
            true_south_lunar_node: None,
            houses_names_list: crate::foundation::enums::HouseName::ORDERED.to_vec(),
            active_points: vec![AstrologicalPoint::Sun, AstrologicalPoint::Moon],
            ephemeris_warnings: Vec::new(),
            polar_house_fallbacks: Vec::new(),
            coincident_house_cusps: Vec::new(),
            lunar_phase: None,
            gauquelin_sector_cusps: None,
            nutation: None,
        }
    }

    #[test]
    fn complete_star_defaults_preserve_one_read_per_catalog_entry() {
        struct Complete {
            inner: StubStars,
            reads: std::cell::RefCell<Vec<String>>,
        }
        impl StarService for Complete {
            fn engine(&self) -> EngineId {
                EngineId::LibEphemeris
            }
            fn star(&self, name: &str, request: &PositionRequest) -> Result<StarPosition> {
                self.reads.borrow_mut().push(name.to_owned());
                self.inner.star(name, request)
            }
        }
        let entries = catalog(&[
            ("Regulus", Some(1.35)),
            ("Distant", Some(2.0)),
            ("Missing", None),
            ("Regulus", Some(1.35)),
        ]);
        let backend = Complete {
            inner: StubStars::new(&[
                ("Regulus", 100.5, Some(1.35)),
                ("Distant", 150.0, Some(2.0)),
            ])
            .failing("Missing"),
            reads: std::cell::RefCell::new(Vec::new()),
        };
        let subject = test_subject();
        let expected = find_prominent_stars(&subject, &entries, &backend.inner, 1.0).unwrap();
        let actual = find_prominent_stars(&subject, &entries, &backend, 1.0).unwrap();
        assert_eq!(actual, expected);
        assert_eq!(&*backend.reads.borrow(), &["Regulus", "Distant", "Missing"]);
        assert_eq!(actual[0].declination, Some(12.0));
    }

    #[test]
    fn narrow_star_discovery_requests_declination_only_after_selection() {
        struct Narrow {
            inner: StubStars,
            reads: std::cell::RefCell<Vec<(String, &'static str)>>,
        }
        impl StarService for Narrow {
            fn engine(&self) -> EngineId {
                EngineId::LibEphemeris
            }
            fn star(&self, _: &str, _: &PositionRequest) -> Result<StarPosition> {
                panic!("discovery must use the declared narrow service");
            }
            fn star_ecliptic(
                &self,
                name: &str,
                request: &PositionRequest,
            ) -> Result<crate::backend::StarEclipticPosition> {
                assert_eq!(
                    request.perspective,
                    crate::foundation::systems::Perspective::ApparentGeocentric
                );
                assert!(request.observer.is_none());
                self.reads.borrow_mut().push((name.to_owned(), "ecliptic"));
                let mut sample =
                    crate::backend::StarEclipticPosition::from(self.inner.star(name, request)?);
                sample.declination = None;
                Ok(sample)
            }
            fn star_declination(&self, name: &str, request: &PositionRequest) -> Result<f64> {
                assert_eq!(
                    request.perspective,
                    crate::foundation::systems::Perspective::ApparentGeocentric
                );
                self.reads
                    .borrow_mut()
                    .push((name.to_owned(), "declination"));
                self.inner.star(name, request).map(|star| star.declination)
            }
        }
        let entries = catalog(&[
            ("Regulus", Some(1.35)),
            ("Distant", Some(2.0)),
            ("Missing", None),
            ("Regulus", Some(1.35)),
        ]);
        let backend = Narrow {
            inner: StubStars::new(&[
                ("Regulus", 100.5, Some(1.35)),
                ("Distant", 150.0, Some(2.0)),
            ])
            .failing("Missing"),
            reads: std::cell::RefCell::new(Vec::new()),
        };
        let mut subject = test_subject();
        subject.perspective_type = crate::foundation::systems::Perspective::Barycentric;
        let expected = find_prominent_stars(&subject, &entries, &backend.inner, 1.0).unwrap();
        assert_eq!(
            find_prominent_stars(&subject, &entries, &backend, 1.0).unwrap(),
            expected
        );
        assert_eq!(
            &*backend.reads.borrow(),
            &[
                ("Regulus".to_owned(), "ecliptic"),
                ("Regulus".to_owned(), "declination"),
                ("Distant".to_owned(), "ecliptic"),
                ("Missing".to_owned(), "ecliptic"),
            ]
        );
    }

    #[test]
    fn constellation_table_covers_branch_cases() {
        assert_eq!(
            constellation_from_nomenclature("alLeo").as_deref(),
            Some("Leo")
        );
        // Component suffix shifts the abbreviation left by one.
        assert_eq!(
            constellation_from_nomenclature("th01OriA").as_deref(),
            Some("Orion")
        );
        // Nomenclature echoing the proper name resolves to None.
        assert_eq!(constellation_from_nomenclature("Bharani"), None);
        assert_eq!(constellation_from_nomenclature("ab"), None);
        assert_eq!(CONSTELLATION_NAMES.len(), 88);
    }

    #[test]
    fn slug_and_lookup_rules() {
        assert_eq!(star_slug("Deneb Algedi"), "Deneb_Algedi");
        assert_eq!(star_slug("  Algieba "), "Algieba");
        assert_eq!(star_slug("\u{1c}星 Name\u{1f}"), "星_Name");
        let entries = catalog(&[("Deneb Algedi", Some(2.8)), ("Regulus", Some(1.35))]);
        assert!(is_known_star_name(&entries, "deneb_algedi"));
        assert!(is_known_star_name(&entries, "DENEB ALGEDI"));
        assert!(is_known_star_name(&entries, "Deneb-Algedi"));
        assert!(!is_known_star_name(&entries, "Nunki"));
        assert_eq!(find_star(&entries, "regulus").unwrap().name, "Regulus");
        assert_eq!(known_star_slugs(&entries).len(), 2);
        let (slugs, names) = catalog_lookup_sets(&entries);
        assert!(slugs.contains("deneb_algedi") && names.contains("regulus"));
    }

    #[test]
    fn find_keeps_source_unicode_and_stored_slug_rules() {
        let entries = [FixedStarMetadata::new("İStar", None, None, None)];
        assert!(std::ptr::eq(
            find_star(&entries, "i\u{307}star").unwrap(),
            &entries[0]
        ));
        let greek = [FixedStarMetadata::new("ΣΟΣ", None, None, None)];
        assert!(std::ptr::eq(find_star(&greek, "σος").unwrap(), &greek[0]));
        let mut entry = FixedStarMetadata::new("Other", None, None, None);
        entry.slug = "  Alpha  ".into();
        assert!(find_star(std::slice::from_ref(&entry), "Alpha").is_none());
        entry.slug = "Alpha-Beta".into();
        assert!(find_star(std::slice::from_ref(&entry), "Alpha_Beta").is_none());
        entry.slug = "İStar".into();
        assert!(std::ptr::eq(
            find_star(std::slice::from_ref(&entry), "i\u{307}star").unwrap(),
            &entry
        ));
    }

    #[test]
    fn invalid_orb_rejected() {
        let subject = test_subject();
        let entries = catalog(&[("Regulus", Some(1.35))]);
        let backend = StubStars::new(&[("Regulus", 100.5, Some(1.35))]);
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            let err = find_prominent_stars(&subject, &entries, &backend, bad).unwrap_err();
            assert!(err.to_string().contains("orb"), "orb={bad}: {err}");
        }
        // Zero orb is valid (exact hits only).
        assert!(
            find_prominent_stars(&subject, &entries, &backend, 0.0)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn non_finite_julian_day_rejected() {
        let mut subject = test_subject();
        subject.julian_day = f64::NAN;
        let entries = catalog(&[("Regulus", Some(1.35))]);
        let backend = StubStars::new(&[("Regulus", 100.5, Some(1.35))]);
        let err = find_prominent_stars(&subject, &entries, &backend, 1.0).unwrap_err();
        assert!(err.to_string().contains("Julian Day"), "{err}");
    }

    #[test]
    fn empty_points_and_empty_catalog_return_empty() {
        let mut subject = test_subject();
        subject.active_points.clear();
        let entries = catalog(&[("Regulus", Some(1.35))]);
        let backend = StubStars::new(&[("Regulus", 100.5, Some(1.35))]);
        assert!(
            find_prominent_stars(&subject, &entries, &backend, 2.0)
                .unwrap()
                .is_empty()
        );
        let fresh = test_subject();
        assert!(
            find_prominent_stars(&fresh, &[], &backend, 2.0)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn conjunction_hit_carries_discovery_metadata() {
        let subject = test_subject();
        let entries = catalog(&[("Regulus", Some(1.35))]);
        let backend = StubStars::new(&[("Regulus", 100.5, Some(1.35))]);
        let found = find_prominent_stars(&subject, &entries, &backend, 1.0).unwrap();
        assert_eq!(found.len(), 1);
        let star = &found[0];
        assert_eq!(star.name, "Regulus");
        assert_eq!(star.near_point.as_deref(), Some("Sun"));
        assert!((star.orb.unwrap() - 0.5).abs() < 1e-12);
        assert_eq!(star.aspect.as_deref(), Some("conjunction"));
        assert_eq!(star.retrograde, Some(false));
        assert_eq!(star.longitude, Some(star.abs_pos));
        assert_eq!(star.degree, Some(star.position));
        assert_eq!(star.latitude, Some(2.5));
        assert_eq!(star.magnitude, Some(1.35));
        assert_eq!(star.source.as_deref(), Some("LEB"));
        assert_eq!(star.precision_class.as_deref(), Some("ephemeris"));
        assert!((star.abs_pos - 100.5).abs() < 1e-12);
    }

    #[test]
    fn outside_orb_yields_nothing() {
        let subject = test_subject();
        let entries = catalog(&[("Regulus", Some(1.35))]);
        let backend = StubStars::new(&[("Regulus", 102.5, Some(1.35))]);
        assert!(
            find_prominent_stars(&subject, &entries, &backend, 1.0)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn seam_wrap_measures_the_shorter_arc() {
        let mut subject = test_subject();
        subject.sun = Some(point("Sun", 0.5));
        let entries = catalog(&[("Wrap", Some(3.0))]);
        let backend = StubStars::new(&[("Wrap", 359.5, Some(3.0))]);
        let found = find_prominent_stars(&subject, &entries, &backend, 1.5).unwrap();
        assert_eq!(found.len(), 1);
        assert!((found[0].orb.unwrap() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn nearest_point_wins_and_results_sort_by_magnitude() {
        let subject = test_subject();
        let entries = catalog(&[("Faint", Some(5.0)), ("Bright", Some(1.0)), ("Unmag", None)]);
        let backend = StubStars::new(&[
            // 100.8: nearer Sun (0.8) than Moon; faint.
            ("Faint", 100.8, Some(5.0)),
            // 199.0: near Moon (1.0); bright.
            ("Bright", 199.0, Some(1.0)),
            // 100.2: nearest Sun; no magnitude sorts last.
            ("Unmag", 100.2, None),
        ]);
        let found = find_prominent_stars(&subject, &entries, &backend, 2.0).unwrap();
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].name, "Bright");
        assert_eq!(found[1].name, "Faint");
        assert_eq!(found[2].name, "Unmag");
        assert_eq!(found[0].near_point.as_deref(), Some("Moon"));
        assert_eq!(found[1].near_point.as_deref(), Some("Sun"));
    }

    #[test]
    fn duplicate_names_and_failures_do_not_wipe_survivors() {
        let subject = test_subject();
        let entries = catalog(&[
            ("Regulus", Some(1.35)),
            ("Regulus", Some(1.35)),
            ("Broken", Some(2.0)),
        ]);
        let backend =
            StubStars::new(&[("Regulus", 100.5, Some(1.35)), ("Broken", 200.5, Some(2.0))])
                .failing("Broken");
        let found = find_prominent_stars(&subject, &entries, &backend, 2.0).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Regulus");
    }

    #[test]
    fn backend_magnitude_missing_falls_back_to_catalog() {
        let subject = test_subject();
        let entries = catalog(&[("Regulus", Some(1.35))]);
        // Stub default position (150.0) is far from every point; insert an
        // explicit entry without magnitude at a conjunct longitude.
        let backend = StubStars::new(&[("Regulus", 100.5, None)]);
        let found = find_prominent_stars(&subject, &entries, &backend, 1.0).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].magnitude, Some(1.35));
    }

    #[test]
    fn discovery_point_serializes_with_mirrors() {
        let subject = test_subject();
        let entries = catalog(&[("Regulus", Some(1.35))]);
        let backend = StubStars::new(&[("Regulus", 100.5, Some(1.35))]);
        let found = find_prominent_stars(&subject, &entries, &backend, 1.0).unwrap();
        let value = serde_json::to_value(&found[0]).expect("serializable star");
        assert_eq!(value["near_point"], serde_json::json!("Sun"));
        assert_eq!(value["aspect"], serde_json::json!("conjunction"));
        assert_eq!(value["longitude"], value["abs_pos"]);
        assert_eq!(value["degree"], value["position"]);
        let back: ChartPoint = serde_json::from_value(value).expect("round trip");
        assert_eq!(back, found[0]);
    }
    #[test]
    fn short_unicode_nomenclature_is_not_a_constellation_suffix() {
        assert_eq!(constellation_from_nomenclature("a😀"), None);
        assert_eq!(constellation_from_nomenclature("é星"), None);
        assert_eq!(
            constellation_from_nomenclature("😀alLeo"),
            Some("Leo".into())
        );
        assert_eq!(constellation_from_nomenclature("aLeoⅠ"), Some("Leo".into()));
    }
}
