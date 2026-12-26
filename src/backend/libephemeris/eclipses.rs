//! Eclipse transport through the common configured primary API.
//! The producer owns astronomical providers, clocks, shadow geometry and searches.
//! Core projects its public models and error roles without a numerical bridge.
use super::{LibEphemerisBackend, map_leb_error};
use crate::backend::{
    EclipseSearchService, EngineId, GlobalLunarEclipse, GlobalSolarEclipse, LocalEclipseService,
    LocalLunarEclipse, LocalSolarEclipse, LunarEclipseKind, SolarEclipseKind,
};
use crate::foundation::error::{KerykeionError, Result};
use libephemeris_core::api::{
    self as api, ECL_ANNULAR, ECL_ANNULAR_TOTAL, ECL_PARTIAL, ECL_PENUMBRAL, ECL_TOTAL, FLG_SWIEPH,
};
use libephemeris_core::errors::Error as LebError;
use libephemeris_core::events::{EclipseKind, saros_number};
use libephemeris_core::native::Session;
const MAXIMUM_HALF_WINDOW_DAYS: f64 = 0.125;

/// Raw eclipse search failures retain native validation/exhaustion details.
///
/// Search diagnostics become the public search error; provider, clock and
/// unsupported-frame failures keep the consumer calculation taxonomy. No error
/// is replaced with a successful zero contact or a different provider.
#[derive(Debug)]
pub enum RawEclipseError {
    /// Native impossible filter or exhausted search, with its actual detail.
    Search(String),
    /// Native provider, clock, configuration or unsupported-flag failure.
    Calculation(crate::foundation::error::KerykeionError),
}

fn search_error(operation: &str, day: f64, error: api::Error) -> RawEclipseError {
    match crate::backend::libephemeris::mapping::native_cause(&error) {
        Some(
            libephemeris_core::errors::Error::InvalidEclipseSearch { detail, .. }
            | libephemeris_core::errors::Error::EclipseSearchExhausted { detail, .. },
        ) => RawEclipseError::Search(detail.clone()),
        _ => RawEclipseError::Calculation(map_leb_error(operation, day, error)),
    }
}
impl From<KerykeionError> for RawEclipseError {
    fn from(error: KerykeionError) -> Self {
        Self::Calculation(error)
    }
}

use crate::backend::libephemeris::mapping::solar_times;

impl LibEphemerisBackend {
    /// Read complete fixed-instant solar geography and local circumstances.
    ///
    /// Bind provider/nutation/SMH2016 with source ephemeris bits, evaluate
    /// native shadow-axis geometry at a UT Julian Day and native circumstances
    /// at its ground point. Return global type/centrality, ten geography words
    /// (east longitude/north latitude in degrees, eight native reserved zeros)
    /// and twenty circumstance words: magnitude/ratio/disc fraction, ground
    /// core-shadow width in km, degree azimuth/altitudes/separation, NASA
    /// magnitude, Saros and native reserved tail. Quiet type zero retains the
    /// closest ground point and actual attributes; global type is not replaced
    /// with local visibility. No search, inferred site/limits, fraction cap or
    /// alternate provider is introduced. Native date/clock/provider/geometry
    /// failures propagate; broader domains/science require separate evidence.
    ///
    /// An installed image is required; the native consumer contract executes
    /// the corresponding fixed-instant geometry calculation.
    ///
    /// ```no_run
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// let backend = LibEphemerisBackend::with_leb_file("base_core.leb2".into())?;
    /// let (kind, location, attributes) = backend.sol_eclipse_where_raw(2460409.28, 2)?;
    /// assert_ne!(kind, 0);
    /// assert_eq!(location.len(), 10);
    /// assert_eq!(attributes.len(), 20);
    /// # Ok::<(), kerykeion_core::KerykeionError>(())
    /// ```
    pub fn sol_eclipse_where_raw(
        &self,
        julian_day: f64,
        flags: i32,
    ) -> Result<(i32, [f64; 10], [f64; 20])> {
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .sol_eclipse_where(julian_day, flags & 7)
            .map_err(|error| map_leb_error("raw solar geography", julian_day, error))?;
        Ok((value.status, value.geography, value.attributes))
    }

    /// Read the local central-phase duration at a global solar maximum in UT.
    ///
    /// Pass the original UT Julian day and complete flag word to the public
    /// native Session operation with the captured context. The SDK locates the
    /// shadow centre and evaluates its fixed local contacts without requesting
    /// unused velocities. Return unrounded minutes; non-central or missing
    /// inner contacts retain the native zero. Native date, flag, configuration,
    /// provider and contact failures keep the existing adapter error mapping.
    ///
    /// This example requires an installed LEB image; the native consumer
    /// contract separately executes the same central-duration calculation.
    ///
    /// ```no_run
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// let backend = LibEphemerisBackend::with_leb_file("base_core.leb2".into())?;
    /// let minutes = backend.calc_solar_eclipse_duration_raw(2460409.28, 2)?;
    /// assert!(minutes > 0.0 && minutes < 20.0);
    /// # Ok::<(), kerykeion_core::KerykeionError>(())
    /// ```
    pub fn calc_solar_eclipse_duration_raw(&self, julian_day: f64, flags: i32) -> Result<f64> {
        let ctx = self.context_for(None)?;
        Session::from_context(ctx)
            .solar_eclipse_duration_at_ut(julian_day, flags)
            .map_err(|error| match error {
                libephemeris_core::native::SolarDurationError::Where(error)
                | libephemeris_core::native::SolarDurationError::Native(error)
                | libephemeris_core::native::SolarDurationError::Reader { error, .. } => {
                    map_leb_error("raw solar duration", julian_day, error)
                }
            })
    }

    /// Read the solar global/local maximum tuple near a UT approximate day.
    ///
    /// Bind provider/nutation/SMH2016 and fixed SWIEPH geometry. With no site,
    /// minimize native global gamma and return UT maximum plus gamma in Earth
    /// radii; with east/north degree longitude/latitude and metre altitude,
    /// minimize native topocentric separation and return UT maximum plus degrees.
    /// Positive day radii use the published 60-decision/1e-8-day golden solver;
    /// zero/reversed radii retain the same first decision and acquisition order
    /// through native objectives. No bounds sorting, inferred epoch, frame flag,
    /// alternate provider or Python astronomy is supplied.
    ///
    /// # Errors
    /// Setup, clock, observer and provider failures retain the Core operation
    /// and input day. Non-finite evaluations are invalid configurations.
    pub fn sol_eclipse_max_time_raw(
        &self,
        julian_day: f64,
        geopos: Option<(f64, f64, f64)>,
        search_range: f64,
    ) -> Result<(f64, f64)> {
        self.solar_maximum(julian_day, geopos, search_range, |error| {
            map_leb_error("raw solar maximum", julian_day, error)
        })
    }

    /// Return the same UT maximum and global gamma or local separation as
    /// [`Self::sol_eclipse_max_time_raw`], with the facade's value diagnostic.
    ///
    /// # Errors
    /// A non-finite evaluation reports the argument rejected by the solver,
    /// which can differ from the input day or radius. Other errors retain
    /// their Core classification, including failures to acquire the session.
    pub fn facade_sol_eclipse_max_time(
        &self,
        julian_day: f64,
        geopos: Option<(f64, f64, f64)>,
        search_range: f64,
    ) -> Result<(f64, f64)> {
        self.solar_maximum(julian_day, geopos, search_range, |error| {
            match error.primary_error() {
                cause @ LebError::NonFiniteArgument { .. } => {
                    KerykeionError::value_error(cause.to_string())
                }
                _ => map_leb_error("raw solar maximum", julian_day, error),
            }
        })
    }

    /// Run one native search, projecting only errors from the solver itself.
    fn solar_maximum(
        &self,
        julian_day: f64,
        geopos: Option<(f64, f64, f64)>,
        search_range: f64,
        map_failure: impl FnOnce(LebError) -> KerykeionError,
    ) -> Result<(f64, f64)> {
        let site = geopos.map(|(lon, lat, altitude)| [lon, lat, altitude]);
        Session::from_context(self.context_for(None)?)
            .sol_eclipse_max_time(julian_day, site, search_range)
            .map_err(map_failure)
    }

    /// Read solar circumstances at a UT day and explicit degree/metre observer.
    ///
    /// Bind the native provider/nutation/SMH2016 clock, source ephemeris bits
    /// and east/north longitude/latitude with metre altitude, then evaluate
    /// native local geometry and global shadow character at the same instant.
    /// Return actual type/visibility/centrality and twenty words: diameter
    /// magnitude/ratio/disc fraction0/1/2, core width3 in km, azimuth/true and
    /// apparent altitude/separation4..7 in degrees, NASA magnitude8, Saros9/10
    /// and reserved zeros. Quiet or below-horizon type0 zeroes0/1/2/3/8/9/10
    /// while retaining4..7; totality disc ratios may exceed one. No search,
    /// inferred visibility or fraction cap is introduced. Site/clock/provider
    /// and unsupported-domain errors propagate without an alternate provider;
    /// finite support does not establish full scientific acceptance.
    pub fn sol_eclipse_how_raw(
        &self,
        julian_day: f64,
        geopos: (f64, f64, f64),
        flags: i32,
    ) -> Result<(i32, [f64; 20])> {
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .sol_eclipse_how(julian_day, [geopos.0, geopos.1, geopos.2], flags & 7)
            .map_err(|error| map_leb_error("raw solar circumstances", julian_day, error))?;
        Ok((value.status, value.attributes))
    }

    /// Read full lunar circumstances at UT and an explicit degree/metre site.
    ///
    /// Source ephemeris bits select native true-of-date geocentric XYZ; other
    /// frame/position flags do not steer this circumstance operation. Bind
    /// provider/nutation/SMH2016 Delta-T, acquire Moon/Sun direct XYZ TT with
    /// SPEED, run the native shadow/Saros core and combine the actual native
    /// local horizon triple. Return native type (zero when quiet or below
    /// apparent horizon) and twenty attributes: magnitudes0/1, degree azimuth/
    /// true/apparent altitude4/5/6 and opposition distance7, repeated umbral8,
    /// Saros9/10 and reserved slots. Quiet/negative values remain filled;
    /// no visibility bits, magnitude floor or inferred field is introduced.
    /// Site/flag/clock/provider errors propagate without alternate provider;
    /// arbitrary dates/data domains and scientific acceptance remain separate.
    pub fn lun_eclipse_how_raw(
        &self,
        julian_day: f64,
        geopos: (f64, f64, f64),
        flags: i32,
    ) -> Result<(i32, [f64; 20])> {
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .lun_eclipse_how(julian_day, [geopos.0, geopos.1, geopos.2], flags & 7)
            .map_err(|error| map_leb_error("raw lunar circumstances", julian_day, error))?;
        Ok((value.status, value.attributes))
    }

    /// Search locally visible lunar phases at an explicit degree/metre observer.
    ///
    /// Bind UT seed, east longitude/north latitude in degrees, metre altitude,
    /// flags and direction to the actual sealed provider/nutation/SMH2016 clock.
    /// Native local search owns visibility, lower-limb horizon crossings, phase
    /// clamping and epoch gates; global candidates use native direct XYZ TT.
    /// Return actual type/visibility flags, ten UT Julian Days (maximum or
    /// horizon crossing, reserved zero, umbral/total/penumbral begin/end,
    /// moonrise/moonset) and twenty native circumstances: magnitudes0/1,
    /// azimuth/true/apparent altitude4/5/6 and opposition distance7 in degrees,
    /// repeated umbral magnitude8, Saros series/member9/10 and reserved slots.
    /// Absent contacts
    /// stay zero. Chart settings do not replace the explicit observer; native
    /// site/frame/clock/provider/search failures propagate without inferred
    /// visibility, fitted times or another engine. Full domains remain limited
    /// by native admission and the documented finite compatibility evidence.
    pub fn lun_eclipse_when_loc_raw(
        &self,
        julian_day: f64,
        geopos: (f64, f64, f64),
        flags: i32,
        backward: bool,
    ) -> std::result::Result<(i32, [f64; 10], [f64; 20]), RawEclipseError> {
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .lun_eclipse_when_loc(julian_day, [geopos.0, geopos.1, geopos.2], flags, backward)
            .map_err(|error| search_error("raw local lunar eclipse", julian_day, error))?;
        Ok((value.status, value.times, value.attributes))
    }

    /// Search global lunar eclipse contacts through the public native Session.
    ///
    /// Pass the original UT Julian day, full calculation flags, type mask and
    /// direction with the captured context. The SDK owns its clocks, provider,
    /// flag admission and lunar walk; no intermediate serving requests extra
    /// shadow velocities. Return native type bits and all ten UT contact words,
    /// including reserved and absent-phase zeros, without reconstruction.
    /// Native filter/search failures retain the search error carrier; other
    /// native failures keep the existing calculation-error projection.
    pub fn lun_eclipse_when_raw(
        &self,
        julian_day: f64,
        flags: i32,
        ecltype: i32,
        backward: bool,
    ) -> std::result::Result<(i32, [f64; 10]), RawEclipseError> {
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .lun_eclipse_when(julian_day, flags, ecltype, backward)
            .map_err(|error| search_error("raw global lunar eclipse", julian_day, error))?;
        Ok((value.status, value.times))
    }

    /// Search local solar contacts/circumstances at an explicit native observer.
    ///
    /// UT seed, east/north degree longitude/latitude, metre altitude, flags and
    /// direction bind one sealed local serving with actual nutation/SMH2016
    /// Delta-T. Its verified tropical flag/finite-site admission is retained;
    /// chart zodiac/global observer do not replace the explicit site. Return
    /// actual type/visibility flags, ten UT times (local maximum or horizon
    /// crossing, contacts1–4, rise/set, three reserved zeros) and twenty native
    /// circumstances: diameter/disc fractions, diameter ratio, core width km,
    /// azimuth/altitudes/separation degrees, magnitude/Saros and reserved tail.
    /// Fractions are not capped by the occultation formatting rule. Search,
    /// provider/site/clock and unsupported-frame errors propagate without
    /// derived geometry, inferred visibility or a different engine.
    pub fn sol_eclipse_when_loc_raw(
        &self,
        julian_day: f64,
        geopos: (f64, f64, f64),
        flags: i32,
        backward: bool,
    ) -> std::result::Result<(i32, [f64; 10], [f64; 20]), RawEclipseError> {
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .sol_eclipse_when_loc(julian_day, [geopos.0, geopos.1, geopos.2], flags, backward)
            .map_err(|error| search_error("raw local solar eclipse", julian_day, error))?;
        Ok((value.status, solar_times(value.times), value.attributes))
    }

    /// Search global solar contacts through the bound native sealed serving.
    ///
    /// The UT-day seed, calculation flags, raw type mask (0 accepts any) and
    /// forward/backward direction enter the published solar walk. The serving
    /// uses the bound nutation/SMH2016 Delta-T chain and admits its verified
    /// tropical basis; chart zodiac and observer state do not steer geometry.
    /// Return actual type/centrality status and ten UT Julian Days: maximum,
    /// apparent-noon centrality, Earth-wide outer begin/end, total/annular
    /// begin/end, central-line begin/end and two reserved hybrid transitions.
    /// Preserve native zero contacts. Unsupported flags, impossible filters,
    /// coverage, clock and search failures propagate without fitted times,
    /// inferred contacts or an alternative engine.
    pub fn sol_eclipse_when_glob_raw(
        &self,
        julian_day: f64,
        flags: i32,
        ecltype: i32,
        backward: bool,
    ) -> std::result::Result<(i32, [f64; 10]), RawEclipseError> {
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .sol_eclipse_when_glob(julian_day, flags, ecltype, backward)
            .map_err(|error| search_error("raw global solar eclipse", julian_day, error))?;
        Ok((value.status, value.times))
    }

    /// Search only the UT maximum and type bits of a global solar eclipse.
    ///
    /// Selection, values and errors are those of [`Self::sol_eclipse_when_glob_raw`]; the
    /// contact times it would also return are not calculated.
    pub fn sol_eclipse_maximum_when_glob_raw(
        &self,
        julian_day: f64,
        flags: i32,
        ecltype: i32,
        backward: bool,
    ) -> std::result::Result<(i32, f64), RawEclipseError> {
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .sol_eclipse_maximum_when_glob(julian_day, flags, ecltype, backward)
            .map_err(|error| search_error("raw global solar eclipse", julian_day, error))?;
        Ok((value.status, value.time))
    }

    /// Search only the UT maximum and type bits of a global lunar eclipse.
    ///
    /// Selection, values and errors are those of [`Self::lun_eclipse_when_raw`]; the
    /// contact times it would also return are not calculated.
    pub fn lun_eclipse_maximum_when_raw(
        &self,
        julian_day: f64,
        flags: i32,
        ecltype: i32,
        backward: bool,
    ) -> std::result::Result<(i32, f64), RawEclipseError> {
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .lun_eclipse_maximum_when(julian_day, flags, ecltype, backward)
            .map_err(|error| search_error("raw global lunar eclipse", julian_day, error))?;
        Ok((value.status, value.time))
    }
}

/// Read a native Saros catalog integer for a UT eclipse date and kind.
///
/// The published mean-cycle catalog chooses the first row with the smallest
/// residual and returns its series inside the native two-day match window,
/// otherwise its negative no-match sentinel. Solar/lunar catalogs are distinct;
/// the lower-case kind is already selected by the public caller. Unknown kind
/// returns the native protocol sentinel before date admission. Recognized
/// kinds reject non-finite dates; no image, observer, session, clock conversion,
/// positivity filter or alternative catalog is acquired. Native catalog panics
/// become explicit calculation errors, without a fabricated series or retry.
/// This metadata lookup is not an independent astronomical certification.
pub fn saros_series_number(julian_day: f64, eclipse_type: &str) -> Result<i64> {
    let kind = match eclipse_type {
        "solar" => EclipseKind::Solar,
        "lunar" => EclipseKind::Lunar,
        _ => return Ok(libephemeris_core::events::SAROS_NO_MATCH as i64),
    };
    if !julian_day.is_finite() {
        return Err(KerykeionError::InvalidConfiguration(
            "Saros catalog date must be finite".into(),
        ));
    }
    checked_saros_number(julian_day, kind)
}

fn checked_saros_number(julian_day: f64, kind: EclipseKind) -> Result<i64> {
    std::panic::catch_unwind(|| saros_number(julian_day, kind)).map_err(|_| {
        KerykeionError::BackendFailure("libephemeris Saros catalog arithmetic failed".into())
    })
}

/// Positive catalog matches only; an unknown series stays absent. Non-finite
/// UT Julian Days error before lookup, never produce a plausible series.
/// Positive numbers are checked for the neutral i32 representation; an
/// unrepresentable producer result errors rather than truncating/wrapping.
fn catalog_saros(julian_day: f64, kind: EclipseKind) -> Result<Option<i32>> {
    if !julian_day.is_finite() {
        return Err(map_leb_error(
            "eclipse Saros",
            julian_day,
            libephemeris_core::errors::Error::NonFiniteArgument { value: julian_day },
        ));
    }
    let series = checked_saros_number(julian_day, kind)?;
    if series <= 0 {
        return Ok(None);
    }
    i32::try_from(series).map(Some).map_err(|_| {
        crate::KerykeionError::BackendFailure(format!(
            "libephemeris backend: catalog Saros series {series} is not representable"
        ))
    })
}

/// Map producer type bits in source precedence: total, hybrid, annular,
/// partial, other. Centrality/visibility bits do not alter this label.
fn solar_kind(flags: i32) -> SolarEclipseKind {
    if flags & ECL_TOTAL != 0 {
        SolarEclipseKind::Total
    } else if flags & ECL_ANNULAR_TOTAL != 0 {
        SolarEclipseKind::Hybrid
    } else if flags & ECL_ANNULAR != 0 {
        SolarEclipseKind::Annular
    } else if flags & ECL_PARTIAL != 0 {
        SolarEclipseKind::Partial
    } else {
        SolarEclipseKind::Other
    }
}

/// Map producer type bits in source precedence: total, partial,
/// penumbral, other. Local phase-visibility bits do not alter the label.
fn lunar_kind(flags: i32) -> LunarEclipseKind {
    if flags & ECL_TOTAL != 0 {
        LunarEclipseKind::Total
    } else if flags & ECL_PARTIAL != 0 {
        LunarEclipseKind::Partial
    } else if flags & ECL_PENUMBRAL != 0 {
        LunarEclipseKind::Penumbral
    } else {
        LunarEclipseKind::Other
    }
}

impl EclipseSearchService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Next global solar eclipse after `julian_day` (UT), any type.
    ///
    /// Borrows the sealed Sun/Moon/Earth serving and the configured Delta-T
    /// chain, requesting the forward global walk with mask 0. Only `tret[0]`
    /// and the type bitmask are consumed; contacts have no fields in the
    /// neutral result. All search/provider failures propagate.
    fn next_solar_eclipse(&self, julian_day: f64) -> Result<Option<GlobalSolarEclipse>> {
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .sol_eclipse_maximum_when_glob(julian_day, FLG_SWIEPH, 0, false)
            .map_err(|error| map_leb_error("global solar eclipse", julian_day, error))?;
        Ok(Some(GlobalSolarEclipse {
            time_maximum_jd: value.time,
            kind: solar_kind(value.status),
        }))
    }

    /// Next global lunar eclipse after `julian_day` (UT), any type.
    ///
    /// Uses the sealed tropical geocentric shadow walk, mask 0, forward
    /// direction (`backwards = false`). The global result carries maximum
    /// UT and type only; magnitudes are evaluated through the separate
    /// `lunar_eclipse_magnitudes` capability. Provider/range errors propagate.
    fn next_lunar_eclipse(&self, julian_day: f64) -> Result<Option<GlobalLunarEclipse>> {
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .lun_eclipse_maximum_when(julian_day, FLG_SWIEPH, 0, false)
            .map_err(|error| map_leb_error("global lunar eclipse", julian_day, error))?;
        Ok(Some(GlobalLunarEclipse {
            time_maximum_jd: value.time,
            kind: lunar_kind(value.status),
        }))
    }

    /// Solar Saros series at the UT maximum, when the producer's catalog
    /// residual gate matches. Non-positive sentinel values become `None`.
    fn solar_eclipse_saros(&self, julian_day: f64) -> Result<Option<i32>> {
        catalog_saros(julian_day, EclipseKind::Solar)
    }

    /// Lunar Saros series at the UT maximum, with the same positive-match
    /// policy as the solar channel. Inex is deliberately not requested.
    fn lunar_eclipse_saros(&self, julian_day: f64) -> Result<Option<i32>> {
        catalog_saros(julian_day, EclipseKind::Lunar)
    }

    /// Global gamma near `julian_day` (UT), in Earth radii, unrounded.
    ///
    /// The sealed solver minimizes gamma over ±0.125 days using golden-section
    /// search (60 iterations, 1e-8-day width stop) and re-evaluates at the solved
    /// maximum. This does not replace the search's reported maximum. Provider
    /// errors propagate to the optional-field omission policy in the consumer.
    fn solar_eclipse_gamma(&self, julian_day: f64) -> Result<Option<f64>> {
        Session::from_context(self.context_for(None)?)
            .sol_eclipse_max_time(julian_day, None, MAXIMUM_HALF_WINDOW_DAYS)
            .map(|(_, gamma)| Some(gamma))
            .map_err(|error| map_leb_error("solar eclipse gamma", julian_day, error))
    }

    /// Local C2-to-C3 duration in minutes through the public native Session.
    /// The captured context and default ephemeris flags select the native
    /// operation. Preserve positive minutes unchanged and map its non-positive
    /// outcome to `None`; rounding remains with the caller. Native failures
    /// retain this operation's existing adapter error mapping.
    fn solar_eclipse_duration_minutes(&self, julian_day: f64) -> Result<Option<f64>> {
        let ctx = self.context_for(None)?;
        Session::from_context(ctx)
            .solar_eclipse_duration_at_ut(julian_day, FLG_SWIEPH)
            .map(|minutes| (minutes > 0.0).then_some(minutes))
            .map_err(|error| match error {
                libephemeris_core::native::SolarDurationError::Where(error)
                | libephemeris_core::native::SolarDurationError::Native(error)
                | libephemeris_core::native::SolarDurationError::Reader { error, .. } => {
                    map_leb_error("solar eclipse duration", julian_day, error)
                }
            })
    }
}

impl LocalEclipseService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Next solar eclipse visible from the specified observer, forward in UT.
    ///
    /// Longitude-first observer at sea level; the producer anchors the
    /// reported maximum to a horizon crossing when needed. Consume exactly
    /// `tret[0]` and `attr[0]`/`attr[2]`/`attr[5]`: diameter magnitude, disk-area
    /// obscuration and true solar altitude (degrees). No refraction is added
    /// to that true-altitude field. Non-finite observers/search failures error;
    /// geographic range validation belongs to the public factory.
    fn next_solar_eclipse_local(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<LocalSolarEclipse>> {
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .sol_eclipse_when_loc(julian_day, [longitude, latitude, 0.0], FLG_SWIEPH, false)
            .map_err(|error| map_leb_error("local solar eclipse", julian_day, error))?;
        Ok(Some(LocalSolarEclipse {
            time_maximum_jd: solar_times(value.times)[0],
            kind: solar_kind(value.status),
            magnitude: value.attributes[0],
            obscuration: value.attributes[2],
            sun_altitude: value.attributes[5],
        }))
    }

    /// Next lunar eclipse visible from the specified observer, forward in UT.
    ///
    /// The observer uses longitude/latitude degrees and 0 m altitude. Read
    /// `tret[0]` (possibly re-anchored to moonrise/moonset) and circumstance
    /// `attr[0]`/`attr[1]` for umbral/penumbral magnitudes. Read the producer
    /// attributes unchanged (umbral is 0 for penumbral-only events); no extra
    /// zero-floor is imposed. Non-finite observers error; coordinate range
    /// validation belongs to the public factory.
    fn next_lunar_eclipse_local(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<LocalLunarEclipse>> {
        let value = crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .lun_eclipse_when_loc(julian_day, [longitude, latitude, 0.0], FLG_SWIEPH, false)
            .map_err(|error| map_leb_error("local lunar eclipse", julian_day, error))?;
        Ok(Some(LocalLunarEclipse {
            time_maximum_jd: value.times[0],
            kind: lunar_kind(value.status),
            magnitude_umbral: value.attributes[0],
            magnitude_penumbral: value.attributes[1],
        }))
    }

    /// Circumstance umbral/penumbral magnitudes at an explicit UT instant.
    ///
    /// Use the same `lun_eclipse_how` attribute pair as the source with a
    /// dummy (0°, 0°, 0 m) observer. Those two fields are site-independent,
    /// unlike the unused visibility/altitude fields. Read attributes unchanged:
    /// umbral is 0 for penumbral-only events, while penumbral can be negative
    /// away from an eclipse. Separate floored helpers would lose that signed
    /// circumstance channel. Provider errors propagate.
    fn lunar_eclipse_magnitudes(&self, julian_day: f64) -> Result<(f64, f64)> {
        crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .lun_eclipse_how(julian_day, [0.0, 0.0, 0.0], FLG_SWIEPH)
            .map(|value| (value.attributes[0], value.attributes[1]))
            .map_err(|error| map_leb_error("lunar eclipse magnitudes", julian_day, error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_precedence_ignores_visibility_and_centrality() {
        use libephemeris_core::constants::{ECL_CENTRAL, ECL_VISIBLE};
        let extra = ECL_CENTRAL | ECL_VISIBLE;
        assert_eq!(solar_kind(ECL_TOTAL | extra), SolarEclipseKind::Total);
        assert_eq!(
            lunar_kind(ECL_PENUMBRAL | extra),
            LunarEclipseKind::Penumbral
        );
        assert_eq!(
            solar_kind(ECL_TOTAL | ECL_ANNULAR_TOTAL),
            SolarEclipseKind::Total
        );
        assert_eq!(
            solar_kind(ECL_ANNULAR_TOTAL | ECL_ANNULAR),
            SolarEclipseKind::Hybrid
        );
        assert_eq!(
            solar_kind(ECL_ANNULAR | ECL_PARTIAL),
            SolarEclipseKind::Annular
        );
        assert_eq!(solar_kind(ECL_PARTIAL), SolarEclipseKind::Partial);
        assert_eq!(solar_kind(0), SolarEclipseKind::Other);
        assert_eq!(lunar_kind(ECL_TOTAL | ECL_PARTIAL), LunarEclipseKind::Total);
        assert_eq!(
            lunar_kind(ECL_PARTIAL | ECL_PENUMBRAL),
            LunarEclipseKind::Partial
        );
        assert_eq!(lunar_kind(ECL_PENUMBRAL), LunarEclipseKind::Penumbral);
        assert_eq!(lunar_kind(0), LunarEclipseKind::Other);
    }
}
