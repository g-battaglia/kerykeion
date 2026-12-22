//! Public error payloads and aliases as seen by an independent Core caller.

use kerykeion_core::foundation::error::{
    self, CivilComponentError, ModelErrorLocation, ModelFieldError,
};
use kerykeion_core::{AstrologicalSubjectFactory, KerykeionError};

#[test]
fn public_wall_and_point_errors_retain_their_original_payloads() {
    use kerykeion_core::foundation::time::localize_wall_time;
    let havana = chrono_tz::America::Havana;
    let gap = "2024-03-10T00:00:00".parse().unwrap();
    let fold = "2024-11-03T00:00:00".parse().unwrap();
    let gap_result: error::Result<_> = localize_wall_time(gap, havana, 0.0, None);
    let gap_error = gap_result.unwrap_err();
    let KerykeionError::NonexistentWallTime(detail) = &gap_error else {
        panic!("expected the nonexistent wall error: {gap_error}");
    };
    assert!(
        detail.starts_with("The wall time 2024-03-10T00:00:00 never occurred in America/Havana:")
    );
    assert_eq!(
        gap_error.to_string(),
        format!("Non-existent time error! {detail}")
    );
    let fold_error = localize_wall_time(fold, havana, 0.0, None).unwrap_err();
    let error::KerykeionError::AmbiguousWallTime(detail) = &fold_error else {
        panic!("expected the ambiguous wall error: {fold_error}");
    };
    assert!(
        detail.starts_with("The wall time 2024-11-03T00:00:00 occurred twice in America/Havana:")
    );
    assert_eq!(
        fold_error.to_string(),
        format!("Ambiguous time error! {detail}")
    );

    let backend = super::SyntheticBackend::default();
    let error = AstrologicalSubjectFactory::new(&backend)
        .birth_options(kerykeion_core::subjects::subject::BirthData {
            active_points: Some(Vec::new()),
            ..super::input()
        })
        .build()
        .unwrap_err();
    let KerykeionError::EmptyActivePoints(detail) = &error else {
        panic!("expected the empty points error: {error}");
    };
    assert_eq!(
        detail,
        "active_points is an empty list. Pass None (or omit it) to use DEFAULT_ACTIVE_POINTS, or list at least one point to calculate."
    );
    assert_eq!(error.to_string(), *detail);
    assert_eq!(backend.calls.get(), 0);

    let error = error::KerykeionError::OptionalPointOmitted {
        point: "Chiron".into(),
        julian_day: 2_451_545.5,
        detail: "out of coverage".into(),
    };
    let KerykeionError::OptionalPointOmitted {
        point,
        julian_day,
        detail,
    } = &error
    else {
        panic!("expected the optional point omission: {error}");
    };
    assert_eq!(
        (point.as_str(), julian_day.to_bits(), detail.as_str()),
        ("Chiron", 2_451_545.5_f64.to_bits(), "out of coverage")
    );
    assert_eq!(
        error.to_string(),
        "Optional point Chiron omitted at JD 2451545.5: out of coverage"
    );
    assert!(!error.is_user_error());
}

#[test]
fn civil_and_model_metadata_retain_the_selected_component_and_ordered_path() {
    use kerykeion_core::foundation::time::source_civil_component_error;
    for (minute, second, expected) in [
        (61, 62, CivilComponentError::Minute { value: 61 }),
        (59, 62, CivilComponentError::Second { value: 62 }),
    ] {
        let value = match expected {
            CivilComponentError::Minute { value } => value,
            CivilComponentError::Second { value } => value,
            _ => unreachable!(),
        };
        let label = if minute == value { "minute" } else { "second" };
        let detail = format!("{label} must be in 0..59, not {value}");
        assert_eq!(
            source_civil_component_error(2024, 6, 21, 12, minute, second),
            Some(detail.clone())
        );
    }

    let mut error = ModelFieldError {
        location: vec![
            ModelErrorLocation::Field("planets".into()),
            ModelErrorLocation::Index(0),
            ModelErrorLocation::Field("longitude".into()),
        ],
        code: "float_type",
        message: "Input should be a valid number".into(),
        input: (),
        ordered_input: None,
        context: None,
    };
    assert_eq!(error.location_text(), "planets.0.longitude");
    error.location.clear();
    assert_eq!(error.location_text(), "");
}
