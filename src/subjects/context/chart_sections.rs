//! Direct typed composition of chart analyses and transit XML sections.

use super::{
    Attrs,
    chart_views::{ChartFields, Distribution, DualFields, Model},
};
use crate::{
    analysis::{aspects::Aspect, relationship::RelationshipScoreView},
    techniques::transits::{TransitMoment, TransitsRange},
};

fn append(lines: &mut Vec<String>, value: String, prefix: &str) {
    lines.extend(value.split('\n').map(|line| format!("{prefix}{line}")));
}

fn distribution(value: Distribution<'_>, elements: bool) -> String {
    match value {
        Distribution::Elements(value) => super::element_distribution_to_context(value),
        Distribution::Qualities(value) => super::quality_distribution_to_context(value),
        Distribution::Stored(value) => super::chart_views::distribution_stored(value, elements),
        Distribution::ElementPercentages(values) => {
            super::model_fields::distribution(true, values.iter().map(ToString::to_string))
        }
        Distribution::QualityPercentages(values) => {
            super::model_fields::distribution(false, values.iter().map(ToString::to_string))
        }
    }
}

fn distributions(lines: &mut Vec<String>, model: &dyn ChartFields) {
    lines.push(format!("  {}", distribution(model.elements(), true)));
    lines.push(format!("  {}", distribution(model.qualities(), false)));
}

fn aspects(lines: &mut Vec<String>, values: &[Aspect], dual: bool, transit: bool) {
    if values.is_empty() {
        return;
    }
    let mut attrs = Attrs::new();
    attrs.set("count", values.len().to_string());
    lines.push(format!("  {}", super::open_tag("aspects", &attrs)));
    lines.extend(
        values
            .iter()
            .map(|aspect| format!("    {}", super::aspect_to_context(aspect, dual, transit))),
    );
    lines.push(format!("  {}", super::close_tag("aspects")));
}

fn opening(model: &dyn ChartFields) -> Vec<String> {
    let mut attrs = Attrs::new();
    attrs.set("type", model.chart_type().as_str());
    vec![super::open_tag("chart_analysis", &attrs)]
}

fn finish(mut lines: Vec<String>, model: &dyn ChartFields) -> String {
    super::composition::active(&mut lines, model.active_points(), model.active_aspects());
    lines.push(super::close_tag("chart_analysis"));
    lines.join("\n")
}

pub(super) fn single(model: &dyn ChartFields, subject: Model<'_>) -> String {
    let mut lines = opening(model);
    append(
        &mut lines,
        super::subject_sections::subject(subject, false),
        "  ",
    );
    distributions(&mut lines, model);
    aspects(&mut lines, model.aspects(), false, false);
    finish(lines, model)
}

fn score_fields(score: RelationshipScoreView<'_>) -> (String, &str, bool) {
    match score {
        RelationshipScoreView::Typed(value) => (
            value.score_value.to_string(),
            value.score_description.as_str(),
            value.is_destiny_sign,
        ),
        RelationshipScoreView::Stored(value) => {
            let crate::foundation::json::Value::Object(fields) = value.document() else {
                unreachable!("admitted relationship score")
            };
            let get = |name: &str| {
                fields
                    .iter()
                    .find(|(field, _)| field == name)
                    .map(|(_, value)| value)
                    .expect("admitted score field")
            };
            let crate::foundation::json::Value::Integer(value) = get("score_value") else {
                unreachable!("admitted integer score")
            };
            let crate::foundation::json::Value::String(description) = get("score_description")
            else {
                unreachable!("admitted score description")
            };
            let crate::foundation::json::Value::Bool(destiny) = get("is_destiny_sign") else {
                unreachable!("admitted score boolean")
            };
            (value.to_string(), description, *destiny)
        }
    }
}

pub(super) fn dual(model: &dyn DualFields, first: Model<'_>, second: Model<'_>) -> String {
    dual_fields(
        model,
        first,
        second,
        model.house_comparison(),
        model.relationship_score().map(score_fields),
    )
}

pub(super) fn dual_fields(
    model: &dyn ChartFields,
    first: Model<'_>,
    second: Model<'_>,
    houses: Option<&crate::analysis::house_comparison::HouseComparison>,
    score: Option<(String, &str, bool)>,
) -> String {
    let transit = model.chart_type() == crate::subjects::chart_data::ChartType::Transit;
    let mut lines = opening(model);
    for (subject, second) in [(first, false), (second, true)] {
        let tag = if !second {
            "first_subject"
        } else if transit {
            "transit_subject"
        } else {
            "second_subject"
        };
        lines.push(format!("  {}", super::open_tag(tag, &Attrs::new())));
        append(
            &mut lines,
            super::subject_sections::subject(subject, second && transit),
            "    ",
        );
        lines.push(format!("  {}", super::close_tag(tag)));
    }
    aspects(&mut lines, model.aspects(), true, transit);
    if let Some(houses) = houses {
        append(
            &mut lines,
            super::house_comparison_to_context(houses, transit),
            "  ",
        );
    }
    if let Some((value, description, destiny)) = score {
        let mut attrs = Attrs::new();
        attrs
            .set("value", value)
            .set("description", description)
            .set("destiny_sign", destiny.to_string());
        lines.push(format!(
            "  {}",
            super::self_closing("relationship_score", &attrs)
        ));
    }
    distributions(&mut lines, model);
    finish(lines, model)
}

pub(super) fn moment(model: &TransitMoment) -> String {
    let mut attrs = Attrs::new();
    attrs.set("date", &model.date);
    if model.aspects.is_empty() {
        attrs.set("aspects", "0");
        return super::self_closing("transit_moment", &attrs);
    }
    let mut lines = vec![super::open_tag("transit_moment", &attrs)];
    aspects(&mut lines, &model.aspects, true, true);
    lines.push(super::close_tag("transit_moment"));
    lines.join("\n")
}

pub(super) fn range(model: &TransitsRange) -> String {
    let mut attrs = Attrs::new();
    attrs.set("moments", model.transits.len().to_string());
    attrs.set_opt(
        "subject",
        model.subject.as_ref().map(|subject| subject.name.as_str()),
    );
    if let Some(dates) = model.dates.as_ref().filter(|dates| !dates.is_empty()) {
        attrs
            .set("from_date", &dates[0])
            .set("to_date", &dates[dates.len() - 1]);
    }
    let mut lines = vec![super::open_tag("transit_analysis", &attrs)];
    for transit in &model.transits {
        append(&mut lines, moment(transit), "  ");
    }
    lines.push(super::close_tag("transit_analysis"));
    lines.join("\n")
}
