//! One typed prenatal lunation search over an explicit position service.
use super::{Subject, SyzygyInfo, SyzygyKind};
use crate::backend::{PositionRequest, PositionService};
use crate::configuration::settings::standard_body_ids;
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::Result;
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::Perspective;

/// Mean synodic month used only to seed the inherited prenatal estimate (days).
const SYNODIC_MONTH_DAYS: f64 = 29.530588853;
/// Half-width of the estimate-centered search interval, in UT days.
const BRACKET_HALF_WIDTH_DAYS: f64 = 3.0;
/// Hard bisection budget; this is not a convergence or completeness guarantee.
const MAX_BISECTION_ITERATIONS: usize = 60;
/// Stop when the remaining time interval is strictly narrower than this many days.
const BRACKET_WIDTH_TOLERANCE_DAYS: f64 = 1e-7;

/// Refine a prenatal lunation using typed Sun/Moon readings in UT days/degrees.
///
/// `longitudes` returns tropical Sun then Moon longitude in degrees at each UT
/// Julian day. The birth elongation selects the preceding new/full phase; a mean
/// synodic rate seeds an interval extending three days either side. Bisection
/// uses the wrapped angular offset and stops at the fixed budget or time-width
/// threshold, then reads both bodies at the final midpoint.
///
/// The inherited algorithm does not verify opposite endpoint signs, prove a
/// root exists in that interval, or test a final angular residual. A returned
/// midpoint is therefore not a convergence certificate for an arbitrary
/// provider. Full-Moon degree selection uses Sun for day/unknown sect and Moon
/// for night. Final zodiac projection subtracts a supplied sidereal `ayanamsa`;
/// the inherited missing-offset policy is zero, not a new lookup or a claim
/// that missing astronomical metadata has been recovered.
///
/// # Errors
/// Any birth, refinement or final longitude read failure propagates unchanged.
/// The optional-place caller decides whether to omit the entire result.
pub(super) fn search(
    birth_jd: f64,
    diurnal: Option<bool>,
    zodiac: ZodiacType,
    ayanamsa: Option<f64>,
    mut longitudes: impl FnMut(f64) -> Result<(f64, f64)>,
) -> Result<SyzygyInfo> {
    let (sun, moon) = longitudes(birth_jd)?;
    let elongation = (moon - sun).rem_euclid(360.0);
    let kind = if elongation < 180.0 {
        SyzygyKind::New
    } else {
        SyzygyKind::Full
    };
    let target = if kind == SyzygyKind::New { 0.0 } else { 180.0 };
    let since = (elongation - target).rem_euclid(360.0);
    let estimate = birth_jd - since / (360.0 / SYNODIC_MONTH_DAYS);
    let (mut low, mut high) = (
        estimate - BRACKET_HALF_WIDTH_DAYS,
        estimate + BRACKET_HALF_WIDTH_DAYS,
    );
    for _ in 0..MAX_BISECTION_ITERATIONS {
        let mid = (low + high) / 2.0;
        let (sun, moon) = longitudes(mid)?;
        let offset = crate::foundation::utilities::wrap_180((moon - sun) - target);
        if offset < 0.0 {
            low = mid
        } else {
            high = mid
        }
        if high - low < BRACKET_WIDTH_TOLERANCE_DAYS {
            break;
        }
    }
    let julian_day = (low + high) / 2.0;
    let (sun, moon) = longitudes(julian_day)?;
    let degree = if kind == SyzygyKind::New
        || crate::foundation::utilities::resolve_sect_is_diurnal(diurnal)
    {
        sun
    } else {
        moon
    };
    Ok(SyzygyInfo {
        degree: super::zodiac_geometry::zodiac_degree(degree, zodiac, ayanamsa),
        kind,
        julian_day,
    })
}
/// Read the subject's optional prenatal place without retaining numerical results.
/// Tropical apparent-geocentric Sun/Moon calls share the subject's UT-day input;
/// a service failure is logged at debug level and omits this optional place.
pub(super) fn prenatal<B: PositionService + ?Sized>(
    backend: &B,
    subject: &Subject,
) -> Option<SyzygyInfo> {
    match search_with_backend(
        backend,
        subject.julian_day,
        subject.is_diurnal,
        subject.zodiac_type,
        subject.ayanamsa_value,
    ) {
        Ok(value) => Some(value),
        Err(error) => {
            log::debug!("Prenatal syzygy skipped (ephemeris unavailable): {error}");
            None
        }
    }
}

pub(super) fn search_with_backend<B: PositionService + ?Sized>(
    backend: &B,
    birth_jd: f64,
    diurnal: Option<bool>,
    zodiac: ZodiacType,
    ayanamsa: Option<f64>,
) -> Result<SyzygyInfo> {
    let read = |jd, point| {
        let request = PositionRequest {
            julian_day: jd,
            body: standard_body_ids()[&point],
            point,
            zodiac: ZodiacType::Tropical,
            sidereal: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        };
        backend
            .ecliptic_longitude_speed(&request)
            .map(|(longitude, _)| longitude)
    };
    search(birth_jd, diurnal, zodiac, ayanamsa, |jd| {
        Ok((
            read(jd, AstrologicalPoint::Sun)?,
            read(jd, AstrologicalPoint::Moon)?,
        ))
    })
}

#[cfg(test)]
mod termination_contracts {
    use super::*;
    use crate::analysis::dominants::prenatal_syzygy_from_fields;
    use crate::backend::{EclipticPosition, EngineId};
    use std::cell::RefCell;

    #[test]
    fn backend_search_reads_speed_enabled_tropical_pairs_in_order() {
        struct Probe {
            requests: RefCell<Vec<PositionRequest>>,
        }

        impl PositionService for Probe {
            fn engine(&self) -> EngineId {
                EngineId::Swiss
            }

            fn position(&self, _: &PositionRequest) -> Result<EclipticPosition> {
                panic!("prenatal syzygy needs no complete position")
            }

            fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
                self.requests.borrow_mut().push(request.clone());
                Ok(if request.point == AstrologicalPoint::Sun {
                    (100.0, 1.0)
                } else {
                    (110.0, 13.0)
                })
            }
        }

        let backend = Probe {
            requests: RefCell::new(Vec::new()),
        };
        let birth = 2_451_545.0;
        let result =
            search_with_backend(&backend, birth, None, ZodiacType::Sidereal, Some(24.0)).unwrap();
        let requests = backend.requests.into_inner();
        assert_eq!(result.degree.to_bits(), 76.0_f64.to_bits());
        assert_eq!(result.kind, SyzygyKind::New);
        assert_eq!(requests.first().unwrap().julian_day, birth);
        assert_eq!(requests.last().unwrap().julian_day, result.julian_day);
        assert!(requests.len() >= 6 && requests.len() <= 124);
        let (pairs, remainder) = requests.as_chunks::<2>();
        for pair in pairs {
            assert_eq!(pair[0].julian_day.to_bits(), pair[1].julian_day.to_bits());
            for (request, point) in pair
                .iter()
                .zip([AstrologicalPoint::Sun, AstrologicalPoint::Moon])
            {
                assert_eq!(request.point, point);
                assert_eq!(request.body, standard_body_ids()[&point]);
                assert_eq!(request.zodiac, ZodiacType::Tropical);
                assert_eq!(request.perspective, Perspective::ApparentGeocentric);
                assert!(request.observer.is_none() && request.sidereal.is_none());
            }
        }
        assert!(remainder.is_empty());
    }

    #[test]
    fn constant_phase_returns_a_bounded_midpoint_without_claiming_a_root() {
        let birth = 2_451_545.0;
        let mut reads = Vec::new();
        let result = search(birth, Some(true), ZodiacType::Tropical, None, |day| {
            reads.push(day);
            // A deliberately nonconverging provider: phase is always ten degrees.
            Ok((100.0, 110.0))
        })
        .unwrap();
        let estimate = birth - 10.0 / (360.0 / SYNODIC_MONTH_DAYS);
        assert!(result.julian_day >= estimate - BRACKET_HALF_WIDTH_DAYS);
        assert!(result.julian_day <= estimate + BRACKET_HALF_WIDTH_DAYS);
        assert_eq!(result.kind, SyzygyKind::New);
        assert_eq!(result.degree, 100.0);
        assert_eq!(reads.first(), Some(&birth));
        assert_eq!(reads.last(), Some(&result.julian_day));
        assert!(reads.len() > 2 && reads.len() <= MAX_BISECTION_ITERATIONS + 2);
    }

    #[test]
    fn missing_sidereal_offset_preserves_the_existing_zero_projection() {
        let read = |_| Ok((100.0, 110.0));
        let missing = search(2_451_545.0, None, ZodiacType::Sidereal, None, read).unwrap();
        let supplied = search(2_451_545.0, None, ZodiacType::Sidereal, Some(20.0), read).unwrap();
        assert_eq!(missing.degree, 100.0);
        assert_eq!(supplied.degree, 80.0);
    }

    #[test]
    fn provider_failure_stops_before_later_refinement_or_final_reads() {
        for failing_read in [1, 2] {
            let mut reads = 0;
            let expected = crate::KerykeionError::BackendFailure("synthetic phase read".into());
            let result =
                prenatal_syzygy_from_fields(2_451_545.0, None, ZodiacType::Tropical, None, |_| {
                    reads += 1;
                    if reads == failing_read {
                        Err(expected.clone())
                    } else {
                        Ok((100.0, 110.0))
                    }
                });
            assert_eq!(result.unwrap_err(), expected);
            assert_eq!(reads, failing_read);
        }
    }
}
