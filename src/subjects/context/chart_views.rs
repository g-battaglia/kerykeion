//! Borrowed typed chart views and direct section delegation.
//! Chart, subject and transit sections use their direct typed renderers.

use super::model_fields;
use crate::{
    analysis::{
        aspects::{ActiveAspectConfig, Aspect},
        house_comparison::HouseComparison,
        relationship::RelationshipScoreView,
    },
    foundation::models::{ChartPoint, Subject},
    subjects::{
        chart_data::{DualChartData, ElementDistribution, QualityDistribution, SingleChartData},
        composite::CompositeSubject,
    },
    techniques::{
        returns::ReturnSubject,
        transits::{TransitMoment, TransitsRange},
    },
};

/// Borrowed model variants reached by the five chart composition entry points.
#[derive(Clone, Copy)]
pub(super) enum Model<'a> {
    Subject(&'a Subject, Option<&'a [ChartPoint]>),
    Composite(&'a CompositeSubject),
    Return(&'a ReturnSubject),
    Single(&'a SingleChartData),
    Dual(&'a DualChartData),
    SingleDocument(&'a dyn ChartFields, &'a Model<'a>),
    DualDocument(&'a dyn DualFields, &'a Model<'a>, &'a Model<'a>),
}

/// Borrow either the original typed storage or admitted lossless percentages.
/// Both alternatives feed the same distribution policy; no total is recalculated.
#[derive(Clone, Copy)]
pub(super) enum Distribution<'a> {
    Elements(&'a ElementDistribution),
    Qualities(&'a QualityDistribution),
    Stored(&'a crate::foundation::json::Value),
    ElementPercentages(&'a [i64; 4]),
    QualityPercentages(&'a [i64; 3]),
}

/// Borrow only the chart fields consumed by semantic XML.
///
/// Values are supplied by an already validated typed/public model. This view
/// owns no chart, computes no analysis and retains no caller state after render.
/// It intentionally does not require angularities, stelliums or distribution
/// totals, which the XML converter never reads.
#[derive(Clone, Copy)]
pub struct ChartContext<'a> {
    /// Supplied chart role, including transit-specific subject labels.
    pub chart_type: crate::subjects::chart_data::ChartType,
    /// Supplied aspect rows in their original order; degrees remain degrees.
    pub aspects: &'a [Aspect],
    /// Fire, earth, air and water percentages, without normalization.
    pub element_percentages: [i64; 4],
    /// Cardinal, fixed and mutable percentages, without normalization.
    pub quality_percentages: [i64; 3],
    /// Active point spellings in their declared order.
    pub active_points: &'a [String],
    /// Active aspect names and degree orbs in their declared order.
    pub active_aspects: &'a [ActiveAspectConfig],
}

/// The three supplied relationship fields consumed by the XML summary.
/// No scoring, score-band lookup, subject list or breakdown is required.
#[derive(Clone, Copy)]
pub struct RelationshipContext<'a> {
    /// Supplied signed score, with no scoring-domain calculation.
    pub score_value: i64,
    /// Supplied display description.
    pub score_description: &'a str,
    /// Supplied destiny-sign flag.
    pub is_destiny_sign: bool,
}

impl ChartContext<'_> {
    /// Render a single chart using the shared subject/analysis XML kernel.
    /// The original nominal subject remains borrowed for this call only.
    pub fn render_single(&self, subject: super::ChartSubject<'_>) -> String {
        super::chart_sections::single(self, subject.model())
    }

    /// Render a dual chart using the same roles, sections and XML kernel.
    /// Optional analyses remain absent when omitted; no values are derived.
    pub fn render_dual(
        &self,
        first: super::ChartSubject<'_>,
        second: super::ChartSubject<'_>,
        houses: Option<&HouseComparison>,
        score: Option<RelationshipContext<'_>>,
    ) -> String {
        super::chart_sections::dual_fields(
            self,
            first.model(),
            second.model(),
            houses,
            score.map(|score| {
                (
                    score.score_value.to_string(),
                    score.score_description,
                    score.is_destiny_sign,
                )
            }),
        )
    }
}

impl ChartFields for ChartContext<'_> {
    fn chart_type(&self) -> crate::subjects::chart_data::ChartType {
        self.chart_type
    }
    fn aspects(&self) -> &[Aspect] {
        self.aspects
    }
    fn elements(&self) -> Distribution<'_> {
        Distribution::ElementPercentages(&self.element_percentages)
    }
    fn qualities(&self) -> Distribution<'_> {
        Distribution::QualityPercentages(&self.quality_percentages)
    }
    fn active_points(&self) -> &[String] {
        self.active_points
    }
    fn active_aspects(&self) -> &[ActiveAspectConfig] {
        self.active_aspects
    }
}

/// Borrow only common chart analyses/configuration from an existing model.
/// Subject storage remains generic and is never exposed as a substitute class.
pub(super) trait ChartFields {
    /// Read the already admitted single/dual chart literal.
    fn chart_type(&self) -> crate::subjects::chart_data::ChartType;
    /// Borrow supplied aspects; their coordinates stay in degrees.
    fn aspects(&self) -> &[Aspect];
    /// Borrow supplied element totals and percentages without normalization.
    fn elements(&self) -> Distribution<'_>;
    /// Borrow supplied modality totals and percentages without normalization.
    fn qualities(&self) -> Distribution<'_>;
    /// Borrow active point names in their original order.
    fn active_points(&self) -> &[String];
    /// Borrow the current aspect names and degree orbs without rebuilding them.
    fn active_aspects(&self) -> &[ActiveAspectConfig];
}

impl<S> ChartFields for SingleChartData<S> {
    fn chart_type(&self) -> crate::subjects::chart_data::ChartType {
        self.chart_type
    }
    fn aspects(&self) -> &[Aspect] {
        &self.aspects
    }
    fn elements(&self) -> Distribution<'_> {
        Distribution::Elements(&self.element_distribution)
    }
    fn qualities(&self) -> Distribution<'_> {
        Distribution::Qualities(&self.quality_distribution)
    }
    fn active_points(&self) -> &[String] {
        &self.active_points
    }
    fn active_aspects(&self) -> &[ActiveAspectConfig] {
        &self.active_aspects
    }
}

impl<F, S> ChartFields for DualChartData<F, S> {
    fn chart_type(&self) -> crate::subjects::chart_data::ChartType {
        self.chart_type
    }
    fn aspects(&self) -> &[Aspect] {
        &self.aspects
    }
    fn elements(&self) -> Distribution<'_> {
        Distribution::Elements(&self.element_distribution)
    }
    fn qualities(&self) -> Distribution<'_> {
        Distribution::Qualities(&self.quality_distribution)
    }
    fn active_points(&self) -> &[String] {
        &self.active_points
    }
    fn active_aspects(&self) -> &[ActiveAspectConfig] {
        &self.active_aspects
    }
}

/// Borrow the dual-only optional analyses without changing their null defaults.
pub(super) trait DualFields: ChartFields {
    /// Borrow a supplied house comparison; absent analysis stays absent.
    fn house_comparison(&self) -> Option<&HouseComparison>;
    /// Borrow a supplied relationship score without deriving a replacement.
    fn relationship_score(&self) -> Option<RelationshipScoreView<'_>>;
}

impl<F, S> DualFields for DualChartData<F, S> {
    fn house_comparison(&self) -> Option<&HouseComparison> {
        self.house_comparison.as_ref()
    }
    fn relationship_score(&self) -> Option<RelationshipScoreView<'_>> {
        self.relationship_score
            .as_ref()
            .map(RelationshipScoreView::Typed)
    }
}

/// Borrow the single shared stored-chart owner after its complete admission.
/// Decoding, defaults and checked capacities remain with that owner; context
/// only exposes references to the same section and distribution policies.
impl ChartFields for crate::subjects::chart_data::StoredChartDocument {
    fn chart_type(&self) -> crate::subjects::chart_data::ChartType {
        self.chart_type()
    }
    fn aspects(&self) -> &[Aspect] {
        self.aspects()
    }
    fn elements(&self) -> Distribution<'_> {
        Distribution::Stored(self.elements())
    }
    fn qualities(&self) -> Distribution<'_> {
        Distribution::Stored(self.qualities())
    }
    fn active_points(&self) -> &[String] {
        self.active_points()
    }
    fn active_aspects(&self) -> &[ActiveAspectConfig] {
        self.active_aspects()
    }
}

impl DualFields for crate::subjects::chart_data::StoredChartDocument {
    fn house_comparison(&self) -> Option<&HouseComparison> {
        self.house_comparison()
    }
    fn relationship_score(&self) -> Option<RelationshipScoreView<'_>> {
        self.relationship_score()
    }
}

/// Execute one borrowed typed subject through the same live field/section policy.
pub(super) fn subject(model: Model<'_>, transit: bool) -> String {
    super::subject_sections::subject(model, transit)
}

/// Execute one borrowed typed chart through shared section and helper ordering.
pub(super) fn chart(model: Model<'_>, _dual: bool) -> String {
    match model {
        Model::Single(chart) => {
            super::chart_sections::single(chart, Model::Subject(&chart.subject, None))
        }
        Model::Dual(chart) => super::chart_sections::dual(
            chart,
            Model::Subject(&chart.first_subject, None),
            Model::Subject(&chart.second_subject, None),
        ),
        Model::SingleDocument(chart, subject) => super::chart_sections::single(chart, *subject),
        Model::DualDocument(chart, first, second) => {
            super::chart_sections::dual(chart, *first, *second)
        }
        _ => unreachable!("chart renderer requires a canonical chart owner"),
    }
}

/// Render a supplied single-model schema with its retained canonical subject.
/// References last only for this synchronous policy call; no subject copy is stored.
pub(super) fn single_document<S>(chart: &SingleChartData<S>, subject: Model<'_>) -> String {
    self::chart(Model::SingleDocument(chart, &subject), false)
}

/// Render a supplied dual-model schema with both retained canonical subjects.
/// The same role/section policy operates over the existing borrowed class adapters.
pub(super) fn dual_document<F, S>(
    chart: &DualChartData<F, S>,
    first: Model<'_>,
    second: Model<'_>,
) -> String {
    self::chart(Model::DualDocument(chart, &first, &second), true)
}

/// Render the shared admitted chart owner through unchanged context policies.
/// Subjects retain their actual canonical classes; stored percentages remain
/// borrowed lossless operands. No context-local decoder or chart is constructed.
pub(super) fn stored_chart(document: &crate::subjects::chart_data::StoredChartDocument) -> String {
    let first = super::ChartSubject::from(document.first_subject().as_ref()).model();
    if document.is_single() {
        chart(Model::SingleDocument(document, &first), false)
    } else {
        let second = super::ChartSubject::from(
            document
                .second_subject()
                .expect("admitted dual subject")
                .as_ref(),
        )
        .model();
        chart(Model::DualDocument(document, &first, &second), true)
    }
}

/// Execute one borrowed typed transit moment through shared aspect services.
pub(super) fn moment(model: &TransitMoment) -> String {
    super::chart_sections::moment(model)
}

/// Render the supplied moments, dates and natal name without object protocols.
pub(super) fn range(model: &TransitsRange) -> String {
    super::chart_sections::range(model)
}

/// Render the supplied fixed percentage fields without a model interpreter.
pub(super) fn distribution(
    elements: Option<&ElementDistribution>,
    qualities: Option<&QualityDistribution>,
) -> String {
    if let Some(model) = elements {
        model_fields::distribution(
            true,
            [
                model.fire_percentage,
                model.earth_percentage,
                model.air_percentage,
                model.water_percentage,
            ]
            .map(|value| value.to_string()),
        )
    } else {
        let model = qualities.expect("typed quality operand");
        model_fields::distribution(
            false,
            [
                model.cardinal_percentage,
                model.fixed_percentage,
                model.mutable_percentage,
            ]
            .map(|value| value.to_string()),
        )
    }
}

/// Render admitted integer metadata without narrowing its original precision.
pub(super) fn distribution_stored(
    document: &crate::foundation::json::Value,
    elements: bool,
) -> String {
    let crate::foundation::json::Value::Object(fields) = document else {
        unreachable!("admitted distribution object")
    };
    model_fields::distribution(
        elements,
        model_fields::distribution_fields(elements)
            .iter()
            .map(|(_, name)| {
                let value = fields
                    .iter()
                    .find(|(field, _)| field == name)
                    .map(|(_, value)| value);
                let Some(crate::foundation::json::Value::Integer(value)) = value else {
                    unreachable!("admitted distribution integer")
                };
                value.to_string()
            }),
    )
}
