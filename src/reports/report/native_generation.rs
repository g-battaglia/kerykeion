//! Typed report dispatch and canonical section/title joining.

use super::{PresentationLimit, ReportGenerator, ReportKind, ReportModel, table::TableError};

fn build(
    generator: ReportGenerator<'_>,
    include: bool,
    limit: PresentationLimit,
) -> Result<Vec<String>, TableError> {
    match generator.kind() {
        ReportKind::Subject => generator.build_subject_report(),
        ReportKind::SingleChart => generator.build_single_chart_report(include, limit),
        ReportKind::DualChart => generator.build_dual_chart_report(include, limit),
        _ => generator.technique_sections(),
    }
}

pub(super) fn generate(
    generator: ReportGenerator<'_>,
    include: Option<bool>,
    limit: Option<Option<usize>>,
) -> Result<String, TableError> {
    let prepared = generator.prepare_technique()?;
    let generator = match prepared.as_ref() {
        Some(model) => ReportGenerator {
            model: ReportModel::Technique(model),
            ..generator
        },
        None => generator,
    };
    let sections = build(
        generator,
        include.unwrap_or(generator.include_aspects_default),
        limit
            .map(PresentationLimit::from)
            .unwrap_or(generator.max_aspects_default),
    )?;
    let title = generator.build_title();
    let mut parts = vec![title.trim_matches('\n').to_owned()];
    parts.extend(sections.into_iter().filter(|section| !section.is_empty()));
    Ok(parts.join("\n\n"))
}

pub(super) fn sections(
    generator: ReportGenerator<'_>,
    include: bool,
    limit: PresentationLimit,
) -> Result<Vec<String>, TableError> {
    let prepared = generator.prepare_technique()?;
    let generator = match prepared.as_ref() {
        Some(model) => ReportGenerator {
            model: ReportModel::Technique(model),
            ..generator
        },
        None => generator,
    };
    build(generator, include, limit)
}
