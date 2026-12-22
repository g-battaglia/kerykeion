//! Typed raw solar/lunar eclipse requests and public buffer projection.
//!
//! The selected backend supplies every event, time and circumstance. This
//! module owns only declared input admission, mask/direction policy and the
//! existing public result layout. It calculates no eclipse geometry.

use crate::{KerykeionError, Result};

/// Eclipse family, independent of the selected ephemeris engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    /// Solar eclipse of the Sun by the Moon.
    Solar,
    /// Lunar eclipse of the Moon by the Earth's shadow.
    Lunar,
}

/// Public direction input converted once before a native request.
#[derive(Clone, Debug)]
pub enum Direction {
    /// Zero searches forward; any nonzero integer searches backward.
    Integer(i64),
    /// Text direction accepted only by the explicit experimental backend.
    Word(String),
}

/// One raw UT request, with degrees/metres for the explicit observer.
#[derive(Clone, Copy, Debug)]
pub enum Request {
    /// Global contacts; `eclipse_type` is the requested native event mask.
    Global {
        /// Select the solar or lunar global-contact operation.
        body: Body,
        /// Search seed in UT Julian days.
        day: f64,
        /// Requested native ephemeris and calculation bit mask.
        flags: i32,
        /// Native eclipse-type filter; zero leaves type selection unrestricted.
        eclipse_type: i32,
        /// Search earlier events when true, later events when false.
        backwards: bool,
    },
    /// Visible contacts at east longitude/north latitude/metre altitude.
    Local {
        /// Select the solar or lunar local-contact operation.
        body: Body,
        /// Search seed in UT Julian days.
        day: f64,
        /// Observer longitude east and latitude north in degrees, height in metres.
        site: (f64, f64, f64),
        /// Requested native ephemeris and calculation bit mask.
        flags: i32,
        /// Search earlier events when true, later events when false.
        backwards: bool,
    },
    /// Solar geographic and circumstance arrays at one fixed UT instant.
    Where {
        /// Instant to evaluate in UT Julian days, without a new event search.
        day: f64,
        /// Requested native ephemeris and calculation bit mask.
        flags: i32,
    },
    /// Solar/lunar circumstances at one instant and explicit observer.
    How {
        /// Select the solar or lunar circumstance operation.
        body: Body,
        /// Instant to evaluate in UT Julian days, without a new event search.
        day: f64,
        /// Observer longitude east and latitude north in degrees, height in metres.
        site: (f64, f64, f64),
        /// Requested native ephemeris and calculation bit mask.
        flags: i32,
    },
}

/// Complete native buffers, without an inferred event or source label.
#[derive(Debug)]
pub enum Response {
    /// Type mask and ten UT contact times; absent contacts remain zero.
    Global {
        /// Actual native eclipse-type and centrality bit mask.
        kind: i32,
        /// Maximum followed by native contact slots in UT Julian days; absent slots are zero.
        times: [f64; 10],
    },
    /// Type/visibility, ten UT times and twenty circumstances.
    Local {
        /// Actual native eclipse-type and local-visibility bit mask.
        kind: i32,
        /// Maximum and local contacts in native order, UT Julian days; absent slots are zero.
        times: [f64; 10],
        /// Native magnitudes, angular circumstances in degrees and Saros identifiers.
        /// Solar slots also include the core-shadow diameter in kilometres.
        attributes: [f64; 20],
    },
    /// Type, ten geographic words and twenty circumstances.
    Where {
        /// Actual native eclipse-type and centrality bit mask.
        kind: i32,
        /// Central longitude/latitude in degrees, followed by native limit slots.
        /// Unimplemented native limit slots are preserved without reconstruction.
        geography: [f64; 10],
        /// Magnitudes, angular circumstances in degrees, shadow diameter in kilometres
        /// and Saros identifiers, all in the solar operation's native order.
        attributes: [f64; 20],
    },
    /// Type/visibility and twenty circumstances.
    How {
        /// Actual native eclipse-type and local-visibility bit mask.
        kind: i32,
        /// Native magnitudes, angular circumstances in degrees and Saros identifiers.
        /// Solar slots also include the core-shadow diameter in kilometres.
        attributes: [f64; 20],
    },
}

impl Request {
    /// Public native operation name for its existing diagnostic boundary.
    pub const fn operation(self) -> &'static str {
        match self {
            Self::Global {
                body: Body::Solar, ..
            } => "sol_eclipse_when_glob",
            Self::Global {
                body: Body::Lunar, ..
            } => "lun_eclipse_when",
            Self::Local {
                body: Body::Solar, ..
            } => "sol_eclipse_when_loc",
            Self::Local {
                body: Body::Lunar, ..
            } => "lun_eclipse_when_loc",
            Self::Where { .. } => "sol_eclipse_where",
            Self::How {
                body: Body::Solar, ..
            } => "sol_eclipse_how",
            Self::How {
                body: Body::Lunar, ..
            } => "lun_eclipse_how",
        }
    }
}

/// Decode the bool, integer or text direction. Numeric-only providers reject text.
/// No search or native owner is acquired by this helper.
pub fn direction(value: &Direction, swiss: bool) -> Result<bool> {
    match value {
        Direction::Integer(value) => Ok(*value != 0),
        Direction::Word(_) if swiss => Err(KerykeionError::InvalidType(
            "backwards must be an integer on the Swiss backend".into(),
        )),
        Direction::Word(value) => crate::backend::events::crossings::direction_word(value)
            .map_err(KerykeionError::InvalidType),
    }
}

/// Preserve the explicit experimental facade's existing calculation masks.
pub const fn flags(flags: i32, swiss: bool, geography: bool) -> i32 {
    if swiss {
        flags
    } else if geography {
        flags & 7
    } else {
        flags & !32768
    }
}

/// Validate the eclipse mask. Providers with native validation receive the
/// requested mask unchanged and report errors through the facade.
pub fn eclipse_type(body: Body, mask: i32, swiss: bool) -> std::result::Result<i32, &'static str> {
    if swiss {
        return Ok(mask);
    }
    if body == Body::Solar {
        return match mask & 63 {
            17 => Err("central partial eclipses do not exist"),
            34 => Err("non-central hybrid (annular-total) eclipses do not exist"),
            _ => Ok(mask),
        };
    }
    let mut wanted = mask & !3;
    if wanted & 40 != 0 {
        wanted &= !40;
        if wanted == 0 {
            return Err("annular lunar eclipses don't exist");
        }
    }
    wanted &= 84;
    Ok(if wanted == 0 { 84 } else { wanted })
}

/// Admit an explicit east/north/metre site. Short sites retain the application
/// diagnostic and never reach acquisition. Extra supplied words are not used.
pub fn site(values: &[f64], solar_local: bool) -> Result<(f64, f64, f64)> {
    if values.len() < 3 {
        return Err(KerykeionError::value_error(if solar_local {
            "geopos must be a sequence of [longitude, latitude, altitude]"
        } else {
            "geopos must have at least 3 elements: [lon, lat, alt]"
        }));
    }
    Ok((values[0], values[1], values[2]))
}

/// Project the existing compatibility wrapper after acquisition. The backend retains
/// all twenty native words; this public lunar-local view repeats the actual
/// Saros member in its nine trailing wrapper slots. No other word changes.
pub fn project(request: &Request, mut response: Response, swiss: bool) -> Response {
    if swiss
        && matches!(
            request,
            Request::Local {
                body: Body::Lunar,
                ..
            }
        )
        && let Response::Local { attributes, .. } = &mut response
    {
        let member = attributes[10];
        attributes[11..].fill(member);
    }
    response
}

/// Recognize only the typed native global-search diagnostic. Unknown backend
/// failures retain their original error. This never classifies arbitrary
/// exception text or invents an error category or scientific result.
pub fn global_diagnostic(request: &Request, error: &KerykeionError) -> Option<String> {
    if !matches!(request, Request::Global { .. }) {
        return None;
    }
    let KerykeionError::BackendFailure(detail) = error else {
        return None;
    };
    let detail = detail.strip_prefix("native error: ")?;
    if !detail.starts_with(&format!("{}: ", request.operation())) {
        return None;
    }
    let (message, context) = detail.rsplit_once(" (jd_start=")?;
    if !context.ends_with(')')
        || !context.contains(", flags=")
        || !context.contains(", eclipse_type=")
        || !context.contains(", backward=")
    {
        return None;
    }
    Some(format!("swisseph.{message}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_eclipse_masks_keep_swiss_bits_and_explicit_experimental_policy() {
        for flags in [0, 1, 2, 4, 32770, 65538] {
            assert_eq!(super::flags(flags, true, false), flags);
        }
        assert_eq!(flags(32770, false, false), 2);
        assert_eq!(flags(65538, false, true), 2);
        assert_eq!(eclipse_type(Body::Solar, 17, true), Ok(17));
        assert!(eclipse_type(Body::Solar, 17, false).is_err());
        assert!(eclipse_type(Body::Lunar, 8, false).is_err());
        assert_eq!(eclipse_type(Body::Lunar, 0, false), Ok(84));
        assert_eq!(eclipse_type(Body::Lunar, 19, false), Ok(16));
    }

    #[test]
    fn typed_lunar_local_projection_changes_only_the_public_reserved_tail() {
        let request = Request::Local {
            body: Body::Lunar,
            day: 1.0,
            site: (0.0, 0.0, 0.0),
            flags: 2,
            backwards: false,
        };
        // Deliberately synthetic transport words, not astronomical references.
        let times = std::array::from_fn(|index| index as f64);
        let attributes = std::array::from_fn(|index| 100.0 + index as f64);
        for swiss in [false, true] {
            let Response::Local {
                kind,
                times: actual_times,
                attributes: actual,
            } = project(
                &request,
                Response::Local {
                    kind: 7,
                    times,
                    attributes,
                },
                swiss,
            )
            else {
                panic!("local response");
            };
            assert_eq!(kind, 7);
            assert_eq!(actual_times, times);
            assert_eq!(actual[..11], attributes[..11]);
            if swiss {
                assert!(actual[11..].iter().all(|word| *word == attributes[10]));
            } else {
                assert_eq!(actual, attributes);
            }
        }
    }

    #[test]
    fn typed_global_diagnostic_requires_the_nominal_error_and_operation() {
        let request = Request::Global {
            body: Body::Solar,
            day: 1.0,
            flags: 2,
            eclipse_type: 0,
            backwards: false,
        };
        let message = "native error: sol_eclipse_when_glob: synthetic unavailable (jd_start=1, flags=2, eclipse_type=0, backward=false)";
        assert_eq!(
            global_diagnostic(&request, &KerykeionError::BackendFailure(message.into())),
            Some("swisseph.sol_eclipse_when_glob: synthetic unavailable".into())
        );
        assert_eq!(
            global_diagnostic(&request, &KerykeionError::InvalidType(message.into())),
            None
        );
        let other = Request::Global {
            body: Body::Lunar,
            day: 1.0,
            flags: 2,
            eclipse_type: 0,
            backwards: false,
        };
        assert_eq!(
            global_diagnostic(&other, &KerykeionError::BackendFailure(message.into())),
            None
        );
    }
}
