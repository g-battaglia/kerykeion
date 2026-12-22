//! Eclipse searches: global and location-based solar and lunar eclipses.
//!
//! Port of `kerykeion/eclipses/factory.py` at the pinned Kerykeion 6.0.3
//! source (`EclipseFactory`, `SolarEclipseModel`, `LunarEclipseModel`,
//! `EclipseSearchResultModel` and every private helper: `_ensure_scannable`,
//! `_validate_zodiac`, `_search_failure`, `_classify_solar_eclipse`,
//! `_classify_lunar_eclipse`, `_zodiac_fields`, `_saros_inex`,
//! `_solar_gamma_duration`, `_lunar_magnitudes`, plus the four `_find_*`
//! scan loops). Timestamps reuse the shared predictive `jd_to_iso_utc`
//! convention (proleptic Gregorian, nearest-second rollover, extended BCE
//! years); the search start is the source `ephe.julday(start_year, 1, 1,
//! 0.0)` conversion.
//!
//! # Backend contracts
//!
//! Scan primitives arrive through the neutral [`EclipseEphemeris`] trait so
//! the factory never touches engine types: next global/local solar and
//! lunar maxima with their classification flags and local circumstances,
//! lunar magnitudes at an instant, and the Sun/Moon longitudes in the chart
//! zodiac for the reported sign/degree. [`BackendEclipses`] adapts any
//! backend implementing [`crate::backend::EclipseSearchService`],
//! [`crate::backend::LocalEclipseService`] and
//! [`crate::backend::PositionService`].
//!
//! # Semantics preserved
//!
//! * `count` is the number of events *per eclipse type* (solar and lunar
//!   each run their own loop); `count = 0` returns empty lists. Counts above
//!   [`MAX_COUNT`] (1000) or below zero fail upfront with the verbatim
//!   source `ValueError` texts (surfaced as
//!   the typed `ValueError` carrier).
//! * Maximum *instants* are pure shadow geometry and never shift between
//!   zodiacs: the scan always runs tropical, only the reported sign/degree
//!   carry the session zodiac (mirroring the source `iflag` threading).
//! * Global solar results carry `magnitude`/`obscuration` as `None` (they
//!   are observer-dependent quantities); local solar results carry them.
//!   Lunar magnitudes are observer-independent and populated in both modes
//!   (global mode reads them through the `lun_eclipse_how` equivalent at
//!   the global maximum).
//! * Local solar results never carry `gamma`/`duration_minutes`: those are
//!   global central-line properties and the local maximum is the
//!   observer's maximum, not the central line's (source comment).
//! * A backend failure aborts the whole search with the source template
//!   (`{Kind} eclipse search failed at JD {jd:.5f}: {detail}. ...`); the
//!   search never returns silently truncated results. The `{detail}` tail
//!   is engine-specific and intentionally not reproduced verbatim. A
//!   backend that reports no further eclipse (the source zero-`tret[0]`
//!   guard) ends the scan with the events found so far.
//! * `saros`/`inex`/`gamma`/`duration_minutes` depend on catalog and geometry.
//!   Missing fields stay `None`. `inex` stays `None` on every path
//!   (upstream reserves it until a trustworthy source exists).
//! * `start_year = None` resolves to the current UTC year at call time (a
//!   wired-in default year would silently age).
//!
//! The source factory class docstring's quick-start example needs a live
//! backend and has no doctest counterpart here; backend-free behavior is
//! pinned by the stub unit tests below. The LibEphemeris adapter's executed
//! `offline_eclipses` example supplies the real offline backend counterpart.
//! * Latitude/longitude validation mirrors the shared
//!   [`crate::foundation::angles::validate_latitude`] / `validate_longitude_strict`
//!   range contracts, with values rendered through `python_float` so the
//!   messages reproduce the source texts exactly (the `sun_times`
//!   precedent: the shared validators predate it and print integral
//!   floats as `200`, where the source prints `200.0`).
//!
//! # Known gaps
//!
//! * The `USER` sidereal mode is refused (the factory accepts no custom
//!   ayanamsa parameters), exactly like the source.
//! * BCE `start_year` values have no pinned-Python oracle (the LEB range
//!   starts in 1549, so any BCE scan fails at the range edge on both
//!   sides); the start conversion itself is unit-locked (see
//!   [`january_first_jd`]).

mod scan;

pub use scan::{
    EclipseFlags, EclipseRecord, EclipseRecords, EclipseSearch, search_failure,
    search_with_calendar, validate_search,
};

use chrono::Datelike;
use serde::{Deserialize, Serialize};

use crate::backend::{
    EclipseSearchService, LocalEclipseService, LunarEclipseKind, PositionRequest, PositionService,
    SolarEclipseKind,
};
use crate::configuration::settings::BodyId;
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::{Perspective, SiderealMode};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Backstop on events per eclipse type per search (source `_MAX_COUNT`).
///
/// Each event costs a single backend call, so this still allows centuries
/// of coverage; absurd requests are rejected upfront rather than left to
/// fail mid-scan or silently truncate.
pub const MAX_COUNT: u32 = 1_000;

// ---------------------------------------------------------------------------
// Source-faithful float rendering + coordinate validation
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Output models (source `SolarEclipseModel` / `LunarEclipseModel` /
// `EclipseSearchResultModel`, field order preserved)
// ---------------------------------------------------------------------------

/// Solar eclipse type vocabulary.
///
/// Source: the `type` strings of `SolarEclipseModel`
/// (`"total"`, `"annular"`, `"partial"`, `"annular-total"`, `"unknown"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SolarEclipseType {
    /// Total solar eclipse.
    Total,
    /// Annular solar eclipse.
    Annular,
    /// Partial solar eclipse.
    Partial,
    /// Hybrid (annular-total) solar eclipse.
    AnnularTotal,
    /// The engine reported no recognised type bits.
    Unknown,
}

impl SolarEclipseType {
    /// Source `type` string (`"annular-total"`, not `"hybrid"`).
    pub fn as_str(self) -> &'static str {
        match self {
            SolarEclipseType::Total => "total",
            SolarEclipseType::Annular => "annular",
            SolarEclipseType::Partial => "partial",
            SolarEclipseType::AnnularTotal => "annular-total",
            SolarEclipseType::Unknown => "unknown",
        }
    }

    /// Classify from a neutral search kind (source `_classify_solar_eclipse`
    /// order: total → annular-total → annular → partial → unknown).
    pub fn classify(kind: SolarEclipseKind) -> SolarEclipseType {
        match kind {
            SolarEclipseKind::Total => SolarEclipseType::Total,
            SolarEclipseKind::Hybrid => SolarEclipseType::AnnularTotal,
            SolarEclipseKind::Annular => SolarEclipseType::Annular,
            SolarEclipseKind::Partial => SolarEclipseType::Partial,
            SolarEclipseKind::Other => SolarEclipseType::Unknown,
        }
    }
}

/// Lunar eclipse type vocabulary.
///
/// Source: the `type` strings of `LunarEclipseModel` (`"total"`,
/// `"partial"`, `"penumbral"`, `"unknown"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LunarEclipseType {
    /// Total lunar eclipse.
    Total,
    /// Partial (umbral) lunar eclipse.
    Partial,
    /// Penumbral lunar eclipse.
    Penumbral,
    /// The engine reported no recognised type bits.
    Unknown,
}

impl LunarEclipseType {
    /// Source `type` string.
    pub fn as_str(self) -> &'static str {
        match self {
            LunarEclipseType::Total => "total",
            LunarEclipseType::Partial => "partial",
            LunarEclipseType::Penumbral => "penumbral",
            LunarEclipseType::Unknown => "unknown",
        }
    }

    /// Classify from a neutral search kind (source `_classify_lunar_eclipse`
    /// order: total → partial → penumbral → unknown).
    pub fn classify(kind: LunarEclipseKind) -> LunarEclipseType {
        match kind {
            LunarEclipseKind::Total => LunarEclipseType::Total,
            LunarEclipseKind::Partial => LunarEclipseType::Partial,
            LunarEclipseKind::Penumbral => LunarEclipseType::Penumbral,
            LunarEclipseKind::Other => LunarEclipseType::Unknown,
        }
    }
}

/// Solar eclipse data (source `SolarEclipseModel`, field order preserved).
/// Stored scalars use the shared non-strict field reader. Plain integer
/// metadata retains checked i64 capacity; generated sign/series domains remain
/// with their existing producers, and stored labels remain unnormalized text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolarEclipse {
    /// Eclipse type: total, annular, partial, annular-total.
    #[serde(rename = "type")]
    pub eclipse_type: String,
    /// Julian Day of maximum eclipse.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub maximum_jd: f64,
    /// ISO 8601 formatted datetime of maximum.
    pub datestamp: String,
    /// Fraction of solar diameter covered; `None` for global searches,
    /// populated for local searches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub magnitude: Option<f64>,
    /// Fraction of solar disk area covered; `None` for global searches,
    /// populated for local searches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub obscuration: Option<f64>,
    /// Sun altitude at maximum, degrees (local searches only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub sun_altitude: Option<f64>,
    /// Ecliptic longitude at maximum (0–360).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub ecliptic_longitude: Option<f64>,
    /// Zodiac sign of the eclipse (three-letter source spelling).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign: Option<String>,
    /// Zodiac sign number (0 = Aries).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub sign_num: Option<i64>,
    /// Degree within the sign (0–30).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub degree: Option<f64>,
    /// Saros series number (`None` when the eclipse
    /// is absent from the catalog tables).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub saros: Option<i64>,
    /// Inex series number. Factory output remains `None`: reserved until a
    /// trustworthy source is available (see module docs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub inex: Option<i64>,
    /// Gamma: shadow-axis distance from Earth's centre (Earth radii).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub gamma: Option<f64>,
    /// Duration of the central (total/annular) phase in minutes, at the
    /// point of greatest eclipse — the local totality/annularity duration
    /// there, not the global span of the shadow path; `None` if partial.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub duration_minutes: Option<f64>,
}

/// Lunar eclipse data (source `LunarEclipseModel`, field order preserved).
/// Stored scalars follow the same admission and metadata capacity as
/// [`SolarEclipse`]; search classification and backend integer domains are unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LunarEclipse {
    /// Eclipse type: total, partial, penumbral.
    #[serde(rename = "type")]
    pub eclipse_type: String,
    /// Julian Day of maximum eclipse.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub maximum_jd: f64,
    /// ISO 8601 formatted datetime of maximum.
    pub datestamp: String,
    /// Umbral magnitude at `maximum_jd`, populated in both global and
    /// local searches (lunar magnitudes are observer-independent;
    /// non-positive when the Moon misses the umbra, i.e. penumbral
    /// eclipses).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub magnitude_umbral: Option<f64>,
    /// Penumbral magnitude at `maximum_jd`, populated in both global and
    /// local searches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub magnitude_penumbral: Option<f64>,
    /// Ecliptic longitude at maximum (0–360).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub ecliptic_longitude: Option<f64>,
    /// Zodiac sign of the eclipse (three-letter source spelling).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign: Option<String>,
    /// Zodiac sign number (0 = Aries).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub sign_num: Option<i64>,
    /// Degree within the sign (0–30).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub degree: Option<f64>,
    /// Saros series number (`None` when the eclipse
    /// is absent from the catalog tables).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub saros: Option<i64>,
    /// Inex series number. Factory output remains `None`: reserved until a
    /// trustworthy source is available (see module docs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub inex: Option<i64>,
}

/// Result of an eclipse search (source `EclipseSearchResultModel`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EclipseSearchResult {
    /// Solar eclipses found.
    pub solar_eclipses: Vec<SolarEclipse>,
    /// Lunar eclipses found.
    pub lunar_eclipses: Vec<LunarEclipse>,
    /// Search latitude (`None` for global searches).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub latitude: Option<f64>,
    /// Search longitude (`None` for global searches).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub longitude: Option<f64>,
}

// ---------------------------------------------------------------------------
// Zodiac validation (source `eclipses/factory.py::_validate_zodiac`)
// ---------------------------------------------------------------------------

/// Validated zodiac configuration for an eclipse search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZodiacConfig {
    /// Tropical or sidereal reported longitudes.
    pub zodiac: ZodiacType,
    /// Ayanamsa for sidereal runs (never `USER` here).
    pub sidereal: Option<SiderealMode>,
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
/// The typed `ValueError` carrier with the public count refusal text.
pub fn ensure_scannable(count: i64) -> Result<usize> {
    scan::ensure(count)
}

// ---------------------------------------------------------------------------
// Calendar: search start (source `ephe.julday(start_year, 1, 1, 0.0)`)
// ---------------------------------------------------------------------------

/// Julian Day of January 1st, 00:00 UT of `year` (proleptic Gregorian).
///
/// Mirrors the source `ephe.julday(start_year, 1, 1, 0.0)` call: the
/// Gregorian branch for every year, including BCE ones (astronomical year
/// numbering, so `year = 0` is 1 BCE). This deliberately differs from the
/// crate's BCE *natal* convention ([`crate::foundation::time::civil_julian_day`],
/// Julian calendar below year 1): event timestamps stay in the
/// standards-conformant calendar, exactly like the source `jd_to_iso_utc`
/// split documented there.
///
/// The arithmetic uses the Gregorian branch shared with the
/// Python backend layer (`ephe.julday`); CE years are bit-identical to
/// [`crate::foundation::time::civil_julian_day`] (locked by unit test).
pub fn january_first_jd(year: i32) -> f64 {
    let mut shifted = f64::from(year);
    // January counts as month 13 of the previous year.
    shifted -= 1.0;
    let base = (shifted + 4712.0).mul_add(365.25, 0.0).floor()
        + (30.6_f64 * 14.0 + 0.000_001).floor()
        + 1.0
        - 63.5;
    // Gregorian correction with the negative-year branch of `swe_julday`.
    let mut correction = (shifted.abs() / 100.0).floor() - (shifted.abs() / 400.0).floor();
    if shifted < 0.0 {
        correction = -correction;
    }
    let mut jd = base - correction + 2.0;
    if shifted < 0.0
        && shifted / 100.0 == (shifted / 100.0).floor()
        && shifted / 400.0 != (shifted / 400.0).floor()
    {
        jd -= 1.0;
    }
    jd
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
#[cfg(test)]
fn jd_to_iso_utc(jd: f64) -> Result<String> {
    crate::techniques::predictive::jd_to_iso_utc(jd)
}

// ---------------------------------------------------------------------------
// Neutral ephemeris contract (backend-agnostic factory input)
// ---------------------------------------------------------------------------

/// One global solar-eclipse scan hit: classification plus maximum instant.
///
/// `magnitude`/`obscuration`/`sun_altitude` are observer-dependent and only
/// populated by local scans; `gamma`/`duration_minutes` are global
/// central-line properties and only populated by global scans on backends
/// exposing them (see module docs).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolarScanHit {
    /// Search classification.
    pub kind: SolarEclipseKind,
    /// Julian Day (UT) of maximum eclipse.
    pub time_maximum_jd: f64,
    /// Fraction of solar diameter covered (local scans only).
    pub magnitude: Option<f64>,
    /// Fraction of solar disk area covered (local scans only).
    pub obscuration: Option<f64>,
    /// Sun altitude at maximum, degrees (local scans only).
    pub sun_altitude: Option<f64>,
    /// Saros series number (`None` if unavailable).
    pub saros: Option<i32>,
    /// Shadow-axis distance from Earth's centre, Earth radii (global
    /// central-line property, `None` if unavailable).
    pub gamma: Option<f64>,
    /// Central-phase duration in minutes at greatest eclipse (global
    /// central-line property, `None` for partials or if unavailable).
    pub duration_minutes: Option<f64>,
}

/// One lunar-eclipse scan hit: classification plus maximum instant.
///
/// `magnitude_umbral`/`magnitude_penumbral` are observer-independent: local
/// scans populate them from the local circumstances, global scans leave
/// them unset so the factory reads them through [`EclipseEphemeris::lunar_magnitudes`]
/// (the source `lun_eclipse_how` call at the global maximum).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LunarScanHit {
    /// Search classification.
    pub kind: LunarEclipseKind,
    /// Julian Day (UT) of maximum eclipse.
    pub time_maximum_jd: f64,
    /// Umbral magnitude (local scans only; global mode uses
    /// [`EclipseEphemeris::lunar_magnitudes`]).
    pub magnitude_umbral: Option<f64>,
    /// Penumbral magnitude (local scans only; global mode uses
    /// [`EclipseEphemeris::lunar_magnitudes`]).
    pub magnitude_penumbral: Option<f64>,
    /// Saros series number (`None` if unavailable).
    pub saros: Option<i32>,
}

/// Neutral eclipse-scan primitives behind [`search_global`] and
/// [`search_from_location`].
///
/// The scan always runs tropical (maximum instants are pure shadow
/// geometry); only the longitude reads carry the chart zodiac. Returning
/// `Ok(None)` means the backend reports no further eclipse (the source
/// zero-`tret[0]` guard): the scan ends with the events found so far.
/// Returning `Err` aborts the whole search via the `search_failure` message.
pub trait EclipseEphemeris {
    /// Next global solar eclipse (any type) at or after `julian_day` (UT).
    fn next_solar_global(&self, julian_day: f64) -> Result<Option<SolarScanHit>>;

    /// Next global lunar eclipse (any type) at or after `julian_day` (UT).
    fn next_lunar_global(&self, julian_day: f64) -> Result<Option<LunarScanHit>>;

    /// Next solar eclipse visible from (`latitude`, `longitude`) at or
    /// after `julian_day` (UT).
    fn next_solar_local(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<SolarScanHit>>;

    /// Next lunar eclipse visible from (`latitude`, `longitude`) at or
    /// after `julian_day` (UT).
    fn next_lunar_local(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<LunarScanHit>>;

    /// Umbral and penumbral magnitudes at `julian_day` (UT), the source
    /// `lun_eclipse_how` call evaluated at the global maximum (a dummy
    /// observer position is sufficient: the magnitudes in `attr[0]` /
    /// `attr[1]` are observer-independent).
    fn lunar_magnitudes(&self, julian_day: f64) -> Result<(f64, f64)>;

    /// Optional solar Saros at the Source enrichment stage; legacy hits retain
    /// their supplied value unless an actual backend accessor overrides it.
    fn solar_saros(&self, _julian_day: f64, fallback: Option<i32>) -> Result<Option<i32>> {
        Ok(fallback)
    }
    /// Optional lunar Saros, read after the current position/magnitude enrichment.
    fn lunar_saros(&self, _julian_day: f64, fallback: Option<i32>) -> Result<Option<i32>> {
        Ok(fallback)
    }
    /// Optional global gamma (Earth radii), at its independent guarded stage.
    fn solar_gamma(&self, _julian_day: f64, fallback: Option<f64>) -> Result<Option<f64>> {
        Ok(fallback)
    }
    /// Optional central duration (minutes), after the gamma callback.
    fn solar_duration(&self, _julian_day: f64, fallback: Option<f64>) -> Result<Option<f64>> {
        Ok(fallback)
    }

    /// Gregorian January first through the same captured calendar. Adapters may
    /// preserve the public primitive's omitted-calendar calling convention.
    fn search_start(
        &self,
        year: i32,
        calendar: &dyn crate::techniques::progressions::ProgressionCalendar,
    ) -> Result<f64> {
        calendar.julday(year, 1, 1, 0.0, true)
    }
    /// Partial lunar attributes remain independent when the backend supplies a short row.
    fn lunar_magnitude_fields(&self, jd: f64) -> Result<(Option<f64>, Option<f64>)> {
        self.lunar_magnitudes(jd).map(|(a, b)| (Some(a), Some(b)))
    }
    /// Optional integer metadata retains the public i64 domain at the boundary.
    fn solar_saros_field(&self, jd: f64, fallback: Option<i32>) -> Result<Option<i64>> {
        self.solar_saros(jd, fallback)
            .map(|value| value.map(i64::from))
    }
    /// Optional integer metadata for a lunar maximum.
    fn lunar_saros_field(&self, jd: f64, fallback: Option<i32>) -> Result<Option<i64>> {
        self.lunar_saros(jd, fallback)
            .map(|value| value.map(i64::from))
    }
    /// Distinguish an absent duration accessor from an explicitly null duration.
    fn solar_duration_field(&self, jd: f64, fallback: Option<f64>) -> Result<Option<Option<f64>>> {
        self.solar_duration(jd, fallback)
            .map(|value| value.map(Some))
    }
    /// Check the public selected mode before calendar acquisition; native enums are already validated.
    fn validate_sidereal_mode(&self, _mode: SiderealMode) -> Result<()> {
        Ok(())
    }
    /// Map the scan primitive's failure. Adapters that preserve call/index stages may
    /// provide an already classified application error without wrapping it twice.
    fn scan_failure(&self, kind: &str, jd: f64, error: KerykeionError) -> KerykeionError {
        if error.is_interruption() {
            error
        } else {
            let detail = error.to_string();
            search_failure(kind, jd, &detail, error)
        }
    }
    /// Emit one guarded enrichment diagnostic after the failed backend borrow ends.
    fn diagnostic(&self, label: &'static str, error: &KerykeionError) -> Result<()> {
        log::debug!("{}{}", label.trim_end_matches("%s"), error);
        Ok(())
    }

    /// Sun ecliptic longitude at `julian_day` (UT) in the chart zodiac
    /// (source `_zodiac_fields` with the session `iflag`).
    fn sun_longitude(&self, julian_day: f64) -> Result<f64>;

    /// Moon ecliptic longitude at `julian_day` (UT) in the chart zodiac
    /// (source `_zodiac_fields` with the session `iflag`).
    fn moon_longitude(&self, julian_day: f64) -> Result<f64>;
}

/// [`EclipseEphemeris`] over neutral backend services.
///
/// Issues geocentric global searches through [`EclipseSearchService`],
/// observer-based searches and magnitude reads through
/// [`LocalEclipseService`], and Sun/Moon longitudes through
/// [`PositionService`] with the factory's zodiac/sidereal configuration
/// (mirroring the source session flags: tropical scan primitives, the
/// session `FLG_SIDEREAL` only on the reported sign/degree). No custom
/// ayanamsa (the `USER` mode is refused upstream).
pub struct BackendEclipses<'a, B: ?Sized> {
    /// Engine answering the lookups.
    pub backend: &'a B,
    /// Zodiac of the reported eclipse longitudes.
    pub zodiac: ZodiacType,
    /// Sidereal mode (sidereal searches; never `USER` here).
    pub sidereal: Option<SiderealMode>,
}

impl<'a, B: ?Sized> BackendEclipses<'a, B> {
    /// Build a provider over `backend` with the validated chart configuration.
    pub fn new(
        backend: &'a B,
        zodiac: ZodiacType,
        sidereal: Option<SiderealMode>,
    ) -> BackendEclipses<'a, B> {
        BackendEclipses {
            backend,
            zodiac,
            sidereal,
        }
    }

    /// Position request for a luminary longitude in the chart zodiac.
    fn luminary_request(
        &self,
        julian_day: f64,
        body: BodyId,
        point: AstrologicalPoint,
    ) -> PositionRequest {
        PositionRequest {
            julian_day,
            body,
            point,
            zodiac: self.zodiac,
            sidereal: self.sidereal,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        }
    }
}

/// Historical optional-result guard for the retained isolated unit controls.
#[cfg(test)]
fn optional_metadata<T>(operation: &str, result: Result<Option<T>>) -> Option<T> {
    match result {
        Ok(value) => value,
        Err(error) => {
            log::debug!("{operation} lookup failed: {error}");
            None
        }
    }
}

impl<B> EclipseEphemeris for BackendEclipses<'_, B>
where
    B: EclipseSearchService + LocalEclipseService + PositionService,
{
    fn solar_saros(&self, jd: f64, _: Option<i32>) -> Result<Option<i32>> {
        self.backend.solar_eclipse_saros(jd)
    }
    fn lunar_saros(&self, jd: f64, _: Option<i32>) -> Result<Option<i32>> {
        self.backend.lunar_eclipse_saros(jd)
    }
    fn solar_gamma(&self, jd: f64, _: Option<f64>) -> Result<Option<f64>> {
        self.backend.solar_eclipse_gamma(jd)
    }
    fn solar_duration(&self, jd: f64, _: Option<f64>) -> Result<Option<f64>> {
        self.backend.solar_eclipse_duration_minutes(jd)
    }
    fn next_solar_global(&self, julian_day: f64) -> Result<Option<SolarScanHit>> {
        Ok(self
            .backend
            .next_solar_eclipse(julian_day)?
            .map(|found| SolarScanHit {
                kind: found.kind,
                time_maximum_jd: found.time_maximum_jd,
                magnitude: None,
                obscuration: None,
                sun_altitude: None,
                saros: None,
                gamma: None,
                duration_minutes: None,
            }))
    }

    fn next_lunar_global(&self, julian_day: f64) -> Result<Option<LunarScanHit>> {
        Ok(self
            .backend
            .next_lunar_eclipse(julian_day)?
            .map(|found| LunarScanHit {
                kind: found.kind,
                time_maximum_jd: found.time_maximum_jd,
                magnitude_umbral: None,
                magnitude_penumbral: None,
                saros: None,
            }))
    }

    fn next_solar_local(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<SolarScanHit>> {
        Ok(self
            .backend
            .next_solar_eclipse_local(julian_day, latitude, longitude)?
            .map(|found| SolarScanHit {
                kind: found.kind,
                time_maximum_jd: found.time_maximum_jd,
                magnitude: Some(found.magnitude),
                obscuration: Some(found.obscuration),
                sun_altitude: Some(found.sun_altitude),
                saros: None,
                gamma: None,
                duration_minutes: None,
            }))
    }

    fn next_lunar_local(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<LunarScanHit>> {
        Ok(self
            .backend
            .next_lunar_eclipse_local(julian_day, latitude, longitude)?
            .map(|found| LunarScanHit {
                kind: found.kind,
                time_maximum_jd: found.time_maximum_jd,
                magnitude_umbral: Some(found.magnitude_umbral),
                magnitude_penumbral: Some(found.magnitude_penumbral),
                saros: None,
            }))
    }

    fn lunar_magnitudes(&self, julian_day: f64) -> Result<(f64, f64)> {
        self.backend.lunar_eclipse_magnitudes(julian_day)
    }

    fn sun_longitude(&self, julian_day: f64) -> Result<f64> {
        Ok(self
            .backend
            .position(&self.luminary_request(julian_day, BodyId(0), AstrologicalPoint::Sun))?
            .longitude)
    }

    fn moon_longitude(&self, julian_day: f64) -> Result<f64> {
        Ok(self
            .backend
            .position(&self.luminary_request(julian_day, BodyId(1), AstrologicalPoint::Moon))?
            .longitude)
    }
}

// ---------------------------------------------------------------------------
// Factories (source `EclipseFactory::search_from_location` / `search_global`)
// ---------------------------------------------------------------------------

/// Search for eclipses visible from a specific location.
///
/// Source `EclipseFactory::search_from_location`: `count` events of each
/// type from January 1st of `start_year` (the current UTC year when
/// `None`). Eclipse maximum times are pure shadow geometry and are
/// zodiac-independent; only the reported sign/degree shift under a
/// sidereal zodiac. Validation runs upfront in source order — count, then
/// latitude/longitude, then zodiac — before any backend call.
///
/// # Errors
///
/// A typed `ValueError` for a negative or oversized `count`; [`KerykeionError`] for an
/// impossible latitude/longitude, an invalid zodiac configuration, or a
/// backend failure mid-search (most often a date outside the available
/// ephemeris range — the search never returns silently truncated
/// results).
pub fn search_from_location<E: EclipseEphemeris + ?Sized>(
    ephemeris: &E,
    latitude: f64,
    longitude: f64,
    start_year: Option<i32>,
    count: i64,
    zodiac_type: ZodiacType,
    sidereal_mode: Option<SiderealMode>,
) -> Result<EclipseSearchResult> {
    scan::search(
        ephemeris,
        start_year,
        count,
        zodiac_type,
        sidereal_mode,
        Some((latitude, longitude)),
    )
}

/// Search for global eclipses (any location).
///
/// Source `EclipseFactory::search_global`: same contract as
/// [`search_from_location`] without an observer. Global solar results carry
/// `magnitude`/`obscuration` as `None` (observer-dependent quantities; use
/// a local search to obtain them). Lunar magnitudes are
/// observer-independent and populated in global results too.
///
/// # Errors
///
/// Same as [`search_from_location`], minus the coordinate checks.
pub fn search_global<E: EclipseEphemeris + ?Sized>(
    ephemeris: &E,
    start_year: Option<i32>,
    count: i64,
    zodiac_type: ZodiacType,
    sidereal_mode: Option<SiderealMode>,
) -> Result<EclipseSearchResult> {
    scan::search(
        ephemeris,
        start_year,
        count,
        zodiac_type,
        sidereal_mode,
        None,
    )
}

// ---------------------------------------------------------------------------
// Unit tests (closed-form stub proofs; no backend)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{EngineId, GlobalLunarEclipse, GlobalSolarEclipse};
    use std::cell::RefCell;

    /// Deterministic stub: scripted scan hits plus exact luminary
    /// longitudes, so every factory rule is proven without an engine.
    struct Stub {
        solar: Vec<SolarScanHit>,
        lunar: Vec<LunarScanHit>,
        solar_starts: RefCell<Vec<f64>>,
        lunar_starts: RefCell<Vec<f64>>,
        fail_at: Option<f64>,
        longitudes_fail: bool,
    }

    impl EclipseEphemeris for Stub {
        fn next_solar_global(&self, julian_day: f64) -> Result<Option<SolarScanHit>> {
            self.solar_starts.borrow_mut().push(julian_day);
            if self.fail_at == Some(julian_day) {
                return Err(KerykeionError::BackendFailure("ephe failure".to_owned()));
            }
            Ok(self
                .solar
                .iter()
                .find(|hit| hit.time_maximum_jd >= julian_day - 1e-9)
                .copied())
        }

        fn next_lunar_global(&self, julian_day: f64) -> Result<Option<LunarScanHit>> {
            self.lunar_starts.borrow_mut().push(julian_day);
            if self.fail_at == Some(julian_day) {
                return Err(KerykeionError::BackendFailure("ephe failure".to_owned()));
            }
            Ok(self
                .lunar
                .iter()
                .find(|hit| hit.time_maximum_jd >= julian_day - 1e-9)
                .copied())
        }

        fn next_solar_local(
            &self,
            julian_day: f64,
            _latitude: f64,
            _longitude: f64,
        ) -> Result<Option<SolarScanHit>> {
            self.next_solar_global(julian_day)
        }

        fn next_lunar_local(
            &self,
            julian_day: f64,
            _latitude: f64,
            _longitude: f64,
        ) -> Result<Option<LunarScanHit>> {
            self.next_lunar_global(julian_day)
        }

        fn lunar_magnitudes(&self, _julian_day: f64) -> Result<(f64, f64)> {
            Ok((1.178_406, 2.261_903))
        }

        fn sun_longitude(&self, _julian_day: f64) -> Result<f64> {
            if self.longitudes_fail {
                return Err(KerykeionError::BackendFailure("no sun".to_owned()));
            }
            Ok(140.0)
        }

        fn moon_longitude(&self, _julian_day: f64) -> Result<f64> {
            if self.longitudes_fail {
                return Err(KerykeionError::BackendFailure("no moon".to_owned()));
            }
            Ok(320.0)
        }
    }

    fn stub() -> Stub {
        Stub {
            solar: vec![
                SolarScanHit {
                    kind: SolarEclipseKind::Total,
                    time_maximum_jd: 2_461_041.5,
                    magnitude: Some(1.02),
                    obscuration: Some(0.99),
                    sun_altitude: Some(45.123_456),
                    saros: None,
                    gamma: None,
                    duration_minutes: None,
                },
                SolarScanHit {
                    kind: SolarEclipseKind::Partial,
                    time_maximum_jd: 2_461_200.25,
                    magnitude: Some(0.5),
                    obscuration: Some(0.4),
                    sun_altitude: Some(10.0),
                    saros: None,
                    gamma: None,
                    duration_minutes: None,
                },
            ],
            lunar: vec![LunarScanHit {
                kind: LunarEclipseKind::Total,
                time_maximum_jd: 2_461_100.75,
                magnitude_umbral: Some(1.1),
                magnitude_penumbral: Some(2.2),
                saros: None,
            }],
            solar_starts: RefCell::default(),
            lunar_starts: RefCell::default(),
            fail_at: None,
            longitudes_fail: false,
        }
    }

    #[test]
    fn checked_timestamp_failure_propagates_from_shared_searches() {
        struct Instant {
            jd: f64,
            solar: bool,
        }
        impl EclipseEphemeris for Instant {
            fn next_solar_global(&self, _: f64) -> Result<Option<SolarScanHit>> {
                Ok(self.solar.then(|| SolarScanHit {
                    time_maximum_jd: self.jd,
                    ..stub().solar[0]
                }))
            }
            fn next_lunar_global(&self, _: f64) -> Result<Option<LunarScanHit>> {
                Ok((!self.solar).then(|| LunarScanHit {
                    time_maximum_jd: self.jd,
                    ..stub().lunar[0]
                }))
            }
            fn next_solar_local(&self, jd: f64, _: f64, _: f64) -> Result<Option<SolarScanHit>> {
                self.next_solar_global(jd)
            }
            fn next_lunar_local(&self, jd: f64, _: f64, _: f64) -> Result<Option<LunarScanHit>> {
                self.next_lunar_global(jd)
            }
            fn lunar_magnitudes(&self, _: f64) -> Result<(f64, f64)> {
                Ok((1.0, 2.0))
            }
            fn sun_longitude(&self, _: f64) -> Result<f64> {
                Ok(140.0)
            }
            fn moon_longitude(&self, _: f64) -> Result<f64> {
                Ok(320.0)
            }
        }
        for solar in [true, false] {
            for jd in [f64::NAN, f64::INFINITY, f64::MAX] {
                assert!(
                    search_global(
                        &Instant { jd, solar },
                        Some(2000),
                        1,
                        ZodiacType::Tropical,
                        None
                    )
                    .is_err()
                );
            }
            let value = search_global(
                &Instant {
                    jd: 2451545.0,
                    solar,
                },
                Some(2000),
                1,
                ZodiacType::Tropical,
                None,
            )
            .unwrap();
            let timestamp = if solar {
                &value.solar_eclipses[0].datestamp
            } else {
                &value.lunar_eclipses[0].datestamp
            };
            assert_eq!(timestamp, "2000-01-01T12:00:00Z");
        }
    }

    #[test]
    fn january_first_matches_civil_formula_for_ce_years() {
        // `swe_julday` Gregorian branch and the crate's CE civil formula
        // coincide bit-for-bit on ordinary years.
        for year in [1900, 1999, 2000, 2024, 2026, 2100] {
            assert_eq!(
                january_first_jd(year),
                crate::foundation::time::civil_julian_day(year, 1, 1, 0.0),
                "year {year}"
            );
        }
        // Spot values: 2000-01-01 12:00 UT is JD 2451545.0, so midnight is
        // half a day earlier; 2026-01-01 00:00 UT is JD 2461041.5.
        assert_eq!(january_first_jd(2000), 2_451_544.5);
        assert_eq!(january_first_jd(2026), 2_461_041.5);
    }

    #[test]
    fn global_search_shapes() {
        let provider = stub();
        let result = search_global(&provider, Some(2026), 2, ZodiacType::Tropical, None).unwrap();
        assert_eq!(*provider.solar_starts.borrow(), [2_461_041.5, 2_461_051.5]);
        assert_eq!(*provider.lunar_starts.borrow(), [2_461_041.5, 2_461_110.75]);
        assert_eq!(result.solar_eclipses.len(), 2);
        assert_eq!(result.lunar_eclipses.len(), 1);
        assert_eq!(result.latitude, None);
        assert_eq!(result.longitude, None);
        let solar = &result.solar_eclipses[0];
        assert_eq!(solar.eclipse_type, "total");
        assert_eq!(solar.maximum_jd.to_bits(), 2_461_041.5_f64.to_bits());
        // Global solar results carry no observer-dependent fields.
        assert_eq!(solar.magnitude, None);
        assert_eq!(solar.obscuration, None);
        assert_eq!(solar.sun_altitude, None);
        // Zodiac enrichment: Sun at 140° → Leo 20°.
        assert_eq!(solar.ecliptic_longitude, Some(140.0));
        assert_eq!(solar.sign.as_deref(), Some("Leo"));
        assert_eq!(solar.sign_num, Some(4));
        assert_eq!(solar.degree, Some(20.0));
        assert!(solar.datestamp.ends_with('Z'));
        assert!(solar.datestamp.contains('T'));
        // Global lunar results carry observer-independent magnitudes.
        let lunar = &result.lunar_eclipses[0];
        assert_eq!(lunar.eclipse_type, "total");
        assert_eq!(lunar.maximum_jd.to_bits(), 2_461_100.75_f64.to_bits());
        assert_eq!(lunar.magnitude_umbral, Some(1.178_406));
        assert_eq!(lunar.magnitude_penumbral, Some(2.261_903));
        // Moon at 320° → Aquarius 20°.
        assert_eq!(lunar.sign.as_deref(), Some("Aqu"));
        assert_eq!(lunar.sign_num, Some(10));
    }

    #[test]
    fn local_search_shapes() {
        let mut provider = stub();
        provider.solar[0].kind = SolarEclipseKind::Annular;
        provider.lunar[0].kind = LunarEclipseKind::Penumbral;
        let result = search_from_location(
            &provider,
            41.9,
            12.5,
            Some(2026),
            2,
            ZodiacType::Tropical,
            None,
        )
        .unwrap();
        assert_eq!(*provider.solar_starts.borrow(), [2_461_041.5, 2_461_051.5]);
        assert_eq!(*provider.lunar_starts.borrow(), [2_461_041.5, 2_461_110.75]);
        assert_eq!(result.latitude, Some(41.9));
        assert_eq!(result.longitude, Some(12.5));
        let solar = &result.solar_eclipses[0];
        assert_eq!(solar.eclipse_type, "annular");
        assert_eq!(solar.maximum_jd.to_bits(), 2_461_041.5_f64.to_bits());
        assert_eq!(solar.magnitude, Some(1.02));
        assert_eq!(solar.obscuration, Some(0.99));
        // Half-even rounding at four places (source `round(attr[5], 4)`).
        assert_eq!(solar.sun_altitude, Some(45.1235));
        assert_eq!(solar.gamma, None);
        assert_eq!(solar.duration_minutes, None);
        let lunar = &result.lunar_eclipses[0];
        assert_eq!(lunar.eclipse_type, "penumbral");
        assert_eq!(lunar.maximum_jd.to_bits(), 2_461_100.75_f64.to_bits());
        assert_eq!(lunar.magnitude_umbral, Some(1.1));
        assert_eq!(lunar.magnitude_penumbral, Some(2.2));
    }

    #[test]
    fn count_zero_returns_empty() {
        let result = search_global(&stub(), Some(2026), 0, ZodiacType::Tropical, None).unwrap();
        assert!(result.solar_eclipses.is_empty());
        assert!(result.lunar_eclipses.is_empty());
    }

    #[test]
    fn count_guard_texts() {
        assert_eq!(ensure_scannable(0).unwrap(), 0);
        assert_eq!(ensure_scannable(1000).unwrap(), 1000);
        for (count, message) in [
            (-1, "count must be non-negative"),
            (
                1001,
                "count too large (> 1000 events per eclipse type). Request fewer events per search.",
            ),
        ] {
            let error = ensure_scannable(count).unwrap_err();
            assert_eq!(
                error.kind(),
                crate::foundation::error::ErrorKind::InvalidValue
            );
            assert_eq!(error.to_string(), message);
        }
        let err = search_global(&stub(), Some(2026), -1, ZodiacType::Tropical, None).unwrap_err();
        assert_eq!(err.to_string(), "count must be non-negative");
        let err =
            search_global(&stub(), Some(2026), 1_000_001, ZodiacType::Tropical, None).unwrap_err();
        assert!(
            err.to_string().contains(
                "count too large (> 1000 events per eclipse type). Request fewer events per search."
            ),
            "{err}"
        );
    }

    #[test]
    fn coordinate_guard_texts() {
        for (latitude, rendered) in [("200", 200.0), ("-95", -95.0), ("139.69", 139.69)] {
            let err = search_from_location(
                &stub(),
                rendered,
                12.0,
                Some(2024),
                1,
                ZodiacType::Tropical,
                None,
            )
            .unwrap_err();
            assert_eq!(
                err.to_string(),
                format!(
                    "Latitude {latitude} is out of range; it must be between -90 and 90 degrees."
                )
            );
        }
        for (rendered, longitude) in [
            ("181", 181.0),
            ("-181", -181.0),
            ("NaN", f64::NAN),
            ("inf", f64::INFINITY),
        ] {
            let err = search_from_location(
                &stub(),
                41.9,
                longitude,
                Some(2024),
                0,
                ZodiacType::Tropical,
                None,
            )
            .unwrap_err();
            assert_eq!(
                err.to_string(),
                format!(
                    "Longitude {rendered} is out of range; it must be between -180 and 180 degrees."
                )
            );
        }
        let err = search_from_location(
            &stub(),
            f64::NAN,
            12.0,
            Some(2024),
            0,
            ZodiacType::Tropical,
            None,
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "Latitude NaN is out of range; it must be between -90 and 90 degrees."
        );
    }

    #[test]
    fn zodiac_guard_texts() {
        let err = crate::foundation::systems::parse_search_zodiac("Martian", None).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Unknown zodiac_type: 'Martian' (expected 'Tropical' or 'Sidereal')."
        );
        let err = search_global(&stub(), Some(2026), 1, ZodiacType::Sidereal, None).unwrap_err();
        assert!(
            err.to_string()
                .contains("sidereal_mode is required when zodiac_type='Sidereal'."),
            "{err}"
        );
        let err = search_global(
            &stub(),
            Some(2026),
            1,
            ZodiacType::Sidereal,
            Some(SiderealMode::User),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains(
                "sidereal_mode='USER' requires custom ayanamsha parameters, which EclipseFactory does not accept."
            ),
            "{err}"
        );
        let err =
            crate::foundation::systems::parse_search_zodiac("Sidereal", Some("BOGUS")).unwrap_err();
        assert!(
            err.to_string().contains("Unknown sidereal_mode: 'BOGUS'."),
            "{err}"
        );
    }

    #[test]
    fn backend_failure_aborts_with_failing_jd() {
        let mut failing = stub();
        failing.fail_at = Some(january_first_jd(2026));
        let err = search_global(&failing, Some(2026), 2, ZodiacType::Tropical, None).unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("Global solar eclipse search failed at JD 2461041.50000:"),
            "{text}"
        );
        assert!(text.contains("ephemeris range"), "{text}");
    }

    #[test]
    fn no_further_eclipse_ends_scan() {
        let empty = Stub {
            solar: vec![],
            lunar: vec![],
            ..stub()
        };
        let result = search_global(&empty, Some(2026), 3, ZodiacType::Tropical, None).unwrap();
        assert!(result.solar_eclipses.is_empty());
        assert!(result.lunar_eclipses.is_empty());
    }

    #[test]
    fn failed_longitude_degrades_to_unset_fields() {
        let mut degraded = stub();
        degraded.longitudes_fail = true;
        let result = search_global(&degraded, Some(2026), 1, ZodiacType::Tropical, None).unwrap();
        let solar = &result.solar_eclipses[0];
        assert_eq!(solar.ecliptic_longitude, None);
        assert_eq!(solar.sign, None);
        assert_eq!(solar.sign_num, None);
        assert_eq!(solar.degree, None);
        // The event itself survives.
        assert_eq!(solar.eclipse_type, "total");
    }

    #[test]
    fn classification_matrix() {
        use SolarEclipseKind as S;
        assert_eq!(SolarEclipseType::classify(S::Total).as_str(), "total");
        assert_eq!(
            SolarEclipseType::classify(S::Hybrid).as_str(),
            "annular-total"
        );
        assert_eq!(SolarEclipseType::classify(S::Annular).as_str(), "annular");
        assert_eq!(SolarEclipseType::classify(S::Partial).as_str(), "partial");
        assert_eq!(SolarEclipseType::classify(S::Other).as_str(), "unknown");
        use LunarEclipseKind as L;
        assert_eq!(LunarEclipseType::classify(L::Total).as_str(), "total");
        assert_eq!(LunarEclipseType::classify(L::Partial).as_str(), "partial");
        assert_eq!(
            LunarEclipseType::classify(L::Penumbral).as_str(),
            "penumbral"
        );
        assert_eq!(LunarEclipseType::classify(L::Other).as_str(), "unknown");
    }

    #[test]
    fn jd_to_iso_shapes() {
        // Midnight rollover shared with the predictive helper.
        assert_eq!(jd_to_iso_utc(2_451_544.5).unwrap(), "2000-01-01T00:00:00Z");
        assert_eq!(
            jd_to_iso_utc(2_461_041.5 + 12.0 / 24.0).unwrap(),
            "2026-01-01T12:00:00Z"
        );
        // 0.2 s before the MJD epoch (1858-11-17 00:00 UT) rounds up
        // across midnight instead of clamping to 23:59:59.
        assert_eq!(
            jd_to_iso_utc(2_400_000.5 - 0.2 / 86_400.0).unwrap(),
            "1858-11-17T00:00:00Z"
        );
    }

    #[test]
    fn serialization_round_trip() {
        let result = search_global(&stub(), Some(2026), 1, ZodiacType::Tropical, None).unwrap();
        let text = serde_json::to_string(&result).unwrap();
        let back: EclipseSearchResult = serde_json::from_str(&text).unwrap();
        assert_eq!(back, result);
        assert!(text.contains("\"type\":\"total\""));
    }

    #[test]
    fn optional_metadata_failure_does_not_discard_other_channels() {
        assert_eq!(optional_metadata("Saros", Ok(Some(145_i32))), Some(145));
        let gamma: Option<f64> = optional_metadata(
            "Gamma",
            Err(KerykeionError::BackendFailure(
                "metadata acquisition failed".to_owned(),
            )),
        );
        assert_eq!(gamma, None);
        assert_eq!(optional_metadata("Duration", Ok(Some(4.5))), Some(4.5));
        assert_eq!(optional_metadata::<i32>("Saros", Ok(None)), None);
    }

    #[test]
    fn engine_ids_are_swiss_neutral() {
        // The global/local service split this family consumes already has a
        // Swiss implementation behind the neutral traits; the stub proves
        // the factory never names an engine.
        let _ = EngineId::Swiss;
        let _ = GlobalSolarEclipse {
            time_maximum_jd: 0.0,
            kind: SolarEclipseKind::Total,
        };
        let _ = GlobalLunarEclipse {
            time_maximum_jd: 0.0,
            kind: LunarEclipseKind::Total,
        };
    }
}

#[cfg(test)]
mod stored_model_admission {
    use super::{EclipseSearchResult, LunarEclipse, SolarEclipse};
    use serde_json::{Value, json};

    /// Required stored labels and scalar; no event or instant is calculated.
    fn solar_document() -> Value {
        json!({"type":"owned solar label", "maximum_jd":12.5, "datestamp":"owned stamp"})
    }

    /// Lunar labels share the same unconstrained stored-text declaration.
    fn lunar_document() -> Value {
        json!({"type":"owned lunar label", "maximum_jd":12.5, "datestamp":"owned stamp"})
    }

    #[test]
    fn stored_solar_eclipse_admits_all_declared_numeric_fields() {
        let mut raw = solar_document();
        let mut expected = raw.clone();
        for (field, supplied, number) in [
            ("maximum_jd", json!("1_2.5"), 12.5),
            ("magnitude", json!(true), 1.0),
            ("obscuration", json!(false), 0.0),
            ("sun_altitude", json!(" -1.25 "), -1.25),
            ("ecliptic_longitude", json!("361.5"), 361.5),
            ("degree", json!("-2.5"), -2.5),
            ("gamma", json!("1_0"), 10.0),
            ("duration_minutes", json!("2.5e1"), 25.0),
        ] {
            raw[field] = supplied;
            expected[field] = json!(number);
        }
        for (field, supplied, number) in [
            ("sign_num", json!("-1"), -1_i64),
            ("saros", json!("2147483648"), 2_147_483_648),
            ("inex", json!("9007199254740993"), 9_007_199_254_740_993),
        ] {
            raw[field] = supplied;
            expected[field] = json!(number);
        }
        raw["sign"] = json!("free sign label");
        expected["sign"] = raw["sign"].clone();
        let model: SolarEclipse = serde_json::from_value(raw).unwrap();
        assert_eq!(serde_json::to_value(&model).unwrap(), expected);
        assert_eq!(
            serde_json::from_value::<SolarEclipse>(expected).unwrap(),
            model
        );
    }

    #[test]
    fn stored_lunar_eclipse_admits_all_declared_numeric_fields() {
        let mut raw = lunar_document();
        let mut expected = raw.clone();
        for (field, supplied, number) in [
            ("maximum_jd", json!("1_2.5"), 12.5),
            ("magnitude_umbral", json!(false), 0.0),
            ("magnitude_penumbral", json!(true), 1.0),
            ("ecliptic_longitude", json!("-1.25"), -1.25),
            ("degree", json!(" 3.5e1 "), 35.0),
        ] {
            raw[field] = supplied;
            expected[field] = json!(number);
        }
        for (field, supplied, number) in [
            ("sign_num", json!("300"), 300_i64),
            ("saros", json!("-2147483649"), -2_147_483_649),
            ("inex", json!("9007199254740993"), 9_007_199_254_740_993),
        ] {
            raw[field] = supplied;
            expected[field] = json!(number);
        }
        raw["sign"] = json!("another free sign");
        expected["sign"] = raw["sign"].clone();
        let model: LunarEclipse = serde_json::from_value(raw).unwrap();
        assert_eq!(serde_json::to_value(&model).unwrap(), expected);
        assert_eq!(
            serde_json::from_value::<LunarEclipse>(expected).unwrap(),
            model
        );
    }

    #[test]
    fn stored_eclipse_result_retains_order_free_text_and_nested_scalars() {
        let mut solar = solar_document();
        solar["maximum_jd"] = json!("12.5");
        solar["sign_num"] = json!("300");
        let mut lunar = lunar_document();
        lunar["maximum_jd"] = json!(false);
        lunar["saros"] = json!("-2147483649");
        let raw = json!({
            "solar_eclipses":[solar.clone(),solar], "lunar_eclipses":[lunar],
            "latitude":" 9_1.5 ", "longitude":true
        });
        let result: EclipseSearchResult = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(result.solar_eclipses.len(), 2);
        assert_eq!(result.solar_eclipses[0], result.solar_eclipses[1]);
        assert_eq!(result.solar_eclipses[0].eclipse_type, "owned solar label");
        assert_eq!(result.lunar_eclipses[0].eclipse_type, "owned lunar label");
        assert_eq!(result.lunar_eclipses[0].datestamp, "owned stamp");
        assert_eq!(result.latitude, Some(91.5));
        assert_eq!(result.longitude, Some(1.0));
        assert_eq!(
            result,
            crate::foundation::model_validation::document::numeric_fields(&raw).unwrap()
        );
        let canonical = serde_json::to_value(&result).unwrap();
        assert_eq!(canonical["solar_eclipses"][0]["sign_num"], json!(300));
        assert_eq!(
            canonical["lunar_eclipses"][0]["saros"],
            json!(-2147483649_i64)
        );
        assert_eq!(
            serde_json::from_value::<EclipseSearchResult>(canonical).unwrap(),
            result
        );
    }

    #[test]
    fn stored_eclipse_models_keep_required_null_defaults_and_checked_errors() {
        let solar = solar_document();
        let lunar = lunar_document();
        let empty = json!({"solar_eclipses":[],"lunar_eclipses":[]});
        assert_eq!(
            serde_json::to_value(serde_json::from_value::<SolarEclipse>(solar.clone()).unwrap())
                .unwrap(),
            solar
        );
        assert_eq!(
            serde_json::to_value(serde_json::from_value::<LunarEclipse>(lunar.clone()).unwrap())
                .unwrap(),
            lunar
        );
        let empty_model: EclipseSearchResult = serde_json::from_value(empty.clone()).unwrap();
        assert!(empty_model.solar_eclipses.is_empty() && empty_model.lunar_eclipses.is_empty());
        assert!(empty_model.latitude.is_none() && empty_model.longitude.is_none());
        for (base, fields, decode) in [
            (&solar, &["type", "maximum_jd", "datestamp"][..], 0),
            (&lunar, &["type", "maximum_jd", "datestamp"][..], 1),
            (&empty, &["solar_eclipses", "lunar_eclipses"][..], 2),
        ] {
            for field in fields {
                let decode_error = |value| match decode {
                    0 => serde_json::from_value::<SolarEclipse>(value).unwrap_err(),
                    1 => serde_json::from_value::<LunarEclipse>(value).unwrap_err(),
                    _ => serde_json::from_value::<EclipseSearchResult>(value).unwrap_err(),
                };
                let mut missing = (*base).clone();
                missing.as_object_mut().unwrap().remove(*field);
                assert!(decode_error(missing).to_string().contains(*field));
                let mut null = (*base).clone();
                null[*field] = Value::Null;
                let _ = decode_error(null);
            }
        }
        for (base, optional, solar_kind) in [
            (
                &solar,
                &[
                    "magnitude",
                    "obscuration",
                    "sun_altitude",
                    "ecliptic_longitude",
                    "sign",
                    "sign_num",
                    "degree",
                    "saros",
                    "inex",
                    "gamma",
                    "duration_minutes",
                ][..],
                true,
            ),
            (
                &lunar,
                &[
                    "magnitude_umbral",
                    "magnitude_penumbral",
                    "ecliptic_longitude",
                    "sign",
                    "sign_num",
                    "degree",
                    "saros",
                    "inex",
                ][..],
                false,
            ),
        ] {
            let mut nulls = (*base).clone();
            for field in optional {
                nulls[*field] = Value::Null;
            }
            let canonical = if solar_kind {
                serde_json::to_value(serde_json::from_value::<SolarEclipse>(nulls).unwrap())
                    .unwrap()
            } else {
                serde_json::to_value(serde_json::from_value::<LunarEclipse>(nulls).unwrap())
                    .unwrap()
            };
            assert_eq!(&canonical, base);
            for field in ["sign_num", "saros", "inex"] {
                for integer in [i64::MIN, i64::MAX] {
                    let mut wide = (*base).clone();
                    wide[field] = json!(integer.to_string());
                    let canonical = if solar_kind {
                        serde_json::to_value(serde_json::from_value::<SolarEclipse>(wide).unwrap())
                            .unwrap()
                    } else {
                        serde_json::to_value(serde_json::from_value::<LunarEclipse>(wide).unwrap())
                            .unwrap()
                    };
                    assert_eq!(canonical[field], json!(integer));
                }
                for invalid in [
                    json!("1.25"),
                    json!(1.25),
                    json!([]),
                    json!("9223372036854775808"),
                ] {
                    let mut document = (*base).clone();
                    document[field] = invalid;
                    assert!(if solar_kind {
                        serde_json::from_value::<SolarEclipse>(document).is_err()
                    } else {
                        serde_json::from_value::<LunarEclipse>(document).is_err()
                    });
                }
            }
        }
        for (field, invalid) in [
            ("maximum_jd", json!("bad")),
            ("type", json!(true)),
            ("datestamp", json!(1)),
            ("sign", json!(false)),
        ] {
            let mut solar = solar.clone();
            solar[field] = invalid.clone();
            let mut lunar = lunar.clone();
            lunar[field] = invalid;
            assert!(serde_json::from_value::<SolarEclipse>(solar).is_err());
            assert!(serde_json::from_value::<LunarEclipse>(lunar).is_err());
        }
        let result: EclipseSearchResult = serde_json::from_value(
            json!({"solar_eclipses":[],"lunar_eclipses":[],"latitude":null,"longitude":null}),
        )
        .unwrap();
        assert_eq!(serde_json::to_value(result).unwrap(), empty);
        for field in ["latitude", "longitude"] {
            let mut invalid = empty.clone();
            invalid[field] = json!("bad");
            assert!(serde_json::from_value::<EclipseSearchResult>(invalid).is_err());
        }
    }
}
