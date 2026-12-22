//! Callable analysis strategies and stored-subject technique mirrors.

use super::*;

/// Explicit nulls mean omission; even a false boolean selects a legacy option.
#[test]
fn relationship_call_distinguishes_null_from_explicit_legacy_options() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    write_recipe(&store, "bob", &rome_recipe());
    let call = "call RelationshipScoreFactory.get_relationship_score -s ada -S bob -f json";
    for version in ["v1", "v2"] {
        let command = format!("{call} --param score_version={version}");
        let omitted = run_store(&command, &store);
        assert_eq!(omitted.code, EXIT_OK, "{}", omitted.stderr);
        for option in [
            "use_only_major_aspects=null",
            "use_only_major_aspects=None",
            "axis_orb_limit=null",
        ] {
            let explicit = run_store(&format!("{command} --param {option}"), &store);
            assert_eq!(
                explicit.code, EXIT_OK,
                "{version} {option}: {}",
                explicit.stderr
            );
            assert_eq!(explicit.stdout, omitted.stdout, "{version} {option}");
        }
    }
    for option in [
        "use_only_major_aspects=true",
        "use_only_major_aspects=false",
        "axis_orb_limit=0",
    ] {
        let rejected = run_store(&format!("{call} --param {option}"), &store);
        assert_eq!(rejected.code, EXIT_INVALID_INPUT, "{option}");
        assert!(rejected.stderr.contains("V2 uses a fixed profile"));
    }
}

/// Both command paths and nested synastry output use the selected scoring version.
#[test]
fn relationship_v2_default_v1_selection_and_nested_data_agree() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let mut second = rome_recipe();
    second["name"] = serde_json::json!("Second");
    second["date"] = serde_json::json!("1992-08-20");
    write_recipe(&store, "bob", &second);
    for version in ["v1", "v2"] {
        let called = run_store(
            &format!(
                "call RelationshipScoreFactory.get_relationship_score -s ada -S bob --param score_version={version} -f json"
            ),
            &store,
        );
        let direct = run_store(
            &format!("relationship-score -s ada -S bob --score-version {version} -f json"),
            &store,
        );
        assert_eq!(called.code, EXIT_OK, "{}", called.stderr);
        assert_eq!(direct.code, EXIT_OK, "{}", direct.stderr);
        assert_eq!(called.stdout, direct.stdout);
        let score: serde_json::Value = serde_json::from_str(&direct.stdout).unwrap();
        assert_eq!(score.get("metadata").is_some(), version == "v2");
        let chart = run_store(
            &format!(
                "call ChartDataFactory.create_synastry_chart_data -s ada -S bob --param score_version={version} -f json"
            ),
            &store,
        );
        assert_eq!(chart.code, EXIT_OK, "{}", chart.stderr);
        let direct_chart = run_store(
            &format!("synastry -s ada -S bob --score-version {version} -f json"),
            &store,
        );
        assert_eq!(direct_chart.code, EXIT_OK, "{}", direct_chart.stderr);
        assert_eq!(
            chart.stdout, direct_chart.stdout,
            "same synastry convenience options"
        );
        let chart: serde_json::Value = serde_json::from_str(&chart.stdout).unwrap();
        assert!(chart["house_comparison"].is_object());
        assert_eq!(chart["relationship_score"], score);
    }
    let default = run_store("relationship-score -s ada -S bob -f json", &store);
    let explicit = run_store(
        "relationship-score -s ada -S bob --score-version v2 -f json",
        &store,
    );
    assert_eq!(default.stdout, explicit.stdout);
    for options in [
        "--all-aspects",
        "--axis-orb-limit 1.5",
        "--score-version v3",
    ] {
        assert_ne!(
            run_store(
                &format!("relationship-score -s ada -S bob {options} -f json"),
                &store
            )
            .code,
            EXIT_OK
        );
    }
    let default_chart = run_store("synastry -s ada -S bob -f json", &store);
    let v2_chart = run_store("synastry -s ada -S bob --score-version=v2 -f json", &store);
    assert_eq!(default_chart.code, EXIT_OK, "{}", default_chart.stderr);
    assert_eq!(v2_chart.code, EXIT_OK, "{}", v2_chart.stderr);
    assert_eq!(default_chart.stdout, v2_chart.stdout);
    // Reject an invalid profile before attempting to resolve missing subjects.
    let invalid = run_store("synastry --score-version v3", &store);
    assert_eq!(invalid.code, EXIT_INVALID_INPUT);
    assert!(
        invalid
            .stderr
            .contains("Unknown relationship score version"),
        "{}",
        invalid.stderr
    );
    for command in ["relationship-score", "synastry"] {
        let help = run_store(&format!("{command} --help"), &store);
        assert_eq!(help.code, EXIT_OK);
        assert!(help.stdout.contains("--score-version"));
    }
    let wrong_command = run_store("composite --score-version v1", &store);
    assert_eq!(wrong_command.code, EXIT_USAGE);
    std::fs::remove_dir_all(&store).unwrap();
}

#[test]
fn call_invokes_wired_targets_over_the_store() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store(
        "call ProfectionsFactory.from_subject -s ada --param target_date=2025-06-01",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "invoke: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Annual Profections"),
        "{}",
        outcome.stdout
    );
    // The `-f json` payload matches `technique profections` exactly
    // (same factory, same library defaults).
    let called = run_store(
        "call ProfectionsFactory.from_subject -s ada --param target_date=2025-06-01 -f json",
        &store,
    );
    let direct = run_store(
        "technique profections -s ada --target-date 2025-06-01 -f json",
        &store,
    );
    assert_eq!(called.code, EXIT_OK, "call: {}", called.stderr);
    assert_eq!(direct.code, EXIT_OK, "technique: {}", direct.stderr);
    assert_eq!(called.stdout, direct.stdout, "same payload");
    let outcome = run_store("call DominantsFactory.available_methods -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "methods: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"modern\""), "{}", outcome.stdout);
    let outcome = run_store(
        "call DominantsFactory.from_subject -s ada --param strategy=elemental -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "dominants: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"elemental\""),
        "{}",
        outcome.stdout
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_aspects_sextet_matches_analysis_byte_for_byte() {
    // The aspects sextet runs the same engines as `analysis aspects`
    // over the read-only store: longitudinal targets emit the pretty
    // model JSON, declination targets the `# AspectModel` text, and the
    // deprecated aliases delegate bit-identically to their canonical
    // twins.
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    write_recipe(
        &store,
        "bob",
        &serde_json::json!({
            "name": "Bob",
            "date": "1988-08-22",
            "time": "14:30",
            "lat": 45.5,
            "lng": 9.2,
            "tz_str": "Europe/Rome",
        }),
    );
    for (call_line, direct_line) in [
        (
            "call AspectsFactory.single_chart_aspects -s ada -f json",
            "aspects -s ada -f json",
        ),
        (
            "call AspectsFactory.natal_aspects -s ada -f json",
            "aspects -s ada -f json",
        ),
        (
            "call AspectsFactory.dual_chart_aspects -s ada -S bob -f json",
            "aspects -s ada -S bob -f json",
        ),
        (
            "call AspectsFactory.synastry_aspects -s ada -S bob -f json",
            "aspects -s ada -S bob -f json",
        ),
        (
            "call AspectsFactory.single_chart_aspects -s ada --param active_points=Sun,Moon -f json",
            "aspects -s ada --planets Sun,Moon -f json",
        ),
        (
            "call AspectsFactory.dual_chart_aspects -s ada -S bob --param axis_orb_limit=8 -f json",
            "aspects -s ada -S bob --axis-orb-limit 8 -f json",
        ),
        (
            "call AspectsFactory.single_chart_declination_aspects -s ada -f json",
            "aspects -s ada --declinations -f json",
        ),
        (
            "call AspectsFactory.dual_chart_declination_aspects -s ada -S bob -f json",
            "aspects -s ada -S bob --declinations -f json",
        ),
        (
            "call AspectsFactory.single_chart_declination_aspects -s ada --param orb=0.5 -f json",
            "aspects -s ada --declinations --orb 0.5 -f json",
        ),
    ] {
        let called = run_store(call_line, &store);
        let direct = run_store(direct_line, &store);
        assert_eq!(called.code, EXIT_OK, "{call_line}: {}", called.stderr);
        assert_eq!(direct.code, EXIT_OK, "{direct_line}: {}", direct.stderr);
        assert_eq!(called.stdout, direct.stdout, "same payload");
    }
    // The deprecated aliases delegate bit-identically to the canonical
    // targets on matched params.
    for (alias_line, canonical_line) in [
        (
            "call AspectsFactory.natal_aspects -s ada -f json",
            "call AspectsFactory.single_chart_aspects -s ada -f json",
        ),
        (
            "call AspectsFactory.synastry_aspects -s ada -S bob -f json",
            "call AspectsFactory.dual_chart_aspects -s ada -S bob -f json",
        ),
    ] {
        let alias = run_store(alias_line, &store);
        let canonical = run_store(canonical_line, &store);
        assert_eq!(alias.code, EXIT_OK, "{alias_line}: {}", alias.stderr);
        assert_eq!(
            canonical.code, EXIT_OK,
            "{canonical_line}: {}",
            canonical.stderr
        );
        assert_eq!(alias.stdout, canonical.stdout, "alias delegates");
    }
    // Text roles mirror the direct command; xml names the pinned model
    // refusal and svg the chart-model refusal.
    let outcome = run_store(
        "call AspectsFactory.single_chart_aspects -s ada -f text",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "text: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"subject\""), "{}", outcome.stdout);
    let outcome = run_store(
        "call AspectsFactory.single_chart_aspects -s ada -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "xml refuses");
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: SingleChartAspectsModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call AspectsFactory.dual_chart_aspects -s ada -S bob -f svg",
        &store,
    );
    assert_eq!(outcome.code, 5, "svg refuses: {}", outcome.stderr);
    let outcome = run_store(
        "call AspectsFactory.single_chart_declination_aspects -s ada -f text",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "decl text: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("# AspectModel"),
        "{}",
        outcome.stdout
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_aspects_refusals_keep_exit_roles() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    write_recipe(
        &store,
        "bob",
        &serde_json::json!({
            "name": "Bob",
            "date": "1988-08-22",
            "time": "14:30",
            "lat": 45.5,
            "lng": 9.2,
            "tz_str": "Europe/Rome",
        }),
    );
    // Missing profiles name their flag and slot (exit 4, like the
    // pin's missing-argument arm).
    let outcome = run_store("call AspectsFactory.single_chart_aspects -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("AspectsFactory.single_chart_aspects() missing 1 required positional argument: 'subject'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call AspectsFactory.dual_chart_aspects -s ada -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains(
            "AspectsFactory.dual_chart_aspects() missing 1 required positional argument: 'second_subject'"
        ),
        "{}",
        outcome.stderr
    );
    // Unknown params name the merged known set; a `--param subject`
    // document binds the slot exactly like the `-s` profile.
    let outcome = run_store(
        "call AspectsFactory.single_chart_aspects -s ada --param orb=2.0 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
            outcome.stderr.contains(
                "(known: active_aspects, active_points, axis_orb_limit, point_orb_adjustment_strategy, point_orb_adjustments, subject)"
            ),
            "{}",
            outcome.stderr
        );
    let doc = store.join("subject-doc.json");
    std::fs::write(&doc, r#"{"name": "Doc"}"#).expect("doc fixture");
    let outcome = run_store(
        &format!(
            "call AspectsFactory.single_chart_aspects --param subject={} -f json",
            doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains(&format!(
            "{} matches none of ['AstrologicalSubjectModel', 'CompositeSubjectModel', 'PlanetReturnModel']",
            kerykeion_core::foundation::utilities::python_repr_str(&doc.to_string_lossy())
        )),
        "{}",
        outcome.stderr
    );
    // A subject model document binds the slot exactly like the `-s`
    // profile (the pin's file-backed model coercion); `-s` wins when
    // both are given (the pin's `_bind_subjects` overwrite).
    let docs = store.join("docs");
    std::fs::create_dir_all(&docs).expect("docs dir is creatable");
    let ada_doc = docs.join("ada.json");
    let outcome = run_store(
        &format!(
            "call AstrologicalSubjectFactory.from_birth_data --param name=Ada --param year=1990 --param month=7 --param day=15 --param hour=10 --param minute=30 --param lat=41.9 --param lng=12.5 --param tz_str=Europe/Rome --param online=false -f json -o {}",
            ada_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "ada doc: {}", outcome.stderr);
    let outcome = run_store(
        &format!(
            "call AspectsFactory.single_chart_aspects --param subject={} -f json",
            ada_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "doc slot: {}", outcome.stderr);
    let from_doc = outcome.stdout.clone();
    let outcome = run_store(
        "call AspectsFactory.single_chart_aspects -s ada -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "profile slot: {}", outcome.stderr);
    assert_eq!(from_doc, outcome.stdout, "document slot matches -s");
    let outcome = run_store(
        "call AspectsFactory.single_chart_aspects -s bob -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "bob profile: {}", outcome.stderr);
    let from_profile = outcome.stdout.clone();
    let outcome = run_store(
        &format!(
            "call AspectsFactory.single_chart_aspects -s bob --param subject={} -f json",
            ada_doc.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "profile wins: {}", outcome.stderr);
    assert_eq!(from_profile, outcome.stdout, "-s wins over the document");
    // A negative declination orb and a non-positive axis limit keep the
    // pinned texts; a bad strategy names the four valid spellings.
    let outcome = run_store(
        "call AspectsFactory.single_chart_declination_aspects -s ada --param orb=-1 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("orb must be a finite non-negative number"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call AspectsFactory.single_chart_aspects -s ada --param axis_orb_limit=0 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("--axis-orb-limit must be a positive number."),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call AspectsFactory.dual_chart_aspects -s ada -S bob --param point_orb_adjustment_strategy=bogus -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
            outcome.stderr.contains(
                "'bogus' is not a valid choice; choose from ['max_explicit', 'min_explicit', 'sum', 'none']"
            ),
            "{}",
            outcome.stderr
        );
    for (method, required) in [
        (
            "single_chart_aspects",
            "1 required positional argument: 'subject'",
        ),
        ("natal_aspects", "1 required positional argument: 'subject'"),
        (
            "dual_chart_aspects",
            "2 required positional arguments: 'first_subject' and 'second_subject'",
        ),
        (
            "synastry_aspects",
            "2 required positional arguments: 'first_subject' and 'second_subject'",
        ),
        (
            "single_chart_declination_aspects",
            "1 required positional argument: 'subject'",
        ),
        (
            "dual_chart_declination_aspects",
            "2 required positional arguments: 'first_subject' and 'second_subject'",
        ),
    ] {
        let target = format!("AspectsFactory.{method}");
        let missing = run_store(&format!("--traceback call {target} -f wat"), &store);
        assert_eq!(missing.code, EXIT_INVALID_INPUT);
        assert_eq!(
            missing.stderr,
            format!("TypeError: {target}() missing {required}\n")
        );
        assert!(missing.stdout.is_empty());
    }
    let first = run_store(
        "call AspectsFactory.dual_chart_aspects -s missing-first-aspect -S missing-second-aspect -f wat",
        &store,
    );
    assert!(first.stderr.contains("missing-first-aspect"));
    assert!(!first.stderr.contains("missing-second-aspect"));
    let second = run_store(
        "call AspectsFactory.dual_chart_aspects -S missing-second-aspect --param axis_orb_limit=0 -f wat",
        &store,
    );
    assert!(second.stderr.contains("missing-second-aspect"));
    assert!(!second.stderr.contains("required positional"));
    assert!(second.stdout.is_empty());
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_invokes_technique_mirrors_over_the_store() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    // Each mirror matches its `technique` command byte-for-byte with
    // matched params (same factory, same library defaults).
    for (call_line, direct_line) in [
        (
            "call MidpointFactory.compute -s ada -f json",
            "technique midpoints -s ada -f json",
        ),
        (
            "call PrimaryDirectionsFactory.compute -s ada -f json",
            "technique directions -s ada -f json",
        ),
        (
            "call AstroCartographyFactory.compute -s ada -f json",
            "technique acg -s ada -f json",
        ),
        (
            "call PlanetaryNodesFactory.from_subject -s ada -f json",
            "technique nodes -s ada -f json",
        ),
        (
            "call FixedStarDiscoveryFactory.find_prominent_stars -s ada -f json",
            "technique fixed-stars -s ada -f json",
        ),
    ] {
        let called = run_store(call_line, &store);
        let direct = run_store(direct_line, &store);
        assert_eq!(called.code, EXIT_OK, "{call_line}: {}", called.stderr);
        assert_eq!(direct.code, EXIT_OK, "{direct_line}: {}", direct.stderr);
        assert_eq!(called.stdout, direct.stdout, "same payload");
    }
    let called = run_store(
        "call SolarArcFactory.compute -s ada --param target_year=2020 -f json",
        &store,
    );
    let direct = run_store(
        "technique solar-arc -s ada --target-year 2020 -f json",
        &store,
    );
    assert_eq!(called.code, EXIT_OK, "call: {}", called.stderr);
    assert_eq!(direct.code, EXIT_OK, "technique: {}", direct.stderr);
    assert_eq!(called.stdout, direct.stdout, "same payload");
    let called = run_store(
        "call RelocatedChartFactory.relocate -s ada --param new_lat=40.7 --param new_lng=-74.0 -f json",
        &store,
    );
    let direct = run_store(
        "technique relocate -s ada --new-lat 40.7 --new-lng -74.0 -f json",
        &store,
    );
    assert_eq!(called.code, EXIT_OK, "call: {}", called.stderr);
    assert_eq!(direct.code, EXIT_OK, "technique: {}", direct.stderr);
    assert_eq!(called.stdout, direct.stdout, "same payload");
    // Explicit params travel: a narrowed midpoint orb matches too.
    let called = run_store(
        "call MidpointFactory.compute -s ada --param aspect_orb=0.5 -f json",
        &store,
    );
    let direct = run_store("technique midpoints -s ada --orb 0.5 -f json", &store);
    assert_eq!(called.code, EXIT_OK, "call: {}", called.stderr);
    assert_eq!(direct.code, EXIT_OK, "technique: {}", direct.stderr);
    assert_eq!(called.stdout, direct.stdout, "same payload");
    // The non-mirrored shapes run: speculum, active points, the
    // julian-day nodes search and the directed subject.
    for (line, marker) in [
        (
            "call PrimaryDirectionsFactory.compute_speculum -s ada -f json",
            "\"Sun\"",
        ),
        (
            "call MidpointFactory.compute_active_midpoint_points -s ada --param pair_names=Sun_Moon -f json",
            "\"Sun_Moon_Midpoint\"",
        ),
        (
            "call PlanetaryNodesFactory.from_julian_day --param julian_day=2447892.5 -f json",
            "\"mean\"",
        ),
        (
            "call SolarArcFactory.compute_directed_subject -s ada --param target_year=2020 -f json",
            "(directed)",
        ),
    ] {
        let outcome = run_store(line, &store);
        assert_eq!(outcome.code, EXIT_OK, "{line}: {}", outcome.stderr);
        assert!(
            outcome.stdout.contains(marker),
            "{line}: {}",
            outcome.stdout
        );
    }
    // `xml` renders where the model supports `to_context` ...
    let outcome = run_store(
        "call SolarArcFactory.compute -s ada --param target_year=2020 -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "solar xml: {}", outcome.stderr);
    assert!(outcome.stdout.contains("solar_arc"), "{}", outcome.stdout);
    // ... and names the pinned refusal otherwise, like the technique path.
    let outcome = run_store(
        "call PlanetaryNodesFactory.from_subject -s ada -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("PlanetaryNodesCollectionModel"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_invokes_dual_instance_targets_over_the_store() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    write_recipe(
        &store,
        "bob",
        &serde_json::json!({
            "name": "Bob",
            "date": "1988-08-22",
            "time": "14:30",
            "lat": 45.5,
            "lng": 9.2,
            "tz_str": "Europe/Rome",
        }),
    );
    // Each dual-subject instance target matches its direct command
    // byte-for-byte with matched params (constructor dispatch over
    // `-s`/`-S` plus only the given init `--param` values).
    for (call_line, direct_line) in [
        (
            "call HouseComparisonFactory.get_house_comparison -s ada -S bob -f json",
            "technique house-comparison -s ada -S bob -f json",
        ),
        (
            "call HouseComparisonFactory.get_house_comparison -s ada -S bob --param active_points=Sun,Moon -f json",
            "technique house-comparison -s ada -S bob --planets Sun,Moon -f json",
        ),
        (
            "call RelationshipScoreFactory.get_relationship_score -s ada -S bob -f json",
            "relationship-score -s ada -S bob -f json",
        ),
        (
            "call RelationshipScoreFactory.get_relationship_score -s ada -S bob --param score_version=v1 --param use_only_major_aspects=false --param axis_orb_limit=1.5 -f json",
            "relationship-score -s ada -S bob --score-version v1 --all-aspects --axis-orb-limit 1.5 -f json",
        ),
    ] {
        let called = run_store(call_line, &store);
        let direct = run_store(direct_line, &store);
        assert_eq!(called.code, EXIT_OK, "{call_line}: {}", called.stderr);
        assert_eq!(direct.code, EXIT_OK, "{direct_line}: {}", direct.stderr);
        assert_eq!(called.stdout, direct.stdout, "same payload");
    }
    // Profiles resolve before constructor binding; every absent required
    // constructor parameter is reported together, before body/output policy.
    let outcome = run_store(
        "call HouseComparisonFactory.get_house_comparison -s ada -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains(
            "HouseComparisonFactory.__init__() missing 1 required positional argument: 'second_subject'"
        ),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call RelationshipScoreFactory.get_relationship_score -S bob -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains(
            "RelationshipScoreFactory.__init__() missing 1 required positional argument: 'first_subject'"
        ),
        "{}",
        outcome.stderr
    );
    for (owner, member) in [
        ("HouseComparisonFactory", "get_house_comparison"),
        ("RelationshipScoreFactory", "get_relationship_score"),
    ] {
        let target = format!("{owner}.{member}");
        let missing = format!(
            "{owner}.__init__() missing 2 required positional arguments: 'first_subject' and 'second_subject'"
        );
        let outcome = run_store(&format!("--traceback call {target} -f wat"), &store);
        assert_eq!(outcome.code, EXIT_INVALID_INPUT, "{target}");
        assert_eq!(outcome.stderr, format!("TypeError: {missing}\n"));
        assert!(outcome.stdout.is_empty());
        // Resolve either supplied profile before refusing the other missing key.
        // A missing first slot must not suppress second-profile acquisition.
        for flag in ["-s", "-S"] {
            let outcome = run_store(
                &format!("call {target} {flag} missing-dual-profile -f wat"),
                &store,
            );
            assert_eq!(outcome.code, EXIT_INVALID_INPUT, "{target} {flag}");
            assert!(outcome.stderr.contains("missing-dual-profile"));
            assert!(!outcome.stderr.contains("required positional"));
            assert!(!outcome.stderr.contains("unknown format"));
            assert!(outcome.stdout.is_empty());
        }
    }
    // Argument coercion precedes profile resolution and constructor binding.
    let coercion = run_store(
        "call RelationshipScoreFactory.get_relationship_score -s missing-dual-profile --param axis_orb_limit=invalid -f json",
        &store,
    );
    assert_eq!(coercion.code, EXIT_INVALID_INPUT);
    assert!(
        coercion
            .stderr
            .contains("could not convert string to float")
    );
    assert!(!coercion.stderr.contains("missing-dual-profile"));
    assert!(!coercion.stderr.contains("required positional"));
    // A validly coerced domain option reaches the body only after binding.
    let before_body = run_store(
        "--traceback call RelationshipScoreFactory.get_relationship_score -S bob --param axis_orb_limit=0 -f wat",
        &store,
    );
    assert_eq!(before_body.code, EXIT_INVALID_INPUT);
    assert_eq!(
        before_body.stderr,
        "TypeError: RelationshipScoreFactory.__init__() missing 1 required positional argument: 'first_subject'\n"
    );
    assert!(before_body.stdout.is_empty());
    // Unknown init keys name the merged known set.
    let outcome = run_store(
        "call HouseComparisonFactory.get_house_comparison -s ada -S bob --param bogus=1 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("(known: active_points, first_subject, second_subject)"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_mirror_refusals_keep_exit_roles() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    // The drawer targets need their model-document constructor input:
    // no `--param chart_data=` names the slot (a `-s` would refuse the
    // unknown slot first in the plan, like the pin).
    let target = "ChartDrawer.generate_svg_string";
    let outcome = run_store(&format!("call {target} -f json"), &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "{target}");
    assert!(
        outcome.stderr.contains(
            "ChartDrawer.__init__() missing 1 required positional argument: 'chart_data'"
        ),
        "{target}: {}",
        outcome.stderr
    );
    // The static solar binding keeps its actual qualified callable and slot.
    let outcome = run_store("call SolarArcFactory.compute -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains(
            "SolarArcFactory.compute() missing 1 required positional argument: 'natal_subject'"
        ),
        "{}",
        outcome.stderr
    );
    // A `-s` on the subject-free static search refuses like the pin.
    let outcome = run_store(
        "call PlanetaryNodesFactory.from_julian_day -s ada --param julian_day=2447892.5 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("-s is not used here"),
        "{}",
        outcome.stderr
    );
    // Wrong float shapes and missing required params refuse as input.
    let outcome = run_store(
        "call MidpointFactory.compute -s ada --param aspect_orb=many -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    let outcome = run_store(
        "call RelocatedChartFactory.relocate -s ada --param new_lat=40.7 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains(
            "RelocatedChartFactory.relocate() missing 1 required positional argument: 'new_lng'"
        ),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call MidpointFactory.compute_active_midpoint_points -s ada -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("MidpointFactory.compute_active_midpoint_points() missing 1 required positional argument: 'pair_names'"),
        "{}",
        outcome.stderr
    );
    // Every actual local-subject route binds all required names before body
    // or output policy. These expected signatures are the pinned declarations.
    for (target, missing) in [
        (
            "ZodiacalReleasingFactory.from_subject",
            "1 required positional argument: 'subject'",
        ),
        (
            "DominantsFactory.from_subject",
            "1 required positional argument: 'subject'",
        ),
        (
            "MidpointFactory.compute",
            "1 required positional argument: 'subject'",
        ),
        (
            "MidpointFactory.compute_active_midpoint_points",
            "2 required positional arguments: 'subject' and 'pair_names'",
        ),
        (
            "PrimaryDirectionsFactory.compute",
            "1 required positional argument: 'subject'",
        ),
        (
            "PrimaryDirectionsFactory.compute_speculum",
            "1 required positional argument: 'subject'",
        ),
        (
            "AstroCartographyFactory.compute",
            "1 required positional argument: 'subject'",
        ),
        (
            "PlanetaryNodesFactory.from_subject",
            "1 required positional argument: 'subject'",
        ),
        (
            "RelocatedChartFactory.relocate",
            "3 required positional arguments: 'subject', 'new_lat', and 'new_lng'",
        ),
        (
            "SolarArcFactory.compute",
            "1 required positional argument: 'natal_subject'",
        ),
        (
            "SolarArcFactory.compute_directed_subject",
            "1 required positional argument: 'natal_subject'",
        ),
        (
            "FixedStarDiscoveryFactory.find_prominent_stars",
            "1 required positional argument: 'subject'",
        ),
    ] {
        let outcome = run_store(&format!("--traceback call {target} -f wat"), &store);
        assert_eq!(outcome.code, EXIT_INVALID_INPUT, "{target}");
        assert_eq!(
            outcome.stderr,
            format!("TypeError: {target}() missing {missing}\n")
        );
        assert!(outcome.stdout.is_empty());
        let profile = run_store(
            &format!("call {target} -s missing-local-profile -f wat"),
            &store,
        );
        assert_eq!(profile.code, EXIT_INVALID_INPUT, "{target}");
        assert!(profile.stderr.contains("missing-local-profile"));
        assert!(!profile.stderr.contains("required positional"));
        assert!(!profile.stderr.contains("unknown format"));
        assert!(profile.stdout.is_empty());
    }
    // Supplied subjects resolve before the remaining missing numeric group.
    let provided = run_store(
        "--traceback call RelocatedChartFactory.relocate -s ada -f wat",
        &store,
    );
    assert_eq!(provided.code, EXIT_INVALID_INPUT);
    assert_eq!(
        provided.stderr,
        "TypeError: RelocatedChartFactory.relocate() missing 2 required positional arguments: 'new_lat' and 'new_lng'\n"
    );
    assert!(provided.stdout.is_empty());
    // Coercion precedes profiles and binding; a coerced domain error is later.
    let coercion = run_store(
        "call RelocatedChartFactory.relocate -s missing-local-profile --param new_lat=invalid -f json",
        &store,
    );
    assert_eq!(coercion.code, EXIT_INVALID_INPUT);
    assert!(
        coercion
            .stderr
            .contains("could not convert string to float")
    );
    assert!(!coercion.stderr.contains("missing-local-profile"));
    assert!(!coercion.stderr.contains("required positional"));
    let before_body = run_store(
        "--traceback call RelocatedChartFactory.relocate -s ada --param new_lat=91 -f wat",
        &store,
    );
    assert_eq!(before_body.code, EXIT_INVALID_INPUT);
    assert_eq!(
        before_body.stderr,
        "TypeError: RelocatedChartFactory.relocate() missing 1 required positional argument: 'new_lng'\n"
    );
    assert!(before_body.stdout.is_empty());
    let nodes = run_store(
        "--traceback call PlanetaryNodesFactory.from_julian_day -f wat",
        &store,
    );
    assert_eq!(nodes.code, EXIT_INVALID_INPUT);
    assert_eq!(
        nodes.stderr,
        "TypeError: PlanetaryNodesFactory.from_julian_day() missing 1 required positional argument: 'julian_day'\n"
    );
    assert!(nodes.stdout.is_empty());
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_strategy_pair_matches_pin_outcomes() {
    // `compute` resolves the `-s` slot first and then fails with the
    // pin's `NotImplementedError` text (the base school implements no
    // computation — exit 1, like the pin's unhandled error);
    // Source mapping coercion leaves category values as raw JSON objects.
    // They fail attribute reads inside the shared build policy; only missing
    // categories become actual Category defaults. Unknown keys are ignored.
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("call BaseDominantStrategy.compute -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome
            .stderr
            .contains("BaseDominantStrategy.compute() missing 2 required positional arguments: 'subject' and 'config'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("call BaseDominantStrategy.compute -s ada -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains(
            "BaseDominantStrategy.compute() missing 1 required positional argument: 'config'"
        ),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call BaseDominantStrategy.compute -s ada --param config={} -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_UNEXPECTED);
    assert!(
        outcome
            .stderr
            .contains("BaseDominantStrategy must implement compute(subject, config)."),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("call BaseDominantStrategy.build_model -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("BaseDominantStrategy.build_model() missing 1 required keyword-only argument: 'categories'"),
        "{}",
        outcome.stderr
    );
    for raw in [
        r#"{"planets":{"scores":{"Sun":12.5}}}"#,
        r#"{"planets":{"scores":[1]}}"#,
    ] {
        let outcome = run_store(
            &format!("call BaseDominantStrategy.build_model --param categories={raw} -f json"),
            &store,
        );
        assert_eq!(outcome.code, EXIT_UNEXPECTED, "{}", outcome.stderr);
        assert!(outcome.stdout.is_empty());
        assert!(
            outcome
                .stderr
                .contains("'dict' object has no attribute 'scores'")
        );
    }
    for (raw, kind) in [
        (r#"{"signs":null}"#, "NoneType"),
        (r#"{"elements":3}"#, "int"),
        (r#"{"qualities":1.5}"#, "float"),
        (r#"{"houses":[]}"#, "list"),
        (r#"{"polarities":true}"#, "bool"),
        (r#"{"hemispheres":"raw"}"#, "str"),
    ] {
        let outcome = run_store(
            &format!("call BaseDominantStrategy.build_model --param categories={raw} -f json"),
            &store,
        );
        assert_eq!(outcome.code, EXIT_UNEXPECTED, "{}", outcome.stderr);
        assert!(outcome.stdout.is_empty());
        assert!(
            outcome
                .stderr
                .contains(&format!("'{kind}' object has no attribute 'scores'"))
        );
    }
    for raw in ["{}", r#"{"unknown":5}"#] {
        let outcome = run_store(
            &format!("call BaseDominantStrategy.build_model --param categories={raw} -f json"),
            &store,
        );
        assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
        let payload: serde_json::Value =
            serde_json::from_str(&outcome.stdout).expect("empty model");
        assert_eq!(payload["strategy_name"], "base");
        assert!(payload["planets"].as_array().unwrap().is_empty());
        for field in [
            "method",
            "dominant_planet",
            "dominant_sign",
            "dominant_element",
            "dominant_quality",
            "dominant_house",
        ] {
            assert_eq!(
                payload.get(field),
                Some(&serde_json::Value::Null),
                "{field}"
            );
        }
    }
    let outcome = run_store(
        r#"call BaseDominantStrategy.build_model --param categories={} --param breakdown=[{"category":"planets","target":"Sun","rule":"test","points":1.23445}] -f json"#,
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("audit");
    assert_eq!(payload["score_breakdown"][0]["points"], 1.2345);
    assert_eq!(
        payload["score_breakdown"][0].get("detail"),
        Some(&serde_json::Value::Null)
    );
    std::fs::remove_dir_all(&store).ok();
}
