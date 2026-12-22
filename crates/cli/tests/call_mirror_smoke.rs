//! End-to-end smoke for the technique methods exposed through `call`. The
//! eleven static/classmethod specs invoke real factories over a read-only
//! stored profile (plus the subject-free julian-day nodes search) with
//! text/json/xml/svg and envelope roles through the real binary. Mirrors
//! match their `technique` command byte-for-byte with matched params, as do
//! the two dual-subject instance targets against their direct commands,
//! the two occultation searches against `sky occultations` (local) and the
//! shared backend (global), the two eclipse searches against
//! `sky eclipses` (local, global and sidereal), the two lunation
//! searches against `sky lunations` (iso range, phases subset and
//! sidereal), the four station searches against `sky stations`
//! (events, periods, planets subset and sidereal), the four ingress
//! searches against `sky ingresses` (events, periods, planets subset and
//! sidereal) and the two mundane searches against `sky mundane`
//! (points subset, aspects subset and sidereal) and the two phenomena
//! searches against `sky phenomena` (planets subset, plus the julian-day
//! replay of the subject moment) and the moon subject-factory mirror
//! against `moon` (location flags, plus text and the supported-type xml)
//! and the sun-times/planetary-hours pair against `sky sun-times` and
//! `sky hours` (date/time at a place, defaults, text and refusals) and
//! the void-of-course pair against `sky voc` (moment, range, sidereal,
//! text and refusals) and the secondary-progression pair over the stored
//! profile (progressed subject, full-result options, refusals) and the
//! ephemeris-data pair against `series ephemeris` (bounds, options,
//! refusals) and the subject-factory birth-data pair (offline birth-data
//! construction through the natal subject path, plus the dominants
//! constructor refusals); remaining
//! instance targets, bad slots and bad coercions refuse as invalid input
//! (exit 4).
//! The store is a temporary directory wired via `XDG_CONFIG_HOME`, so user
//! profiles are never touched.

mod common;
mod geonames;

use std::process::Command;

/// Run the explicitly selected or Cargo-built binary with this profile home.
fn run(args: &[&str], store: &std::path::Path) -> (String, String, i32) {
    let binary = common::binary();
    let output = Command::new(binary)
        .args(args)
        .env("XDG_CONFIG_HOME", store)
        .env("KERYKEION_CLI_FORMAT", "json")
        .env_remove("KERYKEION_BACKEND")
        .output()
        .expect("the kerykeion binary runs");
    (
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        output.status.code().unwrap_or(-1),
    )
}

/// A fresh profile home seeded with the Rome birth recipe.
fn seeded_store(tag: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!(
        "kerykeion-call-mirror-smoke-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock runs")
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).expect("home is creatable");
    let (out, err, code) = run(
        &[
            "subject",
            "save",
            "ada",
            "--date",
            "1990-07-15",
            "--time",
            "10:30",
            "--lat",
            "41.9",
            "--lng",
            "12.5",
            "--tz",
            "Europe/Rome",
        ],
        &home,
    );
    assert_eq!(code, 0, "seed save: {err} {out}");
    // The dual-subject instance targets need a second profile.
    let (out, err, code) = run(
        &[
            "subject",
            "save",
            "bob",
            "--date",
            "1988-08-22",
            "--time",
            "14:30",
            "--lat",
            "45.5",
            "--lng",
            "9.2",
            "--tz",
            "Europe/Rome",
        ],
        &home,
    );
    assert_eq!(code, 0, "seed save: {err} {out}");
    home
}

#[test]
fn call_primary_directions_shared_factories_invoke_over_binary() {
    let store = seeded_store("primary-shared-factories");
    let (out, err, code) = run(
        &[
            "call",
            "PrimaryDirectionsFactory.compute_speculum",
            "-s",
            "ada",
        ],
        &store,
    );
    assert_eq!(code, 0, "speculum: {err}");
    let speculum: serde_json::Value = serde_json::from_str(&out).unwrap();
    let rows = speculum.as_array().unwrap();
    assert_eq!(rows.len(), 9);
    assert_eq!(rows[0]["name"], "Sun");
    assert_eq!(rows[8]["name"], "Medium_Coeli");
    for row in rows {
        for field in ["right_ascension", "declination", "semi_arc", "pole"] {
            assert!(row[field].as_f64().unwrap().is_finite(), "{field}");
        }
    }
    let called = run(
        &[
            "call",
            "PrimaryDirectionsFactory.compute",
            "-s",
            "ada",
            "--param",
            "aspects=conjunction",
            "--param",
            "max_years=40",
            "--param",
            "rate_key=naibod",
        ],
        &store,
    );
    let direct = run(
        &[
            "technique",
            "directions",
            "-s",
            "ada",
            "--aspects",
            "conjunction",
            "--max-years",
            "40",
            "--rate",
            "naibod",
        ],
        &store,
    );
    assert_eq!(called.2, 0, "compute: {}", called.1);
    assert_eq!(called, direct);
    let directions: serde_json::Value = serde_json::from_str(&called.0).unwrap();
    assert!(!directions.as_array().unwrap().is_empty());
    for row in directions.as_array().unwrap() {
        assert_eq!(row["aspect"], "conjunction");
        assert_eq!(row["rate_key"], "naibod");
        assert!(row["direction_years"].as_f64().unwrap() <= 40.0);
    }
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn call_midpoint_selection_and_active_points_use_checked_factory() {
    let store = seeded_store("midpoint-selection");
    let (out, err, code) = run(
        &[
            "call",
            "MidpointFactory.compute",
            "-s",
            "ada",
            "--param",
            "active_points=sun,moon",
            "--param",
            "compute_aspects=false",
        ],
        &store,
    );
    assert_eq!(code, 0, "midpoint compute: {err}");
    let table: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(table.as_array().unwrap().len(), 1);
    assert_eq!(table[0]["point_a"], "Sun");
    assert_eq!(table[0]["point_b"], "Moon");
    let (out, err, code) = run(
        &[
            "call",
            "MidpointFactory.compute_active_midpoint_points",
            "-s",
            "ada",
            "--param",
            "pair_names=Sun_Moon,Moon_Sun,Missing_Pair",
        ],
        &store,
    );
    assert_eq!(code, 0, "active midpoint: {err}");
    let points: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(points.as_array().unwrap().len(), 1);
    assert_eq!(points[0]["name"], "Sun_Moon_Midpoint");
    assert_eq!(points[0]["abs_pos"], table[0]["midpoint_abs_pos"]);
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn call_planetary_nodes_shared_factories_invoke_over_binary() {
    use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    use kerykeion_core::sky::planetary_nodes::PlanetaryNodesFactory;
    let store = seeded_store("nodes-shared");
    let (called, called_err, called_code) = run(
        &["call", "PlanetaryNodesFactory.from_subject", "-s", "ada"],
        &store,
    );
    let (direct, direct_err, direct_code) = run(&["technique", "nodes", "-s", "ada"], &store);
    assert_eq!(called_code, 0, "nodes subject: {called_err}");
    assert_eq!(direct_code, 0, "nodes technique: {direct_err}");
    assert!(called == direct, "nodes subject and technique differ");
    let (out, err, code) = run(
        &[
            "call",
            "PlanetaryNodesFactory.from_julian_day",
            "--param",
            "julian_day=2451545",
            "--param",
            "planets=Moon,Mars",
            "--param",
            "method=osculating",
        ],
        &store,
    );
    assert_eq!(code, 0, "nodes JD: {err}");
    let actual: serde_json::Value = serde_json::from_str(&out).unwrap();
    let expected = PlanetaryNodesFactory::from_julian_day(
        &LibEphemerisBackend::with_default_leb_file().expect("configured native LibEphemeris data"),
        2451545.,
        "osculating",
        Some(&["Moon", "Mars"]),
    )
    .unwrap();
    let mut expected = serde_json::to_value(expected).unwrap();
    // Core's compact storage omits absent point fields; the public CLI schema
    // requires those fields as explicit nulls. Add only the canonical nullable
    // fields, never change a calculated value or accept arbitrary extra keys.
    const OPTIONAL_POINT_FIELDS: &[&str] = &[
        "house",
        "retrograde",
        "speed",
        "motion_state",
        "declination",
        "ecliptic_latitude",
        "magnitude",
        "source",
        "precision_class",
        "ephemeris_coverage_start_jd",
        "ephemeris_coverage_end_jd",
        "source_reviewed",
        "near_point",
        "orb",
        "aspect",
        "longitude",
        "latitude",
        "degree",
        "decan_number",
        "decan_ruler",
        "term_ruler",
        "essential_dignity",
        "dignity_score",
        "nakshatra",
        "nakshatra_number",
        "nakshatra_pada",
        "nakshatra_lord",
        "gauquelin_sector",
        "azimuth",
        "altitude_above_horizon",
        "is_out_of_bounds",
    ];
    for node in expected["nodes"].as_array_mut().unwrap() {
        for field in [
            "ascending_node",
            "descending_node",
            "perihelion",
            "aphelion",
            "periapsis",
            "apoapsis",
        ] {
            let point = node[field].as_object_mut().unwrap();
            for &name in OPTIONAL_POINT_FIELDS {
                point.entry(name).or_insert(serde_json::Value::Null);
            }
        }
    }
    fn same_json_bits(left: &serde_json::Value, right: &serde_json::Value) -> bool {
        use serde_json::Value;
        match (left, right) {
            (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
                a.is_f64()
                    && b.is_f64()
                    && a.as_f64().unwrap().to_bits() == b.as_f64().unwrap().to_bits()
            }
            (Value::Array(a), Value::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_json_bits(a, b))
            }
            (Value::Object(a), Value::Object(b)) => {
                a.len() == b.len()
                    && a.iter().all(|(key, value)| {
                        b.get(key).is_some_and(|other| same_json_bits(value, other))
                    })
            }
            _ => left == right,
        }
    }
    // Pin the stricter comparator itself with non-astronomical sentinels.
    assert!(!same_json_bits(
        &serde_json::json!(-0.0),
        &serde_json::json!(0.0)
    ));
    assert!(!same_json_bits(
        &serde_json::json!(1),
        &serde_json::json!(1.0)
    ));
    assert!(!same_json_bits(
        &serde_json::json!({}),
        &serde_json::json!({"extra": null})
    ));
    assert!(!same_json_bits(
        &serde_json::json!([1, 2]),
        &serde_json::json!([2, 1])
    ));
    // Values stay in memory. Float types/bits (including signed zero), complete
    // keys and array order remain exact; failures disclose no numerical payload.
    assert!(
        same_json_bits(&actual["nodes"], &expected["nodes"]),
        "nodes JD differs from native library"
    );
    assert_eq!(actual["method"], "osculating");
    assert_eq!(actual["iso_datetime"], "");
    let (_, err, code) = run(
        &[
            "call",
            "PlanetaryNodesFactory.from_julian_day",
            "--param",
            "julian_day=2451545",
            "--param",
            "method=Mean",
        ],
        &store,
    );
    assert_eq!(code, 5);
    assert!(err.contains("Invalid nodes method 'Mean': expected 'mean' or 'osculating'."));
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn call_astro_cartography_shared_factories_invoke_over_binary() {
    use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    use kerykeion_core::foundation::models::Subject;
    use kerykeion_core::sky::astro_cartography::{AcgOptions, AstroCartographyFactory};

    let store = seeded_store("acg-shared");
    let called = run(
        &[
            "call",
            "AstroCartographyFactory.compute",
            "-s",
            "ada",
            "--param",
            "step=0.03125",
            "--param",
            "lat_range=0,0.0625",
            "--param",
            "planets=Moon,Sun,Moon",
        ],
        &store,
    );
    let direct = run(
        &[
            "technique",
            "acg",
            "-s",
            "ada",
            "--step",
            "0.03125",
            "--lat-range",
            "0,0.0625",
            "--planets",
            "Moon,Sun,Moon",
        ],
        &store,
    );
    assert_eq!(called.2, 0, "acg call: {}", called.1);
    assert_eq!(direct.2, 0, "acg technique: {}", direct.1);
    assert!(called == direct, "acg call and technique differ");
    let (subject, err, code) = run(&["natal", "-s", "ada", "-f", "json"], &store);
    assert_eq!(code, 0, "natal: {err}");
    let subject: Subject = serde_json::from_str(&subject).unwrap();
    let expected = AstroCartographyFactory::compute(
        &LibEphemerisBackend::with_default_leb_file().expect("configured native LibEphemeris data"),
        &subject,
        &AcgOptions {
            step: 0.03125,
            lat_range: (0.0, 0.0625),
            planets: Some(vec!["Moon".into(), "Sun".into(), "Moon".into()]),
            ..AcgOptions::default()
        },
    )
    .unwrap();
    let actual: serde_json::Value = serde_json::from_str(&called.0).unwrap();
    // Reference values stay in memory; failures publish no astronomical vectors.
    assert!(
        actual == serde_json::to_value(expected).unwrap(),
        "acg binary differs from the native library"
    );
    let rows = actual.as_array().unwrap();
    assert_eq!(rows.len(), 8);
    assert_eq!(rows[0]["planet"], "Moon");
    assert_eq!(rows[4]["planet"], "Sun");
    assert_eq!(rows[0]["points"].as_array().unwrap().len(), 3);
    let (_, err, code) = run(
        &[
            "call",
            "AstroCartographyFactory.compute",
            "-s",
            "ada",
            "--param",
            "step=0",
        ],
        &store,
    );
    assert_eq!(code, 4);
    assert!(err.contains("step must be a finite positive number of degrees, got 0.0."));
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn call_mirrors_match_technique_over_the_binary() {
    let store = seeded_store("mirror");
    // Same factory, same library defaults: `call` matches `technique`.
    for (called, direct) in [
        (
            vec!["call", "MidpointFactory.compute", "-s", "ada"],
            vec!["technique", "midpoints", "-s", "ada"],
        ),
        (
            vec!["call", "PrimaryDirectionsFactory.compute", "-s", "ada"],
            vec!["technique", "directions", "-s", "ada"],
        ),
        (
            vec!["call", "AstroCartographyFactory.compute", "-s", "ada"],
            vec!["technique", "acg", "-s", "ada"],
        ),
        (
            vec!["call", "PlanetaryNodesFactory.from_subject", "-s", "ada"],
            vec!["technique", "nodes", "-s", "ada"],
        ),
        (
            vec![
                "call",
                "SolarArcFactory.compute",
                "-s",
                "ada",
                "--param",
                "target_year=2020",
            ],
            vec![
                "technique",
                "solar-arc",
                "-s",
                "ada",
                "--target-year",
                "2020",
            ],
        ),
        (
            vec![
                "call",
                "RelocatedChartFactory.relocate",
                "-s",
                "ada",
                "--param",
                "new_lat=40.7",
                "--param",
                "new_lng=-74.0",
            ],
            vec![
                "technique",
                "relocate",
                "-s",
                "ada",
                "--new-lat",
                "40.7",
                "--new-lng",
                "-74.0",
            ],
        ),
        (
            vec![
                "call",
                "FixedStarDiscoveryFactory.find_prominent_stars",
                "-s",
                "ada",
            ],
            vec!["technique", "fixed-stars", "-s", "ada"],
        ),
    ] {
        let (called_out, called_err, called_code) = run(&called, &store);
        let (direct_out, direct_err, direct_code) = run(&direct, &store);
        assert_eq!(called_code, 0, "call {}: {called_err}", called[1]);
        assert_eq!(direct_code, 0, "technique {}: {direct_err}", direct[1]);
        assert_eq!(called_out, direct_out, "call matches technique");
    }

    // Explicit params travel through the full library signature.
    let (out, err, code) = run(
        &[
            "call",
            "MidpointFactory.compute",
            "-s",
            "ada",
            "--param",
            "aspect_orb=0.5",
            "--param",
            "aspects=conjunction,trine",
        ],
        &store,
    );
    assert_eq!(code, 0, "midpoints params: {err}");
    assert!(out.contains("midpoint_abs_pos"), "payload: {out}");

    // The non-mirrored shapes run over the same store.
    for (args, marker) in [
        (
            vec![
                "call",
                "PrimaryDirectionsFactory.compute_speculum",
                "-s",
                "ada",
            ],
            "\"Sun\"",
        ),
        (
            vec![
                "call",
                "MidpointFactory.compute_active_midpoint_points",
                "-s",
                "ada",
                "--param",
                "pair_names=Sun_Moon",
            ],
            "Sun_Moon_Midpoint",
        ),
        (
            vec![
                "call",
                "PlanetaryNodesFactory.from_julian_day",
                "--param",
                "julian_day=2447892.5",
            ],
            "\"mean\"",
        ),
        (
            vec![
                "call",
                "SolarArcFactory.compute_directed_subject",
                "-s",
                "ada",
                "--param",
                "target_year=2020",
            ],
            "(directed)",
        ),
        (
            vec![
                "call",
                "SolarArcFactory.compute",
                "-s",
                "ada",
                "--param",
                "target_year=2020",
                "--param",
                "point_orb_adjustments={\"Sun\":1.5}",
                "--param",
                "point_orb_adjustment_strategy=sum",
            ],
            "\"solar_arc\"",
        ),
    ] {
        let (out, err, code) = run(&args, &store);
        assert_eq!(code, 0, "{}: {err}", args[1]);
        assert!(out.contains(marker), "{}: {out}", args[1]);
    }
}

#[test]
fn call_mirror_formats_and_refusals_keep_exit_roles() {
    let store = seeded_store("roles");
    // `xml` renders where the model supports `to_context` ...
    let (out, err, code) = run(
        &["call", "MidpointFactory.compute", "-s", "ada", "-f", "xml"],
        &store,
    );
    assert_eq!(code, 0, "midpoints xml: {err}");
    assert!(out.contains("midpoint"), "xml: {out}");
    // ... and names the pinned refusal otherwise, like the technique path.
    let (_, err, code) = run(
        &[
            "call",
            "PrimaryDirectionsFactory.compute",
            "-s",
            "ada",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "directions xml refusal");
    assert!(err.contains("Unsupported model type"), "xml: {err}");
    let (_, err, code) = run(
        &["call", "MidpointFactory.compute", "-s", "ada", "-f", "svg"],
        &store,
    );
    assert_eq!(code, 5, "svg refusal");
    assert!(err.contains("chart-data model"), "svg: {err}");

    let (out, _, code) = run(
        &[
            "call",
            "SolarArcFactory.compute",
            "-s",
            "ada",
            "--param",
            "target_year=2020",
            "--envelope",
        ],
        &store,
    );
    assert_eq!(code, 0);
    assert!(out.contains("\"data\""), "envelope: {out}");

    // The drawer targets need their constructor document, like the pin's
    // file-backed model coercion.
    let target = "ChartDrawer.generate_svg_string";
    let (_, err, code) = run(&["call", target, "-f", "json"], &store);
    assert_eq!(code, 4, "{target}");
    assert!(
        err.contains("ChartDrawer.__init__() missing 1 required positional argument: 'chart_data'"),
        "{target}: {err}"
    );

    // The solar slot keeps its pinned name; a `-s` on the subject-free
    // search refuses; wrong shapes and missing required params refuse.
    let (_, err, code) = run(&["call", "SolarArcFactory.compute"], &store);
    assert_eq!(code, 4, "missing subject");
    assert!(
        err.contains(
            "SolarArcFactory.compute() missing 1 required positional argument: 'natal_subject'"
        ),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "PrimaryDirectionsFactory.compute",
            "-s",
            "ada",
            "--param",
            "max_years=many",
        ],
        &store,
    );
    assert_eq!(code, 4, "coercion");
    assert!(
        err.contains("could not convert string to float"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "AstroCartographyFactory.compute",
            "-s",
            "ada",
            "--param",
            "lat_range=wide",
        ],
        &store,
    );
    assert_eq!(code, 4, "tuple shape");
    assert!(err.contains("comma-separated values"), "stderr: {err}");
    let (_, err, code) = run(
        &["call", "RelocatedChartFactory.relocate", "-s", "ada"],
        &store,
    );
    assert_eq!(code, 4, "missing required");
    assert!(err.contains("new_lat"), "stderr: {err}");
}

#[test]
fn call_dual_instance_targets_match_direct_commands() {
    let store = seeded_store("dual");
    // Same factories over the same profiles: `call` matches the direct
    // command byte-for-byte, on defaults and on explicit init params.
    for (called, direct) in [
        (
            vec![
                "call",
                "HouseComparisonFactory.get_house_comparison",
                "-s",
                "ada",
                "-S",
                "bob",
            ],
            vec!["technique", "house-comparison", "-s", "ada", "-S", "bob"],
        ),
        (
            vec![
                "call",
                "HouseComparisonFactory.get_house_comparison",
                "-s",
                "ada",
                "-S",
                "bob",
                "--param",
                "active_points=Sun,Moon",
            ],
            vec![
                "technique",
                "house-comparison",
                "-s",
                "ada",
                "-S",
                "bob",
                "--planets",
                "Sun,Moon",
            ],
        ),
        (
            vec![
                "call",
                "RelationshipScoreFactory.get_relationship_score",
                "-s",
                "ada",
                "-S",
                "bob",
            ],
            vec!["relationship-score", "-s", "ada", "-S", "bob"],
        ),
        (
            vec![
                "call",
                "RelationshipScoreFactory.get_relationship_score",
                "-s",
                "ada",
                "-S",
                "bob",
                "--param",
                "use_only_major_aspects=false",
                "--param",
                "axis_orb_limit=1.5",
                "--param",
                "score_version=v1",
            ],
            vec![
                "relationship-score",
                "-s",
                "ada",
                "-S",
                "bob",
                "--all-aspects",
                "--axis-orb-limit",
                "1.5",
                "--score-version",
                "v1",
            ],
        ),
    ] {
        let (called_out, called_err, called_code) = run(&called, &store);
        let (direct_out, direct_err, direct_code) = run(&direct, &store);
        assert_eq!(called_code, 0, "call {}: {called_err}", called[1]);
        assert_eq!(direct_code, 0, "direct {}: {direct_err}", direct[1]);
        assert_eq!(called_out, direct_out, "call matches direct");
    }

    // JSON and CSV spellings of the point list travel identically.
    let (json_out, json_err, json_code) = run(
        &[
            "call",
            "HouseComparisonFactory.get_house_comparison",
            "-s",
            "ada",
            "-S",
            "bob",
            "--param",
            "active_points=[\"Sun\",\"Moon\"]",
        ],
        &store,
    );
    assert_eq!(json_code, 0, "json list: {json_err}");
    let (csv_out, csv_err, csv_code) = run(
        &[
            "call",
            "HouseComparisonFactory.get_house_comparison",
            "-s",
            "ada",
            "-S",
            "bob",
            "--param",
            "active_points=Sun,Moon",
        ],
        &store,
    );
    assert_eq!(csv_code, 0, "csv list: {csv_err}");
    assert_eq!(json_out, csv_out, "json matches csv");

    // `xml` renders where the model supports `to_context` ...
    let (out, _, code) = run(
        &[
            "call",
            "HouseComparisonFactory.get_house_comparison",
            "-s",
            "ada",
            "-S",
            "bob",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 0, "house-comparison xml");
    assert!(out.contains("house_overlay"), "xml: {out}");
    // ... and names the pinned refusal otherwise, like the direct command.
    let (_, err, code) = run(
        &[
            "call",
            "RelationshipScoreFactory.get_relationship_score",
            "-s",
            "ada",
            "-S",
            "bob",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "relationship xml refusal");
    assert!(err.contains("Unsupported model type"), "xml: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "RelationshipScoreFactory.get_relationship_score",
            "-s",
            "ada",
            "-S",
            "bob",
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg refusal");
    assert!(err.contains("chart-data model"), "svg: {err}");

    // Missing constructor parameters retain their qualified callable and names.
    let (_, err, code) = run(
        &[
            "call",
            "HouseComparisonFactory.get_house_comparison",
            "-s",
            "ada",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing -S");
    assert!(
        err.contains(
            "HouseComparisonFactory.__init__() missing 1 required positional argument: 'second_subject'"
        ),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "RelationshipScoreFactory.get_relationship_score",
            "-S",
            "bob",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing -s");
    assert!(
        err.contains(
            "RelationshipScoreFactory.__init__() missing 1 required positional argument: 'first_subject'"
        ),
        "stderr: {err}"
    );

    // Unknown init keys name the merged known set; bad point names refuse
    // through the same parser the direct command uses.
    let (_, err, code) = run(
        &[
            "call",
            "HouseComparisonFactory.get_house_comparison",
            "-s",
            "ada",
            "-S",
            "bob",
            "--param",
            "bogus=1",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown param");
    assert!(
        err.contains("(known: active_points, first_subject, second_subject)"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "HouseComparisonFactory.get_house_comparison",
            "-s",
            "ada",
            "-S",
            "bob",
            "--param",
            "active_points=Sun,Nope",
        ],
        &store,
    );
    assert_eq!(code, 4, "bad point");
    assert!(
        err.contains("'Nope' is not a valid choice"),
        "stderr: {err}"
    );
    // The direct command parses the same flag through its own point
    // parser, so the refusal text differs there — the pinned divergence
    // between `call` coercion and the `technique` flag grammar, not a
    // mirror defect (both refuse exit 4).
    let (_, direct_err, direct_code) = run(
        &[
            "technique",
            "house-comparison",
            "-s",
            "ada",
            "-S",
            "bob",
            "--planets",
            "Sun,Nope",
        ],
        &store,
    );
    assert_eq!(direct_code, 4, "direct bad point");
    assert!(
        direct_err.contains("is not a valid astrological point"),
        "direct stderr: {direct_err}"
    );
}

/// The stored subject's Julian day, read off `natal -f json` (the recipe
/// file carries inputs only; the computed subject carries the instant the
/// heliacal searches start from).
fn subject_julian_day(store: &std::path::Path) -> String {
    let (out, err, code) = run(&["natal", "-s", "ada", "-f", "json"], store);
    assert_eq!(code, 0, "natal json: {err}");
    let marker = "\"julian_day\":";
    let start = out.find(marker).expect("natal json carries julian_day") + marker.len();
    let rest = out[start..].trim_start();
    let end = rest
        .find(|c: char| {
            !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+' || c == 'e' || c == 'E')
        })
        .unwrap_or(rest.len());
    rest[..end].to_owned()
}

#[test]
fn call_heliacal_targets_match_direct_commands() {
    let store = seeded_store("heliacal");
    let jd = subject_julian_day(&store);
    let moment = format!("julian_day={jd}");
    // Same search backend over the same instant and birthplace: `call`
    // matches `technique heliacal` byte-for-byte in both formats, on
    // defaults and on explicit count/planets.
    for (called, direct) in [
        (
            vec![
                "call",
                "HeliacalFactory.search_events",
                "--param",
                moment.as_str(),
                "--param",
                "lat=41.9",
                "--param",
                "lng=12.5",
            ],
            vec!["technique", "heliacal", "-s", "ada"],
        ),
        (
            vec![
                "call",
                "HeliacalFactory.search_events",
                "--param",
                moment.as_str(),
                "--param",
                "lat=41.9",
                "--param",
                "lng=12.5",
                "--param",
                "count=3",
                "--param",
                "planets=Venus,Mars",
                "-f",
                "text",
            ],
            vec![
                "technique",
                "heliacal",
                "-s",
                "ada",
                "--count",
                "3",
                "--planets",
                "Venus,Mars",
                "-f",
                "text",
            ],
        ),
    ] {
        let (called_out, called_err, called_code) = run(&called, &store);
        let (direct_out, direct_err, direct_code) = run(&direct, &store);
        assert_eq!(called_code, 0, "call {}: {called_err}", called[1]);
        assert_eq!(direct_code, 0, "direct {}: {direct_err}", direct[1]);
        assert_eq!(called_out, direct_out, "call matches technique");
    }

    // JSON and CSV spellings of the planet list travel identically, and the
    // Swiss-order `geopos` triple matches the `lat=`/`lng=` keywords.
    let (json_out, json_err, json_code) = run(
        &[
            "call",
            "HeliacalFactory.search_events",
            "--param",
            moment.as_str(),
            "--param",
            "lat=41.9",
            "--param",
            "lng=12.5",
            "--param",
            "count=2",
            "--param",
            "planets=[\"Venus\",\"Mars\"]",
        ],
        &store,
    );
    assert_eq!(json_code, 0, "json list: {json_err}");
    let (csv_out, csv_err, csv_code) = run(
        &[
            "call",
            "HeliacalFactory.search_events",
            "--param",
            moment.as_str(),
            "--param",
            "lat=41.9",
            "--param",
            "lng=12.5",
            "--param",
            "count=2",
            "--param",
            "planets=Venus,Mars",
        ],
        &store,
    );
    assert_eq!(csv_code, 0, "csv list: {csv_err}");
    assert_eq!(json_out, csv_out, "json matches csv");
    let (geo_out, geo_err, geo_code) = run(
        &[
            "call",
            "HeliacalFactory.search_events",
            "--param",
            moment.as_str(),
            "--param",
            "geopos=12.5,41.9,0",
            "--param",
            "count=1",
        ],
        &store,
    );
    assert_eq!(geo_code, 0, "geopos: {geo_err}");
    let (kw_out, kw_err, kw_code) = run(
        &[
            "call",
            "HeliacalFactory.search_events",
            "--param",
            moment.as_str(),
            "--param",
            "lat=41.9",
            "--param",
            "lng=12.5",
            "--param",
            "altitude=0",
            "--param",
            "count=1",
        ],
        &store,
    );
    assert_eq!(kw_code, 0, "keywords: {kw_err}");
    assert_eq!(geo_out, kw_out, "geopos matches lat/lng");

    // The single-rising search runs over the same backend (no direct
    // command mirrors it; the payload shape is the pinned `_emit` one).
    let (out, err, code) = run(
        &[
            "call",
            "HeliacalFactory.next_heliacal_rising",
            "--param",
            moment.as_str(),
            "--param",
            "planet_name_or_star=Venus",
            "--param",
            "lat=41.9",
            "--param",
            "lng=12.5",
        ],
        &store,
    );
    assert_eq!(code, 0, "rising: {err}");
    assert!(out.contains("\"planet_name\": \"Venus\""), "payload: {out}");

    // The constructor forwards the native ephemeris directory setter. For
    // LibEphemeris this configures JPL/SPK lookup, preserving selected LEB data.
    let ephe = format!("ephe_path={}", store.display());
    let (out, err, code) = run(
        &[
            "call",
            "HeliacalFactory.search_events",
            "--param",
            moment.as_str(),
            "--param",
            "lat=41.9",
            "--param",
            "lng=12.5",
            "--param",
            "count=1",
            "--param",
            ephe.as_str(),
        ],
        &store,
    );
    assert_eq!(code, 0, "ephe_path: {err}");
    assert!(out.contains("planet_name"), "payload: {out}");

    // Neither payload has a `to_context` arm, so `xml` names the pinned
    // refusal (exit 4) and `svg` the chart-model refusal (exit 5).
    for (target, extra, refusal) in [
        (
            "HeliacalFactory.search_events",
            "count=1",
            "Unsupported model type: list",
        ),
        (
            "HeliacalFactory.next_heliacal_rising",
            "planet_name_or_star=Venus",
            "Unsupported model type: HeliacalEventModel",
        ),
    ] {
        let (_, err, code) = run(
            &[
                "call",
                target,
                "--param",
                moment.as_str(),
                "--param",
                "lat=41.9",
                "--param",
                "lng=12.5",
                "--param",
                extra,
                "-f",
                "xml",
            ],
            &store,
        );
        assert_eq!(code, 4, "{target} xml");
        assert!(err.contains(refusal), "{target}: {err}");
        let (_, err, code) = run(
            &[
                "call",
                target,
                "--param",
                moment.as_str(),
                "--param",
                "lat=41.9",
                "--param",
                "lng=12.5",
                "--param",
                extra,
                "-f",
                "svg",
            ],
            &store,
        );
        assert_eq!(code, 5, "{target} svg");
        assert!(err.contains("chart-data model"), "{target}: {err}");
    }

    // Missing required params name the parameter, `-s` is refused on the
    // subject-free searches, and unknown keys name the merged known set.
    let (_, err, code) = run(
        &[
            "call",
            "HeliacalFactory.search_events",
            "--param",
            "lat=41.9",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing julian_day");
    assert!(
        err.contains(
            "HeliacalFactory.search_events() missing 1 required positional argument: 'julian_day'"
        ),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "HeliacalFactory.next_heliacal_rising",
            "--param",
            moment.as_str(),
            "--param",
            "lat=41.9",
            "--param",
            "lng=12.5",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing body");
    assert!(
        err.contains("HeliacalFactory.next_heliacal_rising() missing 1 required positional argument: 'planet_name_or_star'"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "HeliacalFactory.search_events",
            "--param",
            moment.as_str(),
            "-s",
            "ada",
        ],
        &store,
    );
    assert_eq!(code, 4, "no -s");
    assert!(err.contains("has no subject parameter"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "HeliacalFactory.search_events",
            "--param",
            moment.as_str(),
            "--param",
            "bogus=1",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown param");
    assert!(
        err.contains("(known: altitude, atmo, count, ephe_path, event_types, geopos, julian_day, lat, lng, observer, planets)"),
        "stderr: {err}"
    );
}

#[test]
fn call_occultation_targets_match_sky_over_the_binary() {
    let store = seeded_store("occultation");
    let jd = subject_julian_day(&store);
    let moment = format!("julian_day={jd}");
    // Same search backend over the same instant, body and birthplace:
    // the local `call` matches `sky occultations` byte-for-byte in both
    // formats, on defaults and on an explicit count.
    for (called, direct) in [
        (
            vec![
                "call",
                "OccultationFactory.search_local",
                "--param",
                moment.as_str(),
                "--param",
                "planet_id=Venus",
                "--param",
                "lat=41.9",
                "--param",
                "lng=12.5",
            ],
            vec!["sky", "occultations", "-s", "ada", "--planet", "Venus"],
        ),
        (
            vec![
                "call",
                "OccultationFactory.search_local",
                "--param",
                moment.as_str(),
                "--param",
                "planet_id=Venus",
                "--param",
                "lat=41.9",
                "--param",
                "lng=12.5",
                "--param",
                "count=2",
                "-f",
                "text",
            ],
            vec![
                "sky",
                "occultations",
                "-s",
                "ada",
                "--planet",
                "Venus",
                "--count",
                "2",
                "-f",
                "text",
            ],
        ),
    ] {
        let (called_out, called_err, called_code) = run(&called, &store);
        let (direct_out, direct_err, direct_code) = run(&direct, &store);
        assert_eq!(called_code, 0, "call {}: {called_err}", called[1]);
        assert_eq!(direct_code, 0, "direct {}: {direct_err}", direct[1]);
        assert_eq!(called_out, direct_out, "call matches sky");
    }

    // The global search has no direct command (sky always lends the
    // profile coordinates); a raw Swiss body number reaches the same
    // search as the name over the shared backend.
    let (named_out, named_err, named_code) = run(
        &[
            "call",
            "OccultationFactory.search_global",
            "--param",
            moment.as_str(),
            "--param",
            "planet_id=Venus",
            "--param",
            "count=2",
        ],
        &store,
    );
    assert_eq!(named_code, 0, "global: {named_err}");
    assert!(
        named_out.contains("\"planet_name\": \"Venus\""),
        "payload: {named_out}"
    );
    let (id_out, id_err, id_code) = run(
        &[
            "call",
            "OccultationFactory.search_global",
            "--param",
            moment.as_str(),
            "--param",
            "planet_id=3",
            "--param",
            "count=2",
        ],
        &store,
    );
    assert_eq!(id_code, 0, "id: {id_err}");
    assert_eq!(id_out, named_out, "id matches name");

    // Neither payload has a `to_context` arm, so `xml` names the pinned
    // refusal (exit 4) and `svg` the chart-model refusal (exit 5).
    let (_, err, code) = run(
        &[
            "call",
            "OccultationFactory.search_local",
            "--param",
            moment.as_str(),
            "--param",
            "planet_id=Venus",
            "--param",
            "lat=41.9",
            "--param",
            "lng=12.5",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "xml");
    assert!(err.contains("Unsupported model type: list"), "xml: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "OccultationFactory.search_global",
            "--param",
            moment.as_str(),
            "--param",
            "planet_id=Venus",
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg");
    assert!(err.contains("chart-data model"), "svg: {err}");

    // Missing required params name the parameter, `-s` is refused on the
    // subject-free searches, and unknown bodies, bad coordinates and bad
    // counts refuse as invalid input.
    let (_, err, code) = run(
        &[
            "call",
            "OccultationFactory.search_global",
            "--param",
            moment.as_str(),
        ],
        &store,
    );
    assert_eq!(code, 4, "missing planet");
    assert!(
        err.contains(
            "OccultationFactory.search_global() missing 1 required positional argument: 'planet_id'"
        ),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "OccultationFactory.search_local",
            "--param",
            moment.as_str(),
            "--param",
            "planet_id=Venus",
            "--param",
            "lat=41.9",
            "--param",
            "lng=12.5",
            "-s",
            "ada",
        ],
        &store,
    );
    assert_eq!(code, 4, "no -s");
    assert!(err.contains("has no subject parameter"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "OccultationFactory.search_global",
            "--param",
            moment.as_str(),
            "--param",
            "planet_id=Vulcan",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown name");
    assert!(err.contains("Unknown planet name"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "OccultationFactory.search_local",
            "--param",
            moment.as_str(),
            "--param",
            "planet_id=Venus",
            "--param",
            "lat=41.9",
            "--param",
            "bogus=1",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown param");
    assert!(
        err.contains("(known: count, julian_day, lat, lng, planet_id)"),
        "stderr: {err}"
    );
}

#[test]
fn call_eclipse_targets_match_sky_over_the_binary() {
    let store = seeded_store("eclipse");
    // Same search backend over the same years and birthplace: `call`
    // matches `sky eclipses` byte-for-byte in both formats, local
    // (defaults and explicit count), global and sidereal.
    for (called, direct) in [
        (
            vec![
                "call",
                "EclipseFactory.search_from_location",
                "--param",
                "lat=41.9",
                "--param",
                "lng=12.5",
                "--param",
                "start_year=2026",
                "--param",
                "count=2",
            ],
            vec![
                "sky",
                "eclipses",
                "--lat",
                "41.9",
                "--lng",
                "12.5",
                "--start-year",
                "2026",
                "--count",
                "2",
            ],
        ),
        (
            vec![
                "call",
                "EclipseFactory.search_from_location",
                "--param",
                "lat=41.9",
                "--param",
                "lng=12.5",
                "--param",
                "start_year=2026",
                "--param",
                "count=2",
                "-f",
                "text",
            ],
            vec![
                "sky",
                "eclipses",
                "--lat",
                "41.9",
                "--lng",
                "12.5",
                "--start-year",
                "2026",
                "--count",
                "2",
                "-f",
                "text",
            ],
        ),
        (
            vec![
                "call",
                "EclipseFactory.search_global",
                "--param",
                "start_year=2026",
                "--param",
                "count=2",
            ],
            vec!["sky", "eclipses", "--start-year", "2026", "--count", "2"],
        ),
        (
            vec![
                "call",
                "EclipseFactory.search_global",
                "--param",
                "start_year=2026",
                "--param",
                "count=1",
                "--param",
                "zodiac_type=Sidereal",
                "--param",
                "sidereal_mode=LAHIRI",
            ],
            vec![
                "sky",
                "eclipses",
                "--start-year",
                "2026",
                "--count",
                "1",
                "--zodiac",
                "Sidereal",
                "--sidereal-mode",
                "LAHIRI",
            ],
        ),
    ] {
        let (called_out, called_err, called_code) = run(&called, &store);
        let (direct_out, direct_err, direct_code) = run(&direct, &store);
        assert_eq!(called_code, 0, "call {}: {called_err}", called[1]);
        assert_eq!(direct_code, 0, "direct {}: {direct_err}", direct[1]);
        assert_eq!(called_out, direct_out, "call matches sky");
    }

    // The payload names the pinned refusal for `xml` (exit 4) and the
    // chart-model refusal for `svg` (exit 5), like `sky eclipses`.
    let (_, err, code) = run(
        &[
            "call",
            "EclipseFactory.search_global",
            "--param",
            "start_year=2026",
            "--param",
            "count=2",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "xml");
    assert!(
        err.contains("Unsupported model type: EclipseSearchResultModel"),
        "xml: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "EclipseFactory.search_from_location",
            "--param",
            "lat=41.9",
            "--param",
            "lng=12.5",
            "--param",
            "start_year=2026",
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg");
    assert!(err.contains("chart-data model"), "svg: {err}");

    // Missing required coordinates name the parameter, `-s` is refused
    // on the subject-free searches, and bad counts, bad coordinates,
    // unknown params and the pinned zodiac refusals are invalid input.
    let (_, err, code) = run(
        &[
            "call",
            "EclipseFactory.search_from_location",
            "--param",
            "lng=12.5",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing lat");
    assert!(
        err.contains(
            "EclipseFactory.search_from_location() missing 1 required positional argument: 'lat'"
        ),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "EclipseFactory.search_global",
            "--param",
            "start_year=2026",
            "-s",
            "ada",
        ],
        &store,
    );
    assert_eq!(code, 4, "no -s");
    assert!(err.contains("has no subject parameter"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "EclipseFactory.search_global",
            "--param",
            "start_year=2026",
            "--param",
            "count=-1",
        ],
        &store,
    );
    assert_eq!(code, 4, "count");
    assert!(err.contains("count must be non-negative"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "EclipseFactory.search_from_location",
            "--param",
            "lat=91.0",
            "--param",
            "lng=12.5",
        ],
        &store,
    );
    assert_eq!(code, 4, "latitude");
    assert!(err.contains("out of range"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "EclipseFactory.search_global",
            "--param",
            "start_year=2026",
            "--param",
            "bogus=1",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown param");
    assert!(
        err.contains("(known: count, sidereal_mode, start_year, zodiac_type)"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "EclipseFactory.search_global",
            "--param",
            "zodiac_type=Sidereal",
            "--param",
            "sidereal_mode=USER",
        ],
        &store,
    );
    assert_eq!(code, 4, "USER mode");
    assert!(
        err.contains("EclipseFactory does not accept"),
        "stderr: {err}"
    );
}

#[test]
fn call_lunation_targets_match_sky_over_the_binary() {
    let store = seeded_store("lunation");
    // Same scan backend over the same range: `call` matches
    // `sky lunations` byte-for-byte in both formats, on defaults, on a
    // phases subset (CSV spelling, like the heliacal planet lists) and
    // under a sidereal zodiac.
    for (called, direct) in [
        (
            vec![
                "call",
                "LunationFinderFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-03-01",
            ],
            vec![
                "sky",
                "lunations",
                "--from",
                "2026-01-01",
                "--to",
                "2026-03-01",
            ],
        ),
        (
            vec![
                "call",
                "LunationFinderFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-03-01",
                "-f",
                "text",
            ],
            vec![
                "sky",
                "lunations",
                "--from",
                "2026-01-01",
                "--to",
                "2026-03-01",
                "-f",
                "text",
            ],
        ),
        (
            vec![
                "call",
                "LunationFinderFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-03-01",
                "--param",
                "phases=new,full",
            ],
            vec![
                "sky",
                "lunations",
                "--from",
                "2026-01-01",
                "--to",
                "2026-03-01",
                "--phase",
                "new,full",
            ],
        ),
        (
            vec![
                "call",
                "LunationFinderFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-03-01",
                "--param",
                "zodiac_type=Sidereal",
                "--param",
                "sidereal_mode=LAHIRI",
            ],
            vec![
                "sky",
                "lunations",
                "--from",
                "2026-01-01",
                "--to",
                "2026-03-01",
                "--zodiac",
                "Sidereal",
                "--sidereal-mode",
                "LAHIRI",
            ],
        ),
    ] {
        let (called_out, called_err, called_code) = run(&called, &store);
        let (direct_out, direct_err, direct_code) = run(&direct, &store);
        assert_eq!(called_code, 0, "call {}: {called_err}", called[1]);
        assert_eq!(direct_code, 0, "direct {}: {direct_err}", direct[1]);
        assert_eq!(called_out, direct_out, "call matches sky");
    }

    // The payload names the pinned refusal for `xml` (exit 4) and the
    // chart-model refusal for `svg` (exit 5), like `sky lunations`.
    let (_, err, code) = run(
        &[
            "call",
            "LunationFinderFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-03-01",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "xml");
    assert!(
        err.contains("Unsupported model type: LunationsCollectionModel"),
        "xml: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "LunationFinderFactory.from_julian_day",
            "--param",
            "start_jd=2461000.0",
            "--param",
            "end_jd=2461030.0",
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg");
    assert!(err.contains("chart-data model"), "svg: {err}");

    // Missing required bounds name the parameter, `-s` is refused on the
    // subject-free searches, and unknown phases/params keep their roles.
    // Malformed bounds raise KerykeionException (exit 5); zodiac checks stay separate.
    let (_, err, code) = run(
        &[
            "call",
            "LunationFinderFactory.from_iso_range",
            "--param",
            "end_date=2026-03-01",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing start_date");
    assert!(
        err.contains("LunationFinderFactory.from_iso_range() missing 1 required positional argument: 'start_date'"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "LunationFinderFactory.from_julian_day",
            "--param",
            "start_jd=2461000.0",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing end_jd");
    assert!(
        err.contains("LunationFinderFactory.from_julian_day() missing 1 required positional argument: 'end_jd'"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "LunationFinderFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-03-01",
            "-s",
            "ada",
        ],
        &store,
    );
    assert_eq!(code, 4, "no -s");
    assert!(err.contains("has no subject parameter"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "LunationFinderFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-03-01",
            "--param",
            "phases=bogus",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown phase");
    assert!(err.contains("Unknown phase names: bogus"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "LunationFinderFactory.from_iso_range",
            "--param",
            "start_date=not-a-date",
            "--param",
            "end_date=2026-03-01",
        ],
        &store,
    );
    assert_eq!(code, 5, "bad iso");
    assert!(
        err.contains("Invalid ISO date/datetime for lunation range"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "LunationFinderFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-03-01",
            "--param",
            "bogus=1",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown param");
    assert!(
        err.contains("(known: end_date, phases, sidereal_mode, start_date, zodiac_type)"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "LunationFinderFactory.from_julian_day",
            "--param",
            "start_jd=2461000.0",
            "--param",
            "end_jd=2461030.0",
            "--param",
            "zodiac_type=Sidereal",
            "--param",
            "sidereal_mode=USER",
        ],
        &store,
    );
    assert_eq!(code, 5, "USER mode");
    assert!(
        err.contains("LunationFinderFactory does not accept"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "LunationFinderFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-03-01",
            "--param",
            "zodiac_type=Sidereal",
        ],
        &store,
    );
    assert_eq!(code, 5, "mode required");
    assert!(err.contains("sidereal_mode is required"), "stderr: {err}");
}

#[test]
fn call_station_targets_match_sky_over_the_binary() {
    let store = seeded_store("stations");
    // Same scan backend over the same range: `call` matches
    // `sky stations` byte-for-byte in both formats, on defaults, on a
    // planets subset (CSV spelling, like the lunation phase lists), on
    // the periods switch and under a sidereal zodiac.
    for (called, direct) in [
        (
            vec![
                "call",
                "RetrogradeStationFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
            ],
            vec![
                "sky",
                "stations",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
            ],
        ),
        (
            vec![
                "call",
                "RetrogradeStationFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
                "-f",
                "text",
            ],
            vec![
                "sky",
                "stations",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
                "-f",
                "text",
            ],
        ),
        (
            vec![
                "call",
                "RetrogradeStationFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
                "--param",
                "planets=Mercury",
            ],
            vec![
                "sky",
                "stations",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
                "--planets",
                "Mercury",
            ],
        ),
        (
            vec![
                "call",
                "RetrogradeStationFactory.retrograde_periods_from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
            ],
            vec![
                "sky",
                "stations",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
                "--periods",
            ],
        ),
        (
            vec![
                "call",
                "RetrogradeStationFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
                "--param",
                "zodiac_type=Sidereal",
                "--param",
                "sidereal_mode=LAHIRI",
            ],
            vec![
                "sky",
                "stations",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
                "--zodiac",
                "Sidereal",
                "--sidereal-mode",
                "LAHIRI",
            ],
        ),
    ] {
        let (called_out, called_err, called_code) = run(&called, &store);
        let (direct_out, direct_err, direct_code) = run(&direct, &store);
        assert_eq!(called_code, 0, "call {}: {called_err}", called[1]);
        assert_eq!(direct_code, 0, "direct {}: {direct_err}", direct[1]);
        assert_eq!(called_out, direct_out, "call matches sky");
    }

    // The payloads name the pinned refusal for `xml` (exit 4) and the
    // chart-model refusal for `svg` (exit 5), like `sky stations`.
    let (_, err, code) = run(
        &[
            "call",
            "RetrogradeStationFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "xml");
    assert!(
        err.contains("Unsupported model type: RetrogradeStationsCollectionModel"),
        "xml: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "RetrogradeStationFactory.retrograde_periods_from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "periods xml");
    assert!(
        err.contains("Unsupported model type: RetrogradePeriodsCollectionModel"),
        "xml: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "RetrogradeStationFactory.from_julian_day",
            "--param",
            "start_jd=2461000.0",
            "--param",
            "end_jd=2461100.0",
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg");
    assert!(err.contains("chart-data model"), "svg: {err}");

    // Missing required bounds name the parameter, `-s` is refused on the
    // subject-free searches, and unknown planets, malformed bounds, unknown
    // params and the pinned zodiac refusals are invalid input.
    let (_, err, code) = run(
        &[
            "call",
            "RetrogradeStationFactory.from_iso_range",
            "--param",
            "end_date=2026-04-01",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing start_date");
    assert!(
        err.contains("RetrogradeStationFactory.from_iso_range() missing 1 required positional argument: 'start_date'"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "RetrogradeStationFactory.from_julian_day",
            "--param",
            "start_jd=2461000.0",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing end_jd");
    assert!(
        err.contains("RetrogradeStationFactory.from_julian_day() missing 1 required positional argument: 'end_jd'"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "RetrogradeStationFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "-s",
            "ada",
        ],
        &store,
    );
    assert_eq!(code, 4, "no -s");
    assert!(err.contains("has no subject parameter"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "RetrogradeStationFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "--param",
            "planets=Bogus",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown planet");
    assert!(
        err.contains("Unknown or non-stationing planets: Bogus"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "RetrogradeStationFactory.from_iso_range",
            "--param",
            "start_date=not-a-date",
            "--param",
            "end_date=2026-04-01",
        ],
        &store,
    );
    assert_eq!(code, 4, "bad iso");
    assert!(
        err.contains("Invalid ISO date/datetime for station range"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "RetrogradeStationFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "--param",
            "bogus=1",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown param");
    assert!(
        err.contains("(known: end_date, planets, sidereal_mode, start_date, zodiac_type)"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "RetrogradeStationFactory.from_julian_day",
            "--param",
            "start_jd=2461000.0",
            "--param",
            "end_jd=2461100.0",
            "--param",
            "zodiac_type=Sidereal",
            "--param",
            "sidereal_mode=USER",
        ],
        &store,
    );
    assert_eq!(code, 4, "USER mode");
    assert!(
        err.contains("RetrogradeStationFactory does not accept"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "RetrogradeStationFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "--param",
            "zodiac_type=Sidereal",
        ],
        &store,
    );
    assert_eq!(code, 4, "mode required");
    assert!(err.contains("sidereal_mode is required"), "stderr: {err}");
}

#[test]
fn call_ingress_targets_match_sky_over_the_binary() {
    let store = seeded_store("ingresses");
    // Same scan backend over the same range: `call` matches
    // `sky ingresses` byte-for-byte in both formats, on defaults, on a
    // planets subset (CSV spelling, like the station lists), on the
    // periods switch and under a sidereal zodiac.
    for (called, direct) in [
        (
            vec![
                "call",
                "SignIngressFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
            ],
            vec![
                "sky",
                "ingresses",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
            ],
        ),
        (
            vec![
                "call",
                "SignIngressFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
                "-f",
                "text",
            ],
            vec![
                "sky",
                "ingresses",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
                "-f",
                "text",
            ],
        ),
        (
            vec![
                "call",
                "SignIngressFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
                "--param",
                "planets=Sun",
            ],
            vec![
                "sky",
                "ingresses",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
                "--planets",
                "Sun",
            ],
        ),
        (
            vec![
                "call",
                "SignIngressFactory.sign_periods_from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
            ],
            vec![
                "sky",
                "ingresses",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
                "--periods",
            ],
        ),
        (
            vec![
                "call",
                "SignIngressFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
                "--param",
                "zodiac_type=Sidereal",
                "--param",
                "sidereal_mode=LAHIRI",
            ],
            vec![
                "sky",
                "ingresses",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
                "--zodiac",
                "Sidereal",
                "--sidereal-mode",
                "LAHIRI",
            ],
        ),
    ] {
        let (called_out, called_err, called_code) = run(&called, &store);
        let (direct_out, direct_err, direct_code) = run(&direct, &store);
        assert_eq!(called_code, 0, "call {}: {called_err}", called[1]);
        assert_eq!(direct_code, 0, "direct {}: {direct_err}", direct[1]);
        assert_eq!(called_out, direct_out, "call matches sky");
    }

    // The payloads name the pinned refusal for `xml` (exit 4) and the
    // chart-model refusal for `svg` (exit 5), like `sky ingresses`.
    let (_, err, code) = run(
        &[
            "call",
            "SignIngressFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "xml");
    assert!(
        err.contains("Unsupported model type: SignIngressesCollectionModel"),
        "xml: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "SignIngressFactory.sign_periods_from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "periods xml");
    assert!(
        err.contains("Unsupported model type: SignPeriodsCollectionModel"),
        "xml: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "SignIngressFactory.from_julian_day",
            "--param",
            "start_jd=2461000.0",
            "--param",
            "end_jd=2461100.0",
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg");
    assert!(err.contains("chart-data model"), "svg: {err}");

    // Missing required bounds name the parameter, `-s` is refused on the
    // subject-free searches, and unknown planets, malformed bounds, unknown
    // params and the pinned zodiac refusals are invalid input.
    let (_, err, code) = run(
        &[
            "call",
            "SignIngressFactory.from_iso_range",
            "--param",
            "end_date=2026-04-01",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing start_date");
    assert!(
        err.contains("SignIngressFactory.from_iso_range() missing 1 required positional argument: 'start_date'"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "SignIngressFactory.from_julian_day",
            "--param",
            "start_jd=2461000.0",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing end_jd");
    assert!(
        err.contains(
            "SignIngressFactory.from_julian_day() missing 1 required positional argument: 'end_jd'"
        ),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "SignIngressFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "-s",
            "ada",
        ],
        &store,
    );
    assert_eq!(code, 4, "no -s");
    assert!(err.contains("has no subject parameter"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "SignIngressFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "--param",
            "planets=Bogus",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown planet");
    assert!(err.contains("Unknown planets: Bogus"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "SignIngressFactory.from_iso_range",
            "--param",
            "start_date=not-a-date",
            "--param",
            "end_date=2026-04-01",
        ],
        &store,
    );
    assert_eq!(code, 4, "bad iso");
    assert!(
        err.contains("Invalid ISO date/datetime for ingress range"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "SignIngressFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "--param",
            "bogus=1",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown param");
    assert!(
        err.contains("(known: end_date, planets, sidereal_mode, start_date, zodiac_type)"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "SignIngressFactory.from_julian_day",
            "--param",
            "start_jd=2461000.0",
            "--param",
            "end_jd=2461100.0",
            "--param",
            "zodiac_type=Sidereal",
            "--param",
            "sidereal_mode=USER",
        ],
        &store,
    );
    assert_eq!(code, 4, "USER mode");
    assert!(
        err.contains("SignIngressFactory does not accept"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "SignIngressFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "--param",
            "zodiac_type=Sidereal",
        ],
        &store,
    );
    assert_eq!(code, 4, "mode required");
    assert!(err.contains("sidereal_mode is required"), "stderr: {err}");
}

#[test]
fn call_mundane_targets_match_sky_over_the_binary() {
    let store = seeded_store("mundane");
    // Same scan backend over the same range: `call` matches
    // `sky mundane` byte-for-byte in both formats, on defaults, on a
    // points subset (CSV spelling over the pinned `points` name), on an
    // aspects subset and under a sidereal zodiac.
    for (called, direct) in [
        (
            vec![
                "call",
                "MundaneAspectFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
            ],
            vec![
                "sky",
                "mundane",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
            ],
        ),
        (
            vec![
                "call",
                "MundaneAspectFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
                "-f",
                "text",
            ],
            vec![
                "sky",
                "mundane",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
                "-f",
                "text",
            ],
        ),
        (
            vec![
                "call",
                "MundaneAspectFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
                "--param",
                "points=Sun,Mars",
            ],
            vec![
                "sky",
                "mundane",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
                "--planets",
                "Sun,Mars",
            ],
        ),
        (
            vec![
                "call",
                "MundaneAspectFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
                "--param",
                "aspects=conjunction",
            ],
            vec![
                "sky",
                "mundane",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
                "--aspects",
                "conjunction",
            ],
        ),
        (
            vec![
                "call",
                "MundaneAspectFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-04-01",
                "--param",
                "zodiac_type=Sidereal",
                "--param",
                "sidereal_mode=LAHIRI",
            ],
            vec![
                "sky",
                "mundane",
                "--from",
                "2026-01-01",
                "--to",
                "2026-04-01",
                "--zodiac",
                "Sidereal",
                "--sidereal-mode",
                "LAHIRI",
            ],
        ),
    ] {
        let (called_out, called_err, called_code) = run(&called, &store);
        let (direct_out, direct_err, direct_code) = run(&direct, &store);
        assert_eq!(called_code, 0, "call {}: {called_err}", called[1]);
        assert_eq!(direct_code, 0, "direct {}: {direct_err}", direct[1]);
        assert_eq!(called_out, direct_out, "call matches sky");
    }

    // The payloads name the pinned refusal for `xml` (exit 4) and the
    // chart-model refusal for `svg` (exit 5), like `sky mundane`.
    let (_, err, code) = run(
        &[
            "call",
            "MundaneAspectFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "xml");
    assert!(
        err.contains("Unsupported model type: MundaneAspectsCollectionModel"),
        "xml: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "MundaneAspectFactory.from_julian_day",
            "--param",
            "start_jd=2461000.0",
            "--param",
            "end_jd=2461100.0",
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg");
    assert!(err.contains("chart-data model"), "svg: {err}");

    // Missing required bounds name the parameter, `-s` is refused on the
    // subject-free searches, and unknown points/aspects/params keep their roles.
    // Malformed bounds raise KerykeionException (exit 5); zodiac checks stay separate.
    let (_, err, code) = run(
        &[
            "call",
            "MundaneAspectFactory.from_iso_range",
            "--param",
            "end_date=2026-04-01",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing start_date");
    assert!(
        err.contains("MundaneAspectFactory.from_iso_range() missing 1 required positional argument: 'start_date'"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "MundaneAspectFactory.from_julian_day",
            "--param",
            "start_jd=2461000.0",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing end_jd");
    assert!(
        err.contains("MundaneAspectFactory.from_julian_day() missing 1 required positional argument: 'end_jd'"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "MundaneAspectFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "-s",
            "ada",
        ],
        &store,
    );
    assert_eq!(code, 4, "no -s");
    assert!(err.contains("has no subject parameter"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "MundaneAspectFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "--param",
            "points=Bogus",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown point");
    assert!(err.contains("Unknown points: Bogus"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "MundaneAspectFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "--param",
            "aspects=Bogus",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown aspect");
    assert!(err.contains("Unknown aspects: Bogus"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "MundaneAspectFactory.from_iso_range",
            "--param",
            "start_date=not-a-date",
            "--param",
            "end_date=2026-04-01",
        ],
        &store,
    );
    assert_eq!(code, 5, "bad iso");
    assert!(
        err.contains("Invalid ISO date/datetime for mundane aspect range"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "MundaneAspectFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "--param",
            "bogus=1",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown param");
    assert!(
        err.contains("(known: aspects, end_date, points, sidereal_mode, start_date, zodiac_type)"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "MundaneAspectFactory.from_julian_day",
            "--param",
            "start_jd=2461000.0",
            "--param",
            "end_jd=2461100.0",
            "--param",
            "zodiac_type=Sidereal",
            "--param",
            "sidereal_mode=USER",
        ],
        &store,
    );
    assert_eq!(code, 5, "USER mode");
    assert!(
        err.contains("MundaneAspectFactory does not accept"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "MundaneAspectFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-04-01",
            "--param",
            "zodiac_type=Sidereal",
        ],
        &store,
    );
    assert_eq!(code, 5, "mode required");
    assert!(err.contains("sidereal_mode is required"), "stderr: {err}");
}

#[test]
fn call_phenomena_targets_match_sky_over_the_binary() {
    let store = seeded_store("phenomena");
    // Same factory over the same backend: `call` matches `sky phenomena`
    // byte-for-byte in both formats, on defaults and on a planets subset
    // (CSV over the pinned `planets` name both sides).
    for (called, direct) in [
        (
            vec![
                "call",
                "PlanetaryPhenomenaFactory.from_subject",
                "-s",
                "ada",
            ],
            vec!["sky", "phenomena", "-s", "ada"],
        ),
        (
            vec![
                "call",
                "PlanetaryPhenomenaFactory.from_subject",
                "-s",
                "ada",
                "-f",
                "text",
            ],
            vec!["sky", "phenomena", "-s", "ada", "-f", "text"],
        ),
        (
            vec![
                "call",
                "PlanetaryPhenomenaFactory.from_subject",
                "-s",
                "ada",
                "--param",
                "planets=Mars,Venus",
            ],
            vec!["sky", "phenomena", "-s", "ada", "--planets", "Mars,Venus"],
        ),
    ] {
        let (called_out, called_err, called_code) = run(&called, &store);
        let (direct_out, direct_err, direct_code) = run(&direct, &store);
        assert_eq!(called_code, 0, "call {}: {called_err}", called[1]);
        assert_eq!(direct_code, 0, "direct {}: {direct_err}", direct[1]);
        assert_eq!(called_out, direct_out, "call matches sky");
    }

    // The Julian-day search over the subject's own moment replays the same
    // phenomena with the pinned empty `iso_datetime` (like the pin).
    let jd = subject_julian_day(&store);
    let moment = format!("julian_day={jd}");
    let (called_out, called_err, called_code) = run(
        &[
            "call",
            "PlanetaryPhenomenaFactory.from_julian_day",
            "--param",
            &moment,
            "--param",
            "planets=Mars,Venus",
        ],
        &store,
    );
    assert_eq!(called_code, 0, "jd: {called_err}");
    let (direct_out, direct_err, direct_code) = run(
        &["sky", "phenomena", "-s", "ada", "--planets", "Mars,Venus"],
        &store,
    );
    assert_eq!(direct_code, 0, "sky: {direct_err}");
    let phenomena = |payload: &str| {
        let marker = "\"phenomena\":";
        let mut rest = payload
            .find(marker)
            .map(|start| &payload[start + marker.len()..])
            .expect("payload carries phenomena");
        rest = rest.trim_start_matches(|c: char| c != '[');
        let mut depth = 0i32;
        let mut end = 0usize;
        for (index, char) in rest.char_indices() {
            match char {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        end = index + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        assert!(end > 0, "phenomena array closes");
        rest[..end].to_owned()
    };
    assert!(
        called_out.contains("\"iso_datetime\": \"\""),
        "jd search carries no clock: {called_out}"
    );
    assert_eq!(
        phenomena(&called_out),
        phenomena(&direct_out),
        "jd search replays the subject moment"
    );

    // The payload names the pinned refusal for `xml` (exit 4) and the
    // chart-model refusal for `svg` (exit 5), like `sky phenomena`.
    let (_, err, code) = run(
        &[
            "call",
            "PlanetaryPhenomenaFactory.from_subject",
            "-s",
            "ada",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "xml");
    assert!(
        err.contains("Unsupported model type: PlanetaryPhenomenaCollectionModel"),
        "xml: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "PlanetaryPhenomenaFactory.from_julian_day",
            "--param",
            &moment,
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg");
    assert!(err.contains("chart-data model"), "svg: {err}");

    // A missing Julian day, a missing `-s`, a `-s` on the subject-free
    // search, an unknown planet, a thresholds model document and an
    // unknown `--param` are invalid input.
    let (_, err, code) = run(
        &["call", "PlanetaryPhenomenaFactory.from_julian_day"],
        &store,
    );
    assert_eq!(code, 4, "missing julian_day");
    assert!(
        err.contains("PlanetaryPhenomenaFactory.from_julian_day() missing 1 required positional argument: 'julian_day'"),
        "stderr: {err}"
    );
    let (_, err, code) = run(&["call", "PlanetaryPhenomenaFactory.from_subject"], &store);
    assert_eq!(code, 4, "missing -s");
    assert!(err.contains("PlanetaryPhenomenaFactory.from_subject() missing 1 required positional argument: 'subject'"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "PlanetaryPhenomenaFactory.from_julian_day",
            "--param",
            &moment,
            "-s",
            "ada",
        ],
        &store,
    );
    assert_eq!(code, 4, "no -s");
    assert!(err.contains("has no subject parameter"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "PlanetaryPhenomenaFactory.from_subject",
            "-s",
            "ada",
            "--param",
            "planets=Bogus",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown planet");
    assert!(err.contains("Unknown planets: Bogus"), "stderr: {err}");
    let thresholds = store.join("thresholds.json");
    std::fs::write(
        &thresholds,
        r#"{"cazimi_deg": 0.2, "combust_deg": 8.0, "under_beams_deg": 16.0}"#,
    )
    .expect("thresholds fixture");
    let (out, err, code) = run(
        &[
            "call",
            "PlanetaryPhenomenaFactory.from_subject",
            "-s",
            "ada",
            "--param",
            &format!("solar_phase_thresholds={}", thresholds.display()),
        ],
        &store,
    );
    assert_eq!(code, 0, "thresholds doc: {err}");
    assert!(
        out.contains("\"cazimi_deg\": 0.2"),
        "echoed cut-offs: {out}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "PlanetaryPhenomenaFactory.from_julian_day",
            "--param",
            &moment,
            "--param",
            "bogus=1",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown param");
    assert!(
        err.contains("(known: julian_day, planets, solar_phase_thresholds)"),
        "stderr: {err}"
    );
}

#[test]
fn call_moon_target_matches_analysis_over_the_binary() {
    let store = seeded_store("moon");
    // Same factory over the same backend: `call` matches `moon`
    // byte-for-byte in every agreed spelling (defaults, location flags,
    // text and xml — the overview IS a supported `to_context` type, so
    // xml renders here instead of refusing like every other `call` model).
    for (called, direct) in [
        (
            vec!["call", "MoonPhaseDetailsFactory.from_subject", "-s", "ada"],
            vec!["moon", "-s", "ada"],
        ),
        (
            vec![
                "call",
                "MoonPhaseDetailsFactory.from_subject",
                "-s",
                "ada",
                "-f",
                "text",
            ],
            vec!["moon", "-s", "ada", "-f", "text"],
        ),
        (
            vec![
                "call",
                "MoonPhaseDetailsFactory.from_subject",
                "-s",
                "ada",
                "-f",
                "xml",
            ],
            vec!["moon", "-s", "ada", "-f", "xml"],
        ),
        (
            vec![
                "call",
                "MoonPhaseDetailsFactory.from_subject",
                "-s",
                "ada",
                "--param",
                "using_default_location=true",
                "--param",
                "location_precision=2",
            ],
            vec![
                "moon",
                "-s",
                "ada",
                "--using-default-location",
                "--location-precision",
                "2",
            ],
        ),
    ] {
        let (called_out, called_err, called_code) = run(&called, &store);
        let (direct_out, direct_err, direct_code) = run(&direct, &store);
        assert_eq!(called_code, 0, "call {}: {called_err}", called[1]);
        assert_eq!(direct_code, 0, "direct {}: {direct_err}", direct[0]);
        assert_eq!(called_out, direct_out, "call matches moon");
    }

    // The payload names the chart-model refusal for `svg` (exit 5), like
    // `moon`.
    let (_, err, code) = run(
        &[
            "call",
            "MoonPhaseDetailsFactory.from_subject",
            "-s",
            "ada",
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg");
    assert!(err.contains("chart-data model"), "svg: {err}");

    // A missing `-s`, a `-S` on the single-subject target, an unknown
    // `--param` and a non-integer precision are invalid input.
    let (_, err, code) = run(&["call", "MoonPhaseDetailsFactory.from_subject"], &store);
    assert_eq!(code, 4, "missing -s");
    assert!(err.contains("MoonPhaseDetailsFactory.from_subject() missing 1 required positional argument: 'subject'"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "MoonPhaseDetailsFactory.from_subject",
            "-s",
            "ada",
            "-S",
            "bob",
        ],
        &store,
    );
    assert_eq!(code, 4, "no -S");
    assert!(err.contains("-S is not used here"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "MoonPhaseDetailsFactory.from_subject",
            "-s",
            "ada",
            "--param",
            "bogus=1",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown param");
    assert!(
        err.contains("(known: location_precision, subject, using_default_location)"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "MoonPhaseDetailsFactory.from_subject",
            "-s",
            "ada",
            "--param",
            "location_precision=many",
        ],
        &store,
    );
    assert_eq!(code, 4, "bad precision");
    assert!(err.contains("invalid literal for int()"), "stderr: {err}");
}

#[test]
fn call_sun_times_and_hours_match_sky_over_the_binary() {
    let store = seeded_store("sun-hours");
    // Same factory over the same backend: `call` matches `sky sun-times`
    // and `sky hours` byte-for-byte in both formats, on defaults (the
    // hours minute) and under explicit clock times.
    for (called, direct) in [
        (
            vec![
                "call",
                "SunTimesFactory.from_date",
                "--param",
                "year=2024",
                "--param",
                "month=6",
                "--param",
                "day=1",
                "--param",
                "latitude=41.9",
                "--param",
                "longitude=12.5",
                "--param",
                "tz_str=Europe/Rome",
            ],
            vec![
                "sky",
                "sun-times",
                "--lat",
                "41.9",
                "--lng",
                "12.5",
                "--tz",
                "Europe/Rome",
                "--from",
                "2024-06-01",
            ],
        ),
        (
            vec![
                "call",
                "SunTimesFactory.from_date",
                "--param",
                "year=2024",
                "--param",
                "month=6",
                "--param",
                "day=1",
                "--param",
                "latitude=41.9",
                "--param",
                "longitude=12.5",
                "--param",
                "tz_str=Europe/Rome",
                "-f",
                "text",
            ],
            vec![
                "sky",
                "sun-times",
                "--lat",
                "41.9",
                "--lng",
                "12.5",
                "--tz",
                "Europe/Rome",
                "--from",
                "2024-06-01",
                "-f",
                "text",
            ],
        ),
        (
            vec![
                "call",
                "PlanetaryHoursFactory.from_datetime",
                "--param",
                "year=2024",
                "--param",
                "month=6",
                "--param",
                "day=1",
                "--param",
                "hour=10",
                "--param",
                "minute=30",
                "--param",
                "latitude=41.9",
                "--param",
                "longitude=12.5",
                "--param",
                "tz_str=Europe/Rome",
            ],
            vec![
                "sky",
                "hours",
                "--lat",
                "41.9",
                "--lng",
                "12.5",
                "--tz",
                "Europe/Rome",
                "--from",
                "2024-06-01T10:30",
            ],
        ),
        (
            vec![
                "call",
                "PlanetaryHoursFactory.from_datetime",
                "--param",
                "year=2024",
                "--param",
                "month=6",
                "--param",
                "day=1",
                "--param",
                "hour=10",
                "--param",
                "latitude=41.9",
                "--param",
                "longitude=12.5",
                "--param",
                "tz_str=Europe/Rome",
                "-f",
                "text",
            ],
            vec![
                "sky",
                "hours",
                "--lat",
                "41.9",
                "--lng",
                "12.5",
                "--tz",
                "Europe/Rome",
                "--from",
                "2024-06-01T10:00",
                "-f",
                "text",
            ],
        ),
    ] {
        let (called_out, called_err, called_code) = run(&called, &store);
        let (direct_out, direct_err, direct_code) = run(&direct, &store);
        assert_eq!(called_code, 0, "call {}: {called_err}", called[1]);
        assert_eq!(direct_code, 0, "direct {}: {direct_err}", direct[0]);
        assert_eq!(called_out, direct_out, "call matches sky");
    }

    // Both payloads name the pinned refusal for `xml` (exit 4) and the
    // chart-model refusal for `svg` (exit 5), like `sky`.
    let (_, err, code) = run(
        &[
            "call",
            "SunTimesFactory.from_date",
            "--param",
            "year=2024",
            "--param",
            "month=6",
            "--param",
            "day=1",
            "--param",
            "latitude=41.9",
            "--param",
            "longitude=12.5",
            "--param",
            "tz_str=Europe/Rome",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "xml");
    assert!(
        err.contains("Unsupported model type: SunTimesModel"),
        "xml: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "PlanetaryHoursFactory.from_datetime",
            "--param",
            "year=2024",
            "--param",
            "month=6",
            "--param",
            "day=1",
            "--param",
            "hour=10",
            "--param",
            "latitude=41.9",
            "--param",
            "longitude=12.5",
            "--param",
            "tz_str=Europe/Rome",
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg");
    assert!(err.contains("chart-data model"), "svg: {err}");

    // A missing required value, a `-s` on the subject-free searches, an
    // unknown `--param` and a non-integer year are invalid input.
    let (_, err, code) = run(
        &[
            "call",
            "SunTimesFactory.from_date",
            "--param",
            "month=6",
            "--param",
            "day=1",
            "--param",
            "latitude=41.9",
            "--param",
            "longitude=12.5",
            "--param",
            "tz_str=Europe/Rome",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing year");
    assert!(
        err.contains("SunTimesFactory.from_date() missing 1 required positional argument: 'year'"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "SunTimesFactory.from_date",
            "--param",
            "year=2024",
            "--param",
            "month=6",
            "--param",
            "day=1",
            "--param",
            "latitude=41.9",
            "--param",
            "longitude=12.5",
            "--param",
            "tz_str=Europe/Rome",
            "-s",
            "ada",
        ],
        &store,
    );
    assert_eq!(code, 4, "no -s");
    assert!(err.contains("has no subject parameter"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "PlanetaryHoursFactory.from_datetime",
            "--param",
            "year=2024",
            "--param",
            "month=6",
            "--param",
            "day=1",
            "--param",
            "hour=10",
            "--param",
            "latitude=41.9",
            "--param",
            "longitude=12.5",
            "--param",
            "tz_str=Europe/Rome",
            "--param",
            "bogus=1",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown param");
    assert!(
        err.contains("(known: day, hour, latitude, longitude, minute, month, tz_str, year)"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "PlanetaryHoursFactory.from_datetime",
            "--param",
            "year=many",
            "--param",
            "month=6",
            "--param",
            "day=1",
            "--param",
            "hour=10",
            "--param",
            "latitude=41.9",
            "--param",
            "longitude=12.5",
            "--param",
            "tz_str=Europe/Rome",
        ],
        &store,
    );
    assert_eq!(code, 4, "bad year");
    assert!(err.contains("invalid literal for int()"), "stderr: {err}");
}

#[test]
fn call_voc_targets_match_sky_over_the_binary() {
    let store = seeded_store("voc");
    // Same factory over the same backend: `call` matches `sky voc`
    // byte-for-byte in both formats, at a moment (defaults and explicit
    // minute) and over a range (defaults and sidereal).
    for (called, direct) in [
        (
            vec![
                "call",
                "VoidOfCourseMoonFactory.from_datetime",
                "--param",
                "year=2024",
                "--param",
                "month=6",
                "--param",
                "day=1",
                "--param",
                "hour=9",
                "--param",
                "tz_str=Europe/Rome",
            ],
            vec![
                "sky",
                "voc",
                "--tz",
                "Europe/Rome",
                "--from",
                "2024-06-01T09:00",
            ],
        ),
        (
            vec![
                "call",
                "VoidOfCourseMoonFactory.from_datetime",
                "--param",
                "year=2024",
                "--param",
                "month=6",
                "--param",
                "day=1",
                "--param",
                "hour=9",
                "--param",
                "minute=30",
                "--param",
                "tz_str=Europe/Rome",
                "-f",
                "text",
            ],
            vec![
                "sky",
                "voc",
                "--tz",
                "Europe/Rome",
                "--from",
                "2024-06-01T09:30",
                "-f",
                "text",
            ],
        ),
        (
            vec![
                "call",
                "VoidOfCourseMoonFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-02-01",
            ],
            vec!["sky", "voc", "--from", "2026-01-01", "--to", "2026-02-01"],
        ),
        (
            vec![
                "call",
                "VoidOfCourseMoonFactory.from_iso_range",
                "--param",
                "start_date=2026-01-01",
                "--param",
                "end_date=2026-02-01",
                "--param",
                "zodiac_type=Sidereal",
                "--param",
                "sidereal_mode=LAHIRI",
            ],
            vec![
                "sky",
                "voc",
                "--from",
                "2026-01-01",
                "--to",
                "2026-02-01",
                "--zodiac",
                "Sidereal",
                "--sidereal-mode",
                "LAHIRI",
            ],
        ),
    ] {
        let (called_out, called_err, called_code) = run(&called, &store);
        let (direct_out, direct_err, direct_code) = run(&direct, &store);
        assert_eq!(called_code, 0, "call {}: {called_err}", called[1]);
        assert_eq!(direct_code, 0, "direct {}: {direct_err}", direct[1]);
        assert_eq!(called_out, direct_out, "call matches sky");
    }

    // The payloads name the pinned refusal for `xml` (exit 4) and the
    // chart-model refusal for `svg` (exit 5), like `sky voc`.
    let (_, err, code) = run(
        &[
            "call",
            "VoidOfCourseMoonFactory.from_datetime",
            "--param",
            "year=2024",
            "--param",
            "month=6",
            "--param",
            "day=1",
            "--param",
            "hour=9",
            "--param",
            "tz_str=Europe/Rome",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "xml");
    assert!(
        err.contains("Unsupported model type: VoidOfCourseMoonModel"),
        "xml: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "VoidOfCourseMoonFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-02-01",
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg");
    assert!(err.contains("chart-data model"), "svg: {err}");

    // Missing required values name the parameter, `-s` is refused on the
    // subject-free searches, and unknown parameters keep their roles.
    // Malformed bounds raise KerykeionException (exit 5); zodiac checks stay separate.
    let (_, err, code) = run(
        &[
            "call",
            "VoidOfCourseMoonFactory.from_datetime",
            "--param",
            "month=6",
            "--param",
            "day=1",
            "--param",
            "hour=9",
            "--param",
            "tz_str=Europe/Rome",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing year");
    assert!(
        err.contains(
            "VoidOfCourseMoonFactory.from_datetime() missing 1 required positional argument: 'year'"
        ),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "VoidOfCourseMoonFactory.from_iso_range",
            "--param",
            "end_date=2026-02-01",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing start_date");
    assert!(
        err.contains("VoidOfCourseMoonFactory.from_iso_range() missing 1 required positional argument: 'start_date'"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "VoidOfCourseMoonFactory.from_datetime",
            "--param",
            "year=2024",
            "--param",
            "month=6",
            "--param",
            "day=1",
            "--param",
            "hour=9",
            "--param",
            "tz_str=Europe/Rome",
            "-s",
            "ada",
        ],
        &store,
    );
    assert_eq!(code, 4, "no -s");
    assert!(err.contains("has no subject parameter"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "VoidOfCourseMoonFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-02-01",
            "--param",
            "bogus=1",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown param");
    assert!(
        err.contains("(known: end_date, sidereal_mode, start_date, zodiac_type)"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "VoidOfCourseMoonFactory.from_iso_range",
            "--param",
            "start_date=not-a-date",
            "--param",
            "end_date=2026-02-01",
        ],
        &store,
    );
    assert_eq!(code, 5, "bad iso");
    assert!(
        err.contains("Invalid ISO date/datetime for void-of-course range"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "VoidOfCourseMoonFactory.from_datetime",
            "--param",
            "year=2024",
            "--param",
            "month=6",
            "--param",
            "day=1",
            "--param",
            "hour=9",
            "--param",
            "tz_str=Europe/Rome",
            "--param",
            "zodiac_type=Sidereal",
            "--param",
            "sidereal_mode=USER",
        ],
        &store,
    );
    assert_eq!(code, 5, "USER mode");
    assert!(
        err.contains("VoidOfCourseMoonFactory does not accept"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "VoidOfCourseMoonFactory.from_iso_range",
            "--param",
            "start_date=2026-01-01",
            "--param",
            "end_date=2026-02-01",
            "--param",
            "zodiac_type=Sidereal",
        ],
        &store,
    );
    assert_eq!(code, 5, "mode required");
    assert!(err.contains("sidereal_mode is required"), "stderr: {err}");
}

#[test]
fn call_progression_targets_invoke_over_the_binary() {
    let store = seeded_store("progressions");
    // The progressed subject renders through the natal path (json and
    // text name the progressed chart); the full result carries the natal
    // name, the progressed subject and the cross-aspects, with the
    // option matrix travelling like the pin.
    let (out, err, code) = run(
        &[
            "call",
            "SecondaryProgressionFactory.compute",
            "-s",
            "ada",
            "--param",
            "target_year=2020",
        ],
        &store,
    );
    assert_eq!(code, 0, "compute: {err}");
    assert!(out.contains("ada (Progressed 2020-01-01)"), "name: {out}");
    assert!(out.contains("\"sun\""), "points: {out}");
    let (out, err, code) = run(
        &[
            "call",
            "SecondaryProgressionFactory.compute",
            "-s",
            "ada",
            "--param",
            "target_year=2020",
            "-f",
            "text",
        ],
        &store,
    );
    assert_eq!(code, 0, "compute text: {err}");
    assert!(out.contains("ada (Progressed 2020-01-01)"), "text: {out}");
    let (out, err, code) = run(
        &[
            "call",
            "SecondaryProgressionFactory.compute_full",
            "-s",
            "ada",
            "--param",
            "target_year=2020",
        ],
        &store,
    );
    assert_eq!(code, 0, "compute_full: {err}");
    assert!(out.contains("\"natal_name\""), "natal: {out}");
    assert!(
        out.contains("\"progressed_to_natal_aspects\""),
        "aspects: {out}"
    );
    let (out, err, code) = run(
        &[
            "call",
            "SecondaryProgressionFactory.compute_full",
            "-s",
            "ada",
            "--param",
            "target_iso_utc_datetime=2021-06-01T00:00:00Z",
            "--param",
            "active_points=Sun,Moon",
            "--param",
            "compute_aspects=false",
        ],
        &store,
    );
    assert_eq!(code, 0, "full options: {err}");
    assert!(
        out.contains("\"progressed_to_natal_aspects\": []"),
        "skipped: {out}"
    );

    // The full result is outside the pinned `to_context` list, so xml
    // names the pinned refusal (exit 4) and svg the chart-model one
    // (exit 5).
    let (_, err, code) = run(
        &[
            "call",
            "SecondaryProgressionFactory.compute_full",
            "-s",
            "ada",
            "--param",
            "target_year=2020",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "xml");
    assert!(
        err.contains("Unsupported model type: SecondaryProgressionsResultModel"),
        "xml: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "SecondaryProgressionFactory.compute_full",
            "-s",
            "ada",
            "--param",
            "target_year=2020",
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg");
    assert!(err.contains("chart-data model"), "svg: {err}");

    // A missing `-s` names the `natal_subject` slot, and unknown params
    // plus bad coercions are invalid input.
    let (_, err, code) = run(
        &[
            "call",
            "SecondaryProgressionFactory.compute",
            "--param",
            "target_year=2020",
        ],
        &store,
    );
    assert_eq!(code, 4, "missing -s");
    assert!(
        err.contains(
            "SecondaryProgressionFactory.compute() missing 1 required positional argument: 'natal_subject'"
        ),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "SecondaryProgressionFactory.compute",
            "-s",
            "ada",
            "--param",
            "target_year=many",
        ],
        &store,
    );
    assert_eq!(code, 4, "bad year");
    assert!(err.contains("invalid literal for int()"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "SecondaryProgressionFactory.compute_full",
            "-s",
            "ada",
            "--param",
            "target_year=2020",
            "--param",
            "bogus=1",
        ],
        &store,
    );
    assert_eq!(code, 4, "unknown param");
    assert!(err.contains("(known: active_points,"), "stderr: {err}");
}

#[test]
fn call_ephemeris_targets_match_series_over_the_binary() {
    let store = seeded_store("ephemeris");
    // Same factory over the same backend: `call` matches `series
    // ephemeris` byte-for-byte with matched bounds, and the subjects
    // variant renders one headed report block per sample.
    let (called, called_err, called_code) = run(
        &[
            "call",
            "EphemerisDataFactory.get_ephemeris_data",
            "--param",
            "start_datetime=2024-01-01",
            "--param",
            "end_datetime=2024-01-03",
            "--param",
            "as_model=true",
        ],
        &store,
    );
    let (direct, direct_err, direct_code) = run(
        &["ephemeris", "--from", "2024-01-01", "--to", "2024-01-03"],
        &store,
    );
    assert_eq!(called_code, 0, "call: {called_err}");
    assert_eq!(direct_code, 0, "series: {direct_err}");
    assert_eq!(called, direct, "call matches series");
    assert!(
        called.contains("\"date\": \"2024-01-02T00:00:00+00:00\""),
        "grid: {called}"
    );

    let (out, err, code) = run(
        &[
            "call",
            "EphemerisDataFactory.get_ephemeris_data_as_astrological_subjects",
            "--param",
            "start_datetime=2024-01-01",
            "--param",
            "end_datetime=2024-01-02",
            "-f",
            "text",
        ],
        &store,
    );
    assert_eq!(code, 0, "subjects text: {err}");
    assert_eq!(
        out.matches("# AstrologicalSubjectModel").count(),
        2,
        "blocks: {out}"
    );

    // The payloads name the pinned `list` refusal for `xml` (exit 4) and
    // the chart-model refusal for `svg` (exit 5), like `series ephemeris`.
    let (_, err, code) = run(
        &[
            "call",
            "EphemerisDataFactory.get_ephemeris_data",
            "--param",
            "start_datetime=2024-01-01",
            "--param",
            "end_datetime=2024-01-02",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "xml");
    assert!(err.contains("Unsupported model type: list."), "xml: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "EphemerisDataFactory.get_ephemeris_data_as_astrological_subjects",
            "--param",
            "start_datetime=2024-01-01",
            "--param",
            "end_datetime=2024-01-02",
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg");
    assert!(err.contains("chart-data model"), "svg: {err}");

    // Missing datetimes keep the missing-argument text, and a `-s` names
    // the subject-free refusal.
    let (_, err, code) = run(&["call", "EphemerisDataFactory.get_ephemeris_data"], &store);
    assert_eq!(code, 4, "missing bounds");
    assert!(
        err.contains("missing 2 required positional arguments"),
        "stderr: {err}"
    );
    let (_, err, code) = run(
        &[
            "call",
            "EphemerisDataFactory.get_ephemeris_data",
            "-s",
            "ada",
            "--param",
            "start_datetime=2024-01-01",
            "--param",
            "end_datetime=2024-01-02",
        ],
        &store,
    );
    assert_eq!(code, 4, "no -s");
    assert!(err.contains("-s is not used here"), "stderr: {err}");
}

#[test]
fn call_subject_factory_birth_data_runs_over_the_binary() {
    let store = seeded_store("birth-factory");
    // `from_birth_data` builds one offline subject from only the given
    // `--param` birth data through the natal subject path: the JSON
    // payload carries the full subject, the text the subject report, and
    // svg/xml render like the natal command.
    let birth = [
        "call",
        "AstrologicalSubjectFactory.from_birth_data",
        "--param",
        "name=Probe",
        "--param",
        "year=1990",
        "--param",
        "month=7",
        "--param",
        "day=15",
        "--param",
        "hour=10",
        "--param",
        "minute=30",
        "--param",
        "lat=41.9",
        "--param",
        "lng=12.5",
        "--param",
        "tz_str=Europe/Rome",
        "--param",
        "online=false",
    ];
    let mut json_args = birth.to_vec();
    json_args.push("-f");
    json_args.push("json");
    let (out, err, code) = run(&json_args, &store);
    assert_eq!(code, 0, "birth json: {err}");
    assert!(out.contains("\"name\": \"Probe\""), "name: {out}");
    assert!(
        out.contains("\"sun\"") && out.contains("\"first_house\""),
        "subject: {out}"
    );

    let mut text_args = birth.to_vec();
    text_args.push("-f");
    text_args.push("text");
    let (out, err, code) = run(&text_args, &store);
    assert_eq!(code, 0, "birth text: {err}");
    assert!(out.contains("Probe"), "report: {out}");

    let mut svg_args = birth.to_vec();
    svg_args.push("-f");
    svg_args.push("svg");
    let (out, err, code) = run(&svg_args, &store);
    assert_eq!(code, 0, "birth svg: {err}");
    assert!(out.contains("<svg"), "chart: {out}");

    let mut xml_args = birth.to_vec();
    xml_args.push("-f");
    xml_args.push("xml");
    let (out, err, code) = run(&xml_args, &store);
    assert_eq!(code, 0, "birth xml: {err}");
    assert!(out.contains("<chart"), "context: {out}");

    // Default online inputs use the invocation-owned native HTTP client.
    let peer = geonames::Peer::new(503);
    let (_, err, code) = peer.run(
        &[
            "call",
            "AstrologicalSubjectFactory.from_birth_data",
            "--param",
            "year=1990",
        ],
        &store,
    );
    assert_eq!(code, 7, "default online");
    assert!(err.contains("HTTP status 503"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "AstrologicalSubjectFactory.from_birth_data",
            "--param",
            "year=1990",
            "--param",
            "online=false",
        ],
        &store,
    );
    assert_eq!(code, 4, "no place");
    assert!(err.contains("must provide timezone"), "stderr: {err}");
    let (_, err, code) = run(
        &[
            "call",
            "AstrologicalSubjectFactory.from_birth_data",
            "-s",
            "ada",
            "--param",
            "year=1990",
        ],
        &store,
    );
    assert_eq!(code, 4, "no -s");
    assert!(err.contains("-s is not used here"), "stderr: {err}");

    // `DominantsFactory.from_birth_data` keeps its missing-argument texts;
    // complete birth arguments then reach the same native HTTP transport.
    let (_, err, code) = run(&["call", "DominantsFactory.from_birth_data"], &store);
    assert_eq!(code, 4, "missing birth positionals");
    assert!(
        err.contains(
            "DominantsFactory.from_birth_data() missing 4 required positional arguments: 'name', 'year', 'month', and 'day'"
        ),
        "stderr: {err}"
    );
    let (_, err, code) = peer.run(
        &[
            "call",
            "DominantsFactory.from_birth_data",
            "--param",
            "name=Ada",
            "--param",
            "year=1990",
            "--param",
            "month=7",
            "--param",
            "day=15",
        ],
        &store,
    );
    assert_eq!(code, 7, "online gate");
    assert!(err.contains("HTTP status 503"), "stderr: {err}");
    assert_eq!(peer.requests().len(), 2);
}
