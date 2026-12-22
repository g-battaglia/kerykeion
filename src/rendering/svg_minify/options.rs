//! Checked optimizer configuration over the single shared default declaration.

use super::{DEFAULT_OPTIONS, DefaultOption, SvgMinifyError};
use std::collections::BTreeMap;

/// Scalar configuration values accepted by the native optimizer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SvgOptionValue {
    /// A stage or serialization switch.
    Boolean(bool),
    /// A precision, byte bound or indentation count.
    Integer(i64),
    /// A named mode, quote/indent selection or identifier prefix.
    Text(String),
    /// An unset optional value or disabled byte bound.
    None,
}

/// Checked native SVG options; defaults come from the shared35-field preset.
/// Unsupported configured passes fail explicitly at execution, without changing
/// requested values or invoking an external optimizer. Values are render-only.
/// Precision uses positive significant-digit counts; negative legacy `cdigits`
/// inherits `digits`. Supported controls cover style promotion, colors, group
/// collapse, definition retention, descriptive/comment removal, byte bounds,
/// renderer separators, editor namespaces, group creation, ID/reference
/// rewriting/protection, viewboxing and XML quote/indent/newline/prolog formats.
/// Float path/transform arithmetic uses the same passes. Selected internal
/// entities and raster IO require resources at their actual pipeline stage.
/// Alternative XML backends and unsupported DTD/document grammar remain checked
/// required operations rather than approximations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgOptimizeOptions {
    values: BTreeMap<String, SvgOptionValue>,
}

impl Default for SvgOptimizeOptions {
    fn default() -> Self {
        Self {
            values: DEFAULT_OPTIONS
                .iter()
                .map(|(name, value)| ((*name).to_owned(), literal(value)))
                .collect(),
        }
    }
}

/// Convert one literal preset value without object calls or a second table.
fn literal(value: &DefaultOption) -> SvgOptionValue {
    match value {
        DefaultOption::Boolean(value) => SvgOptionValue::Boolean(*value),
        DefaultOption::Integer(value) => SvgOptionValue::Integer(*value),
        DefaultOption::Text(value) => SvgOptionValue::Text((*value).to_owned()),
        DefaultOption::None => SvgOptionValue::None,
    }
}

impl SvgOptimizeOptions {
    /// Store one recognized, type-checked option without resetting other fields.
    /// Precision/sentinel normalization and supported-pass checks occur once
    /// after all current raw fields have been collected, in [`Self::checked`].
    ///
    /// # Errors
    /// Unknown option names or incompatible scalar types return a checked error.
    pub fn set(&mut self, name: &str, value: SvgOptionValue) -> Result<(), SvgMinifyError> {
        let Some((_, expected)) = DEFAULT_OPTIONS.iter().find(|(key, _)| *key == name) else {
            return Err(SvgMinifyError(format!(
                "unknown SVG optimizer option: {name}"
            )));
        };
        let valid = matches!(
            (expected, &value),
            (DefaultOption::Boolean(_), SvgOptionValue::Boolean(_))
                | (DefaultOption::Integer(_), SvgOptionValue::Integer(_))
                | (DefaultOption::Text(_), SvgOptionValue::Text(_))
                | (
                    DefaultOption::None,
                    SvgOptionValue::None | SvgOptionValue::Text(_)
                )
        ) || (name == "max_input_bytes" && value == SvgOptionValue::None);
        if !valid {
            return Err(SvgMinifyError(format!(
                "invalid SVG optimizer option type: {name}"
            )));
        }
        self.values.insert(name.to_owned(), value);
        Ok(())
    }

    /// Resolve control-point precision and check the implemented option domain.
    /// Missing legacy fields already inherit the shared preset. No changed
    /// unsupported option is silently discarded or treated as a callback.
    ///
    /// # Errors
    /// Invalid counts/modes and unimplemented configured passes fail explicitly.
    pub fn checked(mut self) -> Result<Self, SvgMinifyError> {
        if self.integer("digits") < 1 {
            return Err(SvgMinifyError("digits must be >= 1".into()));
        }
        if self.integer("cdigits") < 0 {
            self.values.insert(
                "cdigits".into(),
                SvgOptionValue::Integer(self.integer("digits")),
            );
        }
        if self.integer("cdigits") < 1 {
            return Err(SvgMinifyError("cdigits must be >= 1".into()));
        }
        if self.integer("indent_depth") < 0 {
            return Err(SvgMinifyError("indent_depth must be >= 0".into()));
        }
        if !["space", "tab", "none"].contains(&self.text("indent_type")) {
            return Err(SvgMinifyError("invalid indent_type".into()));
        }
        if !["double", "single"].contains(&self.text("attr_quote")) {
            return Err(SvgMinifyError("invalid attr_quote".into()));
        }
        if !["decimal", "float"].contains(&self.text("decimal_engine")) {
            return Err(SvgMinifyError("invalid decimal_engine".into()));
        }
        if self.text("xml_backend") != "minidom" {
            return Err(SvgMinifyError(
                "invalid xml_backend: only minidom is supported by the Source contract".into(),
            ));
        }
        Ok(self)
    }

    /// Borrow a validated boolean; only the checked scalar setter can write it.
    pub(super) fn flag(&self, name: &str) -> bool {
        match self.values[name] {
            SvgOptionValue::Boolean(value) => value,
            _ => unreachable!("validated boolean option"),
        }
    }
    /// Borrow a validated integer, with units defined by the option declaration.
    pub(super) fn integer(&self, name: &str) -> i64 {
        match self.values[name] {
            SvgOptionValue::Integer(value) => value,
            _ => unreachable!("validated integer option"),
        }
    }
    /// Borrow a validated textual mode.
    pub(super) fn text(&self, name: &str) -> &str {
        match &self.values[name] {
            SvgOptionValue::Text(value) => value,
            _ => unreachable!("validated text option"),
        }
    }
    /// Borrow an optional literal prefix/list. Empty strings remain distinct
    /// from None in the option object; individual passes apply their truth gate.
    pub(super) fn optional_text(&self, name: &str) -> Option<&str> {
        match &self.values[name] {
            SvgOptionValue::Text(value) => Some(value),
            SvgOptionValue::None => None,
            _ => unreachable!("validated optional text option"),
        }
    }
    /// Optional input bound, where None/legacy negative disables measurement.
    pub(super) fn input_bound(&self) -> Option<i64> {
        match self.values["max_input_bytes"] {
            SvgOptionValue::None => None,
            SvgOptionValue::Integer(value) if value < 0 => None,
            SvgOptionValue::Integer(value) => Some(value),
            _ => unreachable!("validated optional input bound"),
        }
    }
}
