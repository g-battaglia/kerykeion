//! Request-local evidence for degraded calculations, separate from public DTOs.

use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::Subject;

/// A decision made when the executor could not obtain a measured value.
#[derive(Debug, Clone, PartialEq)]
pub enum CalculationEffect {
    /// Sect was assumed diurnal, preserving the legacy fallback; the cause is
    /// retained instead of being erased by `unwrap_or(true)`.
    AssumedDiurnal(KerykeionError),
    /// Sidereal rotation metadata was unavailable; geometry retains its
    /// original result and the public ayanamsa value remains absent.
    AyanamsaUnavailable(KerykeionError),
    /// A request-local star reader omitted optional entries. Counts exclude
    /// blanks/duplicates; the facade selects its backend-specific warning policy.
    FixedStarsIncomplete {
        /// Number of unique nonblank requested names.
        attempted: usize,
        /// Number of constructed star points.
        calculated: usize,
    },
}

impl CalculationEffect {
    /// Shared private observer declaration; no error text or evidence is changed.
    pub fn decision(&self) -> super::preparation::effect_warnings::Decision {
        use super::preparation::effect_warnings::Decision;
        match self {
            Self::AssumedDiurnal(_) => Decision::AssumedDiurnal,
            Self::AyanamsaUnavailable(_) => Decision::AyanamsaUnavailable,
            Self::FixedStarsIncomplete { .. } => Decision::FixedStarsIncomplete,
        }
    }
}

/// Calculation result plus evidence, also retained on a later required error.
///
/// The legacy Rust facade returns only `result` and keeps its existing logging.
/// A compatibility projection can distinguish an assumption from a measured
/// value without adding fields to serialized Subject documents.
#[derive(Debug)]
pub struct CalculationOutcome {
    /// Original public result or required failure.
    pub result: Result<Subject>,
    /// Decisions in execution order, belonging only to this request.
    pub effects: Vec<CalculationEffect>,
}
