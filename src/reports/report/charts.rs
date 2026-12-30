//! Typed chart-report composition, ancillary rows and current model metadata.

use super::{
    ActiveAspectConfig, Aspect, ElementDistribution, HouseComparison, PresentationLimit,
    QualityDistribution, ReportGenerator, ReportKind, ReportModel, SubjectView, ascii_table, data,
    humanize, python_float, sanitize, table, value,
};
use crate::analysis::relationship::RelationshipScoreView;
use crate::subjects::chart_data::{Angularity, Stellium};

type TextResult = Result<String, table::TableError>;
fn row(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

struct Distribution {
    counts: Vec<f64>,
    percentages: Vec<String>,
}
struct Chart<'a> {
    aspects: &'a [Aspect],
    points: &'a [String],
    configurations: &'a [ActiveAspectConfig],
    first_angularities: &'a [Angularity],
    first_stelliums: &'a [Stellium],
    second_angularities: &'a [Angularity],
    second_stelliums: &'a [Stellium],
    houses: Option<&'a HouseComparison>,
    score: Option<RelationshipScoreView<'a>>,
    elements: Distribution,
    qualities: Distribution,
}
fn elements(value: &ElementDistribution) -> Distribution {
    Distribution {
        counts: vec![value.fire, value.earth, value.air, value.water],
        percentages: [
            value.fire_percentage,
            value.earth_percentage,
            value.air_percentage,
            value.water_percentage,
        ]
        .iter()
        .map(ToString::to_string)
        .collect(),
    }
}
fn qualities(value: &QualityDistribution) -> Distribution {
    Distribution {
        counts: vec![value.cardinal, value.fixed, value.mutable],
        percentages: [
            value.cardinal_percentage,
            value.fixed_percentage,
            value.mutable_percentage,
        ]
        .iter()
        .map(ToString::to_string)
        .collect(),
    }
}
fn stored_percentages(
    value: &crate::foundation::json::Value,
    names: &[&str],
) -> Result<Vec<String>, table::TableError> {
    use crate::foundation::json::Value;
    let Value::Object(fields) = value else {
        return Err(table::TableError::InvalidModel);
    };
    names
        .iter()
        .map(|name| {
            match fields
                .iter()
                .find(|(field, _)| field == name)
                .map(|(_, value)| value)
            {
                Some(Value::Integer(value)) => Ok(value.to_string()),
                Some(Value::Number(value)) if value.is_i64() || value.is_u64() => {
                    Ok(value.to_string())
                }
                _ => Err(table::TableError::InvalidModel),
            }
        })
        .collect()
}
impl<'a> ReportGenerator<'a> {
    fn chart(self) -> Result<Chart<'a>, table::TableError> {
        macro_rules! single {
            ($chart:expr) => {{
                let chart = $chart;
                Chart {
                    aspects: &chart.aspects,
                    points: &chart.active_points,
                    configurations: &chart.active_aspects,
                    first_angularities: &chart.angularities,
                    first_stelliums: &chart.stelliums,
                    second_angularities: &[],
                    second_stelliums: &[],
                    houses: None,
                    score: None,
                    elements: elements(&chart.element_distribution),
                    qualities: qualities(&chart.quality_distribution),
                }
            }};
        }
        macro_rules! dual {
            ($chart:expr) => {{
                let chart = $chart;
                Chart {
                    aspects: &chart.aspects,
                    points: &chart.active_points,
                    configurations: &chart.active_aspects,
                    first_angularities: &chart.first_subject_angularities,
                    first_stelliums: &chart.first_subject_stelliums,
                    second_angularities: &chart.second_subject_angularities,
                    second_stelliums: &chart.second_subject_stelliums,
                    houses: chart.house_comparison.as_ref(),
                    score: chart
                        .relationship_score
                        .as_ref()
                        .map(RelationshipScoreView::Typed),
                    elements: elements(&chart.element_distribution),
                    qualities: qualities(&chart.quality_distribution),
                }
            }};
        }
        Ok(match self.model {
            ReportModel::SingleChart(chart) => single!(chart),
            ReportModel::CanonicalSingleChart(chart) => single!(chart),
            ReportModel::DualChart(chart) => dual!(chart),
            ReportModel::CanonicalDualChart(chart) => dual!(chart),
            ReportModel::StoredChart(chart) => Chart {
                aspects: chart.aspects(),
                points: chart.active_points(),
                configurations: chart.active_aspects(),
                first_angularities: chart.first_angularities(),
                first_stelliums: chart.first_stelliums(),
                second_angularities: chart.second_angularities(),
                second_stelliums: chart.second_stelliums(),
                houses: chart.house_comparison(),
                score: chart.relationship_score(),
                elements: Distribution {
                    counts: chart.element_totals().to_vec(),
                    percentages: stored_percentages(
                        chart.elements(),
                        &[
                            "fire_percentage",
                            "earth_percentage",
                            "air_percentage",
                            "water_percentage",
                        ],
                    )?,
                },
                qualities: Distribution {
                    counts: chart.quality_totals().to_vec(),
                    percentages: stored_percentages(
                        chart.qualities(),
                        &[
                            "cardinal_percentage",
                            "fixed_percentage",
                            "mutable_percentage",
                        ],
                    )?,
                },
            },
            _ => return Err(table::TableError::InvalidModel),
        })
    }

    pub(super) fn build_single_chart_report(
        self,
        include: bool,
        limit: PresentationLimit,
    ) -> Result<Vec<String>, table::TableError> {
        let subject = self
            .primary_subject()
            .ok_or(table::TableError::MissingCompositeSubject)?;
        let label = self.primary_subject_label();
        let chart = self.chart()?;
        let mut sections = vec![self.subject_data_report(subject, &label)?];
        if let SubjectView::Composite(composite) = subject {
            sections.push(self.subject_data_report(
                SubjectView::Natal(&composite.first_subject),
                "Composite – First Subject",
            )?);
            sections.push(self.subject_data_report(
                SubjectView::Natal(&composite.second_subject),
                "Composite – Second Subject",
            )?);
        }
        sections.extend([
            self.celestial_points_report(subject, &format!("{label} Celestial Points"))?,
            self.lots_report(subject, &format!("{label} Arabic Parts"))?,
            self.fixed_stars_report(subject, &format!("{label} Fixed Stars"))?,
            self.midpoints_report(subject, &format!("{label} Midpoints"))?,
            self.houses_report(subject, &format!("{label} Houses"))?,
            self.dignities_report(subject, &format!("{label} Essential Dignities"))?,
            self.nakshatra_report(subject, &format!("{label} Nakshatras"))?,
            self.gauquelin_report(subject, &format!("{label} Gauquelin Sectors"))?,
            self.lunar_phase_report(subject)?,
            distribution(&chart.elements, true)?,
            distribution(&chart.qualities, false)?,
            angularities(chart.first_angularities, "Angularities")?,
            stelliums(chart.first_stelliums, "Stelliums")?,
            self.active_configuration_report(chart.points, chart.configurations)?,
        ]);
        if include {
            sections.push(self.aspects_report(chart.aspects, false, limit)?);
        }
        Ok(sections)
    }

    pub(super) fn build_dual_chart_report(
        self,
        include: bool,
        limit: PresentationLimit,
    ) -> Result<Vec<String>, table::TableError> {
        let first = self
            .primary_subject()
            .ok_or(table::TableError::InvalidModel)?;
        let second = self.secondary_subject();
        let (first_label, second_label) = self.subject_role_labels();
        let chart = self.chart()?;
        let mut sections = vec![self.subject_data_report(first, first_label)?];
        if let Some(second) = second {
            sections.push(self.subject_data_report(second, second_label)?);
        }
        for (subject, label) in [(Some(first), first_label), (second, second_label)] {
            if let Some(subject) = subject {
                sections.extend([
                    self.celestial_points_report(subject, &format!("{label} Celestial Points"))?,
                    self.lots_report(subject, &format!("{label} Arabic Parts"))?,
                    self.fixed_stars_report(subject, &format!("{label} Fixed Stars"))?,
                    self.midpoints_report(subject, &format!("{label} Midpoints"))?,
                ]);
            }
        }
        for (subject, label) in [(Some(first), first_label), (second, second_label)] {
            if let Some(subject) = subject {
                sections.push(self.houses_report(subject, &format!("{label} Houses"))?);
            }
        }
        for (subject, label) in [(Some(first), first_label), (second, second_label)] {
            if let Some(subject) = subject {
                sections.extend([
                    self.dignities_report(subject, &format!("{label} Essential Dignities"))?,
                    self.nakshatra_report(subject, &format!("{label} Nakshatras"))?,
                    self.gauquelin_report(subject, &format!("{label} Gauquelin Sectors"))?,
                ]);
            }
        }
        sections.extend([
            self.lunar_phase_report(first)?,
            distribution(&chart.elements, true)?,
            distribution(&chart.qualities, false)?,
            angularities(
                chart.first_angularities,
                &format!("{first_label} Angularities"),
            )?,
            stelliums(chart.first_stelliums, &format!("{first_label} Stelliums"))?,
            angularities(
                chart.second_angularities,
                &format!("{second_label} Angularities"),
            )?,
            stelliums(chart.second_stelliums, &format!("{second_label} Stelliums"))?,
            self.house_comparison_report(chart.houses)?,
            self.relationship_score_report(chart.score)?,
            self.active_configuration_report(chart.points, chart.configurations)?,
        ]);
        if include {
            sections.push(self.aspects_report(chart.aspects, true, limit)?);
        }
        Ok(sections)
    }

    pub(super) fn active_configuration_report(
        self,
        points: &[String],
        aspects: &[ActiveAspectConfig],
    ) -> TextResult {
        let mut sections = Vec::new();
        if !points.is_empty() {
            let mut rows = vec![row(&["#", "Active Point"])];
            for (index, point) in points.iter().enumerate() {
                rows.push(row(&[&(index + 1).to_string(), point]));
            }
            sections.push(ascii_table(&rows, Some("Active Celestial Points"))?);
        }
        if !aspects.is_empty() {
            let mut rows = vec![row(&["Aspect", "Orb (°)"])];
            for aspect in aspects {
                rows.push(row(&[&aspect.name, &python_float(aspect.orb)]));
            }
            sections.push(ascii_table(&rows, Some("Active Aspects Configuration"))?);
        }
        Ok(sections.join("\n\n"))
    }

    pub(super) fn house_comparison_report(
        self,
        comparison: Option<&HouseComparison>,
    ) -> TextResult {
        let Some(comparison) = comparison else {
            return Ok(String::new());
        };
        let first = sanitize(&comparison.first_subject_name);
        let second = sanitize(&comparison.second_subject_name);
        let sections = [
            house_table(
                &comparison.first_points_in_second_houses,
                &format!("{first} points in {second} houses"),
                false,
            )?,
            house_table(
                &comparison.second_points_in_first_houses,
                &format!("{second} points in {first} houses"),
                false,
            )?,
            house_table(
                &comparison.first_cusps_in_second_houses,
                &format!("{first} cusps in {second} houses"),
                true,
            )?,
            house_table(
                &comparison.second_cusps_in_first_houses,
                &format!("{second} cusps in {first} houses"),
                true,
            )?,
        ];
        Ok(sections
            .into_iter()
            .filter(|section| !section.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n"))
    }

    pub(super) fn relationship_score_report(
        self,
        score: Option<RelationshipScoreView<'_>>,
    ) -> TextResult {
        #[derive(serde::Deserialize)]
        struct Score {
            score_value: data::Integer,
            score_description: String,
            is_destiny_sign: bool,
            aspects: Vec<crate::analysis::relationship::RelationshipScoreAspect>,
        }
        // The typed model also carries both complete subjects, which this
        // section never shows; project only the fields read above.
        #[derive(serde::Serialize)]
        struct TypedScore<'a> {
            score_value: i64,
            score_description: &'a crate::analysis::relationship::RelationshipScoreDescription,
            is_destiny_sign: bool,
            aspects: &'a [crate::analysis::relationship::RelationshipScoreAspect],
        }
        let score: Score = match score {
            None => return Ok(String::new()),
            Some(RelationshipScoreView::Typed(score)) => value::read(&TypedScore {
                score_value: score.score_value,
                score_description: &score.score_description,
                is_destiny_sign: score.is_destiny_sign,
                aspects: &score.aspects,
            })?,
            Some(RelationshipScoreView::Stored(score)) => value::read_stored(score.document())?,
        };
        let mut sections = vec![ascii_table(
            &[
                row(&["Metric", "Value"]),
                row(&["Score", &score.score_value.to_string()]),
                row(&["Description", &score.score_description]),
                row(&[
                    "Destiny Signature",
                    if score.is_destiny_sign { "Yes" } else { "No" },
                ]),
            ],
            Some("Relationship Score Summary"),
        )?];
        if !score.aspects.is_empty() {
            let mut rows = vec![row(&["Point 1", "Aspect", "Point 2", "Orb"])];
            for aspect in &score.aspects {
                rows.push(row(&[
                    &humanize(&aspect.p1_name),
                    &aspect.aspect,
                    &humanize(&aspect.p2_name),
                    &format!("{:.2}°", aspect.orbit),
                ]));
            }
            sections.push(ascii_table(&rows, Some("Score Supporting Aspects"))?);
        }
        Ok(sections.join("\n\n"))
    }

    pub(super) fn extract_year(iso: Option<&str>) -> Option<String> {
        iso.filter(|iso| !iso.is_empty())
            .and_then(|iso| crate::foundation::utilities::format_iso_display(iso, "%Y").ok())
    }
    pub(super) fn format_date_iso(iso: Option<&str>) -> String {
        iso.filter(|iso| !iso.is_empty())
            .map_or_else(String::new, |iso| {
                crate::foundation::utilities::format_iso_display(iso, "%Y-%m-%d")
                    .unwrap_or_else(|_| iso.to_owned())
            })
    }
    pub(super) fn primary_subject_label(self) -> String {
        match self.chart_type() {
            "Composite" => "Composite Chart".into(),
            "SingleReturnChart" => format!(
                "{} Chart",
                crate::techniques::returns::return_label_keys(
                    self.primary_subject()
                        .and_then(|subject| self.chart_return_type(subject))
                )
                .1
            ),
            "" => "Chart".into(),
            label => label.to_owned(),
        }
    }
    pub(super) fn subject_role_labels(self) -> (&'static str, &'static str) {
        match self.chart_type() {
            "Transit" => ("Natal Subject", "Transit Subject"),
            "Synastry" => ("First Subject", "Second Subject"),
            "DualReturnChart" => ("Natal Subject", "Return Subject"),
            "Progression" => ("Natal Subject", "Progressed Subject"),
            _ => ("Primary Subject", "Secondary Subject"),
        }
    }
    pub(super) fn chart_title(self) -> String {
        let Some(primary) = self.primary_subject() else {
            return String::new();
        };
        let name = sanitize(primary.name());
        let secondary = self.secondary_subject();
        let title = if self.kind() == ReportKind::Subject {
            format!("{name} — Subject Report")
        } else {
            match self.chart_type() {
                "Natal" => format!("{name} — Natal Chart Report"),
                "Composite" => match primary {
                    SubjectView::Composite(composite) => format!(
                        "{} & {} — Composite Report",
                        sanitize(&composite.first_subject.name),
                        sanitize(&composite.second_subject.name)
                    ),
                    _ => format!("{name} — Composite Report"),
                },
                "SingleReturnChart" => format!(
                    "{name} — {} {}",
                    crate::techniques::returns::return_label_keys(self.chart_return_type(primary))
                        .1,
                    Self::extract_year(primary.iso_local()).unwrap_or_default()
                )
                .trim()
                .to_owned(),
                "Transit" => format!(
                    "{name} — Transit {}",
                    Self::format_date_iso(secondary.and_then(SubjectView::iso_local))
                )
                .trim()
                .to_owned(),
                "Synastry" => format!(
                    "{name} & {} — Synastry Report",
                    secondary
                        .map_or_else(|| "Unknown".to_owned(), |subject| sanitize(subject.name()))
                ),
                "DualReturnChart" => format!(
                    "{name} — {} Comparison {}",
                    crate::techniques::returns::return_label_keys(
                        secondary.and_then(|subject| self.chart_return_type(subject))
                    )
                    .1,
                    Self::extract_year(secondary.and_then(SubjectView::iso_local))
                        .unwrap_or_default()
                )
                .trim()
                .to_owned(),
                "Progression" => format!("{name} — Secondary Progression").trim().to_owned(),
                _ => format!("{name} — Chart Report"),
            }
        };
        banner(&title)
    }
}

fn distribution(value: &Distribution, elements: bool) -> TextResult {
    let total = value
        .counts
        .iter()
        .copied()
        .reduce(|first, second| first + second)
        .unwrap_or(0.0);
    if total == 0.0 {
        return Ok(String::new());
    }
    let labels: &[&str] = if elements {
        &["Fire 🔥", "Earth 🌍", "Air 💨", "Water 💧"]
    } else {
        &["Cardinal", "Fixed", "Mutable"]
    };
    let mut rows = vec![row(&[
        if elements { "Element" } else { "Quality" },
        "Count",
        "Percentage",
    ])];
    for ((label, count), percentage) in labels.iter().zip(&value.counts).zip(&value.percentages) {
        rows.push(row(&[
            label,
            &python_float(*count),
            &format!("{percentage}%"),
        ]));
    }
    rows.push(row(&["Total", &python_float(total), "100%"]));
    ascii_table(
        &rows,
        Some(if elements {
            "Element Distribution"
        } else {
            "Quality Distribution"
        }),
    )
}
fn angularities(values: &[Angularity], title: &str) -> TextResult {
    if values.is_empty() {
        return Ok(String::new());
    }
    let mut rows = vec![row(&["Point", "Angle", "Distance"])];
    for value in values {
        rows.push(row(&[
            &humanize(&value.point),
            &humanize(&value.angle),
            &format!("{:.2}°", value.distance),
        ]));
    }
    ascii_table(&rows, Some(title))
}
fn stelliums(values: &[Stellium], title: &str) -> TextResult {
    if values.is_empty() {
        return Ok(String::new());
    }
    let mut rows = vec![row(&["House", "Count", "Points"])];
    for value in values {
        rows.push(row(&[
            &value.house.to_string(),
            &value.points.len().to_string(),
            &value
                .points
                .iter()
                .map(|point| humanize(point))
                .collect::<Vec<_>>()
                .join(", "),
        ]));
    }
    ascii_table(&rows, Some(title))
}
fn house_table(
    values: &[crate::analysis::house_comparison::PointInHouse],
    title: &str,
    cusps: bool,
) -> TextResult {
    if values.is_empty() {
        return Ok(String::new());
    }
    let mut rows = vec![if cusps {
        row(&["Point", "Projected House", "Sign", "Degree"])
    } else {
        row(&["Point", "Owner House", "Projected House", "Sign", "Degree"])
    }];
    for point in values {
        let mut cells = vec![format!(
            "{} – {}",
            sanitize(&point.point_owner_name),
            humanize(&point.point_name)
        )];
        if !cusps {
            cells.push(
                if point.point_owner_house_number.is_some()
                    || point
                        .point_owner_house_name
                        .as_ref()
                        .is_some_and(|name| !name.is_empty())
                {
                    format!(
                        "{} ({})",
                        point
                            .point_owner_house_number
                            .filter(|number| *number != 0)
                            .map_or_else(|| "-".into(), |number| number.to_string()),
                        point
                            .point_owner_house_name
                            .as_deref()
                            .filter(|name| !name.is_empty())
                            .map_or_else(|| "-".into(), humanize)
                    )
                } else {
                    "-".into()
                },
            );
        }
        cells.extend([
            format!(
                "{} ({})",
                point.projected_house_number,
                humanize(&point.projected_house_name)
            ),
            point.point_sign.clone(),
            format!(
                "{}°",
                crate::foundation::utilities::format_degrees_below_bound(
                    point.point_degree,
                    30.0,
                    2
                )
            ),
        ]);
        rows.push(cells);
    }
    ascii_table(&rows, Some(title))
}
pub(super) fn banner(title: &str) -> String {
    let separator = "=".repeat(title.chars().count());
    format!("\n{separator}\n{title}\n{separator}\n")
}
