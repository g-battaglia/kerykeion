use std::collections::HashMap;

use kerykeion_core::foundation::enums::HouseName;
use kerykeion_core::foundation::error::KerykeionError;
use kerykeion_core::foundation::utilities::{
    DegreeInput, checked_sequence_index, civil_parts_from_local_iso, collect_ordered,
    collection_fields, configured_point_number, degree_precision, house_name_input,
    house_number_from_name, iso_duration_opt, moon_phase_inputs, phase_day_input,
    planet_house_inputs, polar_latitude_input, validate_coordinate_input,
};

#[test]
fn scalar_carriers_keep_exact_types_and_sequence_bounds() {
    let boolean = DegreeInput::Boolean(true);
    let DegreeInput::Boolean(raw) = boolean else {
        panic!("expected a Boolean input")
    };
    assert!(raw);
    assert_eq!(boolean.display(), "True");
    assert_eq!(DegreeInput::Boolean(false).real().to_bits(), 0);
    assert_eq!(
        DegreeInput::Integer(i64::MAX).display(),
        "9223372036854775807"
    );
    assert_eq!(
        DegreeInput::Float(-0.0).real().to_bits(),
        (-0.0_f64).to_bits()
    );
    assert_eq!(DegreeInput::Float(-0.0).display(), "-0.0");
    assert_eq!(checked_sequence_index(-3, 3).unwrap(), 0);
    assert_eq!(checked_sequence_index(-1, 3).unwrap(), 2);
    for (index, length) in [(3, 3), (-4, 3), (0, 0), (i64::MIN, 3)] {
        assert!(matches!(
            checked_sequence_index(index, length),
            Err(KerykeionError::InvalidConfiguration(message)) if message == "cusp index is out of range"
        ));
    }
    assert_eq!(degree_precision(0).unwrap(), 0);
    assert_eq!(degree_precision(1024).unwrap(), 1024);
    assert!(
        matches!(degree_precision(-1), Err(KerykeionError::InvalidConfiguration(message)) if message == "Format specifier missing precision")
    );
    assert!(
        matches!(degree_precision(1025), Err(KerykeionError::InvalidConfiguration(message)) if message == "degree formatting precision must not exceed 1024")
    );
}

#[test]
fn ordered_collection_retains_presence_duplicates_and_the_first_failure() {
    let mut visits = Vec::new();
    let result = collect_ordered([Ok("found"), Ok("absent"), Ok("found")], |name| {
        visits.push(name);
        Ok::<_, &str>((name != "absent").then_some(name))
    });
    assert_eq!(visits, ["found", "absent", "found"]);
    assert_eq!(result, Ok(vec![Some("found"), None, Some("found")]));
    let failed = collect_ordered([Ok("first"), Err("admission"), Ok("unread")], |name| {
        assert_eq!(name, "first");
        Ok(name)
    });
    assert_eq!(failed, Err("admission"));
    assert_eq!(
        collection_fields(&["SUN".into(), "ÄBC".into(), "SUN".into()]),
        ["sun", "äbc", "sun"]
    );
    assert!(collection_fields(&[]).is_empty());
    let table = HashMap::from([("Sun".into(), -42)]);
    assert_eq!(configured_point_number("Sun", &table).unwrap(), -42);
    assert!(matches!(
        configured_point_number("sun", &table),
        Err(KerykeionError::ApplicationError(message)) if message == "Error in getting number from name! Name: sun"
    ));
}

#[test]
fn typed_house_and_coordinate_admission_retains_requested_scalar_diagnostics() {
    assert_eq!(
        house_name_input(DegreeInput::Boolean(true)).unwrap(),
        HouseName::FirstHouse
    );
    assert!(
        matches!(house_name_input(DegreeInput::Boolean(false)), Err(KerykeionError::InvalidConfiguration(message)) if message == "Invalid house number: False")
    );
    assert_eq!(
        house_number_from_name(HouseName::TwelfthHouse.as_str()).unwrap(),
        12
    );
    assert!(
        matches!(house_number_from_name("13"), Err(KerykeionError::InvalidConfiguration(message)) if message == "Invalid house name: 13")
    );
    let cusps = std::array::from_fn::<_, 12, _>(|index| DegreeInput::Integer(index as i64 * 30));
    assert_eq!(
        planet_house_inputs(DegreeInput::Integer(45), &cusps, 1e-12).unwrap(),
        HouseName::SecondHouse
    );
    assert!(planet_house_inputs(DegreeInput::Integer(45), &cusps[..11], 1e-12).is_err());
    assert_eq!(
        validate_coordinate_input(DegreeInput::Integer(-180), false).unwrap(),
        -180.0
    );
    assert!(matches!(
        validate_coordinate_input(DegreeInput::Integer(91), true),
        Err(KerykeionError::InvalidCoordinates(message)) if message == "Latitude 91 is out of range; it must be between -90 and 90 degrees."
    ));
    assert_eq!(
        polar_latitude_input(DegreeInput::Integer(66)).unwrap(),
        (66.0, None)
    );
    assert_eq!(
        polar_latitude_input(DegreeInput::Integer(-90)).unwrap(),
        (
            -66.0,
            Some("Latitude capped at -66° to keep house calculations stable.".into())
        )
    );
}

#[test]
fn lunar_and_time_utility_inputs_preserve_exact_values_and_error_payloads() {
    let (phase, separation) = moon_phase_inputs(
        DegreeInput::Integer(i64::MAX),
        DegreeInput::Integer(i64::MIN),
    );
    assert!(matches!(separation, DegreeInput::Integer(15)));
    assert_eq!(phase.degrees_between_s_m.to_bits(), 15.0_f64.to_bits());
    let (phase, separation) = moon_phase_inputs(DegreeInput::Float(0.5), DegreeInput::Integer(1));
    assert!(
        matches!(separation, DegreeInput::Float(value) if value.to_bits() == 359.5_f64.to_bits())
    );
    assert_eq!(phase.degrees_between_s_m.to_bits(), 359.5_f64.to_bits());
    assert_eq!(phase_day_input(DegreeInput::Integer(28)).unwrap(), 28);
    assert!(
        matches!(phase_day_input(DegreeInput::Integer(29)), Err(KerykeionError::ApplicationError(message)) if message == "Error in lunar phase calculation! Phase: 29")
    );
    assert_eq!(
        civil_parts_from_local_iso("-0044-03-15T11:25:01+06:00").unwrap(),
        (-44, 3, 15, 11, 25)
    );
    assert!(matches!(
        civil_parts_from_local_iso("2026-01-02T24:15:00"),
        Err(KerykeionError::InvalidDateTime(message)) if message == "Invalid ISO datetime: '2026-01-02T24:15:00'"
    ));
    let error = iso_duration_opt::parse_iso_duration("invalid").unwrap_err();
    let iso_duration_opt::IsoDurationError(message) = &error;
    assert!(!message.is_empty());
    assert_eq!(error.to_string(), *message);
}
