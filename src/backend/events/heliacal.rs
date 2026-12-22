//! Typed raw heliacal requests over the existing native services.
//! Geometry and photometry remain owned by the selected native backend.
use crate::{KerykeionError, Result, backend::HeliacalObserver};

/// The two raw heliacal operation layouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// Search the next first/last visibility and return three UT Julian days.
    Visibility,
    /// Evaluate fifty geometry, photometry and visibility-window values at a UT instant.
    Phenomena,
}

/// A raw heliacal request admitted from one set of public arguments.
#[derive(Clone, Debug)]
pub struct Request {
    /// Actual raw layout, without a second search or inferred fields.
    pub operation: Operation,
    /// UT Julian Day seed or circumstance instant.
    pub day: f64,
    /// Public spelling or actual native name of the numeric object.
    pub name: String,
    /// Actual static native object id used by the explicit experimental service.
    pub body: i32,
    /// Native event id 1..4.
    pub event: i32,
    /// Longitude east, latitude north in degrees, then altitude metres.
    pub site: [f64; 3],
    /// Pressure mbar, Celsius, humidity percent, extinction/range parameter.
    pub atmosphere: [f64; 4],
    /// Age, Snellen and any original optical words, in native order.
    pub observer: Vec<f64>,
    /// Original signed native control word after the public nonnegative mask.
    pub flags: i32,
}

/// Complete native heliacal output, without generated circumstance values.
#[derive(Debug)]
#[allow(
    clippy::large_enum_variant,
    reason = "The public raw response retains its inline fifty-word native buffer without allocation."
)]
pub enum Response {
    /// Actual start, optimum and end UT Julian Days.
    Visibility(f64, f64, f64),
    /// All fifty geometry, photometry and window words.
    Phenomena([f64; 50]),
}

/// Resolve the existing public name/id admission; lookup is supplied by the
/// immutable native metadata service and never calculated from a position.
pub fn object(
    operation: Operation,
    name: &str,
    number: Option<i32>,
) -> std::result::Result<i32, String> {
    let sun = name
        .to_uppercase()
        .trim_matches(|c: char| c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}'))
        == "SUN";
    if operation == Operation::Visibility && (sun || number == Some(0)) {
        return Err("Sun is not valid for heliacal calculations".into());
    }
    let body = if operation == Operation::Phenomena && sun {
        Some(0)
    } else {
        number
    };
    body.ok_or_else(||format!("Object '{name}' not recognized. Use planet names (Mercury, Venus, Mars, Jupiter, Saturn, etc.), integer planet IDs (2-9 for Mercury-Pluto), or fixed star names (Sirius, Regulus, Aldebaran, etc.)."))
}

/// Admit the raw selector for rising (1), setting (2), evening first (3) or
/// morning last (4). Other codes return the public raw-operation diagnostic.
pub fn validate_raw_event(event: i32) -> std::result::Result<(), String> {
    if !(1..=4).contains(&event) {
        return Err(format!(
            "Invalid event_type: {event}. Use HELIACAL_RISING, HELIACAL_SETTING, EVENING_FIRST, or MORNING_LAST."
        ));
    }
    Ok(())
}

/// Supplied raw numeric groups before the selected operation fills missing words.
#[derive(Clone, Copy, Debug)]
pub struct RawHeliacalWords<'a> {
    /// Observer longitude east and latitude north in degrees, then altitude in metres.
    pub site: &'a [f64],
    /// Pressure mbar, temperature Celsius, humidity percent and extinction.
    pub atmosphere: &'a [f64],
    /// Input age, Snellen ratio and any optical settings in native order.
    pub observer: &'a [f64],
}

/// Inputs to the raw request parser after object name and ID admission.
#[derive(Debug)]
pub struct RawHeliacalArguments<'a> {
    /// Selected result layout.
    pub operation: Operation,
    /// UT Julian day seed or evaluation instant.
    pub day: f64,
    /// Original or resolved object name for the native operation.
    pub name: String,
    /// Admitted native body number or catalog marker.
    pub body: i32,
    /// Raw visibility event code.
    pub event: i32,
    /// Original numeric observer and atmosphere words.
    pub observation: RawHeliacalWords<'a>,
    /// Native control flags supplied to the public operation.
    pub flags: i32,
}

/// Validate a raw operation and supply only its documented missing words.
/// Existing backends retain every astronomical calculation and return buffer.
pub fn prepare(
    arguments: RawHeliacalArguments<'_>,
    swiss: bool,
    optical_mask: i32,
) -> std::result::Result<Request, String> {
    let RawHeliacalArguments {
        operation,
        day,
        name,
        body,
        event,
        observation,
        flags,
    } = arguments;
    let RawHeliacalWords {
        site,
        atmosphere,
        observer,
    } = observation;
    validate_raw_event(event)?;
    if operation == Operation::Phenomena {
        if body < 1000000 && !(0..10).contains(&body) && body != 14 {
            return Err(format!("illegal planet number {body}."));
        }
    } else {
        if body == 1 && matches!(event, 1 | 2) {
            let label = if event == 1 {
                "morning first"
            } else {
                "evening last"
            };
            return Err(format!(
                "{label} (event type {event}) does not exist for the Moon"
            ));
        }
        if matches!(event, 3 | 4) {
            if body >= 1000000 {
                return Err("EVENING_FIRST and MORNING_LAST are not valid for fixed stars. For fixed stars, use HELIACAL_RISING or HELIACAL_SETTING.".into());
            }
            if !matches!(body, 1..=3) {
                return Err("EVENING_FIRST and MORNING_LAST are only valid for inner planets (Mercury, Venus) and the Moon. For outer planets, use HELIACAL_RISING or HELIACAL_SETTING.".into());
            }
        }
    }
    let site = std::array::from_fn(|i| site.get(i).copied().unwrap_or(0.0));
    let mut air = std::array::from_fn(|i| {
        atmosphere
            .get(i)
            .copied()
            .unwrap_or([0.0, 15.0, 40.0, 0.0][i])
    });
    if operation == Operation::Phenomena
        && air[0].partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
    {
        air[0] = 1013.25;
    }
    let viewer = if operation == Operation::Phenomena {
        observer.to_vec()
    } else {
        let defaults = [36.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        let count = if swiss || flags & optical_mask != 0 {
            6
        } else {
            2
        };
        (0..count)
            .map(|i| observer.get(i).copied().unwrap_or(defaults[i]))
            .collect()
    };
    Ok(Request {
        operation,
        day,
        name,
        body,
        event,
        site,
        atmosphere: air,
        observer: viewer,
        flags: flags & i32::MAX,
    })
}

/// Typed native convenience request, independent of the raw result layout.
#[derive(Clone, Debug)]
pub struct Convenience {
    /// UT seed.
    pub day: f64,
    /// Original public planet/star spelling.
    pub name: String,
    /// Native event, validated once before backend use.
    pub event: crate::backend::HeliacalEventKind,
    /// Explicit east/north/metre site.
    pub site: crate::backend::HeliacalObserver,
    /// Actual supplied or source-default atmosphere.
    pub atmosphere: crate::backend::HeliacalAtmosphere,
    /// Actual supplied or source-default optical parameters.
    pub observer: crate::backend::HeliacalViewer,
}

/// Native event label in the source public convenience record.
pub fn event_label(event: crate::backend::HeliacalEventKind) -> &'static str {
    use crate::backend::HeliacalEventKind::*;
    match event {
        Rising => "heliacal_rising",
        Setting => "heliacal_setting",
        EveningFirst => "evening_first",
        MorningLast => "morning_last",
    }
}

/// A declared optional numeric parameter group captured once at the boundary.
#[derive(Clone, Copy, Debug)]
pub enum Parameters<'a> {
    /// Use the existing public defaults.
    Defaults,
    /// Actual tuple/list numeric values, including their original length.
    Values(&'a [f64]),
    /// The supplied object was not a numeric tuple/list.
    Invalid,
}

/// Site and conditions supplied for a convenience visibility search.
#[derive(Clone, Copy, Debug)]
pub struct HeliacalConditions<Atmosphere, Viewer> {
    /// East/north degree coordinates and altitude in metres.
    pub site: HeliacalObserver,
    /// Declared atmosphere values, including an explicit default request.
    pub atmosphere: Atmosphere,
    /// Declared viewer values, including an explicit default request.
    pub viewer: Viewer,
}

/// Validate the existing convenience API without borrowing any host value.
/// Coordinate units are degrees/metres; atmosphere and observer order match
/// the raw service. Invalid inputs retain the native invalid-configuration
/// category. This function performs no numerical ephemeris operation.
pub fn convenience(
    day: f64,
    name: String,
    event: i32,
    conditions: HeliacalConditions<Parameters<'_>, Parameters<'_>>,
) -> Result<Convenience> {
    use crate::backend::{HeliacalAtmosphere, HeliacalEventKind, HeliacalViewer};
    let HeliacalConditions {
        site,
        atmosphere,
        viewer: observer,
    } = conditions;
    let HeliacalObserver {
        latitude,
        longitude,
        altitude_m: altitude,
    } = site;
    let invalid = |message: &str| KerykeionError::InvalidConfiguration(message.into());
    if name.trim().is_empty() {
        return Err(invalid(
            "body_name must be a non-empty planet or fixed-star name.",
        ));
    }
    let event = match event {
        1 => HeliacalEventKind::Rising,
        2 => HeliacalEventKind::Setting,
        3 => HeliacalEventKind::EveningFirst,
        4 => HeliacalEventKind::MorningLast,
        _ => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "unknown heliacal event type {event}: expected 1 (rising), 2 (setting), 3 (evening first) or 4 (morning last)."
            )));
        }
    };
    fn supplied<'a>(
        words: Parameters<'a>,
        count: usize,
        message: &str,
    ) -> Result<Option<&'a [f64]>> {
        match words {
            Parameters::Defaults => Ok(None),
            Parameters::Values(values)
                if values.len() == count && values.iter().all(|value| value.is_finite()) =>
            {
                Ok(Some(values))
            }
            _ => Err(KerykeionError::InvalidConfiguration(message.into())),
        }
    }
    let atmosphere = supplied(
        atmosphere,
        4,
        "atmo must contain exactly 4 finite numeric values.",
    )?;
    let observer = supplied(
        observer,
        6,
        "observer must contain exactly 6 finite numeric values.",
    )?;
    if !day.is_finite() {
        return Err(invalid("julian_day must be a finite number"));
    }
    if !latitude.is_finite() || !longitude.is_finite() {
        return Err(invalid("latitude and longitude must be finite numbers"));
    }
    if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
        return Err(invalid(
            "latitude must be within ±90 degrees and longitude within ±180 degrees",
        ));
    }
    if !altitude.is_finite() {
        return Err(invalid("altitude_m must be a finite number"));
    }
    let a = atmosphere.unwrap_or(&crate::sky::heliacal::DEFAULT_ATMO);
    let v = observer.unwrap_or(&crate::sky::heliacal::DEFAULT_OBSERVER);
    Ok(Convenience {
        day,
        name,
        event,
        site: HeliacalObserver {
            longitude,
            latitude,
            altitude_m: altitude,
        },
        atmosphere: HeliacalAtmosphere {
            pressure_mbar: a[0],
            temperature_c: a[1],
            humidity_pct: a[2],
            extinction: a[3],
        },
        observer: HeliacalViewer {
            age_years: v[0],
            snellen_ratio: v[1],
            binocular: v[2],
            magnification: v[3],
            aperture_mm: v[4],
            transmission: v[5],
        },
    })
}

/// Execute the same native convenience service as the original per-call API.
/// `None` remains the selected backend's real no-event result; failures are
/// returned unchanged, without a raw search retry or inferred date.
pub fn next(
    backend: &(impl crate::backend::HeliacalService + ?Sized),
    request: &Convenience,
) -> Result<Option<f64>> {
    backend.next_heliacal_event(
        request.day,
        &request.name,
        request.event,
        request.site,
        request.atmosphere,
        request.observer,
    )
}

#[cfg(test)]
mod typed_tests {
    use super::*;

    #[test]
    fn typed_raw_heliacal_keeps_public_partial_defaults_and_optical_layout() {
        let visibility = prepare(
            RawHeliacalArguments {
                operation: Operation::Visibility,
                day: 1.0,
                name: "Venus".into(),
                body: 3,
                event: 1,
                flags: 2,
                observation: RawHeliacalWords {
                    site: &[12.0],
                    atmosphere: &[],
                    observer: &[],
                },
            },
            true,
            512,
        )
        .unwrap();
        assert_eq!(visibility.site, [12.0, 0.0, 0.0]);
        assert_eq!(visibility.atmosphere, [0.0, 15.0, 40.0, 0.0]);
        assert_eq!(visibility.observer, [36.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        let experimental = prepare(
            RawHeliacalArguments {
                operation: Operation::Visibility,
                day: 1.0,
                name: "Venus".into(),
                body: 3,
                event: 1,
                flags: 2,
                observation: RawHeliacalWords {
                    site: &[],
                    atmosphere: &[],
                    observer: &[],
                },
            },
            false,
            512,
        )
        .unwrap();
        assert_eq!(experimental.observer, [36.0, 1.0]);
        let optical = prepare(
            RawHeliacalArguments {
                operation: Operation::Visibility,
                day: 1.0,
                name: "Venus".into(),
                body: 3,
                event: 1,
                flags: 512,
                observation: RawHeliacalWords {
                    site: &[],
                    atmosphere: &[],
                    observer: &[40.0],
                },
            },
            false,
            512,
        )
        .unwrap();
        assert_eq!(optical.observer, [40.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
        let pheno = prepare(
            RawHeliacalArguments {
                operation: Operation::Phenomena,
                day: 1.0,
                name: "Sun".into(),
                body: 0,
                event: 1,
                flags: -1,
                observation: RawHeliacalWords {
                    site: &[],
                    atmosphere: &[0.0],
                    observer: &[42.0],
                },
            },
            true,
            512,
        )
        .unwrap();
        assert_eq!(pheno.atmosphere, [1013.25, 15.0, 40.0, 0.0]);
        assert_eq!(pheno.observer, [42.0]);
        assert_eq!(pheno.flags, i32::MAX);
    }

    #[test]
    fn typed_raw_heliacal_preserves_object_and_event_application_errors() {
        assert_eq!(
            validate_raw_event(0).unwrap_err(),
            "Invalid event_type: 0. Use HELIACAL_RISING, HELIACAL_SETTING, EVENING_FIRST, or MORNING_LAST."
        );
        assert_eq!(object(Operation::Phenomena, " Sun ", None), Ok(0));
        assert_eq!(
            object(Operation::Visibility, "Sun", None),
            Err("Sun is not valid for heliacal calculations".into())
        );
        assert!(
            object(Operation::Visibility, "unknown", None)
                .unwrap_err()
                .starts_with("Object 'unknown' not recognized.")
        );
        assert_eq!(
            prepare(
                RawHeliacalArguments {
                    operation: Operation::Visibility,
                    day: 1.0,
                    name: "Moon".into(),
                    body: 1,
                    event: 1,
                    flags: 2,
                    observation: RawHeliacalWords {
                        site: &[],
                        atmosphere: &[],
                        observer: &[]
                    },
                },
                true,
                512,
            )
            .unwrap_err(),
            "morning first (event type 1) does not exist for the Moon"
        );
        assert!(
            prepare(
                RawHeliacalArguments {
                    operation: Operation::Visibility,
                    day: 1.0,
                    name: "Jupiter".into(),
                    body: 5,
                    event: 3,
                    flags: 2,
                    observation: RawHeliacalWords {
                        site: &[],
                        atmosphere: &[],
                        observer: &[]
                    },
                },
                true,
                512,
            )
            .unwrap_err()
            .starts_with("EVENING_FIRST and MORNING_LAST are only valid for inner planets")
        );
        assert_eq!(
            prepare(
                RawHeliacalArguments {
                    operation: Operation::Phenomena,
                    day: 1.0,
                    name: "Node".into(),
                    body: 10,
                    event: 1,
                    flags: 2,
                    observation: RawHeliacalWords {
                        site: &[],
                        atmosphere: &[],
                        observer: &[]
                    },
                },
                true,
                512,
            )
            .unwrap_err(),
            "illegal planet number 10."
        );
    }

    #[test]
    fn typed_heliacal_convenience_preserves_default_values_and_error_category() {
        let request = convenience(
            1.0,
            "Venus".into(),
            1,
            HeliacalConditions {
                site: HeliacalObserver {
                    latitude: 41.9,
                    longitude: 12.5,
                    altitude_m: 0.0,
                },
                atmosphere: Parameters::Defaults,
                viewer: Parameters::Defaults,
            },
        )
        .unwrap();
        assert_eq!(
            request.atmosphere.pressure_mbar,
            crate::sky::heliacal::DEFAULT_ATMO[0]
        );
        assert_eq!(
            request.observer.age_years,
            crate::sky::heliacal::DEFAULT_OBSERVER[0]
        );
        assert_eq!(event_label(request.event), "heliacal_rising");
        let error = convenience(
            1.0,
            " ".into(),
            1,
            HeliacalConditions {
                site: HeliacalObserver {
                    latitude: 41.9,
                    longitude: 12.5,
                    altitude_m: 0.0,
                },
                atmosphere: Parameters::Defaults,
                viewer: Parameters::Defaults,
            },
        )
        .unwrap_err();
        assert!(
            matches!(error,KerykeionError::InvalidConfiguration(ref message) if message=="body_name must be a non-empty planet or fixed-star name.")
        );
    }
}
