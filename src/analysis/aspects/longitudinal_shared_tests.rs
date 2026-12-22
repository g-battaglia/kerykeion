//! Shared longitudinal source regressions; enabled with the engine migration.

use super::*;

/// Reuse an already-owned source input; no astronomy or new reference is generated.
fn subject_input() -> Subject {
    let input = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("validation/references/reference-aspects/first_subject.json"),
    )
    .unwrap();
    serde_json::from_str(&input).unwrap()
}

#[test]
fn dual_default_intersects_both_subjects_like_the_source() {
    let mut first = subject_input();
    let mut second = first.clone();
    first.active_points = vec!["Sun".parse().unwrap(), "Moon".parse().unwrap()];
    second.active_points = vec!["Sun".parse().unwrap()];
    let result =
        dual_chart_aspects(&first, &second, &AspectOptions::default(), false, false).unwrap();
    assert_eq!(result.active_points, vec!["Sun"]);
    assert!(
        result
            .aspects
            .iter()
            .all(|row| row.p1_name == "Sun" && row.p2_name == "Sun")
    );
}

#[test]
fn single_pairs_follow_settings_order_instead_of_requested_order() {
    let mut subject = subject_input();
    subject.active_points = vec!["Moon".parse().unwrap(), "Sun".parse().unwrap()];
    let options = AspectOptions {
        active_aspects: Some(vec![ActiveAspectConfig {
            name: "conjunction".into(),
            orb: 180.0,
        }]),
        ..AspectOptions::default()
    };
    let result = single_chart_aspects(&subject, &options).unwrap();
    assert_eq!(result.aspects.len(), 1);
    assert_eq!(result.aspects[0].p1_name, "Sun");
    assert_eq!(result.aspects[0].p2_name, "Moon");
}
