//! Admitted stored horary metadata, independent of chart calculation.

/// Canonical horary fields retaining exact supplied house-number integers.
/// Private storage is constructed only through the shared declaration reader;
/// it owns no subject, backend or separately computed significator or reception.
#[derive(Debug, Clone)]
pub struct StoredHoraryDocument {
    document: crate::foundation::json::Value,
}
impl StoredHoraryDocument {
    /// Admit the original model and prepare canonical presentation data.
    /// Existing field tables own scalar, literal, child, list/null and defaults.
    /// Both significators retain exact house and optional ruler-house numbers;
    /// their separate house-name literal remains unchanged. No chart is solved,
    /// and the caller's original document remains unchanged.
    ///
    /// # Errors
    /// Returns shared ordered field errors or an original checked scalar failure.
    pub fn from_model_document(
        document: &crate::foundation::json::Value,
    ) -> crate::foundation::error::Result<Self> {
        crate::foundation::model_validation::document::horary_from_raw_model_document(document)
            .map(|document| Self { document })
    }

    /// Borrow admitted canonical fields/defaults for the existing report view.
    /// No model is reconstructed or revalidated at this read boundary.
    pub(crate) fn document(&self) -> &crate::foundation::json::Value {
        &self.document
    }
}
