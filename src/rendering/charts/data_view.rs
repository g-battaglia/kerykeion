//! Borrowed fields of the actual canonical and legacy dated chart-data owners.
//!
//! Only references, canonical kind values, supplied float totals and SubjectRef
//! values are copied. No model, point, analysis collection, serializer or calculation is
//! allocated or invoked by these storage adapters.

use crate::analysis::aspects::Aspect;
use crate::analysis::relationship::RelationshipScoreView;
use crate::foundation::models::{Subject, SubjectRef};
use crate::subjects::chart_data::{
    Angularity, ChartData, ChartSubjectRef, ChartType, CompositeInfo, DualChartData,
    SingleChartData, Stellium, StoredChartDocument,
};
use crate::subjects::composite::CompositeSubject;
use crate::techniques::returns::ReturnType;

/// Borrow the original typed chart or the single admitted stored-chart owner.
/// Shape and field access remain storage operations, without model substitution.
#[derive(Clone, Copy)]
pub(super) enum ChartSource<'a> {
    Typed(&'a ChartData),
    Stored(&'a StoredChartDocument),
}

impl std::fmt::Debug for ChartSource<'_> {
    /// Preserve typed drawer Debug output while exposing the actual stored owner.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Typed(data) => std::fmt::Debug::fmt(data, formatter),
            Self::Stored(data) => std::fmt::Debug::fmt(data, formatter),
        }
    }
}

impl<'a> ChartSource<'a> {
    /// Return the original declared chart kind without inferring its shape.
    pub fn chart_type(self) -> ChartType {
        match self {
            Self::Typed(data) => data.chart_type(),
            Self::Stored(data) => data.chart_type(),
        }
    }
    /// Retain the actual single/dual storage shape, including legacy typed data.
    pub fn is_dual(self) -> bool {
        match self {
            Self::Typed(ChartData::Dual(_) | ChartData::CanonicalDual(_)) => true,
            Self::Typed(ChartData::Single(_) | ChartData::CanonicalSingle(_)) => false,
            Self::Stored(data) => !data.is_single(),
        }
    }
    /// Borrow active point declarations in the original supplied order.
    pub fn active_points(self) -> &'a [String] {
        match self {
            Self::Typed(ChartData::Single(data)) => &data.active_points,
            Self::Typed(ChartData::CanonicalSingle(data)) => &data.active_points,
            Self::Typed(ChartData::Dual(data)) => &data.active_points,
            Self::Typed(ChartData::CanonicalDual(data)) => &data.active_points,
            Self::Stored(data) => data.active_points(),
        }
    }
    /// Borrow each actual subject for the existing display-settings pass.
    pub fn subjects(self) -> Vec<SubjectRef<'a>> {
        if self.is_dual() {
            let data = dual_data(self);
            vec![data.first_subject, data.second_subject]
        } else {
            vec![single_data(self).subject]
        }
    }
}

/// Borrow actual composite provenance or the separate legacy wheel sidecar.
/// Canonical chart subjects always retain their real parent owners; this view
/// performs no parent clone, wheel conversion or metadata serialization.
#[derive(Clone, Copy)]
pub(super) enum CompositeView<'a> {
    Canonical(&'a CompositeSubject),
    Legacy(&'a CompositeInfo),
}

impl<'a> CompositeView<'a> {
    /// Borrow the actual first parent in its original dated class.
    pub fn first_subject(self) -> &'a Subject {
        match self {
            Self::Canonical(v) => &v.first_subject,
            Self::Legacy(v) => &v.first_subject,
        }
    }
    /// Borrow the actual second parent, without reconstructing a wheel.
    pub fn second_subject(self) -> &'a Subject {
        match self {
            Self::Canonical(v) => &v.second_subject,
            Self::Legacy(v) => &v.second_subject,
        }
    }
    /// Read the original known/unknown composite sect.
    pub fn is_diurnal(self) -> Option<bool> {
        match self {
            Self::Canonical(v) => v.is_diurnal,
            Self::Legacy(v) => v.is_diurnal,
        }
    }
}

/// Borrow one single chart's original fields without changing its subject class.
#[derive(Clone, Copy)]
pub(super) struct SingleView<'a> {
    pub chart_type: ChartType,
    pub subject: SubjectRef<'a>,
    pub element_totals: [f64; 4],
    pub quality_totals: [f64; 3],
    pub aspects: &'a [Aspect],
    pub angularities: &'a [Angularity],
    pub stelliums: &'a [Stellium],
    pub single_return_type: Option<ReturnType>,
    pub composite_info: Option<CompositeView<'a>>,
}

/// Borrow one dual chart's stored fields and distinct dated/base subject owners.
#[derive(Clone, Copy)]
pub(super) struct DualView<'a> {
    pub chart_type: ChartType,
    pub first_subject: SubjectRef<'a>,
    pub second_subject: SubjectRef<'a>,
    pub aspects: &'a [Aspect],
    pub relationship_score: Option<RelationshipScoreView<'a>>,
    pub element_totals: [f64; 4],
    pub quality_totals: [f64; 3],
    pub first_subject_angularities: &'a [Angularity],
    pub first_subject_stelliums: &'a [Stellium],
    pub second_subject_angularities: &'a [Angularity],
    pub second_subject_stelliums: &'a [Stellium],
    pub active_points: &'a [String],
    pub second_return_type: Option<ReturnType>,
}

/// Reuse one analysis-field projection for every actual single-subject storage.
fn single<'a, S>(data: &'a SingleChartData<S>, subject: SubjectRef<'a>) -> SingleView<'a> {
    SingleView {
        chart_type: data.chart_type,
        subject,
        element_totals: [
            data.element_distribution.fire,
            data.element_distribution.earth,
            data.element_distribution.air,
            data.element_distribution.water,
        ],
        quality_totals: [
            data.quality_distribution.cardinal,
            data.quality_distribution.fixed,
            data.quality_distribution.mutable,
        ],
        aspects: &data.aspects,
        angularities: &data.angularities,
        stelliums: &data.stelliums,
        single_return_type: data.single_return_type,
        composite_info: data.composite_info.as_deref().map(CompositeView::Legacy),
    }
}

/// Reuse one analysis-field projection for every actual dual-subject storage.
fn dual<'a, F, S>(
    data: &'a DualChartData<F, S>,
    first_subject: SubjectRef<'a>,
    second_subject: SubjectRef<'a>,
) -> DualView<'a> {
    DualView {
        chart_type: data.chart_type,
        first_subject,
        second_subject,
        aspects: &data.aspects,
        relationship_score: data
            .relationship_score
            .as_ref()
            .map(RelationshipScoreView::Typed),
        element_totals: [
            data.element_distribution.fire,
            data.element_distribution.earth,
            data.element_distribution.air,
            data.element_distribution.water,
        ],
        quality_totals: [
            data.quality_distribution.cardinal,
            data.quality_distribution.fixed,
            data.quality_distribution.mutable,
        ],
        first_subject_angularities: &data.first_subject_angularities,
        first_subject_stelliums: &data.first_subject_stelliums,
        second_subject_angularities: &data.second_subject_angularities,
        second_subject_stelliums: &data.second_subject_stelliums,
        active_points: &data.active_points,
        second_return_type: data.second_return_type,
    }
}

/// Read a true single shape; a dual caller remains an internal shape error.
fn typed_single_data(data: &ChartData) -> SingleView<'_> {
    match data {
        ChartData::Single(v) => single(v, (&v.subject).into()),
        ChartData::CanonicalSingle(v) => {
            let subject = v.subject.as_ref();
            let mut view = single(v, subject.fields());
            view.single_return_type = subject.return_type();
            view.composite_info = match subject {
                ChartSubjectRef::Composite(value) => Some(CompositeView::Canonical(value)),
                ChartSubjectRef::Dated(_) | ChartSubjectRef::Return(_) => None,
            };
            view
        }
        ChartData::Dual(_) | ChartData::CanonicalDual(_) => {
            unreachable!("dual shapes have no single data")
        }
    }
}

/// Read a true dual shape; a single caller remains an internal shape error.
fn typed_dual_data(data: &ChartData) -> DualView<'_> {
    match data {
        ChartData::Dual(v) => dual(v, (&v.first_subject).into(), (&v.second_subject).into()),
        ChartData::CanonicalDual(v) => {
            let first = v.first_subject.as_ref();
            let second = v.second_subject.as_ref();
            let mut view = dual(v, first.fields(), second.fields());
            view.second_return_type = second.return_type();
            view
        }
        ChartData::Single(_) | ChartData::CanonicalSingle(_) => {
            unreachable!("single shapes have no dual data")
        }
    }
}

/// Borrow one single shape from its actual owner; dual access is an invariant error.
pub(super) fn single_data(data: ChartSource<'_>) -> SingleView<'_> {
    match data {
        ChartSource::Typed(data) => typed_single_data(data),
        ChartSource::Stored(data) => {
            assert!(data.is_single(), "dual shapes have no single data");
            let subject = data.first_subject().as_ref();
            SingleView {
                chart_type: data.chart_type(),
                subject: subject.fields(),
                element_totals: data.element_totals(),
                quality_totals: data.quality_totals(),
                aspects: data.aspects(),
                angularities: data.first_angularities(),
                stelliums: data.first_stelliums(),
                single_return_type: subject.return_type(),
                composite_info: match subject {
                    ChartSubjectRef::Composite(value) => Some(CompositeView::Canonical(value)),
                    ChartSubjectRef::Dated(_) | ChartSubjectRef::Return(_) => None,
                },
            }
        }
    }
}

/// Borrow one dual shape and retain both canonical subjects without conversion.
pub(super) fn dual_data(data: ChartSource<'_>) -> DualView<'_> {
    match data {
        ChartSource::Typed(data) => typed_dual_data(data),
        ChartSource::Stored(data) => {
            assert!(!data.is_single(), "single shapes have no dual data");
            let first = data.first_subject().as_ref();
            let second = data
                .second_subject()
                .expect("admitted dual subject")
                .as_ref();
            DualView {
                chart_type: data.chart_type(),
                first_subject: first.fields(),
                second_subject: second.fields(),
                aspects: data.aspects(),
                relationship_score: data.relationship_score(),
                element_totals: data.element_totals(),
                quality_totals: data.quality_totals(),
                first_subject_angularities: data.first_angularities(),
                first_subject_stelliums: data.first_stelliums(),
                second_subject_angularities: data.second_angularities(),
                second_subject_stelliums: data.second_stelliums(),
                active_points: data.active_points(),
                second_return_type: second.return_type(),
            }
        }
    }
}
