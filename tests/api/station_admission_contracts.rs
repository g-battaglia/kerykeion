use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::error::{KerykeionError, Result};
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::SiderealMode;
use kerykeion_core::sky::stations::{
    StationAdmissionError, StationBody, StationEphemeris, ZodiacConfig, callback_failure,
    prepare_search, station_body,
};

#[test]
fn station_admission_preserves_validation_categories_primitive_payload_and_frame() {
    let value = prepare_search(
        f64::NAN,
        2_451_552.0,
        Some(&["??"]),
        ZodiacType::Sidereal,
        None,
    )
    .err()
    .unwrap();
    let StationAdmissionError::Value(inner) = &value else {
        panic!("the earliest refusal must retain its value category");
    };
    assert_eq!(inner.to_string(), "start_jd must be a finite number");
    assert_eq!(
        value.into_inner().to_string(),
        "start_jd must be a finite number"
    );
    let error = prepare_search(
        2_451_545.0,
        2_451_552.0,
        Some(&["Mercury"]),
        ZodiacType::Sidereal,
        None,
    )
    .err()
    .unwrap();
    let StationAdmissionError::Application(inner) = &error else {
        panic!("the frame refusal must retain its application category");
    };
    assert_eq!(
        inner.to_string(),
        "sidereal_mode is required when zodiac_type='Sidereal'."
    );
    assert_eq!(
        error.into_inner().to_string(),
        "sidereal_mode is required when zodiac_type='Sidereal'."
    );

    let zoned = prepare_search(
        2_451_545.0,
        2_451_552.0,
        Some(&["Mercury"]),
        ZodiacType::Sidereal,
        Some(SiderealMode::Lahiri),
    )
    .unwrap()
    .config;
    let ZodiacConfig { zodiac, sidereal } = zoned;
    assert_eq!(zodiac, ZodiacType::Sidereal);
    assert_eq!(sidereal, Some(SiderealMode::Lahiri));
    let config = prepare_search(
        2_451_545.0,
        2_451_552.0,
        Some(&["Mercury"]),
        ZodiacType::Tropical,
        Some(SiderealMode::Lahiri),
    )
    .unwrap()
    .config;
    assert_eq!(config.zodiac, ZodiacType::Tropical);
    assert_eq!(config.sidereal, None);

    let body = station_body("Mercury").unwrap();
    assert_eq!(body.point, AstrologicalPoint::Mercury);
}

struct OutsideProbe;
impl StationEphemeris for OutsideProbe {
    fn speed_tropical(&self, _: f64, _: StationBody) -> Result<f64> {
        panic!("policy lookup does not request a position");
    }

    fn longitude_chart(&self, _: f64, _: StationBody) -> Result<f64> {
        panic!("policy lookup does not request a position");
    }
}
#[test]
fn station_callback_failure_retains_selected_cause_and_recovery_policy() {
    assert!(StationEphemeris::edge_error_recoverable(&OutsideProbe));
    let original = KerykeionError::BackendFailure("local provider refused".into());
    let KerykeionError::ApplicationWithCause { message, cause } =
        callback_failure(2_451_545.125, original.clone())
    else {
        panic!("callback failure lost the original cause");
    };
    assert_eq!(*cause, original);
    assert_eq!(
        message,
        "Station search failed at JD 2451545.12500: Ephemeris backend failure: local provider refused. This usually means the date falls outside the available ephemeris range; narrow the date range."
    );
}
