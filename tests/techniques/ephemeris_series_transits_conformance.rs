//! Ephemeris grids and transit analysis vs pinned Python.
//!
//! The reference payloads in `validation/references/reference-ephemeris-series-transits/` were produced by
//! `tools/reference/dump_ephemeris_series_transits_reference.py` (Kerykeion 6.0.3, libephemeris 3.2.1).
//! The suite checks calculations on identical inputs.
//!
//! - the sample grids are rebuilt from the dumped parameters and every ISO
//!   label is compared exactly (daily, hourly, DST-crossing, minutes);
//! - the dumped subject payloads are deserialized into the Rust [`Subject`]
//!   model and the Rust transit factories re-run on the same positions:
//!   moment dates/names/owners exact, computed orbs within 1e-9, coarse
//!   events exact up to 1e-6 on the rounded orb fields.

use std::path::PathBuf;

use chrono::NaiveDateTime;
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::techniques::ephemeris::{
    EphemerisRequest, SeriesBound, StepType, build_series,
};
use kerykeion_core::techniques::transits::{TransitsFactory, TransitsRequest};

fn reference_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-ephemeris-series-transits")
}

fn reference_json(name: &str) -> serde_json::Value {
    let raw = std::fs::read_to_string(reference_dir().join(name)).unwrap_or_else(|_| {
        panic!("missing {name}; regenerate with tools/reference/dump_ephemeris_series_transits_reference.py")
    });
    serde_json::from_str(&raw).expect("reference payload is valid JSON")
}

fn load_subjects(name: &str) -> Vec<Subject> {
    let raw = std::fs::read_to_string(reference_dir().join(name)).unwrap_or_else(|_| {
        panic!("missing {name}; regenerate with tools/reference/dump_ephemeris_series_transits_reference.py")
    });
    serde_json::from_str(&raw).expect("reference subjects deserialize into Subject")
}

fn load_natal() -> Subject {
    let raw = std::fs::read_to_string(reference_dir().join("natal.json")).unwrap();
    serde_json::from_str(&raw).expect("natal subject deserializes into Subject")
}

/// Recompute both sides with the same backend. The daily series spans a DST
/// change so the UTC gaps must be read from the calculated subjects.
#[cfg(feature = "libephemeris")]
#[test]
fn calculated_series_matches_stored_snapshots_and_refinement() {
    use kerykeion_core::techniques::{ephemeris::create_series_subjects, transits::TransitSeries};
    let backend = kerykeion_core::LibEphemerisBackend::with_default_leb_file_in(
        None,
        Some("leb"),
        std::env::temp_dir().join("kerykeion-transits-no-home"),
    )
    .unwrap();
    let grid = EphemerisRequest {
        start: SeriesBound::Wall("2024-10-23T12:15:00".parse().unwrap()),
        end: SeriesBound::Wall("2024-11-02T12:15:00".parse().unwrap()),
        tz_str: "Europe/Rome".into(),
        lat: 41.9,
        lng: 12.5,
        calculate_dignities: true,
        ..EphemerisRequest::default()
    };
    let options = TransitsRequest {
        axis_orb_limit: Some(1.5),
        ..TransitsRequest::default()
    };
    let natal = load_natal();
    let subjects = create_series_subjects(&backend, &grid).unwrap();
    assert_eq!(subjects.len(), 11);
    let stored = TransitsFactory::new(natal.clone(), subjects, options.clone()).unwrap();
    let scan = TransitSeries::new(natal, grid, options).unwrap();
    assert_eq!(scan.natal(), stored.natal());
    for include in [false, true] {
        let expected = stored.transit_moments(include).unwrap();
        let actual = scan
            .moments(&backend, include)
            .unwrap()
            .collect::<kerykeion_core::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(actual, expected.transits);
        assert_eq!(
            serde_json::to_vec(&actual).unwrap(),
            serde_json::to_vec(&expected.transits).unwrap()
        );
    }
    let coarse = stored.transit_events().unwrap();
    let refined = stored.transit_events_with_refinement(&backend, 8).unwrap();
    assert!(!coarse.events.is_empty());
    assert_ne!(coarse.events, refined.events);
    assert_eq!(scan.events(&backend, None).unwrap(), coarse);
    assert_eq!(scan.events(&backend, Some(8)).unwrap(), refined);
}

fn series_case(id: &str) -> serde_json::Value {
    let manifest = reference_json("manifest.json");
    manifest["series"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .unwrap_or_else(|| panic!("missing series {id} in manifest"))
        .clone()
}

fn check_grid(id: &str) {
    let case = series_case(id);
    let wall = |key: &str| {
        NaiveDateTime::parse_from_str(case[key].as_str().unwrap(), "%Y-%m-%dT%H:%M:%S").unwrap()
    };
    let request = EphemerisRequest {
        start: SeriesBound::Wall(wall("start")),
        end: SeriesBound::Wall(wall("end")),
        step_type: StepType::parse(case["step_type"].as_str().unwrap()).unwrap(),
        step: case["step"].as_u64().unwrap() as u32,
        lat: case["lat"].as_f64().unwrap(),
        lng: case["lng"].as_f64().unwrap(),
        tz_str: case["tz_str"].as_str().unwrap().to_owned(),
        ..EphemerisRequest::default()
    };
    let series = build_series(&request).expect("grid builds");
    let expected: Vec<&str> = case["dates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d.as_str().unwrap())
        .collect();
    let actual: Vec<&str> = series.iter().map(|s| s.date.as_str()).collect();
    assert_eq!(actual, expected, "grid dates mismatch for {id}");
}

#[test]
fn daily_grid_matches() {
    check_grid("daily");
}

#[test]
fn hourly_grid_matches() {
    check_grid("hourly");
}

#[test]
fn dst_crossing_grid_matches() {
    // The 23-hour Rome DST day keeps every local date at its wall time.
    check_grid("dst");
}

#[test]
fn minute_grid_matches() {
    check_grid("minutes");
}

fn check_moments(series_id: &str, moments_file: &str, axis_orb_limit: Option<f64>) {
    let natal = load_natal();
    let subjects = load_subjects(&format!("subjects_{series_id}.json"));
    let factory = TransitsFactory::new(
        natal,
        subjects,
        TransitsRequest {
            axis_orb_limit,
            ..TransitsRequest::default()
        },
    )
    .unwrap();
    let moments = factory.transit_moments(false).unwrap();
    let expected = reference_json(moments_file);
    let expected_dates: Vec<&str> = expected["dates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d.as_str().unwrap())
        .collect();
    let actual_dates: Vec<&str> = moments
        .dates
        .as_ref()
        .unwrap()
        .iter()
        .map(|d| d.as_str())
        .collect();
    assert_eq!(actual_dates, expected_dates, "moment dates mismatch");
    let expected_moments = expected["transits"].as_array().unwrap();
    assert_eq!(
        moments.transits.len(),
        expected_moments.len(),
        "moment count mismatch"
    );
    for (computed, exp) in moments.transits.iter().zip(expected_moments.iter()) {
        assert_eq!(computed.date, exp["date"].as_str().unwrap());
        assert!(computed.subject.is_none());
        let expected_aspects = exp["aspects"].as_array().unwrap();
        assert_eq!(
            computed.aspects.len(),
            expected_aspects.len(),
            "aspect count mismatch at {}",
            computed.date
        );
        for (aspect, exp_aspect) in computed.aspects.iter().zip(expected_aspects.iter()) {
            assert_eq!(aspect.p1_name, exp_aspect["p1_name"].as_str().unwrap());
            assert_eq!(aspect.p2_name, exp_aspect["p2_name"].as_str().unwrap());
            assert_eq!(aspect.p1_owner, exp_aspect["p1_owner"].as_str().unwrap());
            assert_eq!(aspect.p2_owner, exp_aspect["p2_owner"].as_str().unwrap());
            assert_eq!(aspect.aspect, exp_aspect["aspect"].as_str().unwrap());
            assert_eq!(
                aspect.aspect_degrees,
                exp_aspect["aspect_degrees"].as_i64().unwrap()
            );
            assert_eq!(aspect.p1, exp_aspect["p1"].as_i64().unwrap());
            assert_eq!(aspect.p2, exp_aspect["p2"].as_i64().unwrap());
            for (got, key) in [
                (aspect.p1_abs_pos, "p1_abs_pos"),
                (aspect.p2_abs_pos, "p2_abs_pos"),
                (aspect.orbit, "orbit"),
                (aspect.diff, "diff"),
                (aspect.p1_speed, "p1_speed"),
                (aspect.p2_speed, "p2_speed"),
            ] {
                let want = exp_aspect[key].as_f64().unwrap();
                assert!(
                    (got - want).abs() <= 1e-9,
                    "{key} mismatch at {}: got {got}, want {want}",
                    computed.date
                );
            }
            assert_eq!(
                aspect.aspect_movement.as_str(),
                exp_aspect["aspect_movement"].as_str().unwrap()
            );
        }
    }
}

#[test]
fn daily_moments_match() {
    check_moments("daily", "moments_daily.json", None);
}

#[test]
fn hourly_moments_match() {
    check_moments("hourly", "moments_hourly.json", None);
}

#[test]
fn axis_limited_moments_match() {
    check_moments("daily", "moments_daily_axis1.json", Some(1.0));
}

fn check_coarse_events(series_id: &str, events_file: &str) {
    let natal = load_natal();
    let subjects = load_subjects(&format!("subjects_{series_id}.json"));
    let factory = TransitsFactory::new(natal, subjects, TransitsRequest::default()).unwrap();
    let events = factory.transit_events().unwrap();
    let expected = reference_json(events_file);
    let expected_events = expected["events"].as_array().unwrap();
    assert_eq!(
        events.events.len(),
        expected_events.len(),
        "event count mismatch for {series_id}"
    );
    for (computed, exp) in events.events.iter().zip(expected_events.iter()) {
        assert_eq!(computed.p1_name, exp["p1_name"].as_str().unwrap());
        assert_eq!(computed.p2_name, exp["p2_name"].as_str().unwrap());
        assert_eq!(computed.aspect, exp["aspect"].as_str().unwrap());
        let opt = |key: &str| exp[key].as_str().map(|s| s.to_owned());
        assert_eq!(computed.applying_start, opt("applying_start"));
        assert_eq!(computed.exact_moment, exp["exact_moment"].as_str().unwrap());
        assert_eq!(computed.separating_end, opt("separating_end"));
        let min_orb = exp["min_orb"].as_f64().unwrap();
        assert!(
            (computed.min_orb - min_orb).abs() <= 1e-6,
            "min_orb mismatch for {} {} {}: got {}, want {min_orb}",
            computed.p1_name,
            computed.aspect,
            computed.p2_name,
            computed.min_orb
        );
        match (computed.orb_rate, exp["orb_rate"].as_f64()) {
            (None, None) => {}
            (Some(got), Some(want)) => assert!(
                (got - want).abs() <= 1e-6,
                "orb_rate mismatch for {} {} {}: got {got}, want {want}",
                computed.p1_name,
                computed.aspect,
                computed.p2_name
            ),
            (got, want) => panic!(
                "orb_rate presence mismatch for {} {} {}: got {got:?}, want {want:?}",
                computed.p1_name, computed.aspect, computed.p2_name
            ),
        }
    }
}

#[test]
fn daily_events_match() {
    check_coarse_events("daily", "events_daily.json");
}

#[test]
fn hourly_events_match() {
    check_coarse_events("hourly", "events_hourly.json");
}

#[test]
fn include_subjects_carries_transiting_charts() {
    let natal = load_natal();
    let subjects = load_subjects("subjects_daily.json");
    let factory =
        TransitsFactory::new(natal, subjects.clone(), TransitsRequest::default()).unwrap();
    let moments = factory.transit_moments(true).unwrap();
    assert_eq!(moments.transits.len(), subjects.len());
    for (moment, subject) in moments.transits.iter().zip(subjects.iter()) {
        let carried = moment.subject.as_ref().expect("subject carried");
        assert_eq!(carried.iso_formatted_utc_datetime, moment.date);
        assert_eq!(carried.julian_day, subject.julian_day);
    }
    // Without the flag the payload stays light, like the source default.
    let light = factory.transit_moments(false).unwrap();
    assert!(light.transits.iter().all(|m| m.subject.is_none()));
}

#[test]
fn empty_series_moments_and_events_preserve_source_empty_collections() {
    let natal = load_natal();
    let factory = TransitsFactory::new(natal, Vec::new(), TransitsRequest::default()).unwrap();
    let moments = factory.transit_moments(false).unwrap();
    assert!(moments.transits.is_empty());
    let events = factory.transit_events().unwrap();
    assert!(events.events.is_empty());
    assert_eq!(events.subject.as_ref(), Some(factory.natal()));
}
