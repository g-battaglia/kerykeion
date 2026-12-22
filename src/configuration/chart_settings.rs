//! Chart appearance settings: theme colors, celestial-point inks and aspect inks.
//!
//! Port of `kerykeion/settings/chart_defaults.py` at the pin: the default
//! chart color table, the celestial-point settings catalog (numeric id, SVG
//! glyph ink, element-distribution weight and short label), the aspect color
//! catalog and the dynamic fixed-star/midpoint setting builders the chart
//! drawer uses for catalog stars and user-selected midpoints that have no
//! static catalog entry.
//!
//! # Source behavior preserved
//!
//! - [`default_chart_colors`] carries the 37 `var(--kerykeion-chart-color-…)`
//!   references the drawer reads for paper, zodiac, ring, house-line and
//!   lunar-phase paint (the active theme CSS resolves the variables). The
//!   drawer consumes the table by key lookup only (unknown keys fall back
//!   to `#000000` in `charts`), so iteration order is never observed and
//!   `HashMap` provides this lookup.
//! - [`default_celestial_points_settings`] carries the 53 catalog entries in
//!   source order (ids `0–33`, `36–41`, `63–65`, `74–75`, `66–73`; ids
//!   `34–35`, `42–62` and `76+` are unassigned upstream). Neither
//!   `is_active` nor `glyph_id` is set on a default entry.
//! - [`default_chart_aspects_settings`] carries the 11 aspect entries in
//!   source order with no `orb` set (orbs live in the calculation settings,
//!   not in the chart palette).
//! - [`build_dynamic_fixed_star_settings`] / [`build_dynamic_midpoint_settings`]
//!   skip names already present in the passed-in settings, number synthetic
//!   ids off the input position (`base + i`, so a skipped name leaves a gap),
//!   and tag the generic `FixedStar` / `Midpoint` glyph ids.
//!
//! # Adaptations
//!
//! - Tables are exposed as owned [`Vec`]s built from private static rows so
//!   callers can clone and override them (the source passes mutable copies
//!   around as well); the row order is the source order.
//! - `is_active` / `glyph_id` / `orb` are `Option`s that serialize only when
//!   set (`skip_serializing_if`), matching the source `total=False` optionals
//!   which are absent from the default dicts.
//! - Symbol resolution (`resolve_glyph_id`, `KNOWN_GLYPH_NAMES`) stays in
//!   [`crate::rendering::charts`], where the wheel emitters consume it.
//!
//! ```rust
//! use kerykeion_core::configuration::chart_settings::{
//!     build_dynamic_fixed_star_settings, default_celestial_points_settings,
//! };
//!
//! let existing = default_celestial_points_settings();
//! assert_eq!(existing.len(), 53);
//! let extras = build_dynamic_fixed_star_settings(&["Sirius".to_owned()], &existing);
//! assert_eq!(extras.len(), 1);
//! assert_eq!(extras[0].id, 1000);
//! assert_eq!(extras[0].glyph_id.as_deref(), Some("FixedStar"));
//! ```

use std::collections::BTreeMap;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Base numeric id for synthetic fixed-star settings.
///
/// Chosen well above the highest static catalog id so dynamic entries can
/// never collide with a catalogued point.
pub const DYNAMIC_FIXED_STAR_SETTING_ID_BASE: i64 = 1000;

/// Fallback glyph ink for dynamic fixed stars without a dedicated CSS variable.
pub const DEFAULT_FIXED_STAR_COLOR: &str =
    "var(--kerykeion-chart-color-fixed-star-default, #d4a053)";

/// Base numeric id for synthetic midpoint settings.
///
/// Kept clear of both the static catalog (`0–75` range) and the dynamic
/// fixed-star band (`1000+`).
pub const DYNAMIC_MIDPOINT_SETTING_ID_BASE: i64 = 2000;

/// Fallback glyph ink for midpoints rendered on the wheel.
pub const DEFAULT_MIDPOINT_COLOR: &str = "var(--kerykeion-chart-color-midpoint-default, #b58bff)";

/// The two dynamic chart-setting families and their shared label/glyph policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynamicSettingKind {
    /// Catalog fixed stars use a shared star glyph and replace underscores with spaces.
    FixedStar,
    /// Pair midpoints use a shared midpoint glyph and slash-separated pair labels.
    Midpoint,
}

impl DynamicSettingKind {
    /// The generic SVG symbol shared by all entries in this family.
    #[must_use]
    pub const fn glyph(self) -> &'static str {
        match self {
            Self::FixedStar => "FixedStar",
            Self::Midpoint => "Midpoint",
        }
    }

    /// Format a plain string label, preserving empty names and bare `Midpoint`.
    ///
    /// Fixed-star labels replace underscores with spaces. Midpoint labels first
    /// remove one exact trailing `_Midpoint`, then replace underscores with
    /// slashes. No case folding, trimming or validation is performed.
    #[must_use]
    pub fn label(self, name: &str) -> String {
        match self {
            Self::FixedStar => name.replace('_', " "),
            Self::Midpoint => name
                .strip_suffix("_Midpoint")
                .unwrap_or(name)
                .replace('_', "/"),
        }
    }
}

/// Format opaque Unicode code points, including Python's lone surrogates.
///
/// The same label rule as [`DynamicSettingKind::label`] is applied without
/// scalar-value validation. Code points other than ASCII underscore and the
/// exact midpoint suffix are retained unchanged.
///
/// ```rust
/// use kerykeion_core::configuration::chart_settings::{DynamicSettingKind, dynamic_label_codepoints};
/// assert_eq!(dynamic_label_codepoints(DynamicSettingKind::FixedStar, &[0xd800, 95, 65]), vec![0xd800, 32, 65]);
/// ```
#[must_use]
pub fn dynamic_label_codepoints(kind: DynamicSettingKind, name: &[u32]) -> Vec<u32> {
    let (name, replacement) = match kind {
        DynamicSettingKind::FixedStar => (name, 32),
        DynamicSettingKind::Midpoint => (
            name.strip_suffix(MIDPOINT_SUFFIX_CODEPOINTS)
                .unwrap_or(name),
            47,
        ),
    };
    name.iter()
        .map(|&point| if point == 95 { replacement } else { point })
        .collect()
}

/// Exact case-sensitive pair-midpoint suffix represented as Unicode code points.
const MIDPOINT_SUFFIX_CODEPOINTS: &[u32] = &[95, 77, 105, 100, 112, 111, 105, 110, 116];

/// Test the native pair-midpoint suffix without rejecting lone surrogate values.
///
/// Only the exact trailing ASCII `_Midpoint` spelling matches; all other code
/// points are opaque. Bare `Midpoint` is handled by the glyph service's equality
/// stage and does not match this suffix predicate.
///
/// ```rust
/// use kerykeion_core::configuration::chart_settings::has_midpoint_suffix_codepoints;
/// let pair: Vec<_> = "Sun_Moon_Midpoint".chars().map(u32::from).collect();
/// assert!(has_midpoint_suffix_codepoints(&pair));
/// assert!(!has_midpoint_suffix_codepoints(&[77, 105, 100, 112, 111, 105, 110, 116]));
/// ```
#[must_use]
pub fn has_midpoint_suffix_codepoints(name: &[u32]) -> bool {
    name.ends_with(MIDPOINT_SUFFIX_CODEPOINTS)
}

/// Selected dynamic entry with its original input position and native label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicSettingEntry {
    /// Index of the original public name, including gaps from skipped entries.
    pub input: usize,
    /// Captured id base plus the original input index.
    pub id: i64,
    /// Label code points, retaining non-scalar Unicode values unchanged.
    pub label: Vec<u32>,
}
/// Select dynamic names against existing settings and format their labels.
/// Duplicate requested names remain duplicate entries. Only names present in
/// the original settings are skipped. ID overflow is a clear capacity error.
pub fn dynamic_settings_entries(
    kind: DynamicSettingKind,
    names: &[Vec<u32>],
    existing: &[Vec<u32>],
    base: i64,
) -> crate::Result<Vec<DynamicSettingEntry>> {
    names
        .iter()
        .enumerate()
        .filter(|(_, name)| !existing.contains(name))
        .map(|(input, name)| {
            let index = i64::try_from(input).map_err(|_| {
                crate::KerykeionError::NumericalOverflow(
                    "dynamic setting index exceeds signed capacity".into(),
                )
            })?;
            let id = base.checked_add(index).ok_or_else(|| {
                crate::KerykeionError::NumericalOverflow(
                    "dynamic setting id exceeds signed capacity".into(),
                )
            })?;
            Ok(DynamicSettingEntry {
                input,
                id,
                label: dynamic_label_codepoints(kind, name),
            })
        })
        .collect()
}
/// Whether a captured name uses the generic midpoint symbol.
/// Known-glyph membership is supplied once from the public mutable setting.
pub fn resolve_captured_glyph(name: &[u32], known: bool) -> Option<&'static str> {
    if name == [77, 105, 100, 112, 111, 105, 110, 116] || has_midpoint_suffix_codepoints(name) {
        Some("Midpoint")
    } else if known {
        None
    } else {
        Some("FixedStar")
    }
}
/// Detect visible text from native Unicode categories rather than glyph width.
/// Whitespace and Cf/Mn/Me/Cc are hidden; spacing marks, private-use, unassigned
/// and surrogate code points remain visible. Category-version differences are
/// limited to the installed Unicode data version; no Python classifier runs.
pub fn has_visible_codepoints(text: impl IntoIterator<Item = u32>) -> bool {
    use icu_properties::{CodePointMapData, props::GeneralCategory as Category};
    let categories = CodePointMapData::<Category>::new();
    text.into_iter().any(|point| {
        let whitespace =
            char::from_u32(point).is_some_and(char::is_whitespace) || matches!(point, 0x1c..=0x1f);
        !whitespace
            && !matches!(
                categories.get32(point),
                Category::Format
                    | Category::NonspacingMark
                    | Category::EnclosingMark
                    | Category::Control
            )
    })
}
/// A subject states a diurnality when its captured perspective is eligible and
/// its public diurnality is present, including an explicit false value.
/// The public perspective set is captured at entry, so documented mutations
/// affect this call without a second configuration owner.
pub fn captured_subject_diurnality(
    perspective: Option<&[u32]>,
    present: bool,
    eligible: &[Vec<u32>],
) -> bool {
    present && perspective.is_some_and(|name| eligible.iter().any(|value| value.as_slice() == name))
}

/// Display settings for one celestial point on the chart wheel.
///
/// Mirrors the source `_CelestialPointSetting` typed dict: the numeric
/// template slot (`id`), the point identity (`name`), the glyph/tick/label
/// ink (`color`), the element-distribution weight (`element_points`) and the
/// compact grid label (`label`). The same struct also serves
/// `schemas/settings_models.py::KerykeionSettingsCelestialPointModel`, the
/// drawer-facing six-field shape the chart-data factory pours body dicts
/// into with `is_active` set: the extra `glyph_id` is `Option`-defaulted,
/// so six-field payloads validate unchanged. The `is_active` flag is set
/// by the drawer for rendered points; `glyph_id` overrides the template
/// symbol for dynamic points that share one generic glyph. Numeric and boolean
/// fields reuse the non-strict model scalar reader with checked signed-i64
/// metadata capacity. Optional model fields admit null; the CLI TypedDict
/// argument separately checks present optional fields as non-null scalars.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CelestialPointSetting {
    /// Numeric template slot (`planets_color_{id}`), stored as signed metadata.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub id: i64,
    /// Point identity (`"Sun"`, `"Sirius"`, `"Sun_Moon_Midpoint"`, …).
    pub name: String,
    /// Glyph, tick and label ink (usually a theme `var(--…)` reference).
    pub color: String,
    /// Element-distribution weight (luminaries/angles dominate).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub element_points: i64,
    /// Compact label used in the side grids.
    pub label: String,
    /// Set by the drawer for rendered points; absent on defaults.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_active: Option<bool>,
    /// Explicit SVG symbol id for dynamic points sharing a generic glyph.
    ///
    /// When set, the renderer uses it as the symbol reference
    /// (`xlink:href="#{glyph_id}"`) instead of the point name, so dynamic
    /// points fall back to their generic symbol when the template ships no
    /// per-point `<symbol>` (pin `_CelestialPointSetting` comment).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyph_id: Option<String>,
}

impl CelestialPointSetting {
    /// Build a catalog-style entry with no optional fields set, like the
    /// source default dicts.
    pub fn new(id: i64, name: &str, color: &str, element_points: i64, label: &str) -> Self {
        CelestialPointSetting {
            id,
            name: name.to_owned(),
            color: color.to_owned(),
            element_points,
            label: label.to_owned(),
            is_active: None,
            glyph_id: None,
        }
    }
}

/// Validate one celestial-point settings mapping in declaration order.
///
/// The five required fields precede the two optional fields. A present optional
/// value must satisfy its declared non-null scalar type, unlike the public
/// settings model's nullable activity field. Scalar grammar and signed-i64
/// capacity come from the same model decoder as direct settings admission.
/// Input and extra fields remain untouched for the consuming drawer; no second
/// settings model is constructed here.
///
/// # Errors
/// Returns the existing neutral first-field validation carrier for a missing,
/// null or malformed declared field. The sequence caller adds its item index.
/// This does not produce aggregate Pydantic errors or duplicate its prose.
pub fn validate_celestial_point_mapping(
    fields: &serde_json::Map<String, serde_json::Value>,
) -> crate::foundation::error::Result<()> {
    validate_chart_setting_field::<i64>(fields, "id", true)?;
    validate_chart_setting_field::<String>(fields, "name", true)?;
    validate_chart_setting_field::<String>(fields, "color", true)?;
    validate_chart_setting_field::<i64>(fields, "element_points", true)?;
    validate_chart_setting_field::<String>(fields, "label", true)?;
    validate_chart_setting_field::<bool>(fields, "is_active", false)?;
    validate_chart_setting_field::<String>(fields, "glyph_id", false)
}

/// Check presence and the existing declared scalar reader for one chart setting field.
///
/// Optional absence returns without scalar validation; present null is passed
/// to the requested non-optional type. No field value is copied or rewritten.
///
/// # Errors
/// Returns a field-local neutral validation error, preserving the shared
/// decoder's original error message and checked-capacity failure.
fn validate_chart_setting_field<T: serde::de::DeserializeOwned>(
    fields: &serde_json::Map<String, serde_json::Value>,
    name: &str,
    required: bool,
) -> crate::foundation::error::Result<()> {
    let Some(value) = fields.get(name) else {
        return if required {
            Err(crate::KerykeionError::ModelValidation {
                location: name.into(),
                message: "Field required".into(),
            })
        } else {
            Ok(())
        };
    };
    crate::foundation::model_validation::document::numeric_fields::<T>(value)
        .map(|_| ())
        .map_err(|error| crate::KerykeionError::ModelValidation {
            location: name.into(),
            message: error.to_string(),
        })
}

/// Display settings for one aspect on the chart.
///
/// Mirrors the source `_ChartAspectSetting` typed dict: the aspect angle
/// (`degree`), its name, whether it counts as major, and the line/glyph ink
/// (`color`). `orb` stays unset on chart defaults; calculation orbs live in
/// the aspect engine settings. Declared numeric and boolean fields use the
/// shared non-strict scalar reader; display degrees retain signed-i64 metadata
/// independently of the calculation engine's angle type. The optional orb may
/// be absent, but a present value must satisfy its non-null float declaration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartAspectSetting {
    /// Display angle in degrees (`0`, `60`, `90`, …), retained as signed metadata.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub degree: i64,
    /// Aspect name (`"conjunction"`, `"sextile"`, …).
    pub name: String,
    /// Whether the aspect counts as major.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_major: bool,
    /// Line and glyph ink (usually a theme `var(--…)` reference).
    pub color: String,
    /// Calculation orb; absent on chart defaults, non-null when supplied.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_chart_orb"
    )]
    pub orb: Option<f64>,
}

impl ChartAspectSetting {
    /// Build a default entry with no orb set, like the source default dicts.
    pub fn new(degree: i32, name: &str, is_major: bool, color: &str) -> Self {
        ChartAspectSetting {
            degree: i64::from(degree),
            name: name.to_owned(),
            is_major,
            color: color.to_owned(),
            orb: None,
        }
    }
}

/// Validate one aspect settings mapping before drawer construction.
///
/// Required degree, name, major flag and color precede the optional non-null
/// orb, in declaration order. Values remain raw for the consuming drawer;
/// numeric grammar and checked capacity reuse the existing model field owner.
///
/// # Errors
/// Returns the existing first-field validation carrier for missing, null or
/// malformed fields. The enclosing sequence adds its index; aggregate errors
/// and complete Pydantic presentation are outside this neutral carrier.
pub fn validate_chart_aspect_mapping(
    fields: &serde_json::Map<String, serde_json::Value>,
) -> crate::foundation::error::Result<()> {
    validate_chart_setting_field::<i64>(fields, "degree", true)?;
    validate_chart_setting_field::<String>(fields, "name", true)?;
    validate_chart_setting_field::<bool>(fields, "is_major", true)?;
    validate_chart_setting_field::<String>(fields, "color", true)?;
    validate_chart_setting_field::<f64>(fields, "orb", false)
}

/// Decode the value of an explicitly supplied optional orb.
///
/// Serde's declaration default owns absence. A present value requests the
/// non-null float reader before being wrapped in the stored optional field.
/// No float grammar or application constraint is implemented here.
///
/// # Errors
/// Propagates the shared scalar reader's null, malformed and non-finite errors.
fn deserialize_chart_orb<'de, D>(deserializer: D) -> Result<Option<f64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    crate::foundation::model_validation::document::deserialize_numeric_field(deserializer).map(Some)
}

static CHART_COLOR_ROWS: &[(&str, &str)] = &[
    ("paper_0", "var(--kerykeion-chart-color-paper-0)"),
    ("paper_1", "var(--kerykeion-chart-color-paper-1)"),
    ("zodiac_bg_0", "var(--kerykeion-chart-color-zodiac-bg-0)"),
    ("zodiac_bg_1", "var(--kerykeion-chart-color-zodiac-bg-1)"),
    ("zodiac_bg_2", "var(--kerykeion-chart-color-zodiac-bg-2)"),
    ("zodiac_bg_3", "var(--kerykeion-chart-color-zodiac-bg-3)"),
    ("zodiac_bg_4", "var(--kerykeion-chart-color-zodiac-bg-4)"),
    ("zodiac_bg_5", "var(--kerykeion-chart-color-zodiac-bg-5)"),
    ("zodiac_bg_6", "var(--kerykeion-chart-color-zodiac-bg-6)"),
    ("zodiac_bg_7", "var(--kerykeion-chart-color-zodiac-bg-7)"),
    ("zodiac_bg_8", "var(--kerykeion-chart-color-zodiac-bg-8)"),
    ("zodiac_bg_9", "var(--kerykeion-chart-color-zodiac-bg-9)"),
    ("zodiac_bg_10", "var(--kerykeion-chart-color-zodiac-bg-10)"),
    ("zodiac_bg_11", "var(--kerykeion-chart-color-zodiac-bg-11)"),
    (
        "zodiac_icon_0",
        "var(--kerykeion-chart-color-zodiac-icon-0)",
    ),
    (
        "zodiac_icon_1",
        "var(--kerykeion-chart-color-zodiac-icon-1)",
    ),
    (
        "zodiac_icon_2",
        "var(--kerykeion-chart-color-zodiac-icon-2)",
    ),
    (
        "zodiac_icon_3",
        "var(--kerykeion-chart-color-zodiac-icon-3)",
    ),
    (
        "zodiac_icon_4",
        "var(--kerykeion-chart-color-zodiac-icon-4)",
    ),
    (
        "zodiac_icon_5",
        "var(--kerykeion-chart-color-zodiac-icon-5)",
    ),
    (
        "zodiac_icon_6",
        "var(--kerykeion-chart-color-zodiac-icon-6)",
    ),
    (
        "zodiac_icon_7",
        "var(--kerykeion-chart-color-zodiac-icon-7)",
    ),
    (
        "zodiac_icon_8",
        "var(--kerykeion-chart-color-zodiac-icon-8)",
    ),
    (
        "zodiac_icon_9",
        "var(--kerykeion-chart-color-zodiac-icon-9)",
    ),
    (
        "zodiac_icon_10",
        "var(--kerykeion-chart-color-zodiac-icon-10)",
    ),
    (
        "zodiac_icon_11",
        "var(--kerykeion-chart-color-zodiac-icon-11)",
    ),
    (
        "zodiac_radix_ring_0",
        "var(--kerykeion-chart-color-zodiac-radix-ring-0)",
    ),
    (
        "zodiac_radix_ring_1",
        "var(--kerykeion-chart-color-zodiac-radix-ring-1)",
    ),
    (
        "zodiac_radix_ring_2",
        "var(--kerykeion-chart-color-zodiac-radix-ring-2)",
    ),
    (
        "zodiac_transit_ring_0",
        "var(--kerykeion-chart-color-zodiac-transit-ring-0)",
    ),
    (
        "zodiac_transit_ring_1",
        "var(--kerykeion-chart-color-zodiac-transit-ring-1)",
    ),
    (
        "zodiac_transit_ring_2",
        "var(--kerykeion-chart-color-zodiac-transit-ring-2)",
    ),
    (
        "zodiac_transit_ring_3",
        "var(--kerykeion-chart-color-zodiac-transit-ring-3)",
    ),
    (
        "houses_radix_line",
        "var(--kerykeion-chart-color-houses-radix-line)",
    ),
    (
        "houses_transit_line",
        "var(--kerykeion-chart-color-houses-transit-line)",
    ),
    (
        "lunar_phase_0",
        "var(--kerykeion-chart-color-lunar-phase-0)",
    ),
    (
        "lunar_phase_1",
        "var(--kerykeion-chart-color-lunar-phase-1)",
    ),
];

static CELESTIAL_ROWS: &[(i64, &str, &str, i64, &str)] = &[
    (0, "Sun", "var(--kerykeion-chart-color-sun)", 40, "Sun"),
    (1, "Moon", "var(--kerykeion-chart-color-moon)", 40, "Moon"),
    (
        2,
        "Mercury",
        "var(--kerykeion-chart-color-mercury)",
        15,
        "Mercury",
    ),
    (
        3,
        "Venus",
        "var(--kerykeion-chart-color-venus)",
        15,
        "Venus",
    ),
    (4, "Mars", "var(--kerykeion-chart-color-mars)", 15, "Mars"),
    (
        5,
        "Jupiter",
        "var(--kerykeion-chart-color-jupiter)",
        10,
        "Jupiter",
    ),
    (
        6,
        "Saturn",
        "var(--kerykeion-chart-color-saturn)",
        10,
        "Saturn",
    ),
    (
        7,
        "Uranus",
        "var(--kerykeion-chart-color-uranus)",
        10,
        "Uranus",
    ),
    (
        8,
        "Neptune",
        "var(--kerykeion-chart-color-neptune)",
        10,
        "Neptune",
    ),
    (
        9,
        "Pluto",
        "var(--kerykeion-chart-color-pluto)",
        10,
        "Pluto",
    ),
    (
        10,
        "Mean_North_Lunar_Node",
        "var(--kerykeion-chart-color-mean-node)",
        0,
        "Mean_North_Lunar_Node",
    ),
    (
        11,
        "True_North_Lunar_Node",
        "var(--kerykeion-chart-color-true-node)",
        0,
        "True_North_Lunar_Node",
    ),
    (
        12,
        "Chiron",
        "var(--kerykeion-chart-color-chiron)",
        0,
        "Chiron",
    ),
    (
        13,
        "Ascendant",
        "var(--kerykeion-chart-color-first-house)",
        40,
        "Asc",
    ),
    (
        14,
        "Medium_Coeli",
        "var(--kerykeion-chart-color-tenth-house)",
        20,
        "Mc",
    ),
    (
        15,
        "Descendant",
        "var(--kerykeion-chart-color-seventh-house)",
        0,
        "Dsc",
    ),
    (
        16,
        "Imum_Coeli",
        "var(--kerykeion-chart-color-fourth-house)",
        0,
        "Ic",
    ),
    (
        17,
        "Mean_Lilith",
        "var(--kerykeion-chart-color-mean-lilith)",
        0,
        "Mean_Lilith",
    ),
    (
        18,
        "Mean_South_Lunar_Node",
        "var(--kerykeion-chart-color-mean-node)",
        0,
        "Mean_South_Lunar_Node",
    ),
    (
        19,
        "True_South_Lunar_Node",
        "var(--kerykeion-chart-color-true-node)",
        0,
        "True_South_Lunar_Node",
    ),
    (
        20,
        "True_Lilith",
        "var(--kerykeion-chart-color-true-lilith)",
        0,
        "True_Lilith",
    ),
    (
        21,
        "Earth",
        "var(--kerykeion-chart-color-earth)",
        0,
        "Earth",
    ),
    (
        22,
        "Pholus",
        "var(--kerykeion-chart-color-pholus)",
        0,
        "Pholus",
    ),
    (
        23,
        "Ceres",
        "var(--kerykeion-chart-color-ceres)",
        0,
        "Ceres",
    ),
    (
        24,
        "Pallas",
        "var(--kerykeion-chart-color-pallas)",
        0,
        "Pallas",
    ),
    (25, "Juno", "var(--kerykeion-chart-color-juno)", 0, "Juno"),
    (
        26,
        "Vesta",
        "var(--kerykeion-chart-color-vesta)",
        0,
        "Vesta",
    ),
    (27, "Eris", "var(--kerykeion-chart-color-eris)", 0, "Eris"),
    (
        28,
        "Sedna",
        "var(--kerykeion-chart-color-sedna)",
        0,
        "Sedna",
    ),
    (
        29,
        "Haumea",
        "var(--kerykeion-chart-color-haumea)",
        0,
        "Haumea",
    ),
    (
        30,
        "Makemake",
        "var(--kerykeion-chart-color-makemake)",
        0,
        "Makemake",
    ),
    (
        31,
        "Ixion",
        "var(--kerykeion-chart-color-ixion)",
        0,
        "Ixion",
    ),
    (
        32,
        "Orcus",
        "var(--kerykeion-chart-color-orcus)",
        0,
        "Orcus",
    ),
    (
        33,
        "Quaoar",
        "var(--kerykeion-chart-color-quaoar)",
        0,
        "Quaoar",
    ),
    (
        36,
        "Pars_Fortunae",
        "var(--kerykeion-chart-color-pars-fortunae)",
        5,
        "Fortune",
    ),
    (
        37,
        "Pars_Spiritus",
        "var(--kerykeion-chart-color-pars-spiritus)",
        0,
        "Spirit",
    ),
    (
        38,
        "Pars_Amoris",
        "var(--kerykeion-chart-color-pars-amoris)",
        0,
        "Love",
    ),
    (
        39,
        "Pars_Fidei",
        "var(--kerykeion-chart-color-pars-fidei)",
        0,
        "Faith",
    ),
    (
        40,
        "Vertex",
        "var(--kerykeion-chart-color-vertex)",
        0,
        "Vertex",
    ),
    (
        41,
        "Anti_Vertex",
        "var(--kerykeion-chart-color-anti-vertex)",
        0,
        "Anti_Vertex",
    ),
    (
        63,
        "Interpolated_Lilith",
        "var(--kerykeion-chart-color-interpolated-lilith)",
        0,
        "Interp_Lilith",
    ),
    (
        64,
        "Mean_Priapus",
        "var(--kerykeion-chart-color-mean-lilith)",
        0,
        "Mean_Priapus",
    ),
    (
        65,
        "True_Priapus",
        "var(--kerykeion-chart-color-true-lilith)",
        0,
        "True_Priapus",
    ),
    (
        74,
        "Interpolated_Perigee",
        "var(--kerykeion-chart-color-interpolated-lilith)",
        0,
        "Interp_Perigee",
    ),
    (
        75,
        "White_Moon",
        "var(--kerykeion-chart-color-white-moon)",
        0,
        "White_Moon",
    ),
    (
        66,
        "Cupido",
        "var(--kerykeion-chart-color-cupido)",
        0,
        "Cupido",
    ),
    (
        67,
        "Hades",
        "var(--kerykeion-chart-color-hades)",
        0,
        "Hades",
    ),
    (68, "Zeus", "var(--kerykeion-chart-color-zeus)", 0, "Zeus"),
    (
        69,
        "Kronos",
        "var(--kerykeion-chart-color-kronos)",
        0,
        "Kronos",
    ),
    (
        70,
        "Apollon",
        "var(--kerykeion-chart-color-apollon)",
        0,
        "Apollon",
    ),
    (
        71,
        "Admetos",
        "var(--kerykeion-chart-color-admetos)",
        0,
        "Admetos",
    ),
    (
        72,
        "Vulkanus",
        "var(--kerykeion-chart-color-vulkanus)",
        0,
        "Vulkanus",
    ),
    (
        73,
        "Poseidon",
        "var(--kerykeion-chart-color-poseidon)",
        0,
        "Poseidon",
    ),
];

static ASPECT_ROWS: &[(i32, &str, bool, &str)] = &[
    (
        0,
        "conjunction",
        true,
        "var(--kerykeion-chart-color-conjunction)",
    ),
    (
        30,
        "semi-sextile",
        false,
        "var(--kerykeion-chart-color-semi-sextile)",
    ),
    (
        45,
        "semi-square",
        false,
        "var(--kerykeion-chart-color-semi-square)",
    ),
    (60, "sextile", true, "var(--kerykeion-chart-color-sextile)"),
    (
        72,
        "quintile",
        false,
        "var(--kerykeion-chart-color-quintile)",
    ),
    (90, "square", true, "var(--kerykeion-chart-color-square)"),
    (120, "trine", true, "var(--kerykeion-chart-color-trine)"),
    (
        135,
        "sesquiquadrate",
        false,
        "var(--kerykeion-chart-color-sesquiquadrate)",
    ),
    (
        144,
        "biquintile",
        false,
        "var(--kerykeion-chart-color-biquintile)",
    ),
    (
        150,
        "quincunx",
        false,
        "var(--kerykeion-chart-color-quincunx)",
    ),
    (
        180,
        "opposition",
        true,
        "var(--kerykeion-chart-color-opposition)",
    ),
];

/// Default chart color table (`DEFAULT_CHART_COLORS`).
///
/// Maps the drawer's logical paint names (`paper_0`, `zodiac_icon_3`, …) to
/// the theme CSS variable references the SVG fragments interpolate. The
/// active theme (see [`crate::rendering::chart_assets::ChartThemeName`]) resolves the
/// variables; an unstyled chart keeps the references verbatim.
///
/// ```rust
/// use kerykeion_core::configuration::chart_settings::default_chart_colors;
///
/// let colors = default_chart_colors();
/// assert_eq!(colors.len(), 37);
/// assert_eq!(
///     colors["paper_0"].as_str(),
///     "var(--kerykeion-chart-color-paper-0)"
/// );
/// ```
pub fn default_chart_colors() -> HashMap<String, String> {
    CHART_COLOR_ROWS
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

/// Default celestial-point catalog (`DEFAULT_CELESTIAL_POINTS_SETTINGS`).
///
/// The 53 catalog entries in source order with no `is_active` / `glyph_id`
/// set. Ids `34–35`, `42–62` and `76+` are unassigned upstream and stay
/// absent here as well.
///
/// ```rust
/// use kerykeion_core::configuration::chart_settings::default_celestial_points_settings;
///
/// let settings = default_celestial_points_settings();
/// assert_eq!(settings.len(), 53);
/// assert_eq!(settings[0].name, "Sun");
/// assert_eq!(settings[53 - 1].name, "Poseidon");
/// assert!(settings.iter().all(|s| s.is_active.is_none()));
/// ```
pub fn default_celestial_points_settings() -> Vec<CelestialPointSetting> {
    CELESTIAL_ROWS
        .iter()
        .map(|(id, name, color, element_points, label)| {
            CelestialPointSetting::new(*id, name, color, *element_points, label)
        })
        .collect()
}

/// Borrow every canonical catalog name in its declaration order.
/// Name-only consumers share the same complete table without allocating
/// unrelated labels, colors or model fields.
pub(crate) fn default_celestial_point_names() -> impl Iterator<Item = &'static str> {
    CELESTIAL_ROWS.iter().map(|(_, name, ..)| *name)
}

/// Default aspect ink catalog (`DEFAULT_CHART_ASPECTS_SETTINGS`).
///
/// The 11 aspect entries in source order with no `orb` set.
///
/// ```rust
/// use kerykeion_core::configuration::chart_settings::default_chart_aspects_settings;
///
/// let settings = default_chart_aspects_settings();
/// assert_eq!(settings.len(), 11);
/// assert_eq!(settings[0].name, "conjunction");
/// assert!(settings.iter().all(|s| s.orb.is_none()));
/// ```
pub fn default_chart_aspects_settings() -> Vec<ChartAspectSetting> {
    ASPECT_ROWS
        .iter()
        .map(|(degree, name, is_major, color)| {
            ChartAspectSetting::new(*degree, name, *is_major, color)
        })
        .collect()
}

/// Build synthetic settings for catalog fixed stars (`build_dynamic_fixed_star_settings`).
///
/// Catalog stars passed via the subject's fixed-star channel have no static
/// catalog entry, so the drawer materializes one per name: the numeric id is
/// `1000 + i` where `i` is the star's position in the input list (a name
/// skipped below leaves its id unused, exactly like the source `enumerate`
/// numbering), the label replaces underscores with spaces (for IAU names
/// with spaces name and label coincide, the pin docstring's shorthand), the
/// ink is the fixed-star fallback and the glyph is the generic `FixedStar`
/// symbol.
/// Names already present in `existing` keep their dedicated entry and are
/// skipped.
///
/// The typed signature (`&[String]`, `&[...]`) makes the pin's dynamic
/// misuse shapes unrepresentable: non-string names and tuple settings have
/// no spelling here; every `&Vec` caller coerces to a slice.
///
/// ```rust
/// use kerykeion_core::configuration::chart_settings::{
///     build_dynamic_fixed_star_settings, default_celestial_points_settings,
/// };
///
/// let existing = default_celestial_points_settings();
/// let extras = build_dynamic_fixed_star_settings(
///     &["Sirius".to_owned(), "Sun".to_owned()],
///     &existing,
/// );
/// // "Sun" already has a dedicated entry, so only "Sirius" materializes
/// // (at input position 0, hence id 1000).
/// assert_eq!(extras.len(), 1);
/// assert_eq!(extras[0].id, 1000);
/// assert_eq!(extras[0].label, "Sirius");
/// ```
pub fn build_dynamic_fixed_star_settings(
    star_names: &[String],
    existing: &[CelestialPointSetting],
) -> Vec<CelestialPointSetting> {
    let names = star_names
        .iter()
        .map(|name| name.chars().map(u32::from).collect())
        .collect::<Vec<_>>();
    let known = existing
        .iter()
        .map(|entry| entry.name.chars().map(u32::from).collect())
        .collect::<Vec<_>>();
    dynamic_settings_entries(
        DynamicSettingKind::FixedStar,
        &names,
        &known,
        DYNAMIC_FIXED_STAR_SETTING_ID_BASE,
    )
    .expect("allocated String lists fit the default dynamic id range")
    .into_iter()
    .map(|entry| CelestialPointSetting {
        id: entry.id,
        name: star_names[entry.input].clone(),
        color: DEFAULT_FIXED_STAR_COLOR.into(),
        element_points: 0,
        label: entry
            .label
            .into_iter()
            .map(|point| char::from_u32(point).expect("String label scalar"))
            .collect(),
        is_active: None,
        glyph_id: Some(DynamicSettingKind::FixedStar.glyph().into()),
    })
    .collect()
}

/// Build synthetic settings for user-selected midpoints (`build_dynamic_midpoint_settings`).
///
/// Like the fixed-star builder above, but the label drops a trailing
/// `_Midpoint` and renders the pair with a slash (`"Sun_Moon_Midpoint"` →
/// `"Sun/Moon"`), the ink is the midpoint fallback and the glyph is the
/// shared `Midpoint` symbol. Ids run from 2000 over the input positions.
/// `strip_suffix("_Midpoint").unwrap_or(name)` is the pin
/// `removesuffix("_Midpoint")` (a bare `"Midpoint"` keeps its label on both
/// sides); the same typed-signature adaptation as the star builder above
/// applies.
///
/// ```rust
/// use kerykeion_core::configuration::chart_settings::{
///     build_dynamic_midpoint_settings, default_celestial_points_settings,
/// };
///
/// let existing = default_celestial_points_settings();
/// let extras =
///     build_dynamic_midpoint_settings(&["Sun_Moon_Midpoint".to_owned()], &existing);
/// assert_eq!(extras.len(), 1);
/// assert_eq!(extras[0].id, 2000);
/// assert_eq!(extras[0].label, "Sun/Moon");
/// assert_eq!(extras[0].glyph_id.as_deref(), Some("Midpoint"));
/// ```
pub fn build_dynamic_midpoint_settings(
    midpoint_names: &[String],
    existing: &[CelestialPointSetting],
) -> Vec<CelestialPointSetting> {
    let names = midpoint_names
        .iter()
        .map(|name| name.chars().map(u32::from).collect())
        .collect::<Vec<_>>();
    let known = existing
        .iter()
        .map(|entry| entry.name.chars().map(u32::from).collect())
        .collect::<Vec<_>>();
    dynamic_settings_entries(
        DynamicSettingKind::Midpoint,
        &names,
        &known,
        DYNAMIC_MIDPOINT_SETTING_ID_BASE,
    )
    .expect("allocated String lists fit the default dynamic id range")
    .into_iter()
    .map(|entry| CelestialPointSetting {
        id: entry.id,
        name: midpoint_names[entry.input].clone(),
        color: DEFAULT_MIDPOINT_COLOR.into(),
        element_points: 0,
        label: entry
            .label
            .into_iter()
            .map(|point| char::from_u32(point).expect("String label scalar"))
            .collect(),
        is_active: None,
        glyph_id: Some(DynamicSettingKind::Midpoint.glyph().into()),
    })
    .collect()
}

// ---------------------------------------------------------------------------
// Pinned schema models: language packs, settings and chart template
// ---------------------------------------------------------------------------

fn default_interpolated_lilith() -> String {
    "Interpolated Lilith".to_owned()
}
fn default_mean_priapus() -> String {
    "Mean Priapus".to_owned()
}
fn default_true_priapus() -> String {
    "True Priapus".to_owned()
}
fn default_interpolated_perigee() -> String {
    "Interpolated Perigee".to_owned()
}
fn default_white_moon() -> String {
    "White Moon".to_owned()
}
fn default_cupido() -> String {
    "Cupido".to_owned()
}
fn default_hades() -> String {
    "Hades".to_owned()
}
fn default_zeus() -> String {
    "Zeus".to_owned()
}
fn default_kronos() -> String {
    "Kronos".to_owned()
}
fn default_apollon() -> String {
    "Apollon".to_owned()
}
fn default_admetos() -> String {
    "Admetos".to_owned()
}
fn default_vulkanus() -> String {
    "Vulkanus".to_owned()
}
fn default_poseidon() -> String {
    "Poseidon".to_owned()
}
fn default_aldebaran() -> String {
    "Aldebaran".to_owned()
}
fn default_antares() -> String {
    "Antares".to_owned()
}
fn default_sirius() -> String {
    "Sirius".to_owned()
}
fn default_fomalhaut() -> String {
    "Fomalhaut".to_owned()
}
fn default_algol() -> String {
    "Algol".to_owned()
}
fn default_betelgeuse() -> String {
    "Betelgeuse".to_owned()
}
fn default_canopus() -> String {
    "Canopus".to_owned()
}
fn default_procyon() -> String {
    "Procyon".to_owned()
}
fn default_arcturus() -> String {
    "Arcturus".to_owned()
}
fn default_pollux() -> String {
    "Pollux".to_owned()
}
fn default_deneb() -> String {
    "Deneb".to_owned()
}
fn default_altair() -> String {
    "Altair".to_owned()
}
fn default_rigel() -> String {
    "Rigel".to_owned()
}
fn default_achernar() -> String {
    "Achernar".to_owned()
}
fn default_capella() -> String {
    "Capella".to_owned()
}
fn default_vega() -> String {
    "Vega".to_owned()
}
fn default_alcyone() -> String {
    "Alcyone".to_owned()
}
fn default_alphecca() -> String {
    "Alphecca".to_owned()
}
fn default_algorab() -> String {
    "Algorab".to_owned()
}
fn default_deneb_algedi() -> String {
    "Deneb Algedi".to_owned()
}
fn default_alkaid() -> String {
    "Alkaid".to_owned()
}

/// Per-point chart labels of one language pack.
///
/// Mirrors `KerykeionLanguageCelestialPointModel` at the pin in field order
/// (76 fields). Fields without a pin default are required; fields the pin
/// gives an English `default=` to deserialize to that same English string
/// when omitted, so packs written against an earlier release keep
/// validating. The struct serializes in declaration order (serde), matching
/// the pin's `model_dump` key order.
///
/// # Adaptation
///
/// Field names keep the pin spelling (including capitals) so serialized keys
/// stay byte-identical; hence the `non_snake_case` allowance.
#[allow(non_snake_case)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LanguageCelestialPoints {
    /// Chart label for the Sun.
    pub Sun: String,
    /// Chart label for the Moon.
    pub Moon: String,
    /// Chart label for Mercury.
    pub Mercury: String,
    /// Chart label for Venus.
    pub Venus: String,
    /// Chart label for Mars.
    pub Mars: String,
    /// Chart label for Jupiter.
    pub Jupiter: String,
    /// Chart label for Saturn.
    pub Saturn: String,
    /// Chart label for Uranus.
    pub Uranus: String,
    /// Chart label for Neptune.
    pub Neptune: String,
    /// Chart label for Pluto.
    pub Pluto: String,
    /// Chart label for the true north lunar node.
    pub True_North_Lunar_Node: String,
    /// Chart label for the mean north lunar node.
    pub Mean_North_Lunar_Node: String,
    /// Chart label for Chiron.
    pub Chiron: String,
    /// Chart label for the Ascendant.
    pub Ascendant: String,
    /// Chart label for the Descendant.
    pub Descendant: String,
    /// Chart label for the Medium Coeli.
    pub Medium_Coeli: String,
    /// Chart label for the Imum Coeli.
    pub Imum_Coeli: String,
    /// Chart label for mean Lilith.
    pub Mean_Lilith: String,
    /// Chart label for the true south lunar node.
    pub True_South_Lunar_Node: String,
    /// Chart label for the mean south lunar node.
    pub Mean_South_Lunar_Node: String,
    /// Chart label for true Lilith.
    pub True_Lilith: String,
    /// Chart label for interpolated Lilith (pin default).
    #[serde(default = "default_interpolated_lilith")]
    pub Interpolated_Lilith: String,
    /// Chart label for mean Priapus (pin default).
    #[serde(default = "default_mean_priapus")]
    pub Mean_Priapus: String,
    /// Chart label for true Priapus (pin default).
    #[serde(default = "default_true_priapus")]
    pub True_Priapus: String,
    /// Chart label for interpolated perigee (pin default).
    #[serde(default = "default_interpolated_perigee")]
    pub Interpolated_Perigee: String,
    /// Chart label for the White Moon (pin default).
    #[serde(default = "default_white_moon")]
    pub White_Moon: String,
    /// Chart label for Earth.
    pub Earth: String,
    /// Chart label for Pholus.
    pub Pholus: String,
    /// Chart label for Ceres.
    pub Ceres: String,
    /// Chart label for Pallas.
    pub Pallas: String,
    /// Chart label for Juno.
    pub Juno: String,
    /// Chart label for Vesta.
    pub Vesta: String,
    /// Chart label for Eris.
    pub Eris: String,
    /// Chart label for Sedna.
    pub Sedna: String,
    /// Chart label for Haumea.
    pub Haumea: String,
    /// Chart label for Makemake.
    pub Makemake: String,
    /// Chart label for Ixion.
    pub Ixion: String,
    /// Chart label for Orcus.
    pub Orcus: String,
    /// Chart label for Quaoar.
    pub Quaoar: String,
    /// Chart label for Cupido (pin default).
    #[serde(default = "default_cupido")]
    pub Cupido: String,
    /// Chart label for Hades (pin default).
    #[serde(default = "default_hades")]
    pub Hades: String,
    /// Chart label for Zeus (pin default).
    #[serde(default = "default_zeus")]
    pub Zeus: String,
    /// Chart label for Kronos (pin default).
    #[serde(default = "default_kronos")]
    pub Kronos: String,
    /// Chart label for Apollon (pin default).
    #[serde(default = "default_apollon")]
    pub Apollon: String,
    /// Chart label for Admetos (pin default).
    #[serde(default = "default_admetos")]
    pub Admetos: String,
    /// Chart label for Vulkanus (pin default).
    #[serde(default = "default_vulkanus")]
    pub Vulkanus: String,
    /// Chart label for Poseidon (pin default).
    #[serde(default = "default_poseidon")]
    pub Poseidon: String,
    /// Chart label for Regulus.
    pub Regulus: String,
    /// Chart label for Spica.
    pub Spica: String,
    /// Chart label for Aldebaran (pin default).
    #[serde(default = "default_aldebaran")]
    pub Aldebaran: String,
    /// Chart label for Antares (pin default).
    #[serde(default = "default_antares")]
    pub Antares: String,
    /// Chart label for Sirius (pin default).
    #[serde(default = "default_sirius")]
    pub Sirius: String,
    /// Chart label for Fomalhaut (pin default).
    #[serde(default = "default_fomalhaut")]
    pub Fomalhaut: String,
    /// Chart label for Algol (pin default).
    #[serde(default = "default_algol")]
    pub Algol: String,
    /// Chart label for Betelgeuse (pin default).
    #[serde(default = "default_betelgeuse")]
    pub Betelgeuse: String,
    /// Chart label for Canopus (pin default).
    #[serde(default = "default_canopus")]
    pub Canopus: String,
    /// Chart label for Procyon (pin default).
    #[serde(default = "default_procyon")]
    pub Procyon: String,
    /// Chart label for Arcturus (pin default).
    #[serde(default = "default_arcturus")]
    pub Arcturus: String,
    /// Chart label for Pollux (pin default).
    #[serde(default = "default_pollux")]
    pub Pollux: String,
    /// Chart label for Deneb (pin default).
    #[serde(default = "default_deneb")]
    pub Deneb: String,
    /// Chart label for Altair (pin default).
    #[serde(default = "default_altair")]
    pub Altair: String,
    /// Chart label for Rigel (pin default).
    #[serde(default = "default_rigel")]
    pub Rigel: String,
    /// Chart label for Achernar (pin default).
    #[serde(default = "default_achernar")]
    pub Achernar: String,
    /// Chart label for Capella (pin default).
    #[serde(default = "default_capella")]
    pub Capella: String,
    /// Chart label for Vega (pin default).
    #[serde(default = "default_vega")]
    pub Vega: String,
    /// Chart label for Alcyone (pin default).
    #[serde(default = "default_alcyone")]
    pub Alcyone: String,
    /// Chart label for Alphecca (pin default).
    #[serde(default = "default_alphecca")]
    pub Alphecca: String,
    /// Chart label for Algorab (pin default).
    #[serde(default = "default_algorab")]
    pub Algorab: String,
    /// Chart label for Deneb Algedi (pin default).
    #[serde(default = "default_deneb_algedi")]
    pub Deneb_Algedi: String,
    /// Chart label for Alkaid (pin default).
    #[serde(default = "default_alkaid")]
    pub Alkaid: String,
    /// Chart label for the Part of Fortune.
    pub Pars_Fortunae: String,
    /// Chart label for the Part of Spirit.
    pub Pars_Spiritus: String,
    /// Chart label for the Part of Love.
    pub Pars_Amoris: String,
    /// Chart label for the Part of Faith.
    pub Pars_Fidei: String,
    /// Chart label for the Vertex.
    pub Vertex: String,
    /// Chart label for the Anti-Vertex.
    pub Anti_Vertex: String,
}

fn default_heliocentric_return() -> String {
    "Heliocentric Return".to_owned()
}
fn default_node_return() -> String {
    "Node Return".to_owned()
}
fn default_diurnality() -> String {
    "Diurnality".to_owned()
}
fn default_diurnal() -> String {
    "Diurnal".to_owned()
}
fn default_nocturnal() -> String {
    "Nocturnal".to_owned()
}
fn default_relationship_score() -> String {
    "Relationship Score".to_owned()
}
fn default_relationship_minimal() -> String {
    "Minimal".to_owned()
}
fn default_relationship_medium() -> String {
    "Medium".to_owned()
}
fn default_relationship_important() -> String {
    "Important".to_owned()
}
fn default_relationship_very_important() -> String {
    "Very Important".to_owned()
}
fn default_relationship_exceptional() -> String {
    "Exceptional".to_owned()
}
fn default_relationship_rare_exceptional() -> String {
    "Rare Exceptional".to_owned()
}
fn default_polar_fallback() -> String {
    "polar fallback".to_owned()
}
fn default_selenocentric() -> String {
    "Selenocentric".to_owned()
}
fn default_mercurycentric() -> String {
    "Mercurycentric".to_owned()
}
fn default_venuscentric() -> String {
    "Venuscentric".to_owned()
}
fn default_marscentric() -> String {
    "Marscentric".to_owned()
}
fn default_jupitercentric() -> String {
    "Jupitercentric".to_owned()
}
fn default_saturncentric() -> String {
    "Saturncentric".to_owned()
}
fn default_barycentric() -> String {
    "Barycentric".to_owned()
}
fn default_chart_contents() -> String {
    "{points} points, {aspects} aspects".to_owned()
}
fn default_cusp_position_comparison() -> String {
    "Cusp Position Comparison".to_owned()
}
fn default_transit_cusp() -> String {
    "Transit Cusp".to_owned()
}
fn default_return_cusp() -> String {
    "Return Cusp".to_owned()
}
fn default_house() -> String {
    "House".to_owned()
}
fn default_point() -> String {
    "Point".to_owned()
}
fn default_transit() -> String {
    "Transit".to_owned()
}
fn default_transit_point() -> String {
    "Transit Point".to_owned()
}
fn default_natal_house() -> String {
    "Natal House".to_owned()
}
fn default_house_position() -> String {
    "House Position".to_owned()
}
fn default_synastry_chart() -> String {
    "Synastry".to_owned()
}
fn default_progression() -> String {
    "Progression".to_owned()
}
fn default_progression_aspects() -> String {
    "Progression Aspects".to_owned()
}
fn default_progressed_cusp() -> String {
    "Progressed Cusp".to_owned()
}
fn default_progressed_point() -> String {
    "Progressed Point".to_owned()
}

/// One language pack for chart labels.
///
/// Mirrors `KerykeionLanguageModel` at the pin in field order (132 fields).
/// Fields without a pin default are required; the rest deserialize to their
/// pin English default when omitted so older third-party packs keep
/// validating. `celestial_points` nests [`LanguageCelestialPoints`];
/// `weekdays` is the optional English-weekday mapping (`None` default).
///
/// # Adaptations
///
/// - The pin key `type` is spelled `type_` with an in-place serde rename
///   (`type` is a Rust keyword); the order script allowlists it like the
///   `eclipse_type`/`type` pair.
/// - `weekdays: None` serializes omitted (`skip_serializing_if`) while the
///   pinned output emits `null`.
#[allow(non_snake_case)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KerykeionLanguage {
    /// Info label.
    pub info: String,
    /// Cusp label.
    pub cusp: String,
    /// Longitude label.
    pub longitude: String,
    /// Latitude label.
    pub latitude: String,
    /// North label.
    pub north: String,
    /// East label.
    pub east: String,
    /// South label.
    pub south: String,
    /// West label.
    pub west: String,
    /// Fire element label.
    pub fire: String,
    /// Earth element label.
    pub earth: String,
    /// Air element label.
    pub air: String,
    /// Water element label.
    pub water: String,
    /// "And" word.
    pub and_word: String,
    /// Transits label.
    pub transits: String,
    /// Type label (pin key `type`).
    #[serde(rename = "type")]
    pub type_: String,
    /// Couple aspects label.
    pub couple_aspects: String,
    /// Synastry aspects label.
    pub synastry_aspects: String,
    /// Transit aspects label.
    pub transit_aspects: String,
    /// Planets-and-house label.
    pub planets_and_house: String,
    /// Transit name label.
    pub transit_name: String,
    /// Lunar phase label.
    pub lunar_phase: String,
    /// Lunation day label.
    pub lunation_day: String,
    /// Heliocentric return label (pin default).
    #[serde(default = "default_heliocentric_return")]
    pub heliocentric_return: String,
    /// Lunar node return label (pin default).
    #[serde(default = "default_node_return")]
    pub node_return: String,
    /// Diurnality label (pin default).
    #[serde(default = "default_diurnality")]
    pub diurnality: String,
    /// Diurnal value (pin default).
    #[serde(default = "default_diurnal")]
    pub diurnal: String,
    /// Nocturnal value (pin default).
    #[serde(default = "default_nocturnal")]
    pub nocturnal: String,
    /// Relationship score label (pin default).
    #[serde(default = "default_relationship_score")]
    pub relationship_score: String,
    /// Minimal band (pin default).
    #[serde(default = "default_relationship_minimal")]
    pub relationship_score_minimal: String,
    /// Medium band (pin default).
    #[serde(default = "default_relationship_medium")]
    pub relationship_score_medium: String,
    /// Important band (pin default).
    #[serde(default = "default_relationship_important")]
    pub relationship_score_important: String,
    /// Very important band (pin default).
    #[serde(default = "default_relationship_very_important")]
    pub relationship_score_very_important: String,
    /// Exceptional band (pin default).
    #[serde(default = "default_relationship_exceptional")]
    pub relationship_score_exceptional: String,
    /// Rare exceptional band (pin default).
    #[serde(default = "default_relationship_rare_exceptional")]
    pub relationship_score_rare_exceptional: String,
    /// Polar fallback note (pin default): the parenthetical note appended
    /// to the house system label when a polar latitude forced a substitute
    /// system.
    #[serde(default = "default_polar_fallback")]
    pub polar_fallback: String,
    /// Day label.
    pub day: String,
    /// Per-point translations.
    pub celestial_points: LanguageCelestialPoints,
    /// Composite chart label.
    pub composite_chart: String,
    /// Midpoints label.
    pub midpoints: String,
    /// North letter.
    pub north_letter: String,
    /// East letter.
    pub east_letter: String,
    /// South letter.
    pub south_letter: String,
    /// West letter.
    pub west_letter: String,
    /// Tropical zodiac label.
    pub tropical: String,
    /// Sidereal zodiac label.
    pub sidereal: String,
    /// Zodiac label.
    pub zodiac: String,
    /// Ayanamsa label.
    pub ayanamsa: String,
    /// Apparent geocentric label.
    pub apparent_geocentric: String,
    /// Heliocentric label.
    pub heliocentric: String,
    /// Topocentric label.
    pub topocentric: String,
    /// True geocentric label.
    pub true_geocentric: String,
    /// Selenocentric label (pin default).
    #[serde(default = "default_selenocentric")]
    pub selenocentric: String,
    /// Mercurycentric label (pin default).
    #[serde(default = "default_mercurycentric")]
    pub mercurycentric: String,
    /// Venuscentric label (pin default).
    #[serde(default = "default_venuscentric")]
    pub venuscentric: String,
    /// Marscentric label (pin default).
    #[serde(default = "default_marscentric")]
    pub marscentric: String,
    /// Jupitercentric label (pin default).
    #[serde(default = "default_jupitercentric")]
    pub jupitercentric: String,
    /// Saturncentric label (pin default).
    #[serde(default = "default_saturncentric")]
    pub saturncentric: String,
    /// Barycentric label (pin default).
    #[serde(default = "default_barycentric")]
    pub barycentric: String,
    /// SVG description template (pin default): accessibility summary of
    /// what the chart holds, read out by the SVG `<desc>`. Takes `{points}`
    /// and `{aspects}` placeholders.
    #[serde(default = "default_chart_contents")]
    pub chart_contents: String,
    /// New moon label.
    pub new_moon: String,
    /// Waxing crescent label.
    pub waxing_crescent: String,
    /// First quarter label.
    pub first_quarter: String,
    /// Waxing gibbous label.
    pub waxing_gibbous: String,
    /// Full moon label.
    pub full_moon: String,
    /// Waning gibbous label.
    pub waning_gibbous: String,
    /// Last quarter label.
    pub last_quarter: String,
    /// Waning crescent label.
    pub waning_crescent: String,
    /// Houses label.
    pub houses: String,
    /// Domification label.
    pub domification: String,
    /// House system A label.
    pub houses_system_A: String,
    /// House system B label.
    pub houses_system_B: String,
    /// House system C label.
    pub houses_system_C: String,
    /// House system D label.
    pub houses_system_D: String,
    /// House system F label.
    pub houses_system_F: String,
    /// House system H label.
    pub houses_system_H: String,
    /// House system I label.
    pub houses_system_I: String,
    /// House system i label.
    pub houses_system_i: String,
    /// House system K label.
    pub houses_system_K: String,
    /// House system L label.
    pub houses_system_L: String,
    /// House system M label.
    pub houses_system_M: String,
    /// House system N label.
    pub houses_system_N: String,
    /// House system O label.
    pub houses_system_O: String,
    /// House system P label.
    pub houses_system_P: String,
    /// House system Q label.
    pub houses_system_Q: String,
    /// House system R label.
    pub houses_system_R: String,
    /// House system S label.
    pub houses_system_S: String,
    /// House system T label.
    pub houses_system_T: String,
    /// House system U label.
    pub houses_system_U: String,
    /// House system V label.
    pub houses_system_V: String,
    /// House system W label.
    pub houses_system_W: String,
    /// House system X label.
    pub houses_system_X: String,
    /// House system Y label.
    pub houses_system_Y: String,
    /// Natal chart label.
    pub Natal: String,
    /// Synastry chart label.
    pub Synastry: String,
    /// Transit chart label.
    pub Transit: String,
    /// Composite chart label.
    pub Composite: String,
    /// Return chart label (pin field title `DualReturnChart`).
    pub Return: String,
    /// Return aspects label.
    pub return_aspects: String,
    /// Solar return label.
    pub solar_return: String,
    /// Lunar return label.
    pub lunar_return: String,
    /// Inner wheel label.
    pub inner_wheel: String,
    /// Outer wheel label.
    pub outer_wheel: String,
    /// House position comparison label.
    pub house_position_comparison: String,
    /// Cusp position comparison label (pin default).
    #[serde(default = "default_cusp_position_comparison")]
    pub cusp_position_comparison: String,
    /// Transit cusp label (pin default).
    #[serde(default = "default_transit_cusp")]
    pub transit_cusp: String,
    /// Return cusp label (pin default).
    #[serde(default = "default_return_cusp")]
    pub return_cusp: String,
    /// House label (pin default).
    #[serde(default = "default_house")]
    pub house: String,
    /// Return point label.
    pub return_point: String,
    /// Natal label.
    pub natal: String,
    /// Perspective type label.
    pub perspective_type: String,
    /// Location label.
    pub location: String,
    /// Day of week label.
    pub day_of_week: String,
    /// Elements label.
    pub elements: String,
    /// Qualities label.
    pub qualities: String,
    /// Cardinal label.
    pub cardinal: String,
    /// Fixed label.
    pub fixed: String,
    /// Mutable label.
    pub mutable: String,
    /// Birth chart label.
    pub birth_chart: String,
    /// Natal info panel label.
    pub chart_info_natal_label: String,
    /// Transit info panel label.
    pub chart_info_transit_label: String,
    /// Generic point label (pin default).
    #[serde(default = "default_point")]
    pub point: String,
    /// Transit label (pin default).
    #[serde(default = "default_transit")]
    pub transit: String,
    /// Transit point label (pin default).
    #[serde(default = "default_transit_point")]
    pub transit_point: String,
    /// Natal house label (pin default).
    #[serde(default = "default_natal_house")]
    pub natal_house: String,
    /// House position label (pin default).
    #[serde(default = "default_house_position")]
    pub house_position: String,
    /// Synastry chart label (pin default).
    #[serde(default = "default_synastry_chart")]
    pub synastry_chart: String,
    /// Progression label (pin default).
    #[serde(default = "default_progression")]
    pub progression: String,
    /// Progression aspects label (pin default).
    #[serde(default = "default_progression_aspects")]
    pub progression_aspects: String,
    /// Progressed cusp label (pin default).
    #[serde(default = "default_progressed_cusp")]
    pub progressed_cusp: String,
    /// Progressed point label (pin default).
    #[serde(default = "default_progressed_point")]
    pub progressed_point: String,
    /// Progression info panel label (pin default).
    #[serde(default = "default_progression")]
    pub chart_info_progression_label: String,
    /// Weekday mapping override (`None` default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekdays: Option<BTreeMap<String, String>>,
}

/// Global settings: language packs keyed by language code.
///
/// Mirrors `KerykeionSettingsModel` at the pin (single field
/// `language_settings`). This struct defines the serialized shape.
///
/// # Adaptation
///
/// The map uses a `BTreeMap` for deterministic key order; the pin dict
/// preserves insertion order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KerykeionSettings {
    /// Language packs by code (`EN`, `IT`, …).
    pub language_settings: BTreeMap<String, KerykeionLanguage>,
}

fn default_planet_black() -> String {
    "#000000".to_owned()
}

/// SVG chart template variables.
///
/// Mirrors `ChartTemplateModel` at the pin in field order (144 fields):
/// SVG fragment slots, canvas translations, dimensions, per-point/zodiac/
/// aspect inks and info strings. The drawer fills these keys inline
/// and serialization keeps the same keys for round trips.
///
/// # Adaptations
///
/// - Empty-string pin defaults (`stringDescription`, `makeHouseSectors`,
///   `makeGauquelinSectors`) use plain `#[serde(default)]`.
/// - `planets_color_42`–`planets_color_61` default to `"#000000"` like the
///   pin.
/// - Field names keep the pin spelling (including camelCase) so serialized
///   keys stay byte-identical; hence the `non_snake_case` allowance.
#[allow(non_snake_case)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartTemplate {
    /// SVG markup for the transit ring.
    pub transitRing: String,
    /// SVG markup for the degree ring.
    pub degreeRing: String,
    /// SVG markup for the background circle.
    pub background_circle: String,
    /// SVG markup for the first circle.
    pub first_circle: String,
    /// SVG markup for the second circle.
    pub second_circle: String,
    /// SVG markup for the third circle.
    pub third_circle: String,
    /// SVG markup for aspects.
    pub makeAspects: String,
    /// SVG markup for the aspect grid.
    pub makeAspectGrid: String,
    /// SVG markup for the dual-chart aspect list.
    pub makeDoubleChartAspectList: String,
    /// SVG markup for the house comparison grid.
    pub makeHouseComparisonGrid: String,
    /// Combined wheel translate/scale transform.
    ///
    /// The whole transform, not just its y: the wheel is a fixed-radius
    /// drawing placed by a translate, with a scale on tall canvases, and the
    /// two arrive as one string because the order matters — translate
    /// outside, scale inside (pin `#:` comment; the attribute docstring's
    /// "vertical translation" omits the scale).
    pub full_wheel_transform: String,
    /// Vertical translation of the houses/planets grid.
    pub houses_and_planets_translate_y: i64,
    /// Vertical translation of the aspect grid.
    pub aspect_grid_translate_y: i64,
    /// Vertical translation of the aspect list.
    pub aspect_list_translate_y: i64,
    /// Vertical translation of the title block.
    pub title_translate_y: i64,
    /// Vertical translation of the elements block.
    pub elements_translate_y: i64,
    /// Vertical translation of the qualities block.
    pub qualities_translate_y: i64,
    /// Vertical translation of the lunar phase block.
    pub lunar_phase_translate_y: i64,
    /// Vertical translation of the bottom-left block.
    pub bottom_left_translate_y: i64,
    /// Chart height in pixels.
    pub chart_height: f64,
    /// Chart width in pixels.
    pub chart_width: f64,
    /// SVG viewBox attribute value.
    pub viewbox: String,
    /// Chart title string.
    pub stringTitle: String,
    /// Screen-reader description (pin default `""`): the sentence read in
    /// place of the wheel (SVG `<desc>`).
    #[serde(default)]
    pub stringDescription: String,
    /// Top-left line 0.
    pub top_left_0: String,
    /// Bottom-left line 0.
    pub bottom_left_0: String,
    /// Bottom-left line 1.
    pub bottom_left_1: String,
    /// Bottom-left line 2.
    pub bottom_left_2: String,
    /// Bottom-left line 3.
    pub bottom_left_3: String,
    /// Bottom-left line 4.
    pub bottom_left_4: String,
    /// Bottom-left line 5 (diurnality on most types; the composite renderer
    /// puts diurnality in line 4, the slot it already left blank, and blanks
    /// this one — do not assume line 5 means diurnality).
    pub bottom_left_5: String,
    /// Top-left line 1.
    pub top_left_1: String,
    /// Top-left line 2.
    pub top_left_2: String,
    /// Top-left line 3.
    pub top_left_3: String,
    /// Top-left line 4.
    pub top_left_4: String,
    /// Top-left line 5.
    pub top_left_5: String,
    /// Font color.
    pub paper_color_0: String,
    /// Dynamic background color (can be transparent or theme color).
    pub background_color: String,
    /// Planet color slot 0 (Sun).
    pub planets_color_0: String,
    /// Planet color slot 1 (Moon).
    pub planets_color_1: String,
    /// Planet color slot 2 (Mercury).
    pub planets_color_2: String,
    /// Planet color slot 3 (Venus).
    pub planets_color_3: String,
    /// Planet color slot 4 (Mars).
    pub planets_color_4: String,
    /// Planet color slot 5 (Jupiter).
    pub planets_color_5: String,
    /// Planet color slot 6 (Saturn).
    pub planets_color_6: String,
    /// Planet color slot 7 (Uranus).
    pub planets_color_7: String,
    /// Planet color slot 8 (Neptune).
    pub planets_color_8: String,
    /// Planet color slot 9 (Pluto).
    pub planets_color_9: String,
    /// Planet color slot 10 (North Node).
    pub planets_color_10: String,
    /// Planet color slot 11 (South Node).
    pub planets_color_11: String,
    /// Planet color slot 12 (Chiron).
    pub planets_color_12: String,
    /// Planet color slot 13 (Ceres).
    pub planets_color_13: String,
    /// Planet color slot 14 (Pallas).
    pub planets_color_14: String,
    /// Planet color slot 15 (Juno).
    pub planets_color_15: String,
    /// Planet color slot 16 (Vesta).
    pub planets_color_16: String,
    /// Planet color slot 17 (Pars Fortunae).
    pub planets_color_17: String,
    /// Planet color slot 18 (Draconic Moon).
    pub planets_color_18: String,
    /// Planet color slot 19.
    pub planets_color_19: String,
    /// Planet color slot 20.
    pub planets_color_20: String,
    /// Planet color slot 21.
    pub planets_color_21: String,
    /// Planet color slot 22.
    pub planets_color_22: String,
    /// Planet color slot 23.
    pub planets_color_23: String,
    /// Planet color slot 24.
    pub planets_color_24: String,
    /// Planet color slot 25.
    pub planets_color_25: String,
    /// Planet color slot 26.
    pub planets_color_26: String,
    /// Planet color slot 27.
    pub planets_color_27: String,
    /// Planet color slot 28.
    pub planets_color_28: String,
    /// Planet color slot 29.
    pub planets_color_29: String,
    /// Planet color slot 30.
    pub planets_color_30: String,
    /// Planet color slot 31.
    pub planets_color_31: String,
    /// Planet color slot 32.
    pub planets_color_32: String,
    /// Planet color slot 33.
    pub planets_color_33: String,
    /// Planet color slot 34.
    pub planets_color_34: String,
    /// Planet color slot 35.
    pub planets_color_35: String,
    /// Planet color slot 36.
    pub planets_color_36: String,
    /// Planet color slot 37.
    pub planets_color_37: String,
    /// Planet color slot 38.
    pub planets_color_38: String,
    /// Planet color slot 39.
    pub planets_color_39: String,
    /// Planet color slot 40.
    pub planets_color_40: String,
    /// Planet color slot 41.
    pub planets_color_41: String,
    /// Planet color slot 42 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_42: String,
    /// Planet color slot 43 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_43: String,
    /// Planet color slot 44 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_44: String,
    /// Planet color slot 45 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_45: String,
    /// Planet color slot 46 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_46: String,
    /// Planet color slot 47 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_47: String,
    /// Planet color slot 48 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_48: String,
    /// Planet color slot 49 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_49: String,
    /// Planet color slot 50 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_50: String,
    /// Planet color slot 51 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_51: String,
    /// Planet color slot 52 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_52: String,
    /// Planet color slot 53 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_53: String,
    /// Planet color slot 54 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_54: String,
    /// Planet color slot 55 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_55: String,
    /// Planet color slot 56 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_56: String,
    /// Planet color slot 57 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_57: String,
    /// Planet color slot 58 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_58: String,
    /// Planet color slot 59 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_59: String,
    /// Planet color slot 60 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_60: String,
    /// Planet color slot 61 (pin default `"#000000"`).
    #[serde(default = "default_planet_black")]
    pub planets_color_61: String,
    /// Zodiac color slot 0 (Aries).
    pub zodiac_color_0: String,
    /// Zodiac color slot 1 (Taurus).
    pub zodiac_color_1: String,
    /// Zodiac color slot 2 (Gemini).
    pub zodiac_color_2: String,
    /// Zodiac color slot 3 (Cancer).
    pub zodiac_color_3: String,
    /// Zodiac color slot 4 (Leo).
    pub zodiac_color_4: String,
    /// Zodiac color slot 5 (Virgo).
    pub zodiac_color_5: String,
    /// Zodiac color slot 6 (Libra).
    pub zodiac_color_6: String,
    /// Zodiac color slot 7 (Scorpio).
    pub zodiac_color_7: String,
    /// Zodiac color slot 8 (Sagittarius).
    pub zodiac_color_8: String,
    /// Zodiac color slot 9 (Capricorn).
    pub zodiac_color_9: String,
    /// Zodiac color slot 10 (Aquarius).
    pub zodiac_color_10: String,
    /// Zodiac color slot 11 (Pisces).
    pub zodiac_color_11: String,
    /// Aspect color for conjunction.
    pub orb_color_0: String,
    /// Aspect color for semi-sextile.
    pub orb_color_30: String,
    /// Aspect color for semi-square.
    pub orb_color_45: String,
    /// Aspect color for sextile.
    pub orb_color_60: String,
    /// Aspect color for quintile.
    pub orb_color_72: String,
    /// Aspect color for square.
    pub orb_color_90: String,
    /// Aspect color for trine.
    pub orb_color_120: String,
    /// Aspect color for sesqui-quadrate.
    pub orb_color_135: String,
    /// Aspect color for bi-quintile.
    pub orb_color_144: String,
    /// Aspect color for quincunx.
    pub orb_color_150: String,
    /// Aspect color for opposition.
    pub orb_color_180: String,
    /// SVG markup for zodiac signs.
    pub makeZodiac: String,
    /// SVG markup for houses.
    pub makeHouses: String,
    /// House sector wedges: transparent markup for interactive highlighting
    /// (pin default `""`).
    #[serde(default)]
    pub makeHouseSectors: String,
    /// Gauquelin sector overlay: SVG markup, empty when not active
    /// (pin default `""`).
    #[serde(default)]
    pub makeGauquelinSectors: String,
    /// SVG markup for planets.
    pub makePlanets: String,
    /// SVG markup for the main planet grid.
    pub makeMainPlanetGrid: String,
    /// SVG markup for the secondary planet grid.
    pub makeSecondaryPlanetGrid: String,
    /// SVG markup for the main houses grid.
    pub makeMainHousesGrid: String,
    /// SVG markup for the secondary houses grid.
    pub makeSecondaryHousesGrid: String,
    /// CSS color style tag.
    pub color_style_tag: String,
    /// Elements header string.
    pub elements_string: String,
    /// Fire element string with percentage.
    pub fire_string: String,
    /// Earth element string with percentage.
    pub earth_string: String,
    /// Air element string with percentage.
    pub air_string: String,
    /// Water element string with percentage.
    pub water_string: String,
    /// Qualities header string.
    pub qualities_string: String,
    /// Cardinal quality string with percentage.
    pub cardinal_string: String,
    /// Fixed quality string with percentage.
    pub fixed_string: String,
    /// Mutable quality string with percentage.
    pub mutable_string: String,
    /// SVG markup for the lunar phase.
    pub makeLunarPhase: String,
    /// Font stack declared on the SVG root, so every text node inherits one font.
    pub chart_font_family: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_tables_have_source_counts_and_order() {
        assert_eq!(CHART_COLOR_ROWS.len(), 37);
        assert_eq!(CELESTIAL_ROWS.len(), 53);
        assert_eq!(ASPECT_ROWS.len(), 11);
        let ids: Vec<i64> = CELESTIAL_ROWS.iter().map(|row| row.0).collect();
        assert_eq!(ids[0], 0);
        assert_eq!(ids[33], 33);
        assert_eq!(ids[34], 36);
        assert_eq!(ids[52], 73);
        let degrees: Vec<i32> = ASPECT_ROWS.iter().map(|row| row.0).collect();
        assert_eq!(
            degrees,
            vec![0, 30, 45, 60, 72, 90, 120, 135, 144, 150, 180]
        );
    }

    #[test]
    fn dynamic_star_ids_follow_input_positions() {
        let existing = default_celestial_points_settings();
        // "Sun" (input position 0) is skipped; "Sirius" keeps id 1001.
        let extras =
            build_dynamic_fixed_star_settings(&["Sun".to_owned(), "Sirius".to_owned()], &existing);
        assert_eq!(extras.len(), 1);
        assert_eq!(extras[0].id, 1001);
        assert_eq!(extras[0].name, "Sirius");
    }

    #[test]
    fn dynamic_midpoint_label_rules() {
        let existing = default_celestial_points_settings();
        let extras = build_dynamic_midpoint_settings(&["Midpoint".to_owned()], &existing);
        assert_eq!(extras.len(), 1);
        assert_eq!(extras[0].label, "Midpoint");
        let pair = build_dynamic_midpoint_settings(&["Sun_Moon_Midpoint".to_owned()], &existing);
        assert_eq!(pair[0].label, "Sun/Moon");
    }

    #[test]
    fn default_entries_carry_no_optionals() {
        for setting in default_celestial_points_settings() {
            assert!(setting.is_active.is_none());
            assert!(setting.glyph_id.is_none());
        }
        for setting in default_chart_aspects_settings() {
            assert!(setting.orb.is_none());
        }
    }

    #[test]
    fn language_celestial_defaults_match_pin() {
        use serde_json::{Map, Value};
        let required = [
            "Sun",
            "Moon",
            "Mercury",
            "Venus",
            "Mars",
            "Jupiter",
            "Saturn",
            "Uranus",
            "Neptune",
            "Pluto",
            "True_North_Lunar_Node",
            "Mean_North_Lunar_Node",
            "Chiron",
            "Ascendant",
            "Descendant",
            "Medium_Coeli",
            "Imum_Coeli",
            "Mean_Lilith",
            "True_South_Lunar_Node",
            "Mean_South_Lunar_Node",
            "True_Lilith",
            "Earth",
            "Pholus",
            "Ceres",
            "Pallas",
            "Juno",
            "Vesta",
            "Eris",
            "Sedna",
            "Haumea",
            "Makemake",
            "Ixion",
            "Orcus",
            "Quaoar",
            "Regulus",
            "Spica",
            "Pars_Fortunae",
            "Pars_Spiritus",
            "Pars_Amoris",
            "Pars_Fidei",
            "Vertex",
            "Anti_Vertex",
        ];
        assert_eq!(required.len(), 42);
        let mut map = Map::new();
        for key in required {
            map.insert(key.to_owned(), Value::String("REQ".into()));
        }
        let parsed: LanguageCelestialPoints =
            serde_json::from_value(Value::Object(map)).expect("required-only celestial pack");
        assert_eq!(parsed.Cupido, "Cupido");
        assert_eq!(parsed.Deneb_Algedi, "Deneb Algedi");
        assert_eq!(parsed.Sirius, "Sirius");
        assert_eq!(parsed.Interpolated_Lilith, "Interpolated Lilith");
        assert_eq!(parsed.White_Moon, "White Moon");
        let rendered = serde_json::to_string(&parsed).unwrap();
        assert!(rendered.starts_with("{\"Sun\":\"REQ\""));
        assert!(
            rendered.find("\"Quaoar\"").unwrap() < rendered.find("\"Cupido\"").unwrap(),
            "pin order keeps required Quaoar before defaulted Cupido"
        );
    }

    #[test]
    fn language_pack_type_key_and_defaults() {
        use serde_json::{Map, Value};
        let mut celestial = Map::new();
        for key in [
            "Sun",
            "Moon",
            "Mercury",
            "Venus",
            "Mars",
            "Jupiter",
            "Saturn",
            "Uranus",
            "Neptune",
            "Pluto",
            "True_North_Lunar_Node",
            "Mean_North_Lunar_Node",
            "Chiron",
            "Ascendant",
            "Descendant",
            "Medium_Coeli",
            "Imum_Coeli",
            "Mean_Lilith",
            "True_South_Lunar_Node",
            "Mean_South_Lunar_Node",
            "True_Lilith",
            "Earth",
            "Pholus",
            "Ceres",
            "Pallas",
            "Juno",
            "Vesta",
            "Eris",
            "Sedna",
            "Haumea",
            "Makemake",
            "Ixion",
            "Orcus",
            "Quaoar",
            "Regulus",
            "Spica",
            "Pars_Fortunae",
            "Pars_Spiritus",
            "Pars_Amoris",
            "Pars_Fidei",
            "Vertex",
            "Anti_Vertex",
        ] {
            celestial.insert(key.to_owned(), Value::String("P".into()));
        }
        let required = [
            "info",
            "cusp",
            "longitude",
            "latitude",
            "north",
            "east",
            "south",
            "west",
            "fire",
            "earth",
            "air",
            "water",
            "and_word",
            "transits",
            "type",
            "couple_aspects",
            "synastry_aspects",
            "transit_aspects",
            "planets_and_house",
            "transit_name",
            "lunar_phase",
            "lunation_day",
            "day",
            "composite_chart",
            "midpoints",
            "north_letter",
            "east_letter",
            "south_letter",
            "west_letter",
            "tropical",
            "sidereal",
            "zodiac",
            "ayanamsa",
            "apparent_geocentric",
            "heliocentric",
            "topocentric",
            "true_geocentric",
            "new_moon",
            "waxing_crescent",
            "first_quarter",
            "waxing_gibbous",
            "full_moon",
            "waning_gibbous",
            "last_quarter",
            "waning_crescent",
            "houses",
            "domification",
            "houses_system_A",
            "houses_system_B",
            "houses_system_C",
            "houses_system_D",
            "houses_system_F",
            "houses_system_H",
            "houses_system_I",
            "houses_system_i",
            "houses_system_K",
            "houses_system_L",
            "houses_system_M",
            "houses_system_N",
            "houses_system_O",
            "houses_system_P",
            "houses_system_Q",
            "houses_system_R",
            "houses_system_S",
            "houses_system_T",
            "houses_system_U",
            "houses_system_V",
            "houses_system_W",
            "houses_system_X",
            "houses_system_Y",
            "Natal",
            "Synastry",
            "Transit",
            "Composite",
            "Return",
            "return_aspects",
            "solar_return",
            "lunar_return",
            "inner_wheel",
            "outer_wheel",
            "house_position_comparison",
            "return_point",
            "natal",
            "perspective_type",
            "location",
            "day_of_week",
            "elements",
            "qualities",
            "cardinal",
            "fixed",
            "mutable",
            "birth_chart",
            "chart_info_natal_label",
            "chart_info_transit_label",
        ];
        let mut map = Map::new();
        for key in required {
            let value = if key == "type" { "T" } else { "REQ" };
            map.insert(key.to_owned(), Value::String(value.into()));
        }
        map.insert("celestial_points".to_owned(), Value::Object(celestial));
        let parsed: KerykeionLanguage =
            serde_json::from_value(Value::Object(map)).expect("required-only language pack");
        assert_eq!(parsed.type_, "T");
        assert_eq!(parsed.heliocentric_return, "Heliocentric Return");
        assert_eq!(parsed.polar_fallback, "polar fallback");
        assert_eq!(parsed.selenocentric, "Selenocentric");
        assert_eq!(parsed.chart_contents, "{points} points, {aspects} aspects");
        assert_eq!(parsed.house, "House");
        assert_eq!(parsed.chart_info_progression_label, "Progression");
        assert!(parsed.weekdays.is_none());
        let rendered = serde_json::to_string(&parsed).unwrap();
        assert!(rendered.contains("\"type\":\"T\""), "pin key stays `type`");
        assert!(!rendered.contains("type_"), "no Rust-side name leaks");
        assert!(!rendered.contains("weekdays"), "None weekdays stay omitted");
        assert!(
            rendered.find("\"lunation_day\"").unwrap()
                < rendered.find("\"heliocentric_return\"").unwrap()
        );
    }

    #[test]
    fn chart_template_numeric_types_and_defaults() {
        use serde_json::{Map, Value};
        let mut map = Map::new();
        for key in [
            "transitRing",
            "degreeRing",
            "background_circle",
            "first_circle",
            "second_circle",
            "third_circle",
            "makeAspects",
            "makeAspectGrid",
            "makeDoubleChartAspectList",
            "makeHouseComparisonGrid",
            "full_wheel_transform",
            "viewbox",
            "stringTitle",
            "top_left_0",
            "bottom_left_0",
            "bottom_left_1",
            "bottom_left_2",
            "bottom_left_3",
            "bottom_left_4",
            "bottom_left_5",
            "top_left_1",
            "top_left_2",
            "top_left_3",
            "top_left_4",
            "top_left_5",
            "paper_color_0",
            "background_color",
            "makeZodiac",
            "makeHouses",
            "makePlanets",
            "makeMainPlanetGrid",
            "makeSecondaryPlanetGrid",
            "makeMainHousesGrid",
            "makeSecondaryHousesGrid",
            "color_style_tag",
            "elements_string",
            "fire_string",
            "earth_string",
            "air_string",
            "water_string",
            "qualities_string",
            "cardinal_string",
            "fixed_string",
            "mutable_string",
            "makeLunarPhase",
            "chart_font_family",
        ] {
            map.insert(key.to_owned(), Value::String("s".into()));
        }
        for slot in 0..42 {
            map.insert(format!("planets_color_{slot}"), Value::String("c".into()));
        }
        for slot in 0..12 {
            map.insert(format!("zodiac_color_{slot}"), Value::String("z".into()));
        }
        for deg in [0, 30, 45, 60, 72, 90, 120, 135, 144, 150, 180] {
            map.insert(format!("orb_color_{deg}"), Value::String("o".into()));
        }
        for key in [
            "houses_and_planets_translate_y",
            "aspect_grid_translate_y",
            "aspect_list_translate_y",
            "title_translate_y",
            "elements_translate_y",
            "qualities_translate_y",
            "lunar_phase_translate_y",
            "bottom_left_translate_y",
        ] {
            map.insert(key.to_owned(), serde_json::json!(7));
        }
        map.insert("chart_height".to_owned(), serde_json::json!(800.5));
        map.insert("chart_width".to_owned(), serde_json::json!(600.25));
        let parsed: ChartTemplate =
            serde_json::from_value(Value::Object(map)).expect("required-only template");
        assert_eq!(parsed.stringDescription, "");
        assert_eq!(parsed.makeHouseSectors, "");
        assert_eq!(parsed.makeGauquelinSectors, "");
        assert_eq!(parsed.planets_color_42, "#000000");
        assert_eq!(parsed.planets_color_61, "#000000");
        assert_eq!(parsed.houses_and_planets_translate_y, 7);
        assert_eq!(parsed.chart_height, 800.5);
        let rendered = serde_json::to_string(&parsed).unwrap();
        assert!(rendered.starts_with("{\"transitRing\":\"s\""));
        assert!(rendered.ends_with("\"chart_font_family\":\"s\"}"));
    }

    #[test]
    fn kerykeion_settings_map_round_trip() {
        let settings = KerykeionSettings {
            language_settings: BTreeMap::new(),
        };
        let rendered = serde_json::to_string(&settings).unwrap();
        assert_eq!(rendered, "{\"language_settings\":{}}");
        let back: KerykeionSettings = serde_json::from_str(&rendered).unwrap();
        assert_eq!(back, settings);
    }
}
