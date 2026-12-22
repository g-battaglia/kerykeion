//! Typed logging declarations and control-character classification.

/// Logging declarations shared by typed level selection and current maps.
pub const LOGGING_KEYS: [&str; 5] = ["debug", "info", "warning", "error", "critical"];

/// Tab, newline and carriage-return scalars retained by both control routes.
const LEGAL_C0_CONTROLS: [u32; 3] = [9, 10, 13];

/// XML/terminal control exclusion, in Unicode scalar code points.
/// Retain tab, newline and carriage return; reject remaining C0 and DEL.
pub fn illegal_control(code: u32) -> bool {
    (code < 0x20 && !LEGAL_C0_CONTROLS.contains(&code)) || code == 0x7f
}

/// Select the public logging severity from a case-insensitive level string.
/// Surrounding Unicode whitespace is ignored. Empty or unknown names select INFO.
/// Returns the standard numeric level (10/20/30/40/50), without configuring IO.
pub fn logging_level(level: &str) -> i32 {
    let normalized = level.trim_matches(char::is_whitespace).to_lowercase();
    LOGGING_KEYS
        .iter()
        .position(|key| *key == normalized)
        .map_or(20, |index| [10, 20, 30, 40, 50][index])
}
