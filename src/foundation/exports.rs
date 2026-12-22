//! Top-level package surface: version, removed-v5 migration errors.
//!
//! Source at the pinned source: `kerykeion/__init__.py` — the version probe,
//! the `__all__` re-export list, and the PEP 562 `__getattr__` that turns the
//! four removed v5 names into helpful `ImportError`s.
//!
//! The native build version is distinct from the pinned Python compatibility
//! version. Migration diagnostics compose immutable public messages and a guide
//! link; the binding maps them to ImportError or AttributeError. Canonical model
//! imports and the package's public export list remain binding declarations.
//!
//! # Example
//!
//! ```
//! use kerykeion_core::foundation::exports::{removed_name_message, unknown_attribute_message};
//!
//! let msg = removed_name_message("NatalAspects").expect("removed in v6");
//! assert!(msg.contains("Use AspectsFactory instead"));
//! assert!(msg.contains("Migration guide:"));
//! assert!(removed_name_message("AspectsFactory").is_none());
//! assert_eq!(
//!     unknown_attribute_message("Nope"),
//!     "module 'kerykeion' has no attribute 'Nope'"
//! );
//! ```

/// Crate (package) name, matching the Python distribution name.
pub const CRATE_NAME: &str = "kerykeion";

/// Version of this Rust crate, baked in from `Cargo.toml` at compile time.
///
/// Adaptation of the source `__version__` probe (installed-metadata version
/// with an `"0.0.0"` source-tree fallback): there is no installed-metadata
/// lookup on the Rust side; the build version is always known.
pub const CRATE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Pinned Python release whose behaviour is ported (mirrors the crate-root
/// [`crate::COMPATIBILITY_TARGET`]).
pub const COMPATIBILITY_VERSION: &str = crate::COMPATIBILITY_TARGET;

/// Migration guide linked from every removed-v5 error.
///
/// Source: `_MIGRATION_GUIDE_URL` in `kerykeion/__init__.py`.
pub const MIGRATION_GUIDE_URL: &str = "https://www.kerykeion.net/python-library/docs/v6/migration";

/// Behaviour-change note appended to every removed-name message (verbatim).
///
/// Source: `_BEHAVIOUR_CHANGES_NOTE` in `kerykeion/__init__.py`. The source
/// attaches it deliberately: rewriting the call is only half the upgrade,
/// because v6 also changed result-affecting defaults (14 active points,
/// narrower orbs, `modern` chart style), and this error is the one moment
/// the reader is known to be looking.
pub const BEHAVIOUR_CHANGES_NOTE: &str = "\n\nNote: v6 also changed defaults that affect RESULTS, not just imports:\n  - active points: 18 -> 14 (Descendant, Imum_Coeli, True_South_Lunar_Node,\n    Mean_Lilith are no longer active unless requested)\n  - aspect orbs are narrower (conjunction/opposition 10 -> 6 degrees,\n    quintile dropped), and transits/returns/progressions now use a flat\n    3-degree orb, so expect FEWER aspects\n  - chart style: 'classic' -> 'modern'\nPorting the call above does not restore v5 output. See 'What changes in the\nresults' in the guide; kerykeion.settings.V5_DEFAULT_ACTIVE_POINTS restores\nthe old point set, and the guide gives the v5 aspect list.";

/// A name removed in v6 with its dedicated migration message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovedName {
    /// The removed import name (e.g. `"NatalAspects"`).
    pub name: &'static str,
    /// Migration message (verbatim), before the behaviour note and URL.
    pub message: &'static str,
}

/// The four v5 names with helpful migration errors (verbatim messages).
///
/// Source: `_V5_REMOVED_NAMES` in `kerykeion/__init__.py`, order preserved.
pub const V5_REMOVED_NAMES: [RemovedName; 4] = [
    RemovedName {
        name: "AstrologicalSubject",
        message: "'AstrologicalSubject' was removed in v6. Use the factory instead:\n    from kerykeion import AstrologicalSubjectFactory\n    subject = AstrologicalSubjectFactory.from_birth_data(...)",
    },
    RemovedName {
        name: "KerykeionChartSVG",
        message: "'KerykeionChartSVG' was removed in v6. Compute chart data first, then draw it:\n    from kerykeion import ChartDataFactory, ChartDrawer\n    chart_data = ChartDataFactory.create_natal_chart_data(subject)\n    svg = ChartDrawer(chart_data).generate_svg_string()",
    },
    RemovedName {
        name: "NatalAspects",
        message: "'NatalAspects' was removed in v6. Use AspectsFactory instead:\n    from kerykeion import AspectsFactory\n    aspects = AspectsFactory.single_chart_aspects(subject)",
    },
    RemovedName {
        name: "SynastryAspects",
        message: "'SynastryAspects' was removed in v6. Use AspectsFactory instead:\n    from kerykeion import AspectsFactory\n    aspects = AspectsFactory.dual_chart_aspects(first_subject, second_subject)",
    },
];

/// Whether `name` is one of the four removed v5 names.
pub fn is_removed_v5_name(name: &str) -> bool {
    V5_REMOVED_NAMES.iter().any(|entry| entry.name == name)
}

/// Full `ImportError`-equivalent text for a removed v5 name.
///
/// Reproduces the source `__getattr__` composition: dedicated message +
/// [`BEHAVIOUR_CHANGES_NOTE`] + `"\nMigration guide: {URL}"`. Returns `None`
/// for names that are not removed (the source would raise `AttributeError`
/// instead — see [`unknown_attribute_message`]).
///
/// Error-kind mapping: the source raises `ImportError` (not `AttributeError`)
/// for these four names so that `from kerykeion import X` surfaces the text
/// verbatim. The trade-off is preserved by construction here — callers
/// branch on [`is_removed_v5_name`] first — but note the source caveat:
/// `hasattr()`/feature-detection also raises for these names, so callers
/// must use try/except `ImportError` semantics (i.e. check this function)
/// instead of attribute probing.
pub fn removed_name_message(name: &str) -> Option<String> {
    V5_REMOVED_NAMES
        .iter()
        .find(|entry| entry.name == name)
        .map(|entry| {
            format!(
                "{}{}\nMigration guide: {}",
                entry.message, BEHAVIOUR_CHANGES_NOTE, MIGRATION_GUIDE_URL
            )
        })
}

/// `AttributeError`-equivalent text for an unknown top-level name.
///
/// Source: `raise AttributeError(f"module {__name__!r} has no attribute
/// {name!r}")`. Uses the native Python-style string representation, including
/// quote selection and escaping under the documented native Unicode contract.
pub fn unknown_attribute_message(name: &str) -> String {
    unknown_module_attribute_message(CRATE_NAME, name)
}

/// Format an unknown public attribute for a named module.
///
/// Module and attribute names use the native Python-style string representation.
/// This pure formatter performs no namespace lookup or object conversion.
pub fn unknown_module_attribute_message(module: &str, name: &str) -> String {
    format!(
        "module {} has no attribute {}",
        crate::foundation::utilities::python_repr_str(module),
        crate::foundation::utilities::python_repr_str(name)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_constants_are_consistent() {
        assert_eq!(CRATE_NAME, "kerykeion");
        assert_eq!(COMPATIBILITY_VERSION, crate::COMPATIBILITY_TARGET);
        assert!(!CRATE_VERSION.is_empty());
        assert!(MIGRATION_GUIDE_URL.starts_with("https://"));
    }

    #[test]
    fn removed_names_resolve_and_others_do_not() {
        for entry in V5_REMOVED_NAMES {
            assert!(is_removed_v5_name(entry.name));
            assert!(removed_name_message(entry.name).is_some());
        }
        for live in [
            "AspectsFactory",
            "AstrologicalSubjectFactory",
            "ChartDrawer",
            "to_context",
            "BACKEND_NAME",
            "astrologicalsubject",
        ] {
            assert!(!is_removed_v5_name(live));
            assert_eq!(removed_name_message(live), None);
        }
    }

    #[test]
    fn natal_aspects_message_is_verbatim() {
        let expected = "'NatalAspects' was removed in v6. Use AspectsFactory instead:\n    from kerykeion import AspectsFactory\n    aspects = AspectsFactory.single_chart_aspects(subject)\n\nNote: v6 also changed defaults that affect RESULTS, not just imports:\n  - active points: 18 -> 14 (Descendant, Imum_Coeli, True_South_Lunar_Node,\n    Mean_Lilith are no longer active unless requested)\n  - aspect orbs are narrower (conjunction/opposition 10 -> 6 degrees,\n    quintile dropped), and transits/returns/progressions now use a flat\n    3-degree orb, so expect FEWER aspects\n  - chart style: 'classic' -> 'modern'\nPorting the call above does not restore v5 output. See 'What changes in the\nresults' in the guide; kerykeion.settings.V5_DEFAULT_ACTIVE_POINTS restores\nthe old point set, and the guide gives the v5 aspect list.\nMigration guide: https://www.kerykeion.net/python-library/docs/v6/migration";
        assert_eq!(
            removed_name_message("NatalAspects").expect("message"),
            expected
        );
    }

    #[test]
    fn synastry_aspects_message_is_verbatim() {
        let expected = "'SynastryAspects' was removed in v6. Use AspectsFactory instead:\n    from kerykeion import AspectsFactory\n    aspects = AspectsFactory.dual_chart_aspects(first_subject, second_subject)\n\nNote: v6 also changed defaults that affect RESULTS, not just imports:\n  - active points: 18 -> 14 (Descendant, Imum_Coeli, True_South_Lunar_Node,\n    Mean_Lilith are no longer active unless requested)\n  - aspect orbs are narrower (conjunction/opposition 10 -> 6 degrees,\n    quintile dropped), and transits/returns/progressions now use a flat\n    3-degree orb, so expect FEWER aspects\n  - chart style: 'classic' -> 'modern'\nPorting the call above does not restore v5 output. See 'What changes in the\nresults' in the guide; kerykeion.settings.V5_DEFAULT_ACTIVE_POINTS restores\nthe old point set, and the guide gives the v5 aspect list.\nMigration guide: https://www.kerykeion.net/python-library/docs/v6/migration";
        assert_eq!(
            removed_name_message("SynastryAspects").expect("message"),
            expected
        );
    }

    #[test]
    fn subject_and_chart_messages_carry_note_and_guide() {
        for name in ["AstrologicalSubject", "KerykeionChartSVG"] {
            let msg = removed_name_message(name).expect("message");
            assert!(msg.contains(BEHAVIOUR_CHANGES_NOTE));
            assert!(msg.ends_with(&format!("\nMigration guide: {MIGRATION_GUIDE_URL}")));
        }
        let subject = removed_name_message("AstrologicalSubject").expect("message");
        assert!(subject.contains("Use the factory instead"));
        assert!(subject.contains("AstrologicalSubjectFactory.from_birth_data(...)"));
        let chart = removed_name_message("KerykeionChartSVG").expect("message");
        assert!(chart.contains("Compute chart data first, then draw it"));
        assert!(chart.contains("ChartDrawer(chart_data).generate_svg_string()"));
    }

    #[test]
    fn schema_attribute_uses_its_public_module_name() {
        assert_eq!(
            unknown_module_attribute_message("kerykeion.schemas", "NoSuchModel"),
            "module 'kerykeion.schemas' has no attribute 'NoSuchModel'"
        );
    }

    #[test]
    fn unknown_attribute_matches_python_repr_quoting() {
        assert_eq!(
            unknown_attribute_message("Nope"),
            "module 'kerykeion' has no attribute 'Nope'"
        );
    }
}
