//! Typed eclipse scans, independent guarded enrichments and canonical field metadata.
use super::{
    Datelike, EclipseEphemeris, EclipseSearchResult, KerykeionError, LunarEclipse,
    LunarEclipseKind, LunarEclipseType, MAX_COUNT, Result, SiderealMode, SolarEclipse,
    SolarEclipseKind, SolarEclipseType, ZodiacConfig, ZodiacType,
};
use crate::foundation::angles::{validate_latitude, validate_longitude_strict};
use crate::techniques::progressions::{NativeProgressionCalendar, ProgressionCalendar};

/// Public masks captured once at the application boundary.
#[derive(Clone, Copy, Debug)]
pub struct EclipseFlags {
    /// Total eclipse bit.
    pub total: i32,
    /// Hybrid solar eclipse bit.
    pub annular_total: i32,
    /// Annular solar eclipse bit.
    pub annular: i32,
    /// Partial eclipse bit.
    pub partial: i32,
    /// Penumbral lunar eclipse bit.
    pub penumbral: i32,
}
impl Default for EclipseFlags {
    fn default() -> Self {
        Self {
            total: 4,
            annular_total: 32,
            annular: 8,
            partial: 16,
            penumbral: 64,
        }
    }
}
impl EclipseFlags {
    /// Classify actual return bits in the public solar precedence.
    pub fn solar(self, value: i32) -> SolarEclipseKind {
        if value & self.total != 0 {
            SolarEclipseKind::Total
        } else if value & self.annular_total != 0 {
            SolarEclipseKind::Hybrid
        } else if value & self.annular != 0 {
            SolarEclipseKind::Annular
        } else if value & self.partial != 0 {
            SolarEclipseKind::Partial
        } else {
            SolarEclipseKind::Other
        }
    }
    /// Classify actual return bits in the public lunar precedence.
    pub fn lunar(self, value: i32) -> LunarEclipseKind {
        if value & self.total != 0 {
            LunarEclipseKind::Total
        } else if value & self.partial != 0 {
            LunarEclipseKind::Partial
        } else if value & self.penumbral != 0 {
            LunarEclipseKind::Penumbral
        } else {
            LunarEclipseKind::Other
        }
    }
}

/// One calculated model and the exact public constructor keywords that produced it.
#[derive(Debug, Clone)]
pub struct EclipseRecord<T> {
    /// Typed public result.
    pub value: T,
    /// Provided fields, in declaration/evaluation order; omitted defaults stay omitted.
    pub fields: Vec<&'static str>,
}
/// Eclipse search results with construction metadata, without an intermediate document.
#[derive(Debug, Clone)]
pub struct EclipseRecords {
    /// Solar results in scan order.
    pub solar: Vec<EclipseRecord<SolarEclipse>>,
    /// Lunar results in scan order.
    pub lunar: Vec<EclipseRecord<LunarEclipse>>,
    /// Optional observer latitude and east longitude, in degrees.
    pub location: Option<(f64, f64)>,
}
impl EclipseRecords {
    /// Discard construction metadata for ordinary Rust/CLI consumers.
    pub fn into_result(self) -> EclipseSearchResult {
        EclipseSearchResult {
            solar_eclipses: self.solar.into_iter().map(|r| r.value).collect(),
            lunar_eclipses: self.lunar.into_iter().map(|r| r.value).collect(),
            latitude: self.location.map(|p| p.0),
            longitude: self.location.map(|p| p.1),
        }
    }
}

pub(super) fn ensure(count: i64) -> Result<usize> {
    if count < 0 {
        return Err(KerykeionError::value_error("count must be non-negative"));
    }
    if count > i64::from(MAX_COUNT) {
        return Err(KerykeionError::value_error(format!(
            "count too large (> {MAX_COUNT} events per eclipse type). Request fewer events per search."
        )));
    }
    Ok(count as usize)
}
fn ordinary(error: &KerykeionError) -> bool {
    !error.is_interruption()
}
fn guarded<E: EclipseEphemeris + ?Sized, T>(
    provider: &E,
    label: &'static str,
    result: Result<T>,
) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if ordinary(&error) => {
            provider.diagnostic(label, &error)?;
            Ok(None)
        }
        Err(error) => Err(error),
    }
}
/// Wrap a failed search without losing its original typed cause.
/// `detail` is the original backend/extension message, never a reconstructed frame.
pub fn search_failure(kind: &str, jd: f64, detail: &str, cause: KerykeionError) -> KerykeionError {
    KerykeionError::ApplicationWithCause {
        message: format!(
            "{kind} eclipse search failed at JD {jd:.5}: {detail}. This usually means the search reached a date outside the available ephemeris range; use a start_year/count combination covered by the installed ephemeris data."
        ),
        cause: Box::new(cause),
    }
}

struct ZodiacFields {
    longitude: f64,
    sign: String,
    sign_num: i64,
    degree: f64,
}
fn longitude<E: EclipseEphemeris + ?Sized>(
    provider: &E,
    jd: f64,
    solar: bool,
) -> Result<Option<ZodiacFields>> {
    let result = (|| {
        let value = if solar {
            provider.sun_longitude(jd)?
        } else {
            provider.moon_longitude(jd)?
        }
        .rem_euclid(360.0);
        let point = crate::foundation::angles::point_from_degree(
            value,
            if solar { "Sun" } else { "Moon" },
            crate::foundation::points::PointType::AstrologicalPoint,
        )?;
        Ok(ZodiacFields {
            longitude: crate::foundation::numbers::round_half_even(value, 6),
            sign: point.sign.code().into(),
            sign_num: i64::from(point.sign_num),
            degree: crate::foundation::numbers::round_half_even(point.position, 6),
        })
    })();
    guarded(provider, "Eclipse zodiac enrichment failed: %s", result)
}
fn round(value: Option<f64>, places: usize) -> Option<f64> {
    value.map(|v| crate::foundation::numbers::round_half_even(v, places))
}
const ZODIAC_FIELDS: [&str; 4] = ["ecliptic_longitude", "sign", "sign_num", "degree"];

fn solar<E: EclipseEphemeris + ?Sized>(
    provider: &E,
    start: f64,
    count: usize,
    location: Option<(f64, f64)>,
    calendar: &dyn ProgressionCalendar,
) -> Result<Vec<EclipseRecord<SolarEclipse>>> {
    let mut results = Vec::with_capacity(count);
    let mut jd = start;
    for _ in 0..count {
        let found = match location {
            Some((lat, lng)) => provider.next_solar_local(jd, lat, lng),
            None => provider.next_solar_global(jd),
        }
        .map_err(|e| {
            provider.scan_failure(
                if location.is_some() {
                    "Local solar"
                } else {
                    "Global solar"
                },
                jd,
                e,
            )
        })?;
        let Some(hit) = found else { break };
        if hit.time_maximum_jd == 0.0 {
            break;
        }
        let maximum = hit.time_maximum_jd;
        let mut value = SolarEclipse {
            eclipse_type: SolarEclipseType::classify(hit.kind).as_str().into(),
            maximum_jd: maximum,
            datestamp: crate::techniques::predictive::jd_to_iso_utc_with_calendar(
                calendar, maximum,
            )?,
            magnitude: if location.is_some() {
                round(hit.magnitude, 6)
            } else {
                None
            },
            obscuration: if location.is_some() {
                round(hit.obscuration, 6)
            } else {
                None
            },
            sun_altitude: if location.is_some() {
                round(hit.sun_altitude, 4)
            } else {
                None
            },
            ecliptic_longitude: None,
            sign: None,
            sign_num: None,
            degree: None,
            saros: None,
            inex: None,
            gamma: None,
            duration_minutes: None,
        };
        let mut fields = vec![
            "type",
            "maximum_jd",
            "datestamp",
            "magnitude",
            "obscuration",
        ];
        if location.is_some() {
            fields.push("sun_altitude");
        }
        if let Some(zodiac) = longitude(provider, maximum, true)? {
            value.ecliptic_longitude = Some(zodiac.longitude);
            value.sign = Some(zodiac.sign);
            value.sign_num = Some(zodiac.sign_num);
            value.degree = Some(zodiac.degree);
            fields.extend(ZODIAC_FIELDS);
        }
        if let Some(saros) = guarded(
            provider,
            "Saros lookup failed: %s",
            provider.solar_saros_field(maximum, hit.saros),
        )?
        .flatten()
        .filter(|n| *n > 0)
        {
            value.saros = Some(saros);
            fields.push("saros");
        }
        if location.is_none() {
            if let Some(gamma) = guarded(
                provider,
                "Gamma lookup failed: %s",
                provider.solar_gamma(maximum, hit.gamma),
            )?
            .flatten()
            {
                value.gamma = Some(crate::foundation::numbers::round_half_even(gamma, 6));
                fields.push("gamma");
            }
            if let Some(duration) = guarded(
                provider,
                "Duration lookup failed: %s",
                provider.solar_duration_field(maximum, hit.duration_minutes),
            )?
            .flatten()
            {
                value.duration_minutes = round(duration.filter(|v| *v > 0.0), 4);
                fields.push("duration_minutes");
            }
        }
        results.push(EclipseRecord { value, fields });
        jd = maximum + 10.0;
    }
    Ok(results)
}
fn lunar<E: EclipseEphemeris + ?Sized>(
    provider: &E,
    start: f64,
    count: usize,
    location: Option<(f64, f64)>,
    calendar: &dyn ProgressionCalendar,
) -> Result<Vec<EclipseRecord<LunarEclipse>>> {
    let mut results = Vec::with_capacity(count);
    let mut jd = start;
    for _ in 0..count {
        let found = match location {
            Some((lat, lng)) => provider.next_lunar_local(jd, lat, lng),
            None => provider.next_lunar_global(jd),
        }
        .map_err(|e| {
            provider.scan_failure(
                if location.is_some() {
                    "Local lunar"
                } else {
                    "Global lunar"
                },
                jd,
                e,
            )
        })?;
        let Some(hit) = found else { break };
        if hit.time_maximum_jd == 0.0 {
            break;
        }
        let maximum = hit.time_maximum_jd;
        let mut value = LunarEclipse {
            eclipse_type: LunarEclipseType::classify(hit.kind).as_str().into(),
            maximum_jd: maximum,
            datestamp: crate::techniques::predictive::jd_to_iso_utc_with_calendar(
                calendar, maximum,
            )?,
            magnitude_umbral: None,
            magnitude_penumbral: None,
            ecliptic_longitude: None,
            sign: None,
            sign_num: None,
            degree: None,
            saros: None,
            inex: None,
        };
        let mut fields = vec!["type", "maximum_jd", "datestamp"];
        let magnitudes = if location.is_some() {
            fields.extend(["magnitude_umbral", "magnitude_penumbral"]);
            Some((hit.magnitude_umbral, hit.magnitude_penumbral))
        } else {
            guarded(
                provider,
                "Lunar magnitude lookup failed: %s",
                provider.lunar_magnitude_fields(maximum),
            )?
        };
        if let Some((umbral, penumbral)) = magnitudes {
            value.magnitude_umbral = round(umbral, 6);
            value.magnitude_penumbral = round(penumbral, 6);
            if location.is_none() {
                if umbral.is_some() {
                    fields.push("magnitude_umbral");
                }
                if penumbral.is_some() {
                    fields.push("magnitude_penumbral");
                }
            }
        }
        if let Some(zodiac) = longitude(provider, maximum, false)? {
            value.ecliptic_longitude = Some(zodiac.longitude);
            value.sign = Some(zodiac.sign);
            value.sign_num = Some(zodiac.sign_num);
            value.degree = Some(zodiac.degree);
            fields.extend(ZODIAC_FIELDS);
        }
        if let Some(saros) = guarded(
            provider,
            "Saros lookup failed: %s",
            provider.lunar_saros_field(maximum, hit.saros),
        )?
        .flatten()
        .filter(|n| *n > 0)
        {
            value.saros = Some(saros);
            fields.push("saros");
        }
        results.push(EclipseRecord { value, fields });
        jd = maximum + 10.0;
    }
    Ok(results)
}

/// Admitted count, observer and zodiac configuration for a paired eclipse search.
#[derive(Clone, Copy, Debug)]
pub struct EclipseSearch {
    count: usize,
    config: ZodiacConfig,
    location: Option<(f64, f64)>,
}

impl EclipseSearch {
    /// Number of eclipses requested for each of the two event families.
    pub fn count(self) -> usize {
        self.count
    }
}

/// Validate count, coordinates and zodiac before acquiring a backend.
///
/// Coordinates are degrees north and east. A missing observer selects global
/// events. Refuses counts outside the search capacity, impossible coordinates
/// and a sidereal frame without a supported mode.
pub fn validate_search(
    count: i64,
    zodiac_type: ZodiacType,
    mode: Option<SiderealMode>,
    location: Option<(f64, f64)>,
) -> Result<EclipseSearch> {
    let count = ensure(count)?;
    if let Some((lat, lng)) = location {
        validate_latitude(lat)?;
        validate_longitude_strict(lng)?;
    }
    let sidereal =
        crate::techniques::predictive::search_sidereal_mode(zodiac_type, mode, "EclipseFactory")?;
    Ok(EclipseSearch {
        count,
        config: ZodiacConfig {
            zodiac: zodiac_type,
            sidereal,
        },
        location,
    })
}

/// Configure and execute paired eclipse scans with the selected calendar.
/// Apparent positions use the admitted frame. Optional enrichment failures are
/// logged independently. Search and callback failures retain their causes.
pub fn search_with_calendar<E: EclipseEphemeris + ?Sized>(
    provider: &E,
    year: Option<i32>,
    request: EclipseSearch,
    calendar: &dyn ProgressionCalendar,
    configure: Option<&dyn Fn(ZodiacConfig) -> Result<()>>,
) -> Result<EclipseRecords> {
    let EclipseSearch {
        count,
        config,
        location,
    } = request;
    if let Some(mode) = config.sidereal {
        provider.validate_sidereal_mode(mode)?;
    }
    let start =
        provider.search_start(year.unwrap_or_else(|| chrono::Utc::now().year()), calendar)?;
    if let Some(configure) = configure {
        configure(config)?;
    }
    Ok(EclipseRecords {
        solar: solar(provider, start, count, location, calendar)?,
        lunar: lunar(provider, start, count, location, calendar)?,
        location,
    })
}

pub(super) fn search<E: EclipseEphemeris + ?Sized>(
    provider: &E,
    year: Option<i32>,
    count: i64,
    zodiac: ZodiacType,
    mode: Option<SiderealMode>,
    location: Option<(f64, f64)>,
) -> Result<EclipseSearchResult> {
    let request = validate_search(count, zodiac, mode, location)?;
    search_with_calendar(provider, year, request, &NativeProgressionCalendar, None)
        .map(EclipseRecords::into_result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masks_use_public_precedence() {
        let flags = EclipseFlags {
            total: 512,
            ..EclipseFlags::default()
        };
        assert_eq!(flags.solar(512 | 32), SolarEclipseKind::Total);
        assert_eq!(flags.solar(32 | 8), SolarEclipseKind::Hybrid);
        assert_eq!(flags.lunar(16 | 64), LunarEclipseKind::Partial);
        assert_eq!(flags.annular, 8);
        assert_eq!(flags.penumbral, 64);
        assert_eq!(flags.solar(8), SolarEclipseKind::Annular);
        assert_eq!(flags.lunar(64), LunarEclipseKind::Penumbral);

        let custom = EclipseFlags {
            annular: 128,
            penumbral: 256,
            ..flags
        };
        assert_eq!(custom.solar(128), SolarEclipseKind::Annular);
        assert_eq!(custom.lunar(256), LunarEclipseKind::Penumbral);
        assert_eq!(custom.solar(8), SolarEclipseKind::Other);
        assert_eq!(custom.lunar(64), LunarEclipseKind::Other);
    }
    #[test]
    fn typed_count_refusals_are_value_errors() {
        for count in [-1, 1001] {
            assert!(matches!(
                ensure(count),
                Err(KerykeionError::InvalidValue(_))
            ));
        }
    }
    #[test]
    fn stored_models_preserve_integer_metadata_without_float_projection() {
        let input = serde_json::json!({"type":"owned metadata","maximum_jd":12.5,"datestamp":"owned stamp","sign_num":i64::MIN,"saros":9_007_199_254_740_993_i64});
        let solar: SolarEclipse = serde_json::from_value(input.clone()).unwrap();
        let lunar: LunarEclipse = serde_json::from_value(input).unwrap();
        for value in [
            serde_json::to_value(solar).unwrap(),
            serde_json::to_value(lunar).unwrap(),
        ] {
            assert_eq!(value["sign_num"], serde_json::json!(i64::MIN));
            assert_eq!(value["saros"], serde_json::json!(9_007_199_254_740_993_i64));
        }
    }
}
