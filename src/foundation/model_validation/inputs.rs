//! Typed legacy model defaults and coincident-house validation.

/// Canonical JSON adapters reuse these typed rules and the angular kernels.
pub(crate) mod admission;

/// The two legacy lunar fields derived from a numeric separation in degrees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LunarDefaults {
    /// Canonical major-phase label selected from the admitted angular separation.
    pub major_phase: &'static str,
    /// `"waxing"` or `"waning"`, using the same separation as the major phase.
    pub stage: &'static str,
}

/// Derive both lunar defaults through the existing angular owners.
/// Explicit canonical fields are retained by the caller; no backend is read.
pub fn lunar_defaults(degrees: f64) -> LunarDefaults {
    LunarDefaults {
        major_phase: crate::foundation::angles::lunar_major_phase_from_degrees(degrees).as_str(),
        stage: match crate::foundation::angles::lunar_stage_from_degrees(degrees) {
            crate::foundation::points::LunarPhaseStage::Waxing => "waxing",
            crate::foundation::points::LunarPhaseStage::Waning => "waning",
        },
    }
}

/// Canonical public house-field names in their existing one-based house order.
pub fn house_fields() -> [String; 12] {
    crate::foundation::enums::HouseName::ORDERED.map(|house| house.as_str().to_ascii_lowercase())
}

/// Validate admitted integer house groups in the public declaration's order.
///
/// A group has at least two houses, is ascending, names only houses 1..=12 and
/// never repeats a house within or across groups. This does not coerce input.
///
/// # Errors
/// Returns the first Kerykeion diagnostic, including the offending group/house.
pub fn validate_groups(groups: &[Vec<i64>]) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for group in groups {
        if group.len() < 2 {
            return Err(format!(
                "a group of coincident cusps names at least two houses, not {group:?}"
            ));
        }
        if group.windows(2).any(|pair| pair[0] > pair[1]) {
            return Err(format!(
                "a group of coincident cusps is listed ascending, not {group:?}"
            ));
        }
        for &house in group {
            if !(1..=12).contains(&house) {
                return Err(format!(
                    "house {house} does not exist: houses are numbered 1 to 12"
                ));
            }
            if !seen.insert(house) {
                return Err(format!(
                    "house {house} cannot be in two groups of coincident cusps"
                ));
            }
        }
    }
    Ok(())
}
