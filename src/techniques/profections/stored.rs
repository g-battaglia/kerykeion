//! Admitted stored profection metadata, independent of annual calculation.

/// Canonical profection fields retaining exact supplied age and house integers.
/// Private storage is constructed only through the shared declaration reader;
/// it owns no subject, calendar, backend or separately computed year sequence.
#[derive(Debug, Clone)]
pub struct StoredProfectionsDocument {
    document: crate::foundation::json::Value,
}
impl StoredProfectionsDocument {
    /// Admit the original model and prepare canonical presentation data.
    /// Existing field tables own defaults, list/null and literal validation;
    /// current/year age and house values use checked signed i64 storage.
    /// No anniversary or profected house is calculated and input stays intact.
    ///
    /// # Errors
    /// Returns shared ordered field errors or an original checked scalar failure.
    pub fn from_model_document(
        document: &crate::foundation::json::Value,
    ) -> crate::foundation::error::Result<Self> {
        crate::foundation::model_validation::document::profections_from_raw_model_document(document)
            .map(|document| Self { document })
    }

    /// Borrow admitted canonical fields/defaults for the existing report view.
    /// No model is reconstructed or revalidated at this read boundary.
    pub(crate) fn document(&self) -> &crate::foundation::json::Value {
        &self.document
    }
}
