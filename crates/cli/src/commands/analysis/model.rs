//! Canonical payloads emitted by analysis and call commands.

use kerykeion_core::analysis::aspects::{Aspect, DualChartAspects, SingleChartAspects};
use kerykeion_core::analysis::dominants::Dominants;
use kerykeion_core::analysis::relationship::RelationshipScore;
use kerykeion_core::sky::moon_phase::MoonPhaseOverview;

/// Existing typed factory outputs; no intermediate JSON model snapshot.
#[expect(
    clippy::large_enum_variant,
    reason = "Keep existing owned factory results inline without adding allocation or ownership boundaries."
)]
pub(crate) enum Model {
    /// One longitudinal subject and its computed aspects.
    Single(SingleChartAspects),
    /// Two longitudinal subjects and their computed aspects.
    Dual(DualChartAspects),
    /// Declination models, whose source output carries no subject warnings.
    Declination(Vec<Aspect>),
    /// Existing moon overview, with no subject wrapper or retained warnings.
    Moon(MoonPhaseOverview),
    /// Existing relationship result, preserving both original subject references.
    Relationship(RelationshipScore),
    /// Existing checked dominants result; it carries no subject wrapper.
    Dominants(Dominants),
}
