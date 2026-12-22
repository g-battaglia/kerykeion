//! Canonical supplied relationship-score storage, separate from scoring factories.

/// An immutable score canonicalized by complete chart admission.
///
/// Admission decodes and serializes the existing [`super::RelationshipScore`]
/// declaration before storing its fields. Score and contribution integers retain
/// that declaration's checked `i64` domain; this is not an arbitrary-precision
/// input boundary. The summary fields become canonical integer/string/bool nodes;
/// other fields retain their declaration's serialized form. No score,
/// contribution or description band is recalculated.
#[derive(Debug, Clone)]
pub struct StoredRelationshipScoreDocument {
    document: crate::foundation::json::Value,
}

impl StoredRelationshipScoreDocument {
    /// Own the declaration-complete view prepared by the stored chart reader.
    /// This private constructor accepts only that reader's normalized output;
    /// no raw public input can construct the invariant without admission.
    pub(crate) fn from_prepared(document: crate::foundation::json::Value) -> Self {
        Self { document }
    }

    /// Borrow the canonical admitted fields for report/context services.
    /// This read performs no second schema conversion or scoring calculation.
    pub(crate) fn document(&self) -> &crate::foundation::json::Value {
        &self.document
    }
}

/// Borrow the real storage domain of a supplied or factory-generated score.
/// Typed factory models and canonical stored models retain the declaration's
/// checked integer domain. Borrowing either variant performs no calculation.
#[derive(Debug, Clone, Copy)]
pub enum RelationshipScoreView<'a> {
    /// Original typed score produced or admitted through the typed API.
    Typed(&'a super::RelationshipScore),
    /// Supplied score after declaration-owned scalar normalization.
    Stored(&'a StoredRelationshipScoreDocument),
}

impl<'a> RelationshipScoreView<'a> {
    /// Read only supplied count and band for the existing measured SVG rows.
    /// Complete normalization and private storage construction prove these two
    /// slots; the declared literal is displayed rather than derived from count.
    pub(crate) fn summary(self) -> (String, &'a str) {
        match self {
            Self::Typed(score) => (
                score.score_value.to_string(),
                score.score_description.as_str(),
            ),
            Self::Stored(score) => {
                let crate::foundation::json::Value::Object(fields) = score.document() else {
                    unreachable!("admitted relationship score object")
                };
                let value = fields.iter().find(|(name, _)| name == "score_value");
                let description = fields.iter().find(|(name, _)| name == "score_description");
                let (
                    Some((_, crate::foundation::json::Value::Integer(value))),
                    Some((_, crate::foundation::json::Value::String(description))),
                ) = (value, description)
                else {
                    unreachable!("admitted relationship score summary")
                };
                (value.to_string(), description)
            }
        }
    }
}
