//! Dignities + nakshatras vs pinned Python.
//!
//! Inputs: `validation/references/reference-dignities-nakshatras/` (Kerykeion 6.0.3 + libephemeris
//! 3.2.1; see `tools/reference/dump_dignities_nakshatras_reference.py` + `provenance.json`). The
//! Rust pure factories re-run on the dumped inputs, so this compares
//! dignities and nakshatras with identical positions.
//!
//! Predeclared criteria: dignity labels, rulers, scores, decan numbers,
//! nakshatra names/numbers/padas/lords and triplicity records exactly;
//! every integer field exactly. The invalid-element error case must fail
//! on both sides.

use std::path::PathBuf;

use kerykeion_core::analysis::dignities::{calculate_essential_dignity, get_triplicity_lords};
use kerykeion_core::analysis::vedic::{calculate_nakshatra, dasha_lord};

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn load(name: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(workspace().join(format!(
        "validation/references/reference-dignities-nakshatras/{name}"
    )))
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn opt_str(value: &serde_json::Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

#[test]
fn pure_dignity_matrix_matches_reference() {
    let matrix = load("pure_dignities.json");
    let entries = matrix.as_array().unwrap();
    assert!(!entries.is_empty(), "reference matrix must not be empty");
    for entry in entries {
        let context = format!(
            "{} {} {} diurnal={}",
            entry["planet"].as_str().unwrap(),
            entry["sign"].as_str().unwrap(),
            entry["position"].as_f64().unwrap(),
            entry["is_diurnal"].as_bool().unwrap()
        );
        let got = calculate_essential_dignity(
            entry["planet"].as_str().unwrap(),
            entry["sign"].as_str().unwrap(),
            entry["element"].as_str().unwrap(),
            entry["position"].as_f64().unwrap(),
            entry["is_diurnal"].as_bool().unwrap(),
        )
        .unwrap();
        let expected = &entry["result"];
        assert_eq!(
            got.dignity.map(str::to_owned),
            opt_str(&expected["essential_dignity"]),
            "{context}: dignity"
        );
        assert_eq!(
            got.score.map(i64::from),
            expected["dignity_score"].as_i64(),
            "{context}: score"
        );
        assert_eq!(
            got.decan_number.map(i64::from),
            expected["decan_number"].as_u64().map(|v| v as i64),
            "{context}: decan_number"
        );
        // JSON null and missing both mean "no ruler" here.
        assert_eq!(
            got.decan_ruler.map(str::to_owned),
            opt_str(&expected["decan_ruler"]),
            "{context}: decan_ruler"
        );
        assert_eq!(
            got.term_ruler.map(str::to_owned),
            opt_str(&expected["term_ruler"]),
            "{context}: term_ruler"
        );
    }
}

#[test]
fn pure_rulers_match_reference() {
    use kerykeion_core::analysis::dignities::{get_domicile_ruler, get_exaltation_ruler};

    let rulers = load("pure_rulers.json");
    for (sign, expected) in rulers["domicile"].as_object().unwrap() {
        assert_eq!(
            get_domicile_ruler(sign).map(str::to_owned),
            opt_str(expected),
            "domicile {sign}"
        );
    }
    for (sign, expected) in rulers["exaltation"].as_object().unwrap() {
        assert_eq!(
            get_exaltation_ruler(sign).map(str::to_owned),
            opt_str(expected),
            "exaltation {sign}"
        );
    }
    for (key, expected) in rulers["triplicity"].as_object().unwrap() {
        let (element, sect) = key.rsplit_once('_').unwrap();
        let got = get_triplicity_lords(element, sect == "day").unwrap();
        assert_eq!(got.element, expected["element"].as_str().unwrap(), "{key}");
        assert_eq!(
            got.sect.as_str(),
            expected["sect"].as_str().unwrap(),
            "{key}"
        );
        assert_eq!(
            got.primary,
            expected["primary"].as_str().unwrap(),
            "{key}: primary"
        );
        assert_eq!(
            got.secondary,
            expected["secondary"].as_str().unwrap(),
            "{key}: secondary"
        );
        assert_eq!(
            got.participating,
            expected["participating"].as_str().unwrap(),
            "{key}: participating"
        );
    }
    assert!(get_triplicity_lords("Aether", true).is_err());
}

#[test]
fn pure_nakshatra_matches_reference() {
    let matrix = load("pure_nakshatra.json");
    for entry in matrix.as_array().unwrap() {
        let pos = entry["abs_pos"].as_f64().unwrap();
        let got = calculate_nakshatra(pos);
        let expected = &entry["result"];
        let context = format!("nakshatra at {pos}");
        assert_eq!(
            got.name,
            expected["nakshatra"].as_str().unwrap(),
            "{context}: name"
        );
        assert_eq!(
            i64::from(got.number),
            expected["nakshatra_number"].as_i64().unwrap(),
            "{context}: number"
        );
        assert_eq!(
            i64::from(got.pada),
            expected["nakshatra_pada"].as_i64().unwrap(),
            "{context}: pada"
        );
        assert_eq!(
            got.lord,
            expected["nakshatra_lord"].as_str().unwrap(),
            "{context}: lord"
        );
    }
}

/// Recompute every reference-subject point's dignity from its dumped
/// sign/element/position/sect and require exact agreement.
fn check_subject_dignities(name: &str) {
    let subject = load(name);
    let is_diurnal = subject["is_diurnal"].as_bool().unwrap();
    let mut checked = 0;
    for (key, point) in subject.as_object().unwrap() {
        if key == "fixed_stars" || !point.is_object() || point.get("abs_pos").is_none() {
            continue;
        }
        checked += 1;
        let got = calculate_essential_dignity(
            point["name"].as_str().unwrap(),
            point["sign"].as_str().unwrap(),
            point["element"].as_str().unwrap(),
            point["position"].as_f64().unwrap(),
            is_diurnal,
        )
        .unwrap();
        let context = format!("{name}:{key}");
        assert_eq!(
            got.dignity.map(str::to_owned),
            opt_str(&point["essential_dignity"]),
            "{context}"
        );
        assert_eq!(
            got.score.map(i64::from),
            point["dignity_score"].as_i64(),
            "{context}: score"
        );
        assert_eq!(
            got.decan_number.map(i64::from),
            point["decan_number"].as_u64().map(|v| v as i64),
            "{context}: decan"
        );
        assert_eq!(
            got.decan_ruler.map(str::to_owned),
            opt_str(&point["decan_ruler"]),
            "{context}: decan ruler"
        );
        assert_eq!(
            got.term_ruler.map(str::to_owned),
            opt_str(&point["term_ruler"]),
            "{context}: term ruler"
        );
    }
    assert!(
        checked > 20,
        "{name}: expected ordinary points, saw {checked}"
    );
}

/// Recompute every reference-subject placement's nakshatra from its dumped
/// longitude minus the dumped rotation offset and require exact agreement.
fn check_subject_nakshatras(name: &str, expected_mode: Option<&str>) {
    let subject = load(name);
    let mode = subject["nakshatra_ayanamsa"].as_str();
    assert_eq!(mode, expected_mode, "{name}: nakshatra_ayanamsa");
    let offset = subject["nakshatra_ayanamsa_value"].as_f64().unwrap_or(0.0);
    if expected_mode.is_some() {
        assert!(offset > 20.0 && offset < 30.0, "{name}: offset {offset}");
    }
    let mut checked = 0;
    let mut points: Vec<&serde_json::Value> = subject
        .as_object()
        .unwrap()
        .values()
        .filter(|v| v.is_object() && v.get("abs_pos").is_some())
        .collect();
    for star in subject
        .get("fixed_stars")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
    {
        points.push(star);
    }
    for point in points {
        checked += 1;
        let got = calculate_nakshatra(point["abs_pos"].as_f64().unwrap() - offset);
        let context = format!("{name}:{}", point["name"].as_str().unwrap_or("?"));
        assert_eq!(
            got.name,
            point["nakshatra"].as_str().unwrap(),
            "{context}: name"
        );
        assert_eq!(
            i64::from(got.number),
            point["nakshatra_number"].as_i64().unwrap(),
            "{context}: number"
        );
        assert_eq!(
            i64::from(got.pada),
            point["nakshatra_pada"].as_i64().unwrap(),
            "{context}: pada"
        );
        assert_eq!(
            got.lord,
            point["nakshatra_lord"].as_str().unwrap(),
            "{context}: lord"
        );
    }
    assert!(checked > 20, "{name}: expected placements, saw {checked}");
}

#[test]
fn subject_dignity_fields_match_reference() {
    check_subject_dignities("subject_dignities.json");
    check_subject_dignities("subject_nakshatra.json");
    check_subject_dignities("subject_stars.json");
}

#[test]
fn subject_nakshatra_fields_match_reference() {
    // Tropical chart: Lahiri rotation recorded with its value.
    check_subject_nakshatras("subject_nakshatra.json", Some("LAHIRI"));
    // Sidereal chart: longitudes already sidereal, metadata stays None.
    check_subject_nakshatras("subject_nakshatra_sidereal.json", None);
    // Legacy path: unrotated longitudes, metadata stays None.
    check_subject_nakshatras("subject_nakshatra_legacy.json", None);
    check_subject_nakshatras("subject_stars.json", Some("LAHIRI"));
}

#[test]
fn dasha_lord_wraps_negative_indices_like_pin() {
    // Pin `get_dasha_lord` (`nakshatra_data.py:62-64`) reduces any int with
    // `% 9` (Python floor-modulo: -1 % 9 == 8, -9 % 9 == 0, -10 % 9 == 8,
    // probed on the system interpreter this slice); the `usize` signature
    // could not spell negative callers at all.
    for (index, expected) in [
        (-28, "Mercury"),
        (-10, "Mercury"),
        (-9, "Ketu"),
        (-1, "Mercury"),
        (0, "Ketu"),
        (8, "Mercury"),
        (9, "Ketu"),
        (26, "Mercury"),
        (27, "Ketu"),
    ] {
        assert_eq!(dasha_lord(index), expected, "dasha lord at {index}");
    }
}
