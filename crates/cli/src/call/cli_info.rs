//! `info`-command data and validations.
//!
//! This module ports the pure `info` semantics of the pinned
//! `kerykeion-cli` 6.0.3 `commands/info.py` handlers, which report what the
//! flags accept, derived at runtime from the library so the report cannot
//! drift from what the flags validate against: the literal-name match
//! ([`resolve_literal_name`]), the `--points` / `--fixed-stars` preset maps
//! ([`points_info`] / [`stars_info`]), the `--houses` letters and names
//! ([`houses_info`]) and the per-flag strategy/method names
//! ([`methods_info`]). Every failure message is byte-exact with the pinned
//! `ValueError` text, carried as [`KerykeionError::InvalidConfiguration`]
//! (the typed analogue of invalid CLI input).
//!
//! Python compatibility: the payload builders read the same Rust tables the
//! flag validators resolve against (`settings` presets,
//! [`HouseSystem`](kerykeion_core::foundation::systems::HouseSystem) letters and the
//! [`HOUSES_BY_NAME`](crate::call::cli_validation) name table,
//! [`DominantsFactory::available_methods`],
//! [`ChartThemeName`],
//! [`ALL_LANGUAGES`] and
//! [`ChartStyle`]), so the report and the
//! validators share those tables. The pin's `_literal_tables()` scans the
//! string-only `Literal` aliases in `kerykeion.schemas.literals` in name
//! order. Callers supply those names to [`resolve_literal_name`].
//!
//! One documented adaptation: none on the hint shape — the pin's
//! `difflib` close-match hint (`(did you mean ...?)`, `n=1`, default
//! `cutoff=0.6` over the raw name and the table names) is ported in
//! [`crate::call::cli_hints::info_literal_hint`]; when nothing is close the port
//! reports the hint-free text, like the pin.
//!
//! Reference: `validation/references/reference-cli-info/cases.json`, dumped by
//! `tools/reference/dump_cli_info_reference.py` by running the real pinned handlers
//! (the real `literals.py` blob, the real `render_options.py` blob over a
//! stub `kerykeion.ChartDrawer` whose annotations are the real pinned
//! signature strings, AST-extracted settings constants and dominant
//! strategies, no backend import).
//!
//! # Examples
//!
//! ```rust
//! use kerykeion_cli::call::cli_info::{houses_info, resolve_literal_name};
//!
//! let tables = ["HousesSystemIdentifier", "SiderealMode"];
//! assert_eq!(resolve_literal_name("siderealmode", &tables).expect("match"), "SiderealMode");
//! assert!(resolve_literal_name("zzz", &tables).is_err());
//!
//! let (letters, names) = houses_info();
//! assert!(letters.contains(&"P".to_owned()));
//! assert!(names.iter().any(|(name, letter)| name == "placidus" && letter == "P"));
//! ```

use crate::call::cli_validation::py_repr;
use crate::call::cli_validation::{ALL_CODES, HOUSES_BY_NAME};
use kerykeion_core::analysis::dominants::DominantsFactory;
use kerykeion_core::configuration::settings::{
    ALL_ACTIVE_POINTS, AXIAL_POINTS, BEHENIAN_FIXED_STARS, DEFAULT_ACTIVE_POINTS,
    DEFAULT_FIXED_STARS, LUNAR_NODES, MAIN_PLANETS, ROYAL_FIXED_STARS, TRADITIONAL_ACTIVE_POINTS,
    URANIAN_ACTIVE_POINTS, V5_DEFAULT_ACTIVE_POINTS,
};
use kerykeion_core::configuration::translations::ALL_LANGUAGES;
use kerykeion_core::foundation::error::{KerykeionError, Result};
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::rendering::chart_assets::ChartThemeName;
use kerykeion_core::rendering::charts::ChartStyle;

/// Match an `info literals` name against the literal tables.
///
/// The pin lower-cases the stripped input and looks it up in the
/// lower-cased table names (`{key.lower(): key for key in tables}`); a
/// duplicate lower-case key keeps the last table, like the pin's dict
/// comprehension. The caller handles an absent name by emitting every table.
/// The miss text echoes the raw unstripped `name` (`{name!r}`, trailing
/// spaces included); the `(did you mean ...?)` suffix over the raw table
/// names comes from [`crate::call::cli_hints::info_literal_hint`].
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text (`no literal named ... . Run ...`, hint suffix included) for unknown
/// names.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_info::resolve_literal_name;
///
/// let tables = ["HousesSystemIdentifier", "SiderealMode"];
/// // Stripped and case-insensitive, but the canonical spelling comes back.
/// assert_eq!(resolve_literal_name("  HOUSESSYSTEMIDENTIFIER ", &tables).expect("match"), "HousesSystemIdentifier");
/// let err = resolve_literal_name("zzz", &tables).expect_err("miss");
/// assert_eq!(err.to_string(), "no literal named 'zzz'. Run `kerykeion info literals` for the list.");
/// ```
pub fn resolve_literal_name<'t>(name: &str, tables: &[&'t str]) -> Result<&'t str> {
    let key = name.trim().to_lowercase();
    let mut found: Option<&'t str> = None;
    for table in tables {
        if table.to_lowercase() == key {
            found = Some(*table);
        }
    }
    match found {
        Some(canonical) => Ok(canonical),
        None => Err(KerykeionError::InvalidConfiguration(format!(
            "no literal named {}{}. Run `kerykeion info literals` for the list.",
            py_repr(name),
            crate::call::cli_hints::info_literal_hint(name, tables),
        ))),
    }
}

/// What `info houses` reports: the accepted letters and the name table.
///
/// Letters are the [`HouseSystem`](kerykeion_core::foundation::systems::HouseSystem) codes in
/// code-point order (`sorted(...)` over the
/// `literal_values("HousesSystemIdentifier")` member set); names are the
/// resolver's `_HOUSES_BY_NAME` table in name order
/// (`dict(sorted(...items()))`), like the pin. Letters are
/// case-sensitive upstream; names are matched after the resolver's own
/// normalization (dash-to-underscore, see
/// [`crate::call::cli_validation::resolve_house_system`]). The pin emits one
/// `{"letters", "names"}` object. The CLI uses these same sorted collections.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_info::houses_info;
///
/// let (letters, names) = houses_info();
/// assert_eq!(letters.len(), 23);
/// assert!(letters.windows(2).all(|pair| pair[0] <= pair[1]));
/// assert!(names.windows(2).all(|pair| pair[0].0 <= pair[1].0));
/// ```
pub fn houses_info() -> (Vec<String>, Vec<(String, String)>) {
    let mut letters: Vec<_> = ALL_CODES
        .iter()
        .map(|system| system.code().to_string())
        .collect();
    letters.sort_unstable();
    let mut names: Vec<_> = HOUSES_BY_NAME
        .iter()
        .map(|(name, system)| ((*name).to_owned(), system.code().to_string()))
        .collect();
    names.sort_by(|first, second| first.0.cmp(&second.0));
    (letters, names)
}

/// Current house metadata primitives shared by live and native reports.
///
/// Declaration reads and intrinsic sort/construction stay with the caller.
/// The owner controls their ordering, emission capture and payload fields.
pub trait HouseTable {
    /// Original metadata and payload representation.
    type Value;
    /// Raw callback failure; typed immutable declarations are infallible.
    type Error;
    /// Read and sort accepted letters using the current declarations.
    fn letters(&self) -> std::result::Result<Self::Value, Self::Error>;
    /// Capture emission after letters and before the alias-map callbacks.
    fn capture_emit(&self) -> std::result::Result<(), Self::Error>;
    /// Read current aliases, sort their entries and construct their mapping.
    fn names(&self) -> std::result::Result<Self::Value, Self::Error>;
    /// Empty ordered payload, constructed after both metadata collections.
    fn mapping(&self) -> Self::Value;
    /// Retain a selected collection under its original literal key.
    fn insert(
        &self,
        map: &Self::Value,
        key: &'static str,
        value: Self::Value,
    ) -> std::result::Result<(), Self::Error>;
}
/// Assemble house letters and aliases in the original observable stage order.
///
/// Letters resolve before emission capture; alias callbacks follow capture.
/// Fields are inserted as letters then names. Errors stop at their own stage;
/// this service performs no IO, parser work or astronomy.
pub fn house_table<A: HouseTable>(a: &A) -> std::result::Result<A::Value, A::Error> {
    let letters = a.letters()?;
    a.capture_emit()?;
    let names = a.names()?;
    let result = a.mapping();
    a.insert(&result, "letters", letters)?;
    a.insert(&result, "names", names)?;
    Ok(result)
}
/// A `--points` preset: its flag spelling and its member point names.
pub struct PointsPreset {
    /// The preset spelling (`"default"`, `"all"`, `"default_stars"`-style
    /// underscores only where the pin spells them that way).
    pub name: &'static str,
    /// Member point names in the source constant order.
    pub members: Vec<String>,
}

fn point_members(points: &[AstrologicalPoint]) -> Vec<String> {
    points
        .iter()
        .map(|point| point.as_str().to_owned())
        .collect()
}

/// What `info points` reports: the `--points` presets and their contents.
///
/// Entries keep the pin's `_point_sets()` dict order (`default`, `all`,
/// `traditional`, `v5`, `uranian`, `main`, `nodes`, `axes`); members keep the
/// source constant order (`traditional` reads
/// `TRADITIONAL_ASTROLOGY_ACTIVE_POINTS` upstream). The tables are the same
/// constants [`resolve_points`](crate::call::cli_validation::resolve_points)
/// matches presets against; the preset-alias normalization
/// (`strip().lower()`, dash-to-underscore, comma-list fallback) lives in
/// that resolver, not here.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_info::points_info;
///
/// let presets = points_info();
/// assert_eq!(presets.iter().map(|preset| preset.name).collect::<Vec<_>>(),
///     ["default", "all", "traditional", "v5", "uranian", "main", "nodes", "axes"]);
/// assert!(presets.iter().find(|preset| preset.name == "main").expect("main").members.contains(&"Sun".to_owned()));
/// ```
pub fn points_info() -> Vec<PointsPreset> {
    [
        ("default", point_members(&DEFAULT_ACTIVE_POINTS)),
        ("all", point_members(&ALL_ACTIVE_POINTS)),
        ("traditional", point_members(&TRADITIONAL_ACTIVE_POINTS)),
        ("v5", point_members(&V5_DEFAULT_ACTIVE_POINTS)),
        ("uranian", point_members(&URANIAN_ACTIVE_POINTS)),
        ("main", point_members(&MAIN_PLANETS)),
        ("nodes", point_members(&LUNAR_NODES)),
        ("axes", point_members(&AXIAL_POINTS)),
    ]
    .into_iter()
    .map(|(name, members)| PointsPreset { name, members })
    .collect()
}

/// What `info stars` reports: the `--fixed-stars` presets and their contents.
///
/// Entries keep the pin's `_fixed_star_sets()` dict order (`royal`,
/// `behenian`, `default_stars`); members keep the source constant order.
/// The tables are the same constants
/// [`resolve_fixed_stars`](crate::call::cli_validation::resolve_fixed_stars)
/// matches presets against (same `_preset_or_list` normalization as
/// [`resolve_points`](crate::call::cli_validation::resolve_points)).
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_info::stars_info;
///
/// let presets = stars_info();
/// assert_eq!(presets.iter().map(|preset| preset.name).collect::<Vec<_>>(), ["royal", "behenian", "default_stars"]);
/// assert!(presets.iter().find(|preset| preset.name == "royal").expect("royal").members.contains(&"Regulus".to_owned()));
/// ```
pub fn stars_info() -> Vec<PointsPreset> {
    [
        (
            "royal",
            ROYAL_FIXED_STARS
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        ),
        (
            "behenian",
            BEHENIAN_FIXED_STARS
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        ),
        (
            "default_stars",
            DEFAULT_FIXED_STARS
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        ),
    ]
    .into_iter()
    .map(|(name, members)| PointsPreset { name, members })
    .collect()
}
/// Fixed technique options shared by typed reports and live metadata emission.
/// Their order is the canonical method payload insertion order.
pub const FIXED_METHOD_CHOICES: [(&str, [&str; 2]); 3] = [
    ("lot", ["fortune", "spirit"]),
    ("directions_rate", ["ptolemy", "naibod"]),
    ("nodes_method", ["mean", "osculating"]),
];

/// Current method-table primitives, shared by native and interpreter consumers.
/// Caller models and choices stay in their original representation.
pub trait MethodTable {
    /// Payload/reference type selected by the consumer.
    type Value;
    /// Raw selected choice collection.
    type Choices;
    /// Original callback failure.
    type Error;
    /// Empty ordered payload mapping.
    fn mapping(&self) -> Self::Value;
    /// Capture current list before the dominant-method callback.
    fn dominants(&self) -> std::result::Result<Self::Choices, Self::Error>;
    /// Literal list construction of fixed method names.
    fn fixed(&self, values: &[&str]) -> std::result::Result<Self::Choices, Self::Error>;
    /// Current list captured before chart-choice callback by its declaration.
    fn chart(&self, name: &str) -> std::result::Result<Self::Choices, Self::Error>;
    /// Current sorted SVG variant collection.
    fn variants(&self) -> std::result::Result<Self::Choices, Self::Error>;
    /// Ordered literal field store, retaining each selected value.
    fn insert(
        &self,
        map: &Self::Value,
        name: &'static str,
        value: Self::Choices,
    ) -> std::result::Result<(), Self::Error>;
}
/// Assemble every method choice in the original field and callback order.
/// Fixed choices reuse their one declaration; dynamic choices remain live.
/// No parser, file, astronomy or model serialization runs during assembly.
pub fn method_table<A: MethodTable>(a: &A) -> std::result::Result<A::Value, A::Error> {
    let result = a.mapping();
    a.insert(&result, "dominants_method", a.dominants()?)?;
    for (key, choices) in FIXED_METHOD_CHOICES {
        a.insert(&result, key, a.fixed(&choices)?)?;
    }
    for (key, name) in [
        ("chart_theme", "theme"),
        ("chart_language", "chart_language"),
        ("chart_style", "style"),
    ] {
        a.insert(&result, key, a.chart(name)?)?;
    }
    a.insert(&result, "svg_variant", a.variants()?)?;
    Ok(result)
}

/// The `info methods` strategy/method names per flag, as the library reports them.
///
/// Entries keep the pin's dict order (`dominants_method`, `lot`,
/// `directions_rate`, `nodes_method`, `chart_theme`, `chart_language`,
/// `chart_style`, `svg_variant`). The dominant strategies come from the
/// library's own [`DominantsFactory::available_methods`]; the chart
/// families are the `ChartDrawer.__init__` `Literal` members the pin reads
/// via `chart_choices("theme")`, `chart_choices("chart_language")` and
/// `chart_choices("style")` (note the parameter spellings differ from the
/// output keys); `svg_variant` is `sorted(SVG_VARIANTS)`, i.e.
/// `aspect-grid`, `full`, `wheel`. The fixed triples (`lot`,
/// `directions_rate`, `nodes_method`) are pin constants.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_info::methods_info;
///
/// let methods = methods_info();
/// let keys: Vec<&str> = methods.iter().map(|(key, _)| *key).collect();
/// assert_eq!(keys, ["dominants_method", "lot", "directions_rate", "nodes_method",
///     "chart_theme", "chart_language", "chart_style", "svg_variant"]);
/// ```
pub fn methods_info() -> Vec<(&'static str, Vec<String>)> {
    let mut entries = vec![(
        "dominants_method",
        DominantsFactory::available_methods()
            .into_iter()
            .map(str::to_owned)
            .collect(),
    )];
    entries.extend(
        FIXED_METHOD_CHOICES
            .map(|(key, values)| (key, values.into_iter().map(str::to_owned).collect())),
    );
    entries.extend([
        (
            "chart_theme",
            ChartThemeName::ALL
                .iter()
                .map(|theme| theme.as_str().into())
                .collect(),
        ),
        (
            "chart_language",
            ALL_LANGUAGES
                .iter()
                .map(|language| language.as_code().into())
                .collect(),
        ),
        (
            "chart_style",
            [ChartStyle::Classic, ChartStyle::Modern]
                .iter()
                .map(|style| style.as_str().into())
                .collect(),
        ),
        (
            "svg_variant",
            ["aspect-grid", "full", "wheel"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
        ),
    ]);
    entries
}

/// Every method key [`methods_info`] reports, in pin dict order.
///
/// Mirrors the key order of the pin's `methods` `_emit` dict so the report
/// and the file-order conformance pin (`assert_emitted_order`) share one
/// spelling of the sequence.
pub const METHODS_KEYS: [&str; 8] = [
    "dominants_method",
    "lot",
    "directions_rate",
    "nodes_method",
    "chart_theme",
    "chart_language",
    "chart_style",
    "svg_variant",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caller_supplied_house_table_preserves_collection_order() {
        use std::cell::RefCell;
        struct Trace {
            calls: RefCell<Vec<&'static str>>,
            stop: bool,
        }
        impl HouseTable for Trace {
            type Value = &'static str;
            type Error = &'static str;
            fn letters(&self) -> std::result::Result<Self::Value, Self::Error> {
                self.calls.borrow_mut().push("letters");
                Ok("letters")
            }
            fn capture_emit(&self) -> std::result::Result<(), Self::Error> {
                self.calls.borrow_mut().push("capture");
                Ok(())
            }
            fn names(&self) -> std::result::Result<Self::Value, Self::Error> {
                self.calls.borrow_mut().push("names");
                if self.stop {
                    Err("aliases failed")
                } else {
                    Ok("names")
                }
            }
            fn mapping(&self) -> Self::Value {
                self.calls.borrow_mut().push("mapping");
                "payload"
            }
            fn insert(
                &self,
                _: &Self::Value,
                key: &'static str,
                _: Self::Value,
            ) -> std::result::Result<(), Self::Error> {
                self.calls.borrow_mut().push(key);
                Ok(())
            }
        }
        let trace = Trace {
            calls: Default::default(),
            stop: false,
        };
        assert_eq!(house_table(&trace), Ok("payload"));
        assert_eq!(
            *trace.calls.borrow(),
            ["letters", "capture", "names", "mapping", "letters", "names"]
        );
        let trace = Trace {
            calls: Default::default(),
            stop: true,
        };
        assert_eq!(house_table(&trace), Err("aliases failed"));
        assert_eq!(*trace.calls.borrow(), ["letters", "capture", "names"]);
    }

    #[test]
    fn literal_match_returns_canonical_spelling() {
        let tables = ["HousesSystemIdentifier", "SiderealMode"];
        assert_eq!(
            resolve_literal_name("housesSystemIdentifier", &tables).expect("match"),
            "HousesSystemIdentifier"
        );
    }

    #[test]
    fn literal_duplicate_lower_key_keeps_last() {
        let tables = ["Abc", "ABC"];
        assert_eq!(resolve_literal_name("abc", &tables).expect("match"), "ABC");
    }

    #[test]
    fn houses_letters_are_sorted_unique() {
        let (letters, _) = houses_info();
        assert_eq!(letters.len(), 23);
        let mut sorted = letters.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(letters, sorted);
    }

    #[test]
    fn houses_names_cover_aliases() {
        let (_, names) = houses_info();
        assert_eq!(names.len(), 17);
        assert!(names.contains(&("porphyrius".to_owned(), "O".to_owned())));
    }

    #[test]
    fn methods_keys_follow_pin_order() {
        let keys: Vec<&str> = methods_info().iter().map(|(key, _)| *key).collect();
        assert_eq!(keys, METHODS_KEYS);
    }

    #[test]
    fn chart_language_codes_follow_pin_order() {
        let methods = methods_info();
        let languages = &methods
            .iter()
            .find(|(key, _)| *key == "chart_language")
            .expect("chart_language")
            .1;
        assert_eq!(
            *languages,
            ALL_LANGUAGES
                .iter()
                .map(|language| language.as_code().to_owned())
                .collect::<Vec<_>>()
        );
        assert_eq!(
            *languages,
            ["EN", "FR", "PT", "IT", "CN", "ES", "RU", "TR", "DE", "HI"]
        );
    }
}
