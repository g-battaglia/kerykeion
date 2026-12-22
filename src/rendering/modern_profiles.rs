//! Modern-wheel planet-cluster size profiles and row-text helpers.
//!
//! Port of the cluster-profile segment of
//! `kerykeion/charts/draw_modern.py` at the pin: the natal/dual element-size
//! and row-anchor constants, the [`ClusterProfile`] dataclass with its nine
//! `GLYPH_SIZE_PROFILES` entries (three glyph sizes × three rings), the
//! per-glyph and per-sign size adjustments (`GLYPH_SCALE_MAP`, the zodiac
//! scale maps), the retrograde marker label and the pure row-text helpers
//! (`_format_degrees_text`, `_format_minutes_text`, `motion_marker`).
//!
//! # Background
//!
//! A modern planet cluster stacks five rows — planet glyph, degrees text,
//! zodiac-sign glyph, minutes text and an optional `RX`/station marker —
//! inside its ring. The `medium` size is the historical rendering; `small`
//! draws the same cluster at 90% (`k = 0.9` homothety) and `large` grows the
//! planet glyph to classic-engine parity while keeping the dual-ring reading
//! at its medium size. Each [`ClusterProfile`] gathers the ten numbers the
//! ring renderer reads (five element sizes, five row anchors) plus the
//! pair-separation ceiling and the tether geometry, so a wheel can be asked
//! for at more than one size.
//!
//! The `medium` entries reference the module constants rather than restating
//! them, exactly like the source: the default path reads the very floats it
//! read before profiles existed. The `large` planet bases are written as the
//! source parity quotients (`1.0` single / `0.8` dual over the zodiac-wrapper
//! scale times the page scale), not as rounded decimals, so the parity is
//! exact. The separation ceilings are measured values with no owning formula.
//!
//! # Source behavior preserved
//!
//! - Every profile float, including the `Option` shape of
//!   `indicator_config` (`None` for the medium natal ring; `start_tick_length`
//!   present only on the small/large natal and outer rings), matches the pin.
//! - [`ClusterProfile::scale_config`] / [`ClusterProfile::planet_y_config`] /
//!   [`ClusterProfile::indicator_config`] return fresh copies, like the source
//!   dict builders (the profiles are shared singletons; handing out the stored
//!   mapping itself would let a caller poison every later render).
//! - [`modern_glyph_size_factor`] defaults unknown ids to `1.0` and
//!   [`modern_zodiac_cluster_scale`] defaults unknown signs to `1.0`, like the
//!   source `.get(…, 1.0)` lookups.
//! - [`format_modern_degrees_text`] / [`format_modern_minutes_text`] truncate
//!   toward zero like Python `int()` (`"23º"`, `"49'"`); the minutes
//!   multiply-then-truncate keeps the source operation order, so IEEE edge
//!   cases agree bit-for-bit.
//! - [`modern_motion_marker`] gives a named station (`SR`/`SD`) priority over
//!   plain retrograde, and only when `show_motion_state` is set; otherwise a
//!   retrograde point keeps `RX` and anything else yields `None`.
//!
//! # Adaptations
//!
//! - Lookup is typed: [`cluster_profile`] takes [`GlyphSize`] and
//!   [`ModernClusterRing`], so the source `GLYPH_SIZE_PROFILES[glyph_size]`
//!   `KeyError` on an unknown size is unspellable here — size validation lives
//!   in [`GlyphSize::parse`](crate::rendering::charts::GlyphSize::parse), which the drawer
//!   already calls. Unknown glyph ids / sign spellings stay plain `&str`
//!   lookups so the `1.0` fallback arms remain observable and tested.
//! - The profiles are live render data:
//!   [`draw_planet_ring`](crate::rendering::modern_planet_ring::draw_planet_ring) draws
//!   each ring through [`cluster_profile`] at the requested glyph size, and
//!   the separation model reserves exactly what the ring draws (same
//!   `scale_config`, same row anchors).
//!
//! ```rust
//! use kerykeion_core::rendering::charts::GlyphSize;
//! use kerykeion_core::rendering::modern_profiles::{ModernClusterRing, cluster_profile};
//!
//! let profile = cluster_profile(GlyphSize::Small, ModernClusterRing::Natal);
//! assert_eq!(profile.min_separation, 6.75);
//! assert!(profile.indicator.is_some());
//! let medium = cluster_profile(GlyphSize::Medium, ModernClusterRing::Natal);
//! assert!(medium.indicator.is_none());
//! ```

use crate::foundation::models::ChartPoint;
use crate::rendering::charts::{GlyphSize, MODERN_ZODIAC_BG_SCALE, station_label};
use bigdecimal::{FromPrimitive, ToPrimitive, num_bigint::BigInt};

/// Planet glyph base scale: a 24-unit-native symbol drawn at this scale
/// inks about 4.35 visual units.
///
/// Port of `draw_modern.PLANET_SCALE_BASE`.
pub const MODERN_PLANET_SCALE_BASE: f64 = 0.18144;

/// Degrees-text font size in wheel units.
///
/// Port of `draw_modern.DEGREES_FONT_SIZE`.
pub const MODERN_DEGREES_FONT_SIZE: f64 = 2.24;

/// Zodiac-sign glyph base scale: a 32-unit-native symbol at this scale keeps
/// the visible step-down below the degrees row.
///
/// Port of `draw_modern.SIGN_SCALE_BASE`.
pub const MODERN_SIGN_SCALE_BASE: f64 = 0.09484;

/// Minutes-text font size in wheel units.
///
/// Port of `draw_modern.MINUTES_FONT_SIZE`.
pub const MODERN_MINUTES_FONT_SIZE: f64 = 2.072;

/// Retrograde/station marker font size in wheel units.
///
/// Port of `draw_modern.RX_FONT_SIZE`.
pub const MODERN_RX_FONT_SIZE: f64 = 1.792;

/// Natal planet-glyph row anchor (wheel-local y; radius = 50 − y).
///
/// Port of `draw_modern.NATAL_PLANET_GLYPH_Y`.
pub const MODERN_NATAL_PLANET_GLYPH_Y: f64 = 10.22;

/// Natal degrees-text row anchor.
///
/// Port of `draw_modern.NATAL_DEGREES_Y`.
pub const MODERN_NATAL_DEGREES_Y: f64 = 14.21;

/// Natal sign-glyph row anchor.
///
/// Port of `draw_modern.NATAL_SIGN_Y`.
pub const MODERN_NATAL_SIGN_Y: f64 = 17.89;

/// Natal minutes-text row anchor.
///
/// Port of `draw_modern.NATAL_MINUTES_Y`.
pub const MODERN_NATAL_MINUTES_Y: f64 = 21.89;

/// Natal marker row anchor.
///
/// Port of `draw_modern.NATAL_RX_Y`.
pub const MODERN_NATAL_RX_Y: f64 = 25.25;

/// Minimum degrees between natal planet clusters; the per-pair ceiling once
/// content-aware separations apply. Measured, not derived.
///
/// Port of `draw_modern.PLANET_MIN_SEPARATION`.
pub const MODERN_PLANET_MIN_SEPARATION: f64 = 7.75;

/// Minimum degrees between outer-ring planet clusters on dual wheels.
///
/// Port of `draw_modern.SYN_OUTER_MIN_SEPARATION`.
pub const MODERN_SYN_OUTER_MIN_SEPARATION: f64 = 5.75;

/// Minimum degrees between inner-ring planet clusters on dual wheels.
///
/// Port of `draw_modern.SYN_INNER_MIN_SEPARATION`.
pub const MODERN_SYN_INNER_MIN_SEPARATION: f64 = 9.0;

/// Dual-ring planet glyph base scale (one size for both rings).
///
/// Port of `draw_modern.SYN_PLANET_SCALE`.
pub const MODERN_SYN_PLANET_SCALE: f64 = 0.132;

/// Inner-ring planet glyph base scale: the same size, by construction.
///
/// Port of `draw_modern.SYN_PLANET_SCALE_INNER` (references `SYN_PLANET_SCALE`).
pub const MODERN_SYN_PLANET_SCALE_INNER: f64 = MODERN_SYN_PLANET_SCALE;

/// Dual-ring degrees-text font size (both rings).
///
/// Port of `draw_modern.SYN_DEGREES_FONT_SIZE`.
pub const MODERN_SYN_DEGREES_FONT_SIZE: f64 = 2.12;

/// Inner-ring degrees-text font size: the same size, by construction.
///
/// Port of `draw_modern.SYN_DEGREES_FONT_SIZE_INNER` (references
/// `SYN_DEGREES_FONT_SIZE`).
pub const MODERN_SYN_DEGREES_FONT_SIZE_INNER: f64 = MODERN_SYN_DEGREES_FONT_SIZE;

/// Dual-ring zodiac-sign base scale.
///
/// Port of `draw_modern.SYN_SIGN_SCALE`.
pub const MODERN_SYN_SIGN_SCALE: f64 = 0.05704;

/// Dual-ring minutes-text font size.
///
/// Port of `draw_modern.SYN_MINUTES_FONT_SIZE`.
pub const MODERN_SYN_MINUTES_FONT_SIZE: f64 = 1.22;

/// Dual-ring marker font size.
///
/// Port of `draw_modern.SYN_RX_FONT_SIZE`.
pub const MODERN_SYN_RX_FONT_SIZE: f64 = 1.02;

/// Outer dual-ring planet-glyph row anchor.
///
/// Port of `draw_modern.SYN_OUTER_PLANET_GLYPH_Y`.
pub const MODERN_SYN_OUTER_PLANET_GLYPH_Y: f64 = 8.38;

/// Outer dual-ring degrees-text row anchor.
///
/// Port of `draw_modern.SYN_OUTER_DEGREES_Y`.
pub const MODERN_SYN_OUTER_DEGREES_Y: f64 = 11.82;

/// Outer dual-ring sign-glyph row anchor.
///
/// Port of `draw_modern.SYN_OUTER_SIGN_Y`.
pub const MODERN_SYN_OUTER_SIGN_Y: f64 = 14.76;

/// Outer dual-ring minutes-text row anchor.
///
/// Port of `draw_modern.SYN_OUTER_MINUTES_Y`.
pub const MODERN_SYN_OUTER_MINUTES_Y: f64 = 17.37;

/// Outer dual-ring marker row anchor.
///
/// Port of `draw_modern.SYN_OUTER_RX_Y`.
pub const MODERN_SYN_OUTER_RX_Y: f64 = 19.54;

/// Inner dual-ring planet-glyph row anchor: the outer block translated inward
/// by the 14 units between the rings, then 0.30 further in to buy the tether
/// clearance the ring's ruler-less edge cannot provide.
///
/// Port of `draw_modern.SYN_INNER_PLANET_GLYPH_Y`.
pub const MODERN_SYN_INNER_PLANET_GLYPH_Y: f64 = 22.68;

/// Inner dual-ring degrees-text row anchor.
///
/// Port of `draw_modern.SYN_INNER_DEGREES_Y`.
pub const MODERN_SYN_INNER_DEGREES_Y: f64 = 26.12;

/// Inner dual-ring sign-glyph row anchor.
///
/// Port of `draw_modern.SYN_INNER_SIGN_Y`.
pub const MODERN_SYN_INNER_SIGN_Y: f64 = 29.06;

/// Inner dual-ring minutes-text row anchor.
///
/// Port of `draw_modern.SYN_INNER_MINUTES_Y`.
pub const MODERN_SYN_INNER_MINUTES_Y: f64 = 31.67;

/// Inner dual-ring marker row anchor.
///
/// Port of `draw_modern.SYN_INNER_RX_Y`.
pub const MODERN_SYN_INNER_RX_Y: f64 = 33.84;

/// House-division line outer end: just inside the ruler ring, the anchor every
/// natal tether hangs from.
///
/// Port of `draw_modern.HOUSE_LINE_OUTER_Y`.
pub const MODERN_HOUSE_LINE_OUTER_Y: f64 = 5.348;

/// Outer dual-ring tether start: the ruler's inner edge.
///
/// Port of `draw_modern.SYN_INDICATOR_OUTER_START_Y` (references
/// `HOUSE_LINE_OUTER_Y`).
pub const MODERN_SYN_INDICATOR_OUTER_START_Y: f64 = MODERN_HOUSE_LINE_OUTER_Y;

/// Outer dual-ring tether length.
///
/// Port of `draw_modern.SYN_INDICATOR_OUTER_TICK`.
pub const MODERN_SYN_INDICATOR_OUTER_TICK: f64 = 0.7;

/// Outer dual-ring tether arc radius (`r(start) − tick`).
///
/// Port of `draw_modern.SYN_INDICATOR_OUTER_ARC_R`.
pub const MODERN_SYN_INDICATOR_OUTER_ARC_R: f64 = 43.952;

/// Inner dual-ring tether start: the inner ring's own outer edge.
///
/// Port of `draw_modern.SYN_INDICATOR_INNER_START_Y`.
pub const MODERN_SYN_INDICATOR_INNER_START_Y: f64 = 20.5;

/// Inner dual-ring tether length.
///
/// Port of `draw_modern.SYN_INDICATOR_INNER_TICK`.
pub const MODERN_SYN_INDICATOR_INNER_TICK: f64 = 0.3;

/// Inner dual-ring tether arc radius (`r(start) − tick`).
///
/// Port of `draw_modern.SYN_INDICATOR_INNER_ARC_R`.
pub const MODERN_SYN_INDICATOR_INNER_ARC_R: f64 = 29.2;

/// Page scale the full-chart template applies to the 100-unit modern wheel
/// (480 px per wheel unit at the default page); stated through it so the
/// large-profile classic parity is exact rather than a rounded decimal.
///
/// Port of `draw_modern.MODERN_PAGE_SCALE`.
pub const MODERN_PAGE_SCALE: f64 = 4.8;

/// Shortest tab a tether may draw: below a quarter wheel unit the mark reads
/// as a stray dot. When the floor binds, the profile derivation pins the tab
/// and pays the difference out of the remaining air.
///
/// Port of `draw_modern.MIN_INDICATOR_TICK`.
pub const MODERN_MIN_INDICATOR_TICK: f64 = 0.25;

/// Default scale for a zodiac-sign glyph inside a planet cluster; every known
/// sign draws at this scale.
///
/// Port of `draw_modern._ZODIAC_DEFAULT_SCALE`.
pub const MODERN_ZODIAC_CLUSTER_SCALE: f64 = 0.9;

/// Text of the retrograde marker row, shared by the renderer and the
/// separation model so the reserved width can never diverge from the drawn
/// text.
///
/// Port of `draw_modern.RETROGRADE_LABEL`.
pub const MODERN_RETROGRADE_LABEL: &str = "RX";

/// Size adjustment normalizing an SVG symbol's intrinsic bounds to a roughly
/// equal visual weight inside a planet cluster.
///
/// Port of `draw_modern.GLYPH_SCALE_MAP` (unknown ids fall back to `1.0`).
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn modern_glyph_size_factor(planet_id: &str) -> f64 {
    match planet_id {
        "Sun" => 1.1,
        "Moon" | "Mercury" | "Venus" | "Pluto" | "Mean_Lilith" | "True_Lilith" => 1.0,
        "Mars"
        | "Jupiter"
        | "Saturn"
        | "Uranus"
        | "Neptune"
        | "Chiron"
        | "Mean_North_Lunar_Node"
        | "True_North_Lunar_Node"
        | "Ascendant"
        | "Medium_Coeli" => 0.95,
        _ => 1.0,
    }
}

/// Zodiac-sign abbreviations carrying the default cluster scale, in order
/// (Aries = 0); matches the `<symbol>` ids shipped in every SVG template.
///
/// Port of `draw_modern._ZODIAC_SIGN_IDS` (shared with
/// [`crate::rendering::charts::ZODIAC_SIGN_IDS`], restated here through it).
pub const MODERN_CLUSTER_ZODIAC_IDS: [&str; 12] = crate::rendering::charts::ZODIAC_SIGN_IDS;

/// Scale of a zodiac-sign glyph inside a planet cluster.
///
/// Port of `draw_modern.ZODIAC_INNER_SCALE_MAP` (and its outer twin, which
/// carries the same table): every known abbreviation draws at
/// [`MODERN_ZODIAC_CLUSTER_SCALE`], anything else at `1.0`.
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn modern_zodiac_cluster_scale(sign_abbrev: &str) -> f64 {
    if MODERN_CLUSTER_ZODIAC_IDS.contains(&sign_abbrev) {
        MODERN_ZODIAC_CLUSTER_SCALE
    } else {
        1.0
    }
}

/// Tether geometry of one planet ring at one glyph size.
///
/// Port of the `indicator` field of `draw_modern.ClusterProfile`: `start_y`
/// is the ruler-side anchor, `tick_length` runs inward toward the cluster,
/// `arc_radius` shapes the displaced-planet arc, and `start_tick_length` is
/// the visible dash at the true position (present only where the source dict
/// carries it: the small/large natal and outer rings).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModernIndicatorConfig {
    /// Ruler-side tether anchor (wheel-local y).
    pub start_y: f64,
    /// Tether length running inward toward the cluster.
    pub tick_length: f64,
    /// Radius of the displaced-planet tether arc.
    pub arc_radius: f64,
    /// Visible dash at the true position, when the profile carries one.
    pub start_tick_length: Option<f64>,
}

/// The five element sizes one planet ring draws at one glyph size.
///
/// Port of `draw_modern.ClusterProfile.scale_config`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModernScaleConfig {
    /// Planet-glyph base scale.
    pub planet_scale_base: f64,
    /// Degrees-text font size.
    pub degrees_font_size: f64,
    /// Zodiac-sign glyph base scale.
    pub sign_scale_base: f64,
    /// Minutes-text font size.
    pub minutes_font_size: f64,
    /// Marker font size.
    pub rx_font_size: f64,
}

/// The five row anchors one planet ring draws at one glyph size.
///
/// Port of `draw_modern.ClusterProfile.planet_y_config`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModernRowConfig {
    /// Planet-glyph row anchor.
    pub glyph_y: f64,
    /// Degrees-text row anchor.
    pub degrees_y: f64,
    /// Sign-glyph row anchor.
    pub sign_y: f64,
    /// Minutes-text row anchor.
    pub minutes_y: f64,
    /// Marker row anchor.
    pub rx_y: f64,
}

/// One planet ring's cluster — sizes, row anchors, spacing — at one glyph
/// size.
///
/// Port of `draw_modern.ClusterProfile`. The five sizes and five rows are the
/// same ten numbers the renderer has always read; the profile only gathers
/// them so the wheel can be asked for at more than one size. `indicator` is
/// the tether geometry, or `None` for the medium natal ring, whose call site
/// passes nothing and leaves the indicator line on its own defaults.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClusterProfile {
    /// Planet-glyph base scale.
    pub planet_scale_base: f64,
    /// Degrees-text font size.
    pub degrees_font_size: f64,
    /// Zodiac-sign glyph base scale.
    pub sign_scale_base: f64,
    /// Minutes-text font size.
    pub minutes_font_size: f64,
    /// Marker font size.
    pub rx_font_size: f64,
    /// Planet-glyph row anchor.
    pub glyph_y: f64,
    /// Degrees-text row anchor.
    pub degrees_y: f64,
    /// Sign-glyph row anchor.
    pub sign_y: f64,
    /// Minutes-text row anchor.
    pub minutes_y: f64,
    /// Marker row anchor.
    pub rx_y: f64,
    /// Pair-separation ceiling in degrees.
    pub min_separation: f64,
    /// Tether geometry, or `None` for the natal default.
    pub indicator: Option<ModernIndicatorConfig>,
}

impl ClusterProfile {
    /// The five element sizes, keyed as `_draw_planet_ring` reads them.
    ///
    /// Port of `ClusterProfile.scale_config`.
    pub fn scale_config(self) -> ModernScaleConfig {
        ModernScaleConfig {
            planet_scale_base: self.planet_scale_base,
            degrees_font_size: self.degrees_font_size,
            sign_scale_base: self.sign_scale_base,
            minutes_font_size: self.minutes_font_size,
            rx_font_size: self.rx_font_size,
        }
    }

    /// The five row anchors, keyed as `_draw_planet_ring` reads them.
    ///
    /// Port of `ClusterProfile.planet_y_config`.
    pub fn planet_y_config(self) -> ModernRowConfig {
        ModernRowConfig {
            glyph_y: self.glyph_y,
            degrees_y: self.degrees_y,
            sign_y: self.sign_y,
            minutes_y: self.minutes_y,
            rx_y: self.rx_y,
        }
    }

    /// A copy of the tether geometry, or `None` for the natal default.
    ///
    /// Port of `ClusterProfile.indicator_config`.
    pub fn indicator_config(self) -> Option<ModernIndicatorConfig> {
        self.indicator
    }
}

/// Medium natal cluster: references the module constants, so the default path
/// reads the very floats it read before profiles existed.
///
/// Port of `draw_modern._MEDIUM_NATAL`.
pub const MEDIUM_NATAL_CLUSTER: ClusterProfile = ClusterProfile {
    planet_scale_base: MODERN_PLANET_SCALE_BASE,
    degrees_font_size: MODERN_DEGREES_FONT_SIZE,
    sign_scale_base: MODERN_SIGN_SCALE_BASE,
    minutes_font_size: MODERN_MINUTES_FONT_SIZE,
    rx_font_size: MODERN_RX_FONT_SIZE,
    glyph_y: MODERN_NATAL_PLANET_GLYPH_Y,
    degrees_y: MODERN_NATAL_DEGREES_Y,
    sign_y: MODERN_NATAL_SIGN_Y,
    minutes_y: MODERN_NATAL_MINUTES_Y,
    rx_y: MODERN_NATAL_RX_Y,
    min_separation: MODERN_PLANET_MIN_SEPARATION,
    indicator: None,
};

/// Medium outer dual-ring cluster.
///
/// Port of `draw_modern._MEDIUM_DUAL_OUTER`.
pub const MEDIUM_DUAL_OUTER_CLUSTER: ClusterProfile = ClusterProfile {
    planet_scale_base: MODERN_SYN_PLANET_SCALE,
    degrees_font_size: MODERN_SYN_DEGREES_FONT_SIZE,
    sign_scale_base: MODERN_SYN_SIGN_SCALE,
    minutes_font_size: MODERN_SYN_MINUTES_FONT_SIZE,
    rx_font_size: MODERN_SYN_RX_FONT_SIZE,
    glyph_y: MODERN_SYN_OUTER_PLANET_GLYPH_Y,
    degrees_y: MODERN_SYN_OUTER_DEGREES_Y,
    sign_y: MODERN_SYN_OUTER_SIGN_Y,
    minutes_y: MODERN_SYN_OUTER_MINUTES_Y,
    rx_y: MODERN_SYN_OUTER_RX_Y,
    min_separation: MODERN_SYN_OUTER_MIN_SEPARATION,
    indicator: Some(ModernIndicatorConfig {
        start_y: MODERN_SYN_INDICATOR_OUTER_START_Y,
        tick_length: MODERN_SYN_INDICATOR_OUTER_TICK,
        arc_radius: MODERN_SYN_INDICATOR_OUTER_ARC_R,
        start_tick_length: None,
    }),
};

/// Medium inner dual-ring cluster.
///
/// Port of `draw_modern._MEDIUM_DUAL_INNER`.
pub const MEDIUM_DUAL_INNER_CLUSTER: ClusterProfile = ClusterProfile {
    planet_scale_base: MODERN_SYN_PLANET_SCALE_INNER,
    degrees_font_size: MODERN_SYN_DEGREES_FONT_SIZE_INNER,
    sign_scale_base: MODERN_SYN_SIGN_SCALE,
    minutes_font_size: MODERN_SYN_MINUTES_FONT_SIZE,
    rx_font_size: MODERN_SYN_RX_FONT_SIZE,
    glyph_y: MODERN_SYN_INNER_PLANET_GLYPH_Y,
    degrees_y: MODERN_SYN_INNER_DEGREES_Y,
    sign_y: MODERN_SYN_INNER_SIGN_Y,
    minutes_y: MODERN_SYN_INNER_MINUTES_Y,
    rx_y: MODERN_SYN_INNER_RX_Y,
    min_separation: MODERN_SYN_INNER_MIN_SEPARATION,
    indicator: Some(ModernIndicatorConfig {
        start_y: MODERN_SYN_INDICATOR_INNER_START_Y,
        tick_length: MODERN_SYN_INDICATOR_INNER_TICK,
        arc_radius: MODERN_SYN_INDICATOR_INNER_ARC_R,
        start_tick_length: None,
    }),
};

/// Small natal cluster: the medium cluster at 90% (`k = 0.9` homothety).
///
/// Port of `draw_modern._SMALL_NATAL`.
pub const SMALL_NATAL_CLUSTER: ClusterProfile = ClusterProfile {
    planet_scale_base: 0.163296,
    degrees_font_size: 2.016,
    sign_scale_base: 0.085356,
    minutes_font_size: 1.8648,
    rx_font_size: 1.6128,
    glyph_y: 9.4328,
    degrees_y: 13.0238,
    sign_y: 16.3358,
    minutes_y: 19.9358,
    rx_y: 22.9598,
    min_separation: 6.75,
    indicator: Some(ModernIndicatorConfig {
        start_y: MODERN_HOUSE_LINE_OUTER_Y,
        tick_length: 0.6675,
        arc_radius: 43.752,
        start_tick_length: Some(1.075),
    }),
};

/// Small outer dual-ring cluster.
///
/// Port of `draw_modern._SMALL_DUAL_OUTER`.
pub const SMALL_DUAL_OUTER_CLUSTER: ClusterProfile = ClusterProfile {
    planet_scale_base: 0.1188,
    degrees_font_size: 1.908,
    sign_scale_base: 0.051336,
    minutes_font_size: 1.098,
    rx_font_size: 0.918,
    glyph_y: 7.7768,
    degrees_y: 10.8728,
    sign_y: 13.5188,
    minutes_y: 15.8678,
    rx_y: 17.8208,
    min_separation: 5.0,
    indicator: Some(ModernIndicatorConfig {
        start_y: MODERN_SYN_INDICATOR_OUTER_START_Y,
        tick_length: 0.33,
        arc_radius: 44.022,
        start_tick_length: Some(0.5769),
    }),
};

/// Small inner dual-ring cluster.
///
/// Port of `draw_modern._SMALL_DUAL_INNER`.
pub const SMALL_DUAL_INNER_CLUSTER: ClusterProfile = ClusterProfile {
    planet_scale_base: 0.1188,
    degrees_font_size: 1.908,
    sign_scale_base: 0.051336,
    minutes_font_size: 1.098,
    rx_font_size: 0.918,
    glyph_y: 22.3441,
    degrees_y: 25.4401,
    sign_y: 28.0861,
    minutes_y: 30.4351,
    rx_y: 32.3881,
    min_separation: 8.0,
    indicator: Some(ModernIndicatorConfig {
        start_y: MODERN_SYN_INDICATOR_INNER_START_Y,
        tick_length: MODERN_MIN_INDICATOR_TICK,
        arc_radius: 29.23,
        start_tick_length: None,
    }),
};

/// Large natal cluster: the planet glyph at classic parity (classic single
/// scale `1.0` through the zodiac wrapper and the page scale), degrees and
/// sign on the ×1.248 ramp, minutes and marker kept at the medium size.
///
/// Port of `draw_modern._LARGE_NATAL`.
pub const LARGE_NATAL_CLUSTER: ClusterProfile = ClusterProfile {
    planet_scale_base: 1.0 / (MODERN_ZODIAC_BG_SCALE * MODERN_PAGE_SCALE),
    degrees_font_size: 2.79567,
    sign_scale_base: 0.118367,
    minutes_font_size: MODERN_MINUTES_FONT_SIZE,
    rx_font_size: MODERN_RX_FONT_SIZE,
    glyph_y: 10.0944,
    degrees_y: 14.6234,
    sign_y: 18.5275,
    minutes_y: 22.3769,
    rx_y: 25.3945,
    min_separation: 9.5,
    indicator: Some(ModernIndicatorConfig {
        start_y: MODERN_HOUSE_LINE_OUTER_Y,
        tick_length: 0.5173,
        arc_radius: 43.8918,
        start_tick_length: Some(1.075),
    }),
};

/// Large outer dual-ring cluster: only the glyph chases classic parity
/// (`0.8` dual scale through the wrapper and page); the reading stays at the
/// medium size.
///
/// Port of `draw_modern._LARGE_DUAL_OUTER`.
pub const LARGE_DUAL_OUTER_CLUSTER: ClusterProfile = ClusterProfile {
    planet_scale_base: 0.8 / (MODERN_ZODIAC_BG_SCALE * MODERN_PAGE_SCALE),
    degrees_font_size: MODERN_SYN_DEGREES_FONT_SIZE,
    sign_scale_base: MODERN_SYN_SIGN_SCALE,
    minutes_font_size: MODERN_SYN_MINUTES_FONT_SIZE,
    rx_font_size: MODERN_SYN_RX_FONT_SIZE,
    glyph_y: 8.6069,
    degrees_y: 12.3693,
    sign_y: 15.0567,
    minutes_y: 17.3886,
    rx_y: 19.3356,
    min_separation: 7.5,
    indicator: Some(ModernIndicatorConfig {
        start_y: MODERN_SYN_INDICATOR_OUTER_START_Y,
        tick_length: 0.2513,
        arc_radius: 44.1007,
        start_tick_length: Some(0.4612),
    }),
};

/// Large inner dual-ring cluster.
///
/// Port of `draw_modern._LARGE_DUAL_INNER`.
pub const LARGE_DUAL_INNER_CLUSTER: ClusterProfile = ClusterProfile {
    planet_scale_base: 0.8 / (MODERN_ZODIAC_BG_SCALE * MODERN_PAGE_SCALE),
    degrees_font_size: MODERN_SYN_DEGREES_FONT_SIZE_INNER,
    sign_scale_base: MODERN_SYN_SIGN_SCALE,
    minutes_font_size: MODERN_SYN_MINUTES_FONT_SIZE,
    rx_font_size: MODERN_SYN_RX_FONT_SIZE,
    glyph_y: 23.1085,
    degrees_y: 26.8161,
    sign_y: 29.4358,
    minutes_y: 31.6931,
    rx_y: 33.5804,
    min_separation: 11.5,
    indicator: Some(ModernIndicatorConfig {
        start_y: MODERN_SYN_INDICATOR_INNER_START_Y,
        tick_length: MODERN_MIN_INDICATOR_TICK,
        arc_radius: 29.2808,
        start_tick_length: None,
    }),
};

/// Which planet ring a cluster profile draws.
///
/// Keys of the source `GLYPH_SIZE_PROFILES` inner dicts (`natal`,
/// `dual_outer`, `dual_inner`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModernClusterRing {
    /// Single-wheel natal ring.
    Natal,
    /// Dual-wheel outer ring (second subject).
    DualOuter,
    /// Dual-wheel inner ring (first subject).
    DualInner,
}

impl ModernClusterRing {
    /// Source map key (`"natal"`, `"dual_outer"`, `"dual_inner"`).
    pub fn as_str(self) -> &'static str {
        match self {
            ModernClusterRing::Natal => "natal",
            ModernClusterRing::DualOuter => "dual_outer",
            ModernClusterRing::DualInner => "dual_inner",
        }
    }
}

/// The cluster profile a glyph size draws on a ring.
///
/// Port of the `GLYPH_SIZE_PROFILES[glyph_size][ring]` selection in
/// `draw_modern_horoscope` / `draw_modern_dual_horoscope`. Infallible: sizes
/// and rings are typed, so the source `KeyError` on an unknown key is
/// unspellable (size validation lives in
/// [`GlyphSize::parse`](crate::rendering::charts::GlyphSize::parse)).
///
/// ```rust
/// use kerykeion_core::rendering::charts::GlyphSize;
/// use kerykeion_core::rendering::modern_profiles::{ModernClusterRing, cluster_profile};
///
/// assert_eq!(
///     cluster_profile(GlyphSize::Large, ModernClusterRing::DualInner).min_separation,
///     11.5
/// );
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn cluster_profile(size: GlyphSize, ring: ModernClusterRing) -> &'static ClusterProfile {
    match (size, ring) {
        (GlyphSize::Small, ModernClusterRing::Natal) => &SMALL_NATAL_CLUSTER,
        (GlyphSize::Small, ModernClusterRing::DualOuter) => &SMALL_DUAL_OUTER_CLUSTER,
        (GlyphSize::Small, ModernClusterRing::DualInner) => &SMALL_DUAL_INNER_CLUSTER,
        (GlyphSize::Medium, ModernClusterRing::Natal) => &MEDIUM_NATAL_CLUSTER,
        (GlyphSize::Medium, ModernClusterRing::DualOuter) => &MEDIUM_DUAL_OUTER_CLUSTER,
        (GlyphSize::Medium, ModernClusterRing::DualInner) => &MEDIUM_DUAL_INNER_CLUSTER,
        (GlyphSize::Large, ModernClusterRing::Natal) => &LARGE_NATAL_CLUSTER,
        (GlyphSize::Large, ModernClusterRing::DualOuter) => &LARGE_DUAL_OUTER_CLUSTER,
        (GlyphSize::Large, ModernClusterRing::DualInner) => &LARGE_DUAL_INNER_CLUSTER,
    }
}

/// The degrees line of a planet cluster (e.g. `"23º"`).
///
/// Port of `draw_modern._format_degrees_text`: `int(position)` truncates
/// toward zero, reproduced here with [`f64::trunc`].
///
/// ```rust
/// use kerykeion_core::rendering::modern_profiles::format_modern_degrees_text;
///
/// assert_eq!(format_modern_degrees_text(23.99).unwrap(), "23º");
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn format_modern_degrees_text(
    position: f64,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    Ok(format!("{}º", truncated_integer(position)?))
}

/// The minutes line of a planet cluster (e.g. `"49'"`).
///
/// Port of `draw_modern._format_minutes_text`: the fractional part times 60,
/// truncated toward zero, keeping the source multiply-then-truncate order.
///
/// ```rust
/// use kerykeion_core::rendering::modern_profiles::format_modern_minutes_text;
///
/// assert_eq!(format_modern_minutes_text(23.99).unwrap(), "59'");
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn format_modern_minutes_text(
    position: f64,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    let degrees = truncated_integer(position)?
        .to_f64()
        .filter(|value| value.is_finite())
        .ok_or(crate::rendering::aspect_grids::AspectListError::Overflow(
            "int too large to convert to float",
        ))?;
    Ok(format!(
        "{}'",
        truncated_integer((position - degrees) * 60.0)?
    ))
}

/// Preserve the renderer's truncating integer conversion without saturation.
fn truncated_integer(
    value: f64,
) -> Result<BigInt, crate::rendering::aspect_grids::AspectListError> {
    use crate::rendering::aspect_grids::AspectListError as Error;
    if value.is_nan() {
        return Err(Error::Value("cannot convert float NaN to integer"));
    }
    if value.is_infinite() {
        return Err(Error::Overflow("cannot convert float infinity to integer"));
    }
    BigInt::from_f64(value).ok_or(Error::Value("cannot convert float to integer"))
}

/// Label for a point's marker row, or [`None`] when the row stays empty.
///
/// Port of `draw_modern.motion_marker`: a named station (`SR`/`SD` via
/// [`station_label`]) wins over plain
/// retrograde, but only when `show_motion_state` is set; otherwise a
/// retrograde point keeps [`MODERN_RETROGRADE_LABEL`]. Both the renderer and
/// the separation model call it, so the reserved width can never disagree
/// with the drawn text.
///
/// ```rust
/// use kerykeion_core::foundation::angles::point_from_degree;
/// use kerykeion_core::rendering::modern_profiles::modern_motion_marker;
/// use kerykeion_core::foundation::points::{MotionState, PointType};
///
/// let mut point =
///     point_from_degree(154.0, "Mercury", PointType::AstrologicalPoint).unwrap();
/// point.retrograde = Some(true);
/// point.motion_state = Some(MotionState::StationaryDirect);
/// assert_eq!(modern_motion_marker(&point, true), Some("SD"));
/// assert_eq!(modern_motion_marker(&point, false), Some("RX"));
/// point.motion_state = None;
/// point.retrograde = Some(false);
/// assert_eq!(modern_motion_marker(&point, true), None);
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn modern_motion_marker(point: &ChartPoint, show_motion_state: bool) -> Option<&'static str> {
    if show_motion_state
        && let Some(state) = point.motion_state
        && let Some(station) = station_label(state)
    {
        return Some(station);
    }
    if point.retrograde == Some(true) {
        return Some(MODERN_RETROGRADE_LABEL);
    }
    None
}

/// Ink reach `(half_width, half_height)` of each drawn row of one planet
/// cluster, in wheel units: the planet glyph, the degrees text, the sign
/// glyph, the minutes text, and the marker row when the point carries one.
///
/// Port of `draw_modern._cluster_row_profile`. This is what the content-aware
/// separation works from: a planet at 4º07' reserves the ink of `"4º"` and
/// `"7'"`, not of the widest strings the rows could ever hold, and the marker
/// row exists only when the point actually carries a marker. All values come
/// from the browser-measured tables in [`crate::rendering::glyph_ink_metrics`].
///
/// Both axes matter: clusters stay upright while the wheel turns, so which
/// axis two neighbours pinch on depends on where the pair sits.
///
/// The `scales` argument carries the five element sizes of the ring being
/// drawn (see [`ClusterProfile::scale_config`]); the source spells them as
/// keyword defaults mirroring the natal ring, and dual rings pass their own
/// scales — the same ones they hand to the single-planet renderer. Use
/// [`natal_cluster_row_profile`] for the natal-ring defaults.
///
/// A house cusp keeps its own slug as the glyph id; every other point resolves
/// through [`crate::rendering::charts::resolve_glyph_id`], like the source's
/// `point_slug if point.point_type == "House" else resolve_glyph_id(...)`
/// branch. Unknown glyph ids, signs and strings fall back to the widest table
/// entries, like the source `_FALLBACK_*` arms.
///
/// ```rust
/// use kerykeion_core::foundation::angles::point_from_degree;
/// use kerykeion_core::rendering::modern_profiles::{natal_cluster_row_profile};
/// use kerykeion_core::foundation::points::PointType;
///
/// let point = point_from_degree(154.2, "Sun", PointType::AstrologicalPoint).unwrap();
/// let profile = natal_cluster_row_profile(&point, false).unwrap();
/// assert!(profile.glyph.0 > 0.0);
/// assert!(profile.rx.is_none());
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClusterRowProfile {
    /// Planet-glyph ink reach.
    pub glyph: (f64, f64),
    /// Degrees-text ink reach (e.g. `"23º"`).
    pub degrees: (f64, f64),
    /// Zodiac-sign glyph ink reach.
    pub sign: (f64, f64),
    /// Minutes-text ink reach (e.g. `"49'"`).
    pub minutes: (f64, f64),
    /// Marker-row ink reach (`"RX"`/`"SR"`/`"SD"`), when the point carries one.
    pub rx: Option<(f64, f64)>,
}

/// Ink reach of each cluster row of `point` at the element sizes in `scales`.
///
/// Port of `draw_modern._cluster_row_profile`; see [`ClusterRowProfile`] for
/// the contract.
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn cluster_row_profile(
    point: &ChartPoint,
    scales: ModernScaleConfig,
    show_motion_state: bool,
) -> Result<ClusterRowProfile, crate::rendering::aspect_grids::AspectListError> {
    use crate::rendering::glyph_ink_metrics as ink;

    let glyph = if point.point_type == crate::foundation::points::PointType::House {
        point.name.as_str()
    } else {
        crate::rendering::charts::resolve_glyph_id(&point.name)
    };
    let glyph_scale = scales.planet_scale_base * modern_glyph_size_factor(glyph);
    let (glyph_width, glyph_height) = match (
        ink::glyph_ink_half_width(glyph),
        ink::glyph_ink_half_height(glyph),
    ) {
        (Some(width), Some(height)) => (width, height),
        _ => ink::fallback_glyph_ink(),
    };
    let sign = point.sign.code();
    let sign_scale = scales.sign_scale_base * modern_zodiac_cluster_scale(sign);
    let (sign_width, sign_height) = match (
        ink::sign_ink_half_width(sign),
        ink::sign_ink_half_height(sign),
    ) {
        (Some(width), Some(height)) => (width, height),
        _ => ink::fallback_sign_ink(),
    };
    let degrees = format_modern_degrees_text(point.position)?;
    let minutes = format_modern_minutes_text(point.position)?;
    Ok(ClusterRowProfile {
        glyph: (glyph_width * glyph_scale, glyph_height * glyph_scale),
        degrees: ink::text_ink_reach(&degrees, scales.degrees_font_size),
        sign: (sign_width * sign_scale, sign_height * sign_scale),
        minutes: ink::text_ink_reach(&minutes, scales.minutes_font_size),
        rx: modern_motion_marker(point, show_motion_state)
            .map(|marker| ink::text_ink_reach(marker, scales.rx_font_size)),
    })
}

/// Ink reach of each cluster row of `point` at the natal-ring element sizes.
///
/// Port of the source keyword defaults of `draw_modern._cluster_row_profile`
/// (`PLANET_SCALE_BASE`, `DEGREES_FONT_SIZE`, `SIGN_SCALE_BASE`,
/// `MINUTES_FONT_SIZE`, `RX_FONT_SIZE`); identical to
/// [`MEDIUM_NATAL_CLUSTER::scale_config`](ClusterProfile::scale_config).
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn natal_cluster_row_profile(
    point: &ChartPoint,
    show_motion_state: bool,
) -> Result<ClusterRowProfile, crate::rendering::aspect_grids::AspectListError> {
    cluster_row_profile(
        point,
        MEDIUM_NATAL_CLUSTER.scale_config(),
        show_motion_state,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::points::MotionState;

    #[test]
    fn medium_profiles_reference_base_constants() {
        assert_eq!(
            MEDIUM_NATAL_CLUSTER.planet_scale_base,
            MODERN_PLANET_SCALE_BASE
        );
        assert_eq!(
            MEDIUM_NATAL_CLUSTER.min_separation,
            MODERN_PLANET_MIN_SEPARATION
        );
        assert_eq!(
            MEDIUM_DUAL_INNER_CLUSTER.planet_scale_base,
            MODERN_SYN_PLANET_SCALE_INNER
        );
        assert_eq!(
            MEDIUM_DUAL_INNER_CLUSTER.degrees_font_size,
            MODERN_SYN_DEGREES_FONT_SIZE_INNER
        );
        assert_eq!(
            LARGE_NATAL_CLUSTER.minutes_font_size,
            MODERN_MINUTES_FONT_SIZE
        );
        assert_eq!(LARGE_NATAL_CLUSTER.rx_font_size, MODERN_RX_FONT_SIZE);
    }

    #[test]
    fn lookup_covers_every_size_and_ring() {
        for size in [GlyphSize::Small, GlyphSize::Medium, GlyphSize::Large] {
            for ring in [
                ModernClusterRing::Natal,
                ModernClusterRing::DualOuter,
                ModernClusterRing::DualInner,
            ] {
                let profile = cluster_profile(size, ring);
                assert!(profile.min_separation > 0.0);
                assert!(profile.planet_scale_base > 0.0);
            }
        }
        assert_eq!(ModernClusterRing::Natal.as_str(), "natal");
        assert_eq!(ModernClusterRing::DualOuter.as_str(), "dual_outer");
        assert_eq!(ModernClusterRing::DualInner.as_str(), "dual_inner");
    }

    #[test]
    fn glyph_and_zodiac_fallbacks_match_source_get() {
        assert_eq!(modern_glyph_size_factor("Sun"), 1.1);
        assert_eq!(modern_glyph_size_factor("Saturn"), 0.95);
        assert_eq!(modern_glyph_size_factor("Pluto"), 1.0);
        assert_eq!(modern_glyph_size_factor("Not_a_planet"), 1.0);
        assert_eq!(modern_zodiac_cluster_scale("Ari"), 0.9);
        assert_eq!(modern_zodiac_cluster_scale("Pis"), 0.9);
        assert_eq!(modern_zodiac_cluster_scale("Xyz"), 1.0);
    }

    #[test]
    fn row_text_truncates_toward_zero() {
        assert_eq!(format_modern_degrees_text(23.99).unwrap(), "23º");
        assert_eq!(format_modern_minutes_text(23.99).unwrap(), "59'");
        assert_eq!(format_modern_minutes_text(0.5).unwrap(), "30'");
    }

    #[test]
    fn row_profile_house_cusp_takes_glyph_fallback() {
        use crate::foundation::angles::point_from_degree;
        use crate::foundation::points::PointType;
        use crate::rendering::glyph_ink_metrics::fallback_glyph_ink;

        let mut point = point_from_degree(270.5, "First_House", PointType::House).unwrap();
        point.position = 0.5;
        let profile = natal_cluster_row_profile(&point, false).unwrap();
        let (fallback_w, fallback_h) = fallback_glyph_ink();
        assert_eq!(
            profile.glyph,
            (
                fallback_w * MODERN_PLANET_SCALE_BASE * modern_glyph_size_factor("First_House"),
                fallback_h * MODERN_PLANET_SCALE_BASE * modern_glyph_size_factor("First_House"),
            )
        );
        assert!(profile.rx.is_none());
    }

    #[test]
    fn row_profile_natal_convenience_matches_medium_scales() {
        use crate::foundation::angles::point_from_degree;
        use crate::foundation::points::PointType;

        let point = point_from_degree(124.116, "Sun", PointType::AstrologicalPoint).unwrap();
        let via_convenience = natal_cluster_row_profile(&point, false).unwrap();
        let via_scales =
            cluster_row_profile(&point, MEDIUM_NATAL_CLUSTER.scale_config(), false).unwrap();
        assert_eq!(via_convenience, via_scales);
    }

    #[test]
    fn row_profile_station_marker_reserves_fallback_text() {
        use crate::foundation::angles::point_from_degree;
        use crate::foundation::points::PointType;
        use crate::rendering::glyph_ink_metrics::{fallback_text_ink, text_ink_reach};

        let mut point = point_from_degree(0.0, "Sun", PointType::AstrologicalPoint).unwrap();
        point.retrograde = Some(true);
        point.motion_state = Some(MotionState::StationaryDirect);
        let profile = natal_cluster_row_profile(&point, true).unwrap();
        // "SD" is unmeasured, so the marker row takes the widest-table
        // fallback scaled to the marker size — the same tuple the renderer
        // would draw.
        assert_eq!(profile.rx, Some(text_ink_reach("SD", MODERN_RX_FONT_SIZE)));
        let (fallback_w, _) = fallback_text_ink();
        // Same multiply-then-scale order as `text_ink_reach`: the scale is
        // formed first, then applied (re-associating costs one ulp).
        let scale =
            MODERN_RX_FONT_SIZE / crate::rendering::glyph_ink_metrics::TEXT_INK_REFERENCE_FONT_SIZE;
        assert_eq!(profile.rx.unwrap().0, fallback_w * scale);
    }

    #[test]
    fn motion_marker_prefers_station_over_retrograde() {
        use crate::foundation::angles::point_from_degree;
        use crate::foundation::points::PointType;

        let mut point = point_from_degree(154.0, "Mercury", PointType::AstrologicalPoint).unwrap();
        point.retrograde = Some(true);
        point.motion_state = Some(MotionState::StationaryDirect);
        assert_eq!(modern_motion_marker(&point, true), Some("SD"));
        assert_eq!(modern_motion_marker(&point, false), Some("RX"));
        point.motion_state = Some(MotionState::Average);
        assert_eq!(modern_motion_marker(&point, true), Some("RX"));
        point.retrograde = Some(false);
        assert_eq!(modern_motion_marker(&point, true), None);
    }
}
