//! Borrowed geometry for horary and reception calculations.

use crate::foundation::enums::{HouseName, Sign};
use crate::foundation::models::Subject;
use std::collections::HashMap;

/// The point fields consumed by significators and reception rules.
#[derive(Clone, Copy)]
pub struct HoraryPointRef<'a> {
    /// Public point label.
    pub name: &'a str,
    /// Zodiac sign.
    pub sign: Sign,
    /// In-sign position in degrees, when supplied by this input view.
    pub position: Option<f64>,
    /// Stored house, without recalculating its membership.
    pub house: Option<HouseName>,
    /// Stored retrograde flag.
    pub retrograde: Option<bool>,
    /// Stored essential dignity.
    pub essential_dignity: Option<&'a str>,
}

/// Typed subject geometry; implementations never expose host objects.
pub trait HoraryInput {
    /// Original frame label, or an absent frame using the terrestrial default.
    fn perspective_type(&self) -> Option<&str>;
    /// Borrow a supplied point by its public subject field name.
    fn point(&self, field: &str) -> Option<HoraryPointRef<'_>>;
}

impl HoraryInput for Subject {
    fn perspective_type(&self) -> Option<&str> {
        Some(self.perspective_type.as_str())
    }
    fn point(&self, field: &str) -> Option<HoraryPointRef<'_>> {
        if field.bytes().any(|letter| letter.is_ascii_uppercase()) {
            return None;
        }
        let point = crate::analysis::dominants::subject_point(self, field)?;
        Some(HoraryPointRef {
            name: &point.name,
            sign: point.sign,
            position: Some(point.position),
            house: point.house,
            retrograde: point.retrograde,
            essential_dignity: point.essential_dignity.as_deref(),
        })
    }
}

/// Owned boundary fields, without unrelated subject or point metadata.
pub struct HoraryPointInput {
    /// Public point label.
    pub name: String,
    /// Zodiac sign.
    pub sign: Sign,
    /// In-sign degrees, omitted by reception-only inputs.
    pub position: Option<f64>,
    /// Stored house, omitted by reception-only inputs.
    pub house: Option<HouseName>,
    /// Stored retrograde flag, omitted by reception-only inputs.
    pub retrograde: Option<bool>,
    /// Stored dignity, omitted by reception-only inputs.
    pub essential_dignity: Option<String>,
}

/// One immutable set of explicitly admitted public fields for a call.
pub struct HorarySnapshot {
    /// Public frame label.
    pub perspective_type: Option<String>,
    /// Supplied points keyed by public subject field names.
    pub points: HashMap<String, HoraryPointInput>,
}

impl HoraryInput for HorarySnapshot {
    fn perspective_type(&self) -> Option<&str> {
        self.perspective_type.as_deref()
    }
    fn point(&self, field: &str) -> Option<HoraryPointRef<'_>> {
        let point = self.points.get(field)?;
        Some(HoraryPointRef {
            name: &point.name,
            sign: point.sign,
            position: point.position,
            house: point.house,
            retrograde: point.retrograde,
            essential_dignity: point.essential_dignity.as_deref(),
        })
    }
}
