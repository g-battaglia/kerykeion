//! Typed heliacal admission and chronological merge over one event provider.

use super::{
    DEFAULT_ATMO, DEFAULT_OBSERVER, EVENING_FIRST, HELIACAL_RISING, HELIACAL_SETTING,
    HeliacalEphemeris, HeliacalEvent, HeliacalEventKind, HeliacalFailureKind, HeliacalObservation,
    INNER_PLANETS, KerykeionError, MAX_HELIACAL_EVENTS, MORNING_LAST, PLANETS, RESUME_STEP_DAYS,
    Result, event_kind_from_raw,
};
use crate::foundation::angles::{validate_latitude, validate_longitude_strict};
use crate::foundation::utilities::python_repr_str;
use crate::techniques::progressions::ProgressionCalendar;

/// One converted numeric collection, retaining shape and real-number admission.
#[derive(Clone, Debug)]
pub enum NumericSequence {
    /// Omitted collection uses its documented default.
    Missing,
    /// Non-list/tuple input is a shape refusal.
    WrongShape,
    /// `None` identifies a non-real or Boolean member, without a fake number.
    Values(Vec<Option<f64>>),
}
impl From<Option<&[f64]>> for NumericSequence {
    fn from(values: Option<&[f64]>) -> Self {
        values.map_or(Self::Missing, |values| {
            Self::Values(values.iter().copied().map(Some).collect())
        })
    }
}

/// Supplied observer channels before the shared position validation.
#[derive(Clone, Debug)]
pub struct ObserverInput {
    /// Tuple/list observer form, in longitude/latitude/metre order.
    pub geopos: NumericSequence,
    /// North-positive degrees; an inner None records a non-real supplied value.
    pub latitude: Option<Option<f64>>,
    /// East-positive degrees with the same optional numeric admission.
    pub longitude: Option<Option<f64>>,
    /// Metres above sea level, defaulting to zero when omitted.
    pub altitude: Option<Option<f64>>,
}

/// A declared event code and its original diagnostic spelling.
#[derive(Clone, Debug)]
pub struct EventCode {
    /// An intrinsic integer code, or None for a non-integer/Boolean entry.
    pub value: Option<i32>,
    /// Original scalar spelling used only in the public refusal diagnostic.
    pub representation: String,
}

/// Converted event-type selection before validation.
#[derive(Clone, Debug)]
pub enum EventSelection {
    /// Use the configured rising and setting codes.
    Default,
    /// A bare string is refused as a sequence of event constants.
    String,
    /// Explicit entries in caller order, before validation and deduplication.
    Values(Vec<EventCode>),
}

/// One supplied planet spelling and its original diagnostic representation.
#[derive(Clone, Debug)]
pub struct PlanetName {
    /// Body spelling before case-insensitive canonicalization.
    pub text: String,
    /// Original scalar spelling used only in the public refusal diagnostic.
    pub representation: String,
}

/// Public configuration captured once before a heliacal search.
#[derive(Clone, Debug)]
pub struct HeliacalSettings {
    /// Supported canonical planet names in configured order.
    pub planets: Vec<String>,
    /// Bodies supporting evening-first and morning-last searches.
    pub inner_planets: Vec<String>,
    /// Public raw-code to display-label mapping.
    pub labels: Vec<(i32, String)>,
    /// Morning-first raw event code.
    pub rising: i32,
    /// Evening-last raw event code.
    pub setting: i32,
    /// Evening-first raw event code.
    pub evening_first: i32,
    /// Morning-last raw event code.
    pub morning_last: i32,
    /// Pressure mbar, temperature Celsius, humidity percent and extinction.
    pub atmosphere: [f64; 4],
    /// Age, Snellen ratio, binocular flag, magnification, aperture mm and transmission.
    pub viewer: [f64; 6],
}
impl Default for HeliacalSettings {
    fn default() -> Self {
        Self {
            planets: PLANETS.iter().map(|value| (*value).to_owned()).collect(),
            inner_planets: INNER_PLANETS
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            labels: [
                HeliacalEventKind::Rising,
                HeliacalEventKind::Setting,
                HeliacalEventKind::EveningFirst,
                HeliacalEventKind::MorningLast,
            ]
            .into_iter()
            .map(|kind| (kind.raw_value(), kind.label().to_owned()))
            .collect(),
            rising: HELIACAL_RISING,
            setting: HELIACAL_SETTING,
            evening_first: EVENING_FIRST,
            morning_last: MORNING_LAST,
            atmosphere: DEFAULT_ATMO,
            viewer: DEFAULT_OBSERVER,
        }
    }
}

/// Validated UT seed and observer/atmosphere/viewer values for one search.
#[derive(Clone, Debug)]
pub struct HeliacalRequest {
    /// Finite UT Julian Day at which the search begins.
    pub julian_day: f64,
    /// East/north degree longitude/latitude and altitude in metres.
    pub geopos: [f64; 3],
    /// Pressure mbar, temperature Celsius, humidity percent and extinction.
    pub atmosphere: [f64; 4],
    /// Age, Snellen ratio, binocular flag, magnification, aperture mm and transmission.
    pub viewer: [f64; 6],
}

/// An enabled application DEBUG record from an omitted event combination.
#[derive(Clone, Debug)]
pub struct HeliacalDiagnostic {
    /// Combination body whose empty window is reported.
    pub planet: String,
    /// Configured event display label, or its raw-code spelling.
    pub event_type: String,
    /// Original benign no-event diagnostic.
    pub message: String,
}

fn invalid(message: impl Into<String>) -> KerykeionError {
    KerykeionError::InvalidConfiguration(message.into())
}
fn tuple(values: &NumericSequence, name: &str, length: usize) -> Result<Option<Vec<f64>>> {
    match values {
        NumericSequence::Missing => Ok(None),
        NumericSequence::Values(values) if values.len() == length => {
            if values
                .iter()
                .any(|value| value.is_none_or(|value| !value.is_finite()))
            {
                return Err(invalid(format!(
                    "{name} must contain exactly {length} finite numeric values."
                )));
            }
            Ok(Some(
                values
                    .iter()
                    .map(|value| value.expect("checked real member"))
                    .collect(),
            ))
        }
        _ => Err(invalid(format!(
            "{name} must contain exactly {length} numeric values."
        ))),
    }
}
/// Resolve the two observer forms without losing shape or Boolean admission.
pub fn resolve_input(input: &ObserverInput) -> Result<[f64; 3]> {
    if !matches!(input.geopos, NumericSequence::Missing)
        && (input.latitude.is_some() || input.longitude.is_some() || input.altitude.is_some())
    {
        return Err(invalid(
            "Provide either geopos=(lng, lat, altitude_m) or the lat=/lng=/altitude= keywords, not both.",
        ));
    }
    let values = match &input.geopos {
        NumericSequence::Missing => {
            let (Some(latitude), Some(longitude)) = (input.latitude, input.longitude) else {
                return Err(invalid(
                    "Observer position required: pass geopos=(lng, lat, altitude_m) or both lat= and lng= (with optional altitude=, defaulting to 0 m).",
                ));
            };
            [longitude, latitude, input.altitude.unwrap_or(Some(0.0))]
        }
        NumericSequence::Values(values) if values.len() == 3 => [values[0], values[1], values[2]],
        _ => {
            return Err(invalid(
                "geopos must contain exactly (longitude, latitude, altitude_m).",
            ));
        }
    };
    let [Some(longitude), Some(latitude), Some(altitude)] = values else {
        return Err(invalid(
            "Observer coordinates must be finite numeric values.",
        ));
    };
    validate_longitude_strict(longitude)?;
    validate_latitude(latitude)?;
    if !altitude.is_finite() {
        return Err(invalid(
            "Observer altitude must be a finite number of metres.",
        ));
    }
    Ok([longitude, latitude, altitude])
}
/// Validate one request in the public Julian-day, tuple, position order.
pub fn prepare_request(
    julian_day: f64,
    atmo: &NumericSequence,
    viewer: &NumericSequence,
    observer: &ObserverInput,
    settings: &HeliacalSettings,
) -> Result<HeliacalRequest> {
    crate::techniques::predictive::validate_julian_day(julian_day, "julian_day")
        .map_err(|error| KerykeionError::value_error(error.to_string()))?;
    let atmosphere = tuple(atmo, "atmo", 4)?;
    let viewer = tuple(viewer, "observer", 6)?;
    let geopos = resolve_input(observer)?;
    Ok(HeliacalRequest {
        julian_day,
        geopos,
        atmosphere: atmosphere.map_or(settings.atmosphere, |values| {
            values.try_into().expect("checked four members")
        }),
        viewer: viewer.map_or(settings.viewer, |values| {
            values.try_into().expect("checked six members")
        }),
    })
}
fn codes(values: &EventSelection, settings: &HeliacalSettings) -> Result<Vec<i32>> {
    let values = match values {
        EventSelection::Default => return Ok(vec![settings.rising, settings.setting]),
        EventSelection::String => {
            return Err(invalid(
                "event_types must be a sequence of heliacal event constants, not a string.",
            ));
        }
        EventSelection::Values(values) => values,
    };
    let invalid_values = values
        .iter()
        .filter(|value| {
            value
                .value
                .is_none_or(|code| !settings.labels.iter().any(|(key, _)| *key == code))
        })
        .collect::<Vec<_>>();
    if !invalid_values.is_empty() {
        let invalid_values = invalid_values
            .iter()
            .map(|value| value.representation.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let mut valid = settings
            .labels
            .iter()
            .map(|(key, _)| *key)
            .collect::<Vec<_>>();
        valid.sort_unstable();
        return Err(invalid(format!(
            "Unknown heliacal event_types: [{invalid_values}]. Valid values: {valid:?}."
        )));
    }
    let mut result = Vec::new();
    for value in values {
        let code = value.value.expect("validated event code");
        if !result.contains(&code) {
            result.push(code);
        }
    }
    Ok(result)
}
fn planets_tuple(settings: &HeliacalSettings) -> String {
    let names = settings
        .planets
        .iter()
        .map(|name| python_repr_str(name))
        .collect::<Vec<_>>();
    format!(
        "({}{})",
        names.join(", "),
        if names.len() == 1 { "," } else { "" }
    )
}
fn canonical_planets(
    planets: Option<&[PlanetName]>,
    settings: &HeliacalSettings,
) -> Result<Vec<String>> {
    let Some(planets) = planets else {
        return Ok(settings.planets.clone());
    };
    let mut result = Vec::new();
    for name in planets {
        let lower = name.text.to_lowercase();
        let Some(canonical) = settings
            .planets
            .iter()
            .rev()
            .find(|name| name.to_lowercase() == lower)
        else {
            return Err(invalid(format!(
                "Unknown planet {}; heliacal search supports {}.",
                name.representation,
                planets_tuple(settings)
            )));
        };
        if !result.contains(canonical) {
            result.push(canonical.clone());
        }
    }
    Ok(result)
}
fn lookup<E: HeliacalEphemeris + ?Sized>(
    provider: &E,
    request: &HeliacalRequest,
    body: &str,
    code: i32,
    jd: f64,
    settings: &HeliacalSettings,
    calendar: Option<&dyn ProgressionCalendar>,
) -> Result<HeliacalEvent> {
    let hit = provider.find_event_code(
        jd,
        body,
        code,
        request.geopos,
        request.atmosphere,
        request.viewer,
    )?;
    let Some(hit) = hit.filter(|value| *value > 0.0) else {
        return Err(KerykeionError::value_error(format!(
            "No heliacal event found for {body} (event type {code}) in the search window."
        )));
    };
    let timestamp = match calendar {
        Some(calendar) => crate::techniques::predictive::jd_to_iso_utc_with_calendar(calendar, hit),
        None => crate::techniques::predictive::jd_to_iso_utc(hit),
    }?;
    Ok(HeliacalEvent {
        event_type: settings
            .labels
            .iter()
            .find(|(key, _)| *key == code)
            .map_or_else(|| code.to_string(), |(_, label)| label.clone()),
        julian_day: hit,
        planet_name: body.to_owned(),
        datestamp: timestamp
            .split_once('T')
            .map_or(timestamp.as_str(), |(date, _)| date)
            .to_owned(),
    })
}
fn hard_failure(body: &str, error: KerykeionError, single: bool) -> KerykeionError {
    let message = if single {
        format!(
            "Heliacal rising search for {} could not complete: the date is outside the available ephemeris range or the body/config is invalid; narrow the date range or check inputs: {error}",
            python_repr_str(body)
        )
    } else {
        format!(
            "Heliacal search for {} could not complete: the date/window is outside the available ephemeris range or the body/config is invalid; narrow the date range or check inputs: {error}",
            python_repr_str(body)
        )
    };
    KerykeionError::ApplicationWithCause {
        message,
        cause: Box::new(error),
    }
}
/// Search one supplied body using the shared event and calendar services.
pub fn next_prepared<E: HeliacalEphemeris + ?Sized>(
    provider: &E,
    request: &HeliacalRequest,
    body: &str,
    settings: &HeliacalSettings,
    calendar: Option<&dyn ProgressionCalendar>,
) -> Result<HeliacalEvent> {
    match lookup(
        provider,
        request,
        body,
        settings.rising,
        request.julian_day,
        settings,
        calendar,
    ) {
        Ok(value) => Ok(value),
        Err(error) => match provider.classify_error(&error) {
            HeliacalFailureKind::Original => Err(error),
            HeliacalFailureKind::Hard => Err(hard_failure(body, error, true)),
            HeliacalFailureKind::NoEvent => Err(KerykeionError::ApplicationWithCause {
                message: format!(
                    "No heliacal rising found for {} after JD {:.5}. If this is unexpected, verify it is a supported planet {} or a recognized fixed-star name, and try widening the search window.",
                    python_repr_str(body),
                    request.julian_day,
                    planets_tuple(settings)
                ),
                cause: Box::new(error),
            }),
        },
    }
}
/// Diagnostic sink retained only for the current typed merge.
type DiagnosticSink<'a> = dyn Fn(&HeliacalDiagnostic) -> Result<()> + 'a;

fn next_combo<E: HeliacalEphemeris + ?Sized>(
    provider: &E,
    request: &HeliacalRequest,
    target: (&str, i32),
    jd: f64,
    settings: &HeliacalSettings,
    calendar: Option<&dyn ProgressionCalendar>,
    diagnostics: Option<&DiagnosticSink<'_>>,
) -> Result<Option<HeliacalEvent>> {
    let (body, code) = target;
    match lookup(provider, request, body, code, jd, settings, calendar) {
        Ok(value) => Ok(Some(value)),
        Err(error) => match provider.classify_error(&error) {
            HeliacalFailureKind::Original => Err(error),
            HeliacalFailureKind::Hard => Err(hard_failure(body, error, false)),
            HeliacalFailureKind::NoEvent => {
                if let Some(sink) = diagnostics {
                    sink(&HeliacalDiagnostic {
                        planet: body.to_owned(),
                        event_type: settings
                            .labels
                            .iter()
                            .find(|(key, _)| *key == code)
                            .map_or_else(|| code.to_string(), |(_, label)| label.clone()),
                        message: error.to_string(),
                    })?;
                }
                Ok(None)
            }
        },
    }
}
/// Validated count and ordered body/event combinations for one search.
/// This contains no backend/session state and permits admission before scope entry.
#[derive(Clone, Debug)]
pub struct HeliacalSearch {
    count: usize,
    combinations: Vec<(String, i32)>,
}
impl HeliacalSearch {
    /// A zero-count request returns before acquiring a calculation session.
    pub fn is_zero_count(&self) -> bool {
        self.count == 0
    }
}

/// Validate count, planet spellings and event codes in their public order.
///
/// Invalid counts retain ValueError; invalid selections retain the application
/// error. No provider is acquired, including on an admitted zero-count request.
pub fn prepare_search(
    count: i64,
    planets: Option<&[PlanetName]>,
    event_types: &EventSelection,
    settings: &HeliacalSettings,
) -> Result<HeliacalSearch> {
    if count < 0 {
        return Err(KerykeionError::value_error("count must be non-negative"));
    }
    if count > MAX_HELIACAL_EVENTS {
        return Err(KerykeionError::value_error(format!(
            "count too large ({count} > {MAX_HELIACAL_EVENTS}); each heliacal event requires a full ephemeris search. Request fewer events."
        )));
    }
    let planets = canonical_planets(planets, settings)?;
    let codes = codes(event_types, settings)?;
    let mut combinations = Vec::new();
    for body in planets {
        for code in &codes {
            if (*code == settings.evening_first || *code == settings.morning_last)
                && !settings.inner_planets.contains(&body)
            {
                continue;
            }
            combinations.push((body.clone(), *code));
        }
    }
    Ok(HeliacalSearch {
        count: count as usize,
        combinations,
    })
}

/// Selection inputs for a prepared chronological visibility search.
#[derive(Clone, Copy, Debug)]
pub struct HeliacalSearchQuery<'a> {
    /// Number of events requested in chronological order.
    pub count: i64,
    /// Explicit planet spellings, or the configured default planets.
    pub planets: Option<&'a [PlanetName]>,
    /// Explicit event types or the configured default codes.
    pub event_types: &'a EventSelection,
}

/// Consumer of a diagnostic from an omitted heliacal event combination.
pub type HeliacalDiagnosticSink<'a> = dyn Fn(&HeliacalDiagnostic) -> Result<()> + 'a;

/// Admit a public search and execute the same chronological merge.
pub fn search_prepared<E: HeliacalEphemeris + ?Sized>(
    provider: &E,
    request: &HeliacalRequest,
    query: HeliacalSearchQuery<'_>,
    settings: &HeliacalSettings,
    calendar: Option<&dyn ProgressionCalendar>,
    diagnostics: Option<&HeliacalDiagnosticSink<'_>>,
) -> Result<Vec<HeliacalEvent>> {
    let selection = prepare_search(query.count, query.planets, query.event_types, settings)?;
    search_selection(
        provider,
        request,
        &selection,
        settings,
        calendar,
        diagnostics,
    )
}

/// Interleave admitted ordered heads and advance only the selected event.
/// The caller owns the calculation scope; this function neither opens nor resets it.
pub fn search_selection<E: HeliacalEphemeris + ?Sized>(
    provider: &E,
    request: &HeliacalRequest,
    selection: &HeliacalSearch,
    settings: &HeliacalSettings,
    calendar: Option<&dyn ProgressionCalendar>,
    diagnostics: Option<&HeliacalDiagnosticSink<'_>>,
) -> Result<Vec<HeliacalEvent>> {
    if selection.is_zero_count() {
        return Ok(Vec::new());
    }
    let count = selection.count;
    let mut heads: Vec<(String, i32, HeliacalEvent)> = Vec::new();
    for (body, code) in &selection.combinations {
        if let Some(event) = next_combo(
            provider,
            request,
            (body, *code),
            request.julian_day,
            settings,
            calendar,
            diagnostics,
        )? {
            if let Some((_, _, current)) = heads
                .iter_mut()
                .find(|(name, current_code, _)| name == body && current_code == code)
            {
                *current = event;
            } else {
                heads.push((body.clone(), *code, event));
            }
        }
    }
    let mut events = Vec::new();
    while !heads.is_empty() && events.len() < count {
        let mut first = 0;
        for index in 1..heads.len() {
            if heads[index].2.julian_day < heads[first].2.julian_day {
                first = index;
            }
        }
        // Removal followed by append preserves dict insertion order on ties.
        let (body, code, event) = heads.remove(first);
        let jd = event.julian_day;
        events.push(event);
        if events.len() == count {
            break;
        }
        if let Some(next) = next_combo(
            provider,
            request,
            (&body, code),
            jd + RESUME_STEP_DAYS,
            settings,
            calendar,
            diagnostics,
        )? && next.julian_day > jd
        {
            heads.push((body, code, next));
        }
    }
    events.sort_by(|a, b| a.julian_day.total_cmp(&b.julian_day));
    Ok(events)
}

pub(super) fn resolve(
    geo: Option<&[f64]>,
    lat: Option<f64>,
    lng: Option<f64>,
    alt: Option<f64>,
) -> Result<[f64; 3]> {
    resolve_input(&ObserverInput {
        geopos: geo.into(),
        latitude: lat.map(Some),
        longitude: lng.map(Some),
        altitude: alt.map(Some),
    })
}
pub(super) fn numeric(values: Option<&[f64]>, name: &str, length: usize) -> Result<()> {
    tuple(&values.into(), name, length).map(|_| ())
}
pub(super) fn normalize(values: Option<&[i32]>) -> Result<Vec<HeliacalEventKind>> {
    let selection = values.map_or(EventSelection::Default, |values| {
        EventSelection::Values(
            values
                .iter()
                .map(|value| EventCode {
                    value: Some(*value),
                    representation: value.to_string(),
                })
                .collect(),
        )
    });
    codes(&selection, &HeliacalSettings::default())?
        .into_iter()
        .map(event_kind_from_raw)
        .collect()
}
fn prepare_observation(
    day: f64,
    observation: HeliacalObservation<'_>,
    settings: &HeliacalSettings,
) -> Result<HeliacalRequest> {
    prepare_request(
        day,
        &observation.atmosphere.into(),
        &observation.viewer.into(),
        &ObserverInput {
            geopos: observation.geopos.into(),
            latitude: observation.latitude.map(Some),
            longitude: observation.longitude.map(Some),
            altitude: observation.altitude.map(Some),
        },
        settings,
    )
}

/// Find the next heliacal rising of a planet or star after `julian_day`.
///
/// Source `HeliacalFactory::next_heliacal_rising`: the observer position
/// is either `geopos` (longitude-first order) or the
/// `latitude`/`longitude`/`altitude` fields. `atmosphere`/`viewer` default to the
/// source tuples when `None`.
///
/// # Errors
///
/// [`KerykeionError::InvalidValue`] for a non-finite start;
/// [`KerykeionError::InvalidConfiguration`] for a
/// malformed observer/parameter shape, a benign no-event (the source
/// "No heliacal rising found ..." text, which also covers unrecognised
/// bodies), or a hard backend failure (the source "... could not
/// complete ..." text whose engine-specific tail is intentionally not
/// reproduced verbatim); [`KerykeionError::InvalidCoordinates`] for an
/// out-of-range latitude/longitude.
pub fn next_heliacal_rising<E: HeliacalEphemeris + ?Sized>(
    provider: &E,
    julian_day: f64,
    planet_name_or_star: &str,
    observation: HeliacalObservation<'_>,
) -> Result<HeliacalEvent> {
    let settings = HeliacalSettings::default();
    let request = prepare_observation(julian_day, observation, &settings)?;
    next_prepared(provider, &request, planet_name_or_star, &settings, None)
}

/// Find the next `count` heliacal events across multiple planets,
/// chronological (source `HeliacalFactory::search_events`).
///
/// `planets` defaults to all five visible planets; `event_types`
/// defaults to rising + setting. The observer/parameter shapes follow
/// [`next_heliacal_rising`].
///
/// # Errors
///
/// [`KerykeionError::InvalidValue`] for a non-finite start or a
/// negative or oversized `count`; [`KerykeionError::InvalidConfiguration`] for a
/// malformed observer/parameter shape,
/// an unknown planet, an unknown event type, or a hard backend failure
/// mid-merge (benign per-combo no-events are skipped, never fatal);
/// [`KerykeionError::InvalidCoordinates`] for an out-of-range
/// latitude/longitude.
pub fn search_events<E: HeliacalEphemeris + ?Sized>(
    provider: &E,
    julian_day: f64,
    count: i64,
    planets: Option<&[&str]>,
    event_types: Option<&[i32]>,
    observation: HeliacalObservation<'_>,
) -> Result<Vec<HeliacalEvent>> {
    let settings = HeliacalSettings::default();
    let request = prepare_observation(julian_day, observation, &settings)?;
    let planets = planets.map(|values| {
        values
            .iter()
            .map(|value| PlanetName {
                text: (*value).to_owned(),
                representation: python_repr_str(value),
            })
            .collect::<Vec<_>>()
    });
    let types = event_types.map_or(EventSelection::Default, |values| {
        EventSelection::Values(
            values
                .iter()
                .map(|value| EventCode {
                    value: Some(*value),
                    representation: value.to_string(),
                })
                .collect(),
        )
    });
    search_prepared(
        provider,
        &request,
        HeliacalSearchQuery {
            count,
            planets: planets.as_deref(),
            event_types: &types,
        },
        &settings,
        None,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;

    #[test]
    fn count_refusal_reports_invalid_input_without_a_synthetic_cause() {
        let error = prepare_search(
            -1,
            None,
            &EventSelection::Default,
            &HeliacalSettings::default(),
        )
        .expect_err("negative counts fail before provider acquisition");
        assert_eq!(
            error,
            KerykeionError::value_error("count must be non-negative")
        );
        assert_eq!(
            error.kind(),
            crate::foundation::error::ErrorKind::InvalidValue
        );
        assert!(error.source().is_none());
    }

    #[test]
    fn malformed_numeric_collections_remain_configuration_errors() {
        let error = tuple(&NumericSequence::WrongShape, "geopos", 3).unwrap_err();
        assert!(matches!(error, KerykeionError::InvalidConfiguration(_)));
    }
}
