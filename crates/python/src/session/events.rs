//! Bind typed event-service requests and project their completed native results.
//!
//! Seeds and event instants retain UT Julian Days; observer coordinates retain
//! north/east degrees. Validation order, optional absence and native errors are
//! preserved without an owner acquisition, configuration reread or retry.

#[cfg(doc)]
use crate::errors::NativeCalculationError;
use crate::errors::native_error;
use kerykeion_core::backend::events::heliacal::HeliacalConditions;
use kerykeion_core::backend::session::configuration::RequestOptions;
use kerykeion_core::backend::{
    EclipseSearchService, HeliacalAtmosphere, HeliacalEventKind, HeliacalObserver, HeliacalService,
    HeliacalViewer, LocalEclipseService, LunarEclipseKind, OccultationKind, OccultationService,
    ReturnCrossingService, RiseSetService, SolarEclipseKind,
};
use kerykeion_core::configuration::settings::{BodyId, STANDARD_PLANETS_ORDERED};
use kerykeion_core::foundation::error::KerykeionError;
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// Frame vocabulary and optional settings from a low-level Python session.
pub(crate) struct SessionFrameArguments<'a> {
    pub(crate) zodiac: &'a str,
    pub(crate) mode: Option<&'a str>,
    pub(crate) epoch: Option<f64>,
    pub(crate) offset: Option<f64>,
    pub(crate) perspective: &'a str,
    pub(crate) topo: Option<(f64, f64, f64)>,
}

/// Keyword inputs for a longitude search on a private native session.
#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub(crate) struct SessionCrossingArguments {
    pub(crate) julian_day: f64,
    pub(crate) target_longitude: f64,
    #[pyo3(default)]
    body: Option<i32>,
    #[pyo3(default = String::from("Tropical"))]
    zodiac_type: String,
    #[pyo3(default)]
    sidereal_mode: Option<String>,
    #[pyo3(default)]
    custom_ayanamsa_t0: Option<f64>,
    #[pyo3(default)]
    custom_ayanamsa_ayan_t0: Option<f64>,
    #[pyo3(default = String::from("Apparent Geocentric"))]
    perspective_type: String,
    #[pyo3(default)]
    topo: Option<(f64, f64, f64)>,
}

impl SessionCrossingArguments {
    const KEYWORDS: [&str; 9] = [
        "julian_day",
        "target_longitude",
        "zodiac_type",
        "sidereal_mode",
        "custom_ayanamsa_t0",
        "custom_ayanamsa_ayan_t0",
        "perspective_type",
        "topo",
        "body",
    ];

    pub(crate) fn longitude<'py>(
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Self> {
        crate::convert::request::extract(
            py,
            request,
            &Self::KEYWORDS[..8],
            &["julian_day", "target_longitude"],
        )
    }

    pub(crate) fn heliocentric<'py>(
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<(Self, i32)> {
        let arguments: Self = crate::convert::request::extract(
            py,
            request,
            &Self::KEYWORDS,
            &["julian_day", "target_longitude", "body"],
        )?;
        let body = arguments
            .body
            .ok_or_else(|| pyo3::exceptions::PyTypeError::new_err("body must be an integer"))?;
        Ok((arguments, body))
    }

    pub(crate) fn frame(&self) -> SessionFrameArguments<'_> {
        SessionFrameArguments {
            zodiac: &self.zodiac_type,
            mode: self.sidereal_mode.as_deref(),
            epoch: self.custom_ayanamsa_t0,
            offset: self.custom_ayanamsa_ayan_t0,
            perspective: &self.perspective_type,
            topo: self.topo,
        }
    }
}

/// Admit text options supplied through the low-level Python session methods.
pub(super) fn frame_options(
    frame: SessionFrameArguments<'_>,
) -> kerykeion_core::Result<RequestOptions> {
    let SessionFrameArguments {
        zodiac,
        mode,
        epoch,
        offset,
        perspective,
        topo,
    } = frame;
    use kerykeion_core::foundation::enums::ZodiacType;
    use kerykeion_core::foundation::systems::{Perspective, SiderealMode};

    Ok(RequestOptions {
        zodiac: ZodiacType::parse(zodiac)?,
        sidereal: mode.map(SiderealMode::parse).transpose()?,
        epoch,
        offset,
        perspective: Perspective::parse(perspective)?,
        topo,
    })
}

fn crossing_request(
    day: f64,
    target: f64,
    frame: SessionFrameArguments<'_>,
) -> PyResult<kerykeion_core::backend::ReturnCrossingRequest> {
    if !day.is_finite() || !target.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration(
                "julian_day and target_longitude must be finite numbers".into(),
            ),
            &[],
        ));
    }
    let options = frame_options(frame).map_err(|error| native_error(error, &[]))?;
    kerykeion_core::backend::events::crossings::request(day, target, options)
        .map_err(|error| native_error(error, &[]))
}

/// Resolve the next solar crossing with the shared checked request parser.
///
/// Inputs are UT days and target zodiac degrees. Vocabulary, USER parameters
/// and topocentric observer admission precede the single forward-only native
/// call. Return UT days strictly after the seed; errors propagate unchanged.
pub(crate) fn solar_crossing_jd(
    backend: &(impl ReturnCrossingService + ?Sized),
    julian_day: f64,
    target_longitude: f64,
    frame: SessionFrameArguments<'_>,
) -> PyResult<f64> {
    let request = crossing_request(julian_day, target_longitude, frame)?;
    backend
        .solar_crossing(&request)
        .map_err(|e| native_error(e, &[]))
}

/// Resolve the next lunar crossing in UT days with [`solar_crossing_jd`]'s
/// admission and forward-only search contract, without an alternate engine.
pub(crate) fn lunar_crossing_jd(
    backend: &(impl ReturnCrossingService + ?Sized),
    julian_day: f64,
    target_longitude: f64,
    frame: SessionFrameArguments<'_>,
) -> PyResult<f64> {
    let request = crossing_request(julian_day, target_longitude, frame)?;
    backend
        .lunar_crossing(&request)
        .map_err(|e| native_error(e, &[]))
}

/// Read one checked tropical/geocentric lunar-node crossing.
/// Project the UT instant and ecliptic degree longitude/latitude without retry.
pub(crate) fn lunar_node_crossing_dict<'py>(
    py: Python<'py>,
    backend: &(impl ReturnCrossingService + ?Sized),
    julian_day: f64,
) -> PyResult<Bound<'py, PyDict>> {
    let hit = kerykeion_core::backend::events::crossings::lunar_node(backend, julian_day)
        .map_err(|error| native_error(error, &[]))?;
    let out = PyDict::new(py);
    out.set_item("julian_day", hit.julian_day)?;
    out.set_item("longitude", hit.longitude)?;
    out.set_item("latitude", hit.latitude)?;
    Ok(out)
}

/// Read the next heliocentric crossing, returning UT days after the seed.
/// Body admission precedes the shared request parser; target degrees and
/// sidereal/topocentric configuration travel unchanged to the native service.
pub(crate) fn heliocentric_crossing_jd(
    backend: &(impl ReturnCrossingService + ?Sized),
    julian_day: f64,
    body_id: i32,
    target_longitude: f64,
    frame: SessionFrameArguments<'_>,
) -> PyResult<f64> {
    let body = kerykeion_core::backend::events::crossings::body(body_id)
        .map_err(|error| native_error(error, &[]))?;
    let request = crossing_request(julian_day, target_longitude, frame)?;
    backend
        .heliocentric_crossing(&request, body)
        .map_err(|e| native_error(e, &[]))
}

/// Read a checked rise/set pair, optionally its legacy combined transit.
/// UT-day results may be absent; `include_transit=false` never calls transit.
/// Sea-level apparent upper-limb geometry and strict errors stay backend-owned.
pub(crate) fn rise_set_dict<'py>(
    py: Python<'py>,
    backend: &(impl RiseSetService + ?Sized),
    julian_day: f64,
    body_id: i32,
    latitude: f64,
    longitude: f64,
    include_transit: bool,
) -> PyResult<Bound<'py, PyDict>> {
    let result = kerykeion_core::backend::events::horizon::rise_set(
        backend,
        julian_day,
        body_id,
        latitude,
        longitude,
        include_transit,
    )
    .map_err(|error| native_error(error, &[]))?;
    let out = PyDict::new(py);
    out.set_item("body", body_id)?;
    out.set_item("point", result.point.as_str())?;
    out.set_item("rise_jd", result.rise_jd)?;
    out.set_item("set_jd", result.set_jd)?;
    out.set_item("transit_jd", result.transit_jd)?;
    Ok(out)
}

/// Read only the next upper-meridian transit in UT days, or native absence.
/// Validate the seed/body/north-east observer domain without calling rise/set.
pub(crate) fn meridian_transit_value(
    backend: &(impl RiseSetService + ?Sized),
    julian_day: f64,
    body_id: i32,
    latitude: f64,
    longitude: f64,
) -> PyResult<Option<f64>> {
    kerykeion_core::backend::events::horizon::meridian_transit(
        backend, julian_day, body_id, latitude, longitude,
    )
    .map_err(|error| native_error(error, &[]))
}

/// Project the engine's solar classification to stable lower-case labels.
fn solar_eclipse_kind_label(kind: SolarEclipseKind) -> &'static str {
    match kind {
        SolarEclipseKind::Total => "total",
        SolarEclipseKind::Hybrid => "hybrid",
        SolarEclipseKind::Annular => "annular",
        SolarEclipseKind::Partial => "partial",
        SolarEclipseKind::Other => "other",
    }
}

/// Project the engine's lunar classification to stable lower-case labels.
fn lunar_eclipse_kind_label(kind: LunarEclipseKind) -> &'static str {
    match kind {
        LunarEclipseKind::Total => "total",
        LunarEclipseKind::Partial => "partial",
        LunarEclipseKind::Penumbral => "penumbral",
        LunarEclipseKind::Other => "other",
    }
}

/// Read the next global solar maximum in UT days and its native kind.
/// Nonfinite seeds fail as [`NativeCalculationError`]; absent events remain
/// `None`. One unfiltered forward search is made without observer or fallback.
pub(crate) fn solar_eclipse_dict<'py>(
    py: Python<'py>,
    backend: &(impl EclipseSearchService + ?Sized),
    julian_day: f64,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    if !julian_day.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration("julian_day must be a finite number".into()),
            &[],
        ));
    }
    let hit = backend
        .next_solar_eclipse(julian_day)
        .map_err(|e| native_error(e, &[]))?;
    let Some(eclipse) = hit else {
        return Ok(None);
    };
    let out = PyDict::new(py);
    out.set_item("time_maximum_jd", eclipse.time_maximum_jd)?;
    out.set_item("kind", solar_eclipse_kind_label(eclipse.kind))?;
    Ok(Some(out))
}

/// Read the next global lunar maximum in UT days and its native kind.
/// Admission, absence and error handling match [`solar_eclipse_dict`].
/// Magnitudes remain a separate capability rather than an extra service call.
pub(crate) fn lunar_eclipse_dict<'py>(
    py: Python<'py>,
    backend: &(impl EclipseSearchService + ?Sized),
    julian_day: f64,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    if !julian_day.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration("julian_day must be a finite number".into()),
            &[],
        ));
    }
    let hit = backend
        .next_lunar_eclipse(julian_day)
        .map_err(|e| native_error(e, &[]))?;
    let Some(eclipse) = hit else {
        return Ok(None);
    };
    let out = PyDict::new(py);
    out.set_item("time_maximum_jd", eclipse.time_maximum_jd)?;
    out.set_item("kind", lunar_eclipse_kind_label(eclipse.kind))?;
    Ok(Some(out))
}

/// Reject nonfinite UT seeds before invalid north/east degree coordinates.
/// Local searches require latitude within ±90 and longitude within ±180.
fn validate_local_search(julian_day: f64, latitude: f64, longitude: f64) -> Result<(), PyErr> {
    if !julian_day.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration("julian_day must be a finite number".into()),
            &[],
        ));
    }
    if !latitude.is_finite() || !longitude.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration(
                "latitude and longitude must be finite numbers".into(),
            ),
            &[],
        ));
    }
    if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
        return Err(native_error(
            KerykeionError::InvalidConfiguration(
                "latitude must be within ±90 degrees and longitude within ±180 degrees".into(),
            ),
            &[],
        ));
    }
    Ok(())
}

/// Read a checked local solar maximum and native circumstances at sea level.
/// Times remain UT days, magnitude/obscuration fractions and altitude degrees.
/// An absent visible event stays `None`; no filter, retry or fallback is added.
pub(crate) fn solar_eclipse_local_dict<'py>(
    py: Python<'py>,
    backend: &(impl LocalEclipseService + ?Sized),
    julian_day: f64,
    latitude: f64,
    longitude: f64,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    validate_local_search(julian_day, latitude, longitude)?;
    let hit = backend
        .next_solar_eclipse_local(julian_day, latitude, longitude)
        .map_err(|e| native_error(e, &[]))?;
    let Some(eclipse) = hit else {
        return Ok(None);
    };
    let out = PyDict::new(py);
    out.set_item("time_maximum_jd", eclipse.time_maximum_jd)?;
    out.set_item("kind", solar_eclipse_kind_label(eclipse.kind))?;
    out.set_item("magnitude", eclipse.magnitude)?;
    out.set_item("obscuration", eclipse.obscuration)?;
    out.set_item("sun_altitude", eclipse.sun_altitude)?;
    Ok(Some(out))
}

/// Read a checked local lunar maximum, retaining observer-independent magnitudes.
/// The backend owns moonrise/moonset re-anchoring when maximum is not visible.
/// UT-day instants, magnitude fractions, absence and errors pass through intact.
pub(crate) fn lunar_eclipse_local_dict<'py>(
    py: Python<'py>,
    backend: &(impl LocalEclipseService + ?Sized),
    julian_day: f64,
    latitude: f64,
    longitude: f64,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    validate_local_search(julian_day, latitude, longitude)?;
    let hit = backend
        .next_lunar_eclipse_local(julian_day, latitude, longitude)
        .map_err(|e| native_error(e, &[]))?;
    let Some(eclipse) = hit else {
        return Ok(None);
    };
    let out = PyDict::new(py);
    out.set_item("time_maximum_jd", eclipse.time_maximum_jd)?;
    out.set_item("kind", lunar_eclipse_kind_label(eclipse.kind))?;
    out.set_item("magnitude_umbral", eclipse.magnitude_umbral)?;
    out.set_item("magnitude_penumbral", eclipse.magnitude_penumbral)?;
    Ok(Some(out))
}

/// Read unrounded observer-independent umbral/penumbral magnitudes at UT days.
/// Date validation precedes one service call; no global search is repeated.
pub(crate) fn lunar_eclipse_magnitudes_tuple(
    backend: &(impl LocalEclipseService + ?Sized),
    julian_day: f64,
) -> PyResult<(f64, f64)> {
    if !julian_day.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration("julian_day must be a finite number".into()),
            &[],
        ));
    }
    backend
        .lunar_eclipse_magnitudes(julian_day)
        .map_err(|e| native_error(e, &[]))
}

/// Read the optional catalog Saros series for a solar maximum in UT days.
/// Validate the date first; retain native absence and catalog errors.
pub(crate) fn solar_eclipse_saros_opt(
    backend: &(impl EclipseSearchService + ?Sized),
    julian_day: f64,
) -> PyResult<Option<i32>> {
    if !julian_day.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration("julian_day must be a finite number".into()),
            &[],
        ));
    }
    backend
        .solar_eclipse_saros(julian_day)
        .map_err(|e| native_error(e, &[]))
}

/// Read a lunar maximum's optional Saros series with solar-equivalent admission.
pub(crate) fn lunar_eclipse_saros_opt(
    backend: &(impl EclipseSearchService + ?Sized),
    julian_day: f64,
) -> PyResult<Option<i32>> {
    if !julian_day.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration("julian_day must be a finite number".into()),
            &[],
        ));
    }
    backend
        .lunar_eclipse_saros(julian_day)
        .map_err(|e| native_error(e, &[]))
}

/// Read unrounded solar shadow-axis distance in Earth radii, or native absence.
/// The UT-day input denotes global maximum; no local result is inferred.
pub(crate) fn solar_eclipse_gamma_opt(
    backend: &(impl EclipseSearchService + ?Sized),
    julian_day: f64,
) -> PyResult<Option<f64>> {
    if !julian_day.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration("julian_day must be a finite number".into()),
            &[],
        ));
    }
    backend
        .solar_eclipse_gamma(julian_day)
        .map_err(|e| native_error(e, &[]))
}

/// Read local C2-to-C3 central duration in minutes at global greatest eclipse.
/// Unavailable/noncentral results remain `None`; the UT date is checked first.
pub(crate) fn solar_eclipse_duration_opt(
    backend: &(impl EclipseSearchService + ?Sized),
    julian_day: f64,
) -> PyResult<Option<f64>> {
    if !julian_day.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration("julian_day must be a finite number".into()),
            &[],
        ));
    }
    backend
        .solar_eclipse_duration_minutes(julian_day)
        .map_err(|e| native_error(e, &[]))
}

/// Preserve capitalized occultation labels independently of eclipse labels.
fn occultation_kind_label(kind: OccultationKind) -> &'static str {
    match kind {
        OccultationKind::Total => "Total",
        OccultationKind::Annular => "Annular",
        OccultationKind::Partial => "Partial",
        OccultationKind::Other => "Unknown",
    }
}

/// Refuse unmapped occultation body IDs before a native call.
/// Physical occultability restrictions belong to the caller and backend.
fn validate_occultation_body(body_id: i32) -> Result<(), PyErr> {
    STANDARD_PLANETS_ORDERED
        .iter()
        .find(|(_, id)| *id == body_id)
        .map(|_| ())
        .ok_or_else(|| {
            native_error(
                KerykeionError::InvalidConfiguration(format!(
                    "unknown body id {body_id}: expected a directly-calculable Swiss body number"
                )),
                &[],
            )
        })
}

/// Read the next global lunar occultation maximum in UT days and its kind.
/// Admit seed then body ID before one unfiltered forward search. Native
/// absence remains `None`; coverage/data errors propagate without retry.
pub(crate) fn occultation_global_dict<'py>(
    py: Python<'py>,
    backend: &(impl OccultationService + ?Sized),
    julian_day: f64,
    body_id: i32,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    if !julian_day.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration("julian_day must be a finite number".into()),
            &[],
        ));
    }
    validate_occultation_body(body_id)?;
    let hit = backend
        .next_occultation_global(julian_day, BodyId(body_id))
        .map_err(|e| native_error(e, &[]))?;
    let Some(occultation) = hit else {
        return Ok(None);
    };
    let out = PyDict::new(py);
    out.set_item("time_maximum_jd", occultation.time_maximum_jd)?;
    out.set_item("kind", occultation_kind_label(occultation.kind))?;
    Ok(Some(out))
}

/// Read the next visible local occultation maximum in UT days and its kind.
/// Admit seed/observer before body ID; pass sea-level north/east degrees once.
/// Native absence and errors are retained without substituting a global event.
pub(crate) fn occultation_local_dict<'py>(
    py: Python<'py>,
    backend: &(impl OccultationService + ?Sized),
    julian_day: f64,
    body_id: i32,
    latitude: f64,
    longitude: f64,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    validate_local_search(julian_day, latitude, longitude)?;
    validate_occultation_body(body_id)?;
    let hit = backend
        .next_occultation_local(julian_day, BodyId(body_id), latitude, longitude)
        .map_err(|e| native_error(e, &[]))?;
    let Some(occultation) = hit else {
        return Ok(None);
    };
    let out = PyDict::new(py);
    out.set_item("time_maximum_jd", occultation.time_maximum_jd)?;
    out.set_item("kind", occultation_kind_label(occultation.kind))?;
    Ok(Some(out))
}

/// Preserve the source's heliacal event label from the typed native kind.
fn heliacal_event_label(event: HeliacalEventKind) -> &'static str {
    event.label()
}

/// Admit event constants 1–4 before any native heliacal service call.
pub(super) fn heliacal_event_kind(event_type: i32) -> Result<HeliacalEventKind, PyErr> {
    match event_type {
        1 => Ok(HeliacalEventKind::Rising),
        2 => Ok(HeliacalEventKind::Setting),
        3 => Ok(HeliacalEventKind::EveningFirst),
        4 => Ok(HeliacalEventKind::MorningLast),
        _ => Err(native_error(
            KerykeionError::InvalidConfiguration(format!(
                "unknown heliacal event type {event_type}: expected 1 (rising), 2 (setting), 3 (evening first) or 4 (morning last)"
            )),
            &[],
        )),
    }
}

type AtmosphereWords = (f64, f64, f64, f64);
type ViewerWords = (f64, f64, f64, f64, f64, f64);

/// Read the next heliacal visibility start with explicit observer and conditions.
///
/// UT seed, north/east degrees, metre altitude, body, event, atmosphere and
/// viewer admission precede one native search with default flags. Atmosphere
/// retains mbar/Celsius/percent/extinction; viewer retains age/Snellen/binocular/
/// magnification/mm/transmission. Return UT days and the event label, or native
/// absence. Native errors propagate without synthesized geometry or fallback.
pub(crate) fn heliacal_dict<'py>(
    py: Python<'py>,
    backend: &(impl HeliacalService + ?Sized),
    julian_day: f64,
    body_name: &str,
    event_type: i32,
    conditions: HeliacalConditions<Option<AtmosphereWords>, Option<ViewerWords>>,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    let HeliacalConditions {
        site,
        atmosphere: atmo,
        viewer,
    } = conditions;
    let HeliacalObserver {
        latitude,
        longitude,
        altitude_m,
    } = site;
    validate_local_search(julian_day, latitude, longitude)?;
    if !altitude_m.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration("altitude_m must be a finite number".into()),
            &[],
        ));
    }
    if body_name.trim().is_empty() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration(
                "body_name must be a non-empty planet or fixed-star name".into(),
            ),
            &[],
        ));
    }
    let event = heliacal_event_kind(event_type)?;
    let atmosphere = match atmo {
        Some((pressure, temperature, humidity, extinction)) => {
            if ![pressure, temperature, humidity, extinction]
                .iter()
                .all(|value| value.is_finite())
            {
                return Err(native_error(
                    KerykeionError::InvalidConfiguration(
                        "atmo must contain exactly 4 finite numeric values".into(),
                    ),
                    &[],
                ));
            }
            HeliacalAtmosphere {
                pressure_mbar: pressure,
                temperature_c: temperature,
                humidity_pct: humidity,
                extinction,
            }
        }
        None => {
            let defaults = kerykeion_core::sky::heliacal::DEFAULT_ATMO;
            HeliacalAtmosphere {
                pressure_mbar: defaults[0],
                temperature_c: defaults[1],
                humidity_pct: defaults[2],
                extinction: defaults[3],
            }
        }
    };
    let viewer = match viewer {
        Some((age, snellen, binocular, magnification, aperture, transmission)) => {
            if ![
                age,
                snellen,
                binocular,
                magnification,
                aperture,
                transmission,
            ]
            .iter()
            .all(|value| value.is_finite())
            {
                return Err(native_error(
                    KerykeionError::InvalidConfiguration(
                        "observer must contain exactly 6 finite numeric values".into(),
                    ),
                    &[],
                ));
            }
            HeliacalViewer {
                age_years: age,
                snellen_ratio: snellen,
                binocular,
                magnification,
                aperture_mm: aperture,
                transmission,
            }
        }
        None => {
            let defaults = kerykeion_core::sky::heliacal::DEFAULT_OBSERVER;
            HeliacalViewer {
                age_years: defaults[0],
                snellen_ratio: defaults[1],
                binocular: defaults[2],
                magnification: defaults[3],
                aperture_mm: defaults[4],
                transmission: defaults[5],
            }
        }
    };
    let hit = backend
        .next_heliacal_event(julian_day, body_name, event, site, atmosphere, viewer)
        .map_err(|e| native_error(e, &[]))?;
    let Some(start) = hit else {
        return Ok(None);
    };
    let out = PyDict::new(py);
    out.set_item("julian_day", start)?;
    out.set_item("event", heliacal_event_label(event))?;
    Ok(Some(out))
}
