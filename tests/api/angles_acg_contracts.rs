//! Direct contracts for degree geometry, Julian civil labels and typed cartography.

use std::cell::RefCell;

use kerykeion_core::backend::EquatorialPosition;
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::angles::{
    AngleField, PointGeometry, angle_is_its_cusp, angle_is_its_cusp_with_tolerance,
    coincident_groups_by, coincident_longitude_groups, coincident_longitude_groups_with_tolerance,
    configured_angle_house_identities, cusps_are_a_house_division_with_tolerances,
    days_in_proleptic_julian_month, format_ancient_iso_source, house_spans,
    house_spans_with_tolerance, julian_day_julian_calendar, modulo_degrees, normalize_degree,
};
use kerykeion_core::foundation::enums::{HouseName, Sign};
use kerykeion_core::sky::astro_cartography::{
    AcgEphemeris, AcgLatitudes, AcgLineType, AcgNumber, AcgPlanet, AcgPlanets, AcgPreparedOptions,
    AcgSettings, compute_prepared, prepare_options, prepare_subject,
};
use kerykeion_core::{KerykeionError, Result};

#[test]
fn angular_point_geometry_keeps_checked_sign_position_and_modulo_boundary() {
    let point = PointGeometry::from_longitude(-660.25).unwrap();
    assert_eq!(point.longitude().to_bits(), 59.75_f64.to_bits());
    assert_eq!(point.position().to_bits(), 29.75_f64.to_bits());
    assert_eq!(point.sign(), Sign::Tau);
    let origin = PointGeometry::from_longitude(-0.0).unwrap();
    assert_eq!(origin.longitude().to_bits(), 0.0_f64.to_bits());
    assert_eq!(origin.position().to_bits(), 0.0_f64.to_bits());
    assert_eq!(origin.sign(), Sign::Ari);
    assert_eq!(modulo_degrees(-0.0).to_bits(), 0.0_f64.to_bits());
    assert_eq!(modulo_degrees(-721.25).to_bits(), 358.75_f64.to_bits());
    assert_eq!(modulo_degrees(-1e-14).to_bits(), 360.0_f64.to_bits());
    assert_eq!(normalize_degree(-1e-14).to_bits(), 0.0_f64.to_bits());
    assert!(modulo_degrees(f64::INFINITY).is_nan());
    assert!(modulo_degrees(f64::NAN).is_nan());
}

#[test]
fn house_span_policies_preserve_direction_captured_winding_and_strict_cusp_width() {
    let forward = std::array::from_fn(|index| index as f64 * 30.0);
    let reverse = std::array::from_fn(|index| modulo_degrees(-(index as f64 * 30.0)));
    assert_eq!(house_spans(&forward), ([30.0; 12], [false; 12]));
    assert_eq!(house_spans(&reverse), ([30.0; 12], [true; 12]));
    let overlapping = [
        0.0, 120.0, 30.0, 60.0, 90.0, 150.0, 180.0, 210.0, 240.0, 270.0, 300.0, 330.0,
    ];
    let (shortest, reversed) = house_spans_with_tolerance(&overlapping, 0.0);
    assert_eq!(
        shortest,
        [
            120.0, 90.0, 30.0, 30.0, 60.0, 30.0, 30.0, 30.0, 30.0, 30.0, 30.0, 30.0
        ]
    );
    assert_eq!(
        reversed,
        [
            false, true, false, false, false, false, false, false, false, false, false, false
        ]
    );
    let (winding, directed) = house_spans_with_tolerance(&overlapping, 360.0);
    assert_eq!(
        winding,
        [
            120.0, 270.0, 30.0, 30.0, 60.0, 30.0, 30.0, 30.0, 30.0, 30.0, 30.0, 30.0
        ]
    );
    assert_eq!(directed, [false; 12]);
    assert!(!cusps_are_a_house_division_with_tolerances(
        &overlapping,
        0.0,
        0.0
    ));
    assert!(cusps_are_a_house_division_with_tolerances(
        &overlapping,
        360.0,
        0.0
    ));
    assert!(!cusps_are_a_house_division_with_tolerances(
        &forward, 0.0, 30.0
    ));
    assert!(cusps_are_a_house_division_with_tolerances(
        &reverse, 0.0, 29.5
    ));
}

#[test]
fn configured_angles_keep_captured_order_strict_distance_and_checked_indices() {
    let cusps = std::array::from_fn(|index| index as f64 * 30.0);
    assert!(angle_is_its_cusp(360.0, &cusps, 0));
    assert!(!angle_is_its_cusp(360.0, &cusps, 1));
    assert!(angle_is_its_cusp_with_tolerance(30.25, &cusps, 1, 0.5));
    assert!(!angle_is_its_cusp_with_tolerance(30.25, &cusps, 1, 0.25));
    let indices = [
        (AngleField::ImumCoeli, 3),
        (AngleField::Descendant, 6),
        (AngleField::Ascendant, 0),
        (AngleField::MediumCoeli, 9),
    ];
    assert_eq!(
        configured_angle_house_identities(&cusps, 360.25, 269.75, &indices, 0.5).unwrap(),
        [
            (AngleField::ImumCoeli, HouseName::FourthHouse),
            (AngleField::Descendant, HouseName::SeventhHouse),
            (AngleField::Ascendant, HouseName::FirstHouse),
            (AngleField::MediumCoeli, HouseName::TenthHouse),
        ]
    );
    assert!(
        configured_angle_house_identities(&cusps, 360.25, 269.75, &indices, 0.25)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        configured_angle_house_identities(&cusps, 0.0, 270.0, &[(AngleField::Ascendant, 12)], 0.5)
            .unwrap_err(),
        KerykeionError::InvalidConfiguration("angle cusp index must be between 0 and 11".into())
    );
}

#[test]
fn cusp_coincidences_are_transitive_ordered_and_stop_at_first_callback_error() {
    assert_eq!(
        coincident_longitude_groups(&[0.0, 45.0, 360.0, f64::NAN, 45.0, 90.0]),
        vec![vec![1, 3], vec![2, 5]]
    );
    assert_eq!(
        coincident_longitude_groups_with_tolerance(
            &[0.0, 0.5, 1.0, 90.0, 90.75, 91.0, f64::NAN],
            0.75
        ),
        vec![vec![1, 2, 3], vec![5, 6]]
    );
    let mut calls = Vec::new();
    let groups = coincident_groups_by(5, |first, second| {
        calls.push((first, second));
        Ok::<bool, &'static str>(matches!((first, second), (0, 2) | (1, 3) | (2, 4)))
    })
    .unwrap();
    assert_eq!(groups, vec![vec![1, 3, 5], vec![2, 4]]);
    assert_eq!(
        calls,
        [
            (0, 1),
            (0, 2),
            (0, 3),
            (0, 4),
            (1, 2),
            (1, 3),
            (1, 4),
            (2, 3),
            (2, 4),
            (3, 4)
        ]
    );
    calls.clear();
    assert_eq!(
        coincident_groups_by(5, |first, second| {
            calls.push((first, second));
            if (first, second) == (1, 2) {
                Err("predicate stopped")
            } else {
                Ok(false)
            }
        }),
        Err("predicate stopped")
    );
    assert_eq!(calls, [(0, 1), (0, 2), (0, 3), (0, 4), (1, 2)]);
}

#[test]
fn julian_civil_arithmetic_keeps_bce_leaps_epoch_and_source_signed_hour_format() {
    for (year, month, last_day) in [
        (0, 2, 29),
        (-100, 2, 29),
        (-101, 2, 28),
        (-1, 4, 30),
        (0, 13, 0),
    ] {
        assert_eq!(days_in_proleptic_julian_month(year, month), last_day);
    }
    assert_eq!(
        julian_day_julian_calendar(-4712, 1, 1, 12.0).to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(
        julian_day_julian_calendar(-4712, 1, 1, 0.0).to_bits(),
        (-0.5_f64).to_bits()
    );
    let difference =
        julian_day_julian_calendar(-100, 3, 1, 0.0) - julian_day_julian_calendar(-100, 2, 28, 0.0);
    assert_eq!(difference.to_bits(), 2.0_f64.to_bits());
    assert_eq!(
        format_ancient_iso_source(-1, 12, 31, 24.0, 95.0 / 60.0),
        "0000-01-01T00:00:00+01:35"
    );
    assert_eq!(
        format_ancient_iso_source(0, 2, 29, -1.0 / 3600.0, -1.0 / 3600.0),
        "0000-02-29T-1:59:59-00:00:01"
    );
    assert_eq!(
        format_ancient_iso_source(0, 1, 1, 0.5 / 3600.0, 0.0),
        "0000-01-01T00:00:00+00:00"
    );
}

fn latitude_pair() -> AcgLatitudes {
    AcgLatitudes {
        values: Some(vec![AcgNumber::number(-1.0), AcgNumber::number(1.0)]),
        representation: "[-1.0, 1.0]".into(),
    }
}

fn planet(name: &str) -> AcgPlanet {
    AcgPlanet {
        name: Some(name.into()),
        representation: format!("'{name}'"),
    }
}

fn invalid(message: &str) -> KerykeionError {
    KerykeionError::InvalidConfiguration(message.into())
}

#[test]
fn cartography_option_carriers_preserve_captured_shapes_order_and_diagnostics() {
    let signed = AcgNumber::number(-0.0);
    assert!(signed.real);
    assert_eq!(signed.value.unwrap().to_bits(), (-0.0_f64).to_bits());
    assert_eq!(signed.representation, "-0.0");
    assert_eq!(AcgNumber::number(f64::NAN).representation, "nan");
    let settings = AcgSettings {
        planets: ["Moon", "Sun", "Moon", "Mars"].map(str::to_owned).to_vec(),
        max_projected_points: 32,
    };
    let step = AcgNumber::number(1.0);
    let latitudes = latitude_pair();
    let default = prepare_options(&step, &latitudes, &AcgPlanets::Default, &settings).unwrap();
    assert_eq!(default.requested(), ["Moon", "Sun", "Mars"]);
    let values = AcgPlanets::Values(vec![planet("Sun"), planet("Moon"), planet("Sun")]);
    let AcgPlanets::Values(entries) = &values else {
        panic!("ordered entries");
    };
    assert_eq!(
        entries
            .iter()
            .map(|value| value.name.as_deref())
            .collect::<Vec<_>>(),
        [Some("Sun"), Some("Moon"), Some("Sun")]
    );
    let explicit = prepare_options(&step, &latitudes, &values, &settings).unwrap();
    assert_eq!(explicit.requested(), ["Sun", "Moon"]);
    assert!(
        prepare_options(&step, &latitudes, &AcgPlanets::Values(vec![]), &settings)
            .unwrap()
            .requested()
            .is_empty()
    );

    let malformed = AcgLatitudes {
        values: None,
        representation: "<latitude container>".into(),
    };
    let nonreal = AcgNumber {
        real: false,
        value: Some(14.0),
        representation: "<step operand>".into(),
    };
    let unknown = AcgPlanets::Values(vec![
        AcgPlanet {
            name: None,
            representation: "<nonstring planet>".into(),
        },
        AcgPlanet {
            name: Some("Ceres".into()),
            representation: "<unknown Ceres>".into(),
        },
        planet("Moon"),
    ]);
    assert_eq!(
        prepare_options(&nonreal, &malformed, &AcgPlanets::WrongShape, &settings).unwrap_err(),
        invalid("planets must be a sequence of supported planet names, not a string.")
    );
    assert_eq!(
        prepare_options(&nonreal, &malformed, &unknown, &settings).unwrap_err(),
        invalid(
            "Unknown astro-cartography planets: [<nonstring planet>, <unknown Ceres>]. Valid values: Moon, Sun, Moon, Mars."
        )
    );
    assert_eq!(
        prepare_options(&nonreal, &malformed, &AcgPlanets::Default, &settings).unwrap_err(),
        invalid("step must be a finite positive number of degrees, got <step operand>.")
    );
    let unconverted = AcgNumber {
        real: true,
        value: None,
        representation: "<failed scalar>".into(),
    };
    assert_eq!(
        prepare_options(&unconverted, &latitudes, &AcgPlanets::Default, &settings).unwrap_err(),
        invalid("step must be a finite positive number of degrees, got <failed scalar>.")
    );
    assert_eq!(
        prepare_options(&step, &malformed, &AcgPlanets::Default, &settings).unwrap_err(),
        invalid("lat_range must contain exactly two numeric latitudes, got <latitude container>.")
    );
    let mut nonreal_latitude = latitude_pair();
    nonreal_latitude.values.as_mut().unwrap()[1].real = false;
    assert_eq!(
        prepare_options(&step, &nonreal_latitude, &AcgPlanets::Default, &settings).unwrap_err(),
        invalid("lat_range must contain two finite numeric latitudes, got [-1.0, 1.0].")
    );
}

#[derive(Debug, PartialEq)]
enum CartographyCall {
    Clock(u64),
    Planet(u64, String, i32),
}

#[derive(Default)]
struct CartographyProvider {
    calls: RefCell<Vec<CartographyCall>>,
    rejected: Option<&'static str>,
}

impl AcgEphemeris for CartographyProvider {
    fn sidereal_time(&self, jd: f64) -> Result<f64> {
        self.calls
            .borrow_mut()
            .push(CartographyCall::Clock(jd.to_bits()));
        if self.rejected == Some("clock") {
            return Err(invalid("captured clock refused the day"));
        }
        Ok(6.0)
    }

    fn equatorial(&self, jd: f64, name: &str, body: BodyId) -> Result<EquatorialPosition> {
        self.calls.borrow_mut().push(CartographyCall::Planet(
            jd.to_bits(),
            name.into(),
            body.raw(),
        ));
        if self.rejected == Some(name) {
            return Err(invalid("captured equatorial reader refused the planet"));
        }
        Ok(EquatorialPosition {
            right_ascension: if name == "Moon" { 120.0 } else { 80.0 },
            declination: 0.0,
        })
    }
}

fn requested_cartography(cap: i64) -> AcgPreparedOptions {
    prepare_options(
        &AcgNumber::number(1.0),
        &latitude_pair(),
        &AcgPlanets::Values(vec![planet("Moon"), planet("Sun"), planet("Moon")]),
        &AcgSettings {
            max_projected_points: cap,
            ..AcgSettings::default()
        },
    )
    .unwrap()
}

/// Pre-fetched positions must cover the exact selection and preserve streamed geometry.
#[test]
fn cartography_projection_requires_one_position_per_active_body() {
    let jd = AcgNumber::number(2_451_545.25);
    let present = ["Sun", "Moon"].map(str::to_owned);
    let request = prepare_subject(requested_cartography(32), Some(&jd), &present).unwrap();
    let provider = CartographyProvider::default();
    let positions = request
        .targets()
        .map(|(name, body)| provider.equatorial(request.julian_day(), name, body))
        .collect::<Result<Vec<_>>>()
        .unwrap();
    assert_eq!(positions.len(), 2);
    assert_eq!(
        request
            .project(6.0, positions.iter().copied().map(Ok))
            .unwrap(),
        compute_prepared(&provider, &request).unwrap()
    );
    for count in [1, 3] {
        let readings = std::iter::repeat_n(positions[0], count).map(Ok);
        assert_eq!(
            request.project(6.0, readings).unwrap_err(),
            invalid(&format!("Expected 2 equatorial positions, got {count}."))
        );
    }
}

#[test]
fn cartography_provider_observes_original_day_clock_and_requested_body_order() {
    let jd = AcgNumber::number(2_451_545.25);
    let day = 2_451_545.25_f64.to_bits();
    let present = ["Sun", "Moon"].map(str::to_owned);
    let provider = CartographyProvider::default();
    let request = prepare_subject(requested_cartography(32), Some(&jd), &present).unwrap();
    let lines = compute_prepared(&provider, &request).unwrap();
    assert_eq!(
        provider.calls.take(),
        [
            CartographyCall::Clock(day),
            CartographyCall::Planet(day, "Moon".into(), 1),
            CartographyCall::Planet(day, "Sun".into(), 0),
        ]
    );
    assert_eq!(lines.len(), 8);
    for (line, (name, kind, longitude)) in lines.iter().zip([
        ("Moon", AcgLineType::Mc, 30.0),
        ("Moon", AcgLineType::Ic, -150.0),
        ("Moon", AcgLineType::Asc, -60.0),
        ("Moon", AcgLineType::Dsc, 120.0),
        ("Sun", AcgLineType::Mc, -10.0),
        ("Sun", AcgLineType::Ic, 170.0),
        ("Sun", AcgLineType::Asc, -100.0),
        ("Sun", AcgLineType::Dsc, 80.0),
    ]) {
        assert_eq!((line.planet.as_str(), line.line_type), (name, kind));
        assert_eq!(
            line.points
                .iter()
                .map(|point| (point.longitude.to_bits(), point.latitude.to_bits()))
                .collect::<Vec<_>>(),
            [-1.0, 0.0, 1.0].map(|value: f64| (f64::to_bits(longitude), value.to_bits()))
        );
    }
    let rejected_clock = CartographyProvider {
        rejected: Some("clock"),
        ..CartographyProvider::default()
    };
    assert_eq!(
        compute_prepared(&rejected_clock, &request).unwrap_err(),
        invalid("captured clock refused the day")
    );
    assert_eq!(rejected_clock.calls.take(), [CartographyCall::Clock(day)]);
    let rejected_moon = CartographyProvider {
        rejected: Some("Moon"),
        ..CartographyProvider::default()
    };
    assert_eq!(
        compute_prepared(&rejected_moon, &request).unwrap_err(),
        invalid("captured equatorial reader refused the planet")
    );
    assert_eq!(
        rejected_moon.calls.take(),
        [
            CartographyCall::Clock(day),
            CartographyCall::Planet(day, "Moon".into(), 1)
        ]
    );
    let empty = prepare_subject(requested_cartography(0), Some(&jd), &[]).unwrap();
    assert!(compute_prepared(&provider, &empty).unwrap().is_empty());
    assert!(provider.calls.borrow().is_empty());
    assert_eq!(
        prepare_subject(requested_cartography(15), Some(&jd), &["Moon".into()]).unwrap_err(),
        invalid(
            "Requested ACG grid exceeds the 15-point safety limit. Increase step, narrow lat_range, or request fewer planets."
        )
    );
    assert!(
        !prepare_subject(requested_cartography(16), Some(&jd), &["Moon".into()])
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        prepare_subject(requested_cartography(0), None, &[]).unwrap_err(),
        invalid(
            "Subject is missing Julian Day - astro-cartography needs a single birth instant and cannot be computed for a midpoint composite subject."
        )
    );
}
