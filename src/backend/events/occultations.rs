//! Typed public lunar-occultation requests over the selected native services.
//!
//! Inputs are UT Julian days, east/north degree sites and metre altitude. The
//! selected backend supplies every contact, geography and circumstance word;
//! this module owns only target, direction and event-filter application rules.

use crate::{KerykeionError, Result};

/// An admitted numeric body or an unchanged public fixed-star query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// Numeric native body; zero accompanies an explicit stellar query.
    pub body: i32,
    /// Public stellar query, including its original spelling.
    pub star: Option<String>,
}
impl Target {
    /// Public target text for application errors, without a catalog lookup.
    pub fn display(&self) -> String {
        self.star.clone().unwrap_or_else(|| self.body.to_string())
    }

    /// Apply only the existing explicit experimental target admission.
    /// Other providers validate the original target.
    pub fn admit(&mut self, swiss: bool) -> std::result::Result<(), &'static str> {
        if !swiss && self.star.is_none() {
            if self.body == 1 {
                return Err("lunar occultation of the Moon itself is undefined (body 1).");
            }
            if self.body < 0 {
                self.body = 0;
            }
        }
        Ok(())
    }

    /// Resolve the existing immutable numbered-star catalog for local/where
    /// experimental calls. Global search retains its numeric target unchanged.
    pub fn map_catalog(&mut self, names: &[(i32, String)]) {
        if self.star.is_none() {
            self.star = names
                .iter()
                .find(|(body, _)| *body == self.body)
                .map(|(_, name)| name.clone());
            if self.star.is_some() {
                self.body = 0;
            }
        }
    }
}

/// Public search direction converted at the native boundary.
#[derive(Clone, Debug)]
pub enum Direction {
    /// Bit zero selects backward search, bit 32768 a single conjunction.
    Bits(i64),
    /// Existing explicit experimental direction vocabulary.
    Word(String),
}

/// The two independent native occultation-search controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Search {
    /// Search earlier UT instants.
    pub backward: bool,
    /// Return the next conjunction even when it is not an occultation.
    pub one_try: bool,
}

/// Decode declared direction words or integer bits without host arithmetic.
/// Numeric-only providers accept integer flags.
pub fn direction(value: &Direction, swiss: bool) -> Result<Search> {
    let bits = match value {
        Direction::Bits(bits) => *bits,
        Direction::Word(word) if !swiss => {
            let backwards = crate::backend::events::crossings::direction_word(word)
                .map_err(KerykeionError::InvalidType)?;
            i64::from(backwards)
        }
        Direction::Word(_) => {
            return Err(KerykeionError::InvalidType(
                "backwards must be an integer on the Swiss backend".into(),
            ));
        }
    };
    Ok(Search {
        backward: bits & 1 != 0,
        one_try: bits & 32768 != 0,
    })
}

/// Return the complete calculation word for either engine.
///
/// Retained for callers of the original flag selector. New requests can pass
/// `value` directly: only the producer knows which bits apply to each target.
pub const fn flags(value: i32, _swiss: bool) -> i32 {
    value
}

/// Validate and expand the existing experimental global event mask.
/// Other providers receive the original filter unchanged.
pub fn filter(value: i32, target: &Target, swiss: bool) -> std::result::Result<i32, String> {
    if swiss {
        return Ok(value);
    }
    let mut wanted = value;
    if wanted == 17 {
        return Err("central partial eclipses do not exist".into());
    }
    let solar = target.star.is_none() && target.body == 0;
    if !solar {
        if wanted & !3 == 8 || wanted == 32 {
            return Err(format!(
                "annular occultations do not exist for object {}",
                target.display()
            ));
        }
        if wanted & 40 != 0 {
            wanted &= !40;
        }
    }
    if wanted == 0 {
        wanted = 23;
        if solar {
            wanted |= 40;
        }
    }
    if wanted & 44 != 0 {
        wanted |= 3;
    }
    if wanted & 16 != 0 {
        wanted |= 2;
    }
    Ok(wanted)
}

/// One admitted raw request; no chart configuration replaces these operands.
#[derive(Clone, Debug)]
pub enum Request {
    /// Global contacts with raw type filter and independent search controls.
    Global {
        /// Search seed in UT Julian days.
        day: f64,
        /// Numeric planet or original fixed-star query occulted by the Moon.
        target: Target,
        /// Requested native ephemeris and calculation bit mask.
        flags: i32,
        /// Native occultation-type and centrality filter.
        filter: i32,
        /// Independent backward-direction and single-conjunction controls.
        search: Search,
    },
    /// Local contacts at longitude-east, latitude-north degrees/metre height.
    Local {
        /// Search seed in UT Julian days.
        day: f64,
        /// Numeric planet or original fixed-star query occulted by the Moon.
        target: Target,
        /// Observer longitude east and latitude north in degrees, height in metres.
        site: [f64; 3],
        /// Requested native ephemeris and calculation bit mask.
        flags: i32,
        /// Independent backward-direction and single-conjunction controls.
        search: Search,
    },
    /// Complete geography and circumstances at one fixed UT instant.
    Where {
        /// Instant to evaluate in UT Julian days, without a new event search.
        day: f64,
        /// Numeric planet or original fixed-star query occulted by the Moon.
        target: Target,
        /// Requested native ephemeris and calculation bit mask.
        flags: i32,
    },
}

/// Full native output buffers. Absent contacts and continuation status remain
/// native values; no event, coordinate, source or phase is inferred here.
#[derive(Debug)]
pub enum Response {
    /// Actual status/type and ten UT days.
    Global {
        /// Actual native occultation-type, centrality or continuation status.
        kind: i32,
        /// Maximum and contacts in native order, UT Julian days; absent slots stay zero.
        times: [f64; 10],
    },
    /// Actual visibility/type, ten UT days and twenty circumstance words.
    Local {
        /// Actual native occultation-type and local-visibility bit mask.
        kind: i32,
        /// Maximum and local contacts in native order, UT Julian days; absent slots stay zero.
        times: [f64; 10],
        /// Native angular circumstances in degrees, shadow diameter in kilometres
        /// and dimensionless magnitudes/obscuration, in operation-defined order.
        attributes: [f64; 20],
    },
    /// Actual type, ten geography and twenty circumstance words.
    Where {
        /// Actual native occultation-type and centrality bit mask.
        kind: i32,
        /// Central longitude/latitude in degrees, followed by native limit slots.
        /// Unimplemented native limit slots are preserved without reconstruction.
        geography: [f64; 10],
        /// Native angular circumstances in degrees, shadow diameter in kilometres
        /// and dimensionless magnitudes/obscuration, in operation-defined order.
        attributes: [f64; 20],
    },
}

/// Preserve the native global calculation-error envelope.
/// Only the actual operation and complete structured suffix are projected;
/// unrelated errors keep their original classification and cause.
pub fn global_diagnostic(error: &KerykeionError) -> Option<String> {
    let KerykeionError::BackendFailure(detail) = error else {
        return None;
    };
    let message = detail.strip_prefix("native error: ").unwrap_or(detail);
    if !message.starts_with("lun_occult_when_glob: ") {
        return None;
    }
    let (message, context) = message.rsplit_once(" (jd_start=")?;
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
    fn typed_occult_controls_keep_both_independent_search_bits() {
        for (bits, backward, one_try) in [
            (0, false, false),
            (1, true, false),
            (32768, false, true),
            (32769, true, true),
            (-1, true, true),
        ] {
            assert_eq!(
                direction(&Direction::Bits(bits), true).unwrap(),
                Search { backward, one_try }
            );
        }
        assert_eq!(
            direction(&Direction::Word(" Backwards ".into()), false).unwrap(),
            Search {
                backward: true,
                one_try: false
            }
        );
        assert!(direction(&Direction::Word("backward".into()), true).is_err());
        assert!(direction(&Direction::Word("invalid".into()), false).is_err());
    }

    #[test]
    fn typed_occult_admission_preserves_swiss_target_and_filter() {
        let mut moon = Target {
            body: 1,
            star: None,
        };
        assert!(moon.admit(true).is_ok());
        assert!(moon.admit(false).is_err());
        let mut negative = Target {
            body: -1,
            star: None,
        };
        negative.admit(true).unwrap();
        assert_eq!(negative.body, -1);
        negative.admit(false).unwrap();
        assert_eq!(negative.body, 0);
        let planet = Target {
            body: 3,
            star: None,
        };
        let sun = Target {
            body: 0,
            star: None,
        };
        assert_eq!(filter(17, &planet, true), Ok(17));
        assert!(filter(17, &planet, false).is_err());
        assert!(filter(8, &planet, false).is_err());
        assert_eq!(filter(0, &sun, false), Ok(63));
        assert_eq!(filter(0, &planet, false), Ok(23));
        for value in [0, 1, 2, 4, 32770, 65538, 100_002] {
            assert_eq!(flags(value, true), value);
            assert_eq!(flags(value, false), value);
        }
    }

    #[test]
    fn typed_occult_catalog_mapping_uses_actual_immutable_metadata() {
        let mut target = Target {
            body: 1000001,
            star: None,
        };
        target.map_catalog(&[(1000001, "Synthetic".into())]);
        assert_eq!(target.star.as_deref(), Some("Synthetic"));
        target.map_catalog(&[(1000001, "Other".into())]);
        assert_eq!(target.star.as_deref(), Some("Synthetic"));
        let mut absent = Target {
            body: 3,
            star: None,
        };
        absent.map_catalog(&[(1000001, "Synthetic".into())]);
        assert_eq!(absent.star, None);
    }

    #[test]
    fn typed_occult_global_error_retains_nominal_operation_boundary() {
        let detail = "native error: lun_occult_when_glob: synthetic rejection (jd_start=1, flags=2, eclipse_type=0, backward=false)";
        assert_eq!(
            global_diagnostic(&KerykeionError::BackendFailure(detail.into())),
            Some("swisseph.lun_occult_when_glob: synthetic rejection".into())
        );
        assert_eq!(
            global_diagnostic(&KerykeionError::InvalidType(detail.into())),
            None
        );
        assert_eq!(
            global_diagnostic(&KerykeionError::BackendFailure("other native error".into())),
            None
        );
    }
}
