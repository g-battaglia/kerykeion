//! Essential genuine bare-call admission and actual string output controls.

/// Entirely synthetic model fields: this fixture never asks a backend to cast.
fn context_chart_subject(name: &str) -> serde_json::Value {
    let mut subject = serde_json::json!({
        "name":name, "city":"Owned", "nation":"XX", "lng":0.0, "lat":0.0,
        "tz_str":"UTC", "iso_formatted_local_datetime":"2000-01-01T00:00:00+00:00",
        "iso_formatted_utc_datetime":"2000-01-01T00:00:00+00:00", "julian_day":0.0,
        "day_of_week":"Saturday", "zodiac_type":"Tropical",
        "houses_system_identifier":"P", "houses_system_name":"Placidus",
        "perspective_type":"Apparent Geocentric", "year":2000, "month":1,
        "day":1, "hour":0, "minute":0, "is_diurnal":true,
        "active_points":[], "houses_names_list":[]
    });
    let houses = [
        "First", "Second", "Third", "Fourth", "Fifth", "Sixth", "Seventh", "Eighth", "Ninth",
        "Tenth", "Eleventh", "Twelfth",
    ];
    for house in houses {
        let name = format!("{house}_House");
        subject[format!("{}_house", house.to_lowercase())] = serde_json::json!({
            "name":name, "quality":"Cardinal", "element":"Fire", "sign":"Ari",
            "sign_num":0, "position":0.0, "abs_pos":0.0, "emoji":"♈", "point_type":"House"
        });
        subject["houses_names_list"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!(name));
    }
    subject
}

/// The chart's analyses are supplied values, rather than recalculated results.
fn context_chart_document(dual: bool) -> serde_json::Value {
    let mut document = serde_json::json!({
        "chart_type": if dual { "Synastry" } else { "Natal" },
        "aspects":[{"p1_name":"0.0", "p1_owner":"First", "p1_abs_pos":0.0,
            "p2_name":"Moon", "p2_owner":"Second", "p2_abs_pos":1.0,
            "aspect":"conjunction", "orbit":0.0, "aspect_degrees":0,
            "diff":1.0, "p1":0, "p2":1, "aspect_movement":"Static"}],
        "element_distribution":{"fire":1.0, "earth":0.0, "air":0.0, "water":0.0,
            "fire_percentage":100, "earth_percentage":0, "air_percentage":0, "water_percentage":0},
        "quality_distribution":{"cardinal":1.0, "fixed":0.0, "mutable":0.0,
            "cardinal_percentage":100, "fixed_percentage":0, "mutable_percentage":0},
        "active_points":["Sun"], "active_aspects":[{"name":"conjunction", "orb":1.0}]
    });
    if dual {
        document["first_subject"] = context_chart_subject("First");
        document["second_subject"] = context_chart_subject("Second");
    } else {
        document["subject"] = context_chart_subject("First");
    }
    document
}

#[test]
fn bare_context_chart_data_keeps_nested_scalars_subject_validation_and_chart_literals() {
    let root =
        std::env::temp_dir().join(format!("kerykeion-context-charts-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("chart.json");
    let run = |document: &serde_json::Value| {
        std::fs::write(&file, serde_json::to_vec(document).unwrap()).unwrap();
        kerykeion_cli::run_command_with_store(
            &[
                "call".into(),
                "to_context".into(),
                "--param".into(),
                format!("model={}", file.display()),
                "-f".into(),
                "json".into(),
            ],
            false,
            &root,
        )
    };
    let mut successes = Vec::new();
    let mut refusals = Vec::new();
    let mut derivations = Vec::new();
    let mut dual_layout = Vec::new();
    for dual in [false, true] {
        let mut document = context_chart_document(dual);
        // Explicitly supplied [] suppresses the old-payload cusp derivation.
        let slots: &[&str] = if dual {
            &["first_subject", "second_subject"]
        } else {
            &["subject"]
        };
        for slot in slots {
            document[*slot]["coincident_house_cusps"] = serde_json::json!([]);
        }
        let baseline = run(&document);
        let mut scalars = document.clone();
        for field in [
            "p1_abs_pos",
            "p2_abs_pos",
            "orbit",
            "diff",
            "aspect_degrees",
            "p1",
            "p2",
        ] {
            scalars["aspects"][0][field] =
                serde_json::json!(document["aspects"][0][field].to_string());
        }
        for (key, fields) in [
            (
                "element_distribution",
                &[
                    "fire",
                    "earth",
                    "air",
                    "water",
                    "fire_percentage",
                    "earth_percentage",
                    "air_percentage",
                    "water_percentage",
                ][..],
            ),
            (
                "quality_distribution",
                &[
                    "cardinal",
                    "fixed",
                    "mutable",
                    "cardinal_percentage",
                    "fixed_percentage",
                    "mutable_percentage",
                ][..],
            ),
        ] {
            for field in fields {
                scalars[key][*field] = serde_json::json!(document[key][*field].to_string());
            }
        }
        scalars["active_aspects"][0]["orb"] = serde_json::json!("1.0");
        let ring = if dual {
            "first_subject_stelliums"
        } else {
            "stelliums"
        };
        scalars[ring] = serde_json::json!([{"house":"9223372036854775807.0", "points":[]}]);
        for slot in slots {
            scalars[*slot]["lat"] = serde_json::json!("0.0");
            scalars[*slot]["lng"] = serde_json::json!(false);
        }
        successes.push((baseline, run(&scalars)));
        for slot in slots {
            let mut legacy = document.clone();
            legacy[*slot]
                .as_object_mut()
                .unwrap()
                .remove("coincident_house_cusps");
            derivations.push(run(&legacy));
            for invalid in [serde_json::json!([[1]]), serde_json::json!([[2, 1]])] {
                let mut invalid_document = document.clone();
                invalid_document[*slot]["coincident_house_cusps"] = invalid;
                refusals.push(run(&invalid_document));
            }
            let mut invalid = document.clone();
            invalid[*slot]["zodiac_type"] = serde_json::json!("Sidereal");
            refusals.push(run(&invalid));
        }
        let mut wrong_kind = document.clone();
        wrong_kind["chart_type"] = serde_json::json!(if dual { "Natal" } else { "Synastry" });
        refusals.push(run(&wrong_kind));
        for key in [
            "aspects",
            "element_distribution",
            "quality_distribution",
            "active_points",
            "active_aspects",
        ] {
            let mut missing = document.clone();
            missing.as_object_mut().unwrap().remove(key);
            refusals.push(run(&missing));
            let mut null = document.clone();
            null[key] = serde_json::Value::Null;
            refusals.push(run(&null));
        }
        // Extra fields do not determine the top-level union arm; its Literal does.
        if dual {
            let mut both = document.clone();
            both["subject"] = document["first_subject"].clone();
            dual_layout.push(run(&both));
        }
    }
    std::fs::remove_dir_all(root).unwrap();
    for derived in derivations {
        assert_eq!(derived.code, 0, "{}", derived.stderr);
        let text: String = serde_json::from_str(&derived.stdout).unwrap();
        assert!(
            text.contains("coincident_house_cusps houses=\"1,2,3,4,5,6,7,8,9,10,11,12\""),
            "{text}"
        );
    }
    for dual_result in dual_layout {
        assert_eq!(dual_result.code, 0, "{}", dual_result.stderr);
        let text: String = serde_json::from_str(&dual_result.stdout).unwrap();
        assert!(text.contains("<first_subject>"), "{text}");
        assert!(text.contains("<second_subject>"), "{text}");
    }
    for (baseline, scalars) in successes {
        assert_eq!(baseline.code, 0, "{}", baseline.stderr);
        assert_eq!(scalars.code, 0, "{}", scalars.stderr);
        assert_eq!(scalars.stdout, baseline.stdout);
    }
    for refusal in refusals {
        assert_eq!(refusal.code, 4, "{}", refusal.stderr);
        assert!(refusal.stdout.is_empty());
    }
}

#[test]
fn bare_context_chart_data_preserves_canonical_nested_subject_classes() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-chart-classes-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("chart.json");
    let run = |document: &serde_json::Value| {
        std::fs::write(&file, serde_json::to_vec(document).unwrap()).unwrap();
        kerykeion_cli::run_command_with_store(
            &[
                "call".into(),
                "to_context".into(),
                "--param".into(),
                format!("model={}", file.display()),
                "-f".into(),
                "json".into(),
            ],
            false,
            &root,
        )
    };
    let mut natal = context_chart_subject("First");
    natal["coincident_house_cusps"] = serde_json::json!([]);
    let mut returned = natal.clone();
    for field in ["year", "month", "day", "hour", "minute"] {
        returned.as_object_mut().unwrap().remove(field);
    }
    returned["return_type"] = serde_json::json!("Solar");
    returned["is_diurnal"] = serde_json::Value::Null;
    let mut composite = returned.clone();
    composite.as_object_mut().unwrap().remove("return_type");
    for field in [
        "city",
        "nation",
        "lng",
        "lat",
        "tz_str",
        "iso_formatted_local_datetime",
        "iso_formatted_utc_datetime",
        "julian_day",
        "day_of_week",
    ] {
        composite[field] = serde_json::Value::Null;
    }
    composite["first_subject"] = natal.clone();
    composite["second_subject"] = context_chart_subject("Second");
    composite["composite_chart_type"] = serde_json::json!("Midpoint");
    // Both absent provenance fields remain Source-valid old midpoint payloads.
    let mut star = natal["first_house"].clone();
    star["name"] = serde_json::json!("OwnedStar");
    star["point_type"] = serde_json::json!("AstrologicalPoint");
    composite["fixed_stars"] = serde_json::json!([star]);
    let mut midpoint = natal["first_house"].clone();
    midpoint["name"] = serde_json::json!("OwnedMidpoint");
    midpoint["point_type"] = serde_json::json!("Midpoint");
    composite["active_midpoints"] = serde_json::json!([midpoint]);
    let mut results = Vec::new();
    for dual in [false, true] {
        for (kind, subject) in [("return", &returned), ("composite", &composite)] {
            let mut document = context_chart_document(dual);
            let slot = if dual { "first_subject" } else { "subject" };
            document[slot] = subject.clone();
            // Single Natal is allowed to carry either canonical sibling model;
            // the enclosing chart label must not select its subject's class.
            results.push((kind, dual, run(&document)));
        }
    }
    // Exact dependency/class-declaration controls retain these smart-union
    // choices: valid nested parents outrank natal, and natal outranks return.
    let mut overlap_results = Vec::new();
    let mut natal_return = natal.clone();
    natal_return["return_type"] = serde_json::json!("Solar");
    let mut natal_composite = natal.clone();
    natal_composite["first_subject"] = natal.clone();
    natal_composite["second_subject"] = context_chart_subject("Second");
    natal_composite["composite_chart_type"] = serde_json::json!("Midpoint");
    for (nested, expected) in [
        (natal_return.clone(), "natal"),
        (natal_composite.clone(), "composite"),
    ] {
        let mut document = context_chart_document(false);
        document["subject"] = nested;
        overlap_results.push((expected, run(&document)));
    }
    natal_return["is_diurnal"] = serde_json::Value::Null;
    let mut nullable_return = context_chart_document(false);
    nullable_return["subject"] = natal_return;
    overlap_results.push(("return", run(&nullable_return)));
    let mut ignored_return_civil = nullable_return.clone();
    for field in ["year", "month", "day", "hour", "minute"] {
        ignored_return_civil["subject"][field] = serde_json::json!("invalid Source-unknown extra");
    }
    overlap_results.push(("return", run(&ignored_return_civil)));
    // This Composite remains valid for Source and outranks Natal. Native i64
    // capacity must fail clearly rather than silently select a different class.
    let mut capacity_composite = natal_composite.clone();
    capacity_composite["first_subject"]["year"] = serde_json::json!("9223372036854775808");
    let mut unsupported_composite = context_chart_document(false);
    unsupported_composite["subject"] = capacity_composite;
    let capacity_result = run(&unsupported_composite);
    natal_composite["first_subject"] = serde_json::Value::Null;
    let mut ignored_bad_composite = context_chart_document(false);
    ignored_bad_composite["subject"] = natal_composite;
    overlap_results.push(("natal", run(&ignored_bad_composite)));
    let mut dual_return = context_chart_document(true);
    dual_return["second_subject"] = returned.clone();
    results.push(("return", true, run(&dual_return)));
    let mut invalid_second = context_chart_document(true);
    invalid_second["second_subject"] = composite.clone();
    let invalid_second = run(&invalid_second);
    let mut invalid_composite = context_chart_document(false);
    composite["house_anchor"] = serde_json::json!("auto");
    invalid_composite["subject"] = composite;
    let invalid_composite = run(&invalid_composite);
    let mut invalid_return = context_chart_document(false);
    returned["zodiac_type"] = serde_json::json!("Sidereal");
    invalid_return["subject"] = returned;
    let invalid_return = run(&invalid_return);
    let mut label_controls = Vec::new();
    for label in ["Composite", "SingleReturnChart"] {
        let mut document = context_chart_document(false);
        document["subject"] = natal.clone();
        document["chart_type"] = serde_json::json!(label);
        label_controls.push(run(&document));
    }
    std::fs::remove_dir_all(root).unwrap();
    for (kind, dual, result) in results {
        assert_eq!(result.code, 0, "{kind} dual={dual}: {}", result.stderr);
        let text: String = serde_json::from_str(&result.stdout).unwrap();
        if kind == "return" {
            assert!(text.contains("<return_info type=\"Solar\""), "{text}");
        } else {
            assert!(text.contains("<composite_info type=\"Midpoint\""), "{text}");
            assert!(text.contains("first_subject=\"First\""), "{text}");
            assert!(text.contains("second_subject=\"Second\""), "{text}");
            assert!(text.contains("OwnedStar"), "{text}");
            assert!(text.contains("OwnedMidpoint"), "{text}");
        }
    }
    for (expected, result) in overlap_results {
        assert_eq!(result.code, 0, "{expected}: {}", result.stderr);
        let text: String = serde_json::from_str(&result.stdout).unwrap();
        assert_eq!(
            text.contains("<composite_info"),
            expected == "composite",
            "{text}"
        );
        assert_eq!(
            text.contains("<return_info"),
            expected == "return",
            "{text}"
        );
    }
    for result in label_controls {
        assert_eq!(result.code, 0, "{}", result.stderr);
        let text: String = serde_json::from_str(&result.stdout).unwrap();
        assert!(!text.contains("<return_info"), "{text}");
        assert!(!text.contains("<composite_info"), "{text}");
    }
    assert_eq!(capacity_result.code, 4, "{}", capacity_result.stderr);
    assert!(capacity_result.stdout.is_empty());
    assert_eq!(
        capacity_result.stderr,
        "kerykeion: error: model integer outside native i64 capacity\n"
    );
    for result in [invalid_second, invalid_composite, invalid_return] {
        assert_eq!(result.code, 4, "{}", result.stderr);
        assert!(result.stdout.is_empty());
    }
}

#[test]
fn bare_context_return_optional_metadata_never_invents_a_place_or_date() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-return-optional-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("return.json");
    let run = |document: &serde_json::Value| {
        std::fs::write(&file, serde_json::to_vec(document).unwrap()).unwrap();
        kerykeion_cli::run_command_with_store(
            &[
                "call".into(),
                "to_context".into(),
                "--param".into(),
                format!("model={}", file.display()),
                "-f".into(),
                "json".into(),
            ],
            false,
            &root,
        )
    };
    let mut returned = context_chart_subject("Owned Return");
    for field in ["year", "month", "day", "hour", "minute"] {
        returned.as_object_mut().unwrap().remove(field);
    }
    returned["return_type"] = serde_json::json!("Solar");
    returned["is_diurnal"] = serde_json::Value::Null;
    let ring = [
        "city",
        "nation",
        "lng",
        "lat",
        "altitude",
        "tz_str",
        "iso_formatted_local_datetime",
        "iso_formatted_utc_datetime",
        "julian_day",
        "day_of_week",
    ];
    let mut missing_results = Vec::new();
    for explicit_null in [false, true] {
        let mut absent = returned.clone();
        for key in ring {
            if explicit_null {
                absent[key] = serde_json::Value::Null;
            } else {
                absent.as_object_mut().unwrap().remove(key);
            }
        }
        let mut single = context_chart_document(false);
        single["subject"] = absent.clone();
        let mut dual = context_chart_document(true);
        dual["first_subject"] = absent.clone();
        dual["second_subject"] = absent.clone();
        missing_results.push([(run(&absent), 1), (run(&single), 1), (run(&dual), 2)]);
    }
    let guarded_results = ["lng", "lat", "iso_formatted_local_datetime"].map(|key| {
        let mut incomplete = returned.clone();
        incomplete.as_object_mut().unwrap().remove(key);
        run(&incomplete)
    });
    // ISO is a plain optional string on the base model. Context partitions it
    // for display and omits None attributes; admission must not parse a date.
    let mut opaque = returned;
    opaque["iso_formatted_local_datetime"] = serde_json::json!("owned opaque ISO");
    for key in ["city", "nation", "tz_str"] {
        opaque[key] = serde_json::Value::Null;
    }
    let opaque_result = run(&opaque);
    std::fs::remove_dir_all(root).unwrap();
    for outcomes in &missing_results {
        for (result, expected_returns) in outcomes {
            assert_eq!(result.code, 0, "{}", result.stderr);
            let text: String = serde_json::from_str(&result.stdout).unwrap();
            assert_eq!(
                text.matches("<return_info type=\"Solar\"").count(),
                *expected_returns
            );
            assert!(!text.contains("<birth_data"), "{text}");
            assert!(!text.contains("<transit_data"), "{text}");
        }
    }
    for (absent, explicit_null) in missing_results[0].iter().zip(&missing_results[1]) {
        assert_eq!(absent.0.stdout, explicit_null.0.stdout);
    }
    for result in guarded_results {
        assert_eq!(result.code, 0, "{}", result.stderr);
        let text: String = serde_json::from_str(&result.stdout).unwrap();
        assert!(text.contains("<return_info type=\"Solar\""), "{text}");
        assert!(!text.contains("<birth_data"), "{text}");
    }
    assert_eq!(opaque_result.code, 0, "{}", opaque_result.stderr);
    let text: String = serde_json::from_str(&opaque_result.stdout).unwrap();
    let birth = text
        .lines()
        .find(|line| line.contains("<birth_data"))
        .unwrap();
    assert!(birth.contains("date=\"owned opaque ISO \""), "{birth}");
    for absent in ["city=", "nation=", "tz="] {
        assert!(!birth.contains(absent), "{birth}");
    }
}

#[test]
fn bare_context_aspect_keeps_canonical_scalar_fields_and_required_movement() {
    let root =
        std::env::temp_dir().join(format!("kerykeion-context-aspect-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("aspect.json");
    let run = |document: &serde_json::Value| {
        std::fs::write(&file, serde_json::to_vec(document).unwrap()).unwrap();
        kerykeion_cli::run_command_with_store(
            &[
                "call".to_owned(),
                "to_context".to_owned(),
                "--param".to_owned(),
                format!("model={}", file.display()),
                "-f".to_owned(),
                "json".to_owned(),
            ],
            false,
            &root,
        )
    };
    // Pinned AspectModel has only plain scalar declarations, two speed defaults,
    // and a required movement literal. There are no model validators to bypass.
    let document = serde_json::json!({
        "p1_name":"0.0", "p1_owner":"First", "p1_abs_pos":0.0,
        "p2_name":"Moon", "p2_owner":"Second", "p2_abs_pos":1.0,
        "aspect":"conjunction", "orbit":0.0, "aspect_degrees":0,
        "diff":1.0, "p1":0, "p2":1, "aspect_movement":"Static"
    });
    let baseline = run(&document);
    let mut strings = document.clone();
    for field in [
        "p1_abs_pos",
        "p2_abs_pos",
        "orbit",
        "diff",
        "aspect_degrees",
        "p1",
        "p2",
    ] {
        strings[field] = serde_json::Value::String(document[field].to_string());
    }
    strings["p1_speed"] = serde_json::json!(false);
    strings["p2_speed"] = serde_json::json!("1.0");
    let coerced = run(&strings);
    let mut wide = document.clone();
    wide["aspect_degrees"] = serde_json::json!("9223372036854775807.0");
    wide["p1"] = serde_json::json!(i64::MIN);
    wide["p2"] = serde_json::json!(i64::MAX);
    let wide_result = run(&wide);
    let mut refusals = Vec::new();
    for field in [
        "p1_name",
        "p1_owner",
        "p1_abs_pos",
        "p2_name",
        "p2_owner",
        "p2_abs_pos",
        "aspect",
        "orbit",
        "aspect_degrees",
        "diff",
        "p1",
        "p2",
        "aspect_movement",
    ] {
        let mut missing = document.clone();
        missing.as_object_mut().unwrap().remove(field);
        refusals.push(run(&missing));
        let mut null = document.clone();
        null[field] = serde_json::Value::Null;
        refusals.push(run(&null));
    }
    for (field, invalid) in [
        ("p1_speed", serde_json::Value::Null),
        ("p2_speed", serde_json::Value::Null),
        ("aspect_movement", serde_json::json!("static")),
        ("p1", serde_json::json!("not-an-integer")),
        ("p2", serde_json::json!(1.5)),
        ("orbit", serde_json::json!([])),
        ("p1_name", serde_json::json!(1)),
    ] {
        let mut invalid_document = document.clone();
        invalid_document[field] = invalid;
        refusals.push(run(&invalid_document));
    }
    let mut capacity = Vec::new();
    for field in ["aspect_degrees", "p1", "p2"] {
        let mut outside = document.clone();
        outside[field] = serde_json::json!("9223372036854775808");
        capacity.push(run(&outside));
    }
    std::fs::remove_dir_all(root).unwrap();
    assert_eq!(baseline.code, 0, "{}", baseline.stderr);
    assert_eq!(coerced.code, 0, "{}", coerced.stderr);
    assert_eq!(coerced.stdout, baseline.stdout);
    let text: String = serde_json::from_str(&baseline.stdout).unwrap();
    assert!(text.starts_with("<aspect "), "{text}");
    assert!(text.contains("p1=\"0.0\""), "{text}");
    assert!(text.contains("movement=\"static\""), "{text}");
    assert_eq!(wide_result.code, 0, "{}", wide_result.stderr);
    let text: String = serde_json::from_str(&wide_result.stdout).unwrap();
    assert!(text.contains("angle=\"9223372036854775807\""), "{text}");
    for refusal in refusals {
        assert_eq!(refusal.code, 4, "{}", refusal.stderr);
        assert!(refusal.stdout.is_empty());
    }
    // Arbitrary larger Source integers use the checked standalone i64 error.
    for refusal in capacity {
        assert_eq!(refusal.code, 4, "{}", refusal.stderr);
        assert!(refusal.stdout.is_empty());
        assert!(
            refusal.stderr.contains("outside native i64 capacity"),
            "{}",
            refusal.stderr
        );
    }
}

#[test]
fn bare_calls_acquire_before_output_and_keep_context_string() {
    let root = std::env::temp_dir().join(format!("kerykeion-call-bare-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let run = |args: &[&str]| {
        kerykeion_cli::run_command_with_store(
            &args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(),
            false,
            &root,
        )
    };
    for (target, message) in [
        (
            "to_context",
            "missing 1 required positional argument: 'model'",
        ),
        ("DominantMethod", "Cannot instantiate typing.Literal"),
        ("ChartDataModel", "Cannot instantiate typing.Union"),
    ] {
        let result = run(&["call", target, "-f", "bad"]);
        assert_eq!(result.code, 4, "{}", result.stderr);
        assert!(result.stdout.is_empty());
        assert!(result.stderr.contains(message), "{}", result.stderr);
        assert!(!result.stderr.contains("unknown format"));
        let traced = run(&["--traceback", "call", target, "-f", "bad"]);
        assert_eq!(traced.code, 4);
        assert!(traced.stdout.is_empty());
        let expected = if target == "to_context" {
            format!("TypeError: to_context() {message}\n")
        } else {
            format!("TypeError: {message}\n")
        };
        assert_eq!(traced.stderr, expected);
    }
    let values = [
        (
            "point",
            serde_json::json!({"name":"Sun","quality":"Cardinal","element":"Fire",
            "sign":"Ari","sign_num":0,"position":12.5,"abs_pos":12.5,"emoji":"♈",
            "point_type":"AstrologicalPoint"}),
            "<point",
        ),
        (
            "phase",
            serde_json::json!({"degrees_between_s_m":0.0,"moon_phase":1,
            "moon_emoji":"🌑","moon_phase_name":"New Moon"}),
            "<lunar_phase",
        ),
        (
            "element",
            serde_json::json!({"fire":1.0,"earth":0.0,"air":0.0,"water":0.0,
            "fire_percentage":100,"earth_percentage":0,"air_percentage":0,"water_percentage":0}),
            "<element_distribution",
        ),
    ];
    for (name, value, prefix) in values {
        let file = root.join(format!("{name}.json"));
        std::fs::write(&file, serde_json::to_vec(&value).unwrap()).unwrap();
        let param = format!("model={}", file.display());
        let json = run(&["call", "to_context", "--param", &param, "-f", "json"]);
        assert_eq!(json.code, 0, "{}", json.stderr);
        let text: String = serde_json::from_str(&json.stdout).expect("actual string result");
        assert!(text.starts_with(prefix), "{name}: {text}");
        let plain = run(&["call", "to_context", "--param", &param, "-f", "text"]);
        assert_eq!(plain.code, 0, "{}", plain.stderr);
        assert_eq!(plain.stdout, format!("{}\n", text.trim_end_matches('\n')));
        let xml = run(&["call", "to_context", "--param", &param, "-f", "xml"]);
        assert_eq!(xml.code, 4, "{}", xml.stderr);
        assert!(xml.stderr.contains("str"), "{}", xml.stderr);
    }
    let empty = run(&["call", "to_context", "--param", "model=[]", "-f", "bad"]);
    assert_eq!(empty.code, 4);
    assert!(
        empty.stderr.contains("Cannot serialize an empty list"),
        "{}",
        empty.stderr
    );
    let midpoint = r#"model=[{"point_a":"Sun","point_b":"Moon","point_a_abs_pos":0.0,"point_b_abs_pos":20.0,"midpoint_abs_pos":10.0,"midpoint_sign":"Ari","midpoint_position":10.0,"midpoint_modulus_90":10.0,"aspects_to_midpoint":[]}]"#;
    let result = run(&["call", "to_context", "--param", midpoint, "-f", "json"]);
    assert_eq!(result.code, 0, "{}", result.stderr);
    let text: String = serde_json::from_str(&result.stdout).unwrap();
    assert!(text.contains("midpoint"), "{text}");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn bare_context_solar_arc_file_uses_declared_empty_list_defaults() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-solar-arc-defaults-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("solar-arc.json");
    // Pinned SolarArcSubjectModel declares both lists with default_factory=list.
    let document = serde_json::json!({
        "natal_name": "Manual",
        "target_iso_utc_datetime": "2000-01-01T12:00:00+00:00",
        "solar_arc": 1.0
    });
    std::fs::write(&file, serde_json::to_vec(&document).unwrap()).unwrap();
    let args = [
        "call".to_owned(),
        "to_context".to_owned(),
        "--param".to_owned(),
        format!("model={}", file.display()),
        "-f".to_owned(),
        "json".to_owned(),
    ];
    let result = kerykeion_cli::run_command_with_store(&args, false, &root);
    let refusals = ["directed_points", "directed_to_natal_aspects"].map(|field| {
        let mut invalid = document.clone();
        invalid[field] = serde_json::Value::Null;
        std::fs::write(&file, serde_json::to_vec(&invalid).unwrap()).unwrap();
        kerykeion_cli::run_command_with_store(&args, false, &root)
    });
    std::fs::remove_dir_all(root).unwrap();
    assert_eq!(result.code, 0, "{}", result.stderr);
    for refusal in refusals {
        assert_eq!(refusal.code, 4, "{}", refusal.stderr);
        assert!(refusal.stdout.is_empty());
    }
    let text: String = serde_json::from_str(&result.stdout).expect("actual context string");
    assert!(text.starts_with("<solar_arc_analysis "), "{text}");
    assert!(text.contains("natal=\"Manual\""), "{text}");
    assert!(!text.contains("<directed_points"), "{text}");
    assert!(!text.contains("<directed_natal_aspects"), "{text}");
}

#[test]
fn bare_context_inline_midpoint_uses_declared_empty_aspect_default() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-midpoint-default-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    // Pinned MidpointModel defaults only the omitted aspects_to_midpoint list.
    let midpoint = r#"model=[{"point_a":"Sun","point_b":"Moon","point_a_abs_pos":0.0,"point_b_abs_pos":20.0,"midpoint_abs_pos":10.0,"midpoint_sign":"Ari","midpoint_position":10.0,"midpoint_modulus_90":10.0}]"#;
    let args = ["call", "to_context", "--param", midpoint, "-f", "json"].map(str::to_owned);
    let result = kerykeion_cli::run_command_with_store(&args, false, &root);
    let mut invalid: serde_json::Value =
        serde_json::from_str(midpoint.strip_prefix("model=").unwrap()).unwrap();
    invalid[0]["aspects_to_midpoint"] = serde_json::Value::Null;
    let mut invalid_args = args.clone();
    invalid_args[3] = format!("model={invalid}");
    let refusal = kerykeion_cli::run_command_with_store(&invalid_args, false, &root);
    std::fs::remove_dir_all(root).unwrap();
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert_eq!(refusal.code, 4, "{}", refusal.stderr);
    assert!(refusal.stdout.is_empty());
    let text: String = serde_json::from_str(&result.stdout).expect("actual context string");
    assert!(
        text.starts_with("<midpoints_analysis count=\"1\" activated=\"0\">"),
        "{text}"
    );
    assert!(text.contains("pair=\"Sun/Moon\""), "{text}");
}

#[test]
fn bare_context_numeric_strings_follow_declared_float_fields() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-float-strings-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("model.json");
    let run = |document: &serde_json::Value, inline: bool| {
        let param = if inline {
            format!("model=[{document}]")
        } else {
            std::fs::write(&file, serde_json::to_vec(document).unwrap()).unwrap();
            format!("model={}", file.display())
        };
        kerykeion_cli::run_command_with_store(
            &["call", "to_context", "--param", &param, "-f", "json"].map(str::to_owned),
            false,
            &root,
        )
    };
    let midpoint = serde_json::json!({
        "point_a": "0.0", "point_b": "Moon",
        "point_a_abs_pos": 0.0, "point_b_abs_pos": 20.0,
        "midpoint_abs_pos": 10.0, "midpoint_sign": "Ari",
        "midpoint_position": 10.0, "midpoint_modulus_90": 10.0
    });
    let solar_arc = serde_json::json!({
        "natal_name": "1.0", "target_iso_utc_datetime": "2000-01-01T12:00:00+00:00",
        "solar_arc": 1.0
    });
    // The pin declares these as plain floats, with no model/field strict flag.
    // Compare actual public output to the same documents' numeric baseline;
    // numeric-looking text names must remain text and required nulls invalid.
    let mut outcomes = Vec::new();
    for (document, inline, fields, preserved_text) in [
        (
            midpoint,
            true,
            &[
                "point_a_abs_pos",
                "point_b_abs_pos",
                "midpoint_abs_pos",
                "midpoint_position",
                "midpoint_modulus_90",
            ][..],
            "pair=\"0.0/Moon\"",
        ),
        (solar_arc, false, &["solar_arc"][..], "natal=\"1.0\""),
    ] {
        let baseline = run(&document, inline);
        let mut text_numbers = document.clone();
        for field in fields {
            text_numbers[*field] = serde_json::Value::String(document[*field].to_string());
        }
        let strings = run(&text_numbers, inline);
        let mut refusals = Vec::new();
        for invalid in [
            serde_json::Value::Null,
            serde_json::json!("not-a-number"),
            serde_json::json!([]),
        ] {
            let mut invalid_document = document.clone();
            invalid_document[fields[0]] = invalid;
            refusals.push(run(&invalid_document, inline));
        }
        let mut missing = document;
        missing.as_object_mut().unwrap().remove(fields[0]);
        refusals.push(run(&missing, inline));
        outcomes.push((baseline, strings, refusals, preserved_text));
    }
    std::fs::remove_dir_all(root).unwrap();
    for (baseline, strings, refusals, preserved_text) in outcomes {
        assert_eq!(baseline.code, 0, "{}", baseline.stderr);
        assert_eq!(strings.code, 0, "{}", strings.stderr);
        assert_eq!(strings.stdout, baseline.stdout);
        let text: String = serde_json::from_str(&strings.stdout).expect("actual context string");
        assert!(text.contains(preserved_text), "{text}");
        for refusal in refusals {
            assert_eq!(refusal.code, 4, "{}", refusal.stderr);
            assert!(refusal.stdout.is_empty());
        }
    }
}

#[test]
fn bare_context_integer_fields_keep_exact_non_strict_values() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-integer-fields-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("model.json");
    let run = |document: &serde_json::Value, inline: bool| {
        let param = if inline {
            format!("model=[{document}]")
        } else {
            std::fs::write(&file, serde_json::to_vec(document).unwrap()).unwrap();
            format!("model={}", file.display())
        };
        kerykeion_cli::run_command_with_store(
            &["call", "to_context", "--param", &param, "-f", "json"].map(str::to_owned),
            false,
            &root,
        )
    };
    let midpoint = serde_json::json!({
        "point_a":"0", "point_b":"Moon", "point_a_abs_pos":0.0,
        "point_b_abs_pos":20.0, "midpoint_abs_pos":10.0, "midpoint_sign":"Ari",
        "midpoint_position":10.0, "midpoint_modulus_90":10.0,
        "aspects_to_midpoint":[{"point_name":"1", "point_abs_pos":12.0,
            "aspect":"conjunction", "aspect_degrees":0, "orb":2.0}]
    });
    let solar_arc = serde_json::json!({
        "natal_name":"1", "target_iso_utc_datetime":"owned", "solar_arc":1.0,
        "directed_to_natal_aspects":[{"directed_point":"Sun", "natal_point":"Moon",
            "directed_abs_pos":1.0, "natal_abs_pos":0.0, "aspect":"conjunction",
            "aspect_degrees":0, "orb":1.0}]
    });
    let mut accepted = Vec::new();
    let mut refused = Vec::new();
    let mut capacity = Vec::new();
    for (document, inline, pointer) in [
        (midpoint, true, "/aspects_to_midpoint/0/aspect_degrees"),
        (
            solar_arc,
            false,
            "/directed_to_natal_aspects/0/aspect_degrees",
        ),
    ] {
        // Pinned plain-int fields admit strings, booleans and integral floats;
        // their ordinary standalone domain includes the full checked i64 range.
        for (value, expected) in [
            (serde_json::json!("0"), 0_i64),
            (serde_json::json!(true), 1),
            (serde_json::json!(2.0), 2),
            (serde_json::json!("+1.000"), 1),
            (serde_json::json!("2147483648"), 2_147_483_648),
            (serde_json::json!(i64::MIN), i64::MIN),
            (serde_json::json!(i64::MAX), i64::MAX),
            (serde_json::json!("9223372036854775807.0"), i64::MAX),
        ] {
            let mut supplied = document.clone();
            *supplied.pointer_mut(pointer).unwrap() = value;
            accepted.push((run(&supplied, inline), expected));
        }
        for invalid in [
            serde_json::json!("1.5"),
            serde_json::json!("1e2"),
            serde_json::json!("١٢"),
            serde_json::json!(1.5),
            serde_json::Value::Null,
            serde_json::json!([]),
        ] {
            let mut supplied = document.clone();
            *supplied.pointer_mut(pointer).unwrap() = invalid;
            refused.push(run(&supplied, inline));
        }
        // These strings are valid arbitrary Source integers. The native profile
        // instead returns a checked capacity error beyond its signed i64 domain.
        for outside in ["9223372036854775808", "-9223372036854775809"] {
            let mut supplied = document.clone();
            *supplied.pointer_mut(pointer).unwrap() = serde_json::json!(outside);
            capacity.push(run(&supplied, inline));
        }
    }
    std::fs::remove_dir_all(root).unwrap();
    for (outcome, expected) in accepted {
        assert_eq!(outcome.code, 0, "{}", outcome.stderr);
        let text: String = serde_json::from_str(&outcome.stdout).expect("actual context string");
        assert!(text.contains(&format!("degrees=\"{expected}\"")), "{text}");
    }
    for outcome in refused {
        assert_eq!(outcome.code, 4, "{}", outcome.stderr);
        assert!(outcome.stdout.is_empty());
    }
    for outcome in capacity {
        assert_eq!(outcome.code, 4, "{}", outcome.stderr);
        assert!(outcome.stdout.is_empty());
        assert!(
            outcome.stderr.contains("outside native i64 capacity"),
            "{}",
            outcome.stderr
        );
    }
}

#[test]
fn bare_context_directed_point_bool_uses_declared_scalar_admission() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-bool-field-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("solar-arc.json");
    // The pinned directed-point declaration has a plain, required bool field.
    let document = serde_json::json!({
        "natal_name":"Manual", "target_iso_utc_datetime":"2000-01-01T12:00:00+00:00",
        "solar_arc":1.0,
        "directed_points":[{"name":"Manual point", "natal_abs_pos":1.0,
            "directed_abs_pos":2.0, "natal_sign":"Ari", "directed_sign":"Ari",
            "directed_position":2.0, "sign_changed":false}]
    });
    let run = |value: &serde_json::Value| {
        std::fs::write(&file, serde_json::to_vec(value).unwrap()).unwrap();
        kerykeion_cli::run_command_with_store(
            &[
                "call",
                "to_context",
                "--param",
                &format!("model={}", file.display()),
                "-f",
                "json",
            ]
            .map(str::to_owned),
            false,
            &root,
        )
    };
    let mut successes = Vec::new();
    for (value, expected) in [
        (serde_json::json!("TrUe"), true),
        (serde_json::json!(0), false),
        (serde_json::json!(1), true),
        (serde_json::json!(true), true),
        (serde_json::json!(false), false),
    ] {
        let mut input = document.clone();
        input["directed_points"][0]["sign_changed"] = value;
        let mut baseline = document.clone();
        baseline["directed_points"][0]["sign_changed"] = serde_json::json!(expected);
        successes.push((run(&input), run(&baseline), expected));
    }
    let mut refusals = Vec::new();
    for value in [
        serde_json::Value::Null,
        serde_json::json!([]),
        serde_json::json!(2),
        serde_json::json!("not-a-boolean"),
    ] {
        let mut input = document.clone();
        input["directed_points"][0]["sign_changed"] = value;
        refusals.push(run(&input));
    }
    let mut missing = document;
    missing["directed_points"][0]
        .as_object_mut()
        .unwrap()
        .remove("sign_changed");
    refusals.push(run(&missing));
    std::fs::remove_dir_all(root).unwrap();
    for (actual, baseline, expected) in successes {
        assert_eq!(actual.code, 0, "{}", actual.stderr);
        assert_eq!(baseline.code, 0, "{}", baseline.stderr);
        assert_eq!(actual.stdout, baseline.stdout);
        let text: String = serde_json::from_str(&actual.stdout).expect("actual context string");
        assert!(text.starts_with("<solar_arc_analysis "), "{text}");
        assert!(
            text.contains(&format!("sign_changed=\"{expected}\"")),
            "{text}"
        );
    }
    for refusal in refusals {
        assert_eq!(refusal.code, 4, "{}", refusal.stderr);
        assert!(refusal.stdout.is_empty());
    }
}

/// Exercise actual file-backed acquisition for a distribution's plain scalars.
/// The pinned models require every total and percentage without range bounds;
/// the shared kernel emits ordered, unmodified arbitrary integer percentages.
fn check_distribution_numeric_admission(
    kind: &str,
    document: serde_json::Value,
    totals: &[&str],
    percentages: &[&str],
    expected: &str,
) {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-{kind}-admission-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("distribution.json");
    let run = |input: &serde_json::Value| {
        std::fs::write(&file, serde_json::to_vec(input).unwrap()).unwrap();
        kerykeion_cli::run_command_with_store(
            &[
                "call",
                "to_context",
                "--param",
                &format!("model={}", file.display()),
                "-f",
                "json",
            ]
            .map(str::to_owned),
            false,
            &root,
        )
    };
    let mut successes = vec![(run(&document), expected.to_owned())];
    let mut strings = document.clone();
    for field in totals.iter().chain(percentages) {
        strings[*field] = serde_json::json!(document[*field].to_string());
    }
    successes.push((run(&strings), expected.to_owned()));
    let mut mixed = document.clone();
    for field in totals {
        mixed[*field] = serde_json::json!(true);
    }
    // Float booleans, integer integral floats and integer booleans all reach
    // their declared fields. No sum-to-100 or 0..100 constraint exists here.
    for (field, value) in percentages.iter().zip([
        serde_json::json!(101.0),
        serde_json::json!(-2.0),
        serde_json::json!(true),
        serde_json::json!(false),
    ]) {
        mixed[*field] = value;
    }
    successes.push((run(&mixed), expected.to_owned()));
    for value in [i64::MIN, i64::MAX] {
        let mut input = document.clone();
        input[percentages[0]] = serde_json::json!(value.to_string());
        successes.push((
            run(&input),
            expected.replacen("101%", &format!("{value}%"), 1),
        ));
    }

    let mut refusals = Vec::new();
    for field in totals.iter().chain(percentages) {
        let mut missing = document.clone();
        missing.as_object_mut().unwrap().remove(*field);
        refusals.push(run(&missing));
        let mut null = document.clone();
        null[*field] = serde_json::Value::Null;
        refusals.push(run(&null));
    }
    for (field, invalid) in [
        (totals[0], serde_json::json!("not-a-number")),
        (totals[0], serde_json::json!([])),
        (percentages[0], serde_json::json!("1.5")),
        (percentages[0], serde_json::json!(1.5)),
        (percentages[0], serde_json::json!({})),
    ] {
        let mut input = document.clone();
        input[field] = invalid;
        refusals.push(run(&input));
    }
    for value in ["9223372036854775808", "-9223372036854775809"] {
        let mut input = document.clone();
        input[percentages[0]] = serde_json::json!(value);
        let refusal = run(&input);
        assert_eq!(refusal.code, 4, "{}", refusal.stderr);
        assert!(refusal.stdout.is_empty());
        assert!(refusal.stderr.contains("i64 capacity"));
        for malformed in [format!("{value}x"), format!("{value}.5")] {
            input[percentages[0]] = serde_json::json!(malformed);
            refusals.push(run(&input));
        }
    }
    std::fs::remove_dir_all(root).unwrap();

    for (actual, expected) in successes {
        assert_eq!(actual.code, 0, "{kind}: {}", actual.stderr);
        assert!(actual.stderr.is_empty(), "{kind}: {}", actual.stderr);
        let text: String = serde_json::from_str(&actual.stdout).expect("actual context string");
        assert_eq!(text, expected, "{kind}");
    }
    for actual in refusals {
        assert_eq!(actual.code, 4, "{kind}: {}", actual.stderr);
        assert!(actual.stdout.is_empty(), "{kind}");
    }
}

#[test]
fn bare_context_element_distribution_uses_declared_numeric_admission() {
    check_distribution_numeric_admission(
        "element",
        serde_json::json!({
            "fire":1.25, "earth":0.0, "air":-100.0, "water":2.0,
            "fire_percentage":101, "earth_percentage":-2,
            "air_percentage":1, "water_percentage":0
        }),
        &["fire", "earth", "air", "water"],
        &[
            "fire_percentage",
            "earth_percentage",
            "air_percentage",
            "water_percentage",
        ],
        "<element_distribution fire=\"101%\" earth=\"-2%\" air=\"1%\" water=\"0%\" />",
    );
}

#[test]
fn bare_context_quality_distribution_uses_declared_numeric_admission() {
    check_distribution_numeric_admission(
        "quality",
        serde_json::json!({
            "cardinal":1.25, "fixed":0.0, "mutable":-100.0,
            "cardinal_percentage":101, "fixed_percentage":-2,
            "mutable_percentage":1
        }),
        &["cardinal", "fixed", "mutable"],
        &[
            "cardinal_percentage",
            "fixed_percentage",
            "mutable_percentage",
        ],
        "<quality_distribution cardinal=\"101%\" fixed=\"-2%\" mutable=\"1%\" />",
    );
}

/// Invoke the actual file-backed union reader with one owned house document.
fn house_document_context(
    root: &std::path::Path,
    document: &serde_json::Value,
) -> kerykeion_cli::CommandOutcome {
    let file = root.join("house.json");
    std::fs::write(&file, serde_json::to_vec(document).unwrap()).unwrap();
    kerykeion_cli::run_command_with_store(
        &[
            "call",
            "to_context",
            "--param",
            &format!("model={}", file.display()),
            "-f",
            "json",
        ]
        .map(str::to_owned),
        false,
        root,
    )
}

/// Plain Source strings and signed integers are output metadata, not enums.
fn manual_house_placement() -> serde_json::Value {
    serde_json::json!({
        "point_name":"Manual", "point_degree":1.25, "point_sign":"Custom sign",
        "point_owner_name":"A", "projected_house_number":300,
        "projected_house_name":"Custom_House", "projected_house_owner_name":"B"
    })
}

#[test]
fn bare_context_placement_keeps_declared_labels_ordinals_and_optional_fields() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-placement-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let document = manual_house_placement();
    let expected = "<point_in_house point_name=\"Manual\" point_owner=\"A\" degree=\"1.25\" sign=\"Custom sign\" projected_house=\"Custom_House\" projected_house_number=\"300\" projected_house_owner=\"B\" />";
    let mut accepted = vec![(
        house_document_context(&root, &document),
        expected.to_owned(),
    )];
    let mut numeric = document.clone();
    numeric["point_degree"] = serde_json::json!("1.25");
    numeric["projected_house_number"] = serde_json::json!("-2.000");
    numeric["point_owner_house_name"] = serde_json::json!("");
    numeric["point_owner_house_number"] = serde_json::json!(true);
    let numeric_expected = expected
        .replace(
            " projected_house=",
            " owner_house_number=\"1\" projected_house=",
        )
        .replace("\"300\"", "\"-2\"");
    accepted.push((
        house_document_context(&root, &numeric),
        numeric_expected.clone(),
    ));
    numeric["point_owner_house_number"] = serde_json::json!(false);
    numeric["projected_house_number"] = serde_json::json!(-2.0);
    accepted.push((
        house_document_context(&root, &numeric),
        numeric_expected.replace("owner_house_number=\"1\"", "owner_house_number=\"0\""),
    ));
    let mut absent = document.clone();
    absent["point_owner_house_name"] = serde_json::Value::Null;
    absent["point_owner_house_number"] = serde_json::Value::Null;
    accepted.push((house_document_context(&root, &absent), expected.to_owned()));
    for value in [i64::MIN, i64::MAX] {
        let mut input = document.clone();
        input["projected_house_number"] = serde_json::json!(value.to_string());
        accepted.push((
            house_document_context(&root, &input),
            expected.replace("\"300\"", &format!("\"{value}\"")),
        ));
    }
    let mut refused = Vec::new();
    for field in [
        "point_name",
        "point_degree",
        "point_sign",
        "point_owner_name",
        "projected_house_number",
        "projected_house_name",
        "projected_house_owner_name",
    ] {
        let mut missing = document.clone();
        missing.as_object_mut().unwrap().remove(field);
        refused.push(house_document_context(&root, &missing));
        let mut null = document.clone();
        null[field] = serde_json::Value::Null;
        refused.push(house_document_context(&root, &null));
    }
    for (field, value) in [
        ("point_degree", serde_json::json!("bad")),
        ("projected_house_number", serde_json::json!(1.5)),
        ("point_owner_house_number", serde_json::json!("1.5")),
        ("point_sign", serde_json::json!(true)),
        ("projected_house_name", serde_json::json!([])),
    ] {
        let mut input = document.clone();
        input[field] = value;
        refused.push(house_document_context(&root, &input));
    }
    let mut capacity = Vec::new();
    for field in ["projected_house_number", "point_owner_house_number"] {
        for value in ["9223372036854775808", "-9223372036854775809"] {
            let mut input = document.clone();
            input[field] = serde_json::json!(value);
            capacity.push(house_document_context(&root, &input));
        }
    }
    std::fs::remove_dir_all(root).unwrap();
    for (actual, expected) in accepted {
        assert_eq!(actual.code, 0, "{}", actual.stderr);
        assert!(actual.stderr.is_empty(), "{}", actual.stderr);
        let text: String = serde_json::from_str(&actual.stdout).unwrap();
        assert_eq!(text, expected);
    }
    for actual in refused {
        assert_eq!(actual.code, 4, "{}", actual.stderr);
        assert!(actual.stdout.is_empty());
    }
    for actual in capacity {
        assert_eq!(actual.code, 4, "{}", actual.stderr);
        assert!(actual.stdout.is_empty());
        assert!(
            actual.stderr.contains("outside native i64 capacity"),
            "{}",
            actual.stderr
        );
    }
}

#[test]
fn bare_context_house_overlay_keeps_nested_models_and_list_defaults() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-house-overlay-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let document = serde_json::json!({
        "first_subject_name":"A", "second_subject_name":"B",
        "first_points_in_second_houses":[], "second_points_in_first_houses":[]
    });
    // Both cusp lists default empty; both point lists and names stay required.
    let mut accepted = vec![(
        house_document_context(&root, &document),
        "<house_overlay>\n</house_overlay>".to_owned(),
    )];
    let mut placement = manual_house_placement();
    placement["point_degree"] = serde_json::json!("1.25");
    placement["projected_house_number"] = serde_json::json!("300.000");
    let point = "<point_in_house point_name=\"Manual\" point_owner=\"A\" degree=\"1.25\" sign=\"Custom sign\" projected_house=\"Custom_House\" projected_house_number=\"300\" projected_house_owner=\"B\" />";
    for (field, tag, subject, target) in [
        (
            "first_points_in_second_houses",
            "first_points_in_second",
            "A",
            "B",
        ),
        (
            "second_points_in_first_houses",
            "second_points_in_first",
            "B",
            "A",
        ),
        (
            "first_cusps_in_second_houses",
            "first_cusps_in_second",
            "A",
            "B",
        ),
        (
            "second_cusps_in_first_houses",
            "second_cusps_in_first",
            "B",
            "A",
        ),
    ] {
        let mut input = document.clone();
        input[field] = serde_json::json!([placement.clone()]);
        accepted.push((house_document_context(&root, &input), format!("<house_overlay>\n  <{tag} subject=\"{subject}\" target=\"{target}\">\n    {point}\n  </{tag}>\n</house_overlay>")));
    }
    let mut refused = Vec::new();
    for field in [
        "first_subject_name",
        "second_subject_name",
        "first_points_in_second_houses",
        "second_points_in_first_houses",
    ] {
        let mut input = document.clone();
        input.as_object_mut().unwrap().remove(field);
        refused.push(house_document_context(&root, &input));
    }
    for field in [
        "first_points_in_second_houses",
        "second_points_in_first_houses",
        "first_cusps_in_second_houses",
        "second_cusps_in_first_houses",
    ] {
        for invalid in [serde_json::Value::Null, serde_json::json!([{}])] {
            let mut input = document.clone();
            input[field] = invalid;
            refused.push(house_document_context(&root, &input));
        }
    }
    std::fs::remove_dir_all(root).unwrap();
    for (actual, expected) in accepted {
        assert_eq!(actual.code, 0, "{}", actual.stderr);
        assert!(actual.stderr.is_empty(), "{}", actual.stderr);
        let text: String = serde_json::from_str(&actual.stdout).unwrap();
        assert_eq!(text, expected);
    }
    for actual in refused {
        assert_eq!(actual.code, 4, "{}", actual.stderr);
        assert!(actual.stdout.is_empty());
    }
}

#[test]
fn bare_context_lunar_phase_keeps_raw_derivation_before_scalar_admission() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-lunar-fields-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("lunar.json");
    let run = |document: &serde_json::Value| {
        std::fs::write(&file, serde_json::to_vec(document).unwrap()).unwrap();
        kerykeion_cli::run_command_with_store(
            &[
                "call",
                "to_context",
                "--param",
                &format!("model={}", file.display()),
                "-f",
                "json",
            ]
            .map(str::to_owned),
            false,
            &root,
        )
    };
    let full = serde_json::json!({
        "degrees_between_s_m":180.0, "moon_phase":15,
        "moon_emoji":"🌕", "moon_phase_name":"Full Moon",
        "major_phase":"Full Moon", "stage":"waning"
    });
    let mut inputs = Vec::new();
    let mut strings = full.clone();
    strings["degrees_between_s_m"] = serde_json::json!("180.0");
    strings["moon_phase"] = serde_json::json!("-1");
    inputs.push(("explicit strings", strings, -1_i64, "180.00"));
    for phase in [-1_i64, 256] {
        let mut input = full.clone();
        input["moon_phase"] = serde_json::json!(phase);
        inputs.push(("signed model day", input, phase, "180.00"));
    }
    for (phase, expected) in [
        (serde_json::json!(true), 1_i64),
        (serde_json::json!(15.0), 15),
        (serde_json::json!("256.0"), 256),
    ] {
        let mut input = full.clone();
        input["moon_phase"] = phase;
        inputs.push(("model int coercion", input, expected, "180.00"));
    }
    let mut legacy = full.clone();
    legacy["moon_phase"] = serde_json::json!("15");
    legacy.as_object_mut().unwrap().remove("major_phase");
    legacy.as_object_mut().unwrap().remove("stage");
    inputs.push(("legacy raw numeric separation", legacy, 15, "180.00"));
    let mut partial = full.clone();
    partial["moon_phase"] = serde_json::json!("15");
    partial.as_object_mut().unwrap().remove("stage");
    inputs.push(("one derived field absent", partial, 15, "180.00"));
    let mut explicit_bool = full.clone();
    explicit_bool["degrees_between_s_m"] = serde_json::json!(true);
    inputs.push((
        "explicit derived fields bypass raw guard",
        explicit_bool,
        15,
        "1.00",
    ));
    let successes: Vec<_> = inputs
        .into_iter()
        .map(|(label, input, phase, degrees)| (label, run(&input), phase, degrees))
        .collect();
    let mut invalid_inputs = Vec::new();
    for separation in [serde_json::json!("180.0"), serde_json::json!(true)] {
        let mut input = full.clone();
        input["degrees_between_s_m"] = separation;
        input.as_object_mut().unwrap().remove("major_phase");
        input.as_object_mut().unwrap().remove("stage");
        invalid_inputs.push(input);
    }
    for (field, value) in [
        ("degrees_between_s_m", serde_json::Value::Null),
        ("moon_phase", serde_json::Value::Null),
        ("moon_phase", serde_json::json!(1.5)),
        ("moon_emoji", serde_json::json!("not-an-emoji")),
        ("moon_phase_name", serde_json::json!("not-a-phase")),
        ("major_phase", serde_json::Value::Null),
        ("major_phase", serde_json::json!("not-a-phase")),
        ("stage", serde_json::Value::Null),
        ("stage", serde_json::json!("not-a-stage")),
    ] {
        let mut input = full.clone();
        input[field] = value;
        invalid_inputs.push(input);
    }
    for field in [
        "degrees_between_s_m",
        "moon_phase",
        "moon_emoji",
        "moon_phase_name",
    ] {
        let mut input = full.clone();
        input.as_object_mut().unwrap().remove(field);
        invalid_inputs.push(input);
    }
    let refusals: Vec<_> = invalid_inputs.iter().map(run).collect();
    let mut capacity = full;
    capacity["moon_phase"] = serde_json::json!("9223372036854775808");
    let capacity = run(&capacity);
    std::fs::remove_dir_all(root).unwrap();
    for (label, result, phase, degrees) in successes {
        assert_eq!(result.code, 0, "{label}: {}", result.stderr);
        let text: String = serde_json::from_str(&result.stdout).expect("actual lunar context");
        assert!(text.starts_with("<lunar_phase "), "{label}: {text}");
        assert!(
            text.contains(&format!("phase=\"{phase}\"")),
            "{label}: {text}"
        );
        assert!(
            text.contains(&format!("degrees_between=\"{degrees}\"")),
            "{label}: {text}"
        );
    }
    for refusal in refusals {
        assert_eq!(refusal.code, 4, "{}", refusal.stderr);
        assert!(refusal.stdout.is_empty());
    }
    assert_eq!(capacity.code, 4, "{}", capacity.stderr);
    assert!(
        capacity
            .stderr
            .contains("model integer outside native i64 capacity"),
        "{}",
        capacity.stderr
    );
}

/// Invoke actual transit document acquisition with an isolated profile store.
fn transit_document_context(
    root: &std::path::Path,
    document: &serde_json::Value,
) -> kerykeion_cli::CommandOutcome {
    let file = root.join("transit.json");
    std::fs::write(&file, serde_json::to_vec(document).unwrap()).unwrap();
    kerykeion_cli::run_command_with_store(
        &[
            "call",
            "to_context",
            "--param",
            &format!("model={}", file.display()),
            "-f",
            "json",
        ]
        .map(str::to_owned),
        false,
        root,
    )
}

/// A complete manual aspect whose plain numeric fields need model coercion.
fn manual_transit_aspect() -> serde_json::Value {
    serde_json::json!({
        "p1_name":"Mars", "p1_owner":"Moving", "p1_abs_pos":"1.0",
        "p2_name":"Moon", "p2_owner":"Natal", "p2_abs_pos":"2.0",
        "aspect":"square", "orbit":"1.25", "aspect_degrees":"90",
        "diff":"89.0", "p1":"4", "p2":"1", "p1_speed":true,
        "p2_speed":false, "aspect_movement":"Applying"
    })
}

#[test]
fn bare_context_transit_moment_admits_nested_scalars_and_keeps_required_labels() {
    let root =
        std::env::temp_dir().join(format!("kerykeion-context-moment-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    // date is a plain required string, not a datetime parser or sorting key.
    let document = serde_json::json!({"date":"owned date", "aspects":[manual_transit_aspect()]});
    let expected = "<transit_moment date=\"owned date\">\n  <aspects count=\"1\">\n    <aspect type=\"square\" p1_name=\"Mars\" p1_owner=\"Moving\" p2_name=\"Moon\" p2_owner=\"Transit\" orb=\"1.25\" angle=\"90\" />\n  </aspects>\n</transit_moment>";
    let mut accepted = vec![(transit_document_context(&root, &document), expected)];
    for input in [
        serde_json::json!({"date":"", "aspects":[]}),
        serde_json::json!({"date":"", "aspects":[], "subject":null}),
    ] {
        accepted.push((
            transit_document_context(&root, &input),
            "<transit_moment date=\"\" aspects=\"0\" />",
        ));
    }
    let mut refused = Vec::new();
    for field in ["date", "aspects"] {
        let mut input = document.clone();
        input.as_object_mut().unwrap().remove(field);
        refused.push(transit_document_context(&root, &input));
        input = document.clone();
        input[field] = serde_json::Value::Null;
        refused.push(transit_document_context(&root, &input));
    }
    for (pointer, invalid) in [
        ("/aspects", serde_json::json!({})),
        ("/aspects/0/orbit", serde_json::json!("bad")),
        ("/aspects/0/aspect_degrees", serde_json::json!(1.5)),
        ("/aspects/0/aspect_movement", serde_json::json!("Unknown")),
        ("/date", serde_json::json!(1)),
    ] {
        let mut input = document.clone();
        *input.pointer_mut(pointer).unwrap() = invalid;
        refused.push(transit_document_context(&root, &input));
    }
    std::fs::remove_dir_all(root).unwrap();
    for (actual, expected) in accepted {
        assert_eq!(actual.code, 0, "{}", actual.stderr);
        assert!(actual.stderr.is_empty(), "{}", actual.stderr);
        assert_eq!(
            serde_json::from_str::<String>(&actual.stdout).unwrap(),
            expected
        );
    }
    for actual in refused {
        assert_eq!(actual.code, 4, "{}", actual.stderr);
        assert!(actual.stdout.is_empty());
    }
}

#[test]
fn bare_context_transit_range_keeps_input_order_and_optional_date_rules() {
    let root = std::env::temp_dir().join(format!("kerykeion-context-range-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let document = serde_json::json!({
        "transits":[{"date":"second", "aspects":[]}, {"date":"first", "aspects":[manual_transit_aspect()]}],
        "dates":["last label", "first label"]
    });
    let body = "\n  <transit_moment date=\"second\" aspects=\"0\" />\n  <transit_moment date=\"first\">\n    <aspects count=\"1\">\n      <aspect type=\"square\" p1_name=\"Mars\" p1_owner=\"Moving\" p2_name=\"Moon\" p2_owner=\"Transit\" orb=\"1.25\" angle=\"90\" />\n    </aspects>\n  </transit_moment>\n</transit_analysis>";
    let mut accepted = vec![(
        transit_document_context(&root, &document),
        format!(
            "<transit_analysis moments=\"2\" from_date=\"last label\" to_date=\"first label\">{body}"
        ),
    )];
    for dates in [
        None,
        Some(serde_json::Value::Null),
        Some(serde_json::json!([])),
    ] {
        let mut input = document.clone();
        input.as_object_mut().unwrap().remove("dates");
        if let Some(dates) = dates {
            input["dates"] = dates;
        }
        input["subject"] = serde_json::Value::Null;
        accepted.push((
            transit_document_context(&root, &input),
            format!("<transit_analysis moments=\"2\">{body}"),
        ));
    }
    accepted.push((
        transit_document_context(&root, &serde_json::json!({"transits":[]})),
        "<transit_analysis moments=\"0\">\n</transit_analysis>".into(),
    ));
    let mut refused = Vec::new();
    for input in [
        serde_json::json!({}),
        serde_json::json!({"transits":null}),
        serde_json::json!({"transits":{}}),
        serde_json::json!({"transits":[{"date":"owned"}]}),
        serde_json::json!({"transits":[{"date":null,"aspects":[]}]}),
        serde_json::json!({"transits":[], "dates":"owned"}),
        serde_json::json!({"transits":[], "dates":[null]}),
        serde_json::json!({"transits":[], "dates":[1]}),
    ] {
        refused.push(transit_document_context(&root, &input));
    }
    std::fs::remove_dir_all(root).unwrap();
    for (actual, expected) in accepted {
        assert_eq!(actual.code, 0, "{}", actual.stderr);
        assert!(actual.stderr.is_empty(), "{}", actual.stderr);
        assert_eq!(
            serde_json::from_str::<String>(&actual.stdout).unwrap(),
            expected
        );
    }
    for actual in refused {
        assert_eq!(actual.code, 4, "{}", actual.stderr);
        assert!(actual.stdout.is_empty());
    }
}

/// Owned chart metadata with twelve distinct manual cusp coordinates, no engine.
fn manual_transit_subject() -> serde_json::Value {
    let mut subject = serde_json::json!({
        "name":"Manual subject", "city":"Owned", "nation":"XX", "lng":0.0, "lat":0.0,
        "tz_str":"UTC", "iso_formatted_local_datetime":"2000-01-01T00:00:00+00:00",
        "iso_formatted_utc_datetime":"2000-01-01T00:00:00+00:00", "julian_day":0.0,
        "day_of_week":"Monday", "zodiac_type":"Tropical", "houses_system_identifier":"P",
        "houses_system_name":"Owned", "perspective_type":"Apparent Geocentric",
        "year":2000, "month":1, "day":1, "hour":0, "minute":0, "is_diurnal":true,
        "houses_names_list":[], "active_points":[], "coincident_house_cusps":[]
    });
    for (index, house) in kerykeion_core::foundation::enums::HouseName::ORDERED
        .into_iter()
        .enumerate()
    {
        let name = house.as_str();
        subject[name.to_lowercase()] = serde_json::json!({
            "name":name, "quality":"Cardinal", "element":"Fire", "sign":"Ari",
            "sign_num":0, "position":0.0, "abs_pos":(index as f64)*30.0,
            "emoji":"", "point_type":"House"
        });
        subject["houses_names_list"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!(name));
    }
    subject
}

#[test]
fn bare_context_transits_validate_each_supplied_subject_with_the_existing_owner() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-transit-subject-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let base = manual_transit_subject();
    // The canonical reader is already independently covered; this checks its
    // actual three embedding locations, including an otherwise unused subject.
    let embedded = |subject: &serde_json::Value, location| match location {
        0 => serde_json::json!({"date":"owned", "aspects":[], "subject":subject}),
        1 => serde_json::json!({"transits":[], "subject":subject}),
        _ => serde_json::json!({"transits":[{"date":"owned", "aspects":[], "subject":subject}]}),
    };
    let mut accepted = Vec::new();
    let mut refused = Vec::new();
    let mut capacity = Vec::new();
    for location in 0..3 {
        for group in [
            None,
            Some(serde_json::Value::Null),
            Some(serde_json::json!([])),
        ] {
            let mut subject = base.clone();
            subject
                .as_object_mut()
                .unwrap()
                .remove("coincident_house_cusps");
            if let Some(group) = group {
                subject["coincident_house_cusps"] = group;
            }
            accepted.push(transit_document_context(
                &root,
                &embedded(&subject, location),
            ));
        }
        // A Serde field hook must retain the shared model scalar decoder,
        // rather than silently reverting the supplied subject to strict JSON.
        let mut scalars = base.clone();
        for field in ["lng", "lat", "julian_day"] {
            scalars[field] = serde_json::json!(base[field].to_string());
        }
        scalars["is_diurnal"] = serde_json::json!("TrUe");
        scalars["coincident_house_cusps"] = serde_json::Value::Null;
        scalars["first_house"]["position"] = serde_json::json!("0.0");
        scalars["first_house"]["decan_number"] = serde_json::json!("-129.000");
        accepted.push(transit_document_context(
            &root,
            &embedded(&scalars, location),
        ));
        let mut boolean = base.clone();
        boolean["lng"] = serde_json::json!(true);
        boolean["is_diurnal"] = serde_json::json!(1);
        accepted.push(transit_document_context(
            &root,
            &embedded(&boolean, location),
        ));
        for value in [None, Some(serde_json::Value::Null)] {
            let mut subject = base.clone();
            subject.as_object_mut().unwrap().remove("is_diurnal");
            if let Some(value) = value {
                subject["is_diurnal"] = value;
            }
            refused.push(transit_document_context(
                &root,
                &embedded(&subject, location),
            ));
        }
        for (pointer, value) in [
            ("/first_house/sign_num", serde_json::json!("0")),
            ("/lng", serde_json::json!("bad")),
            ("/is_diurnal", serde_json::json!(" true ")),
        ] {
            let mut subject = base.clone();
            *subject.pointer_mut(pointer).unwrap() = value;
            refused.push(transit_document_context(
                &root,
                &embedded(&subject, location),
            ));
        }
        for value in ["9223372036854775808", "-9223372036854775809"] {
            let mut subject = base.clone();
            subject["first_house"]["dignity_score"] = serde_json::json!(value);
            capacity.push(transit_document_context(
                &root,
                &embedded(&subject, location),
            ));
        }
        let mut sidereal = base.clone();
        sidereal["zodiac_type"] = serde_json::json!("Sidereal");
        refused.push(transit_document_context(
            &root,
            &embedded(&sidereal, location),
        ));
        let mut group = base.clone();
        group["coincident_house_cusps"] = serde_json::json!([[2, 1]]);
        refused.push(transit_document_context(&root, &embedded(&group, location)));
        let mut half_definition = base.clone();
        half_definition["custom_ayanamsa_t0"] = serde_json::json!(0.0);
        refused.push(transit_document_context(
            &root,
            &embedded(&half_definition, location),
        ));
    }
    std::fs::remove_dir_all(root).unwrap();
    for actual in accepted {
        assert_eq!(actual.code, 0, "{}", actual.stderr);
        assert!(actual.stderr.is_empty(), "{}", actual.stderr);
        let text: String = serde_json::from_str(&actual.stdout).unwrap();
        assert!(
            text.starts_with("<transit_moment ") || text.starts_with("<transit_analysis "),
            "{text}"
        );
    }
    for actual in refused {
        assert_eq!(actual.code, 4, "{}", actual.stderr);
        assert!(actual.stdout.is_empty());
    }
    for actual in capacity {
        assert_eq!(actual.code, 4, "{}", actual.stderr);
        assert!(actual.stdout.is_empty());
        assert_eq!(
            actual.stderr,
            "kerykeion: error: model integer outside native i64 capacity\n"
        );
    }
}

#[test]
fn bare_context_point_keeps_scalar_fields_and_sign_literal_distinct() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-point-fields-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("point.json");
    let run = |document: &serde_json::Value| {
        std::fs::write(&file, serde_json::to_vec(document).unwrap()).unwrap();
        kerykeion_cli::run_command_with_store(
            &[
                "call",
                "to_context",
                "--param",
                &format!("model={}", file.display()),
                "-f",
                "json",
            ]
            .map(str::to_owned),
            false,
            &root,
        )
    };
    let base = serde_json::json!({"name":"0.0","quality":"Cardinal","element":"Fire",
        "sign":"Ari","sign_num":0,"position":12.5,"abs_pos":12.5,"emoji":"♈",
        "point_type":"AstrologicalPoint","retrograde":false,"speed":1.0,"declination":-2.0});
    let mut numeric = base.clone();
    for field in [
        "decan_number",
        "dignity_score",
        "nakshatra_number",
        "nakshatra_pada",
    ] {
        numeric[field] = serde_json::json!(-129);
    }
    let mut text = numeric.clone();
    for field in ["position", "abs_pos", "speed", "declination"] {
        text[field] = serde_json::Value::String(numeric[field].to_string());
    }
    for field in [
        "decan_number",
        "dignity_score",
        "nakshatra_number",
        "nakshatra_pada",
    ] {
        text[field] = serde_json::json!("-129.0");
    }
    text["retrograde"] = serde_json::json!("off");
    text["source_reviewed"] = serde_json::json!("yes");
    text["is_out_of_bounds"] = serde_json::json!("f");
    let scalar_pair = (run(&numeric), run(&text));
    let literal_successes: Vec<_> = [
        serde_json::json!(0),
        serde_json::json!(11),
        serde_json::json!(false),
        serde_json::json!(true),
        serde_json::json!(0.0),
        serde_json::json!(1.0),
        serde_json::json!(11.0),
    ]
    .into_iter()
    .map(|value| {
        let mut document = base.clone();
        document["sign_num"] = value;
        run(&document)
    })
    .collect();
    let mut refusals = Vec::new();
    for value in [
        serde_json::json!(12),
        serde_json::json!(-1),
        serde_json::json!("0"),
        serde_json::json!(0.5),
        serde_json::Value::Null,
    ] {
        let mut document = base.clone();
        document["sign_num"] = value;
        refusals.push(run(&document));
    }
    for (field, value) in [
        ("quality", serde_json::json!("not-a-quality")),
        ("element", serde_json::json!("not-an-element")),
        ("sign", serde_json::json!("not-a-sign")),
        ("point_type", serde_json::json!("not-a-type")),
        ("name", serde_json::json!(0)),
        ("position", serde_json::Value::Null),
        ("abs_pos", serde_json::json!("not-a-number")),
        ("retrograde", serde_json::json!(2)),
        ("decan_number", serde_json::json!(1.5)),
        ("dignity_score", serde_json::json!("not-an-int")),
    ] {
        let mut document = base.clone();
        document[field] = value;
        refusals.push(run(&document));
    }
    let mut missing = base.clone();
    missing.as_object_mut().unwrap().remove("sign_num");
    refusals.push(run(&missing));
    let mut capacity = base;
    capacity["dignity_score"] = serde_json::json!("9223372036854775808");
    let capacity = run(&capacity);
    std::fs::remove_dir_all(root).unwrap();
    assert_eq!(scalar_pair.0.code, 0, "{}", scalar_pair.0.stderr);
    assert_eq!(scalar_pair.1.code, 0, "{}", scalar_pair.1.stderr);
    assert_eq!(scalar_pair.0.stdout, scalar_pair.1.stdout);
    let rendered: String = serde_json::from_str(&scalar_pair.1.stdout).unwrap();
    assert!(rendered.starts_with("<point "), "{rendered}");
    assert!(rendered.contains("name=\"0.0\""), "{rendered}");
    for success in literal_successes {
        assert_eq!(success.code, 0, "{}", success.stderr);
    }
    for refusal in refusals {
        assert_eq!(refusal.code, 4, "{}", refusal.stderr);
        assert!(refusal.stdout.is_empty());
    }
    assert_eq!(capacity.code, 4, "{}", capacity.stderr);
    assert!(
        capacity
            .stderr
            .contains("model integer outside native i64 capacity"),
        "{}",
        capacity.stderr
    );
}

#[test]
fn bare_context_subject_uses_declared_scalar_admission() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-subject-scalars-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    // Reuse the existing complete manual model: no chart is calculated here.
    let mut document = manual_transit_subject();
    document["name"] = serde_json::json!("Manual 1.0");
    document["lng"] = serde_json::json!(1.25);
    document["lat"] = serde_json::json!(-2.5);
    let baseline = transit_document_context(&root, &document);
    let mut strings = document.clone();
    for field in ["lng", "lat", "julian_day"] {
        strings[field] = serde_json::json!(document[field].to_string());
    }
    strings["is_diurnal"] = serde_json::json!("TrUe");
    for house in kerykeion_core::foundation::enums::HouseName::ORDERED {
        let field = house.as_str().to_lowercase();
        for value in ["position", "abs_pos"] {
            strings[&field][value] = serde_json::json!(document[&field][value].to_string());
        }
    }
    let actual = transit_document_context(&root, &strings);
    let mut boolean = document.clone();
    boolean["lng"] = serde_json::json!(true);
    boolean["lat"] = serde_json::json!(false);
    boolean["is_diurnal"] = serde_json::json!(1);
    let mut numeric = document.clone();
    numeric["lng"] = serde_json::json!(1.0);
    numeric["lat"] = serde_json::json!(0.0);
    let boolean_actual = transit_document_context(&root, &boolean);
    let boolean_expected = transit_document_context(&root, &numeric);
    let mut refused = Vec::new();
    for (field, value) in [
        ("lng", serde_json::json!("bad")),
        ("lat", serde_json::Value::Null),
        ("julian_day", serde_json::json!([])),
        ("is_diurnal", serde_json::json!(2)),
    ] {
        let mut input = document.clone();
        input[field] = value;
        refused.push(transit_document_context(&root, &input));
    }
    // The nested literal guard remains separate from plain integer coercion.
    let mut invalid_sign = document;
    invalid_sign["first_house"]["sign_num"] = serde_json::json!("0");
    refused.push(transit_document_context(&root, &invalid_sign));
    std::fs::remove_dir_all(root).unwrap();
    for result in [&baseline, &actual, &boolean_actual, &boolean_expected] {
        assert_eq!(result.code, 0, "{}", result.stderr);
        assert!(result.stderr.is_empty(), "{}", result.stderr);
    }
    assert_eq!(actual.stdout, baseline.stdout);
    assert_eq!(boolean_actual.stdout, boolean_expected.stdout);
    let text: String = serde_json::from_str(&actual.stdout).unwrap();
    assert!(text.starts_with("<chart name=\"Manual 1.0\">"), "{text}");
    for result in refused {
        assert_eq!(result.code, 4, "{}", result.stderr);
        assert!(result.stdout.is_empty());
    }
}

#[test]
fn bare_context_subject_keeps_dated_model_requirements_and_validators() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-subject-validation-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let document = manual_transit_subject();
    let mut accepted = Vec::new();
    // Existing raw-cusp preparation still precedes scalar decoding/validation.
    for group in [
        None,
        Some(serde_json::Value::Null),
        Some(serde_json::json!([])),
    ] {
        let mut input = document.clone();
        input
            .as_object_mut()
            .unwrap()
            .remove("coincident_house_cusps");
        if let Some(group) = group {
            input["coincident_house_cusps"] = group;
        }
        accepted.push(transit_document_context(&root, &input));
    }
    let mut refused = Vec::new();
    for field in [
        "is_diurnal",
        "name",
        "city",
        "lng",
        "iso_formatted_utc_datetime",
    ] {
        let mut input = document.clone();
        input.as_object_mut().unwrap().remove(field);
        refused.push(transit_document_context(&root, &input));
    }
    let mut null_sect = document.clone();
    null_sect["is_diurnal"] = serde_json::Value::Null;
    refused.push(transit_document_context(&root, &null_sect));
    let mut sidereal = document.clone();
    sidereal["zodiac_type"] = serde_json::json!("Sidereal");
    refused.push(transit_document_context(&root, &sidereal));
    let mut group = document.clone();
    group["coincident_house_cusps"] = serde_json::json!([[2, 1]]);
    refused.push(transit_document_context(&root, &group));
    let mut half_definition = document;
    half_definition["custom_ayanamsa_t0"] = serde_json::json!("0.0");
    refused.push(transit_document_context(&root, &half_definition));
    std::fs::remove_dir_all(root).unwrap();
    for result in accepted {
        assert_eq!(result.code, 0, "{}", result.stderr);
        assert!(result.stderr.is_empty(), "{}", result.stderr);
    }
    for result in refused {
        assert_eq!(result.code, 4, "{}", result.stderr);
        assert!(result.stdout.is_empty());
    }
}

#[test]
fn bare_context_moon_overview_admits_declared_nested_scalars_only() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-call-bare-moon-overview-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("overview.json");
    let run = |document: &serde_json::Value| {
        std::fs::write(&file, serde_json::to_vec(document).unwrap()).unwrap();
        kerykeion_cli::run_command_with_store(
            &[
                "call".into(),
                "to_context".into(),
                "--param".into(),
                format!("model={}", file.display()),
                "-f".into(),
                "json".into(),
            ],
            false,
            &root,
        )
    };
    let baseline = serde_json::json!({
        "timestamp":123, "datestamp":"owned label",
        "sun":{
            "sunrise":"2025-01-01T06:00:00+01:00",
            "sunset":"2025-01-01T18:00:00+01:00",
            "solar_noon":"2025-01-01T12:00:00+01:00", "day_length":43200,
            "position":{"altitude":12.5,"azimuth":180.0,"distance":1.25},
            "next_solar_eclipse":{"timestamp":-2,"datestamp":"0.0","type":"owned","visibility_regions":"1.0"}
        },
        "moon":{
            "phase":0.25,"phase_name":"First Quarter","major_phase":"New Moon","stage":"waxing",
            "illumination":"0.0","age_days":-2,"age_days_precise":1.25,"lunar_cycle":"1.0","emoji":"🌒",
            "zodiac":{"sun_sign":"Ari","moon_sign":"Tau"},
            "moonrise":"owned moonrise","moonrise_timestamp":-3,
            "moonset":"owned moonset","moonset_timestamp":4,
            "next_lunar_eclipse":{"timestamp":5,"datestamp":"0.0","type":"owned","visibility_regions":"1.0"},
            "detailed":{
                "position":{"altitude":2.5,"azimuth":90.0,"distance":3.5,"parallactic_angle":4.5,"phase_angle":5.5},
                "visibility":{"visible_hours":6.5,"best_viewing_time":"0.0","visibility_rating":"1.0","illumination":"2.0",
                    "viewing_conditions":{"phase_quality":"3.0","recommended_equipment":{"filters":"4.0","telescope":"5.0","best_magnification":"6.0"}}},
                "upcoming_phases":{"new_moon":{"last":{"timestamp":6,"datestamp":"7.0","days_ago":8,"days_ahead":9,"name":"10.0","description":"11.0"}}},
                "illumination_details":{"percentage":12.5,"visible_fraction":0.25,"phase_angle":90.0}
            },
            "events":{"moonrise_visible":true,"moonset_visible":false,
                "optimal_viewing_period":{"start_time":"0.0","end_time":"1.0","duration_hours":2.5,"viewing_quality":"2.0","recommendations":["3.0","4.0"]}}
        },
        "location":{"latitude":"0.0","longitude":"1.0","precision":12,"using_default_location":false,"note":"2.0"}
    });
    let result = run(&baseline);
    assert_eq!(result.code, 0, "{}", result.stderr);
    let expected: String = serde_json::from_str(&result.stdout).unwrap();
    assert!(
        expected.starts_with("<moon_phase_overview timestamp=\"123\" datestamp=\"owned label\">"),
        "{expected}"
    );
    assert!(expected.contains("owned moonrise"), "{expected}");
    let mut strings = baseline.clone();
    // Only declared numeric slots change spelling. Text-valued numeric labels
    // and the ISO/time-duration primitives remain the same owned inputs.
    for field in [
        "/timestamp",
        "/sun/position/altitude",
        "/sun/position/azimuth",
        "/sun/position/distance",
        "/sun/next_solar_eclipse/timestamp",
        "/moon/phase",
        "/moon/age_days",
        "/moon/age_days_precise",
        "/moon/moonrise_timestamp",
        "/moon/moonset_timestamp",
        "/moon/next_lunar_eclipse/timestamp",
        "/moon/detailed/position/altitude",
        "/moon/detailed/position/azimuth",
        "/moon/detailed/position/distance",
        "/moon/detailed/position/parallactic_angle",
        "/moon/detailed/position/phase_angle",
        "/moon/detailed/visibility/visible_hours",
        "/moon/detailed/upcoming_phases/new_moon/last/timestamp",
        "/moon/detailed/upcoming_phases/new_moon/last/days_ago",
        "/moon/detailed/upcoming_phases/new_moon/last/days_ahead",
        "/moon/detailed/illumination_details/percentage",
        "/moon/detailed/illumination_details/visible_fraction",
        "/moon/detailed/illumination_details/phase_angle",
        "/moon/events/optimal_viewing_period/duration_hours",
        "/location/precision",
    ] {
        let value = strings.pointer_mut(field).unwrap();
        *value = serde_json::Value::String(value.to_string());
    }
    for (field, value) in [
        ("/moon/events/moonrise_visible", "YES"),
        ("/moon/events/moonset_visible", "off"),
        ("/location/using_default_location", "0"),
    ] {
        *strings.pointer_mut(field).unwrap() = serde_json::json!(value);
    }
    let result = run(&strings);
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert_eq!(
        serde_json::from_str::<String>(&result.stdout).unwrap(),
        expected
    );

    // Source precision is plain int, independent of the factory's small setting.
    let mut wide = baseline.clone();
    wide["location"]["precision"] = serde_json::json!(2147483648_i64);
    let result = run(&wide);
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert!(
        serde_json::from_str::<String>(&result.stdout)
            .unwrap()
            .contains("precision=\"2147483648\"")
    );
    let minimal = serde_json::json!({"timestamp":0,"datestamp":"","moon":{}});
    let result = run(&minimal);
    assert_eq!(result.code, 0, "{}", result.stderr);
    let mut nulls = minimal.clone();
    nulls["sun"] = serde_json::Value::Null;
    nulls["location"] = serde_json::Value::Null;
    nulls["moon"]["phase"] = serde_json::Value::Null;
    nulls["moon"]["events"] = serde_json::Value::Null;
    let null_result = run(&nulls);
    assert_eq!(null_result.code, 0, "{}", null_result.stderr);
    assert_eq!(result.stdout, null_result.stdout);
    let epochs = serde_json::json!({
        "timestamp":0, "datestamp":"owned", "moon":{},
        "sun":{"sunrise":0,"sunset":1735689600000_i64,"solar_noon":"0.25"}
    });
    let result = run(&epochs);
    assert_eq!(result.code, 0, "{}", result.stderr);
    let text: String = serde_json::from_str(&result.stdout).unwrap();
    for fragment in [
        "<sunrise>1970-01-01T00:00:00+00:00</sunrise>",
        "<sunset>2025-01-01T00:00:00+00:00</sunset>",
        "<solar_noon>1970-01-01T00:00:00.250000+00:00</solar_noon>",
    ] {
        assert!(text.contains(fragment), "{text}");
    }
    // CLI model files use JSON validation, whose duration scalar rejects bool.
    // Python construction still admits zero/one-second booleans in the existing
    // typed duration controls. Preserve both raw inputs and numeric continuations.
    for (boolean, seconds) in [(true, 1), (false, 0)] {
        let mut boolean_duration = baseline.clone();
        boolean_duration["sun"]["day_length"] = serde_json::json!(boolean);
        let boolean_result = run(&boolean_duration);
        assert_eq!(boolean_result.code, 4, "{}", boolean_result.stderr);
        assert!(boolean_result.stdout.is_empty());
        assert!(
            boolean_result.stderr.contains("matches none of"),
            "{}",
            boolean_result.stderr
        );
        let mut numeric_duration = baseline.clone();
        numeric_duration["sun"]["day_length"] = serde_json::json!(seconds);
        let numeric_result = run(&numeric_duration);
        assert_eq!(numeric_result.code, 0, "{}", numeric_result.stderr);
        assert!(
            numeric_result.stderr.is_empty(),
            "{}",
            numeric_result.stderr
        );
        assert_ne!(boolean_result.stdout, numeric_result.stdout);
    }
    for (field, value) in [
        ("/timestamp", serde_json::Value::Null),
        ("/datestamp", serde_json::json!(1)),
        ("/moon", serde_json::Value::Null),
        ("/moon/age_days", serde_json::json!(1.5)),
        ("/moon/phase_name", serde_json::json!("not a phase")),
        ("/moon/zodiac/sun_sign", serde_json::json!("unknown")),
        (
            "/moon/events/moonrise_visible",
            serde_json::json!("not-bool"),
        ),
        (
            "/moon/events/optimal_viewing_period/recommendations",
            serde_json::json!([1]),
        ),
        ("/location/latitude", serde_json::json!(1)),
        ("/location/precision", serde_json::json!(1.5)),
        ("/sun/sunrise", serde_json::json!("2025-01-01T06:00:00")),
        ("/sun/day_length", serde_json::json!({"x": 1})),
    ] {
        let mut invalid = baseline.clone();
        *invalid.pointer_mut(field).unwrap() = value;
        let result = run(&invalid);
        assert_eq!(result.code, 4, "{field}: {}", result.stderr);
        assert!(result.stdout.is_empty(), "{field}");
    }
    for field in ["timestamp", "datestamp", "moon"] {
        let mut invalid = minimal.clone();
        invalid.as_object_mut().unwrap().remove(field);
        assert_eq!(run(&invalid).code, 4, "{field}");
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn bare_context_subject_keeps_wide_calendar_metadata_without_normalizing() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-context-subject-calendar-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    // The pinned five Subject calendar declarations are required plain int;
    // ISO strings and calculating-service inputs are separate contracts.
    let baseline = manual_transit_subject();
    let baseline_result = transit_document_context(&root, &baseline);
    let fields = ["year", "month", "day", "hour", "minute"];
    let mut wide = baseline.clone();
    for (field, value) in fields.into_iter().zip([2147483648_i64, -1, 256, -129, 256]) {
        wide[field] = serde_json::json!(value);
    }
    let actual = transit_document_context(&root, &wide);
    let mut strings = wide.clone();
    for field in fields {
        strings[field] = serde_json::json!(wide[field].to_string());
    }
    let coerced = transit_document_context(&root, &strings);
    let mut refused = Vec::new();
    for field in fields {
        let mut missing = baseline.clone();
        missing.as_object_mut().unwrap().remove(field);
        refused.push(transit_document_context(&root, &missing));
        let mut null = baseline.clone();
        null[field] = serde_json::Value::Null;
        refused.push(transit_document_context(&root, &null));
    }
    let mut missing_city = wide.clone();
    missing_city.as_object_mut().unwrap().remove("city");
    refused.push(transit_document_context(&root, &missing_city));
    std::fs::remove_dir_all(root).unwrap();
    for result in [&baseline_result, &actual, &coerced] {
        assert_eq!(result.code, 0, "{}", result.stderr);
        assert!(result.stderr.is_empty(), "{}", result.stderr);
    }
    let original: String = serde_json::from_str(&baseline_result.stdout).unwrap();
    let expected_date = "date=\"2000-01-01 00:00\"";
    assert!(original.contains(expected_date), "{original}");
    let expected = original.replace(expected_date, "date=\"2147483648--1-256 -129:256\"");
    assert_eq!(
        serde_json::from_str::<String>(&actual.stdout).unwrap(),
        expected
    );
    assert_eq!(coerced.stdout, actual.stdout);
    for result in refused {
        assert_eq!(result.code, 4, "{}", result.stderr);
        assert!(result.stdout.is_empty());
    }
}

#[test]
fn bare_subject_groups_admit_declared_integer_scalars() {
    let mut document = context_chart_subject("Owned groups");
    let expected = vec![vec![1_u8, 2]];
    for groups in [
        serde_json::json!([[1, 2]]),
        serde_json::json!([["1", "2"]]),
        serde_json::json!([[1.0, 2.0]]),
        serde_json::json!([[true, 2]]),
    ] {
        document["coincident_house_cusps"] = groups;
        let original = document.clone();
        let dated = kerykeion_core::subjects::subject::dated_subject_from_model_document(&document)
            .unwrap();
        assert_eq!(dated.coincident_house_cusps, expected);
        let base: Box<kerykeion_core::foundation::models::BaseSubject> =
            kerykeion_core::foundation::model_validation::document::numeric_fields(&document)
                .unwrap();
        assert_eq!(base.coincident_house_cusps, expected);
        for encoded in [
            serde_json::to_value(&dated).unwrap(),
            serde_json::to_value(&base).unwrap(),
        ] {
            assert_eq!(
                encoded["coincident_house_cusps"],
                serde_json::json!([[1, 2]])
            );
            assert!(encoded["coincident_house_cusps"][0][0].is_u64());
        }
        assert_eq!(document, original);
    }
}

#[test]
fn bare_subject_groups_keep_derivation_required_fields_and_policy_order() {
    let mut baseline = context_chart_subject("Owned groups");
    baseline["coincident_house_cusps"] = serde_json::json!([]);
    let empty =
        kerykeion_core::subjects::subject::dated_subject_from_model_document(&baseline).unwrap();
    assert!(empty.coincident_house_cusps.is_empty());
    let mut missing = baseline.clone();
    missing
        .as_object_mut()
        .unwrap()
        .remove("coincident_house_cusps");
    let mut null = baseline.clone();
    null["coincident_house_cusps"] = serde_json::Value::Null;
    for document in [missing, null] {
        let model = kerykeion_core::subjects::subject::dated_subject_from_model_document(&document)
            .unwrap();
        assert_eq!(
            model.coincident_house_cusps,
            vec![(1_u8..=12).collect::<Vec<_>>()]
        );
    }
    for (groups, message) in [
        (
            serde_json::json!([[1]]),
            "a group of coincident cusps names at least two houses, not [1]",
        ),
        (
            serde_json::json!([[13, 1]]),
            "a group of coincident cusps is listed ascending, not [13, 1]",
        ),
        (
            serde_json::json!([[-1, 1]]),
            "house -1 does not exist: houses are numbered 1 to 12",
        ),
        (
            serde_json::json!([[1, 13]]),
            "house 13 does not exist: houses are numbered 1 to 12",
        ),
        (
            serde_json::json!([[1, 1]]),
            "house 1 cannot be in two groups of coincident cusps",
        ),
        (
            serde_json::json!([[1, 2], [2, 3]]),
            "house 2 cannot be in two groups of coincident cusps",
        ),
    ] {
        let mut invalid = baseline.clone();
        invalid["coincident_house_cusps"] = groups;
        let error = kerykeion_core::subjects::subject::dated_subject_from_model_document(&invalid)
            .unwrap_err();
        assert!(error.to_string().contains(message), "{error}");
    }
    for groups in [
        serde_json::json!([null]),
        serde_json::json!([[1, null]]),
        serde_json::json!([[1, 2.5]]),
        serde_json::json!([[1, "not-an-integer"]]),
    ] {
        let mut invalid = baseline.clone();
        invalid["coincident_house_cusps"] = groups;
        assert!(
            kerykeion_core::subjects::subject::dated_subject_from_model_document(&invalid).is_err()
        );
    }
    for field in ["name", "is_diurnal"] {
        let mut missing = baseline.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(
            kerykeion_core::subjects::subject::dated_subject_from_model_document(&missing).is_err()
        );
        let mut null = baseline.clone();
        null[field] = serde_json::Value::Null;
        assert!(
            kerykeion_core::subjects::subject::dated_subject_from_model_document(&null).is_err()
        );
    }
}

#[test]
fn bare_context_subject_groups_use_the_shared_integer_admission() {
    let root = std::env::temp_dir().join(format!(
        "kerykeion-call-bare-subject-groups-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let mut document = context_chart_subject("Owned groups");
    document["coincident_house_cusps"] = serde_json::json!([[1, 2]]);
    let baseline = transit_document_context(&root, &document);
    assert_eq!(baseline.code, 0, "{}", baseline.stderr);
    assert!(baseline.stderr.is_empty(), "{}", baseline.stderr);
    for groups in [
        serde_json::json!([["1", "2"]]),
        serde_json::json!([[1.0, 2.0]]),
        serde_json::json!([[true, 2]]),
    ] {
        document["coincident_house_cusps"] = groups;
        let result = transit_document_context(&root, &document);
        assert_eq!(result.code, 0, "{}", result.stderr);
        assert!(result.stderr.is_empty(), "{}", result.stderr);
        assert_eq!(result.stdout, baseline.stdout);
    }
    for groups in [
        serde_json::json!([[2, 1]]),
        serde_json::json!([[1, 1]]),
        serde_json::json!([[1, 13]]),
        serde_json::json!([[1, null]]),
    ] {
        document["coincident_house_cusps"] = groups;
        let result = transit_document_context(&root, &document);
        assert_eq!(result.code, 4, "{}", result.stderr);
        assert!(result.stdout.is_empty());
    }
    std::fs::remove_dir_all(root).unwrap();
}

/// Nested percentages are supplied metadata, not newly allocated percentages.
fn check_bare_chart_nested_distribution_integers(dual: bool) {
    const WIDE: &str = "1000000000";
    let root = std::env::temp_dir().join(format!(
        "kerykeion-nested-distribution-{}-{}",
        std::process::id(),
        if dual { "dual" } else { "single" },
    ));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("chart.json");
    let run = |raw: &str| {
        std::fs::write(&file, raw).unwrap();
        kerykeion_cli::run_command_with_store(
            &[
                "call".into(),
                "to_context".into(),
                "--param".into(),
                format!("model={}", file.display()),
                "-f".into(),
                "json".into(),
            ],
            false,
            &root,
        )
    };
    let mut document = context_chart_document(dual);
    let subjects: &[&str] = if dual {
        &["first_subject", "second_subject"]
    } else {
        &["subject"]
    };
    for slot in subjects {
        document[*slot]["coincident_house_cusps"] = serde_json::json!([]);
    }
    let baseline = run(&document.to_string());
    assert_eq!(baseline.code, 0, "{}", baseline.stderr);
    assert_eq!(baseline.stderr, "");
    let baseline: String = serde_json::from_str(&baseline.stdout).unwrap();
    let element = "<element_distribution fire=\"100%\" earth=\"0%\" air=\"0%\" water=\"0%\" />";
    let quality = "<quality_distribution cardinal=\"100%\" fixed=\"0%\" mutable=\"0%\" />";
    assert_eq!(baseline.matches(element).count(), 1);
    assert_eq!(baseline.matches(quality).count(), 1);
    assert!(baseline.find(element).unwrap() < baseline.find(quality).unwrap());
    let mut successes = Vec::new();
    for (section, field, attribute, leaf) in [
        ("element_distribution", "fire_percentage", "fire", element),
        ("element_distribution", "earth_percentage", "earth", element),
        ("element_distribution", "air_percentage", "air", element),
        ("element_distribution", "water_percentage", "water", element),
        (
            "quality_distribution",
            "cardinal_percentage",
            "cardinal",
            quality,
        ),
        ("quality_distribution", "fixed_percentage", "fixed", quality),
        (
            "quality_distribution",
            "mutable_percentage",
            "mutable",
            quality,
        ),
    ] {
        let mut outside = document.clone();
        outside[section][field] = serde_json::json!("1000000000000000000000000000000");
        let refused = run(&outside.to_string());
        assert_eq!(refused.code, 4, "{}", refused.stderr);
        assert!(refused.stdout.is_empty());
        assert!(refused.stderr.contains("i64 capacity"));
        let previous = document[section][field].as_i64().unwrap();
        let expected_leaf = leaf.replace(
            &format!("{attribute}=\"{previous}%\""),
            &format!("{attribute}=\"{WIDE}%\""),
        );
        let expected = baseline.replace(leaf, &expected_leaf);
        let mut supplied = document.clone();
        supplied[section][field] = serde_json::json!(WIDE);
        let text = supplied.to_string();
        for raw in [text.clone(), text.replace(&format!("\"{WIDE}\""), WIDE)] {
            successes.push((section, field, expected.clone(), run(&raw)));
        }
    }
    let mut invalid = document.clone();
    invalid["element_distribution"]["water_percentage"] = serde_json::json!(WIDE);
    for (section, field, value) in [
        (
            "element_distribution",
            "fire_percentage",
            serde_json::json!("bad"),
        ),
        (
            "element_distribution",
            "earth_percentage",
            serde_json::json!(1.5),
        ),
        (
            "element_distribution",
            "air_percentage",
            serde_json::Value::Null,
        ),
        (
            "quality_distribution",
            "cardinal_percentage",
            serde_json::json!("bad"),
        ),
        (
            "quality_distribution",
            "fixed_percentage",
            serde_json::json!(1.5),
        ),
        (
            "quality_distribution",
            "mutable_percentage",
            serde_json::Value::Null,
        ),
    ] {
        invalid[section][field] = value;
    }
    let text = invalid.to_string();
    let failures: Vec<_> = [text.clone(), text.replace(&format!("\"{WIDE}\""), WIDE)]
        .iter()
        .map(|raw| run(raw))
        .collect();
    std::fs::remove_dir_all(root).unwrap();
    for (section, field, expected, outcome) in successes {
        assert_eq!(outcome.code, 0, "{section}.{field}: {}", outcome.stderr);
        assert_eq!(outcome.stderr, "");
        let actual: String = serde_json::from_str(&outcome.stdout).unwrap();
        assert_eq!(actual, expected, "{section}.{field}");
    }
    for outcome in failures {
        assert_eq!(outcome.code, 4, "{}", outcome.stderr);
        assert!(outcome.stdout.is_empty());
        assert!(
            outcome.stderr.contains("matches none of"),
            "{}",
            outcome.stderr
        );
    }
}

#[test]
fn bare_single_chart_nested_distribution_integers_keep_signed_metadata() {
    check_bare_chart_nested_distribution_integers(false);
}

#[test]
fn bare_dual_chart_nested_distribution_integers_keep_signed_metadata() {
    check_bare_chart_nested_distribution_integers(true);
}
