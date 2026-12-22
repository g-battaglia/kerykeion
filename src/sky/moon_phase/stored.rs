//! Canonical supplied Moon metadata, independent of astronomical calculation.

/// Admitted stored overview retaining exact supplied plain integer metadata.
/// Private fields can only be constructed through the existing declaration
/// reader. Aware instants and durations are normalized by their shared owners;
/// this record owns no ephemeris, event search or calculated observation.
#[derive(Debug, Clone)]
pub struct StoredMoonOverviewDocument {
    document: crate::foundation::json::Value,
}

impl StoredMoonOverviewDocument {
    /// Validate ordered fields and prepare the existing presentation operands.
    /// Optional/null/list defaults remain declaration-owned, all ten integer
    /// slots retain their checked signed-i64 domain, and original input is not mutated.
    ///
    /// # Errors
    /// Returns shared ordered field errors or an original checked scalar or
    /// temporal normalization failure. No astronomical service is acquired.
    pub fn from_model_document(
        document: &crate::foundation::json::Value,
    ) -> crate::foundation::error::Result<Self> {
        crate::foundation::model_validation::document::moon_overview_from_raw_model_document(
            document,
        )
        .map(|document| Self { document })
    }

    /// Borrow canonical fields for the existing report and context policies.
    /// No model is reconstructed or validated at this read boundary.
    pub(crate) fn document(&self) -> &crate::foundation::json::Value {
        &self.document
    }
}
