//! Source regressions for the shared declination factory policy.

use super::*;

/// Reuse the owned synthetic input; never invoke astronomy or save new references.
fn subject_input() -> Subject {
    serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/validation/references/reference-aspects/first_subject.json"
    )))
    .expect("owned synthetic subject input")
}

#[test]
fn declination_pairs_follow_settings_order_like_the_source() {
    let mut subject = subject_input();
    subject.active_points = vec!["Moon".parse().unwrap(), "Sun".parse().unwrap()];
    subject.sun.as_mut().unwrap().declination = Some(0.0);
    subject.moon.as_mut().unwrap().declination = Some(0.0);
    let result = single_chart_declination_aspects(&subject, None, 1.0).unwrap();
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].p1_name, "Sun");
    assert_eq!(result[0].p2_name, "Moon");
}

#[test]
fn declination_rounding_reuses_exact_binary_half_even_owner() {
    let mut subject = subject_input();
    subject.active_points = vec!["Sun".parse().unwrap(), "Moon".parse().unwrap()];
    subject.sun.as_mut().unwrap().declination = Some(0.0);
    subject.moon.as_mut().unwrap().declination = Some(0.0000005);
    let result = single_chart_declination_aspects(&subject, None, 1.0).unwrap();
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].orbit.to_bits(), 0.0_f64.to_bits());
    assert_eq!(result[0].diff.to_bits(), 0.0_f64.to_bits());
}
