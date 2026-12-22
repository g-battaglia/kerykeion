//! Typed planetary-return configuration, crossing searches and subject recasts.
//!
//! Longitudes are degrees and Julian Days are UT. ISO entries order the actual
//! returned chart at whole-second resolution; civil-date entries are inclusive.
//! Native crossing services and the existing neutral position-read fallback use
//! the same refinement and subject request on the CLI and Python boundaries.

mod chart;
pub use chart::{
    ResolvedReturnLocation, ReturnConfiguration, ReturnEnrichments, ReturnLocationInput,
    ReturnRecast, ReturnSearch, missing_online_place, resolve_configuration, resolve_location,
};
pub use search::settled_with as settled_return_with;
mod search;
/// Admit an inclusive UTC-midnight date with the return family's error order.
/// Invalid month/day/year values return the existing application diagnostics.
pub fn return_date_seed(year: i32, month: i32, day: i32, solar: bool) -> Result<f64> {
    search::date_seed(year, month, day, solar)
}

#[cfg(test)]
use chrono::DateTime;
#[cfg(test)]
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::backend::{EphemerisBackend, PositionRequest, PositionService, ReturnCrossingRequest};
use crate::configuration::settings::{BodyId, standard_body_id};
#[cfg(test)]
use crate::foundation::angles::julian_day_from_utc;
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::{BaseSubject, Subject};
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::{Perspective, SiderealMode};
use crate::foundation::time::civil_days_in_month;
use crate::subjects::subject::BirthData;

// ---------------------------------------------------------------------------
// Return type and subject model
// ---------------------------------------------------------------------------

/// Which return a [`ReturnSubject`] chart was cast for.
///
/// Spellings match the source `ReturnType` literal exactly
/// (`"Lunar_Node_Crossing"`, not `"LunarNodeCrossing"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReturnType {
    /// The Sun back to its natal longitude.
    Solar,
    /// The Moon back to its natal longitude.
    Lunar,
    /// A planet back to its natal heliocentric longitude.
    Heliocentric,
    /// The Moon crossing its own node (latitude zero).
    ///
    /// The `serde` spelling is the source `ReturnType` literal
    /// (`"Lunar_Node_Crossing"`); without the rename the derived impl would
    /// emit the Rust variant name `"LunarNodeCrossing"`, which no pinned
    /// payload carries.
    #[serde(rename = "Lunar_Node_Crossing")]
    LunarNodeCrossing,
}

impl ReturnType {
    /// Canonical source spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            ReturnType::Solar => "Solar",
            ReturnType::Lunar => "Lunar",
            ReturnType::Heliocentric => "Heliocentric",
            ReturnType::LunarNodeCrossing => "Lunar_Node_Crossing",
        }
    }

    /// Parse any of the four source spellings.
    ///
    /// ```rust
    /// use kerykeion_core::techniques::returns::ReturnType;
    /// for name in ["Solar", "Lunar", "Heliocentric", "Lunar_Node_Crossing"] {
    ///     assert_eq!(ReturnType::parse(name).unwrap().as_str(), name);
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim
    /// source text for anything else.
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "Solar" => Ok(ReturnType::Solar),
            "Lunar" => Ok(ReturnType::Lunar),
            "Heliocentric" => Ok(ReturnType::Heliocentric),
            "Lunar_Node_Crossing" => Ok(ReturnType::LunarNodeCrossing),
            _ => Err(KerykeionError::InvalidConfiguration(format!(
                "Invalid return type {value}. Use 'Solar' or 'Lunar'."
            ))),
        }
    }

    /// Parse the narrow Solar/Lunar set accepted by the geocentric entries.
    ///
    /// Heliocentric and node crossings have dedicated methods and are
    /// rejected here with the same verbatim text the source raises.
    ///
    /// ```rust
    /// use kerykeion_core::techniques::returns::ReturnType;
    /// assert_eq!(ReturnType::parse_solar_lunar("Solar").unwrap(), ReturnType::Solar);
    /// assert!(ReturnType::parse_solar_lunar("Heliocentric").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim
    /// source text for anything but `"Solar"`/`"Lunar"`.
    pub fn parse_solar_lunar(value: &str) -> Result<Self> {
        match value {
            "Solar" => Ok(ReturnType::Solar),
            "Lunar" => Ok(ReturnType::Lunar),
            _ => Err(KerykeionError::InvalidConfiguration(format!(
                "Invalid return type {value}. Use 'Solar' or 'Lunar'."
            ))),
        }
    }
}

impl std::fmt::Display for ReturnType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Translation key and English default for an optional return type.
///
/// Port of `settings.config_constants.return_label_keys`, which reads the
/// type with `getattr(subject, "return_type", None)` rather than behind an
/// `isinstance` gate: the four known types map to their panel labels and
/// anything else — including `None` (a subject that is not a return at
/// all) — falls through to the neutral `"Return"` instead of borrowing
/// the lunar label. A `PlanetReturnModel` always carries one of the four
/// keyed types, so the fall-through is reached only by a duck-typed
/// subject or by a future `ReturnType` spelling; in typed Rust the latter
/// is unspellable and the former arrives as `None`.
///
/// `Return` is the key every language pack already ships, which the
/// house-comparison grid renders in the same drawing; translated labels
/// use the English defaults.
///
/// ```rust
/// use kerykeion_core::techniques::returns::{ReturnType, return_label_keys};
/// assert_eq!(return_label_keys(Some(ReturnType::Solar)), ("solar_return", "Solar Return"));
/// assert_eq!(return_label_keys(Some(ReturnType::LunarNodeCrossing)), ("node_return", "Node Return"));
/// assert_eq!(return_label_keys(None), ("Return", "Return"));
/// ```
pub fn return_label_keys(return_type: Option<ReturnType>) -> (&'static str, &'static str) {
    match return_type {
        Some(ReturnType::Solar) => ("solar_return", "Solar Return"),
        Some(ReturnType::Lunar) => ("lunar_return", "Lunar Return"),
        Some(ReturnType::Heliocentric) => ("heliocentric_return", "Heliocentric Return"),
        Some(ReturnType::LunarNodeCrossing) => ("node_return", "Node Return"),
        None => ("Return", "Return"),
    }
}

/// A canonical return chart with its actual optional base metadata.
///
/// All supplied points/configuration remain stored once in the shared subject
/// body. Optional place/instant fields stay absent and no natal civil fields
/// are serialized. Calculating producers move their real recast data into this
/// base; admitting a model never recasts or fills a location/instant.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReturnSubject {
    /// Stored base fields, including actual optional place and instant metadata.
    #[serde(flatten)]
    pub subject: Box<BaseSubject>,
    /// Which return this chart was cast for.
    pub return_type: ReturnType,
}

impl<'de> Deserialize<'de> for ReturnSubject {
    /// Decode raw input through the actual base schema before attaching kind.
    ///
    /// Reading input Value avoids Serde's outer flatten buffer erasing requested
    /// field types. The shared numeric reader receives the original document;
    /// no normalized live model is serialized or projected through another DTO.
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        use serde::de::Error;
        let raw = serde_json::Value::deserialize(deserializer)?;
        let subject: Box<BaseSubject> =
            crate::foundation::model_validation::document::numeric_fields(&raw)
                .map_err(D::Error::custom)?;
        let kind = raw
            .get("return_type")
            .ok_or_else(|| D::Error::missing_field("return_type"))?;
        let return_type = ReturnType::deserialize(kind).map_err(D::Error::custom)?;
        Ok(Self {
            subject,
            return_type,
        })
    }
}

impl ReturnSubject {
    /// Read the stored Julian Day only where a return search requires it.
    ///
    /// Model admission permits an absent instant. Search/recast operations that
    /// perform Julian-Day arithmetic must obtain this checked input first;
    /// no location or timestamp is inferred from another field.
    ///
    /// # Errors
    /// Returns [`KerykeionError::InvalidConfiguration`] when no Julian Day was supplied.
    pub fn require_julian_day(&self) -> Result<f64> {
        self.subject.julian_day.ok_or_else(|| {
            KerykeionError::InvalidConfiguration("return search requires julian_day".into())
        })
    }

    /// Absolute longitude of a calculated point by name.
    pub fn point_longitude(&self, point: AstrologicalPoint) -> Option<f64> {
        self.subject.point_longitude(point)
    }

    /// Calculated point by name.
    pub fn point(
        &self,
        point: AstrologicalPoint,
    ) -> Option<&crate::foundation::models::ChartPoint> {
        self.subject.point(point)
    }
}

/// Deserialize a canonical `PlanetReturnModel` document.
///
/// Raw pre-a88 cusp derivation precedes decoding, followed by the existing group
/// and ayanamsa validators. Optional place/instant values remain absent; ISO text
/// is not parsed and Source-unknown civil extras are ignored by the base schema.
/// This admission path performs no chart, location or calendar calculation.
///
/// # Errors
/// Returns existing canonical object, derivation, field and model-validation
/// errors. Required configuration and house fields retain their declarations.
pub fn return_subject_from_model_document(document: &serde_json::Value) -> Result<ReturnSubject> {
    return_subject_from_model_document_with(document, |prepared| {
        serde_json::from_value(prepared)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))
    })
}

/// Decode the canonical base through selected scalar admission and storage.
///
/// Raw legacy-cusp derivation runs before decoding; borrowed group/ayanamsa
/// checks then inspect the actual base owner. The result stays boxed when the
/// decoder selects a box. No ISO parsing, civil inference or placeholder data
/// is needed to represent a valid dateless/locationless return.
///
/// # Errors
/// Propagates canonical derivation, decoder and ordered model-check errors.
pub fn return_subject_from_model_document_with<T: std::borrow::Borrow<ReturnSubject>>(
    document: &serde_json::Value,
    decode: impl FnOnce(serde_json::Value) -> Result<T>,
) -> Result<T> {
    return_subject_from_ordered_model_document_with(document, None, decode)
}

/// Retain the original ordered return input through the same selected decoder.
/// Field diagnostics use the prepared before-validator value; model-after errors
/// use the original supplied operand, including ignored civil extras.
pub(crate) fn return_subject_from_ordered_model_document_with<
    T: std::borrow::Borrow<ReturnSubject>,
>(
    document: &serde_json::Value,
    ordered: Option<&crate::foundation::json::Value>,
    decode: impl FnOnce(serde_json::Value) -> Result<T>,
) -> Result<T> {
    if !document.is_object() {
        crate::foundation::model_validation::document::validate_subject_fields_ordered(
            document,
            document,
            crate::foundation::model_validation::document::SubjectModel::Return,
            ordered,
            ordered,
        )?;
    }
    let (prepared, prepared_ordered) =
        crate::subjects::subject::prepare_subject_model_document(document, ordered)?;
    crate::foundation::model_validation::document::validate_subject_fields_ordered(
        &prepared,
        document,
        crate::foundation::model_validation::document::SubjectModel::Return,
        prepared_ordered.as_ref(),
        ordered,
    )?;
    let returned = decode(prepared)?;
    crate::subjects::subject::check_subject_model(&returned.borrow().subject)?;
    Ok(returned)
}

// ---------------------------------------------------------------------------
// Location and factory configuration
// ---------------------------------------------------------------------------

/// Return-chart location (offline coordinates).
///
/// `city`/`nation` are metadata only; the chart is cast from `lng`/`lat`
/// `tz_str` (plus `altitude` for topocentric charts).
#[derive(Debug, Clone, PartialEq)]
pub struct ReturnLocation {
    /// Geographic longitude, east-positive degrees.
    pub lng: f64,
    /// Geographic latitude, north-positive degrees.
    pub lat: f64,
    /// IANA timezone key of the return location.
    pub tz_str: String,
    /// City name metadata.
    pub city: Option<String>,
    /// Nation code metadata.
    pub nation: Option<String>,
    /// Altitude above sea level, metres (topocentric charts).
    pub altitude: Option<f64>,
}

impl ReturnLocation {
    /// Offline location: coordinates and timezone are all required.
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim
    /// source text when any of them is missing.
    pub fn offline(
        lng: Option<f64>,
        lat: Option<f64>,
        tz_str: Option<&str>,
        city: Option<String>,
        nation: Option<String>,
        altitude: Option<f64>,
    ) -> Result<Self> {
        let (Some(lng), Some(lat), Some(tz_str)) = (lng, lat, tz_str) else {
            return Err(KerykeionError::InvalidConfiguration(
                "You need to set the coordinates and timezone if you want to use the offline mode!"
                    .to_owned(),
            ));
        };
        if tz_str.is_empty() {
            return Err(KerykeionError::InvalidConfiguration(
                "You need to set the coordinates and timezone if you want to use the offline mode!"
                    .to_owned(),
            ));
        }
        Ok(ReturnLocation {
            lng,
            lat,
            tz_str: tz_str.to_owned(),
            city,
            nation,
            altitude,
        })
    }
}

/// Enrichment flags forwarded to the return chart.
///
/// `None` fixed stars inherit the natal star names; the boolean flags are
/// additive over what the natal already carries (a return never computes
/// less than its own natal). `nakshatra_ayanamsa = Some(None)` explicitly
/// selects the legacy uncorrected division; leave it `None` to inherit.
/// Gauquelin and local-space enrichments already present in the natal are
/// inherited automatically by the factory; this options type does not yet
/// expose an explicit switch to enable them on a natal that lacked them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReturnOptions {
    /// Catalog fixed stars for the return chart (`None` inherits natal).
    pub active_fixed_stars: Option<Vec<String>>,
    /// Compute essential dignities (or inherit from the natal).
    pub calculate_dignities: bool,
    /// Compute nakshatras (or inherit from the natal).
    pub calculate_nakshatra: bool,
    /// Ayanamsa rotating non-sidereal longitudes for nakshatras
    /// (`Some(None)` forces the legacy division; `None` inherits).
    pub nakshatra_ayanamsa: Option<Option<SiderealMode>>,
}

/// Planetary return factory: natal subject plus return location.
///
/// Mirrors `PlanetaryReturnFactory` (offline mode). Build with
/// [`ReturnFactory::new`], then call the `next_*` search entries with a
/// backend implementing [`PositionService`] (see [`BackendReturns`]).
#[derive(Debug, Clone)]
pub struct ReturnFactory {
    natal: Subject,
    location: ReturnLocation,
    active_fixed_stars: Option<Vec<String>>,
    calculate_dignities: bool,
    calculate_nakshatra: bool,
    /// Recompute the diurnal sectors when the natal carries a sector ring.
    calculate_gauquelin: bool,
    /// Recompute nutation words when the natal carries them (instant-only,
    /// so the return chart at its own instant re-reads them, like the
    /// pin's `calculate_nutation or (subject.nutation is not None)`).
    calculate_nutation: bool,
    /// Recompute horizon geometry when any natal point carries an azimuth.
    /// Scan all available points, including axes, not just planets.
    calculate_local_space: bool,
    nakshatra_ayanamsa: Option<SiderealMode>,
    custom_ayanamsa_t0: Option<f64>,
    custom_ayanamsa_ayan_t0: Option<f64>,
}

impl ReturnFactory {
    /// Build the factory, inferring enrichment from the natal subject.
    ///
    /// A populated Gauquelin ring enables sector recomputation at the return
    /// instant/location. Any selected available point with an azimuth enables local-space
    /// recomputation, including a selected axis-only natal. A populated natal
    /// `nutation` block enables the nutation re-read at the return instant
    /// (the pin's `calculate_nutation or (subject.nutation is not None)`).
    /// Values are never copied from the birth observer into the return chart.
    ///
    /// # Errors
    ///
    /// * `online = true` → [`KerykeionError::UnsupportedCapability`]; use
    ///   [`resolve_location`] first and pass its resolved location offline.
    /// * `USER` sidereal natal without both epoch parameters, or a `USER`
    ///   nakshatra ayanamsa that would actually be cast without them →
    ///   [`KerykeionError::InvalidConfiguration`] with the verbatim source
    ///   texts.
    pub fn new(
        natal: Subject,
        location: ReturnLocation,
        online: bool,
        options: ReturnOptions,
    ) -> Result<Self> {
        chart::initialize(natal, location, online, options)
    }

    /// Natal subject the returns are calculated for.
    pub fn natal(&self) -> &Subject {
        &self.natal
    }

    /// Configured return location.
    pub fn location(&self) -> &ReturnLocation {
        &self.location
    }

    // -- solar / lunar ----------------------------------------------------

    /// Next (or previous, with `backwards`) Solar/Lunar return after an ISO
    /// seed, ordered at the reporting second like the source.
    ///
    /// "After" (or "before", with `backwards`) is decided at the whole
    /// second — the resolution return instants are reported at — so the
    /// instant of a return this factory reported is itself a valid seed
    /// for the following (or preceding) return.
    ///
    /// # Errors
    ///
    /// Verbatim source failures: bad `return_type`, malformed ISO, seed at
    /// the civil-range edge, unsupported perspectives, missing natal
    /// Sun/Moon, BCE instants and ephemeris-range failures.
    pub fn next_return_from_iso<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        iso_formatted_time: &str,
        return_type: &str,
        backwards: bool,
    ) -> Result<ReturnSubject> {
        let search = ReturnSearch::SolarLunar(return_type.into());
        chart::from_iso(self, backend, iso_formatted_time, &search, backwards)
    }

    /// First Solar/Lunar return on or after a calendar date (UTC midnight,
    /// inclusive: a return in the date's first second is that date's).
    ///
    /// Lunar returns recur roughly every 27.3 days, so several can fall in
    /// one month — seed from mid-month to reach the later ones.
    ///
    /// # Errors
    ///
    /// Verbatim source failures: bad month/day/year, bad `return_type`,
    /// and the same search failures as [`ReturnFactory::next_return_from_iso`].
    pub fn next_return_from_date<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        year: i32,
        month: u8,
        day: u8,
        return_type: &str,
        backwards: bool,
    ) -> Result<ReturnSubject> {
        let search = ReturnSearch::SolarLunar(return_type.into());
        chart::from_date(self, backend, (year, month, day), &search, backwards)
    }

    /// First Solar/Lunar return on or after January 1st of `year` (UTC).
    ///
    /// The seed is the year's inclusive midnight: a return in the year's
    /// first second is that year's return (unlike the ISO entry point,
    /// whose seed's own second is excluded so a reported instant steps).
    /// The source deprecates this in favour of `next_return_from_date`;
    /// it is kept here as a plain method (no runtime warning).
    ///
    /// # Errors
    ///
    /// See [`ReturnFactory::next_return_from_date`].
    pub fn next_return_from_year<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        year: i32,
        return_type: &str,
    ) -> Result<ReturnSubject> {
        self.next_return_from_date(backend, year, 1, 1, return_type, false)
    }

    /// First Solar/Lunar return on or after the first of `month`/`year`.
    ///
    /// The source deprecates this in favour of `next_return_from_date`;
    /// it is kept here as a plain method (no runtime warning).
    ///
    /// # Errors
    ///
    /// See [`ReturnFactory::next_return_from_date`].
    pub fn next_return_from_month_and_year<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        year: i32,
        month: u8,
        return_type: &str,
    ) -> Result<ReturnSubject> {
        self.next_return_from_date(backend, year, month, 1, return_type, false)
    }

    // -- heliocentric -----------------------------------------------------

    /// Next (or previous) heliocentric return of `planet_name` from a
    /// Julian Day seed, taken as given.
    ///
    /// The target is the natal heliocentric longitude, read in the natal
    /// zodiac/sidereal frame: a sidereal natal is searched in sidereal
    /// heliocentric longitude (the frame flag is honoured, so the search
    /// tracks the drifting ayanamsa — not masked out — like the source).
    /// The solver answer is settled by bisection ±60 s around it: the
    /// source solver converges to 0.001″, which is seconds of a slow
    /// body's motion, while no second crossing can hide in that window
    /// (the shortest heliocentric period is Mercury's 88 days). A
    /// backward search additionally re-checks the second before the seed,
    /// and runs on every backend (the source backward solver needs
    /// libephemeris). The source missing-Julian-Day guard for dateless
    /// subjects is type-level here: [`Subject`] always carries its
    /// `julian_day`.
    ///
    /// # Errors
    ///
    /// Verbatim source failures: unknown planet, `Sun`/`Moon` (no
    /// heliocentric return exists for them) and ephemeris-range failures.
    pub fn next_heliocentric_return<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        planet_name: &str,
        start_jd: f64,
        backwards: bool,
    ) -> Result<ReturnSubject> {
        let search = ReturnSearch::Heliocentric(planet_name.into());
        chart::search(self, backend, start_jd, &search, backwards)
    }

    /// Heliocentric return searching from an ISO seed, ordered at the
    /// reporting second like the source.
    ///
    /// Mirrors [`ReturnFactory::next_return_from_iso`]: the instant of a
    /// crossing this factory reported is itself a valid seed for the
    /// following (or, with `backwards`, the preceding) crossing.
    ///
    /// # Errors
    ///
    /// See [`ReturnFactory::next_heliocentric_return`] plus malformed ISO
    /// seeds and civil-range edges.
    pub fn next_heliocentric_return_from_iso<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        planet_name: &str,
        iso_formatted_time: &str,
        backwards: bool,
    ) -> Result<ReturnSubject> {
        let search = ReturnSearch::Heliocentric(planet_name.into());
        chart::from_iso(self, backend, iso_formatted_time, &search, backwards)
    }

    /// First heliocentric return on or after January 1st of `year` (UTC).
    ///
    /// Mirrors [`ReturnFactory::next_return_from_year`] (Solar/Lunar).
    ///
    /// # Errors
    ///
    /// See [`ReturnFactory::next_heliocentric_return`].
    pub fn next_heliocentric_return_from_year<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        planet_name: &str,
        year: i32,
    ) -> Result<ReturnSubject> {
        let search = ReturnSearch::Heliocentric(planet_name.into());
        chart::from_year(self, backend, year, &search)
    }

    /// First heliocentric return on or after a calendar date (UTC).
    ///
    /// Mirrors [`ReturnFactory::next_return_from_date`] (Solar/Lunar):
    /// the seed is the date's inclusive UTC midnight.
    ///
    /// # Errors
    ///
    /// See [`ReturnFactory::next_heliocentric_return`].
    pub fn next_heliocentric_return_from_date<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        planet_name: &str,
        year: i32,
        month: u8,
        day: u8,
        backwards: bool,
    ) -> Result<ReturnSubject> {
        let search = ReturnSearch::Heliocentric(planet_name.into());
        chart::from_date(self, backend, (year, month, day), &search, backwards)
    }

    // -- lunar node -------------------------------------------------------

    /// Next (or previous) lunar-node crossing from a Julian Day seed.
    ///
    /// The crossing is the Moon's ecliptic latitude passing through zero,
    /// which is zodiac-independent (see [`ReturnEphemeris::moon_latitude`]:
    /// the plain geocentric session, no topocentric parallax — like the
    /// source's default session). A backward search re-checks the second
    /// before the seed against the solver's dead band (~22 ms in the
    /// source), and runs on every backend (the source backward solver
    /// needs libephemeris).
    ///
    /// # Errors
    ///
    /// Ephemeris-range failures surface with the verbatim source text.
    pub fn next_lunar_node_crossing<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        start_jd: f64,
        backwards: bool,
    ) -> Result<ReturnSubject> {
        chart::search(self, backend, start_jd, &ReturnSearch::LunarNode, backwards)
    }

    /// Lunar-node crossing searching from an ISO seed, ordered at the
    /// reporting second like the source.
    ///
    /// Mirrors [`ReturnFactory::next_return_from_iso`]: the instant of a
    /// crossing this factory reported is itself a valid seed for the
    /// following (or, with `backwards`, the preceding) crossing.
    ///
    /// # Errors
    ///
    /// Malformed ISO seeds and civil-range edges plus
    /// [`ReturnFactory::next_lunar_node_crossing`] failures.
    pub fn next_lunar_node_crossing_from_iso<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        iso_formatted_time: &str,
        backwards: bool,
    ) -> Result<ReturnSubject> {
        let search = ReturnSearch::LunarNode;
        chart::from_iso(self, backend, iso_formatted_time, &search, backwards)
    }

    /// First lunar-node crossing on or after January 1st of `year` (UTC).
    ///
    /// Mirrors [`ReturnFactory::next_return_from_year`] (Solar/Lunar).
    ///
    /// # Errors
    ///
    /// See [`ReturnFactory::next_lunar_node_crossing`].
    pub fn next_lunar_node_crossing_from_year<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        year: i32,
    ) -> Result<ReturnSubject> {
        chart::from_year(self, backend, year, &ReturnSearch::LunarNode)
    }

    /// First lunar-node crossing on or after a calendar date (UTC).
    ///
    /// Mirrors [`ReturnFactory::next_return_from_date`] (Solar/Lunar):
    /// the seed is the date's inclusive UTC midnight.
    ///
    /// # Errors
    ///
    /// See [`ReturnFactory::next_lunar_node_crossing`].
    pub fn next_lunar_node_crossing_from_date<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        year: i32,
        month: u8,
        day: u8,
        backwards: bool,
    ) -> Result<ReturnSubject> {
        let search = ReturnSearch::LunarNode;
        chart::from_date(self, backend, (year, month, day), &search, backwards)
    }

    // -- internals --------------------------------------------------------

    /// Session-frame [`ReturnCrossingRequest`] for a native solver search.
    ///
    /// Carries the natal zodiac/sidereal frame, the natal perspective
    /// (topocentric searches use the RETURN observer, like
    /// [`BackendReturns::for_session`]) and the sought longitude; the
    /// heliocentric search drops the observer and centers on the Sun, like
    /// [`BackendReturns::for_heliocentric`]. `target` is unused for node
    /// searches (latitude zero is the target) but still carried.
    fn crossing_request(
        &self,
        target: f64,
        seed_jd: f64,
        backwards: bool,
        heliocentric: bool,
    ) -> ReturnCrossingRequest {
        let (perspective, observer) = if heliocentric {
            (Perspective::Heliocentric, None)
        } else if self.natal.perspective_type == Perspective::Topocentric {
            (
                Perspective::Topocentric,
                Some((
                    self.location.lng,
                    self.location.lat,
                    self.location.altitude.unwrap_or(0.0),
                )),
            )
        } else {
            (self.natal.perspective_type, None)
        };
        ReturnCrossingRequest {
            julian_day: seed_jd,
            target_longitude: target,
            zodiac: self.natal.zodiac_type,
            sidereal: self.natal.sidereal_mode,
            custom_ayanamsa_t0: self.natal.custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0: self.natal.custom_ayanamsa_ayan_t0,
            perspective,
            observer,
            backwards,
        }
    }
}

// ---------------------------------------------------------------------------
// Ephemeris reads in the session frame
// ---------------------------------------------------------------------------

/// Longitude/latitude reads behind the return searches.
///
/// All reads run in the factory's session frame: the natal zodiac and
/// sidereal mode, the natal perspective (topocentric searches use the
/// RETURN observer), and — for [`BackendReturns::for_heliocentric`] — the
/// heliocentric frame. The domain search consumes these; no vendor
/// crossing solver is bound (see the module docs).
pub trait ReturnEphemeris {
    /// Natal-frame Sun longitude and speed at `julian_day` (UT).
    fn sun_longitude(&self, julian_day: f64) -> Result<(f64, f64)>;
    /// Natal-frame Moon longitude and speed at `julian_day` (UT).
    fn moon_longitude(&self, julian_day: f64) -> Result<(f64, f64)>;
    /// Moon ecliptic latitude at `julian_day` (UT), degrees.
    fn moon_latitude(&self, julian_day: f64) -> Result<f64>;
    /// Heliocentric longitude and speed of `body` at `julian_day` (UT).
    fn helio_longitude(&self, body: AstrologicalPoint, julian_day: f64) -> Result<(f64, f64)>;
}

/// [`ReturnEphemeris`] over a neutral [`PositionService`] backend.
pub struct BackendReturns<'a, B: PositionService + ?Sized> {
    backend: &'a B,
    zodiac: ZodiacType,
    sidereal: Option<SiderealMode>,
    custom_t0: Option<f64>,
    custom_ayan_t0: Option<f64>,
    perspective: Perspective,
    observer: Option<(f64, f64, f64)>,
    helio_only: bool,
}

impl<'a, B: PositionService + ?Sized> BackendReturns<'a, B> {
    /// Session-frame reads for solar/lunar/node searches.
    ///
    /// Exposed so adapter crates and integration tests can drive the
    /// search over any [`PositionService`] backend.
    pub fn for_session(backend: &'a B, natal: &Subject, location: &ReturnLocation) -> Self {
        let observer = if natal.perspective_type == Perspective::Topocentric {
            Some((location.lng, location.lat, location.altitude.unwrap_or(0.0)))
        } else {
            None
        };
        BackendReturns {
            backend,
            zodiac: natal.zodiac_type,
            sidereal: natal.sidereal_mode,
            custom_t0: natal.custom_ayanamsa_t0,
            custom_ayan_t0: natal.custom_ayanamsa_ayan_t0,
            perspective: natal.perspective_type,
            observer,
            helio_only: false,
        }
    }

    /// Heliocentric-frame reads (zodiac/sidereal kept, observer dropped).
    ///
    /// Keeping the sidereal frame means the search tracks the drifting
    /// ayanamsa down to the true sidereal return (the source honours the
    /// frame flag here instead of masking it out).
    ///
    /// Exposed so adapter crates and integration tests can drive the
    /// search over any [`PositionService`] backend.
    pub fn for_heliocentric(backend: &'a B, natal: &Subject) -> Self {
        BackendReturns {
            backend,
            zodiac: natal.zodiac_type,
            sidereal: natal.sidereal_mode,
            custom_t0: natal.custom_ayanamsa_t0,
            custom_ayan_t0: natal.custom_ayanamsa_ayan_t0,
            perspective: Perspective::Heliocentric,
            observer: None,
            helio_only: true,
        }
    }

    fn request(&self, body: BodyId, point: AstrologicalPoint, jd: f64) -> PositionRequest {
        PositionRequest {
            julian_day: jd,
            body,
            point,
            zodiac: self.zodiac,
            sidereal: self.sidereal,
            custom_ayanamsa_t0: self.custom_t0,
            custom_ayanamsa_ayan_t0: self.custom_ayan_t0,
            perspective: self.perspective,
            observer: self.observer,
            planetocentric_center: None,
        }
    }

    fn body_id(point: AstrologicalPoint) -> Result<BodyId> {
        standard_body_id(point).ok_or_else(|| KerykeionError::UnsupportedCapability {
            operation: format!("return search for {}", point.as_str()),
            reason: "the point has no calculable body id".to_owned(),
        })
    }
}

impl<B: PositionService + ?Sized> ReturnEphemeris for BackendReturns<'_, B> {
    fn sun_longitude(&self, julian_day: f64) -> Result<(f64, f64)> {
        debug_assert!(!self.helio_only);
        let body = Self::body_id(AstrologicalPoint::Sun)?;
        let pos = self
            .backend
            .position(&self.request(body, AstrologicalPoint::Sun, julian_day))?;
        Ok((pos.longitude, pos.longitude_speed))
    }

    fn moon_longitude(&self, julian_day: f64) -> Result<(f64, f64)> {
        debug_assert!(!self.helio_only);
        let body = Self::body_id(AstrologicalPoint::Moon)?;
        let pos =
            self.backend
                .position(&self.request(body, AstrologicalPoint::Moon, julian_day))?;
        Ok((pos.longitude, pos.longitude_speed))
    }

    fn moon_latitude(&self, julian_day: f64) -> Result<f64> {
        let body = Self::body_id(AstrologicalPoint::Moon)?;
        // Node crossings are zodiac-independent; the plain geocentric
        // session matches the source (no topocentric parallax there).
        let request = PositionRequest {
            julian_day,
            body,
            point: AstrologicalPoint::Moon,
            zodiac: ZodiacType::Tropical,
            sidereal: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        };
        Ok(self.backend.position(&request)?.latitude)
    }

    fn helio_longitude(&self, body: AstrologicalPoint, julian_day: f64) -> Result<(f64, f64)> {
        let id = Self::body_id(body)?;
        let request = PositionRequest {
            julian_day,
            body: id,
            point: body,
            zodiac: self.zodiac,
            sidereal: self.sidereal,
            custom_ayanamsa_t0: self.custom_t0,
            custom_ayanamsa_ayan_t0: self.custom_ayan_t0,
            perspective: Perspective::Heliocentric,
            observer: None,
            planetocentric_center: None,
        };
        self.backend.ecliptic_longitude_speed(&request)
    }
}

// ---------------------------------------------------------------------------
// Search mathematics (ported from the source crossing helpers)
// ---------------------------------------------------------------------------

/// One second, in days.
const SECOND_DAYS: f64 = 1.0 / 86_400.0;
/// Where a settled search restarts: an hour outside the solver's basin.
const ESCAPE_DAYS: f64 = 1.0 / 24.0;
/// A sign change counts as a crossing only while both arcs stay small;
/// the arc also flips at the target's antipode (an opposition, not a
/// return). Over any window used here a body moves arcseconds at most.
const CROSSING_ARC_LIMIT: f64 = 90.0;
/// Bisection resolution, in days: a tenth of a millisecond.
const CROSSING_RESOLUTION: f64 = 1e-4 / 86_400.0;
/// Mean Sun period (tropical year), days.
const SOLAR_PERIOD_DAYS: f64 = 365.25;
/// Mean Moon period (sidereal month), days.
const LUNAR_PERIOD_DAYS: f64 = 27.32166;

/// Signed arc from `target` to `longitude`, in [-180, 180).
fn signed_arc(longitude: f64, target: f64) -> f64 {
    search::signed_arc(longitude, target)
}

/// The root of a monotone signed `offset` strictly inside `[lo, hi)`.
///
/// Bisection to a tenth of a millisecond — inside the backend solvers'
/// own at-crossing dead band (~90 ms either side of the target for the
/// Sun) and their slow-body convergence basin (their 0.001″ tolerance is
/// seconds of a slow heliocentric body's motion). A root at `hi` itself
/// — a seed that IS a crossing — is not inside the window and yields
/// `None`.
fn crossing_between(offset: &dyn Fn(f64) -> Result<f64>, lo: f64, hi: f64) -> Result<Option<f64>> {
    search::crossing(offset, lo, hi)
}

/// Next longitude crossing of `target` from `start_jd`.
///
/// An estimate jump (`dist / rate`) lands near the answer, a bounded scan
/// brackets the first sign change, and [`crossing_between`] settles it.
/// Falls back to a full-period scan when the estimate misses (variable
/// speeds). Direction follows `backwards`.
///
/// `mean_period_days` bounds the scan when the instantaneous speed is
/// unusable; backend read failures surface as range failures through the
/// caller's `range_error` mapping (applied by `read` already).
///
/// This estimator has no pin counterpart — the source calls its
/// `helio_cross_ut` solver directly; it is the neutral-read fallback the
/// module docs promise backends without a native solver.
fn find_longitude_crossing(
    read: &dyn Fn(f64) -> Result<(f64, f64)>,
    target: f64,
    start_jd: f64,
    backwards: bool,
    mean_period_days: f64,
    kind_label: &str,
) -> Result<f64> {
    let dir = if backwards { -1.0 } else { 1.0 };
    let (lon0, speed0) = read(start_jd).map_err(|e| range_error(kind_label, e))?;
    let mut dist = if backwards {
        (lon0 - target).rem_euclid(360.0)
    } else {
        (target - lon0).rem_euclid(360.0)
    };
    if dist < 1e-9 {
        dist += 360.0;
    }
    let mut rate = if speed0.abs() > 1e-9 {
        speed0
    } else {
        360.0 / mean_period_days
    };
    if backwards {
        rate = -rate.abs();
    } else {
        rate = rate.abs();
    }
    let step = (mean_period_days / 200.0).clamp(0.1, 30.0);
    let estimated = dist / rate.abs();
    let half_window = (0.25 * estimated).max(2.0 * step).max(2.0);
    let est_jd = start_jd + dir * estimated;

    let offset = |jd: f64| {
        read(jd)
            .map(|(lon, _)| signed_arc(lon, target))
            .map_err(|e| range_error(kind_label, e))
    };
    let scan = |from: f64, to: f64| -> Result<Option<f64>> {
        // Traverse from the newest end toward `to`: the seed side is met
        // first, so a crossing exactly at the seed is skipped there while
        // a crossing at the far end still counts.
        let step_dir = if to >= from { step } else { -step };
        let mut lo = from;
        let mut f_lo = offset(lo)?;
        let mut jd = from + step_dir;
        loop {
            if (step_dir > 0.0 && jd > to) || (step_dir < 0.0 && jd < to) {
                jd = to;
            }
            let f_hi = offset(jd)?;
            if f_hi == 0.0 {
                return Ok(Some(jd));
            }
            if f_lo.abs().max(f_hi.abs()) <= CROSSING_ARC_LIMIT
                && f_lo != 0.0
                && (f_lo < 0.0) != (f_hi < 0.0)
                && let Some(root) = crossing_between(&offset, lo.min(jd), lo.max(jd))?
            {
                return Ok(Some(root));
            }
            if jd == to {
                return Ok(None);
            }
            lo = jd;
            f_lo = f_hi;
            jd += step_dir;
        }
    };

    // Near window around the estimate, always entered at the seed so the
    // seed-side crossing is skipped by traversal (see above).
    let near_far = if backwards {
        est_jd - half_window
    } else {
        est_jd + half_window
    };
    if (backwards && near_far < start_jd || !backwards && near_far > start_jd)
        && let Some(root) = scan(start_jd, near_far)?
    {
        return Ok(root);
    }
    // Fallback: the whole next (or previous) cycle and a half.
    let far = start_jd + dir * 1.6 * mean_period_days;
    let (from, to) = if backwards {
        (near_far.min(start_jd), far)
    } else {
        (near_far.max(start_jd), far)
    };
    if let Some(root) = scan(from, to)? {
        return Ok(root);
    }
    Err(range_error(
        kind_label,
        KerykeionError::BackendFailure("no crossing found within the search span".to_owned()),
    ))
}

/// Next lunar-node crossing (Moon latitude zero) from `start_jd`.
///
/// No pin counterpart either (the source calls `mooncross_node_ut`
/// directly); same neutral-read fallback role. Node crossings recur
/// every ~13.6 days, so the 20-day span below always holds one.
fn find_node_crossing(
    read_lat: &dyn Fn(f64) -> Result<f64>,
    start_jd: f64,
    backwards: bool,
) -> Result<f64> {
    let dir = if backwards { -1.0 } else { 1.0 };
    let offset = |jd: f64| read_lat(jd).map_err(|e| range_error("lunar node crossing", e));
    // Node crossings recur every ~13.6 days; a 20-day span always holds one.
    let step = 0.5;
    let span = 20.0;
    let mut lo = start_jd;
    let mut f_lo = offset(lo)?;
    for _ in 0..((span / step) as usize) {
        let hi = lo + dir * step;
        let f_hi = offset(hi)?;
        if f_lo.abs().max(f_hi.abs()) < 6.0
            && f_lo != 0.0
            && f_hi != 0.0
            && (f_lo < 0.0) != (f_hi < 0.0)
            && let Some(root) = crossing_between(&offset, lo.min(hi), lo.max(hi))?
        {
            return Ok(root);
        }
        if f_hi == 0.0 {
            return Ok(hi);
        }
        lo = hi;
        f_lo = f_hi;
    }
    Err(range_error(
        "lunar node crossing",
        KerykeionError::BackendFailure("no crossing found within the search span".to_owned()),
    ))
}

/// Wrap a backend failure in the verbatim per-kind range text.
fn range_error(kind_label: &str, err: KerykeionError) -> KerykeionError {
    match err {
        KerykeionError::InvalidConfiguration(_) => err,
        other => {
            let noun = match kind_label {
                "heliocentric" => "heliocentric return",
                "lunar node crossing" => "lunar node crossing",
                _ => &format!("{kind_label} return"),
            };
            KerykeionError::InvalidConfiguration(format!(
                "The {noun} search stepped outside the available ephemeris date range; narrow the search window. ({other})"
            ))
        }
    }
}

/// Mean heliocentric orbital period, days, for estimate jumps.
///
/// Bodies without an entry fall back to their instantaneous speed; the
/// table only seeds the search, never the answer.
fn helio_mean_period(body: AstrologicalPoint) -> f64 {
    match body {
        AstrologicalPoint::Mercury => 87.969,
        AstrologicalPoint::Venus => 224.701,
        AstrologicalPoint::Earth => 365.256,
        AstrologicalPoint::Mars => 686.980,
        AstrologicalPoint::Jupiter => 4332.59,
        AstrologicalPoint::Saturn => 10759.2,
        AstrologicalPoint::Uranus => 30688.5,
        AstrologicalPoint::Neptune => 60182.0,
        AstrologicalPoint::Pluto => 90560.0,
        AstrologicalPoint::Chiron => 18416.0,
        AstrologicalPoint::Ceres => 1680.0,
        AstrologicalPoint::Pallas => 1686.0,
        AstrologicalPoint::Juno => 1594.0,
        AstrologicalPoint::Vesta => 1325.0,
        AstrologicalPoint::Pholus => 33400.0,
        _ => 365.25,
    }
}

// ---------------------------------------------------------------------------
// Seeds: ISO, civil dates, range edges
// ---------------------------------------------------------------------------

/// Historical private parsing controls exercise the actual shared ISO primitive.
#[cfg(test)]
fn parse_iso_utc(value: &str) -> Result<DateTime<Utc>> {
    let parsed = search::parse_iso(value)?;
    let civil = parsed
        .civil
        .checked_sub_signed(chrono::Duration::microseconds(
            parsed.offset_microseconds.unwrap_or(0),
        ))
        .ok_or_else(|| KerykeionError::UnrepresentableInstant("date value out of range".into()))?;
    Ok(civil.and_utc())
}

/// Julian Day a return search starts from: the seed's own second excluded
/// forward (plus one second), kept backward (strictly-past solvers).
#[cfg(test)]
fn search_start_jd(iso_formatted_time: &str, backwards: bool) -> Result<f64> {
    search::search_start(iso_formatted_time, backwards)
}

// ---------------------------------------------------------------------------
// Tests (closed-form stub ephemeris)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn online_returns_require_city_before_nation() {
        assert_eq!(missing_online_place(None, None, false), None);
        assert_eq!(
            missing_online_place(Some(""), None, true),
            Some("You need to set the city if you want to use the online mode!"),
        );
        assert_eq!(
            missing_online_place(Some("Rome"), None, true),
            Some("You need to set the nation if you want to use the online mode!"),
        );
        assert_eq!(missing_online_place(Some(" "), Some("IT"), true), None);
    }

    use crate::backend::{EngineId, EphemerisSource, PrecisionClass};

    /// Linear-circular stub: longitude wraps at a constant rate.
    struct Linear {
        start_lon: f64,
        rate: f64,
        start_lat: f64,
        lat_rate: f64,
    }

    impl ReturnEphemeris for Linear {
        fn sun_longitude(&self, jd: f64) -> Result<(f64, f64)> {
            Ok((
                (self.start_lon + self.rate * (jd - 2460000.0)).rem_euclid(360.0),
                self.rate,
            ))
        }
        fn moon_longitude(&self, jd: f64) -> Result<(f64, f64)> {
            self.sun_longitude(jd)
        }
        fn moon_latitude(&self, jd: f64) -> Result<f64> {
            Ok(self.start_lat + self.lat_rate * (jd - 2460000.0))
        }
        fn helio_longitude(&self, _body: AstrologicalPoint, jd: f64) -> Result<(f64, f64)> {
            self.sun_longitude(jd)
        }
    }

    #[test]
    fn return_document_preserves_nullable_sect_without_replacing_iso_clock() {
        let original: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-subject-backend-comparison/natal-rome.json"
        )))
        .unwrap();
        for sect in [
            None,
            Some(serde_json::Value::Null),
            Some(true.into()),
            Some(false.into()),
        ] {
            let mut document = original.clone();
            let fields = document.as_object_mut().unwrap();
            fields.insert("return_type".into(), "Solar".into());
            for name in ["year", "month", "day", "hour", "minute", "is_diurnal"] {
                fields.remove(name);
            }
            if let Some(value) = sect.clone() {
                fields.insert("is_diurnal".into(), value);
            }
            let returning = return_subject_from_model_document(&document).unwrap();
            assert_eq!(
                returning.subject.is_diurnal,
                sect.and_then(|value| value.as_bool())
            );
            let output = serde_json::to_value(&returning).unwrap();
            assert_eq!(output["is_diurnal"], document["is_diurnal"]);
            assert!(
                output["iso_formatted_local_datetime"] == original["iso_formatted_local_datetime"]
            );
            assert!(output["julian_day"] == original["julian_day"]);
            assert_eq!(returning.return_type, ReturnType::Solar);
        }
        let mut invalid = original;
        invalid["return_type"] = "Solar".into();
        invalid["is_diurnal"] = "unknown".into();
        assert!(return_subject_from_model_document(&invalid).is_err());
    }

    #[test]
    fn return_type_round_trip() {
        for (text, kind) in [
            ("Solar", ReturnType::Solar),
            ("Lunar", ReturnType::Lunar),
            ("Heliocentric", ReturnType::Heliocentric),
            ("Lunar_Node_Crossing", ReturnType::LunarNodeCrossing),
        ] {
            assert_eq!(ReturnType::parse(text).unwrap(), kind);
            assert_eq!(kind.as_str(), text);
        }
        assert!(ReturnType::parse_solar_lunar("Heliocentric").is_err());
        let err = ReturnType::parse("Annual").unwrap_err().to_string();
        assert_eq!(err, "Invalid return type Annual. Use 'Solar' or 'Lunar'.");
    }

    #[test]
    fn signed_arc_wraps() {
        assert!((signed_arc(359.0, 1.0) + 2.0).abs() < 1e-12);
        assert!((signed_arc(1.0, 359.0) - 2.0).abs() < 1e-12);
        assert!((signed_arc(180.0, 0.0) + 180.0).abs() < 1e-12);
    }

    #[test]
    fn crossing_between_finds_root() {
        let eph = Linear {
            start_lon: 0.0,
            rate: 1.0,
            start_lat: 0.0,
            lat_rate: 0.0,
        };
        let offset = |jd: f64| eph.sun_longitude(jd).map(|(lon, _)| signed_arc(lon, 10.0));
        let root = crossing_between(&offset, 2460000.0, 2460020.0)
            .unwrap()
            .unwrap();
        assert!((root - 2460010.0).abs() < 1e-6);
        // Root at the upper edge is excluded (a seed that IS a crossing).
        assert_eq!(
            crossing_between(&offset, 2460000.0, 2460010.0).unwrap(),
            None
        );
        // Antipode straddles are oppositions, not returns.
        assert_eq!(
            crossing_between(&offset, 2460180.0, 2460200.0).unwrap(),
            None
        );
    }

    #[test]
    fn refinement_probe_failure_uses_pin_verbatim_text() {
        // Mirrors `PlanetaryReturnFactory._crossing_between`: a bisection
        // probe failure carries the refinement text, not the solver-arm one.
        let err = search::crossing(
            &|_| Err(KerykeionError::BackendFailure("window edge".to_owned())),
            0.0,
            1.0,
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "The crossing refinement stepped outside the available ephemeris date range; narrow the search window. (window edge)"
        );
        // Programming errors pass through unwrapped, like `range_error`.
        let passthrough = search::crossing(
            &|_| Err(KerykeionError::InvalidConfiguration("unchanged".to_owned())),
            0.0,
            1.0,
        )
        .unwrap_err();
        assert_eq!(passthrough.to_string(), "unchanged");
    }

    #[test]
    fn forward_scan_skips_seed_crossing() {
        let eph = Linear {
            start_lon: 100.0,
            rate: 360.0 / 365.25,
            start_lat: 0.0,
            lat_rate: 0.0,
        };
        let read = |jd: f64| eph.sun_longitude(jd);
        let root =
            find_longitude_crossing(&read, 100.0, 2460000.0, false, 365.25, "Solar").unwrap();
        // A full period ahead, not the seed itself.
        assert!((root - (2460000.0 + 365.25)).abs() < 0.5, "{root}");
    }

    #[test]
    fn backward_scan_finds_previous_cycle() {
        let eph = Linear {
            start_lon: 100.0,
            rate: 360.0 / 365.25,
            start_lat: 0.0,
            lat_rate: 0.0,
        };
        let read = |jd: f64| eph.sun_longitude(jd);
        let root = find_longitude_crossing(&read, 100.0, 2460000.0, true, 365.25, "Solar").unwrap();
        assert!((root - (2460000.0 - 365.25)).abs() < 0.5, "{root}");
    }

    #[test]
    fn node_scan_finds_latitude_zero() {
        let eph = Linear {
            start_lon: 0.0,
            rate: 1.0,
            start_lat: -2.0,
            lat_rate: 0.5,
        };
        let root = find_node_crossing(&|jd| eph.moon_latitude(jd), 2460000.0, false).unwrap();
        assert!((root - 2460004.0).abs() < 1e-6, "{root}");
    }

    #[test]
    fn settled_restarts_same_reported_second_then_keeps_recast_model() {
        let natal: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-subject-backend-comparison/natal-rome.json"
        )))
        .unwrap();
        let location = ReturnLocation::offline(
            Some(12.5),
            Some(41.9),
            Some("Europe/Rome"),
            None,
            None,
            None,
        )
        .unwrap();
        ReturnFactory::new(natal.clone(), location, false, ReturnOptions::default()).unwrap();
        let seed = julian_day_from_utc(2000, 1, 1, 0, 0, 0, 0);
        let attempts = std::cell::Cell::new(0);
        let result = search::settled("2000-01-01", false, &|_| {
            let index = attempts.get();
            attempts.set(index + 1);
            let mut subject = natal.clone();
            subject.julian_day = if index == 0 {
                seed
            } else {
                seed + 2.0 / 86400.0
            };
            Ok(ReturnSubject {
                subject: subject.into_base().into(),
                return_type: ReturnType::Solar,
            })
        })
        .unwrap();
        assert_eq!(attempts.get(), 2);
        assert_eq!(result.subject.julian_day, Some(seed + 2.0 / 86400.0));
    }

    #[test]
    fn existing_iso_primitive_rejects_source_invalid_padding_and_lower_z() {
        assert!(search_start_jd(" 2000-01-01 ", false).is_err());
        assert!(search_start_jd("2000-01-01T00:00:00z", false).is_err());
        assert_eq!(
            search_start_jd("2000-01-01T00:00:00Z", true).unwrap(),
            julian_day_from_utc(2000, 1, 1, 0, 0, 0, 0)
        );
        assert!(search_start_jd("0001-01-01T00:00:00+14:00", true).is_err());
        assert!(search_start_jd("9999-12-31T23:59:59-14:00", false).is_err());
    }

    #[test]
    fn iso_parsing_shapes() {
        let utc = parse_iso_utc("2024-06-15T12:00:00Z").unwrap();
        assert_eq!(utc.to_string(), "2024-06-15 12:00:00 UTC");
        let naive = parse_iso_utc("2024-06-15T12:00:00").unwrap();
        assert_eq!(naive, utc);
        let offset = parse_iso_utc("2024-06-15T14:00:00+02:00").unwrap();
        assert_eq!(offset, utc);
        let date_only = parse_iso_utc("2024-06-15").unwrap();
        assert_eq!(date_only.to_string(), "2024-06-15 00:00:00 UTC");
        let err = parse_iso_utc("not-a-date").unwrap_err().to_string();
        assert!(
            err.starts_with("Invalid ISO timestamp 'not-a-date': "),
            "{err}"
        );
        assert!(err.contains("2023-06-15T14:30:00Z"), "{err}");
    }

    #[test]
    fn seed_ordering_rules() {
        // Forward excludes the seed's own second.
        let fwd = search_start_jd("2024-01-01T00:00:00Z", false).unwrap();
        let bwd = search_start_jd("2024-01-01T00:00:00Z", true).unwrap();
        assert!((fwd - bwd - SECOND_DAYS).abs() < 1e-9);
    }

    #[test]
    fn date_validation_texts() {
        let natal: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-subject-backend-comparison/natal-rome.json"
        )))
        .unwrap();
        assert_eq!(
            chart::probe_date(&natal, 0, 1, 1).unwrap_err().to_string(),
            "Invalid year 0. Year must be between 1 and 9999."
        );
        assert_eq!(
            chart::probe_date(&natal, 2024, 13, 1)
                .unwrap_err()
                .to_string(),
            "Invalid month 13. Month must be between 1 and 12."
        );
        assert_eq!(
            chart::probe_date(&natal, 2024, 2, 30)
                .unwrap_err()
                .to_string(),
            "Invalid day 30 for 2024-02. Day must be between 1 and 29."
        );
    }

    #[test]
    fn offline_location_requires_fields() {
        let err = ReturnLocation::offline(None, Some(41.0), Some("Europe/Rome"), None, None, None)
            .unwrap_err()
            .to_string();
        assert_eq!(
            err,
            "You need to set the coordinates and timezone if you want to use the offline mode!"
        );
    }

    #[test]
    fn helio_refusals() {
        let natal: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-subject-backend-comparison/natal-rome.json"
        )))
        .unwrap();
        assert!(
            chart::probe_helio(&natal, "Sun")
                .unwrap_err()
                .to_string()
                .contains("Heliocentric returns are undefined for Sun")
        );
        assert_eq!(
            chart::probe_helio(&natal, "Nibiru")
                .unwrap_err()
                .to_string(),
            "Unknown planet for heliocentric return: Nibiru"
        );
        assert_eq!(
            crate::configuration::settings::standard_body_ids().get(&AstrologicalPoint::Mars),
            Some(&BodyId(4))
        );
    }

    #[test]
    fn backend_enum_used() {
        // Keep the backend-identity imports wired while the stub covers
        // the search math without a vendor engine.
        assert_eq!(EngineId::Swiss.as_str(), "swiss");
        assert_eq!(PrecisionClass::Ephemeris.as_str(), "ephemeris");
        assert_eq!(EphemerisSource::Analytical, EphemerisSource::Analytical);
    }

    #[test]
    fn serialization_round_trip() {
        // Serde spells mirror the source `ReturnType` literals, including
        // the underscored node crossing (a derived impl would emit the
        // Rust variant name instead).
        let json = serde_json::to_value(ReturnType::LunarNodeCrossing).unwrap();
        assert_eq!(json, serde_json::json!("Lunar_Node_Crossing"));
        let back: ReturnType = serde_json::from_value(json).unwrap();
        assert_eq!(back, ReturnType::LunarNodeCrossing);
        for (literal, parsed) in [
            ("Solar", ReturnType::Solar),
            ("Lunar", ReturnType::Lunar),
            ("Heliocentric", ReturnType::Heliocentric),
        ] {
            let json = serde_json::to_value(parsed).unwrap();
            assert_eq!(json, serde_json::json!(literal));
        }
    }
}
