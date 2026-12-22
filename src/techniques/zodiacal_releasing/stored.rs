//! Admitted stored releasing metadata, independent of timeline calculation.

/// Canonical releasing fields retaining exact supplied recursive period levels.
/// Private storage is constructed only through the shared declaration reader;
/// it owns no subject, backend, calendar or separately computed period sequence.
#[derive(Debug, Clone)]
pub struct StoredZodiacalReleasingDocument {
    document: crate::foundation::json::Value,
}
impl StoredZodiacalReleasingDocument {
    /// Admit the original model and prepare canonical presentation data.
    /// Existing field tables own scalar, literal, list/null and default rules.
    /// Levels use checked signed i64 storage throughout both period rings
    /// and recursive subperiods. No lot, duration or timeline is calculated,
    /// and the caller's original document remains unchanged.
    ///
    /// # Errors
    /// Returns shared ordered field errors or an original checked scalar failure.
    pub fn from_model_document(
        document: &crate::foundation::json::Value,
    ) -> crate::foundation::error::Result<Self> {
        crate::foundation::model_validation::document::zodiacal_from_raw_model_document(document)
            .map(|document| Self { document })
    }

    /// Borrow admitted canonical fields/defaults for the existing report view.
    /// No model is reconstructed or revalidated at this read boundary.
    pub(crate) fn document(&self) -> &crate::foundation::json::Value {
        &self.document
    }
}
