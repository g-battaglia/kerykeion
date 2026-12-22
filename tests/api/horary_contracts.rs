//! Downstream horary geometry and caller-captured policy tables.

use kerykeion_core::analysis::horary::{
    self, HoraryConsiderationKey, HoraryIndicatorsFactory, HoraryInput, HoraryPointInput,
    HoraryPointRef, HorarySettings, HorarySnapshot,
};
use kerykeion_core::foundation::enums::{HouseName, Sign};
use std::collections::HashMap;

#[test]
fn horary_snapshot_borrows_each_admitted_point_field_without_inference() {
    let snapshot = HorarySnapshot {
        perspective_type: Some("Topocentric".into()),
        points: HashMap::from([(
            "venus".into(),
            HoraryPointInput {
                name: "Venus".into(),
                sign: Sign::Ari,
                position: Some(-0.0),
                house: Some(HouseName::TenthHouse),
                retrograde: Some(false),
                essential_dignity: Some("fixture dignity".into()),
            },
        )]),
    };
    let view: &dyn HoraryInput = &snapshot;
    assert_eq!(view.perspective_type(), Some("Topocentric"));
    assert!(view.point("Venus").is_none());
    assert!(view.point("mars").is_none());
    let HoraryPointRef {
        name,
        sign,
        position,
        house,
        retrograde,
        essential_dignity,
    } = view.point("venus").unwrap();
    let original = &snapshot.points["venus"];
    assert!(std::ptr::eq(name, original.name.as_str()));
    assert_eq!(sign, original.sign);
    assert_eq!(
        position.map(f64::to_bits),
        original.position.map(f64::to_bits)
    );
    assert_eq!(house, original.house);
    assert_eq!(retrograde, original.retrograde);
    assert!(std::ptr::eq(
        essential_dignity.unwrap(),
        original.essential_dignity.as_deref().unwrap()
    ));
}

#[test]
fn horary_settings_use_caller_cusps_frame_house_labels_and_reception_order() {
    let point = |name: &str, sign, position| HoraryPointInput {
        name: name.into(),
        sign,
        position,
        house: None,
        retrograde: None,
        essential_dignity: None,
    };
    let mut mars = point("Mars", Sign::Tau, Some(12.0));
    mars.house = Some(HouseName::TenthHouse);
    mars.retrograde = Some(true);
    mars.essential_dignity = Some("custom dignity".into());
    let snapshot = HorarySnapshot {
        perspective_type: Some("Fixture Earth".into()),
        points: HashMap::from([
            ("ascendant".into(), point("Asc", Sign::Ari, Some(12.5))),
            ("question".into(), point("Question", Sign::Ari, None)),
            ("answer".into(), point("Answer", Sign::Tau, None)),
            ("mars".into(), mars),
            ("venus".into(), point("Venus", Sign::Ari, Some(16.0))),
        ]),
    };
    assert!(
        HoraryIndicatorsFactory::with_settings(&snapshot, None, &HorarySettings::default())
            .is_err()
    );
    let mut settings = HorarySettings {
        house_numbers: HashMap::from([(HouseName::TenthHouse.as_str().into(), 42)]),
        classical_fields: vec!["venus".into(), "mars".into()],
        terrestrial_perspectives: vec!["Fixture Earth".into()],
        ..HorarySettings::default()
    };
    settings.cusp_fields[0] = "question".into();
    settings.cusp_fields[6] = "answer".into();
    assert_eq!(
        settings.input_fields(),
        [
            "ascendant",
            "first_house",
            "sun",
            "moon",
            "mercury",
            "venus",
            "mars",
            "jupiter",
            "saturn",
            "question",
            "answer"
        ]
    );
    let result = HoraryIndicatorsFactory::with_settings(&snapshot, Some(false), &settings).unwrap();
    assert_eq!(
        result.ascendant_degree.map(f64::to_bits),
        Some(12.5_f64.to_bits())
    );
    assert_eq!(result.querent.ruler.as_deref(), Some("Mars"));
    assert_eq!(result.querent.ruler_house, Some(HouseName::TenthHouse));
    assert_eq!(result.querent.ruler_house_number, Some(42));
    assert_eq!(result.querent.ruler_retrograde, Some(true));
    assert_eq!(
        result.querent.essential_dignity.as_deref(),
        Some("custom dignity")
    );
    assert_eq!(result.quesited.ruler.as_deref(), Some("Venus"));
    assert_eq!(result.mutual_receptions.len(), 1);
    assert_eq!(
        (
            result.mutual_receptions[0].first_planet.as_str(),
            result.mutual_receptions[0].second_planet.as_str()
        ),
        ("Venus", "Mars")
    );
    assert_eq!(
        result
            .considerations
            .iter()
            .map(|value| value.key.as_str())
            .collect::<Vec<_>>(),
        ["asc_judgeable", "moon_not_void"]
    );
}

#[test]
fn horary_house_and_consideration_spelling_use_declared_public_identity() {
    let backend = super::SyntheticBackend::default();
    let subject = super::subject::create_subject(&backend, &super::input()).unwrap();
    assert!(std::ptr::eq(
        horary::house_cusp(&subject, 1).unwrap(),
        &subject.first_house
    ));
    assert!(std::ptr::eq(
        horary::house_cusp(&subject, 7).unwrap(),
        &subject.seventh_house
    ));
    assert!(std::ptr::eq(
        horary::house_cusp(&subject, 12).unwrap(),
        &subject.twelfth_house
    ));
    assert!(horary::house_cusp(&subject, 0).is_none());
    assert!(horary::house_cusp(&subject, 13).is_none());
    use HoraryConsiderationKey::*;
    for (key, expected) in [
        (AscEarlyDegree, "asc_early_degree"),
        (AscLateDegree, "asc_late_degree"),
        (AscJudgeable, "asc_judgeable"),
        (MoonVoid, "moon_void"),
        (MoonNotVoid, "moon_not_void"),
        (SaturnInFirst, "saturn_in_first"),
        (SaturnInSeventh, "saturn_in_seventh"),
    ] {
        assert_eq!(key.as_str(), expected);
    }
}
