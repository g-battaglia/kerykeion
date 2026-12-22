use super::{input, support::SyntheticBackend};
use kerykeion_core::analysis::aspects::ActiveAspectConfig;
use kerykeion_core::analysis::dignities::{
    DignityReading, DignitySettings, DignityTables, Sect, TriplicityLookupError, TriplicityReading,
    sign_index,
};
use kerykeion_core::analysis::dominants::{
    AlmutenFigurisStrategy, BreakdownItem, DominantMethod, DominantSelection, DominantStrategy,
    Dominants, DominantsConfig, DominantsFactory, DominantsSettings, ElementalBalanceStrategy,
    ModernDominantStrategy, SyzygyKind, build_model, build_model_from_json_categories,
    prenatal_syzygy, prenatal_syzygy_with_reader, sign_rulers_from_table,
};
use kerykeion_core::backend::{EclipticPosition, EngineId, PositionRequest, PositionService};
use kerykeion_core::configuration::settings::standard_body_ids;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::Perspective;
use kerykeion_core::subjects::subject::create_subject;
use kerykeion_core::{KerykeionError, Result, Subject};
use serde_json::json;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};

#[test]
fn captured_dignities_borrow_tables_and_add_each_dignity_and_debility() {
    let settings = DignitySettings {
        planets: HashSet::from(["CustomSun".into()]),
        domiciles: HashMap::from([("Ari".into(), vec!["First".into(), "CustomSun".into()])]),
        detriments: HashMap::from([("Ari".into(), vec!["CustomSun".into()])]),
        exaltations: HashMap::from([("Ari".into(), (Some("CustomSun".into()), Some(19)))]),
        falls: HashMap::from([("Ari".into(), Some("CustomSun".into()))]),
        triplicities: HashMap::from([(
            "Fire".into(),
            HashMap::from([
                ("day".into(), "CustomSun".into()),
                ("night".into(), "NightLord".into()),
                ("participating".into(), "Third".into()),
            ]),
        )]),
        terms: HashMap::from([(
            "Ari".into(),
            vec![("CustomSun".into(), 0, 5), ("Next".into(), 5, 10)],
        )]),
        decans: HashMap::from([("Ari".into(), vec!["CustomSun".into()])]),
    };
    let tables = DignityTables::Captured(&settings);
    let DignityTables::Captured(captured) = tables else {
        panic!("expected captured dignity tables");
    };
    assert!(std::ptr::eq(captured, &settings));
    assert_eq!(settings.exaltations["Ari"].1, Some(19));
    assert_eq!(tables.domicile("Ari"), Some("First"));
    assert!(std::ptr::eq(
        tables.domicile("Ari").unwrap(),
        settings.domiciles["Ari"][0].as_str(),
    ));
    assert_eq!(tables.domicile("Tau"), None);
    assert_eq!(tables.exaltation("Ari"), Some("CustomSun"));
    assert_eq!(tables.term("Ari", 4.99).unwrap(), Some("CustomSun"));
    assert_eq!(tables.term("Ari", 5.0).unwrap(), Some("Next"));
    assert_eq!(tables.term("Ari", 10.0).unwrap(), None);
    assert_eq!(
        tables.decan_ruler("Ari", 2).unwrap_err(),
        KerykeionError::InvalidConfiguration(
            "Chaldean decan table for \"Ari\" has no decan 2".into()
        ),
    );
    assert_eq!(
        tables.triplicity("Fire", false).unwrap(),
        TriplicityReading {
            sect: Sect::Night,
            primary: "NightLord",
            secondary: "CustomSun",
            participating: "Third",
        },
    );
    let day = tables
        .calculate("CustomSun", "Ari", "Fire", 4.99, true)
        .unwrap();
    let night = tables
        .calculate("CustomSun", "Ari", "Fire", 4.99, false)
        .unwrap();
    assert_eq!(
        day,
        DignityReading {
            decan_number: Some(1),
            decan_ruler: Some("CustomSun"),
            term_ruler: Some("CustomSun"),
            dignity: Some("Domicile"),
            score: Some(6),
        },
    );
    assert_eq!(
        night,
        DignityReading {
            score: Some(3),
            ..day
        }
    );
    assert_eq!(
        tables
            .calculate("Sun", "Ari", "Fire", f64::NAN, true)
            .unwrap(),
        DignityReading {
            decan_number: None,
            decan_ruler: None,
            term_ruler: None,
            dignity: None,
            score: None,
        },
    );
    assert_eq!(
        DignityTables::Captured(&DignitySettings::default()).domicile("Ari"),
        None
    );
}

#[test]
fn triplicity_errors_preserve_variant_first_missing_slot_and_sorted_diagnostic() {
    let tables = DignitySettings {
        triplicities: HashMap::from([
            (
                "Zed".into(),
                HashMap::from([
                    ("day".into(), "Sun".into()),
                    ("night".into(), "Moon".into()),
                ]),
            ),
            ("A'ir".into(), HashMap::new()),
        ]),
        ..DignitySettings::default()
    };
    let tables = DignityTables::Captured(&tables);
    assert_eq!(
        tables.triplicity("other", false),
        Err(TriplicityLookupError::Element)
    );
    assert_eq!(
        DignityTables::Canonical.triplicity("fire", true),
        Err(TriplicityLookupError::Element)
    );
    for (name, is_day, missing) in [
        ("A'ir", true, "day"),
        ("A'ir", false, "night"),
        ("Zed", false, "participating"),
    ] {
        let TriplicityLookupError::Field(field) = tables.triplicity(name, is_day).unwrap_err()
        else {
            panic!("a captured triplicity row must report its first missing field");
        };
        assert_eq!(field, missing);
    }
    assert_eq!(
        tables.invalid_element_message(None),
        "Invalid triplicity element: None. Expected one of [\"A'ir\", 'Zed']."
    );
    assert_eq!(
        tables.invalid_element_message(Some("mist'yped")),
        "Invalid triplicity element: \"mist'yped\". Expected one of [\"A'ir\", 'Zed']."
    );
    assert_eq!(
        DignityTables::Canonical.invalid_element_message(Some("Void")),
        "Invalid triplicity element: 'Void'. Expected one of ['Air', 'Earth', 'Fire', 'Water']."
    );
}

#[test]
fn sign_index_uses_exact_abbreviations_and_zodiac_order() {
    let signs = [
        "Ari", "Tau", "Gem", "Can", "Leo", "Vir", "Lib", "Sco", "Sag", "Cap", "Aqu", "Pis",
    ];
    assert_eq!(signs.map(sign_index), std::array::from_fn(Some));
    assert_eq!(["ari", "Aries", "", " Pis"].map(sign_index), [None; 4]);
}

#[test]
fn strategy_constants_and_trait_names_keep_the_public_identifiers() {
    let strategies: [(&dyn DominantStrategy, &'static str, &str); 3] = [
        (
            &ModernDominantStrategy,
            ModernDominantStrategy::NAME,
            "modern",
        ),
        (
            &ElementalBalanceStrategy,
            ElementalBalanceStrategy::NAME,
            "elemental",
        ),
        (
            &AlmutenFigurisStrategy,
            AlmutenFigurisStrategy::NAME,
            "almuten_figuris",
        ),
    ];
    for (strategy, constant, expected) in strategies {
        assert_eq!(constant, expected);
        assert_eq!(strategy.name(), expected);
    }
}

#[test]
fn dominant_audit_json_and_explicit_rulers_keep_original_shape_and_order() {
    let audit =
        BreakdownItem::with_detail("aspect", "Sun", "test", -1.23456, "caller detail °".into());
    assert_eq!(
        audit,
        BreakdownItem {
            category: "aspect".into(),
            target: "Sun".into(),
            rule: "test".into(),
            points: -1.23456,
            detail: Some("caller detail °".into()),
        },
    );
    let result = build_model_from_json_categories(
        "caller",
        None,
        &BTreeMap::from([("unknown".into(), json!({"scores": []}))]),
        &[audit],
    )
    .unwrap();
    assert_eq!(result.strategy_name, "caller");
    assert_eq!(result.method, None);
    for category in [
        &result.planets,
        &result.signs,
        &result.elements,
        &result.qualities,
        &result.houses,
        &result.polarities,
        &result.hemispheres,
        &result.quadrants,
    ] {
        assert!(category.is_empty());
    }
    let [entry] = result.score_breakdown.as_slice() else {
        panic!("expected exactly one caller-supplied audit item");
    };
    assert_eq!(
        (&*entry.category, &*entry.target, &*entry.rule),
        ("aspect", "Sun", "test")
    );
    assert_eq!(entry.points.to_bits(), (-1.2346_f64).to_bits());
    assert_eq!(entry.detail.as_deref(), Some("caller detail °"));
    for (value, kind) in [
        (json!(null), "NoneType"),
        (json!(true), "bool"),
        (json!(7), "int"),
        (json!(1.25), "float"),
        (json!("seven"), "str"),
        (json!([]), "list"),
        (json!({"scores": []}), "dict"),
    ] {
        assert_eq!(
            build_model_from_json_categories(
                "caller",
                None,
                &BTreeMap::from([("planets".into(), value)]),
                &[],
            )
            .unwrap_err(),
            KerykeionError::InternalError(format!("'{kind}' object has no attribute 'scores'")),
        );
    }
    let table = vec![
        (
            "Ari".into(),
            vec!["Moon".into(), "Sun".into(), "Moon".into()],
        ),
        ("Ari".into(), vec!["other".into()]),
    ];
    assert_eq!(
        sign_rulers_from_table("Ari", &table),
        ["Moon", "Sun", "Moon"]
    );
    assert!(sign_rulers_from_table("ari", &table).is_empty());
}

#[test]
fn modern_settings_scale_angularity_and_admitted_aspects_from_caller_weights() {
    let mut subject = create_subject(&SyntheticBackend::default(), &input()).unwrap();
    subject.ascendant.as_mut().unwrap().abs_pos = subject.sun.as_ref().unwrap().abs_pos + 2.0;
    let settings = DominantsSettings {
        angularity_orb: 4.0,
        aspect_base_points: 8.0,
        aspect_to_angle_multiplier: 2.0,
        aspect_strength: HashMap::from([(0, 0.5)]),
        aspects: vec![ActiveAspectConfig {
            name: "conjunction".into(),
            orb: 3.0,
        }],
        aspect_orbs: HashMap::from([("conjunction".into(), 4.0)]),
        speed_tiers: HashMap::from([("Sun".into(), 3.0)]),
        default_speed_tier: 1.0,
        ..DominantsSettings::default()
    };
    let config = DominantsConfig {
        include_score_breakdown: true,
        ..DominantsConfig::default()
    };
    let run = |settings: &DominantsSettings| {
        DominantsFactory::from_subject_with_settings(
            &subject,
            DominantMethod::Modern,
            &config,
            None,
            settings,
        )
        .unwrap()
    };
    let scores = |result: &Dominants| {
        let score = |category, rule| {
            result
                .score_breakdown
                .iter()
                .find(|entry| {
                    entry.target == "Sun" && entry.category == category && entry.rule == rule
                })
                .map(|entry| {
                    assert_eq!(entry.detail.as_deref(), Some("orb 2.0°"));
                    entry.points.to_bits()
                })
        };
        (
            score("angularity", "near Ascendant"),
            score("aspect", "conjunction Ascendant"),
        )
    };
    assert_eq!(
        scores(&run(&settings)),
        (Some(2.0_f64.to_bits()), Some(8.0_f64.to_bits()))
    );
    let outside = DominantsSettings {
        angularity_orb: 1.0,
        aspects: vec![ActiveAspectConfig {
            name: "conjunction".into(),
            orb: 1.0,
        }],
        ..settings.clone()
    };
    assert_eq!(scores(&run(&outside)), (None, None));
    for (replacement, points) in [
        (
            DominantsSettings {
                aspect_base_points: 4.0,
                ..settings.clone()
            },
            4.0_f64,
        ),
        (
            DominantsSettings {
                aspect_to_angle_multiplier: 1.0,
                ..settings.clone()
            },
            4.0,
        ),
        (
            DominantsSettings {
                aspect_strength: HashMap::from([(0, 1.0)]),
                ..settings.clone()
            },
            16.0,
        ),
        (
            DominantsSettings {
                aspect_orbs: HashMap::from([("conjunction".into(), 8.0)]),
                ..settings.clone()
            },
            12.0,
        ),
        (
            DominantsSettings {
                speed_tiers: HashMap::from([("Sun".into(), 1.0)]),
                ..settings.clone()
            },
            4.0,
        ),
        (
            DominantsSettings {
                default_speed_tier: 3.0,
                ..settings
            },
            12.0,
        ),
    ] {
        assert_eq!(scores(&run(&replacement)).1, Some(points.to_bits()));
    }
}

struct PhaseProbe {
    requests: RefCell<Vec<PositionRequest>>,
    fail_moon: bool,
}

impl PositionService for PhaseProbe {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }

    fn position(&self, _: &PositionRequest) -> Result<EclipticPosition> {
        panic!("the prenatal place needs only longitude and speed")
    }

    fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
        self.requests.borrow_mut().push(request.clone());
        match request.point {
            AstrologicalPoint::Sun => Ok((100.0, 1.0)),
            AstrologicalPoint::Moon if self.fail_moon => Err(KerykeionError::BackendFailure(
                "prenatal Moon refused".into(),
            )),
            AstrologicalPoint::Moon => Ok((110.0, 13.0)),
            other => panic!("unexpected prenatal point {other:?}"),
        }
    }
}

#[test]
fn prenatal_backend_reads_original_tropical_pairs_and_omits_failed_place() {
    let mut subject = create_subject(&SyntheticBackend::default(), &input()).unwrap();
    subject.zodiac_type = ZodiacType::Sidereal;
    subject.ayanamsa_value = Some(24.0);
    let probe = PhaseProbe {
        requests: RefCell::new(Vec::new()),
        fail_moon: false,
    };
    let place = prenatal_syzygy(&probe, &subject).unwrap();
    assert_eq!(place.kind, SyzygyKind::New);
    assert_eq!(place.degree.to_bits(), 76.0_f64.to_bits());
    let requests = probe.requests.into_inner();
    assert_eq!(
        requests.first().unwrap().julian_day.to_bits(),
        subject.julian_day.to_bits()
    );
    assert_eq!(
        requests.last().unwrap().julian_day.to_bits(),
        place.julian_day.to_bits()
    );
    assert!((6..=124).contains(&requests.len()));
    let (pairs, remainder) = requests.as_chunks::<2>();
    assert!(remainder.is_empty());
    for [sun, moon] in pairs {
        assert_eq!(sun.julian_day.to_bits(), moon.julian_day.to_bits());
        for (request, point) in [
            (sun, AstrologicalPoint::Sun),
            (moon, AstrologicalPoint::Moon),
        ] {
            assert_eq!(request.point, point);
            assert_eq!(request.body, standard_body_ids()[&point]);
            assert_eq!(request.zodiac, ZodiacType::Tropical);
            assert_eq!(request.perspective, Perspective::ApparentGeocentric);
            assert_eq!(request.sidereal, None);
            assert_eq!(request.observer, None);
        }
    }
    let failing = PhaseProbe {
        requests: RefCell::new(Vec::new()),
        fail_moon: true,
    };
    assert_eq!(prenatal_syzygy(&failing, &subject), None);
    assert_eq!(failing.requests.into_inner(), requests[..2]);
}

#[test]
fn prenatal_reader_uses_captured_night_zodiac_and_preserves_first_original_error() {
    let mut subject = create_subject(&SyntheticBackend::default(), &input()).unwrap();
    subject.zodiac_type = ZodiacType::Sidereal;
    subject.ayanamsa_value = Some(24.0);
    subject.is_diurnal = Some(false);
    let expected_day = subject.julian_day - 2.0;
    let moon_at = |day| 200.0 + 12.0 * (day - expected_day);
    let mut days = Vec::new();
    let place = prenatal_syzygy_with_reader(&subject, |day| {
        days.push(day);
        Ok((20.0, moon_at(day)))
    })
    .unwrap();
    assert_eq!(place.kind, SyzygyKind::Full);
    assert!((place.julian_day - expected_day).abs() < 1e-7);
    assert_eq!(
        place.degree.to_bits(),
        (moon_at(place.julian_day) - 24.0).to_bits()
    );
    assert_eq!(days.first(), Some(&subject.julian_day));
    assert_eq!(days.last(), Some(&place.julian_day));

    let error = KerykeionError::BackendFailure("reader stopped at refinement".into());
    let mut reads = 0;
    let result = prenatal_syzygy_with_reader(&subject, |_| {
        reads += 1;
        if reads == 1 {
            Ok((20.0, 224.0))
        } else {
            Err(error.clone())
        }
    });
    assert_eq!(result.unwrap_err(), error);
    assert_eq!(reads, 2);
}

#[test]
fn dominants_birth_factory_casts_once_and_preserves_backend_and_strategy_failures() {
    struct RecordingSchool<'a> {
        inputs: &'a RefCell<Vec<(String, u64, bool)>>,
        failure: Option<KerykeionError>,
    }

    impl DominantStrategy for RecordingSchool<'_> {
        fn name(&self) -> &str {
            "caller school"
        }

        fn compute(&self, subject: &Subject, config: &DominantsConfig) -> Result<Dominants> {
            self.inputs.borrow_mut().push((
                subject.name.clone(),
                subject.julian_day.to_bits(),
                config.include_score_breakdown,
            ));
            match &self.failure {
                Some(error) => Err(error.clone()),
                None => build_model(self.name(), None, &HashMap::new(), &[]),
            }
        }
    }

    let data = input();
    let baseline = SyntheticBackend::default();
    let subject = create_subject(&baseline, &data).unwrap();
    let config = DominantsConfig {
        include_score_breakdown: true,
        ..DominantsConfig::default()
    };
    let backend = SyntheticBackend::default();
    let inputs = RefCell::new(Vec::new());
    let school = RecordingSchool {
        inputs: &inputs,
        failure: None,
    };
    let result = DominantsFactory::from_birth_data(
        &backend,
        &data,
        DominantSelection::Custom(&school),
        &config,
    )
    .unwrap();
    assert_eq!(
        (result.strategy_name.as_str(), result.method),
        ("caller school", None)
    );
    assert_eq!(
        *inputs.borrow(),
        [(subject.name.clone(), subject.julian_day.to_bits(), true)]
    );
    assert_eq!(backend.calls.get(), baseline.calls.get());

    let reason = KerykeionError::InvalidConfiguration("caller strategy refused".into());
    let school = RecordingSchool {
        inputs: &inputs,
        failure: Some(reason.clone()),
    };
    assert_eq!(
        DominantsFactory::from_birth_data(
            &backend,
            &data,
            DominantSelection::Custom(&school),
            &config
        )
        .unwrap_err(),
        reason,
    );
    assert_eq!(inputs.borrow().len(), 2);
    let failing = SyntheticBackend {
        fail_sun: true,
        ..SyntheticBackend::default()
    };
    let creation = create_subject(&failing, &data).unwrap_err();
    assert_eq!(
        DominantsFactory::from_birth_data(
            &failing,
            &data,
            DominantSelection::Custom(&school),
            &config
        )
        .unwrap_err(),
        creation,
    );
    assert_eq!(inputs.borrow().len(), 2);
}

#[test]
fn dominants_birth_factory_passes_the_same_backend_prenatal_place_to_almuten() {
    let data = input();
    let baseline = SyntheticBackend::default();
    let subject = create_subject(&baseline, &data).unwrap();
    let subject_calls = baseline.calls.get();
    let syzygy = prenatal_syzygy(&baseline, &subject).unwrap();
    assert!(baseline.calls.get() > subject_calls);
    let config = DominantsConfig {
        include_score_breakdown: true,
        ..DominantsConfig::default()
    };
    let choice = DominantMethod::AlmutenFiguris;
    let backend = SyntheticBackend::default();
    let actual = DominantsFactory::from_birth_data(
        &backend,
        &data,
        DominantSelection::Method(choice),
        &config,
    )
    .unwrap();
    let expected = DominantsFactory::from_subject(
        &subject,
        DominantSelection::Method(choice),
        &config,
        Some(&syzygy),
    )
    .unwrap();
    assert_eq!(actual, expected);
    assert!(actual.score_breakdown.iter().any(|entry| {
        entry
            .detail
            .as_deref()
            .is_some_and(|detail| detail.starts_with("Syzygy @ "))
    }));
    assert_eq!(backend.calls.get(), baseline.calls.get());
}
