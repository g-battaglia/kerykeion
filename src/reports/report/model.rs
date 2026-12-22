//! Borrowed report classification, without projecting or replacing model data.
//!
//! The descriptor answers only dispatch, title-label and subject-role questions.
//! Technique conversion is a separate, fallible step that keeps its typed or
//! stored reader. Chart-section operands retain their existing owners, and
//! constructing a descriptor does not serialize either model.

use super::{ReportGenerator, ReportKind, ReportModel, SubjectView, data, table, value};
use crate::subjects::chart_data::ChartType;

/// Standalone categories shared by native, stored and prepared report inputs.
/// This is classification only, not a wrapper around their model data.
enum TechniqueClass {
    Moon,
    Profections,
    Firdaria,
    Horary,
    Receptions,
    Dominants,
    Releasing,
}

/// Related presentation facts borrowed from one supported report input.
///
/// A missing composite link remains missing. A dual kind does not depend on
/// whether its optional secondary view is populated, and no subject is cloned.
pub(super) struct ReportDescriptor<'a> {
    pub(super) kind: ReportKind,
    pub(super) chart_type: &'a str,
    pub(super) primary: Option<SubjectView<'a>>,
    pub(super) secondary: Option<SubjectView<'a>>,
}

impl<'a> ReportDescriptor<'a> {
    /// Classify a raw subject without giving it a chart-data label.
    fn subject(subject: SubjectView<'a>) -> Self {
        Self {
            kind: ReportKind::Subject,
            chart_type: "Subject",
            primary: Some(subject),
            secondary: None,
        }
    }

    /// Retain the single chart's actual primary owner, including absent linkage.
    fn single(chart_type: &'a str, primary: Option<SubjectView<'a>>) -> Self {
        Self {
            kind: ReportKind::SingleChart,
            chart_type,
            primary,
            secondary: None,
        }
    }

    /// Retain both dual roles independently of the public display label.
    fn dual(
        chart_type: &'a str,
        primary: SubjectView<'a>,
        secondary: Option<SubjectView<'a>>,
    ) -> Self {
        Self {
            kind: ReportKind::DualChart,
            chart_type,
            primary: Some(primary),
            secondary,
        }
    }

    /// Standalone techniques have labels and dispatch kinds, but no subjects.
    fn technique(class: TechniqueClass) -> Self {
        let (kind, chart_type) = match class {
            TechniqueClass::Moon => (ReportKind::MoonPhaseOverview, "MoonPhaseOverview"),
            TechniqueClass::Profections => (ReportKind::Profections, "Profections"),
            TechniqueClass::Firdaria => (ReportKind::Firdaria, "Firdaria"),
            TechniqueClass::Horary => (ReportKind::HoraryIndicators, "HoraryIndicators"),
            TechniqueClass::Receptions => (ReportKind::MutualReceptions, "MutualReceptions"),
            TechniqueClass::Dominants => (ReportKind::Dominants, "Dominants"),
            TechniqueClass::Releasing => (ReportKind::ZodiacalReleasing, "ZodiacalReleasing"),
        };
        Self {
            kind,
            chart_type,
            primary: None,
            secondary: None,
        }
    }
}

impl<'a> ReportGenerator<'a> {
    /// Project standalone operands only when report sections are requested.
    ///
    /// Native serialization and stored-document projection retain their distinct
    /// scalar readers. Charts and already prepared techniques need no conversion.
    /// The first projection/table error propagates before any title is rendered.
    pub(super) fn prepare_technique(self) -> Result<Option<data::Technique>, table::TableError> {
        use data::Technique;
        Ok(Some(match self.model {
            ReportModel::MoonPhaseOverview(model) => Technique::Moon(value::read(model)?),
            ReportModel::StoredMoonOverview(model) => {
                Technique::Moon(value::read_stored(model.document())?)
            }
            ReportModel::Profections(model) => Technique::Profections(value::read(model)?),
            ReportModel::StoredProfections(model) => {
                Technique::Profections(value::read_stored(model.document())?)
            }
            ReportModel::Firdaria(model) => Technique::Firdaria(value::read(model)?),
            ReportModel::StoredFirdaria(model) => {
                Technique::Firdaria(value::read_stored(model.document())?)
            }
            ReportModel::Horary(model) => Technique::Horary(value::read(model)?),
            ReportModel::StoredHorary(model) => {
                Technique::Horary(value::read_stored(model.document())?)
            }
            ReportModel::Receptions(model) => Technique::Receptions(value::read(model)?),
            ReportModel::Dominants(model) => Technique::Dominants(value::read(model)?),
            ReportModel::StoredDominants(model) => {
                Technique::Dominants(value::read_stored(model.document())?)
            }
            ReportModel::ZodiacalReleasing(model) => Technique::Releasing(value::read(model)?),
            ReportModel::StoredZodiacalReleasing(model) => {
                Technique::Releasing(value::read_stored(model.document())?)
            }
            _ => return Ok(None),
        }))
    }

    /// Resolve classification and borrowed subject roles in one exhaustive match.
    ///
    /// Stored inputs keep their admitted canonical subject classes. Flattened
    /// composite charts use only the explicit original-composite link; a natal
    /// projection must not stand in for missing composite provenance.
    pub(super) fn descriptor(self) -> ReportDescriptor<'a> {
        match self.model {
            ReportModel::Subject(subject) => ReportDescriptor::subject(SubjectView::Natal(subject)),
            ReportModel::Composite(subject) => {
                ReportDescriptor::subject(SubjectView::Composite(subject))
            }
            ReportModel::Return(subject) => ReportDescriptor::subject(SubjectView::Return(subject)),
            ReportModel::SingleChart(chart) => ReportDescriptor::single(
                chart.chart_type.as_str(),
                match chart.chart_type {
                    ChartType::Composite => self.composite_subject.map(SubjectView::Composite),
                    _ => Some(SubjectView::Natal(&chart.subject)),
                },
            ),
            ReportModel::CanonicalSingleChart(chart) => ReportDescriptor::single(
                chart.chart_type.as_str(),
                Some(chart.subject.as_ref().into()),
            ),
            ReportModel::DualChart(chart) => ReportDescriptor::dual(
                chart.chart_type.as_str(),
                SubjectView::Natal(&chart.first_subject),
                Some(SubjectView::Natal(&chart.second_subject)),
            ),
            ReportModel::CanonicalDualChart(chart) => ReportDescriptor::dual(
                chart.chart_type.as_str(),
                chart.first_subject.as_ref().into(),
                Some(chart.second_subject.as_ref().into()),
            ),
            ReportModel::StoredChart(chart) => {
                let primary = chart.first_subject().as_ref().into();
                if chart.is_single() {
                    ReportDescriptor::single(chart.chart_type().as_str(), Some(primary))
                } else {
                    ReportDescriptor::dual(
                        chart.chart_type().as_str(),
                        primary,
                        chart
                            .second_subject()
                            .map(|subject| subject.as_ref().into()),
                    )
                }
            }
            ReportModel::Technique(technique) => {
                ReportDescriptor::technique(prepared_technique_class(technique))
            }
            ReportModel::MoonPhaseOverview(_) | ReportModel::StoredMoonOverview(_) => {
                ReportDescriptor::technique(TechniqueClass::Moon)
            }
            ReportModel::Profections(_) | ReportModel::StoredProfections(_) => {
                ReportDescriptor::technique(TechniqueClass::Profections)
            }
            ReportModel::Firdaria(_) | ReportModel::StoredFirdaria(_) => {
                ReportDescriptor::technique(TechniqueClass::Firdaria)
            }
            ReportModel::Horary(_) | ReportModel::StoredHorary(_) => {
                ReportDescriptor::technique(TechniqueClass::Horary)
            }
            ReportModel::Receptions(_) => ReportDescriptor::technique(TechniqueClass::Receptions),
            ReportModel::Dominants(_) | ReportModel::StoredDominants(_) => {
                ReportDescriptor::technique(TechniqueClass::Dominants)
            }
            ReportModel::ZodiacalReleasing(_) | ReportModel::StoredZodiacalReleasing(_) => {
                ReportDescriptor::technique(TechniqueClass::Releasing)
            }
        }
    }
}

/// Derive prepared technique metadata directly from its seven variants.
/// No general report kind can reach a standalone-only guard through this path.
fn prepared_technique_class(technique: &data::Technique) -> TechniqueClass {
    match technique {
        data::Technique::Moon(_) => TechniqueClass::Moon,
        data::Technique::Profections(_) => TechniqueClass::Profections,
        data::Technique::Firdaria(_) => TechniqueClass::Firdaria,
        data::Technique::Horary(_) => TechniqueClass::Horary,
        data::Technique::Receptions(_) => TechniqueClass::Receptions,
        data::Technique::Dominants(_) => TechniqueClass::Dominants,
        data::Technique::Releasing(_) => TechniqueClass::Releasing,
    }
}
