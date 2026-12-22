//! Backend selection without calculation, environment reads or file access.
//!
//! `LibEphemeris` is the only built-in engine. Historical selectors remain
//! recognizable so a request for an unavailable engine fails explicitly.

use crate::foundation::error::KerykeionError;

/// Environment key carrying an explicit engine request.
///
/// Already echoed (read-only) by the CLI `status` payload; [`resolve_engine`]
/// parses it while preserving the native default when it is absent.
pub const ENGINE_ENV_VAR: &str = "KERYKEION_BACKEND";

/// Engine selected before adapter construction; no numerical output implied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineKind {
    /// Reserved selection unavailable in the distributed products.
    NativeSwiss,
    /// Native LibEphemeris adapter and product default.
    LibEphemeris,
}

impl EngineKind {
    /// Short stable label for diagnostics and refusal texts.
    ///
    /// Not a CLI output contract: existing envelope/status spellings are
    /// unchanged by this module.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::NativeSwiss => "native-swiss",
            Self::LibEphemeris => "libephemeris",
        }
    }

    /// Whether this name has a built-in frontend composition.
    ///
    /// Name parsing does not acquire resources or permit fallback.
    #[must_use]
    pub fn is_served(self) -> bool {
        matches!(self, Self::LibEphemeris)
    }
}

/// Pinned Python import vocabulary, distinct from standalone CLI aliases.
///
/// Source order owns containment and its invalid-request diagnostic. Each name
/// retains its existing neutral engine kind; no engine, file or environment is
/// acquired by this declaration. The binding normalizes the name once at entry.
pub const PYTHON_IMPORT_ENGINES: [(&str, EngineKind); 2] = [
    ("libephemeris", EngineKind::LibEphemeris),
    ("swisseph", EngineKind::NativeSwiss),
];

/// Default engine when no explicit selection is supplied.
///
/// Selection alone does not open files or initialize native resources.
#[must_use]
pub fn default_engine() -> EngineKind {
    EngineKind::LibEphemeris
}

/// Parse an explicit engine request (a `KERYKEION_BACKEND` value).
///
/// `libephemeris` and `leb` select LibEphemeris after trimming and ignoring
/// ASCII case. Recognizing a reserved selection does not make it available.
/// Unknown values produce `UnknownValue` naming the environment key. Parsing
/// opens no data and never changes engines.
pub fn parse_engine_request(raw: &str) -> Result<EngineKind, KerykeionError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "swiss" | "swisseph" | "native" | "native-swiss" | "swisseph-native" => {
            Ok(EngineKind::NativeSwiss)
        }
        "libephemeris" | "leb" => Ok(EngineKind::LibEphemeris),
        _ => Err(KerykeionError::UnknownValue {
            setting: ENGINE_ENV_VAR,
            value: raw.to_owned(),
        }),
    }
}

/// Map an optional `KERYKEION_BACKEND` value onto an engine.
///
/// `None` or a blank value means "no request": the native default from
/// [`default_engine`]. A present value travels through
/// [`parse_engine_request`]. The caller reads the environment; this stays
/// a pure function of its input.
pub fn resolve_engine(env_value: Option<&str>) -> Result<EngineKind, KerykeionError> {
    match env_value {
        None => Ok(default_engine()),
        Some(raw) if raw.trim().is_empty() => Ok(default_engine()),
        Some(raw) => parse_engine_request(raw),
    }
}

/// Admit a known frontend composition without changing its engine.
///
/// The frontend still checks data availability during
/// construction. Unserved engines fail with `UnsupportedCapability`.
pub fn require_served_engine(kind: EngineKind) -> Result<EngineKind, KerykeionError> {
    if kind.is_served() {
        return Ok(kind);
    }
    Err(KerykeionError::UnsupportedCapability {
        operation: format!("{} engine", kind.label()),
        reason: "Swiss support is not included in this build. Use a separately built adapter."
            .to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_libephemeris() {
        assert_eq!(default_engine(), EngineKind::LibEphemeris);
        assert_eq!(default_engine().label(), "libephemeris");
        assert!(default_engine().is_served());
        assert!(!EngineKind::NativeSwiss.is_served());
        assert!(EngineKind::LibEphemeris.is_served());
    }

    #[test]
    fn absent_or_blank_means_native_default() {
        assert_eq!(resolve_engine(None), Ok(EngineKind::LibEphemeris));
        for blank in ["", "   ", "\t\n "] {
            assert_eq!(
                resolve_engine(Some(blank)),
                Ok(EngineKind::LibEphemeris),
                "blank request must not refuse: {blank:?}"
            );
        }
    }

    #[test]
    fn accepted_spellings_map_onto_all_kinds() {
        for raw in [
            "swiss",
            "swisseph",
            "native",
            "native-swiss",
            "swisseph-native",
            "Native",
        ] {
            assert_eq!(
                parse_engine_request(raw),
                Ok(EngineKind::NativeSwiss),
                "{raw:?}"
            );
        }
        for raw in ["libephemeris", "leb", "LibEphemeris"] {
            assert_eq!(
                parse_engine_request(raw),
                Ok(EngineKind::LibEphemeris),
                "{raw:?}"
            );
        }
    }

    #[test]
    fn retired_engines_are_rejected_without_substitution() {
        for raw in ["temporary", "temp", "swisseph-rs"] {
            assert!(matches!(
                parse_engine_request(raw),
                Err(KerykeionError::UnknownValue { .. })
            ));
        }
    }

    #[test]
    fn unknown_names_stay_unknown_values() {
        let err = parse_engine_request("de405").expect_err("unknown engine must refuse");
        assert!(
            matches!(
                err,
                KerykeionError::UnknownValue {
                    setting: "KERYKEION_BACKEND",
                    ..
                }
            ),
            "unexpected shape: {err:?}"
        );
        assert_eq!(err.to_string(), "'de405' is not a valid KERYKEION_BACKEND!");
        assert!(err.is_user_error());
    }

    #[test]
    fn served_gate_refuses_unavailable_engines() {
        assert_eq!(
            require_served_engine(default_engine()),
            Ok(default_engine())
        );
        assert!(matches!(
            require_served_engine(EngineKind::NativeSwiss),
            Err(KerykeionError::UnsupportedCapability { .. })
        ));
    }
}
