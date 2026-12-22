//! Admitted stored firdaria presentation data, independent of timeline solving.

/// Canonical firdaria fields retaining exact supplied integer metadata.
/// Private storage is constructed only through the shared declaration reader;
/// it owns no backend, calendar or separately computed period sequence.
#[derive(Debug, Clone)]
pub struct StoredFirdariaDocument {
    document: crate::foundation::json::Value,
}
impl StoredFirdariaDocument {
    /// Admit the complete original model and retain normalized presentation data.
    /// The native declaration owns defaults, nullable/list and literal rules.
    /// All three period integers use checked signed i64 storage. No
    /// timeline is computed and the caller's document remains unchanged.
    ///
    /// # Errors
    /// Returns a native declaration, model-rule or checked scalar failure.
    pub fn from_model_document(
        document: &crate::foundation::json::Value,
    ) -> crate::foundation::error::Result<Self> {
        crate::foundation::model_validation::document::firdaria_from_raw_model_document(document)
            .map(|document| Self { document })
    }

    /// Borrow only already admitted canonical presentation fields/defaults.
    /// Report primitives project these fields without another model admission.
    pub(crate) fn document(&self) -> &crate::foundation::json::Value {
        &self.document
    }
}
