//! Permissive Rust civil input and clock/ISO convenience parameters.
use crate::configuration::settings::{
    DEFAULT_HOUSE_SYSTEM, DEFAULT_NAKSHATRA_AYANAMSA, DEFAULT_PERSPECTIVE, DEFAULT_ZODIAC_TYPE,
};
use crate::foundation::enums::ZodiacType;
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::{HouseSystem, Perspective, SiderealMode};

// ---------------------------------------------------------------------------
// Creation parameters
// ---------------------------------------------------------------------------

/// Birth/event data for [`super::create_subject`].
///
/// `year` uses astronomical numbering (0 = 1 BCE, −1 = 2 BCE). Date/time
/// components left as `None` default to the current moment in the subject's
/// timezone. `online = true` resolves missing coordinates/timezone through
/// GeoNames (see [`super::create_subject_with_transport`]); the offline
/// convenience [`super::create_subject`] refuses it explicitly, and offline mode
/// requires `tz_str`, `lat` and `lng`.
#[derive(Debug, Clone, PartialEq)]
pub struct BirthData {
    /// Subject name.
    pub name: String,
    /// Year (astronomical numbering).
    pub year: Option<i32>,
    /// Month (1–12).
    pub month: Option<i32>,
    /// Day of month.
    pub day: Option<i32>,
    /// Hour (0–23).
    pub hour: Option<i32>,
    /// Minute (0–59).
    pub minute: Option<i32>,
    /// Seconds (0–59).
    pub seconds: u8,
    /// City name (defaults to Greenwich).
    pub city: Option<String>,
    /// Nation code (defaults to GB).
    pub nation: Option<String>,
    /// Longitude east-positive.
    pub lng: Option<f64>,
    /// Latitude north-positive.
    pub lat: Option<f64>,
    /// IANA timezone key.
    pub tz_str: Option<String>,
    /// Fetch missing coordinates/timezone online through GeoNames
    /// ([`super::create_subject_with_transport`]); the offline [`super::create_subject`]
    /// refuses `true` explicitly. Defaults to `false` (offline-first);
    /// the pin's constructors default to `True`.
    pub online: bool,
    /// GeoNames username for online lookups (`None` = environment, then
    /// the shared default with its warning unless suppressed).
    pub geonames_username: Option<String>,
    /// GeoNames cache TTL in days (`None` = 30, like the source).
    pub cache_expire_after_days: Option<u32>,
    /// Suppress the shared-default-username warning on online lookups.
    pub suppress_geonames_warning: bool,
    /// Zodiac system.
    pub zodiac_type: ZodiacType,
    /// Sidereal mode (sidereal charts only).
    pub sidereal_mode: Option<SiderealMode>,
    /// Requested house system.
    pub houses_system: HouseSystem,
    /// Calculation perspective.
    pub perspective_type: Perspective,
    /// DST disambiguator: `Some(true)` larger offset, `Some(false)`
    /// smaller, `None` raises on non-unique wall times (above 1902).
    pub is_dst: Option<bool>,
    /// Pre-resolved whole-second UTC offset overriding zone re-localization.
    ///
    /// Internal hook mirroring the pin's `lmt_offset_seconds`
    /// (`from_iso_utc_time`/`from_current_time` resolve the zone period from
    /// the unambiguous instant and bypass the wall-time lookup, so a wall
    /// time past an IANA LMT→standard transition cannot land on the wrong
    /// period). `None` takes the normal `is_dst` wall-time path; `Some`
    /// ignores `is_dst`, like the source. Not persisted on the subject.
    pub lmt_offset_seconds: Option<i32>,
    /// Observer altitude in meters (topocentric charts).
    pub altitude: Option<f64>,
    /// Points to calculate (`None` → defaults).
    pub active_points: Option<Vec<AstrologicalPoint>>,
    /// Whether to attach the lunar-phase summary.
    pub calculate_lunar_phase: bool,
    /// Whether to compute Ptolemaic essential dignities for the classical
    /// planets (source `ChartConfiguration.calculate_dignities`).
    pub calculate_dignities: bool,
    /// Whether to compute Vedic nakshatra/pada/lord for every point and
    /// fixed star (source `ChartConfiguration.calculate_nakshatra`).
    pub calculate_nakshatra: bool,
    /// Whether to compute Gauquelin diurnal sectors for every point and
    /// fixed star plus the 36-sector cusp ring (source
    /// `ChartConfiguration.calculate_gauquelin`). Earth-centred charts
    /// only; other perspectives skip silently, like the source.
    pub calculate_gauquelin: bool,
    /// Whether to compute local-space azimuth/altitude above the horizon
    /// for every point and fixed star (source
    /// `ChartConfiguration.calculate_local_space`). Earth-centred charts
    /// only; other perspectives skip silently, like the source.
    pub calculate_local_space: bool,
    /// Whether to compute nutation/obliquity parameters for the chart
    /// moment (source `ChartConfiguration.calculate_nutation`). Unlike the
    /// horizon enrichments this has no perspective gate — the pin reads
    /// the same ECL_NUT words on every frame, recomputing them when the
    /// out-of-bounds block did not fetch them (non-geocentric charts).
    /// A backend failure warns and leaves `nutation` unset, like the
    /// pin's try/except.
    pub calculate_nutation: bool,
    /// Ayanamsa rotating non-sidereal longitudes into the sidereal frame
    /// for the nakshatra division only (source
    /// `ChartConfiguration.nakshatra_ayanamsa`). Ignored on sidereal
    /// charts; `None` keeps the legacy uncorrected behaviour with a
    /// warning.
    pub nakshatra_ayanamsa: Option<SiderealMode>,
    /// Reference epoch (JD) of a `USER` ayanamsa definition.
    pub custom_ayanamsa_t0: Option<f64>,
    /// Ayanamsa value at a `USER` reference epoch.
    pub custom_ayanamsa_ayan_t0: Option<f64>,
    /// Catalog fixed stars to calculate.
    pub active_fixed_stars: Option<Vec<String>>,
}

impl Default for BirthData {
    fn default() -> Self {
        BirthData {
            name: "Now".to_owned(),
            year: None,
            month: None,
            day: None,
            hour: None,
            minute: None,
            seconds: 0,
            city: None,
            nation: None,
            lng: None,
            lat: None,
            tz_str: None,
            online: false,
            geonames_username: None,
            cache_expire_after_days: None,
            suppress_geonames_warning: false,
            zodiac_type: DEFAULT_ZODIAC_TYPE,
            sidereal_mode: None,
            houses_system: DEFAULT_HOUSE_SYSTEM,
            perspective_type: DEFAULT_PERSPECTIVE,
            is_dst: None,
            lmt_offset_seconds: None,
            altitude: None,
            active_points: None,
            calculate_lunar_phase: true,
            calculate_dignities: false,
            calculate_nakshatra: false,
            calculate_gauquelin: false,
            calculate_local_space: false,
            calculate_nutation: false,
            nakshatra_ayanamsa: Some(DEFAULT_NAKSHATRA_AYANAMSA),
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            active_fixed_stars: None,
        }
    }
}

/// Parameters for [`super::create_subject_from_iso_utc`] and
/// [`super::create_subject_from_iso_utc_with_transport`].
///
/// The `from_iso_utc_time` counterpart: `birth` carries every location and
/// chart option, while the date/time components and `is_dst` ride the
/// instant and are ignored. `birth.tz_str` defaults to `"Etc/GMT"` when
/// `None` (the pin default, never looked up); an explicit `""` is kept
/// verbatim and fails at timezone resolution, like the pin. `birth.online`
/// resolves missing coordinates through `transport` under the ISO
/// username/parse rules.
#[derive(Debug, Clone, PartialEq)]
pub struct IsoUtcData {
    /// Location/chart parameters (date components and `is_dst` ignored).
    pub birth: BirthData,
    /// ISO-8601 UTC instant (pin `iso_utc_time`).
    pub iso_utc_time: String,
}

/// Parameters for [`super::create_subject_from_current_time`] and
/// [`super::create_subject_from_current_time_with_transport`].
///
/// The `from_current_time` counterpart: `birth` carries every location and
/// chart option, while the date/time components and `is_dst` ride the
/// captured instant and are ignored. `now_utc` is the instant the pin reads
/// from the system clock; `None` reads it here, `Some` injects a fixed
/// instant so tests stay deterministic (a port-owned seam: the pin always
/// reads the clock).
#[derive(Debug, Clone, PartialEq)]
pub struct CurrentData {
    /// Location/chart parameters (date components and `is_dst` ignored).
    pub birth: BirthData,
    /// Fixed instant instead of the system clock (`None` = read the clock).
    pub now_utc: Option<chrono::DateTime<chrono::Utc>>,
}
