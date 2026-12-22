//! Typed admission, position requests and callback order for sign ingresses.

use kerykeion_core::backend::{EclipticPosition, EngineId, PositionRequest, PositionService};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{Perspective, SiderealMode};
use kerykeion_core::sky::ingresses::{
    BackendLongitudes, INGRESS_PLANETS, IngressAdmissionError, IngressBody, IngressEphemeris,
    IngressSample, MOON, SeasonMarker, ZodiacConfig, bisect_ingress, emit_segment,
    longitude_callback_failure, prepare_search, scan_edges,
};
use kerykeion_core::{KerykeionError, Result};
use std::cell::RefCell;

#[test]
fn admitted_configuration_reaches_one_position_request() {
    #[derive(Default)]
    struct Positions(RefCell<Vec<PositionRequest>>);
    impl PositionService for Positions {
        fn engine(&self) -> EngineId {
            EngineId::Swiss
        }

        fn position(&self, _: &PositionRequest) -> Result<EclipticPosition> {
            panic!("ingress must use the longitude/speed projection")
        }

        fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
            self.0.borrow_mut().push(request.clone());
            Ok((122.125, -0.75))
        }
    }

    let start = 2_451_545.0;
    let selection = ["Moon", "Sun", "Moon"];
    let search = prepare_search(
        start,
        start + 1.0,
        Some(&selection),
        ZodiacType::Sidereal,
        Some(SiderealMode::Lahiri),
    )
    .unwrap();
    assert!(search.is_active());
    assert_eq!(search.bodies, [MOON, INGRESS_PLANETS[0]]);
    assert_eq!(search.bodies[0].id, BodyId(1));
    assert_eq!(search.bodies[0].point, AstrologicalPoint::Moon);
    assert_eq!(
        search.config,
        ZodiacConfig {
            zodiac: ZodiacType::Sidereal,
            sidereal: Some(SiderealMode::Lahiri),
        }
    );

    let positions = Positions::default();
    let provider = BackendLongitudes::new(&positions, search.config.zodiac, search.config.sidereal);
    assert_eq!(provider.zodiac, ZodiacType::Sidereal);
    assert_eq!(provider.sidereal, Some(SiderealMode::Lahiri));
    assert_eq!(
        provider
            .longitude(start, search.bodies[0])
            .unwrap()
            .to_bits(),
        122.125_f64.to_bits()
    );
    assert_eq!(
        positions.0.into_inner(),
        [PositionRequest {
            julian_day: start,
            body: BodyId(1),
            point: AstrologicalPoint::Moon,
            zodiac: ZodiacType::Sidereal,
            sidereal: Some(SiderealMode::Lahiri),
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        }]
    );

    for (end, bodies) in [
        (start, &selection[..]),
        (start - 1.0, &selection[..]),
        (start + 1.0, &[]),
    ] {
        let inactive = prepare_search(
            start,
            end,
            Some(bodies),
            ZodiacType::Tropical,
            Some(SiderealMode::Lahiri),
        )
        .unwrap();
        assert!(!inactive.is_active());
        assert_eq!(inactive.config.zodiac, ZodiacType::Tropical);
        assert_eq!(inactive.config.sidereal, None);
    }
}

#[test]
fn admission_keeps_error_category_payload_and_validation_order() {
    let rejected = Some(&["Pluto?", "Moon?"][..]);
    let bounds = prepare_search(
        f64::NAN,
        1.0,
        rejected,
        ZodiacType::Sidereal,
        Some(SiderealMode::User),
    )
    .err()
    .unwrap();
    let IngressAdmissionError::Value(KerykeionError::InvalidConfiguration(message)) = &bounds
    else {
        panic!("nonfinite start must be a value admission error: {bounds:?}");
    };
    assert_eq!(message, "start_jd must be a finite number");
    assert!(
        matches!(bounds.into_inner(), KerykeionError::InvalidConfiguration(inner) if inner == "start_jd must be a finite number")
    );

    let selection = prepare_search(
        0.0,
        1.0,
        rejected,
        ZodiacType::Sidereal,
        Some(SiderealMode::User),
    )
    .err()
    .unwrap();
    let IngressAdmissionError::Value(KerykeionError::InvalidConfiguration(message)) = selection
    else {
        panic!("planet selection must be validated before zodiac: {selection:?}");
    };
    assert_eq!(
        message,
        "Unknown planets: Moon?, Pluto?. Valid: Sun, Mercury, Venus, Mars, Jupiter, Saturn, Uranus, Neptune, Pluto, Moon"
    );

    let zodiac = prepare_search(
        0.0,
        1.0,
        Some(&["Moon"]),
        ZodiacType::Sidereal,
        Some(SiderealMode::User),
    )
    .err()
    .unwrap();
    let IngressAdmissionError::Application(KerykeionError::InvalidConfiguration(message)) = &zodiac
    else {
        panic!("custom ayanamsha must be an application admission error: {zodiac:?}");
    };
    let expected = "sidereal_mode='USER' requires custom ayanamsha parameters, which SignIngressFactory does not accept.";
    assert_eq!(message, expected);
    assert!(
        matches!(zodiac.into_inner(), KerykeionError::InvalidConfiguration(inner) if inner == expected)
    );
}

#[test]
fn bounded_segment_returns_forward_then_retrograde_with_exact_callback_order() {
    #[derive(Default)]
    struct Excursion(RefCell<Vec<(&'static str, u64)>>);

    impl IngressEphemeris for Excursion {
        fn longitude(&self, day: f64, body: IngressBody) -> Result<f64> {
            assert_eq!(body, INGRESS_PLANETS[0]);
            self.0.borrow_mut().push(("longitude", day.to_bits()));
            let offset = day - 0.5;
            Ok(35.0 - 80.0 * offset * offset)
        }

        fn iso_utc(&self, day: f64) -> Result<String> {
            self.0.borrow_mut().push(("calendar", day.to_bits()));
            Ok(format!("captured calendar {day}"))
        }
    }

    let body = INGRESS_PLANETS[0];
    let bracket = Excursion::default();
    assert_eq!(
        bisect_ingress(&bracket, body, 0.0, 0.5, 30.0)
            .unwrap()
            .to_bits(),
        0.25_f64.to_bits()
    );
    assert_eq!(
        bracket.0.into_inner(),
        [
            ("longitude", 0.0_f64.to_bits()),
            ("longitude", 0.25_f64.to_bits())
        ]
    );

    let segment = Excursion::default();
    let mut records = Vec::new();
    emit_segment(
        &segment,
        body,
        IngressSample {
            julian_day: 0.0,
            sign_number: 0,
        },
        IngressSample {
            julian_day: 1.0,
            sign_number: 0,
        },
        &mut records,
        0,
        true,
    )
    .unwrap();
    assert_eq!(
        segment.0.into_inner(),
        [
            ("longitude", 0.5_f64.to_bits()),
            ("longitude", 0.0_f64.to_bits()),
            ("longitude", 0.25_f64.to_bits()),
            ("calendar", 0.25_f64.to_bits()),
            ("longitude", 0.5_f64.to_bits()),
            ("longitude", 0.75_f64.to_bits()),
            ("calendar", 0.75_f64.to_bits()),
        ]
    );
    assert_eq!(records.len(), 2);
    for (record, day, from, to, retrograde) in [
        (&records[0], 0.25_f64, ("Ari", 0), ("Tau", 1), false),
        (&records[1], 0.75_f64, ("Tau", 1), ("Ari", 0), true),
    ] {
        assert_eq!(record.planet, "Sun");
        assert_eq!(record.julian_day.to_bits(), day.to_bits());
        assert_eq!(record.iso_utc, format!("captured calendar {day}"));
        assert_eq!((record.from_sign.as_str(), record.from_sign_num), from);
        assert_eq!((record.sign.as_str(), record.sign_num), to);
        assert_eq!(record.retrograde, retrograde);
        assert_eq!(record.ecliptic_longitude.to_bits(), 30.0_f64.to_bits());
        assert_eq!(record.season_marker, None);
    }

    for (marker, label) in [
        (SeasonMarker::MarchEquinox, "march_equinox"),
        (SeasonMarker::JuneSolstice, "june_solstice"),
        (SeasonMarker::SeptemberEquinox, "september_equinox"),
        (SeasonMarker::DecemberSolstice, "december_solstice"),
    ] {
        assert_eq!(marker.name(), label);
    }
}

#[test]
fn outside_bound_failure_respects_provider_policy_and_retains_callback_cause() {
    #[derive(Default)]
    struct OutOfRange(RefCell<Vec<f64>>);

    impl IngressEphemeris for OutOfRange {
        fn longitude(&self, day: f64, _: IngressBody) -> Result<f64> {
            self.0.borrow_mut().push(day);
            Err(KerykeionError::InternalError("position unavailable".into()))
        }
    }

    #[derive(Default)]
    struct Cancelled(OutOfRange);

    impl IngressEphemeris for Cancelled {
        fn longitude(&self, day: f64, body: IngressBody) -> Result<f64> {
            self.0.longitude(day, body)
        }

        fn longitude_failure(&self, day: f64, error: KerykeionError) -> KerykeionError {
            longitude_callback_failure(day, error)
        }

        fn edge_error_recoverable(&self) -> bool {
            false
        }
    }

    let start = 2_451_545.0;
    let end = start + 1.0;
    let ordinary = OutOfRange::default();
    assert!(ordinary.edge_error_recoverable());
    assert!(
        scan_edges(&ordinary, MOON, start, end, true, &[])
            .unwrap()
            .is_empty()
    );
    let probes = ordinary.0.into_inner();
    assert_eq!(probes.len(), 2);
    assert!(probes[0] < start);
    assert!(probes[1] > end);

    let cancelled = Cancelled::default();
    let error = scan_edges(&cancelled, MOON, start, end, true, &[]).unwrap_err();
    assert_eq!(cancelled.0.0.into_inner(), probes[..1]);
    let KerykeionError::ApplicationWithCause { message, cause } = error else {
        panic!("callback failure must keep its explicit cause: {error:?}");
    };
    assert_eq!(
        message,
        "Sign ingress search failed at JD 2451545.00000: position unavailable. This usually means the date falls outside the available ephemeris range; narrow the date range."
    );
    assert!(
        matches!(*cause, KerykeionError::InternalError(inner) if inner == "position unavailable")
    );
}
