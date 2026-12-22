//! Typed return configuration, native crossing selection and subject requests.
use super::{
    AstrologicalPoint, BackendReturns, BirthData, BodyId, EphemerisBackend, KerykeionError,
    LUNAR_PERIOD_DAYS, Perspective, PositionRequest, PositionService, Result,
    ReturnCrossingRequest, ReturnEphemeris, ReturnFactory, ReturnLocation, ReturnOptions,
    ReturnSubject, ReturnType, SECOND_DAYS, SOLAR_PERIOD_DAYS, SiderealMode, Subject, ZodiacType,
    find_longitude_crossing, find_node_crossing, helio_mean_period, search, standard_body_id,
};
use crate::backend::ReturnCrossingService;
use crate::subjects::location::{FetchGeonames, GeonamesTransport};

/// Resolved enrichment settings, read once from a public return factory.
#[derive(Debug, Clone, PartialEq)]
pub struct ReturnConfiguration {
    /// Catalog names; absence inherits at initialization only.
    pub active_fixed_stars: Option<Vec<String>>,
    /// Recompute the point dignities.
    pub calculate_dignities: bool,
    /// Recompute the point nakshatras.
    pub calculate_nakshatra: bool,
    /// Recompute the Gauquelin sectors.
    pub calculate_gauquelin: bool,
    /// Recompute the instant's nutation.
    pub calculate_nutation: bool,
    /// Recompute local horizon coordinates.
    pub calculate_local_space: bool,
    /// Non-sidereal nakshatra frame; None selects the uncorrected division.
    pub nakshatra_ayanamsa: Option<SiderealMode>,
    /// Custom sidereal epoch, Julian days.
    pub custom_ayanamsa_t0: Option<f64>,
    /// Custom sidereal angle, degrees at the epoch.
    pub custom_ayanamsa_ayan_t0: Option<f64>,
}
/// Explicit enrichment arguments before initialization's additive inheritance.
#[derive(Debug, Clone, Default)]
pub struct ReturnEnrichments {
    /// Existing typed options and the omitted/explicit-null ayanamsa distinction.
    pub options: ReturnOptions,
    /// Enable Gauquelin sectors in addition to the natal settings.
    pub calculate_gauquelin: bool,
    /// Enable nutation in addition to the natal settings.
    pub calculate_nutation: bool,
    /// Enable local-space geometry in addition to the natal settings.
    pub calculate_local_space: bool,
    /// Override the natal custom epoch when present.
    pub custom_ayanamsa_t0: Option<f64>,
    /// Override the natal custom angle when present.
    pub custom_ayanamsa_ayan_t0: Option<f64>,
}
/// Infer enrichment from the selected natal points, then validate custom modes.
/// An explicit null nakshatra mode remains distinct from an omitted argument.
pub fn resolve_configuration(
    natal: &Subject,
    input: ReturnEnrichments,
    default_ayanamsa: Option<SiderealMode>,
) -> Result<ReturnConfiguration> {
    let points: Vec<_> = natal
        .active_points
        .iter()
        .filter_map(|point| natal.point(*point))
        .collect();
    let has_nakshatra = points.iter().any(|point| point.nakshatra.is_some());
    let configuration = ReturnConfiguration {
        active_fixed_stars: input.options.active_fixed_stars.or_else(|| {
            (!natal.fixed_stars.is_empty()).then(|| {
                natal
                    .fixed_stars
                    .iter()
                    .map(|point| point.name.clone())
                    .collect()
            })
        }),
        calculate_dignities: input.options.calculate_dignities
            || points.iter().any(|point| point.essential_dignity.is_some()),
        calculate_nakshatra: input.options.calculate_nakshatra || has_nakshatra,
        calculate_gauquelin: input.calculate_gauquelin || natal.gauquelin_sector_cusps.is_some(),
        calculate_nutation: input.calculate_nutation || natal.nutation.is_some(),
        calculate_local_space: input.calculate_local_space
            || points.iter().any(|point| point.azimuth.is_some()),
        nakshatra_ayanamsa: input.options.nakshatra_ayanamsa.unwrap_or({
            if has_nakshatra {
                natal.nakshatra_ayanamsa
            } else {
                default_ayanamsa
            }
        }),
        custom_ayanamsa_t0: input.custom_ayanamsa_t0.or(natal.custom_ayanamsa_t0),
        custom_ayanamsa_ayan_t0: input
            .custom_ayanamsa_ayan_t0
            .or(natal.custom_ayanamsa_ayan_t0),
    };
    if natal.sidereal_mode == Some(SiderealMode::User)
        && (configuration.custom_ayanamsa_t0.is_none()
            || configuration.custom_ayanamsa_ayan_t0.is_none())
    {
        return Err(search::invalid(
            "PlanetaryReturnFactory requires both custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0 when sidereal_mode='USER'.",
        ));
    }
    if configuration.calculate_nakshatra
        && configuration.nakshatra_ayanamsa == Some(SiderealMode::User)
        && natal.zodiac_type != ZodiacType::Sidereal
        && (configuration.custom_ayanamsa_t0.is_none()
            || configuration.custom_ayanamsa_ayan_t0.is_none())
    {
        return Err(search::invalid(
            "nakshatra_ayanamsa='USER' requires both custom_ayanamsa_t0 (reference epoch as Julian Day) and custom_ayanamsa_ayan_t0 (ayanamsa value in degrees at t0) to be set.",
        ));
    }
    Ok(configuration)
}
/// Public location arguments captured before native GeoNames acquisition.
#[derive(Debug, Clone)]
pub struct ReturnLocationInput {
    /// City metadata; required in online mode.
    pub city: Option<String>,
    /// Country metadata; required in online mode.
    pub nation: Option<String>,
    /// East-positive longitude in degrees.
    pub lng: Option<f64>,
    /// North-positive latitude in degrees.
    pub lat: Option<f64>,
    /// IANA timezone key.
    pub tz_str: Option<String>,
    /// Whether missing coordinates/timezone may be acquired.
    pub online: bool,
    /// Explicit GeoNames credential.
    pub username: Option<String>,
    /// Native cache TTL in days.
    pub cache_days: u32,
    /// Observer height in metres.
    pub altitude: Option<f64>,
}
/// Complete location and public acquisition metadata.
#[derive(Debug, Clone)]
pub struct ResolvedReturnLocation {
    /// The actual location used to cast and search.
    pub location: ReturnLocation,
    /// Selected public credential, never included in a diagnostic.
    pub username: Option<String>,
    /// Original ordered GeoNames response, only when a lookup ran.
    pub city_data: Option<Vec<(String, serde_json::Value)>>,
}
/// Identify the first missing place field required for online return charts.
/// Empty strings are missing. Coordinates and timezone do not affect this check.
pub fn missing_online_place(
    city: Option<&str>,
    nation: Option<&str>,
    online: bool,
) -> Option<&'static str> {
    if !online {
        return None;
    }
    [
        (
            city,
            "You need to set the city if you want to use the online mode!",
        ),
        (
            nation,
            "You need to set the nation if you want to use the online mode!",
        ),
    ]
    .into_iter()
    .find_map(|(value, message)| value.is_none_or(str::is_empty).then_some(message))
}

/// Resolve the return-specific required-field order through the native client.
/// Existing GeoNames errors and the caller's diagnostic failures propagate.
pub fn resolve_location<T: GeonamesTransport + ?Sized>(
    mut input: ReturnLocationInput,
    transport: &T,
    default_username: &str,
    username_warning: &str,
    diagnostic: &dyn Fn(&str, &str) -> Result<()>,
) -> Result<ResolvedReturnLocation> {
    let missing = input.lat.is_none()
        || input.lng.is_none()
        || input.tz_str.as_ref().is_none_or(|value| value.is_empty());
    if input.username.is_none() && input.online && missing {
        diagnostic("warning", username_warning)?;
        input.username = Some(default_username.into());
    }
    if let Some(message) =
        missing_online_place(input.city.as_deref(), input.nation.as_deref(), input.online)
    {
        return Err(search::invalid(message));
    }
    let mut city_data = None;
    if input.online && missing {
        diagnostic("info", "Fetching timezone/coordinates from geonames")?;
        if input.username.as_ref().is_none_or(|value| value.is_empty()) {
            return Err(search::invalid(
                "You need to set the city and nation if you want to use the online mode!",
            ));
        }
        let mut fetch = FetchGeonames::new(
            input.city.as_deref().unwrap_or_default(),
            input.nation.as_deref().unwrap_or_default(),
            input.username.as_deref().unwrap_or_default(),
            input.cache_days,
            None,
            transport,
        );
        let mut report_error = None;
        let fields = fetch.get_serialized_fields_with_errors(&mut |_, message| {
            if report_error.is_none() {
                report_error = diagnostic("error", message).err();
            }
        })?;
        if let Some(error) = report_error {
            return Err(error);
        }
        let get = |name: &str| {
            fields
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value)
        };
        if ["countryCode", "timezonestr", "lat", "lng"]
            .iter()
            .any(|name| get(name).is_none())
        {
            return Err(search::invalid(
                "No data found for this city, try again! Maybe check your connection?",
            ));
        }
        let number = |name: &str| -> Result<f64> {
            let value = get(name).ok_or_else(|| search::invalid("missing GeoNames coordinate"))?;
            value
                .as_f64()
                .or_else(|| {
                    value
                        .as_str()
                        .and_then(crate::subjects::location::parse_geonames_float)
                })
                .ok_or_else(|| search::invalid("invalid GeoNames coordinate"))
        };
        if input.lng.is_none() {
            input.lng = Some(number("lng")?);
        }
        if input.lat.is_none() {
            input.lat = Some(number("lat")?);
        }
        if input.tz_str.as_ref().is_none_or(|value| value.is_empty()) {
            input.tz_str = get("timezonestr")
                .and_then(|value| value.as_str())
                .map(str::to_owned);
        }
        city_data = Some(fields);
    }
    let location = ReturnLocation::offline(
        input.lng,
        input.lat,
        input.tz_str.as_deref(),
        input.city,
        input.nation,
        input.altitude,
    )?;
    Ok(ResolvedReturnLocation {
        location,
        username: input.username,
        city_data,
    })
}
/// Selected solver family. Solar/lunar retains the original public type text
/// until its validation stage, after checking the natal perspective.
#[derive(Debug, Clone)]
pub enum ReturnSearch {
    /// Solar or lunar longitude crossing.
    SolarLunar(String),
    /// Heliocentric crossing of a standard point.
    Heliocentric(String),
    /// Moon latitude-zero crossing.
    LunarNode,
}
/// Typed subject request after the existing solver and recast-date admission.
#[derive(Debug, Clone)]
pub struct ReturnRecast {
    /// The existing ISO subject request, including all enrichment settings.
    pub request: crate::subjects::subject::IsoUtcData,
    /// Final public subject name, assigned after a solar/lunar recast.
    pub name: String,
    /// The return model's literal discriminator.
    pub return_type: ReturnType,
}
impl ReturnFactory {
    /// Adopt a fully resolved public factory snapshot, without repeating
    /// constructor inheritance after the caller has changed a public field.
    pub fn from_resolved(
        natal: Subject,
        location: ReturnLocation,
        settings: ReturnConfiguration,
    ) -> Self {
        Self {
            natal,
            location,
            active_fixed_stars: settings.active_fixed_stars,
            calculate_dignities: settings.calculate_dignities,
            calculate_nakshatra: settings.calculate_nakshatra,
            calculate_gauquelin: settings.calculate_gauquelin,
            calculate_nutation: settings.calculate_nutation,
            calculate_local_space: settings.calculate_local_space,
            nakshatra_ayanamsa: settings.nakshatra_ayanamsa,
            custom_ayanamsa_t0: settings.custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0: settings.custom_ayanamsa_ayan_t0,
        }
    }
    /// Run the existing crossing/refinement stages and prepare an ISO recast.
    /// Backend callbacks receive typed requests and their errors remain causal.
    pub fn prepare_julian_day<B: PositionService + ReturnCrossingService + ?Sized>(
        &self,
        backend: &B,
        jd: f64,
        search: &ReturnSearch,
        backwards: bool,
        planets: Option<&std::collections::HashMap<String, BodyId>>,
    ) -> Result<ReturnRecast> {
        let (instant, kind, solar) = match search {
            ReturnSearch::SolarLunar(kind) => {
                if self.natal.perspective_type == Perspective::Heliocentric {
                    return Err(search::invalid(
                        "Solar and Lunar returns search geocentric crossings, which never match a natal subject computed with perspective_type='Heliocentric'. Use next_heliocentric_return() (or its from_date/from_iso wrappers) for heliocentric returns.",
                    ));
                }
                if !matches!(
                    self.natal.perspective_type,
                    Perspective::ApparentGeocentric
                        | Perspective::TrueGeocentric
                        | Perspective::Topocentric
                ) {
                    return Err(search::invalid(format!(
                        "Planetary returns are not supported for natal subjects with perspective_type='{}'. Supported perspectives are 'Apparent Geocentric', 'True Geocentric' and 'Topocentric'.",
                        self.natal.perspective_type
                    )));
                }
                let kind = ReturnType::parse_solar_lunar(kind)?;
                let point = if kind == ReturnType::Solar {
                    AstrologicalPoint::Sun
                } else {
                    AstrologicalPoint::Moon
                };
                let natal=self.natal.point(point).ok_or_else(||search::invalid(format!("{} position is required for {kind} return but is not available in the subject.",point.as_str())))?;
                let request = self.return_crossing_request(natal.abs_pos, jd, backwards, false);
                let ephemeris = self.ephemeris(backend, false);
                let solver = if kind == ReturnType::Solar {
                    backend.solar_crossing(&request)
                } else {
                    backend.lunar_crossing(&request)
                };
                let mut result = solver
                    .or_else(|error| {
                        if matches!(error, KerykeionError::UnsupportedCapability { .. }) {
                            find_longitude_crossing(
                                &|day| {
                                    if kind == ReturnType::Solar {
                                        ephemeris.sun_longitude(day)
                                    } else {
                                        ephemeris.moon_longitude(day)
                                    }
                                },
                                natal.abs_pos,
                                jd,
                                backwards,
                                if kind == ReturnType::Solar {
                                    SOLAR_PERIOD_DAYS
                                } else {
                                    LUNAR_PERIOD_DAYS
                                },
                                kind.as_str(),
                            )
                        } else {
                            Err(error)
                        }
                    })
                    .map_err(|error| solver_error(error, kind.as_str(), backwards))?;
                if backwards
                    && let Some(inside) = search::crossing(
                        &|day| {
                            Ok(search::signed_arc(
                                if kind == ReturnType::Solar {
                                    ephemeris.sun_longitude(day)?.0
                                } else {
                                    ephemeris.moon_longitude(day)?.0
                                },
                                natal.abs_pos,
                            ))
                        },
                        jd - SECOND_DAYS,
                        jd,
                    )?
                {
                    result = inside;
                }
                (result, kind, true)
            }
            ReturnSearch::Heliocentric(name) => {
                let point = helio_point(name, planets)?;
                let body = planets
                    .and_then(|table| table.get(name))
                    .copied()
                    .or_else(|| standard_body_id(point))
                    .ok_or_else(|| {
                        search::invalid(format!("Unknown planet for heliocentric return: {name}"))
                    })?;
                let ephemeris = self.ephemeris(backend, true);
                let (target, _) = backend.ecliptic_longitude_speed(&PositionRequest {
                    julian_day: self.natal.julian_day,
                    body,
                    point,
                    zodiac: self.natal.zodiac_type,
                    sidereal: self.natal.sidereal_mode,
                    custom_ayanamsa_t0: self.custom_ayanamsa_t0,
                    custom_ayanamsa_ayan_t0: self.custom_ayanamsa_ayan_t0,
                    perspective: Perspective::Heliocentric,
                    observer: None,
                    planetocentric_center: None,
                })?;
                let request = self.return_crossing_request(target, jd, backwards, true);
                let mut result = backend
                    .heliocentric_crossing(&request, body)
                    .or_else(|error| {
                        if matches!(error, KerykeionError::UnsupportedCapability { .. }) {
                            find_longitude_crossing(
                                &|day| ephemeris.helio_longitude(point, day),
                                target,
                                jd,
                                backwards,
                                helio_mean_period(point),
                                "heliocentric",
                            )
                        } else {
                            Err(error)
                        }
                    })
                    .map_err(|error| solver_error(error, "heliocentric", backwards))?;
                let offset = |day| {
                    Ok(search::signed_arc(
                        ephemeris.helio_longitude(point, day)?.0,
                        target,
                    ))
                };
                if let Some(refined) = search::crossing(
                    &offset,
                    result - 60.0 * SECOND_DAYS,
                    result + 60.0 * SECOND_DAYS,
                )? {
                    result = refined;
                }
                if backwards && let Some(inside) = search::crossing(&offset, jd - SECOND_DAYS, jd)?
                {
                    result = inside;
                }
                (result, ReturnType::Heliocentric, false)
            }
            ReturnSearch::LunarNode => {
                let mut request = self.return_crossing_request(0.0, jd, backwards, false);
                request.zodiac = ZodiacType::Tropical;
                request.sidereal = None;
                request.custom_ayanamsa_t0 = None;
                request.custom_ayanamsa_ayan_t0 = None;
                request.perspective = Perspective::ApparentGeocentric;
                request.observer = None;
                let ephemeris = self.ephemeris(backend, false);
                let mut result = backend
                    .lunar_node_crossing(&request)
                    .map(|value| value.julian_day)
                    .or_else(|error| {
                        if matches!(error, KerykeionError::UnsupportedCapability { .. }) {
                            find_node_crossing(&|day| ephemeris.moon_latitude(day), jd, backwards)
                        } else {
                            Err(error)
                        }
                    })
                    .map_err(|error| solver_error(error, "lunar node crossing", backwards))?;
                if backwards
                    && let Some(inside) =
                        search::crossing(&|day| ephemeris.moon_latitude(day), jd - SECOND_DAYS, jd)?
                {
                    result = inside;
                }
                (result, ReturnType::LunarNodeCrossing, false)
            }
        };
        self.prepare_recast(instant, kind, solar)
    }
    fn ephemeris<'a, B: PositionService + ?Sized>(
        &'a self,
        backend: &'a B,
        heliocentric: bool,
    ) -> BackendReturns<'a, B> {
        let mut service = if heliocentric {
            BackendReturns::for_heliocentric(backend, &self.natal)
        } else {
            BackendReturns::for_session(backend, &self.natal, &self.location)
        };
        service.custom_t0 = self.custom_ayanamsa_t0;
        service.custom_ayan_t0 = self.custom_ayanamsa_ayan_t0;
        service
    }
    fn return_crossing_request(
        &self,
        target: f64,
        jd: f64,
        backwards: bool,
        helio: bool,
    ) -> ReturnCrossingRequest {
        let mut request = self.crossing_request(target, jd, backwards, helio);
        request.custom_ayanamsa_t0 = self.custom_ayanamsa_t0;
        request.custom_ayanamsa_ayan_t0 = self.custom_ayanamsa_ayan_t0;
        if request.perspective == Perspective::Topocentric {
            request.observer = Some((
                self.location.lng,
                self.location.lat,
                self.location.altitude.unwrap_or(0.0),
            ));
        }
        request
    }
    fn prepare_recast(&self, jd: f64, kind: ReturnType, solar: bool) -> Result<ReturnRecast> {
        let date=crate::foundation::calendar_utilities::julian_datetime(jd).map_err(|error|KerykeionError::ApplicationWithCause{message:"The return instant falls before 1 CE, which is not supported (datetime cannot represent BCE years). Narrow the search range.".into(),cause:Box::new(error)})?;
        let name = format!("{} {kind} Return", self.natal.name);
        let birth = BirthData {
            name: if solar {
                self.natal.name.clone()
            } else {
                name.clone()
            },
            lng: Some(self.location.lng),
            lat: Some(self.location.lat),
            tz_str: Some(self.location.tz_str.clone()),
            city: self.location.city.clone(),
            nation: self.location.nation.clone(),
            online: false,
            altitude: self.location.altitude,
            active_points: Some(self.natal.active_points.clone()),
            zodiac_type: self.natal.zodiac_type,
            sidereal_mode: self.natal.sidereal_mode,
            houses_system: self.natal.houses_system_identifier,
            perspective_type: self.natal.perspective_type,
            calculate_dignities: self.calculate_dignities,
            calculate_nakshatra: self.calculate_nakshatra,
            nakshatra_ayanamsa: self.nakshatra_ayanamsa,
            calculate_gauquelin: self.calculate_gauquelin,
            calculate_nutation: self.calculate_nutation,
            calculate_local_space: self.calculate_local_space,
            active_fixed_stars: self.active_fixed_stars.clone(),
            custom_ayanamsa_t0: self.custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0: self.custom_ayanamsa_ayan_t0,
            ..BirthData::default()
        };
        Ok(ReturnRecast {
            request: crate::subjects::subject::IsoUtcData {
                birth,
                iso_utc_time: date
                    .and_utc()
                    .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, false),
            },
            name,
            return_type: kind,
        })
    }
}
fn helio_point(
    name: &str,
    planets: Option<&std::collections::HashMap<String, BodyId>>,
) -> Result<AstrologicalPoint> {
    let point = name
        .parse::<AstrologicalPoint>()
        .ok()
        .filter(|point| {
            planets.map_or_else(
                || standard_body_id(*point).is_some(),
                |table| table.contains_key(name),
            )
        })
        .ok_or_else(|| {
            search::invalid(format!("Unknown planet for heliocentric return: {name}"))
        })?;
    if matches!(point, AstrologicalPoint::Sun | AstrologicalPoint::Moon) {
        return Err(search::invalid(format!(
            "Heliocentric returns are undefined for {name}: the Sun is the heliocentric origin and the Moon's heliocentric longitude tracks Earth's orbit. Use 'Solar' or 'Lunar' geocentric returns instead."
        )));
    }
    Ok(point)
}
fn solver_error(error: KerykeionError, label: &str, backwards: bool) -> KerykeionError {
    if backwards
        && (matches!(error, KerykeionError::InvalidType(_))
            || error.callback_kind() == Some(crate::foundation::error::CallbackKind::InvalidType))
    {
        return search::invalid(match label {
            "Solar" => "Backward Solar return search requires the libephemeris backend.",
            "Lunar" => "Backward Lunar return search requires the libephemeris backend.",
            "heliocentric" => "Backward heliocentric search requires the libephemeris backend.",
            _ => "Backward lunar node crossing search requires the libephemeris backend.",
        });
    }
    if !search::backend_error(&error) {
        return error;
    }
    let noun = if matches!(label, "Solar" | "Lunar") {
        format!("{label} return")
    } else if label == "heliocentric" {
        "heliocentric return".into()
    } else {
        label.into()
    };
    KerykeionError::ApplicationWithCause {
        message: format!(
            "The {noun} search stepped outside the available ephemeris date range; narrow the search window. ({error})"
        ),
        cause: Box::new(error),
    }
}
pub(super) fn initialize(
    natal: Subject,
    location: ReturnLocation,
    online: bool,
    options: ReturnOptions,
) -> Result<ReturnFactory> {
    if online {
        return Err(KerykeionError::UnsupportedCapability {
            operation: "online GeoNames location lookup for return charts".into(),
            reason: "pass an already resolved return location".into(),
        });
    }
    let settings = resolve_configuration(
        &natal,
        ReturnEnrichments {
            options,
            ..Default::default()
        },
        Some(crate::configuration::settings::DEFAULT_NAKSHATRA_AYANAMSA),
    )?;
    Ok(ReturnFactory::from_resolved(natal, location, settings))
}
pub(super) fn search<B: EphemerisBackend + ?Sized>(
    factory: &ReturnFactory,
    backend: &B,
    jd: f64,
    search: &ReturnSearch,
    backwards: bool,
) -> Result<ReturnSubject> {
    let recast = factory.prepare_julian_day(backend, jd, search, backwards, None)?;
    let mut subject =
        crate::subjects::subject::create_subject_from_iso_utc(backend, &recast.request)?;
    subject.name = recast.name;
    Ok(ReturnSubject {
        subject: subject.into_base().into(),
        return_type: recast.return_type,
    })
}
pub(super) fn from_iso<B: EphemerisBackend + ?Sized>(
    factory: &ReturnFactory,
    backend: &B,
    iso: &str,
    request: &ReturnSearch,
    backwards: bool,
) -> Result<ReturnSubject> {
    search::settled_with(
        iso,
        backwards,
        &|jd| search(factory, backend, jd, request, backwards),
        &|model| model.require_julian_day(),
    )
}
pub(super) fn from_date<B: EphemerisBackend + ?Sized>(
    factory: &ReturnFactory,
    backend: &B,
    date: (i32, u8, u8),
    request: &ReturnSearch,
    backwards: bool,
) -> Result<ReturnSubject> {
    let (year, month, day) = date;
    let solar_lunar = matches!(request, ReturnSearch::SolarLunar(_));
    let jd = search::date_seed(year, i32::from(month), i32::from(day), solar_lunar)?;
    search(factory, backend, jd, request, backwards)
}
pub(super) fn from_year<B: EphemerisBackend + ?Sized>(
    factory: &ReturnFactory,
    backend: &B,
    year: i32,
    request: &ReturnSearch,
) -> Result<ReturnSubject> {
    search::require_year(year)?;
    from_date(factory, backend, (year, 1, 1), request, false)
}
#[cfg(test)]
pub(super) fn probe_date(_: &Subject, y: i32, m: u8, d: u8) -> Result<()> {
    search::date_seed(y, i32::from(m), i32::from(d), true).map(|_| ())
}
#[cfg(test)]
pub(super) fn probe_helio(_: &Subject, name: &str) -> Result<()> {
    helio_point(name, None).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    fn subject() -> Subject {
        serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-subject-backend-comparison/natal-rome.json"
        )))
        .unwrap()
    }
    fn location() -> ReturnLocation {
        ReturnLocation::offline(Some(0.0), Some(0.0), Some("UTC"), None, None, None).unwrap()
    }
    #[test]
    fn selected_additional_points_and_empty_fields_control_enrichment() {
        let mut natal = subject();
        let mut point = natal.sun.clone().unwrap();
        point.name = "Pars_Fortunae".into();
        point.azimuth = Some(12.0);
        natal.pars_fortunae = Some(point);
        natal.active_points = vec![AstrologicalPoint::ParsFortunae];
        let factory =
            ReturnFactory::new(natal.clone(), location(), false, ReturnOptions::default()).unwrap();
        assert!(factory.calculate_local_space);
        natal.active_points.clear();
        assert!(
            !ReturnFactory::new(natal, location(), false, ReturnOptions::default())
                .unwrap()
                .calculate_local_space
        );
    }
    #[test]
    fn explicit_null_nakshatra_mode_wins_over_inheritance() {
        let natal = subject();
        let configured = resolve_configuration(
            &natal,
            ReturnEnrichments {
                options: ReturnOptions {
                    nakshatra_ayanamsa: Some(None),
                    ..Default::default()
                },
                calculate_nutation: true,
                ..Default::default()
            },
            Some(SiderealMode::Lahiri),
        )
        .unwrap();
        assert_eq!(configured.nakshatra_ayanamsa, None);
        assert!(configured.calculate_nutation);
    }
    #[test]
    fn iso_parser_failure_precedes_search_type_validation() {
        for (input, detail) in [
            ("bad-date", "Invalid isoformat string: 'bad-date'"),
            (
                "2002-02-30T00:00:00Z",
                "day 30 must be in range 1..28 for month 2 in year 2002",
            ),
        ] {
            let error = search::settled_with(
                input,
                false,
                &|_| Err::<(), _>(search::invalid("bad-kind")),
                &|_| Ok(0.0),
            )
            .unwrap_err();
            assert_eq!(
                error.to_string(),
                format!(
                    "Invalid ISO timestamp {}: {detail}. Expected an ISO 8601 datetime such as '2023-06-15T14:30:00Z'.",
                    crate::foundation::utilities::python_repr_str(input),
                )
            );
            let cause = std::error::Error::source(&error).expect("explicit parser cause");
            assert_eq!(cause.to_string(), detail);
            assert_eq!(
                error.kind(),
                crate::foundation::error::ErrorKind::Application
            );
            assert!(matches!(
                &error,
                KerykeionError::ApplicationWithCause { cause, .. }
                    if cause.kind() == crate::foundation::error::ErrorKind::InvalidValue
            ));
        }
    }
    #[test]
    fn topocentric_session_uses_return_site_altitude_default() {
        let mut natal = subject();
        natal.perspective_type = Perspective::Topocentric;
        natal.altitude = Some(123.0);
        let factory =
            ReturnFactory::new(natal, location(), false, ReturnOptions::default()).unwrap();
        assert_eq!(
            factory
                .return_crossing_request(20.0, 2451545.0, false, false)
                .observer,
            Some((0.0, 0.0, 0.0))
        );
    }
    struct Transport {
        calls: RefCell<Vec<&'static str>>,
    }
    impl GeonamesTransport for Transport {
        fn cache_namespace(&self) -> String {
            format!("return-fixture-{}", std::process::id())
        }
        fn search_city(
            &self,
            _: &crate::subjects::location::CitySearchQuery,
        ) -> std::result::Result<serde_json::Value, crate::subjects::location::TransportError>
        {
            self.calls.borrow_mut().push("city");
            Ok(
                serde_json::json!({"geonames":[{"name":"Return site","lat":"41.5","lng":"12.5","countryCode":"XX"}]}),
            )
        }
        fn timezone_for(
            &self,
            _: &crate::subjects::location::TimezoneQuery,
        ) -> std::result::Result<serde_json::Value, crate::subjects::location::TransportError>
        {
            self.calls.borrow_mut().push("timezone");
            Ok(serde_json::json!({"timezoneId":"UTC"}))
        }
    }
    #[test]
    fn native_online_acquisition_retains_supplied_coordinate_and_order() {
        let transport = Transport {
            calls: RefCell::new(vec![]),
        };
        let log = RefCell::new(vec![]);
        let result = resolve_location(
            ReturnLocationInput {
                city: Some("Return site".into()),
                nation: Some("XX".into()),
                lng: Some(8.0),
                lat: None,
                tz_str: None,
                online: true,
                username: None,
                cache_days: 0,
                altitude: None,
            },
            &transport,
            "fixture-user",
            "fixture-warning",
            &|level, message| {
                log.borrow_mut()
                    .push((level.to_owned(), message.to_owned()));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(transport.calls.into_inner(), ["city", "timezone"]);
        assert_eq!(result.location.lng, 8.0);
        assert_eq!(result.location.lat, 41.5);
        assert_eq!(result.location.tz_str, "UTC");
        assert_eq!(
            log.into_inner(),
            [
                ("warning".into(), "fixture-warning".into()),
                (
                    "info".into(),
                    "Fetching timezone/coordinates from geonames".into()
                )
            ]
        );
        assert_eq!(result.username.as_deref(), Some("fixture-user"));
        assert!(result.city_data.is_some());
    }
}
