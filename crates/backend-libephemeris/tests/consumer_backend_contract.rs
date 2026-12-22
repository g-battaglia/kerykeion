//! Consumer contracts against the pinned `LibEphemeris` SDK.
use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::events::gauquelin::Request as GauquelinRequest;
use kerykeion_core::backend::session::{HeliacalObservingConditions, RawHeliacalObservation};
use kerykeion_core::backend::session::{RawOccultationQuery, RawRiseTransitQuery};
use kerykeion_core::backend::{
    EphemerisSource, EquatorialService, GauquelinSectorRequest, HorizontalRequest,
    HouseCalculationRequest, HouseDivision, HouseRequest, HouseService, ObserverService,
    PolarStrategy, PositionRequest, PositionService, SiderealModeWithParams, SiderealService,
    TimeAngleService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};

mod support;
pub use support::native_context;

/// Bind a fresh adapter to the selected core image without discovering companions.
fn single_image_backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_leb_file(native_context::core_file())
        .expect("the selected core test image must load")
}

#[test]
fn raw_rise_and_typed_pair_keep_native_status_times_and_recovery() {
    use kerykeion_core::{KerykeionError, backend::RiseSetService};
    use libephemeris_core::api::{RiseTransitTimes, Target};
    use libephemeris_core::constants::{CALC_RISE, CALC_SET, FLG_SWIEPH, SUN};
    use libephemeris_core::errors::Error as NativeError;
    use std::error::Error as _;

    let path = native_context::core_file();
    let sdk = native_context::bound_context([path.clone()])
        .primary_session_builder()
        .build()
        .unwrap();
    let adapter = LibEphemerisBackend::with_leb_file(path).unwrap();
    let target = Target::Body(SUN);
    let day = 2_451_545.0;

    let compare_site = |latitude: f64, expected_status: i32| {
        let longitude = 12.5;
        let site = [longitude, latitude, 0.0];
        let typed = adapter
            .rise_set(day, BodyId(SUN), latitude, longitude)
            .unwrap();
        for (event, typed) in [(CALC_RISE, typed.rise_jd), (CALC_SET, typed.set_jd)] {
            let exact = sdk
                .rise_trans(day, &target, event, site, 1013.25, 15.0, FLG_SWIEPH)
                .unwrap();
            assert_eq!(exact.status, expected_status);
            assert_eq!(typed.map(f64::to_bits), exact.time.map(f64::to_bits));
            let RiseTransitTimes::Ten(times) = exact.times else {
                panic!("the pinned Lib rise API must provide ten native words");
            };
            let raw = adapter
                .rise_trans_raw(RawRiseTransitQuery {
                    julian_day: day,
                    body: SUN,
                    star_name: None,
                    rsmi: event,
                    geopos: site,
                    pressure: 1013.25,
                    temperature: 15.0,
                    flags: FLG_SWIEPH,
                })
                .unwrap();
            assert_eq!(raw.0, exact.status);
            assert_eq!(raw.1.map(f64::to_bits), times.map(f64::to_bits));
        }
    };
    compare_site(41.9, 0);
    compare_site(85.0, -2);

    let invalid = [f64::NAN, 41.9, 0.0];
    let error = sdk
        .rise_trans(day, &target, CALC_RISE, invalid, 1013.25, 15.0, FLG_SWIEPH)
        .unwrap_err();
    let cause = error
        .source()
        .unwrap()
        .downcast_ref::<NativeError>()
        .unwrap();
    assert!(matches!(cause, NativeError::NonFiniteArgument { value } if value.is_nan()));
    let raw = adapter
        .rise_trans_raw(RawRiseTransitQuery {
            julian_day: day,
            body: SUN,
            star_name: None,
            rsmi: CALC_RISE,
            geopos: invalid,
            pressure: 1013.25,
            temperature: 15.0,
            flags: FLG_SWIEPH,
        })
        .unwrap_err();
    assert!(matches!(raw, KerykeionError::InvalidConfiguration(detail)
        if detail == format!("libephemeris backend: rise/set failed (jd={day}): {cause:?}")));
    compare_site(41.9, 0);
}

#[test]
fn facade_ut_preserves_scoped_position_flags_and_restores_owner() {
    use kerykeion_core::backend::session::configuration::{
        PositionConfiguration, SiderealSelection,
    };
    use libephemeris_core::api::{
        FLG_EQUATORIAL, FLG_HELCTR, FLG_SIDEREAL, FLG_SPEED, FLG_SWIEPH, FLG_TOPOCTR, FLG_TRUEPOS,
        SIDM_LAHIRI,
    };

    let path = native_context::core_file();
    let mut backend = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    let site = (11.0, 46.0, 100.0);
    let day = 2460111.0208333335;
    let original = PositionConfiguration {
        flags: None,
        zodiac: None,
        perspective: None,
        sidereal: None,
        observer: None,
    };
    let mut builder = native_context::bound_context([path]).primary_session_builder();
    let default = builder.build().unwrap();
    builder
        .sid_mode(SIDM_LAHIRI, 0.0, 0.0)
        .topo(site.0, site.1, site.2);
    let scoped = builder.build().unwrap();
    for (flags, zodiac, perspective, expected_flags) in [
        (None, None, None, FLG_SWIEPH | FLG_SPEED),
        (Some(0), None, None, 0),
        (Some(FLG_EQUATORIAL), None, None, FLG_EQUATORIAL),
        (
            None,
            Some(ZodiacType::Sidereal),
            None,
            FLG_SWIEPH | FLG_SPEED | FLG_SIDEREAL,
        ),
        (
            None,
            None,
            Some(Perspective::Heliocentric),
            FLG_SWIEPH | FLG_SPEED | FLG_HELCTR,
        ),
        (
            None,
            None,
            Some(Perspective::TrueGeocentric),
            FLG_SWIEPH | FLG_SPEED | FLG_TRUEPOS,
        ),
        (
            None,
            None,
            Some(Perspective::Topocentric),
            FLG_SWIEPH | FLG_SPEED | FLG_TOPOCTR,
        ),
    ] {
        let configuration = PositionConfiguration {
            flags,
            zodiac,
            perspective,
            sidereal: Some(SiderealSelection::Raw(SIDM_LAHIRI, 0.0, 0.0)),
            observer: Some(site),
        };
        let actual = backend.facade_calc_ut(day, 4, &configuration).unwrap();
        let expected = scoped.calc_ut(day, 4, expected_flags).unwrap();
        assert_eq!(actual.1, expected.returned_flags);
        assert_eq!(
            actual.0.map(f64::to_bits),
            expected.values.map(f64::to_bits)
        );
        assert!(backend.facade_calc_ut(f64::NAN, 4, &configuration).is_err());
        let actual = backend.facade_calc_ut(day, 4, &original).unwrap();
        let expected = default.calc_ut(day, 4, FLG_SWIEPH | FLG_SPEED).unwrap();
        assert_eq!(actual.1, expected.returned_flags);
        assert_eq!(
            actual.0.map(f64::to_bits),
            expected.values.map(f64::to_bits)
        );
    }
}

#[test]
fn direct_equatorial_all_centers_preserve_six_sdk_words() {
    use libephemeris_core::context::Observer;

    let path = native_context::core_file();
    let backend = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    let day = 2460111.0208333335;
    let site = (11.0, 46.0, 100.0);
    let flags = 2 | 256 | 2048;
    for (perspective, body, center, extra, observer) in [
        ("Apparent Geocentric", 1, None, 0, None),
        ("True Geocentric", 1, None, 16, None),
        ("Heliocentric", 1, None, 8, None),
        ("Barycentric", 1, None, 16384, None),
        ("Topocentric", 1, None, 32768, Some(site)),
        ("Selenocentric", 0, Some(1), 0, None),
        ("Mercurycentric", 0, Some(2), 0, None),
        ("Venuscentric", 0, Some(3), 0, None),
        ("Marscentric", 0, Some(4), 0, None),
        ("Jupitercentric", 0, Some(5), 0, None),
        ("Saturncentric", 0, Some(6), 0, None),
    ] {
        let mut context = native_context::bound_context([path.clone()]);
        if let Some((lon, lat, alt)) = observer {
            context.set_observer(Observer::new(lon, lat, alt).unwrap());
        }
        let sdk = context.primary_session_builder().build().unwrap();
        let expected = match center {
            Some(center) => sdk.calc_pctr(day + sdk.deltat(day).unwrap().days, body, center, flags),
            None => sdk.calc_ut(day, body, flags | extra),
        }
        .unwrap_or_else(|_| panic!("direct Lib SDK equatorial request failed for {perspective}"));
        let request = kerykeion_core::backend::events::horizon::equatorial_request(
            day,
            body,
            perspective,
            observer,
        )
        .unwrap();
        let actual = backend.equatorial_full(&request).unwrap();
        let projected = backend.equatorial(&request).unwrap();
        let mut words = expected.values;
        words[0] = words[0].rem_euclid(360.0);
        assert!(
            [
                actual.right_ascension,
                actual.declination,
                actual.distance,
                actual.ra_speed,
                actual.dec_speed,
                actual.distance_speed,
            ]
            .map(f64::to_bits)
                == words.map(f64::to_bits),
            "Lib equatorial full projection for {perspective}",
        );
        assert!(
            [projected.right_ascension, projected.declination].map(f64::to_bits)
                == [words[0], words[1]].map(f64::to_bits),
            "Lib equatorial scalar projection for {perspective}",
        );
        assert_eq!(actual.source, EphemerisSource::Leb);
        assert!(actual.source_is_requested);
    }
}

#[test]
fn native_positive_degree_difference_retains_upper_rounding_and_selected_snap() {
    {
        let difference = LibEphemerisBackend::positive_degree_difference;
        assert_eq!(difference(180.0, 0.0), 180.0);
        assert_eq!(difference(-180.0, 0.0), 180.0);
        assert_eq!(difference(10.0, 20.0), 350.0);
        assert!(difference(f64::INFINITY, 0.0).is_nan());
    }
    assert_eq!(
        LibEphemerisBackend::positive_degree_difference(1e-14, 0.0),
        1e-14
    );
    assert_eq!(
        LibEphemerisBackend::positive_degree_difference(-1e-14, 0.0),
        360.0
    );

    let zero = LibEphemerisBackend::positive_degree_difference(-360.0, 0.0);
    assert_eq!(zero, 0.0);
    assert!(
        zero.to_bits() == libephemeris_core::utils::difdegn(-360.0, 0.0).to_bits(),
        "the adapter changed the native zero sign"
    );
}

#[test]
fn native_signed_degree_difference_preserves_selected_snap_and_half_turns() {
    {
        let difference = LibEphemerisBackend::signed_degree_difference;
        assert_eq!(difference(180.0, 0.0), -180.0);
        assert_eq!(difference(-180.0, 0.0), -180.0);
        assert_eq!(difference(350.0, 10.0), -20.0);
        assert!(difference(f64::INFINITY, 0.0).is_nan());
    }
    assert_eq!(
        LibEphemerisBackend::signed_degree_difference(1e-14, 0.0),
        1e-14
    );

    let zero = LibEphemerisBackend::signed_degree_difference(-360.0, 0.0);
    assert_eq!(zero, 0.0);
    assert!(
        zero.to_bits() == libephemeris_core::utils::difdeg2n(-360.0, 0.0).to_bits(),
        "the adapter changed the native zero sign"
    );
}

#[test]
fn raw_geometry_keeps_public_native_angular_bits() {
    for value in [-360.0, -0.0, 0.0, 360.0] {
        assert!(
            LibEphemerisBackend::normalize_degrees(value).to_bits()
                == libephemeris_core::utils::degnorm(value).to_bits(),
            "degree normalization changed native bits"
        );
    }
    for (first, second) in [(-0.0, 0.0), (-180.0, 180.0), (-360.0, 0.0)] {
        assert!(
            LibEphemerisBackend::positive_degree_difference(first, second).to_bits()
                == libephemeris_core::utils::difdegn(first, second).to_bits(),
            "positive degree difference changed native bits"
        );
        assert!(
            LibEphemerisBackend::signed_degree_difference(first, second).to_bits()
                == libephemeris_core::utils::difdeg2n(first, second).to_bits(),
            "signed degree difference changed native bits"
        );
        assert!(
            LibEphemerisBackend::signed_radian_difference(first, second).to_bits()
                == libephemeris_core::utils::difrad2n(first, second).to_bits(),
            "signed radian difference changed native bits"
        );
    }
}

#[test]
fn native_radian_midpoint_preserves_raw_opposition_and_final_only_snap() {
    let pi = std::f64::consts::PI;
    let tau = std::f64::consts::TAU;
    assert_eq!(LibEphemerisBackend::radian_midpoint(0.0, 1.0), 0.5);

    assert_eq!(LibEphemerisBackend::radian_midpoint(pi, 0.0), 1.5 * pi);
    assert_eq!(LibEphemerisBackend::radian_midpoint(2.0 * tau, 0.0), 0.0);
    assert!(LibEphemerisBackend::radian_midpoint_from_difference(1.0, 1e-13) > 1.0);
    let snapped = LibEphemerisBackend::radian_midpoint_from_difference(0.0, -1e-13);
    assert_eq!(snapped, 0.0);
    assert!(snapped.is_sign_positive());
    assert!(LibEphemerisBackend::radian_midpoint(f64::INFINITY, 0.0).is_nan());
}

#[test]
fn native_degree_midpoint_preserves_raw_opposition_and_final_only_snap() {
    assert_eq!(LibEphemerisBackend::degree_midpoint(350.0, 10.0), 0.0);

    assert_eq!(LibEphemerisBackend::degree_midpoint(180.0, 0.0), 270.0);
    assert_eq!(LibEphemerisBackend::degree_midpoint(720.0, 0.0), 0.0);
    let tied = LibEphemerisBackend::degree_midpoint(-1e-12, 179.999999999999);
    assert!((tied - 90.0).abs() < 1e-9);
    assert!(LibEphemerisBackend::degree_midpoint_from_difference(10.0, 1e-13) > 10.0);
    let snapped = LibEphemerisBackend::degree_midpoint_from_difference(0.0, -1e-13);
    assert_eq!(snapped, 0.0);
    assert!(snapped.is_sign_positive());
    assert!(LibEphemerisBackend::degree_midpoint(f64::INFINITY, 0.0).is_nan());
}

#[test]
fn native_signed_radian_difference_keeps_half_turn_tiny_and_zero_contracts() {
    let pi = std::f64::consts::PI;
    let tau = std::f64::consts::TAU;
    {
        let difference = LibEphemerisBackend::signed_radian_difference;
        assert_eq!(difference(pi, 0.0), -pi);
        assert_eq!(difference(-pi, 0.0), -pi);
        assert_eq!(difference(0.25, 0.125), 0.125);
        assert!(difference(f64::INFINITY, 0.0).is_nan());
    }
    assert_eq!(
        LibEphemerisBackend::signed_radian_difference(1e-14, 0.0),
        1e-14
    );

    let zero = LibEphemerisBackend::signed_radian_difference(-tau, 0.0);
    assert_eq!(zero, 0.0);
    assert!(
        zero.to_bits() == libephemeris_core::utils::difrad2n(-tau, 0.0).to_bits(),
        "the adapter changed the native zero sign"
    );
}

/// A snapped input and the remainder of a negative turn have different zero signs.
#[test]
fn native_radian_normalization_keeps_snap_nan_and_native_zero_sign() {
    let tau = std::f64::consts::TAU;
    for value in [-2.0 * tau, -tau, -0.0, 0.0, tau] {
        assert_eq!(
            LibEphemerisBackend::normalize_radians(value).to_bits(),
            libephemeris_core::utils::radnorm(value).to_bits(),
            "radian normalization changed native bits for {value} radians"
        );
    }
    assert_eq!(LibEphemerisBackend::normalize_radians(-1e-14), 0.0);
    assert!(LibEphemerisBackend::normalize_radians(-1e-13) > 0.0);
    assert!(LibEphemerisBackend::normalize_radians(f64::INFINITY).is_nan());
}

/// Segment flags must not bypass the SDK's limit on the unreduced degree input.
#[test]
fn native_degree_split_preserves_checked_sdk_limits_and_causes() {
    use kerykeion_core::foundation::error::ErrorKind;
    use libephemeris_core::errors::Error as NativeError;
    use std::error::Error as _;

    let limit = -(i64::MIN as f64);
    for flags in [0, 8, 1024] {
        for angle in [limit, -limit, 1e20, -1e20, f64::INFINITY, f64::NEG_INFINITY] {
            let error = LibEphemerisBackend::split_degrees(angle, flags).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::OutOfRange);
            assert!(matches!(
                error.source().and_then(|e| e.downcast_ref::<NativeError>()),
                Some(NativeError::IntegerOverflow)
            ));
        }
        for angle in [limit.next_down(), -limit.next_down()] {
            assert_eq!(
                LibEphemerisBackend::split_degrees(angle, flags).unwrap(),
                libephemeris_core::utils::split_deg_checked(angle, flags).unwrap()
            );
        }
    }
    let error = LibEphemerisBackend::split_degrees(f64::NAN, 0).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidValue);
    assert!(matches!(
        error.source().and_then(|e| e.downcast_ref::<NativeError>()),
        Some(NativeError::NonFiniteArgument { value }) if value.is_nan()
    ));
}

/// Preserve all returned words on valid inputs, including signed zero.
#[test]
fn native_degree_split_keeps_formats_and_refuses_unrepresentable_fields() {
    assert_eq!(
        LibEphemerisBackend::split_degrees(45.5, 8).unwrap(),
        (15, 30, 0, 0.0, 1)
    );

    for angle in [
        -450.25,
        -0.0,
        1e-14,
        29.999999999999996,
        30.0,
        359.9999,
        450.25,
    ] {
        for flags in [0, 1, 2, 4, 7, 8, 12, 28, 60, 1024, 1028, 1056, -1] {
            let actual = LibEphemerisBackend::split_degrees(angle, flags).unwrap();
            let direct = libephemeris_core::utils::split_deg_checked(angle, flags).unwrap();
            let exact = (actual.0, actual.1, actual.2, actual.3.to_bits(), actual.4)
                == (direct.0, direct.1, direct.2, direct.3.to_bits(), direct.4);
            assert!(
                exact,
                "Lib split transport differs for angle {angle}, flags {flags}"
            );
        }
    }
}

#[test]
fn raw_tt_nodes_keep_clock_full_layout_and_typed_errors() {
    let leb = LibEphemerisBackend::with_default_leb_file().unwrap();
    let tt = leb
        .nod_aps_tt_raw(2451545.0, 1, 1, 258, None, None)
        .unwrap();
    let ut = leb
        .nod_aps_ut_raw(2451545.0, 1, 1, 258, None, None)
        .unwrap();
    assert!(tt.iter().flatten().all(|word| word.is_finite()));
    assert!((tt[2][0] - ut[2][0]).abs() > 1e-7);
    assert!(matches!(
        leb.nod_aps_tt_raw(2451545.0, 10, 1, 258, None, None),
        Err(kerykeion_backend_libephemeris::RawNodesError::Object {
            entry: "nod_aps",
            ..
        })
    ));
    assert!(
        leb.nod_aps_ut_raw(2451545.0, 10, 1, 258, None, None)
            .is_err()
    );
}

#[test]
fn raw_tt_pheno_keeps_clock_full_layout_and_typed_position_errors() {
    let leb = LibEphemerisBackend::with_default_leb_file().unwrap();
    let tt = leb.pheno_tt_raw(2451545.0, 1, 2, None, None).unwrap();
    let (_, ut) = leb.pheno_ut_raw(2451545.0, 1, 2, None, None).unwrap();
    assert_eq!(tt.len(), 20);
    assert!(tt.iter().all(|word| word.is_finite()));
    assert!((tt[2] - ut[2]).abs() > 1e-7);
    assert!(tt[5] > 0.0);
    let earth = leb.pheno_tt_raw(f64::NAN, 14, 32770, None, None).unwrap();
    assert_eq!(earth[3], 180.0);
    assert!(matches!(
        leb.pheno_tt_raw(2451545.0, 1, 32770, None, None),
        Err(kerykeion_backend_libephemeris::RawPositionError::MissingObserver)
    ));
    assert!(matches!(
        leb.pheno_tt_raw(2451545.0, 999999, 2, None, None),
        Err(kerykeion_backend_libephemeris::RawPositionError::UncuratedAsteroid(999999))
    ));
}

#[test]
fn raw_tt_position_retains_clock_and_ephemeris_flag_echo() {
    let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
    let (tt, flags) = backend.calc_tt_raw(2451545.0, 0, 258).unwrap();
    let (ut, _) = backend.calc_ut_raw(2451545.0, 0, 258).unwrap();
    assert_eq!(flags, 258);
    assert!(tt.iter().all(|word| word.is_finite()));
    assert!((tt[0] - ut[0]).abs() > 1e-7);
    let (without_speed, flags) = backend.calc_tt_raw(2451545.0, 0, 0).unwrap();
    assert_eq!(flags, 0);
    assert_eq!(&without_speed[3..], &[0.0; 3]);
    let (nutation, flags) = backend.calc_tt_raw(2451545.0, -1, 0).unwrap();
    assert_eq!(flags, 0);
    assert!(nutation.iter().all(|word| word.is_finite()));
}

#[test]
fn raw_visibility_keeps_native_flags_complete_words_and_explicit_site() {
    let mut leb = LibEphemerisBackend::with_default_leb_file().unwrap();
    let read = |backend: &LibEphemerisBackend, jd, flags| {
        backend
            .vis_limit_mag_raw(
                jd,
                "Venus",
                Some(3),
                RawHeliacalObservation {
                    geopos: [12.5, 41.9, 0.0],
                    atmosphere: [1013.25, 15.0, 50.0, 0.0],
                    viewer: &[36.0, 1.0],
                },
                flags,
            )
            .unwrap()
    };
    let (below, details) = read(&leb, 2460310.5, 2);
    assert_eq!(below, -2.0);
    assert_eq!(details[0], -100.0);
    assert!(details[1..].iter().all(|word| *word == 0.0));
    let flags = 4096 | 8192 | 16384;
    let value = read(&leb, 2460310.75, flags);
    assert_eq!(value.0, 0.0);
    assert!(value.1.iter().all(|word| word.is_finite()));
    assert_eq!(value.1[3], -90.0);
    assert_eq!(value.1[5], -90.0);
    leb.set_topo(-74.0, 40.7, 1000.0);
    leb.set_sid_mode(1, 0.0, 0.0);
    assert_eq!(value, read(&leb, 2460310.75, flags));
}

#[test]
fn raw_heliacal_phenomena_keeps_fifty_native_words_and_window_units() {
    let leb = LibEphemerisBackend::with_default_leb_file().unwrap();
    let words = leb
        .heliacal_pheno_ut_raw(
            2460310.5,
            "Venus",
            3,
            1,
            RawHeliacalObservation {
                geopos: [12.5, 41.9, 0.0],
                atmosphere: [1013.25, 15.0, 40.0, 0.0],
                viewer: &[36.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            },
            2,
        )
        .unwrap();
    assert!(words.iter().all(|word| word.is_finite()));
    assert_eq!(words[6], words[0] - words[4]);
    assert_eq!(words[7], words[2] - words[4]);
    assert_eq!(words[19], words[2] - words[0]);
    assert_eq!(words[23], words[21] - words[22]);
    assert!(words[28..].iter().all(|word| *word == 0.0));
}

#[test]
fn raw_heliacal_visibility_keeps_three_words_and_no_details_policy() {
    use kerykeion_core::backend::{HeliacalAtmosphere, HeliacalEventKind, HeliacalObserver};
    let leb = single_image_backend();
    let site = HeliacalObserver {
        longitude: 12.5,
        latitude: 41.9,
        altitude_m: 0.0,
    };
    let atmo = HeliacalAtmosphere {
        pressure_mbar: 1013.25,
        temperature_c: 15.0,
        humidity_pct: 40.0,
        extinction: 0.0,
    };
    let words = [36.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    let value = leb
        .heliacal_ut_raw(
            2460310.5,
            "Venus",
            Some(3),
            HeliacalEventKind::Rising,
            HeliacalObservingConditions {
                observer: site,
                atmosphere: atmo,
                viewer_words: &words,
            },
            2,
        )
        .unwrap()
        .unwrap();
    assert!(value.0 > 0.0 && value.0 <= value.1 && value.1 <= value.2);
    let raw = leb
        .heliacal_ut_raw(
            2460310.5,
            "Venus",
            Some(3),
            HeliacalEventKind::Rising,
            HeliacalObservingConditions {
                observer: site,
                atmosphere: atmo,
                viewer_words: &words,
            },
            1024,
        )
        .unwrap()
        .unwrap();
    assert!(raw.0 > 0.0);
    assert_eq!((raw.1, raw.2), (0.0, 0.0));
}

#[test]
fn raw_solar_where_keeps_full_native_geometry_and_quiet_width() {
    let leb = single_image_backend();
    let quiet = leb.sol_eclipse_where_raw(2460310.5, 2).unwrap();
    assert_eq!(quiet.0, 0);
    assert_ne!(quiet.1[..2], [0.0, 0.0]);
    assert_ne!(quiet.2[3], 0.0);
    let event = leb.sol_eclipse_where_raw(2460409.28, 2).unwrap();
    assert_ne!(event.0, 0);
    assert_eq!(event.1[2..], [0.0; 8]);
    assert!(event.2[3] < 0.0);
    assert_eq!(leb.sol_eclipse_where_raw(2460409.28, 65538).unwrap(), event);
}

#[test]
fn raw_solar_duration_keeps_local_minutes_and_noncentral_zero() {
    let leb = single_image_backend();
    for jd in [2451545.0, 2460310.5, 2459877.9583333335] {
        assert_eq!(leb.calc_solar_eclipse_duration_raw(jd, 2).unwrap(), 0.0);
    }
    for jd in [2460409.28, 2460232.25, 2461619.9166666665] {
        let minutes = leb.calc_solar_eclipse_duration_raw(jd, 2).unwrap();
        assert!(minutes > 0.0 && minutes < 20.0);
        // The public native duration keeps SIDEREAL in the requested flag
        // word and refuses that unsupported frame instead of masking it.
        assert!(
            matches!(
                leb.calc_solar_eclipse_duration_raw(jd, 65538),
                Err(
                    kerykeion_core::foundation::error::KerykeionError::UnsupportedCapability { .. }
                )
            ),
            "the public native duration must preserve its sidereal-frame refusal"
        );
    }
}

#[test]
fn raw_solar_maximum_keeps_global_local_words_and_signed_intervals() {
    let leb = single_image_backend();
    let seed = 2460409.28;
    let global = leb.sol_eclipse_max_time_raw(seed, None, 0.125).unwrap();
    let local = leb
        .sol_eclipse_max_time_raw(seed, Some((-96.797, 32.7767, 0.0)), 0.125)
        .unwrap();
    assert_ne!(global, local);
    assert!(global.1.is_finite() && local.1.is_finite());
    for range in [0.0, -0.125] {
        let value = leb.sol_eclipse_max_time_raw(seed, None, range).unwrap();
        assert!((value.0 - seed).abs() <= range.abs());
        let value = leb
            .sol_eclipse_max_time_raw(seed, Some((-96.797, 32.7767, 1250.0)), range)
            .unwrap();
        assert!((value.0 - seed).abs() <= range.abs());
    }
}

#[test]
fn raw_saros_catalog_preserves_negative_sentinel_without_an_owner() {
    use kerykeion_backend_libephemeris::saros_series_number;
    let solar = saros_series_number(2460409.28, "solar").unwrap();
    let lunar = saros_series_number(2460394.5, "lunar").unwrap();
    assert!(solar > 0 && lunar > 0);
    assert_eq!(saros_series_number(2460310.5, "solar").unwrap(), -99999999);
    assert_eq!(saros_series_number(f64::NAN, "unknown").unwrap(), -99999999);
    assert!(saros_series_number(f64::NAN, "solar").is_err());
    if cfg!(debug_assertions) {
        assert!(saros_series_number(1e14, "solar").is_err());
    }
}

#[test]
fn application_saros_catalog_preserves_the_native_arithmetic_outcome() {
    use kerykeion_backend_libephemeris::saros_series_number;
    use kerykeion_core::{KerykeionError, backend::EclipseSearchService};

    let backend = LibEphemerisBackend::with_leb_file(native_context::core_file()).unwrap();
    for (kind, catalog) in [
        (
            "solar",
            LibEphemerisBackend::solar_eclipse_saros as fn(&LibEphemerisBackend, f64) -> _,
        ),
        ("lunar", LibEphemerisBackend::lunar_eclipse_saros),
    ] {
        let result = catalog(&backend, 1e14);
        match saros_series_number(1e14, kind) {
            Err(raw_error) => {
                let error = result.unwrap_err();
                assert!(matches!(error, KerykeionError::BackendFailure(_)));
                assert_eq!(error.to_string(), raw_error.to_string());
            }
            Ok(series) => {
                let expected = (series > 0).then(|| i32::try_from(series).unwrap());
                assert_eq!(result.unwrap(), expected);
            }
        }
    }
}

#[test]
fn raw_solar_circumstances_keep_quiet_horizon_and_explicit_observer() {
    let leb = single_image_backend();
    let seed = 2460310.5;
    let site = (12.5, 41.9, 0.0);
    let quiet = leb.sol_eclipse_how_raw(seed, site, 2).unwrap();
    assert_eq!(quiet.0, 0);
    assert!([0, 1, 2, 3, 8, 9, 10].iter().all(|&i| quiet.1[i] == 0.0));
    assert_ne!(quiet.1[4..7], [0.0; 3]);
    assert_eq!(leb.sol_eclipse_how_raw(seed, site, 65538).unwrap(), quiet);
    let event = leb
        .sol_eclipse_how_raw(2460409.28, (-96.797, 32.7767, 0.0), 2)
        .unwrap();
    assert_ne!(event.0, 0);
    assert!(event.1[1] > 1.0);
}

#[test]
fn raw_lunar_circumstances_keep_quiet_negative_values_and_native_observer() {
    let leb = single_image_backend();
    let seed = 2460310.5;
    let site = (12.5, 41.9, 0.0);
    let quiet = leb.lun_eclipse_how_raw(seed, site, 2).unwrap();
    assert_eq!(quiet.0, 0);
    assert!(quiet.1[1] < 0.0);
    assert_ne!((quiet.1[4], quiet.1[5], quiet.1[6]), (0.0, 0.0, 0.0));
    assert_eq!(quiet.1[8], quiet.1[0]);
    assert_eq!(leb.lun_eclipse_how_raw(seed, site, 65538).unwrap(), quiet);
    let other = leb
        .lun_eclipse_how_raw(seed, (80.0, -20.0, 1250.0), 2)
        .unwrap();
    assert_eq!(quiet.1[0..2], other.1[0..2]);
    assert_ne!(quiet.1[4..7], other.1[4..7]);
}

#[test]
fn raw_local_lunar_eclipse_preserves_visibility_site_attributes_and_direction() {
    use kerykeion_backend_libephemeris::RawEclipseError;
    let leb = single_image_backend();
    let seed = 2460310.5;
    let site = (12.5, 41.9, 0.0);
    let forward = leb.lun_eclipse_when_loc_raw(seed, site, 2, false).unwrap();
    assert!(forward.0 & 128 != 0);
    assert!(forward.1[0] > seed);
    assert_eq!(forward.1[1], 0.0);
    assert!(forward.2[1] > 0.0);
    assert!(forward.2[6] > 0.0);
    let previous = leb.lun_eclipse_when_loc_raw(seed, site, 258, true).unwrap();
    assert!(previous.1[0] < seed);
    let high = leb
        .lun_eclipse_when_loc_raw(seed, (12.5, 41.9, 1250.0), 2, false)
        .unwrap();
    assert_ne!(forward.2, high.2);
    assert!(matches!(
        leb.lun_eclipse_when_loc_raw(seed, site, 65538, false),
        Err(RawEclipseError::Calculation(_))
    ));
}

#[test]
fn raw_global_lunar_eclipse_preserves_contacts_filter_and_direction() {
    use kerykeion_backend_libephemeris::RawEclipseError;
    let leb = single_image_backend();
    let seed = 2460310.5;
    let total = leb.lun_eclipse_when_raw(seed, 2, 4, false).unwrap();
    assert!(total.0 & 4 != 0);
    assert!(total.1[0] > seed);
    assert!(total.1[6] < total.1[2] && total.1[2] < total.1[4]);
    assert!(total.1[4] < total.1[0] && total.1[0] < total.1[5]);
    assert_eq!((total.1[1], total.1[8], total.1[9]), (0.0, 0.0, 0.0));
    let previous = leb.lun_eclipse_when_raw(seed, 258, 64, true).unwrap();
    assert!(previous.0 & 64 != 0);
    assert!(previous.1[0] < seed);
    assert!(matches!(
        leb.lun_eclipse_when_raw(seed, 2, 8, false),
        Err(RawEclipseError::Search(_))
    ));
    assert!(matches!(
        leb.lun_eclipse_when_raw(seed, 65538, 0, false),
        Err(RawEclipseError::Calculation(_))
    ));
}

#[test]
fn raw_local_solar_eclipse_preserves_site_contacts_attributes_and_direction() {
    use kerykeion_backend_libephemeris::RawEclipseError;
    let leb = single_image_backend();
    let seed = 2460310.5;
    let site = (12.5, 41.9, 0.0);
    let next = leb.sol_eclipse_when_loc_raw(seed, site, 2, false).unwrap();
    assert_ne!(next.0, 0);
    assert!(next.1[0] > seed);
    assert!(next.1[1] < next.1[4]);
    assert!(next.2[0] > 0.0);
    let high = leb
        .sol_eclipse_when_loc_raw(seed, (site.0, site.1, 1250.0), 2, false)
        .unwrap();
    assert_ne!(next.2, high.2);
    let previous = leb.sol_eclipse_when_loc_raw(seed, site, 258, true).unwrap();
    assert!(previous.1[0] < seed);
    assert!(matches!(
        leb.sol_eclipse_when_loc_raw(seed, site, 65538, false),
        Err(RawEclipseError::Calculation(_))
    ));
}

#[test]
fn raw_global_solar_eclipse_preserves_contacts_filter_and_direction() {
    use kerykeion_backend_libephemeris::RawEclipseError;
    let leb = single_image_backend();
    let seed = 2460310.5;
    let next = leb.sol_eclipse_when_glob_raw(seed, 2, 0, false).unwrap();
    assert_ne!(next.0, 0);
    assert!(next.1[0] > seed);
    assert!(next.1[2] < next.1[0] && next.1[3] > next.1[0]);
    let previous = leb.sol_eclipse_when_glob_raw(seed, 258, 4, true).unwrap();
    assert!(previous.0 & 4 != 0);
    assert!(previous.1[0] < seed);
    assert!(matches!(
        leb.sol_eclipse_when_glob_raw(seed, 2, 17, false),
        Err(RawEclipseError::Search(_))
    ));
    assert!(matches!(
        leb.sol_eclipse_when_glob_raw(seed, 65538, 0, false),
        Err(RawEclipseError::Calculation(_))
    ));
}

#[test]
fn raw_occultation_where_preserves_quiet_geography_and_active_circumstances() {
    use kerykeion_backend_libephemeris::{RawOccultationError, RawStarError};
    let leb = single_image_backend();
    let active = leb.lun_occult_where_raw(2460409.26, 0, None, 2).unwrap();
    assert_ne!(active.0, 0);
    assert_eq!(active.1[2..], [0.0; 8]);
    assert!(active.2[3] < 0.0);
    let quiet = leb.lun_occult_where_raw(2460310.5, 0, None, 2).unwrap();
    assert_eq!(quiet.0, 0);
    assert!(quiet.1[..2].iter().any(|word| *word != 0.0));
    assert!(quiet.2.iter().any(|word| *word != 0.0));
    let star = leb
        .lun_occult_where_raw(2460409.26, 0, Some("Regulus"), 2)
        .unwrap();
    assert!(star.1.iter().all(|word| word.is_finite()));
    assert!(matches!(
        leb.lun_occult_where_raw(2460409.26, 0, Some("not-a-star"), 2),
        Err(RawOccultationError::Star(RawStarError::NotFound { .. }))
    ));
    assert!(matches!(
        leb.lun_occult_where_raw(2460409.26, 10001, None, 2),
        Err(RawOccultationError::MissingStoredBody(10001))
    ));
}

#[test]
fn raw_local_occultation_preserves_site_contacts_attributes_and_continuation() {
    use kerykeion_backend_libephemeris::{RawOccultationError, RawStarError};
    let leb = single_image_backend();
    let seed = 2460310.5;
    let site = (12.5, 41.9, 0.0);
    let hit = leb
        .lun_occult_when_loc_raw(
            RawOccultationQuery {
                julian_day: seed,
                body: 3,
                star_name: None,
                flags: 2,
                backward: false,
                one_try: false,
            },
            site,
        )
        .unwrap();
    assert_ne!(hit.0, 0);
    assert!(hit.1[1] < hit.1[0] && hit.1[4] > hit.1[0]);
    assert!(hit.2[0] > 0.0);
    let high = leb
        .lun_occult_when_loc_raw(
            RawOccultationQuery {
                julian_day: seed,
                body: 3,
                star_name: None,
                flags: 2,
                backward: false,
                one_try: false,
            },
            (12.5, 41.9, 1250.0),
        )
        .unwrap();
    assert_ne!(hit.1, high.1);
    assert_ne!(hit.2, high.2);
    let miss = leb
        .lun_occult_when_loc_raw(
            RawOccultationQuery {
                julian_day: seed,
                body: 3,
                star_name: None,
                flags: 2,
                backward: false,
                one_try: true,
            },
            site,
        )
        .unwrap();
    assert_eq!(miss.0, 0);
    assert!(miss.1[0] > seed);
    assert_eq!(miss.1[1..], [0.0; 9]);
    assert_eq!(miss.2, [0.0; 20]);
    let previous = leb
        .lun_occult_when_loc_raw(
            RawOccultationQuery {
                julian_day: seed,
                body: 3,
                star_name: None,
                flags: 2,
                backward: true,
                one_try: true,
            },
            site,
        )
        .unwrap();
    assert!(previous.1[0] < seed);
    assert!(matches!(
        leb.lun_occult_when_loc_raw(
            RawOccultationQuery {
                julian_day: seed,
                body: 0,
                star_name: Some("not-a-star"),
                flags: 2,
                backward: false,
                one_try: true
            },
            site
        ),
        Err(RawOccultationError::Star(RawStarError::NotFound { .. }))
    ));
    for one_try in [false, true] {
        if one_try {}
    }
}

#[test]
fn raw_global_occultation_preserves_contacts_direction_and_continuation() {
    use kerykeion_backend_libephemeris::{RawOccultationError, RawStarError};
    let leb = single_image_backend();
    let seed = 2460310.5;
    let hit = leb
        .lun_occult_when_glob_raw(
            RawOccultationQuery {
                julian_day: seed,
                body: 3,
                star_name: None,
                flags: 2,
                backward: false,
                one_try: false,
            },
            0,
        )
        .unwrap();
    assert_ne!(hit.0, 0);
    assert!(hit.1[2] < hit.1[0] && hit.1[3] > hit.1[0]);
    let miss = leb
        .lun_occult_when_glob_raw(
            RawOccultationQuery {
                julian_day: seed,
                body: 3,
                star_name: None,
                flags: 2,
                backward: false,
                one_try: true,
            },
            0,
        )
        .unwrap();
    assert_eq!(miss.0, 0);
    assert!(miss.1[0] > seed);
    assert_eq!(miss.1[1..], [0.0; 9]);
    let back = leb
        .lun_occult_when_glob_raw(
            RawOccultationQuery {
                julian_day: seed,
                body: 3,
                star_name: None,
                flags: 2,
                backward: true,
                one_try: true,
            },
            0,
        )
        .unwrap();
    assert!(back.1[0] < seed);
    assert_eq!(
        leb.lun_occult_when_glob_raw(
            RawOccultationQuery {
                julian_day: seed,
                body: -77,
                star_name: None,
                flags: 2,
                backward: false,
                one_try: true
            },
            0
        )
        .unwrap(),
        leb.lun_occult_when_glob_raw(
            RawOccultationQuery {
                julian_day: seed,
                body: 0,
                star_name: None,
                flags: 2,
                backward: false,
                one_try: true
            },
            0
        )
        .unwrap()
    );
    assert!(matches!(
        leb.lun_occult_when_glob_raw(
            RawOccultationQuery {
                julian_day: seed,
                body: 0,
                star_name: Some("not-a-star"),
                flags: 2,
                backward: false,
                one_try: true
            },
            0
        ),
        Err(RawOccultationError::Star(RawStarError::NotFound { .. }))
    ));
}

#[test]
fn v2_catalog_magnitude_requires_no_epoch_image_observer_or_mode() {
    use kerykeion_backend_libephemeris::RawStarError;
    use libephemeris_core::stars::fixstar2_mag;
    let plain = LibEphemerisBackend::fixed_star_magnitude_v2("Sirius").unwrap();
    assert!(plain.0.is_finite());
    assert!(!plain.1.is_empty());
    for query in ["Dog Star", "Sirius%", "wrong,alCMa"] {
        let direct = fixstar2_mag(query).unwrap();
        assert_eq!(plain.0.to_bits(), direct.0.to_bits());
        assert_eq!(plain.1, direct.1);
        assert_eq!(
            LibEphemerisBackend::fixed_star_magnitude_v2(query).unwrap(),
            plain
        );
    }
    assert!(matches!(
        LibEphemerisBackend::fixed_star_magnitude_v2("unknown%"),
        Err(RawStarError::NotFound {
            search_type: "wildcard",
            message,
        }) if message == fixstar2_mag("unknown%").unwrap_err().to_string()
    ));
    assert!(matches!(
        LibEphemerisBackend::fixed_star_magnitude_v2("²"),
        Err(RawStarError::NotFound {
            search_type: "name",
            ..
        })
    ));
}

#[test]
fn raw_star_v1_keeps_native_identity_rates_modes_sites_and_misses() {
    use kerykeion_backend_libephemeris::RawStarError;
    let mut leb = single_image_backend();
    let plain = leb.fixstar_ut_raw("Sirius", 2451545.0, 2).unwrap();
    assert_eq!(
        plain,
        leb.fixstar_ut_raw("Sirius,wrong", 2451545.0, 2).unwrap()
    );
    assert_eq!(plain.0[3..], [0.0; 3]);
    assert!(!plain.1.is_empty());
    assert_eq!(plain.2, 2);
    let moving = leb.fixstar_ut_raw("Dog Star", 2451545.0, 258).unwrap();
    assert_eq!(moving.1, plain.1);
    assert!(moving.0[3..].iter().any(|word| *word != 0.0));
    assert!(moving.0.iter().all(|word| word.is_finite()));
    assert!(matches!(
        leb.fixstar_ut_raw("Spica%", 2451545.0, 2),
        Err(RawStarError::NotFound {
            search_type: "name",
            ..
        })
    ));
    assert!(matches!(
        leb.fixstar_ut_raw("Sirius", 2451545.0, 32770),
        Err(RawStarError::MissingObserver)
    ));
    leb.set_topo(12.5, 41.9, 100.0);
    assert_eq!(
        leb.fixstar_ut_raw("Sirius", 2451545.0, 32770).unwrap().2,
        32770
    );
    leb.clear_topo();
    assert!(matches!(
        leb.fixstar_ut_raw("Sirius", 2451545.0, 32770),
        Err(RawStarError::MissingObserver)
    ));
}

#[test]
fn raw_star_v2_keeps_its_own_lookup_identity_and_native_serving() {
    let mut leb = LibEphemerisBackend::with_default_leb_file().unwrap();
    let reference = leb.fixstar2_ut_raw("Sirius", 2451545.0, 258).unwrap();
    assert_eq!(reference.0.len(), 6);
    assert!(reference.0.iter().all(|value| value.is_finite()));
    for query in ["Dog Star", "Sir%", "ignored,alCMa", ",alCMa"] {
        assert_eq!(
            leb.fixstar2_ut_raw(query, 2451545.0, 258).unwrap(),
            reference
        );
    }
    assert!(leb.fixstar2_ut_raw("Siri", 2451545.0, 2).is_err());
    assert!(leb.fixstar_ut_raw("Siri", 2451545.0, 2).is_ok());
    assert_eq!(
        leb.fixstar2_ut_raw("1", 2451545.0, 2).unwrap().1,
        LibEphemerisBackend::fixed_star_magnitude_v2("1").unwrap().1
    );
    assert!(leb.fixstar2_ut_raw("Sirius", 2451545.0, 32770).is_err());
    leb.set_topo(12.5, 41.9, 100.0);
    assert_eq!(
        leb.fixstar2_ut_raw("Sirius", 2451545.0, 32770).unwrap().2,
        32770
    );
    // The actual analytical owner cannot acquire a LEB catalog as a substitute.
}

#[test]
fn raw_star_v2_tt_keeps_direct_scale_verbatim_flags_and_actual_identity() {
    let mut leb = LibEphemerisBackend::with_default_leb_file().unwrap();
    let plain = leb.fixstar2_raw("Sirius", 2451545.0, 0).unwrap();
    assert_eq!(plain.2, 0);
    assert_eq!(plain.0[3..], [0.0; 3]);
    let moving = leb.fixstar2_raw("Sirius", 2451545.0, 258).unwrap();
    assert_eq!(moving.2, 258);
    assert!(moving.0.iter().all(|value| value.is_finite()));
    assert_eq!(moving, leb.fixstar2_raw("Sir%", 2451545.0, 258).unwrap());
    assert_eq!(
        moving,
        leb.fixstar2_raw("ignored,alCMa", 2451545.0, 258).unwrap()
    );
    // Identical numeric JDs in distinct scales are distinct physical instants.
    assert_ne!(
        moving.0,
        leb.fixstar2_ut_raw("Sirius", 2451545.0, 258).unwrap().0
    );
    for flags in [3, 7, 10, 16394, 65538] {
        assert_eq!(
            leb.fixstar2_raw("Spica", 2451545.0, flags).unwrap().2,
            flags
        );
    }
    assert!(leb.fixstar2_raw("Sirius", 2451545.0, 32770).is_err());
    leb.set_topo(12.5, 41.9, 100.0);
    assert_eq!(
        leb.fixstar2_raw("Sirius", 2451545.0, 32770).unwrap().2,
        32770
    );
}

#[test]
fn raw_star_v1_tt_retains_its_query_family_and_common_tt_serving() {
    let mut leb = LibEphemerisBackend::with_default_leb_file().unwrap();
    let direct = leb.fixstar_raw("Sirius", 2451545.0, 258).unwrap();
    assert_eq!(direct, leb.fixstar2_raw("Sirius", 2451545.0, 258).unwrap());
    assert_eq!(direct, leb.fixstar_raw("Siri", 2451545.0, 258).unwrap());
    assert_eq!(
        direct,
        leb.fixstar_raw("Sirius,wrong", 2451545.0, 258).unwrap()
    );
    assert!(leb.fixstar2_raw("Siri", 2451545.0, 258).is_err());
    assert!(leb.fixstar_raw("Sirius%", 2451545.0, 258).is_err());
    assert_eq!(leb.fixstar_raw("Spica", 2451545.0, 0).unwrap().2, 0);
    assert_ne!(
        direct.0,
        leb.fixstar_ut_raw("Sirius", 2451545.0, 258).unwrap().0
    );
    assert!(leb.fixstar_raw("Sirius", 2451545.0, 32770).is_err());
    leb.set_topo(12.5, 41.9, 100.0);
    assert_eq!(
        leb.fixstar_raw("Sirius", 2451545.0, 32770).unwrap().2,
        32770
    );
}

#[test]
fn star_magnitude_v1_retains_static_lookup_and_actual_catalog_selection() {
    use libephemeris_core::stars::fixstar_mag;
    let named = LibEphemerisBackend::fixed_star_magnitude_v1("Sirius").unwrap();
    for query in ["Siri", "Dog Star", ",alCMa", "Sirius,wrong", "Sirius,"] {
        let direct = fixstar_mag(query).unwrap();
        assert_eq!(named.0.to_bits(), direct.0.to_bits());
        assert_eq!(named.1, direct.1);
        assert_eq!(
            named,
            LibEphemerisBackend::fixed_star_magnitude_v1(query).unwrap()
        );
    }
    assert_eq!(
        named,
        LibEphemerisBackend::fixed_star_magnitude_v2("Sirius").unwrap()
    );
    assert!(LibEphemerisBackend::fixed_star_magnitude_v2("Siri").is_err());
    assert!(matches!(
        LibEphemerisBackend::fixed_star_magnitude_v1("Sirius%"),
        Err(kerykeion_backend_libephemeris::RawStarError::NotFound {
            search_type: "name",
            message,
        }) if message == fixstar_mag("Sirius%").unwrap_err().to_string()
    ));
    assert_eq!(
        LibEphemerisBackend::fixed_star_magnitude_v1("1suffix").unwrap(),
        LibEphemerisBackend::fixed_star_magnitude_v1("1").unwrap()
    );
}

#[test]
fn body_name_metadata_preserves_actual_static_families_and_selected_catalog() {
    let metadata = LibEphemerisBackend::planet_name_metadata();
    assert!(metadata.base_names.contains(&(46, "Vulcanus")));
    assert!(metadata.base_names.contains(&(56, "Selena/White Moon")));
    assert!(metadata.builtin_asteroid_names.contains(&(2060, "Chiron")));
    assert!(metadata.moon_names.contains(&(9001, "Io")));
    assert!(metadata.moon_naif.contains(&(9001, 501)));
    assert_eq!(metadata.asteroid_offset, 10000);
    assert_eq!(metadata.moon_offset, 9000);
    assert_eq!(LibEphemerisBackend::exotic_body_name(11181), "Lilith");
    assert_eq!(LibEphemerisBackend::exotic_body_name(146199), "Eris");
    assert_eq!(LibEphemerisBackend::exotic_body_name(99999), "");
    let sdk = libephemeris_core::api::SessionBuilder::new()
        .build()
        .unwrap();
    let tables = kerykeion_core::backend::positions::names::PlanetNames {
        base: &metadata.base_names,
        builtin_asteroids: &metadata.builtin_asteroid_names,
        moon_naif: metadata.moon_naif,
        moon_names: metadata.moon_names,
        asteroid_offset: metadata.asteroid_offset,
        moon_offset: metadata.moon_offset,
    };
    for id in (-32..=250_000).chain([i32::MIN, i32::MAX]) {
        let expected = sdk.get_planet_name(id).unwrap().value;
        assert_eq!(LibEphemerisBackend::planet_name(id), expected, "body {id}");
        let previous = kerykeion_core::backend::positions::names::planet_name_typed(
            id,
            &tables,
            LibEphemerisBackend::exotic_body_name,
        );
        assert_eq!(previous, expected, "body {id}");
    }
}

#[test]
fn raw_star_batch_admission_matches_the_native_branch_for_raw_modes() {
    use kerykeion_core::backend::stars::StarBatchBackend;
    use libephemeris_core::constants::{
        FLG_SIDEREAL, FLG_SWIEPH, FLG_TOPOCTR, SIDBIT_ECL_T0, SIDBIT_SSY_PLANE, SIDBIT_USER_UT,
        SIDM_J2000,
    };

    let mut backend = LibEphemerisBackend::with_default_leb_file().unwrap();
    for mode in [-256 + SIDM_J2000, -1, i32::MIN, i32::MAX]
        .into_iter()
        .chain((0..=255).flat_map(|base| {
            [0, SIDBIT_ECL_T0, SIDBIT_SSY_PLANE, SIDBIT_USER_UT, 1 << 25].map(|bits| base | bits)
        }))
    {
        let mut context = libephemeris_core::context::EphemerisContext::new();
        let _ = context.set_sidereal_mode(mode, 2_451_545.0, 23.0);
        let sdk = libephemeris_core::native::Session::from_context(context);
        backend.set_sid_mode(mode, 2_451_545.0, 23.0);
        for flags in [
            FLG_SWIEPH,
            FLG_SWIEPH | FLG_SIDEREAL,
            FLG_SWIEPH | FLG_TOPOCTR,
            FLG_SWIEPH | FLG_TOPOCTR | FLG_SIDEREAL,
        ] {
            assert_eq!(
                backend.delegated(flags),
                sdk.star_batch_delegates(flags),
                "raw mode {mode}, flags {flags}"
            );
        }
    }
}

#[test]
fn raw_star_batch_fast_retains_order_missing_slots_clock_order_and_atomic_trace() {
    use kerykeion_core::backend::stars::StarBatchPlace;

    let leb = LibEphemerisBackend::with_default_leb_file().unwrap();
    let spica = leb.fixstar_ut_raw("Spica", 2451545.0, 258).unwrap();
    let sirius = leb.fixstar_ut_raw("Sirius", 2451545.0, 258).unwrap();
    let positions: Vec<Option<StarBatchPlace>> = leb
        .batch_fixstars_ut_raw_fast(
            &["Siri", "unknown", "Spica", "Sirius"],
            2451545.0,
            258,
            true,
        )
        .unwrap();
    assert_eq!(
        positions,
        vec![
            Some(sirius.clone()),
            None,
            Some(spica.clone()),
            Some(sirius)
        ]
    );
    assert!(
        leb.batch_fixstars_ut_raw_fast(&[], f64::NAN, 2, false)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        leb.batch_fixstars_ut_raw_fast(&["unknown", ""], f64::NAN, 2, true)
            .unwrap(),
        vec![None, None]
    );
    assert!(matches!(
        leb.batch_fixstars_ut_raw_fast(&["Spica", "unknown"], f64::NAN, 2, false),
        Err(kerykeion_backend_libephemeris::RawStarError::NotFound { .. })
    ));
    // SDK4 treats a nondecimal numeric character as an unresolved name;
    // best-effort batches preserve that missing slot beside the real place.
    assert_eq!(
        leb.batch_fixstars_ut_raw_fast(&["Spica", "²"], 2451545.0, 2, true)
            .unwrap(),
        vec![
            Some(leb.fixstar_ut_raw("Spica", 2451545.0, 2).unwrap()),
            None
        ]
    );
    assert!(matches!(
        leb.batch_fixstars_ut_raw_fast(&["Spica", "²"], 2451545.0, 2, false),
        Err(kerykeion_backend_libephemeris::RawStarError::NotFound {
            search_type: "name",
            ..
        })
    ));
    let token = leb.start_tracing();
    let before = leb.trace_snapshot();
    assert!(
        leb.batch_fixstars_ut_raw_fast(&["Spica", "unknown"], 2451545.0, 258, false)
            .is_err()
    );
    assert_eq!(leb.trace_snapshot(), before);
    assert_eq!(
        leb.batch_fixstars_ut_raw_fast(&["Spica", "unknown"], 2451545.0, 258, true)
            .unwrap(),
        vec![Some(spica), None]
    );
    assert_eq!(leb.trace_snapshot().len(), 1);
    assert!(leb.reset_tracing(token));
}

#[test]
fn raw_star_deferred_records_publish_real_success_only_and_restore_parent_on_drop() {
    use kerykeion_backend_libephemeris::DeferredStarTrace;
    let leb = LibEphemerisBackend::with_default_leb_file().unwrap();
    let token = leb.start_tracing();
    let before = leb.trace_snapshot();
    {
        let _pending = DeferredStarTrace::begin();
        leb.fixstar_ut_raw("Spica", 2451545.0, 2).unwrap();
        assert_eq!(leb.trace_snapshot(), before);
    }
    assert_eq!(leb.trace_snapshot(), before);
    let completed = DeferredStarTrace::begin();
    leb.fixstar_ut_raw("Sirius", 2451545.0, 2).unwrap();
    {
        let _failed_slot = DeferredStarTrace::begin();
        leb.fixstar_ut_raw("Spica", 2451545.0, 2).unwrap();
    }
    assert_eq!(leb.trace_snapshot(), before);
    completed.publish().unwrap();
    assert_eq!(leb.trace_snapshot().len(), 1);
    assert!(leb.trace_snapshot().values().all(|source| source == "LEB"));
    assert!(leb.reset_tracing(token));
}

#[test]
fn raw_nodes_preserve_full_native_rates_method_order_and_projection_errors() {
    let leb = single_image_backend();
    for body in [1, 4] {
        let plain = leb
            .nod_aps_ut_raw(2451545.0, body, 1, 2, None, None)
            .unwrap();
        let moving = leb
            .nod_aps_ut_raw(2451545.0, body, 1, 258, None, None)
            .unwrap();
        assert!(plain.iter().all(|row| row[3..] == [0.0; 3]));
        assert!(
            moving
                .iter()
                .any(|row| row[3..].iter().any(|word| *word != 0.0))
        );
        assert!(moving.iter().flatten().all(|word| word.is_finite()));
    }
    let normal = leb.nod_aps_ut_raw(2451545.0, 4, 1, 2, None, None).unwrap();
    let focal = leb
        .nod_aps_ut_raw(2451545.0, 4, 257, 2, None, None)
        .unwrap();
    assert_ne!(
        normal[3], focal[3],
        "method focal bit reaches native orbital assembly"
    );
    let topocentric = leb
        .nod_aps_ut_raw(2451545.0, 4, 1, 32770, None, Some((12.5, 41.9, 100.0)))
        .unwrap();
    assert!(topocentric.iter().flatten().all(|word| word.is_finite()));
    assert!(topocentric.iter().all(|row| row[3..] == [0.0; 3]));

    for body in [-1, 10, 11, 12, 13] {
        assert!(
            leb.nod_aps_ut_raw(2451545.0, body, 1, 258, None, None)
                .is_err()
        );
    }
}

#[test]
fn raw_phenomena_keep_all_native_words_actual_source_and_top_domain() {
    let path = native_context::core_file();
    let leb = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    let context = native_context::bound_context([path]);
    let direct = context.primary_session_builder().build().unwrap();
    for body in [0, 1, 4] {
        let (flags, values) = leb.pheno_ut_raw(2451545.0, body, 258, None, None).unwrap();
        let expected = direct.pheno_ut(2451545.0, body, 258).unwrap();
        assert_eq!(flags, expected.returned_flags);
        assert!(values.map(f64::to_bits) == expected.values.map(f64::to_bits));
        let tt = leb.pheno_tt_raw(2451545.0, body, 258, None, None).unwrap();
        let expected_tt = direct.pheno(2451545.0, body, 258).unwrap();
        assert!(tt.map(f64::to_bits) == expected_tt.values.map(f64::to_bits));
        assert_eq!(flags, 258, "native returned flags, not a public echo");
        assert!(values.iter().all(|word| word.is_finite()));
        assert!(values[6..].iter().all(|word| *word == 0.0));
        if body == 1 {
            assert!(values[5] > 0.0, "Moon parallax must survive transport");
        }
    }
    assert!(
        leb.pheno_ut_raw(2451545.0, 1, 32770, None, None)
            .unwrap_err()
            .to_string()
            .contains("explicit observer")
    );

    assert!(leb.pheno_ut_raw(f64::NAN, 1, 2, None, None).is_err());
}

#[test]
fn raw_event_status_arrays_and_star_names_use_actual_native_searches() {
    let leb = single_image_backend();
    for rsmi in [1, 2, 4, 8] {
        for star in [None, Some("Sirius")] {
            let (status, times) = leb
                .rise_trans_raw(RawRiseTransitQuery {
                    julian_day: 2451545.0,
                    body: 0,
                    star_name: star,
                    rsmi,
                    geopos: [12.5, 41.9, 1200.0],
                    pressure: 900.0,
                    temperature: -5.0,
                    flags: 2,
                })
                .unwrap();
            assert_eq!(status, 0);
            assert!(times[0] > 2451545.0, "real event must follow the UT seed");
            assert!(times[1..].iter().all(|word| *word == 0.0));
        }
    }
    let (status, times) = leb
        .rise_trans_raw(RawRiseTransitQuery {
            julian_day: 2451545.0,
            body: 0,
            star_name: None,
            rsmi: 1,
            geopos: [12.5, 89.0, 0.0],
            pressure: 0.0,
            temperature: 0.0,
            flags: 2,
        })
        .unwrap();
    assert_eq!(status, -2);
    assert!(times.iter().all(|word| *word == 0.0));
}

#[test]
fn gauquelin_methods_and_factory_default_retain_explicit_observer() {
    let leb = single_image_backend();
    let jd = 2451545.0;
    let site = [12.5, 41.9, 1200.0];
    let request = GauquelinSectorRequest {
        julian_day: jd,
        body: BodyId(1),
        point: AstrologicalPoint::Moon,
        observer: (site[0], site[1], site[2]),
    };
    // The source factory omits flags, selecting the raw topocentric default.
    let l = leb
        .gauquelin_sector_raw(
            1,
            None,
            GauquelinRequest {
                day: jd,
                method: 0,
                observer: site,
                pressure: 0.0,
                temperature: 0.0,
                flags: 32770,
            },
            None,
        )
        .unwrap();
    assert!(
        leb.gauquelin_sector(&request).unwrap() == l,
        "LEB factory must use source topocentric default"
    );
    for method in 0..6 {
        for value in [
            leb.gauquelin_sector_raw(
                0,
                None,
                GauquelinRequest {
                    day: jd,
                    method,
                    observer: site,
                    pressure: 900.0,
                    temperature: -5.0,
                    flags: 32770,
                },
                None,
            )
            .unwrap(),
            leb.gauquelin_sector_raw(
                0,
                Some("Sirius"),
                GauquelinRequest {
                    day: jd,
                    method,
                    observer: site,
                    pressure: 900.0,
                    temperature: -5.0,
                    flags: 32770,
                },
                None,
            )
            .unwrap(),
        ] {
            assert!((1.0..37.0).contains(&value));
        }
    }
    for method in 2..6 {
        assert!(
            leb.gauquelin_sector_raw(
                0,
                None,
                GauquelinRequest {
                    day: jd,
                    method,
                    observer: [12.5, 89.0, 0.0],
                    pressure: 0.0,
                    temperature: 0.0,
                    flags: 32770
                },
                None
            )
            .is_err()
        );
    }
}

/// Both producers serve the same consumer request through their own adapters.
/// Run sequentially: this does not claim isolation from arbitrary native callers.
fn workload(
    backend: &(impl PositionService + HouseService),
    source: EphemerisSource,
    house_source: EphemerisSource,
) {
    for zodiac in [ZodiacType::Tropical, ZodiacType::Sidereal] {
        let sidereal = (zodiac == ZodiacType::Sidereal).then_some(SiderealMode::Lahiri);
        for (id, point) in [(0, AstrologicalPoint::Sun), (1, AstrologicalPoint::Moon)] {
            let request = PositionRequest {
                julian_day: 2451545.0,
                body: BodyId(id),
                point,
                zodiac,
                sidereal,
                custom_ayanamsa_t0: None,
                custom_ayanamsa_ayan_t0: None,
                perspective: Perspective::ApparentGeocentric,
                observer: None,
                planetocentric_center: None,
            };
            let value = backend
                .position(&request)
                .expect("required body must serve");
            assert_eq!(value.source, source);
            assert!(value.source_is_requested);
            assert!((0.0..360.0).contains(&value.longitude));
            assert!(
                [
                    value.latitude,
                    value.distance,
                    value.longitude_speed,
                    value.latitude_speed,
                    value.distance_speed,
                    value.declination,
                ]
                .into_iter()
                .all(f64::is_finite)
            );
            let mut invalid = request;
            invalid.julian_day = f64::NAN;
            assert!(backend.position(&invalid).is_err());
        }
        let ring = backend
            .houses(&HouseRequest {
                julian_day: 2451545.0,
                latitude: 41.9,
                longitude: 12.5,
                system: HouseSystem::Placidus,
                zodiac,
                sidereal,
                custom_ayanamsa_t0: None,
                custom_ayanamsa_ayan_t0: None,
                perspective: Perspective::ApparentGeocentric,
                observer: None,
                context: "consumer contract".into(),
                polar_strategy: PolarStrategy::SubstituteSystem,
            })
            .expect("ordinary house ring must serve");
        assert_eq!(ring.source, house_source);
        assert_eq!(ring.source_is_requested, house_source == source);
        assert!(ring.polar_fallback.is_none());
        assert!(ring.cusps.into_iter().all(|x| (0.0..360.0).contains(&x)));
        assert!(ring.cusp_speeds.into_iter().all(f64::is_finite));
    }
}

/// Check complete raw arrays, custom time and refusal policy on selected engines.
///
/// Uses one finite ordinary UT instant in tropical/Lahiri frames, retains every
/// auxiliary degree word and degree/day sector rate, then checks invalid inputs
/// and raw polar errors. Custom time returns hours; Delta-T returns days. No reference outputs or residuals are stored and no numerical
/// cross-engine agreement or atomic native configuration is asserted.
fn raw_house_workload(backend: &(impl HouseService + TimeAngleService)) {
    let mut request = HouseCalculationRequest {
        julian_day: 2460111.0208333335,
        latitude: 41.9,
        longitude: 12.5,
        division: HouseDivision::Houses(HouseSystem::Placidus),
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
    };
    for zodiac in [ZodiacType::Tropical, ZodiacType::Sidereal] {
        request.zodiac = zodiac;
        request.sidereal = Some(SiderealMode::Lahiri);
        for code in "ABCDFHIiKLMNOPQRSTUVWXY".chars() {
            request.division = HouseDivision::Houses(HouseSystem::from_code(code).unwrap());
            let result = backend.houses_full(&request).unwrap();
            assert_eq!(result.cusps.len(), 12);
            assert_eq!(result.cusp_speeds.len(), 12);
            assert!(
                result
                    .cusps
                    .iter()
                    .chain(&result.cusp_speeds)
                    .chain(&result.angles)
                    .chain(&result.angle_speeds)
                    .all(|x| x.is_finite())
            );
        }
        request.division = HouseDivision::Gauquelin;
        let sectors = backend.houses_full(&request).unwrap();
        assert_eq!(sectors.cusps.len(), 36);
        assert_eq!(sectors.cusp_speeds.len(), 36);
    }
    request.division = HouseDivision::Houses(HouseSystem::Placidus);
    request.zodiac = ZodiacType::Tropical;
    request.latitude = 78.0;
    assert!(backend.houses_full(&request).is_err());
    request.latitude = 91.0;
    assert!(backend.houses_full(&request).is_err());
    request.latitude = 41.9;
    request.julian_day = f64::NAN;
    assert!(backend.houses_full(&request).is_err());
    request.julian_day = 2460111.0208333335;
    request.zodiac = ZodiacType::Sidereal;
    request.sidereal = Some(SiderealMode::User);
    assert!(backend.houses_full(&request).is_err());
    request.custom_ayanamsa_t0 = Some(f64::NAN);
    request.custom_ayanamsa_ayan_t0 = Some(24.0);
    assert!(backend.houses_full(&request).is_err());
    for (eps, nut) in [
        (Some(23.4), Some(0.0)),
        (Some(23.4), None),
        (None, Some(0.0)),
    ] {
        let hours = backend
            .greenwich_sidereal_time_custom(2460111.0208333335, eps, nut)
            .unwrap();
        assert!(hours.is_finite() && (0.0..24.0).contains(&hours));
    }
    assert!(
        backend
            .greenwich_sidereal_time_custom(2451545.0, Some(f64::NAN), None)
            .is_err()
    );
    assert!(
        backend
            .delta_t_days(2460111.0208333335)
            .unwrap()
            .is_finite()
    );
    assert!(backend.delta_t_days(f64::NAN).is_err());
}

#[test]
fn existing_adapters_retain_complete_raw_house_arrays_and_raw_errors() {
    let leb = LibEphemerisBackend::with_default_leb_file()
        .expect("requires KERYKEION_LEB_FILE or installed base_core.leb2");
    raw_house_workload(&leb);
}

#[test]
fn degenerate_phenomena_need_no_date_image_or_owner() {
    for body in [14, -1] {
        let values = LibEphemerisBackend::degenerate_phenomena(body).unwrap();
        assert_eq!(values.len(), 20);
    }
    for body in [0, 1, 999999] {
        assert!(LibEphemerisBackend::degenerate_phenomena(body).is_none());
    }
}

#[test]
fn sunshine_zero_declination_retains_complete_geometry_and_owner_errors() {
    let mut backend = LibEphemerisBackend::with_default_leb_file().unwrap();
    for system in ['I', 'i'] {
        for day in [2451545.0, 2460111.0208333335] {
            let (cusps, angles) = backend
                .tropical_houses_zero_solar_declination(day, 41.9, 12.5, system)
                .unwrap();
            assert_eq!(cusps.len(), 12);
            assert!(
                cusps
                    .iter()
                    .chain(angles.iter())
                    .all(|word| word.is_finite())
            );
            let repeated = backend
                .tropical_houses_zero_solar_declination(day, 41.9, 12.5, system)
                .unwrap();
            assert_eq!((cusps, angles), repeated);
        }
    }
    assert!(
        backend
            .tropical_houses_zero_solar_declination(2451545.0, 41.9, 12.5, 'P')
            .is_err()
    );
    assert!(
        backend
            .tropical_houses_zero_solar_declination(f64::NAN, 41.9, 12.5, 'I')
            .is_err()
    );
    backend.close();
    assert!(
        backend
            .tropical_houses_zero_solar_declination(2451545.0, 41.9, 12.5, 'I')
            .is_err()
    );
}

#[test]
fn tt_ayanamsa_results_keep_scale_and_mean_selection() {
    let leb = LibEphemerisBackend::with_default_leb_file().unwrap();
    let jd_tt = 2460111.0208333335;
    for mode in [
        SiderealModeWithParams {
            mode: SiderealMode::FaganBradley,
            custom_t0: None,
            custom_ayan_t0: None,
        },
        SiderealModeWithParams {
            mode: SiderealMode::Lahiri,
            custom_t0: None,
            custom_ayan_t0: None,
        },
        SiderealModeWithParams::user(2451545.0, 24.0),
    ] {
        for flags in [0, 2, 64, 66, 258, 65538, 65858] {
            let l = leb.ayanamsa_ex_tt(jd_tt, mode, flags).unwrap();
            assert_ne!(l.0, 0);
            assert!(l.1.is_finite());
        }

        assert_ne!(
            leb.ayanamsa_ex_tt(jd_tt, mode, 64).unwrap().1,
            leb.ayanamsa_ex_ut(jd_tt, mode, 64).unwrap().1
        );

        assert!(leb.ayanamsa_ex_tt(jd_tt, mode, 512).is_err());
    }
    let incomplete = SiderealModeWithParams {
        mode: SiderealMode::User,
        custom_t0: None,
        custom_ayan_t0: None,
    };

    assert!(leb.ayanamsa_ex_tt(jd_tt, incomplete, 0).is_err());
}

#[test]
fn raw_house_name_metadata_needs_no_backend_owner() {
    for code in "PKORCEAWMBTUGVXHFSLQNYDIiJ".chars() {
        assert!(!LibEphemerisBackend::house_name(code as u32).is_empty());
    }
    assert_eq!(
        LibEphemerisBackend::house_name('G' as u32),
        LibEphemerisBackend::house_name('g' as u32)
    );
    assert_ne!(
        LibEphemerisBackend::house_name('I' as u32),
        LibEphemerisBackend::house_name('i' as u32)
    );
    assert_eq!(LibEphemerisBackend::house_name('?' as u32), "");
    assert_eq!(LibEphemerisBackend::house_name(55296), "");
}

#[test]
fn pure_coordinate_rotation_preserves_direction_without_a_bound_owner() {
    for (longitude, latitude) in [(45.0, 10.0), (359.999, -89.9), (-10.0, 120.0)] {
        for obliquity in [-23.44, -0.0, 23.44] {
            let actual =
                LibEphemerisBackend::rotate_coordinates(longitude, latitude, obliquity).unwrap();
            let direct =
                libephemeris_core::native::cotrans(longitude, latitude, 1.0, obliquity).unwrap();
            assert!(actual.map(f64::to_bits) == [direct[0], direct[1]].map(f64::to_bits));
        }
    }
    {
        let values = LibEphemerisBackend::rotate_coordinates(90.0, 0.0, -23.44).unwrap();
        assert!(values.into_iter().all(f64::is_finite));
        assert!(values[1] > 0.0);
    }
    {
        let values = LibEphemerisBackend::rotate_coordinates(90.0, 0.0, 23.44).unwrap();
        assert!(values[1] < 0.0);
    }

    assert!(LibEphemerisBackend::rotate_coordinates(0.0, 0.0, f64::INFINITY).is_err());
}

#[test]
fn raw_planetcentric_tt_retains_native_flags_shapes_and_source_errors() {
    let leb = LibEphemerisBackend::with_default_leb_file().unwrap();
    let (values, flags) = leb.calc_pctr_tt(2451545.0, 4, 5, 258, None).unwrap();
    assert!(values.into_iter().all(f64::is_finite));
    assert_eq!(flags, 258);
    assert!(values[2] > 0.0);
    let (no_speed, flags) = leb.calc_pctr_tt(2451545.0, 4, 5, 2, None).unwrap();
    assert_eq!(flags, 2);
    assert_eq!(&no_speed[3..], &[0.0; 3]);
    let (_, flags) = leb.calc_pctr_tt(2451545.0, 4, 5, 258 | 8, None).unwrap();
    assert_eq!(flags & 8, 0);
    assert_eq!(flags & 1536, 1536);
    assert!(leb.calc_pctr_tt(f64::NAN, 4, 5, 258, None).is_err());
}

#[test]
fn raw_horizon_triples_preserve_existing_projection_and_atmosphere() {
    let path = native_context::core_file();
    let leb = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    let context = native_context::bound_context([path]);
    let lib_sdk = context.primary_session_builder().build().unwrap();
    let jd = 2451545.0;
    let geo = [12.5, 41.9, 123.0];
    let angles = [270.0, 10.0];
    for flag in [0, 1] {
        for pressure in [0.0, 900.0] {
            let expected = lib_sdk
                .azalt(jd, flag, geo, pressure, 12.0, angles[0], angles[1])
                .unwrap();
            let words = [
                expected.azimuth,
                expected.true_altitude,
                expected.apparent_altitude,
            ];
            assert_eq!(
                leb.azalt(jd, flag, geo, pressure, 12.0, angles)
                    .unwrap()
                    .map(f64::to_bits),
                words.map(f64::to_bits)
            );
        }
    }
    let request = HorizontalRequest {
        julian_day: jd,
        tropical_longitude: angles[0],
        ecliptic_latitude: angles[1],
        observer: (geo[0], geo[1], geo[2]),
    };
    {
        let (raw, existing, explicit, negative) = (
            leb.azalt(jd, 0, geo, 0.0, 0.0, angles).unwrap(),
            leb.horizontal(&request).unwrap(),
            leb.azalt(jd, 0, geo, 900.0, 0.0, angles).unwrap(),
            leb.azalt(jd, 0, geo, -1.0, 0.0, angles).unwrap(),
        );
        assert!(raw.into_iter().all(f64::is_finite));
        assert_eq!(raw[0], existing.azimuth);
        assert_eq!(raw[1], existing.altitude);
        assert_eq!(raw[0], explicit[0]);
        assert_eq!(raw[1], explicit[1]);
        assert_ne!(raw[2], explicit[2]);
        assert_eq!(raw, negative);
    }

    assert!(leb.azalt(f64::NAN, 0, geo, 0.0, 0.0, angles).is_err());
}

#[test]
fn pure_rate_rotation_retains_sign_and_identity_without_a_bound_owner() {
    for (longitude, latitude) in [(45.0, 10.0), (270.0, 90.0), (-10.0, 120.0)] {
        for obliquity in [-23.44, -0.0, 23.44] {
            let actual = LibEphemerisBackend::rotate_coordinates_with_rates(
                longitude, latitude, 1.0, -0.1, obliquity,
            )
            .unwrap();
            let (position, speed) = libephemeris_core::native::cotrans_sp(
                longitude, latitude, 1.0, 1.0, -0.1, 0.0, obliquity,
            )
            .unwrap();
            assert!(
                actual.map(f64::to_bits)
                    == [position[0], position[1], speed[0], speed[1]].map(f64::to_bits)
            );
        }
    }
    {
        let rotate = LibEphemerisBackend::rotate_coordinates_with_rates;
        let unchanged = rotate(45.0, 10.0, 1.0, 0.1, 0.0).unwrap();
        for (value, expected) in unchanged.into_iter().zip([45.0, 10.0, 1.0, 0.1]) {
            assert!((value - expected).abs() < 1e-12);
        }
        assert!(rotate(90.0, 0.0, 1.0, 0.1, -23.44).unwrap()[1] > 0.0);
        assert!(rotate(90.0, 0.0, 1.0, 0.1, 23.44).unwrap()[1] < 0.0);
        for (value, expected) in rotate(-10.0, 120.0, 1.0, 0.1, 0.0)
            .unwrap()
            .into_iter()
            .zip([170.0, 60.0, 1.0, -0.1])
        {
            assert!((value - expected).abs() < 1e-9);
        }
        assert_eq!(rotate(270.0, 90.0, 0.1, 0.2, 0.0).unwrap()[3], 0.0);
        assert!(rotate(45.0, 10.0, f64::NAN, 0.1, 23.44).is_err());
    }
}

#[test]
fn raw_ayanamsa_results_retain_native_flags_and_mean_selection() {
    let leb = LibEphemerisBackend::with_default_leb_file().unwrap();
    let jd = 2460111.0208333335;
    for mode in [
        SiderealModeWithParams {
            mode: SiderealMode::FaganBradley,
            custom_t0: None,
            custom_ayan_t0: None,
        },
        SiderealModeWithParams {
            mode: SiderealMode::Lahiri,
            custom_t0: None,
            custom_ayan_t0: None,
        },
        SiderealModeWithParams::user(2451545.0, 24.0),
    ] {
        let l = leb.ayanamsa_ex_ut(jd, mode, 2).unwrap();
        assert_ne!(l.0, 0);

        assert_eq!(l.1, leb.ayanamsa(jd, mode).unwrap());
        for flags in [0, 64, 66, 258, 65538, 65858] {
            assert!(leb.ayanamsa_ex_ut(jd, mode, flags).unwrap().1.is_finite());
        }

        assert_ne!(l.1, leb.ayanamsa_ex_ut(jd, mode, 66).unwrap().1);

        assert!(leb.ayanamsa_ex_ut(f64::NAN, mode, 2).is_err());
    }
    assert!(!LibEphemerisBackend::ayanamsa_name(0).is_empty());
    assert_eq!(LibEphemerisBackend::ayanamsa_name(255), "");
    assert_eq!(
        LibEphemerisBackend::ayanamsa_name(1),
        LibEphemerisBackend::ayanamsa_name(257)
    );
}

#[test]
fn existing_adapters_run_one_consumer_workload_without_a_shared_producer_facade() {
    let leb = LibEphemerisBackend::with_default_leb_file()
        .expect("requires KERYKEION_LEB_FILE or installed base_core.leb2");
    workload(&leb, EphemerisSource::Leb, EphemerisSource::Leb);
}

#[test]
fn raw_sidereal_override_changes_native_values_without_owner_contamination() {
    let mode = SiderealModeWithParams::user(2451545.0, 24.0);
    let jd = 2460111.0208333335;
    let mut leb = LibEphemerisBackend::with_leb_file(native_context::core_file()).unwrap();

    let unset = leb.ayanamsa_ex_ut(jd, mode, 64).unwrap();
    leb.set_sid_mode(1, 0.0, 0.0);

    let selected = leb.ayanamsa_ex_ut(jd, mode, 64).unwrap();
    assert_ne!(unset.1, selected.1);
    let named = SiderealModeWithParams {
        mode: SiderealMode::Lahiri,
        custom_t0: None,
        custom_ayan_t0: None,
    };
    let independent = LibEphemerisBackend::with_default_leb_file().unwrap();
    assert_eq!(selected, independent.ayanamsa_ex_ut(jd, named, 64).unwrap());

    leb.set_sid_mode(255 | 1024, 2451545.0, 24.0);
    assert_ne!(
        leb.ayanamsa_ex_tt(jd, named, 64).unwrap().1,
        independent.ayanamsa_ex_tt(jd, mode, 64).unwrap().1
    );
    leb.set_sid_mode(18, 0.0, 0.0);
    let mut context = native_context::bound_context([std::path::PathBuf::from(leb.label())]);
    assert!(context.set_sidereal_mode(18, 0.0, 0.0).is_empty());
    let expected = libephemeris_core::native::Session::from_context(context)
        .nod_aps_ut(jd, 4, 1, 65538)
        .expect("the selected public SDK node/apse operation serves this mode");
    let actual = leb
        .nod_aps_ut_raw(jd, 4, 1, 65538, None, None)
        .expect("the adapter preserves the selected native operation");
    for point in 0..4 {
        for word in 0..6 {
            assert!(
                actual[point][word].to_bits()
                    == [
                        expected.ascending,
                        expected.descending,
                        expected.perihelion,
                        expected.aphelion
                    ][point][word]
                        .to_bits(),
                "native sidereal node/apse transport at point {point}, word {word}"
            );
        }
    }
    leb.clear_sid_mode();

    assert_eq!(unset, leb.ayanamsa_ex_ut(jd, mode, 64).unwrap());
}

#[test]
fn global_observer_overrides_stale_request_and_clear_restores_missing_site() {
    let request = PositionRequest {
        julian_day: 2460111.0208333335,
        body: BodyId(1),
        point: AstrologicalPoint::Moon,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::Topocentric,
        observer: Some((12.5, 41.9, 100.0)),
        planetocentric_center: None,
    };
    let mut leb = LibEphemerisBackend::with_default_leb_file().unwrap();

    let initial_leb = leb.position(&request).unwrap().longitude;

    leb.set_topo(-74.0, 40.7, 10.0);

    assert_ne!(initial_leb, leb.position(&request).unwrap().longitude);

    leb.clear_topo();

    assert!(leb.position(&request).is_err());

    leb.use_request_topo();

    assert_eq!(initial_leb, leb.position(&request).unwrap().longitude);

    leb.set_topo(360.0, 0.0, -500.0);
    assert!(leb.position(&request).unwrap().longitude.is_finite());
}
