//! Typed built-in method vocabulary and checked public diagnostic.
use super::DominantMethod;
use crate::foundation::error::{KerykeionError, Result};
pub(super) fn available() -> [&'static str; 3] {
    ["almuten_figuris", "elemental", "modern"]
}
pub(super) fn parse(value: &str) -> Result<DominantMethod> {
    match value {
        "modern" => Ok(DominantMethod::Modern),
        "almuten_figuris" => Ok(DominantMethod::AlmutenFiguris),
        "elemental" => Ok(DominantMethod::Elemental),
        _ => Err(KerykeionError::InvalidConfiguration(format!(
            "Unknown dominant method {}. Valid built-in methods: {}. Alternatively pass a custom DominantStrategy instance.",
            crate::foundation::utilities::python_repr_str(value),
            available().join(", ")
        ))),
    }
}
