//! Direct typed built-in/custom strategy dispatch.
use super::{DominantMethod, DominantSelection, Dominants, DominantsConfig};
use crate::foundation::{error::Result, models::Subject};
pub(super) fn from_subject(
    subject: &Subject,
    strategy: DominantSelection<'_>,
    config: &DominantsConfig,
    syzygy: Option<&super::SyzygyInfo>,
) -> Result<Dominants> {
    match strategy {
        DominantSelection::Method(DominantMethod::Modern) => {
            super::ModernDominantStrategy.compute_with(subject, config)
        }
        DominantSelection::Method(DominantMethod::Elemental) => {
            super::ElementalBalanceStrategy.compute_with(subject, config)
        }
        DominantSelection::Method(DominantMethod::AlmutenFiguris) => {
            super::AlmutenFigurisStrategy.compute_with(subject, config, syzygy)
        }
        DominantSelection::Custom(strategy) => strategy.compute(subject, config),
    }
}
