//! V1 captured synastry geometry, independent score weights and model projection.

use super::subjects;
use kerykeion_core::KerykeionError;
use kerykeion_core::analysis::aspects::{
    ActiveAspectConfig, AspectDiagnostic, AspectDiagnosticLevel, AspectMovement,
    AspectRuntimeSettings, difdeg2n,
};
use kerykeion_core::analysis::relationship::{
    RelationshipScoreDescription, RelationshipScoreEvent, RelationshipScoreFactoryV1,
    RelationshipScoreSettings, RelationshipSunInput,
};
use kerykeion_core::foundation::points::AstrologicalPoint::{Ascendant, Moon, Sun};
use kerykeion_core::foundation::systems::Perspective;
use std::cell::RefCell;

#[test]
fn relationship_v1_retains_captured_aspects_and_scores_distinct_ascendant_rules() {
    let (mut first, mut second) = subjects();
    for chart in [&mut first, &mut second] {
        chart.active_points = vec![Sun, Moon, Ascendant];
    }
    first.sun.as_mut().unwrap().abs_pos = 0.0;
    first.moon.as_mut().unwrap().abs_pos = 2.0;
    first.ascendant.as_mut().unwrap().abs_pos = 110.0;
    second.sun.as_mut().unwrap().abs_pos = 180.0;
    second.moon.as_mut().unwrap().abs_pos = 210.0;
    second.ascendant.as_mut().unwrap().abs_pos = 1.0;
    let conjunction = |orb| {
        [ActiveAspectConfig {
            name: "conjunction".into(),
            orb,
        }]
    };
    let wide = conjunction(2.0);
    let narrow = conjunction(0.5);
    let empty =
        RelationshipScoreFactoryV1::with_active_aspects(&first, &second, true, None, &narrow)
            .unwrap();
    assert!(empty.synastry_aspects().is_empty());

    let native =
        RelationshipScoreFactoryV1::with_active_aspects(&first, &second, true, None, &wide)
            .unwrap();
    let native_rows = native.synastry_aspects();
    assert_eq!(native_rows.len(), 2);
    for (row, point, first_degree) in [
        (&native_rows[0], "Sun", 0.0),
        (&native_rows[1], "Moon", 2.0),
    ] {
        assert_eq!(
            (&*row.p1_name, &*row.p2_name, &*row.aspect),
            (point, "Ascendant", "conjunction")
        );
        assert_eq!((&*row.p1_owner, &*row.p2_owner), ("Ada", "Grace"));
        assert_eq!(
            (row.p1_abs_pos, row.p2_abs_pos, row.orbit, row.diff),
            (first_degree, 1.0, 1.0, 1.0)
        );
        assert_eq!(
            (row.p1_speed, row.p2_speed, row.aspect_degrees),
            (0.0, 0.0, 0)
        );
        assert_eq!(row.aspect_movement, AspectMovement::Static);
    }

    let settings = AspectRuntimeSettings::default();
    let visits = RefCell::new(Vec::new());
    let geometry = |a, b| {
        visits.borrow_mut().push((a, b));
        Ok(difdeg2n(a, b))
    };
    let records = RefCell::new(Vec::<AspectDiagnostic>::new());
    let observed = RelationshipScoreFactoryV1::with_aspect_services(
        &first,
        &second,
        true,
        None,
        &wide,
        kerykeion_core::analysis::relationship::RelationshipAspectServices {
            settings: &settings,
            geometry: &geometry,
            diagnostics: &|record| {
                records.borrow_mut().push(record);
                Ok(())
            },
        },
    )
    .unwrap();
    assert_eq!(observed.synastry_aspects(), native_rows);
    assert_eq!(
        *visits.borrow(),
        [
            (0.0, 180.0),
            (0.0, 210.0),
            (0.0, 1.0),
            (2.0, 180.0),
            (2.0, 210.0),
            (2.0, 1.0),
            (110.0, 180.0),
            (110.0, 210.0),
            (110.0, 1.0),
        ]
    );
    let records = records.into_inner();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].logger, "kerykeion.aspects.factory");
    assert!(matches!(records[0].level, AspectDiagnosticLevel::Debug));
    assert_eq!(
        records[0].message,
        "Calculating relevant aspects by filtering orbs..."
    );

    let geometry_failed = RelationshipScoreFactoryV1::with_aspect_services(
        &first,
        &second,
        true,
        None,
        &wide,
        kerykeion_core::analysis::relationship::RelationshipAspectServices {
            settings: &settings,
            geometry: &|a, b| {
                assert_eq!((a, b), (0.0, 180.0));
                Err(KerykeionError::InternalError(
                    "relationship geometry stopped".into(),
                ))
            },
            diagnostics: &|_| panic!("first geometry failure precedes filtering diagnostics"),
        },
    );
    assert!(
        matches!(geometry_failed, Err(KerykeionError::InternalError(message)) if message == "relationship geometry stopped")
    );
    let mut mismatched = second.clone();
    mismatched.perspective_type = Perspective::TrueGeocentric;
    let mismatched = RelationshipScoreFactoryV1::with_aspect_services(
        &first,
        &mismatched,
        true,
        None,
        &wide,
        kerykeion_core::analysis::relationship::RelationshipAspectServices {
            settings: &settings,
            geometry: &|_, _| panic!("frame refusal must precede geometry"),
            diagnostics: &|_| panic!("frame refusal must precede diagnostics"),
        },
    );
    assert!(mismatched.is_err());

    let weights = RelationshipScoreSettings {
        destiny_sign_points: 9,
        sun_ascendant_points: 7,
        moon_ascendant_points: 11,
        score_mapping: vec![("Exceptional".into(), f64::INFINITY)],
        ..RelationshipScoreSettings::default()
    };
    let proof = observed
        .get_relationship_score_with_settings(&weights)
        .unwrap();
    assert_eq!(proof.score_value, 27);
    assert_eq!(
        proof.score_description,
        RelationshipScoreDescription::Exceptional
    );
    assert_eq!(proof.subjects, [first.clone(), second.clone()]);
    assert_eq!(
        proof
            .score_breakdown
            .iter()
            .map(|item| (item.rule.as_str(), item.points))
            .collect::<Vec<_>>(),
        [
            ("destiny_sign", 9),
            ("sun_ascendant", 7),
            ("moon_ascendant", 11)
        ]
    );
    assert_eq!(visits.into_inner().len(), 9);

    let model_settings = RelationshipScoreSettings {
        score_mapping: vec![("Raw binding band".into(), f64::INFINITY)],
        ..weights
    };
    assert!(
        observed
            .get_relationship_score_with_settings(&model_settings)
            .is_err()
    );
    let prepared = observed.into_prepared();
    let first_sun = first.sun.as_ref().map(RelationshipSunInput::from);
    let second_sun = second.sun.as_ref().map(RelationshipSunInput::from);
    let (fields, events) = prepared
        .score_from_suns_for_model(first_sun, second_sun, true, &model_settings)
        .unwrap();
    assert_eq!(fields.score_value(), 27);
    assert!(fields.is_destiny_sign());
    assert_eq!(fields.aspects(), proof.aspects);
    assert_eq!(fields.score_description, "Raw binding band");
    assert_eq!(
        fields.score_description.as_ptr(),
        model_settings.score_mapping[0].0.as_ptr()
    );
    assert!(matches!(
        events.as_slice(),
        [
            RelationshipScoreEvent::Destiny {
                points: 9,
                total: 9
            },
            RelationshipScoreEvent::Aspect {
                index: 0,
                points: 7,
                total: 16,
                count: 1
            },
            RelationshipScoreEvent::Aspect {
                index: 1,
                points: 11,
                total: 27,
                count: 2
            },
        ]
    ));

    assert!(matches!(
        prepared.score_from_suns_for_model(None, second_sun, true, &model_settings),
        Err(KerykeionError::InvalidConfiguration(message))
            if message == "RelationshipScoreFactory requires both subjects to include the Sun in their active_points."
    ));
}
