//! Essential whole event-call acquisition and selected-output controls.

/// Every existing event branch acquires before format; zero-count results use
/// the real native factory and selected serializer without a numerical oracle.
#[test]
fn event_calls_acquire_before_format_and_select_output() {
    let store = std::env::temp_dir().join(format!("kerykeion-call-events-{}", std::process::id()));
    let run = |args: &[&str]| {
        kerykeion_cli::run_command_with_store(
            &args
                .iter()
                .map(|value| (*value).to_owned())
                .collect::<Vec<_>>(),
            false,
            &store,
        )
    };
    let cases = [
        ("HeliacalFactory.next_heliacal_rising", None, "julian_day"),
        ("HeliacalFactory.search_events", None, "julian_day"),
        ("OccultationFactory.search_global", None, "julian_day"),
        ("OccultationFactory.search_local", None, "julian_day"),
        (
            "EclipseFactory.search_global",
            Some("count=-1"),
            "count must be non-negative",
        ),
        ("EclipseFactory.search_from_location", None, "lat"),
        ("LunationFinderFactory.from_iso_range", None, "start_date"),
        ("LunationFinderFactory.from_julian_day", None, "start_jd"),
        (
            "RetrogradeStationFactory.from_iso_range",
            None,
            "start_date",
        ),
        ("RetrogradeStationFactory.from_julian_day", None, "start_jd"),
        (
            "RetrogradeStationFactory.retrograde_periods_from_iso_range",
            None,
            "start_date",
        ),
        (
            "RetrogradeStationFactory.retrograde_periods_from_julian_day",
            None,
            "start_jd",
        ),
        ("SignIngressFactory.from_iso_range", None, "start_date"),
        ("SignIngressFactory.from_julian_day", None, "start_jd"),
        (
            "SignIngressFactory.sign_periods_from_iso_range",
            None,
            "start_date",
        ),
        (
            "SignIngressFactory.sign_periods_from_julian_day",
            None,
            "start_jd",
        ),
        ("MundaneAspectFactory.from_iso_range", None, "start_date"),
        ("MundaneAspectFactory.from_julian_day", None, "start_jd"),
        ("PlanetaryPhenomenaFactory.from_subject", None, "subject"),
        (
            "PlanetaryPhenomenaFactory.from_julian_day",
            None,
            "julian_day",
        ),
    ];
    for (target, param, expected) in cases {
        let mut args = vec!["call", target, "-f", "bad"];
        if let Some(param) = param {
            args.extend(["--param", param]);
        }
        let result = run(&args);
        assert_eq!(result.code, 4, "{target}: {result:?}");
        assert!(result.stdout.is_empty(), "{target}");
        assert!(
            result.stderr.contains(expected),
            "{target}: {}",
            result.stderr
        );
        assert!(
            !result.stderr.contains("unknown format"),
            "{target}: {}",
            result.stderr
        );
    }
    for format in ["json", "text", "xml"] {
        let result = run(&[
            "call",
            "OccultationFactory.search_global",
            "--param",
            "julian_day=2451545",
            "--param",
            "planet_id=5",
            "--param",
            "count=0",
            "-f",
            format,
        ]);
        match format {
            "xml" => {
                assert_eq!(result.code, 4, "{}", result.stderr);
                assert!(result.stdout.is_empty());
                assert!(result.stderr.contains("list"), "{}", result.stderr);
            }
            "json" => {
                assert_eq!(result.code, 0, "{}", result.stderr);
                assert_eq!(
                    serde_json::from_str::<serde_json::Value>(&result.stdout)
                        .expect("actual selected JSON"),
                    serde_json::json!([])
                );
                assert!(result.stdout.ends_with('\n'));
            }
            "text" => {
                assert_eq!(result.code, 0, "{}", result.stderr);
                assert_eq!(result.stdout, "\n");
            }
            _ => unreachable!(),
        }
    }
}
