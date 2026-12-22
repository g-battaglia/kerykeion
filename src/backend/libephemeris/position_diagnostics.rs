//! Preserve native body and coverage diagnostics for individual position requests.

use std::cell::RefCell;
use std::error::Error;

use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::points::AstrologicalPoint;
use libephemeris_core::errors::Error as LebError;

use crate::backend::libephemeris::{LibEphemerisBackend, map_leb_error, mapping::native_cause};

/// A body rejected by the selected position service, not a coverage error.
#[derive(Debug)]
pub enum PositionBodyError {
    /// A known satellite needs an unavailable JPL source.
    SourceUnavailable {
        /// The producer's explanation and configuration advice.
        message: String,
        /// Original failure for callers using Core diagnostics.
        cause: KerykeionError,
    },
    /// The producer could not resolve the target or the planet-centric origin.
    Unknown {
        /// Identifier rejected by the producer, not necessarily the requested target.
        body_id: i32,
        /// The producer distinguishes an absent LEB channel from an unknown ID.
        message: String,
        /// Original failure for callers using Core diagnostics.
        cause: KerykeionError,
    },
}

impl PositionBodyError {
    /// Select only primary position verdicts and retain the original operation and day.
    pub(super) fn from_error<E: Error + 'static>(
        operation: &'static str,
        day: f64,
        error: &E,
    ) -> Option<Self> {
        let native = native_cause(error)?;
        let primary = native.primary_error();
        let cause = || super::mapping::map_native_error(operation, day, native);
        match primary {
            LebError::ConfigurationMissing {
                missing_config: "jpl_source_access",
                ..
            } => Some(Self::SourceUnavailable {
                message: primary.to_string(),
                cause: cause(),
            }),
            LebError::LebBodyNotFound { body_id } | LebError::UnknownBody { body_id } => {
                Some(Self::Unknown {
                    body_id: *body_id,
                    message: primary.to_string(),
                    cause: cause(),
                })
            }
            _ => None,
        }
    }

    /// Recover the initial Core category and operation-specific message.
    pub fn into_domain(self) -> KerykeionError {
        match self {
            Self::Unknown { cause, .. } | Self::SourceUnavailable { cause, .. } => cause,
        }
    }
}

/// A position, stellar observation or solar clock read outside the ephemeris window.
///
/// The SDK can request a neighbouring instant during a calculation. Its
/// diagnostic day, not necessarily the caller's day, belongs in the public error.
#[derive(Debug)]
pub struct EphemerisRange {
    /// Julian day rejected by the producer, in the reported time scale.
    pub requested_jd: f64,
    /// First Julian day covered by the producer.
    pub start_jd: f64,
    /// Last Julian day covered by the producer.
    pub end_jd: f64,
    /// Identifier of the unavailable body, if the producer supplied one.
    pub body_id: Option<i32>,
    /// Original native exception, including any underlying data error.
    native: LebError,
    /// Adapter operation used in the Core diagnostic.
    operation: &'static str,
    /// Caller-supplied Julian day, retained for the Core diagnostic.
    day: f64,
}

impl EphemerisRange {
    /// Recognize only a primary range verdict, never a failed fallback leg.
    pub(super) fn from_error(
        operation: &'static str,
        day: f64,
        error: &(dyn Error + 'static),
    ) -> Option<Box<Self>> {
        let native = native_cause(error)?;
        let LebError::EphemerisRange {
            requested_jd,
            start_jd,
            end_jd,
            body,
        } = native.primary_error()
        else {
            return None;
        };
        Some(Box::new(Self {
            requested_jd: *requested_jd,
            start_jd: *start_jd,
            end_jd: *end_jd,
            body_id: *body,
            native: native.clone(),
            operation,
            day,
        }))
    }

    /// Preserve the stored channel and sample reported by a fixed-star read.
    ///
    /// Unlike position calls, the stellar service can return a bare LEB range
    /// verdict. Never promote a secondary data failure or infer the channel
    /// from the star being observed.
    pub(super) fn from_star_error(
        operation: &'static str,
        day: f64,
        error: &(dyn Error + 'static),
    ) -> Option<Box<Self>> {
        let native = native_cause(error)?;
        match native.primary_error() {
            LebError::LebOutOfRange {
                body_id,
                jd,
                start,
                end,
            } => Some(Box::new(Self {
                requested_jd: *jd,
                start_jd: *start,
                end_jd: *end,
                body_id: Some(*body_id),
                native: native.clone(),
                operation,
                day,
            })),
            LebError::EphemerisRange { .. } => Self::from_error(operation, day, native),
            _ => None,
        }
    }

    /// Recover the original operation, input day and backend failure for Core callers.
    pub fn into_domain(self) -> KerykeionError {
        map_leb_error(self.operation, self.day, self.native)
    }
}

/// Report the SDK's public message without adapter prefixes or debug text.
impl std::fmt::Display for EphemerisRange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self.native.primary_error(), f)
    }
}

/// Keep the native error chain accessible independently of the displayed message.
impl Error for EphemerisRange {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.native)
    }
}

/// A required luminary failure observed during a subject calculation.
struct PositionRange {
    point: AstrologicalPoint,
    julian_day: u64,
    message: String,
}

struct Capture {
    backend: *const LibEphemerisBackend,
    ranges: Vec<PositionRange>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Capture>> = const { RefCell::new(None) };
}

struct RestoreCapture(Option<Capture>);

impl Drop for RestoreCapture {
    fn drop(&mut self) {
        ACTIVE.with(|active| active.replace(self.0.take()));
    }
}

impl LibEphemerisBackend {
    /// Return the public SDK range diagnostic for a failed required luminary.
    ///
    /// Run `cast` synchronously on the calling thread. Return its result
    /// unchanged. The optional text comes from an actual SDK range error for
    /// the same backend, point and binary64 UT Julian day as the required
    /// Sun or Moon failure. Other failures and successful casts return no
    /// text. The capture observes the complete-position `Session::calc_ut`
    /// path. Separate Auto, Horizons and planetocentric routes keep their
    /// original errors. Nested captures restore the enclosing scope on
    /// return or unwind.
    ///
    /// Use one capture per cast. If several matching errors occur in the
    /// closure, the first one supplies the returned text.
    pub fn capture_required_position_range<T>(
        &self,
        cast: impl FnOnce() -> Result<T>,
    ) -> (Result<T>, Option<String>) {
        let capture = Capture {
            backend: std::ptr::from_ref(self),
            ranges: Vec::new(),
        };
        let _restore = RestoreCapture(ACTIVE.with(|active| active.replace(Some(capture))));
        let result = cast();
        let capture = ACTIVE.with(|active| active.take());
        let message = match (&result, capture) {
            (
                Err(KerykeionError::RequiredCalculationFailed {
                    point, julian_day, ..
                }),
                Some(capture),
            ) => capture
                .ranges
                .into_iter()
                .find(|range| {
                    range.point.as_str() == point && range.julian_day == julian_day.to_bits()
                })
                .map(|range| range.message),
            _ => None,
        };
        (result, message)
    }
}

pub(super) fn observe_position_range(
    backend: &LibEphemerisBackend,
    point: AstrologicalPoint,
    julian_day: f64,
    error: &(dyn Error + 'static),
) {
    if !matches!(point, AstrologicalPoint::Sun | AstrologicalPoint::Moon) {
        return;
    }
    ACTIVE.with_borrow_mut(|active| {
        let Some(capture) = active.as_mut() else {
            return;
        };
        if !std::ptr::eq(capture.backend, backend) {
            return;
        }
        if let Some(range @ LebError::EphemerisRange { .. }) =
            native_cause(error).map(LebError::primary_error)
        {
            capture.ranges.push(PositionRange {
                point,
                julian_day: julian_day.to_bits(),
                message: range.to_string(),
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Body diagnostics follow the primary verdict, but Core retains the full error chain.
    #[test]
    fn body_errors_do_not_promote_a_secondary_failure() {
        let day = 2_451_545.0;
        let body = LebError::UnknownBody { body_id: 9501 };
        let observer = LebError::ConfigurationMissing {
            missing_config: "observer_location",
            suggestion: "set an observer",
        };
        let wrapped = body.clone().with_cause(observer.clone());
        let projected = PositionBodyError::from_error("test position", day, &wrapped).unwrap();
        assert!(matches!(
            &projected,
            PositionBodyError::Unknown { body_id: 9501, message, .. } if message == &body.to_string()
        ));
        assert_eq!(
            projected.into_domain(),
            map_leb_error("test position", day, wrapped)
        );
        let other = observer.with_cause(body);
        assert!(PositionBodyError::from_error("test position", day, &other).is_none());
    }

    /// Only stellar serving promotes a primary stored range to a public sample.
    #[test]
    fn star_range_preserves_the_channel_and_rejects_secondary_causes() {
        let day = 2_396_756.5;
        let sample = LebError::LebOutOfRange {
            body_id: 14,
            jd: day + 0.125,
            start: day + 1.0,
            end: 2_506_332.5,
        };
        assert!(EphemerisRange::from_error("position", day, &sample).is_none());
        let range = EphemerisRange::from_star_error("star", day, &sample).unwrap();
        assert_eq!(range.requested_jd, day + 0.125);
        assert_eq!(range.body_id, Some(14));
        assert_eq!(range.to_string(), sample.to_string());
        assert_eq!(
            range.into_domain(),
            map_leb_error("star", day, sample.clone())
        );
        let other = LebError::UnknownBody { body_id: 9999 }.with_cause(sample);
        assert!(EphemerisRange::from_star_error("star", day, &other).is_none());
    }

    /// An internal sampling instant must not replace the caller's day in Core.
    #[test]
    fn raw_range_preserves_both_days_and_does_not_classify_other_failures() {
        let day = 2_396_757.5;
        let error = LebError::EphemerisRange {
            requested_jd: day - 0.125,
            start_jd: day,
            end_jd: 2_506_332.5,
            body: None,
        };
        let range = EphemerisRange::from_error("test position", day, &error).unwrap();
        assert_eq!(range.requested_jd, day - 0.125);
        assert_eq!(range.body_id, None);
        assert_eq!(range.to_string(), error.to_string());
        assert_eq!(
            range.source().unwrap().downcast_ref::<LebError>(),
            Some(&error)
        );
        assert_eq!(
            range.into_domain(),
            map_leb_error("test position", day, error)
        );
        let invalid = LebError::NonFiniteArgument { value: f64::NAN };
        assert!(EphemerisRange::from_error("test position", day, &invalid).is_none());
    }

    #[test]
    fn range_capture_preserves_the_cast_error_and_restores_nested_scopes() {
        let new_backend = || {
            let sources = libephemeris_core::config::ConfigurationSources::load(
                Default::default(),
                None,
                None,
            );
            LibEphemerisBackend::with_native_sources(sources, "leb").unwrap()
        };
        let backend = new_backend();
        let other = new_backend();
        let jd = 1_721_116.806_25;
        let range = LebError::EphemerisRange {
            requested_jd: jd,
            start_jd: 2_396_757.5,
            end_jd: 2_506_332.5,
            body: Some(0),
        };
        let unrelated = LebError::EphemerisRange {
            requested_jd: jd,
            start_jd: 2_400_000.0,
            end_jd: 2_500_000.0,
            body: Some(0),
        };
        let required = KerykeionError::RequiredCalculationFailed {
            point: "Sun".into(),
            julian_day: jd,
            detail: "original backend diagnostic".into(),
        };
        let (result, message) = backend.capture_required_position_range::<()>(|| {
            observe_position_range(&other, AstrologicalPoint::Sun, jd, &unrelated);
            observe_position_range(&backend, AstrologicalPoint::Moon, jd, &unrelated);
            observe_position_range(&backend, AstrologicalPoint::Sun, jd + 1.0, &unrelated);
            observe_position_range(&backend, AstrologicalPoint::Sun, jd, &range);
            let (_, message) = backend.capture_required_position_range::<()>(|| {
                observe_position_range(&backend, AstrologicalPoint::Sun, jd, &unrelated);
                Err(required.clone())
            });
            assert_eq!(message.as_deref(), Some(unrelated.to_string().as_str()));
            let unwind = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = backend.capture_required_position_range::<()>(|| {
                    observe_position_range(&backend, AstrologicalPoint::Sun, jd, &unrelated);
                    panic!("cast unwind");
                });
            }));
            assert!(unwind.is_err());
            Err(required.clone())
        });
        assert_eq!(result, Err(required));
        assert_eq!(message.as_deref(), Some(range.to_string().as_str()));
        assert!(ACTIVE.with(|active| active.borrow().is_none()));
    }
}
