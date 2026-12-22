//! Typed house-overlay and active-configuration XML sections.

use super::{Attrs, HouseComparison};
use crate::analysis::aspects::ActiveAspectConfig;

/// Render borrowed house placements with the established XML leaf formatter.
/// The second subject owns the transit role in headers and individual rows.
pub(super) fn houses(model: &HouseComparison, transit: bool) -> String {
    let mut lines = vec![super::open_tag("house_overlay", &Attrs::new())];
    let first = model.first_subject_name.as_str();
    let second = if transit {
        "Transit"
    } else {
        model.second_subject_name.as_str()
    };
    for (tag, points, subject, target) in [
        (
            "first_points_in_second",
            &model.first_points_in_second_houses,
            first,
            second,
        ),
        (
            "second_points_in_first",
            &model.second_points_in_first_houses,
            second,
            first,
        ),
        (
            "first_cusps_in_second",
            &model.first_cusps_in_second_houses,
            first,
            second,
        ),
        (
            "second_cusps_in_first",
            &model.second_cusps_in_first_houses,
            second,
            first,
        ),
    ] {
        if points.is_empty() {
            continue;
        }
        let mut attrs = Attrs::new();
        attrs.set("subject", subject).set("target", target);
        lines.push(format!("  {}", super::open_tag(tag, &attrs)));
        for point in points {
            lines.push(format!(
                "    {}",
                super::point_in_house_to_context(
                    point,
                    transit,
                    transit.then_some(model.second_subject_name.as_str()),
                )
            ));
        }
        lines.push(format!("  {}", super::close_tag(tag)));
    }
    lines.push(super::close_tag("house_overlay"));
    lines.join("\n")
}

/// Append captured point names and degree orbs without an object interpreter.
pub(super) fn active(lines: &mut Vec<String>, points: &[String], aspects: &[ActiveAspectConfig]) {
    lines.push(format!(
        "  {}",
        super::element("active_points", Some(points.join(", ")), &Attrs::new())
    ));
    let names = aspects
        .iter()
        .filter(|aspect| !aspect.name.is_empty())
        .map(|aspect| format!("{} ({})", aspect.name, super::python_float(aspect.orb)))
        .collect::<Vec<_>>();
    lines.push(format!(
        "  {}",
        super::element("active_aspects", Some(names.join(", ")), &Attrs::new())
    ));
}

#[cfg(test)]
mod tests {
    use super::super::PointInHouse;
    use super::*;

    #[test]
    fn shared_overlay_rewrites_transit_owners_in_every_section() {
        let point = PointInHouse {
            point_name: "Sun".into(),
            point_degree: 2.675,
            point_sign: "Ari".into(),
            point_owner_name: "Second".into(),
            point_owner_house_number: None,
            point_owner_house_name: None,
            projected_house_number: 7,
            projected_house_name: "Seventh_House".into(),
            projected_house_owner_name: "First<&".into(),
        };
        let model = HouseComparison {
            first_subject_name: "First<&".into(),
            second_subject_name: "Second".into(),
            first_points_in_second_houses: vec![point.clone()],
            second_points_in_first_houses: vec![point.clone()],
            first_cusps_in_second_houses: vec![point.clone()],
            second_cusps_in_first_houses: vec![point],
        };
        let xml = super::super::house_comparison_to_context(&model, true);
        assert_eq!(xml.matches("point_owner=\"Transit\"").count(), 4);
        assert_eq!(
            xml.matches("subject=\"Transit\" target=\"First&lt;&amp;\"")
                .count(),
            2
        );
        let sections = [
            "<first_points_in_second ",
            "<second_points_in_first ",
            "<first_cusps_in_second ",
            "<second_cusps_in_first ",
        ];
        let indices: Vec<_> = sections.map(|section| xml.find(section).unwrap()).into();
        assert!(indices.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn shared_active_config_omits_nameless_entries_and_keeps_float_units() {
        let mut lines = vec!["existing".into()];
        active(
            &mut lines,
            &["Moon<&".into()],
            &[
                ActiveAspectConfig {
                    name: String::new(),
                    orb: 99.0,
                },
                ActiveAspectConfig {
                    name: "conjunction".into(),
                    orb: 8.0,
                },
                ActiveAspectConfig {
                    name: "square".into(),
                    orb: 2.675,
                },
            ],
        );
        assert_eq!(
            lines,
            [
                "existing",
                "  <active_points>Moon&lt;&amp;</active_points>",
                "  <active_aspects>conjunction (8.0), square (2.675)</active_aspects>"
            ]
        );
    }
}
