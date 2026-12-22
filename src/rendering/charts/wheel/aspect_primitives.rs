//! Checked degree text and scalar failures shared by SVG consumers.
//!
//! Degree floors retain exact finite binary64 values and arbitrary integer text.
//! These services perform no model projection or astronomical calculation.

/// Checked scalar failures shared by aspect text/list native consumers.
///
/// Zero division retains source wording. NaN/infinity integral conversions
/// fail explicitly; finite floors use arbitrary integers rather than a clamp.
#[derive(Debug, Clone, PartialEq)]
pub enum ArithmeticError {
    /// Original zero true/floor divisor.
    ZeroDivision(&'static str),
    /// Native scalar capacity or infinity cannot become an integer.
    Overflow(&'static str),
    /// NaN cannot become an integral count.
    Value(&'static str),
    /// Original out-of-range native list/string selection.
    Index(&'static str),
    /// Existing application configuration error from a composed fragment.
    Application(crate::foundation::error::KerykeionError),
    /// A missing template mapping key, retained for canonical KeyError projection.
    TemplateKey(String),
    /// Malformed dollar syntax at a one-based Unicode line and column.
    TemplateInvalid {
        /// One-based line, using the standard string line boundaries.
        line: usize,
        /// One-based Unicode code-point column within that line.
        column: usize,
    },
}
impl std::fmt::Display for ArithmeticError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ZeroDivision(s) | Self::Overflow(s) | Self::Value(s) | Self::Index(s) => {
                f.write_str(s)
            }
            Self::Application(error) => std::fmt::Display::fmt(error, f),
            Self::TemplateKey(key) => {
                f.write_str(&crate::foundation::utilities::python_repr_str(key))
            }
            Self::TemplateInvalid { line, column } => {
                write!(
                    f,
                    "Invalid placeholder in string: line {line}, col {column}"
                )
            }
        }
    }
}
impl std::error::Error for ArithmeticError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Application(error) => Some(error),
            _ => None,
        }
    }
}

impl ArithmeticError {
    /// Project checked rendering arithmetic into the existing library taxonomy.
    ///
    /// Value failures remain caller errors; zero division and overflow use the
    /// unexpected-error category. Existing application errors retain their
    /// original category and causal source. The message stays unchanged. Bindings
    /// that expose Python arithmetic classes should match the enum directly.
    pub fn into_library_error(self) -> crate::foundation::error::KerykeionError {
        match self {
            Self::Value(message) => {
                crate::foundation::error::KerykeionError::InvalidConfiguration(message.to_owned())
            }
            Self::ZeroDivision(message) | Self::Overflow(message) | Self::Index(message) => {
                crate::foundation::error::KerykeionError::InternalError(message.to_owned())
            }
            Self::Application(error) => error,
            Self::TemplateKey(key) => crate::foundation::error::KerykeionError::InternalError(
                crate::foundation::utilities::python_repr_str(&key),
            ),
            Self::TemplateInvalid { line, column } => {
                crate::foundation::error::KerykeionError::InvalidConfiguration(format!(
                    "Invalid placeholder in string: line {line}, col {column}"
                ))
            }
        }
    }
}

/// Exact finite degree formatter.
mod checked;

/// Format a binary64 degree through exact floor and integral divmod.
///
/// Finite degree magnitudes use arbitrary integral text, including values beyond
/// i64. Multiplication retains source binary64 order; its NaN/infinity floor
/// failure is explicit. Formats retain the same source 1/2/other selection.
pub fn degree_text_checked(value: f64, format: &str) -> Result<String, ArithmeticError> {
    checked::render(value, format)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn application_error_retains_its_causal_source_and_category() {
        let cause = crate::foundation::error::KerykeionError::InvalidConfiguration(
            "missing secondary points".into(),
        );
        let error = ArithmeticError::Application(cause.clone());
        assert_eq!(
            std::error::Error::source(&error).unwrap().to_string(),
            cause.to_string()
        );
        assert_eq!(error.into_library_error(), cause);
        assert!(std::error::Error::source(&ArithmeticError::Value("invalid degree")).is_none());
    }

    #[test]
    fn typed_floor_and_carry_use_all_three_shared_branches() {
        assert_eq!(degree_text_checked(-0.1, "1").unwrap(), "-1°");
        assert_eq!(degree_text_checked(-0.1, "2").unwrap(), "-1°54'");
        assert_eq!(degree_text_checked(-0.1, "3").unwrap(), "-1°54'00&quot;");
        assert_eq!(
            degree_text_checked(29.9999, "other").unwrap(),
            "29°59'59&quot;"
        );
    }

    #[test]
    fn checked_finite_large_degree_text_uses_exact_unbounded_floor() {
        assert_eq!(
            degree_text_checked(1e25, "1").unwrap(),
            "10000000000000000905969664°"
        );
        assert_eq!(degree_text_checked(-0.1, "3").unwrap(), "-1°54'00&quot;");
        assert_eq!(
            degree_text_checked(f64::INFINITY, "3"),
            Err(ArithmeticError::Overflow(
                "cannot convert float infinity to integer"
            ))
        );
    }
}
