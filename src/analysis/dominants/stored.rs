//! Admitted dominant-category metadata, independent of strategy calculation.

/// Canonical stored dominant fields retaining exact supplied integer ranks.
/// Private storage is constructed only through the shared declaration reader;
/// it owns no subject, strategy, category ordering or percentage allocation.
#[derive(Debug, Clone)]
pub struct StoredDominantsDocument {
    document: crate::foundation::json::Value,
}

impl StoredDominantsDocument {
    /// Admit the original model and prepare canonical presentation fields.
    /// Existing field tables retain scalar, literal, list/null and optional
    /// rules. Signed ranks retain the typed declaration's checked integer domain;
    /// float and boolean fields reuse their original readers. No strategy or recalculation is invoked,
    /// and the caller's original document remains unchanged.
    ///
    /// # Errors
    /// Returns shared ordered field errors or an original checked scalar failure.
    pub fn from_model_document(
        document: &crate::foundation::json::Value,
    ) -> crate::foundation::error::Result<Self> {
        crate::foundation::model_validation::document::dominants_from_raw_model_document(document)
            .map(|document| Self { document })
    }

    /// Borrow admitted fields/defaults for the existing native report view.
    /// No model is reconstructed or validated again at this read boundary.
    pub(crate) fn document(&self) -> &crate::foundation::json::Value {
        &self.document
    }
}
