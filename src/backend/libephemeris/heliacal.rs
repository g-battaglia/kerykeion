//! Heliacal visibility searches over the bound sealed LEB image.
//!
//! Complete searches delegate to the producer's public Session API, which
//! owns clocks, observer geometry, visibility and refinement. Typed adapters
//! supply only the caller's inputs and project results and declared errors.

use super::{LibEphemerisBackend, map_leb_error};
use crate::backend::session::{HeliacalObservingConditions, RawHeliacalObservation};
use crate::backend::{
    EngineId, HeliacalAtmosphere, HeliacalEventKind, HeliacalObserver, HeliacalService,
    HeliacalViewer,
};
use crate::foundation::error::Result;
use libephemeris_core::api::{FLG_TOPOCTR, MOON, SUN};
use libephemeris_core::errors::Error;
use libephemeris_core::heliacal::{VislimBody, parse_heliacal_object, parse_observer_optics};
use libephemeris_core::stars::resolve_star_name;

/// A native public heliacal refusal or the existing calculation taxonomy.
#[derive(Debug)]
pub enum RawHeliacalError {
    /// Actual native InvalidEclipseSearch/EclipseSearchExhausted display text.
    /// The public frontend projects this as its canonical base Error.
    Public(String),
    /// All other configuration, data, frame or calculation errors.
    Calculation(crate::KerykeionError),
}

impl std::fmt::Display for RawHeliacalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Public(message) => f.write_str(message),
            Self::Calculation(error) => std::fmt::Display::fmt(error, f),
        }
    }
}

impl std::error::Error for RawHeliacalError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Public(_) => None,
            Self::Calculation(error) => Some(error),
        }
    }
}

/// A native visibility refusal or the existing stellar/calculation carrier.
#[derive(Debug)]
pub enum RawVisibilityError {
    /// Complete native display text for its declared public base Error.
    Public(String),
    /// Existing catalog, observer or calculation error projection.
    Star(crate::backend::libephemeris::RawStarError),
}

impl std::fmt::Display for RawVisibilityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Public(message) => f.write_str(message),
            Self::Star(crate::backend::libephemeris::RawStarError::NotFound { message, .. }) => f.write_str(message),
            Self::Star(crate::backend::libephemeris::RawStarError::InvalidQuery(input)) => {
                write!(f, "invalid fixed-star query: {input}")
            }
            Self::Star(crate::backend::libephemeris::RawStarError::MissingObserver) => {
                f.write_str("topocentric position requested (FLG_TOPOCTR) but no geographic position set; call set_topo() first")
            }
            Self::Star(crate::backend::libephemeris::RawStarError::Range(range)) => std::fmt::Display::fmt(range, f),
            Self::Star(crate::backend::libephemeris::RawStarError::Calculation(error)) => std::fmt::Display::fmt(error, f),
        }
    }
}

impl std::error::Error for RawVisibilityError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Star(crate::backend::libephemeris::RawStarError::Range(range)) => {
                Some(range.as_ref())
            }
            Self::Star(crate::backend::libephemeris::RawStarError::Calculation(error)) => {
                Some(error)
            }
            _ => None,
        }
    }
}

/// Retain only the native variants whose Python wrapper declares base Error.
/// No message is parsed and every other variant keeps its existing mapping.
fn native_public_message(error: &(dyn std::error::Error + 'static)) -> Option<String> {
    let error = crate::backend::libephemeris::mapping::native_cause(error)?;
    let public = match error {
        Error::InvalidEclipseSearch {
            entry: "geopos" | "planet_occult",
            ..
        } => false,
        Error::InvalidEclipseSearch { .. } => true,
        Error::EclipseSearchExhausted {
            entry: "planet_occult_when_glob" | "planet_occult_when_loc",
            ..
        } => true,
        _ => false,
    };
    public.then(|| error.to_string())
}

/// Native heliacal event and observer/reporting-mask metadata in public order.
///
/// Four event ids precede observer/reporting and visibility masks/status ids. Values are
/// dimensionless constants, require no owner/data/clock and cannot fail.
/// Their names do not establish support for every body, flag or calculation.
pub const HELIACAL_METADATA: [(&str, i32); 13] = [
    (
        "HELIACAL_RISING",
        libephemeris_core::constants::HELIACAL_RISING,
    ),
    (
        "HELIACAL_SETTING",
        libephemeris_core::constants::HELIACAL_SETTING,
    ),
    ("EVENING_FIRST", libephemeris_core::constants::EVENING_FIRST),
    ("MORNING_LAST", libephemeris_core::constants::MORNING_LAST),
    (
        "HELFLAG_OPTICAL_PARAMS",
        libephemeris_core::constants::HELFLAG_OPTICAL_PARAMS,
    ),
    (
        "HELFLAG_NO_DETAILS",
        libephemeris_core::constants::HELFLAG_NO_DETAILS,
    ),
    (
        "HELFLAG_VISLIM_DARK",
        libephemeris_core::constants::HELFLAG_VISLIM_DARK,
    ),
    (
        "HELFLAG_VISLIM_NOMOON",
        libephemeris_core::constants::HELFLAG_VISLIM_NOMOON,
    ),
    (
        "HELFLAG_VISLIM_PHOTOPIC",
        libephemeris_core::constants::HELFLAG_VISLIM_PHOTOPIC,
    ),
    (
        "HELFLAG_VISLIM_SCOTOPIC",
        libephemeris_core::constants::HELFLAG_VISLIM_SCOTOPIC,
    ),
    (
        "HELFLAG_BELOW_HORIZON",
        libephemeris_core::constants::HELFLAG_BELOW_HORIZON,
    ),
    (
        "HELFLAG_PHOTOPIC",
        libephemeris_core::constants::HELFLAG_PHOTOPIC,
    ),
    (
        "HELFLAG_SCOTOPIC",
        libephemeris_core::constants::HELFLAG_SCOTOPIC,
    ),
];

/// Resolve the consumer's string-only name grammar. Named planets use the
/// producer entry parser; everything else uses its project star resolver.
/// Unlike the producer's generalized Rust grammar, the source does not cast
/// a numeric STRING to a planet id (only a non-string Python object takes
/// that branch). Preserve Python strip whitespace, including U+001C–U+001F.
/// An invalid name/Sun is an ordinary source no-event, not a data failure.
fn source_object(name: &str) -> libephemeris_core::errors::Result<Option<VislimBody>> {
    let upper = name.to_uppercase();
    let normalized =
        upper.trim_matches(|ch: char| ch.is_whitespace() || matches!(ch, '\u{001c}'..='\u{001f}'));
    match normalized {
        "SUN" => Ok(None),
        "MOON" | "MERCURY" | "VENUS" | "MARS" | "JUPITER" | "SATURN" | "URANUS" | "NEPTUNE"
        | "PLUTO" => parse_heliacal_object(normalized).map(Some),
        _ => Ok(resolve_star_name(name).map(VislimBody::Star)),
    }
}

/// Resolve the native source string grammar to a planet or fixed-star id.
///
/// Normalize named planets with Python whitespace semantics, otherwise use
/// the project fuzzy star catalogue. Numeric strings remain names, not body
/// numbers. Sun/unknown names return None; Moon returns its real id. No image,
/// clock, owner or astronomical acquisition is needed. Native resolver errors
/// propagate; the public facade owns original object-error messages.
pub fn heliacal_object_number(name: &str) -> Result<Option<i32>> {
    source_object(name)
        .map(|object| {
            object.and_then(|body| match body {
                VislimBody::Planet(id) | VislimBody::Star(id) => Some(id),
                VislimBody::UnresolvedStar => None,
            })
        })
        .map_err(|error| map_leb_error("heliacal object", 0.0, error))
}

/// Materialize only the public optional-sequence defaults at the typed boundary.
/// Native flags still decide which optics words are consumed.
fn observer_words(words: &[f64]) -> [f64; 6] {
    let mut output = [36.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    for (slot, value) in output.iter_mut().zip(words) {
        *slot = *value;
    }
    output
}

impl LibEphemerisBackend {
    /// Read all three native heliacal visibility instants after a UT seed.
    ///
    /// The complete native Session owns target admission, data/provider and
    /// clock acquisition, topocentric geometry, search and visibility-window
    /// refinement. Geographic words are east/north degrees and metres;
    /// atmosphere words are mbar/Celsius/percent/range and observer words keep
    /// their native optical units. Flags and all three returned UT instants
    /// pass through unchanged. No astronomical solver is duplicated here.
    ///
    /// A supplied integer body retains its numeric identity. Without it, the
    /// SDK's public name entry is authoritative; declared body/event refusals
    /// become the application factory's ordinary no-event result. Required
    /// data, configuration and primitive failures propagate as errors.
    ///
    /// ```no_run
    /// use kerykeion_core::backend::{HeliacalAtmosphere, HeliacalEventKind, HeliacalObserver};
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// let backend = LibEphemerisBackend::with_leb_file("base_core.leb2".into())?;
    /// let site = HeliacalObserver { longitude: 12.5, latitude: 41.9, altitude_m: 0.0 };
    /// let air = HeliacalAtmosphere { pressure_mbar: 1013.25, temperature_c: 15.0,
    ///     humidity_pct: 40.0, extinction: 0.0 };
    /// use kerykeion_core::backend::session::HeliacalObservingConditions;
    /// let conditions = HeliacalObservingConditions {
    ///     observer: site, atmosphere: air, viewer_words: &[36.0, 1.0],
    /// };
    /// let window = backend.heliacal_ut_raw(
    ///     2460310.5, "Venus", Some(3), HeliacalEventKind::Rising, conditions, 2,
    /// )?;
    /// if let Some((start, optimum, end)) = window {
    ///     assert!(start <= optimum && optimum <= end);
    /// }
    /// # Ok::<(), kerykeion_core::KerykeionError>(())
    /// ```
    pub fn heliacal_ut_raw(
        &self,
        julian_day: f64,
        body_name: &str,
        body_override: Option<i32>,
        event: HeliacalEventKind,
        conditions: HeliacalObservingConditions<'_>,
        flags: i32,
    ) -> Result<Option<(f64, f64, f64)>> {
        let HeliacalObservingConditions {
            observer,
            atmosphere,
            viewer_words,
        } = conditions;
        let site = [observer.longitude, observer.latitude, observer.altitude_m];
        let air = [
            atmosphere.pressure_mbar,
            atmosphere.temperature_c,
            atmosphere.humidity_pct,
            atmosphere.extinction,
        ];
        if !air[0].is_finite() {
            return Err(map_leb_error(
                "heliacal atmosphere",
                julian_day,
                Error::NonFiniteArgument { value: air[0] },
            ));
        }
        let context = self.context_for(None)?;
        if let Some(body) = body_override {
            let mut air = air;
            if air[0].partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
                air[0] = 1013.25;
            }
            // Numeric target selection is an explicit native SDK extension; the
            // common primary search accepts names. No body/name is fabricated.
            return libephemeris_core::native::Session::from_context(context)
                .native_heliacal_ut_body(
                    julian_day,
                    site,
                    air,
                    viewer_words,
                    body,
                    event.raw_value(),
                    flags,
                )
                .map(|[first, optimum, end]| (first > 0.0).then_some((first, optimum, end)))
                .map_err(|error| map_leb_error("heliacal event", julian_day, error));
        }
        match crate::backend::libephemeris::primary_session(context)?.heliacal_ut(
            julian_day,
            site,
            air,
            observer_words(viewer_words),
            body_name,
            event.raw_value(),
            flags,
        ) {
            Ok(event) => match event.values.as_slice() {
                [first, optimum, end] => Ok((*first > 0.0).then_some((*first, *optimum, *end))),
                _ => Err(crate::KerykeionError::BackendFailure(
                    "LibEphemeris heliacal search did not return its three native event words"
                        .into(),
                )),
            },
            Err(error) if native_public_message(&error).is_some() => Ok(None),
            Err(error) => Err(map_leb_error("heliacal event", julian_day, error)),
        }
    }
    /// Read fifty native heliacal phenomena words at a UT Julian day.
    ///
    /// The public native Session owns name/event admission, clocks, geometry,
    /// photometry and visibility windows. Geographic words are east/north
    /// degrees and metres; atmosphere is mbar/Celsius/percent/range and observer
    /// words retain native optical units. All fifty result slots pass through.
    /// The retained integer body argument is not a second target selector: the
    /// original name is authoritative at the native public entry.
    ///
    /// # Errors
    ///
    /// Declared public native refusals retain their full display text; other
    /// configuration, data, frame and calculation errors retain their mapping.
    ///
    /// ```no_run
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// use kerykeion_core::backend::session::RawHeliacalObservation;
    /// let backend = LibEphemerisBackend::with_leb_file("base_core.leb2".into())?;
    /// let observation = RawHeliacalObservation {
    ///     geopos: [12.5, 41.9, 0.0],
    ///     atmosphere: [1013.25, 15.0, 40.0, 0.0],
    ///     viewer: &[36.0, 1.0, 0.0, 0.0, 0.0, 0.0][..],
    /// };
    /// let words = backend.heliacal_pheno_ut_raw(
    ///     2460310.5, "Venus", 3, 1, observation, 2,
    /// )?;
    /// assert_eq!(words.len(), 50);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn heliacal_pheno_ut_raw(
        &self,
        julian_day: f64,
        body_name: &str,
        _body: i32,
        event_type: i32,
        observation: RawHeliacalObservation<&[f64]>,
        flags: i32,
    ) -> std::result::Result<[f64; 50], RawHeliacalError> {
        let RawHeliacalObservation {
            geopos,
            atmosphere: atmo,
            viewer: viewer_words,
        } = observation;
        crate::backend::libephemeris::primary_session(
            self.context_for(None)
                .map_err(RawHeliacalError::Calculation)?,
        )
        .map_err(RawHeliacalError::Calculation)?
        .heliacal_pheno_ut(
            julian_day,
            geopos,
            atmo,
            observer_words(viewer_words),
            body_name,
            event_type,
            flags,
        )
        .map(|result| result.values)
        .map_err(|error| match native_public_message(&error) {
            Some(message) => RawHeliacalError::Public(message),
            None => RawHeliacalError::Calculation(map_leb_error(
                "heliacal phenomena",
                julian_day,
                error,
            )),
        })
    }
    /// Acquire native Sun/Moon horizontal places before Python object admission.
    ///
    /// UT day, east/north degree/metre site and mbar/Celsius/percent/extinction
    /// atmosphere enter the same sealed owner as the complete magnitude read.
    /// Observer controls are parsed before geometry. No output is inferred:
    /// this admission leg only preserves source error priority, and the complete
    /// call subsequently reacquires these immutable-image places in that owner.
    /// Required clock/data/horizon failures propagate without another executor.
    pub fn vis_limit_mag_preflight(
        &self,
        jd: f64,
        geopos: [f64; 3],
        atmo: [f64; 4],
        viewer: &[f64],
        flags: i32,
    ) -> std::result::Result<(), crate::backend::libephemeris::RawStarError> {
        use crate::backend::libephemeris::RawStarError;
        let mut context = self.context_for(None).map_err(RawStarError::Calculation)?;
        context.set_observer(
            libephemeris_core::context::Observer::new(geopos[0], geopos[1], geopos[2]).map_err(
                |error| {
                    RawStarError::Calculation(map_leb_error("visual limiting magnitude", jd, error))
                },
            )?,
        );
        let session = crate::backend::libephemeris::primary_session(context)
            .map_err(RawStarError::Calculation)?;
        let _optics = parse_observer_optics(viewer, flags).map_err(|error| {
            RawStarError::Calculation(map_leb_error("visual limiting magnitude", jd, error))
        })?;
        for body in [SUN, MOON] {
            let position = session.calc_ut(jd, body, FLG_TOPOCTR).map_err(|error| {
                RawStarError::Calculation(map_leb_error("visual limiting magnitude", jd, error))
            })?;
            session
                .azalt(
                    jd,
                    libephemeris_core::events::ECL2HOR,
                    geopos,
                    atmo[0],
                    atmo[1],
                    position.values[0],
                    position.values[1],
                )
                .map_err(|error| {
                    RawStarError::Calculation(map_leb_error("visual limiting magnitude", jd, error))
                })?;
        }
        Ok(())
    }

    /// Read native visual-limiting status and ten detail words at UT.
    ///
    /// The public Session consumes the original name, flags, east/north
    /// degree/metre site, mbar/Celsius/percent/range atmosphere and optical
    /// observer words. It owns target admission, clocks, horizon geometry and
    /// model order. Native statuses, magnitude/degree slots and below-horizon
    /// sentinels pass through unchanged. The optional body argument remains
    /// signature-compatible; the original native name selects the object.
    ///
    /// # Errors
    ///
    /// Declared public native refusals retain their full display text. Other
    /// catalog, configuration, data and calculation errors keep their carrier.
    ///
    /// ```no_run
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// use kerykeion_core::backend::session::RawHeliacalObservation;
    /// let backend = LibEphemerisBackend::with_leb_file("base_core.leb2".into())?;
    /// let observation = RawHeliacalObservation {
    ///     geopos: [12.5, 41.9, 0.0],
    ///     atmosphere: [1013.25, 15.0, 50.0, 0.0],
    ///     viewer: &[36.0, 1.0][..],
    /// };
    /// let (status, details) = backend.vis_limit_mag_raw(
    ///     2460310.75, "Venus", Some(3), observation, 2,
    /// )?;
    /// assert!(status.is_finite());
    /// assert_eq!(details.len(), 10);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn vis_limit_mag_raw(
        &self,
        jd: f64,
        name: &str,
        _body: Option<i32>,
        observation: RawHeliacalObservation<&[f64]>,
        flags: i32,
    ) -> std::result::Result<(f64, [f64; 10]), RawVisibilityError> {
        let RawHeliacalObservation {
            geopos,
            atmosphere: atmo,
            viewer,
        } = observation;
        let context = self.context_for(None).map_err(|error| {
            RawVisibilityError::Star(crate::backend::libephemeris::RawStarError::Calculation(
                error,
            ))
        })?;
        let session = crate::backend::libephemeris::primary_session(context).map_err(|error| {
            RawVisibilityError::Star(crate::backend::libephemeris::RawStarError::Calculation(
                error,
            ))
        })?;
        let result = session
            .vis_limit_mag(jd, geopos, atmo, observer_words(viewer), name, flags)
            .map_err(|error| {
                if let Some(
                    cause @ Error::StarNotFound {
                        search_type: Some(search_type),
                        ..
                    },
                ) = crate::backend::libephemeris::mapping::native_cause(&error)
                {
                    return RawVisibilityError::Star(
                        crate::backend::libephemeris::RawStarError::NotFound {
                            message: cause.to_string(),
                            search_type,
                        },
                    );
                }
                match native_public_message(&error) {
                    Some(message) => RawVisibilityError::Public(message),
                    None => RawVisibilityError::Star(
                        crate::backend::libephemeris::RawStarError::Calculation(map_leb_error(
                            "visual limiting magnitude",
                            jd,
                            error,
                        )),
                    ),
                }
            })?;
        let scalar = result.scalar.ok_or_else(|| {
            RawVisibilityError::Star(crate::backend::libephemeris::RawStarError::Calculation(
                crate::KerykeionError::BackendFailure(
                    "LibEphemeris visibility did not report its native scalar".into(),
                ),
            ))
        })?;
        Ok((scalar, result.values))
    }
}

impl HeliacalService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }
    /// Next first/last visibility event after a UT Julian Day.
    ///
    /// Resolve named planets and catalog/fuzzy star names with the source's
    /// string-only grammar (numeric strings are not planet ids). An unknown
    /// name or invalid body/event pairing is the source's ordinary no-event
    /// (`None`), not a different target or a swallowed required-data failure. Event codes 1–4 and full atmosphere/viewer tuples enter the
    /// checked binding with heliacal flags 0, exactly the consumer default.
    /// The fourth atmosphere word is passed unchanged as its meteorological
    /// range/extinction input; no coefficient/unit reinterpretation is made.
    /// Humidity percent passes through the public percent-to-fraction entry
    /// step before the search model's fraction-or-percent rule. Non-positive
    /// pressure uses 1013.25 mbar for the search, as in the public wrapper.
    /// Flags 0 require the full visibility-window refinement: the returned
    /// UT JD is its first edge, not the raw search/optimum instant. That edge
    /// is not clamped to the requested start (the source does not clamp it).
    ///
    /// The complete native Session owns independent frame/model clocks,
    /// topocentric geometry, photometry and visibility refinement. Required
    /// acquisition failures propagate. A completed miss or non-positive
    /// reported event is `None`.
    fn next_heliacal_event(
        &self,
        julian_day: f64,
        body_name: &str,
        event: HeliacalEventKind,
        observer: HeliacalObserver,
        atmosphere: HeliacalAtmosphere,
        viewer: HeliacalViewer,
    ) -> Result<Option<f64>> {
        let words = [
            viewer.age_years,
            viewer.snellen_ratio,
            viewer.binocular,
            viewer.magnification,
            viewer.aperture_mm,
            viewer.transmission,
        ];
        self.heliacal_ut_raw(
            julian_day,
            body_name,
            None,
            event,
            HeliacalObservingConditions {
                observer,
                atmosphere,
                viewer_words: &words,
            },
            0,
        )
        .map(|window| {
            window
                .map(|(first, _, _)| first)
                .filter(|first| *first > 0.0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_numeric_names_do_not_acquire_unrequested_planets() {
        for input in ["3", " +5 ", "", "SUN", "DefinitelyNotARealStar"] {
            assert_eq!(source_object(input).unwrap(), None, "{input:?}");
        }
        assert_eq!(
            source_object("\u{001c}venus\u{001f}").unwrap(),
            Some(VislimBody::Planet(3))
        );
        assert!(matches!(
            source_object("Sirius").unwrap(),
            Some(VislimBody::Star(_))
        ));
    }
}
