//! Public deprecation warning messages.

/// Warning emitted when calling the deprecated `natal_aspects` convenience entry.
pub const NATAL_WARNING: &str = "natal_aspects is deprecated and will be removed in kerykeion 7.0.0; use AspectsFactory.single_chart_aspects instead";
/// Warning emitted when calling the deprecated `synastry_aspects` convenience entry.
pub const SYNASTRY_WARNING: &str = "synastry_aspects is deprecated and will be removed in kerykeion 7.0.0; use AspectsFactory.dual_chart_aspects instead";
