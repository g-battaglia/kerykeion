//! Essential whole callable-subject family ordering and native-model controls.

#[test]
fn subject_results_acquire_before_output_and_keep_existing_model_services() {
    let home = std::env::temp_dir().join(format!(
        "kerykeion-call-subject-family-{}",
        std::process::id()
    ));
    let run = |args: &[&str]| {
        kerykeion_cli::run_command_with_store(
            &args
                .iter()
                .map(|value| (*value).to_owned())
                .collect::<Vec<_>>(),
            false,
            &home,
        )
    };
    let nodes = run(&[
        "call",
        "PlanetaryNodesFactory.from_julian_day",
        "--format",
        "wrong",
    ]);
    assert_eq!(nodes.code, 4, "{nodes:?}");
    assert!(
        nodes.stderr.contains("PlanetaryNodesFactory.from_julian_day() missing 1 required positional argument: 'julian_day'"),
        "{nodes:?}"
    );
    assert!(!nodes.stderr.contains("unknown format"), "{nodes:?}");
    let subjects = [
        "HouseComparisonFactory.get_house_comparison",
        "RelationshipScoreFactory.get_relationship_score",
        "CompositeSubjectFactory.get_midpoint_composite_subject_model",
        "CompositeSubjectFactory.get_davison_composite_subject_model",
        "TransitsTimeRangeFactory.get_transit_moments",
        "TransitsTimeRangeFactory.get_transit_events",
        "PlanetaryReturnFactory.next_return_from_year",
        "PlanetaryReturnFactory.next_return_from_date",
        "PlanetaryReturnFactory.next_return_from_month_and_year",
        "PlanetaryReturnFactory.next_return_from_iso_formatted_time",
        "PlanetaryReturnFactory.next_heliocentric_return_from_year",
        "PlanetaryReturnFactory.next_heliocentric_return_from_date",
        "PlanetaryReturnFactory.next_heliocentric_return",
        "PlanetaryReturnFactory.next_heliocentric_return_from_iso_formatted_time",
        "PlanetaryReturnFactory.next_lunar_node_crossing",
        "PlanetaryReturnFactory.next_lunar_node_crossing_from_year",
        "PlanetaryReturnFactory.next_lunar_node_crossing_from_date",
        "PlanetaryReturnFactory.next_lunar_node_crossing_from_iso_formatted_time",
        "AspectsFactory.single_chart_aspects",
        "AspectsFactory.natal_aspects",
        "AspectsFactory.dual_chart_aspects",
        "AspectsFactory.synastry_aspects",
        "AspectsFactory.single_chart_declination_aspects",
        "AspectsFactory.dual_chart_declination_aspects",
    ];
    for target in subjects {
        let dual = target.starts_with("HouseComparisonFactory")
            || target.starts_with("RelationshipScoreFactory")
            || target.starts_with("CompositeSubjectFactory")
            || target.contains("dual_chart")
            || target.ends_with("synastry_aspects");
        let mut args = vec![
            "call",
            target,
            "-s",
            "__missing_subject_family__",
            "--format",
            "wrong",
        ];
        if dual {
            args.extend(["-S", "__missing_subject_family__"]);
        }
        let output = run(&args);
        assert_eq!(output.code, 4, "{target}: {output:?}");
        assert!(
            output.stderr.contains("__missing_subject_family__"),
            "{target}: {output:?}"
        );
        assert!(
            !output.stderr.contains("unknown format"),
            "{target}: {output:?}"
        );
    }
    let nodes = run(&[
        "call",
        "PlanetaryNodesFactory.from_julian_day",
        "--param",
        "julian_day=2451545",
        "--param",
        "planets=[]",
        "--format",
        "json",
    ]);
    assert_eq!(nodes.code, 0, "{nodes:?}");
    assert!(
        serde_json::from_str::<serde_json::Value>(&nodes.stdout)
            .unwrap()
            .is_object()
    );
    std::fs::create_dir_all(&home).unwrap();
    let file = home.join("subject.json");
    let recipe = serde_json::json!({"kerykeion_profile":1,"name":"Synthetic subject family","input":{"name":"Synthetic subject family","date":"1990-07-15","time":"10:30","lat":41.9,"lng":12.5,"tz_str":"Europe/Rome","online":false},"meta":{}});
    std::fs::write(&file, serde_json::to_string(&recipe).unwrap()).unwrap();
    for target in [
        "HouseComparisonFactory.get_house_comparison",
        "RelationshipScoreFactory.get_relationship_score",
    ] {
        let output = run(&[
            "call",
            target,
            "-s",
            file.to_str().unwrap(),
            "-S",
            file.to_str().unwrap(),
            "--format",
            "json",
        ]);
        assert_eq!(output.code, 0, "{target}: {output:?}");
        assert!(
            serde_json::from_str::<serde_json::Value>(&output.stdout)
                .unwrap()
                .is_object()
        );
        assert!(output.stdout.ends_with('\n'));
    }
    std::fs::remove_dir_all(home).unwrap();
}
