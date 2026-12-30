//! Classic and modern SVG chart wheels with drawer entry points.
//!
//! Sources at the pin (`f7608a1` in `g-battaglia/kerykeion`, tag
//! `v6.0.3`): `kerykeion/charts/drawer.py` (`ChartDrawer`,
//! `ChartDimensionsConfig`, `CircleRadiiConfig`, `info_row_clear_width`,
//! `draw_zodiac_circle_slices`, aspect/house/planet setup, template
//! dictionary, `generate_svg_string` and the wheel-only/modern entry
//! points), `kerykeion/charts/draw_modern.py` (`draw_modern_horoscope`,
//! ring radii `R_ASPECT`/`R_HOUSE_*`/`R_PLANET_*`/`R_RULER_*`/`R_CUSP_*`,
//! zodiac-background scale `0.92`, aspect-core scale `0.37`),
//! `kerykeion/charts/draw_planets.py` (`draw_planets`, grouping thresholds
//! `3.4`/`2.5`, dual-chart radii `110`/`130`),
//! `kerykeion/charts/utils.py` (`wheel_x`, `wheel_y`, `degree_difference`,
//! `degree_sum`, `hms_to_decimal_hours`, `draw_zodiac_slice`,
//! `draw_first/second/third/background_circle`, `draw_degree_ring`,
//! `draw_transit_ring`, `draw_houses_cusps_and_text_number`,
//! `draw_house_sectors`, `separate_collapsed_wedges`, `draw_aspect_line`,
//! `escape_svg_text`, `CHART_TEXT_FONT_FAMILY`, `SEPARATING_DASH_ARRAY`),
//! `kerykeion/settings/chart_defaults.py` (`KNOWN_GLYPH_NAMES`,
//! `resolve_glyph_id`) and the packaged resources served by
//! [`crate::rendering::chart_assets`] (`chart.xml`, `wheel_only.xml`,
//! `modern_wheel.xml`, `aspect_grid_only.xml`).
//!
//! A *chart drawer* turns already-computed [`ChartData`] (subjects, aspects,
//! distributions from [`crate::subjects::chart_data`]) into SVG text. Every longitude
//! rendered comes from the data object, allowing offline use with stored or
//! synthetic subjects. An embedding application can supply a display name for
//! the stored sidereal mode through [`ChartDrawer::with_sidereal_name_lookup`].
//!
//! # Wheel, grid and output layout
//!
//! Implemented here: shared wheel geometry, the classic single-wheel natal
//! layers (zodiac slices, structural circles, degree ring, house cusps and
//! numbers, house sectors, planet markers with the exact `3.4°` grouping
//! rule, aspect lines with same-type icon collision), the dual-wheel classic
//! Transit/Synastry layers (transit ring, transit degree steps, fixed-offset
//! dual circles, dual house cusps with inner truncated and outer
//! full-precision rings, inner planets on the `110`/`130` lanes with
//! `×0.8` glyphs plus inner degree indicators, outer secondary points on
//! the `18`/`26` lanes with the tighter indicator spread, dual aspect lines
//! on the `r − 160` ring and the transit aspect grid wired at `(550, 450)`),
//! the modern concentric-rings
//! single- and dual-wheel renderers on their `0 0 100 100` canvases, the
//! `string.Template` substitution step over the embedded templates, and the
//! [`ChartDrawer`] entry point with `generate_svg_string` /
//! `generate_wheel_only_svg_string` / `generate_modern_wheel_string` /
//! `generate_aspect_grid_only_svg_string` for natal charts in both styles,
//! with user-controlled text escaped exactly like the source.
//!
//! Aspect grids: the triangular single-wheel grid
//! renders in the full chart (`_setup_single_chart_aspects` position) and
//! in the grid-only document; the rectangular transit grid and the
//! multi-column transit aspect list live in [`crate::rendering::aspect_grids`] as pure
//! functions over caller-supplied rows, wired into the dual renderers here
//! in both table and list modes (`dual_aspect_section`, including
//! right-panel geometry).
//!
//! Dual and derived charts: Transit, Synastry,
//! Progression and DualReturnChart render the classic full chart over
//! [`ChartData::Dual`],
//! now with the side planet/house grids, the Transit-like lunar-phase
//! disc and the house-comparison grids (single outer-wheel table(s) for
//! Transit-like charts, dual tables for Synastry and DualReturnChart, each with cusp
//! table(s) at the estimator-driven origins). Dual info sections reuse
//! the single-wheel row layout with the second subject's moment/place on
//! the lower rows (DualReturnChart leads with the return moment instead);
//! every label resolves through the drawer [`Translator`]. The modern style renders the flat concentric
//! dual-ring layout (first subject inner, second subject outer, shared
//! cusp/ruler/house rings, smaller aspect core) through
//! [`draw_modern_dual_horoscope`].
//!
//! Single-wheel derived charts: Composite and
//! SingleReturnChart render the classic/modern full chart over
//! [`ChartData::Single`], reusing the natal wheel geometry, the
//! triangular aspect grid and the single-wheel side tables (tenth slice):
//! the main planet/house grids at the overlap-shifted origins with the
//! second-subject lunar-phase disc on Natal/SingleReturnChart (Composite
//! draws none), and the unified Gauquelin table plus the 36-sector wheel
//! ring with its click wedges whenever a point carries a sector. The
//! Composite title reads `"Composite Chart: <first> and <second>"` and its info
//! rows name both parents (abbreviated coordinates, first pair blank-
//! joined, second `" / "`-joined) with the composite zodiac/houses, the
//! first parent's perspective, the fixed `"Composite Chart - Midpoints"`
//! line and the composite sect (`None` on midpoint charts); the
//! SingleReturnChart title and `Type:` row read the return label off
//! [`SingleChartData::single_return_type`](crate::subjects::chart_data::SingleChartData)
//! (neutral `"Return"` when `None`), with full-word coordinates. The
//! return kind travels on [`SingleChartData::single_return_type`](crate::subjects::chart_data::SingleChartData)
//! (set by [`create_single_wheel_return_chart_data`](crate::subjects::chart_data::create_single_wheel_return_chart_data))
//! and the composite parents on [`SingleChartData::composite_info`](crate::subjects::chart_data::SingleChartData)
//! (set by [`create_composite_chart_data`](crate::subjects::chart_data::create_composite_chart_data));
//! hand-built wheels may set both directly, which is what the drawer requires.
//!
//! The Progression renderer inherits the Transit dual-wheel layout through
//! label hooks: the chart title reads `"Progression: <first> —
//! <second>"`, the aspect list `"Progression Aspects"`, the outer wheel,
//! comparison and lunar-phase rows say `"Progression"` /
//! `"Progressed Point"` / `"Progressed Cusp"`, the house numbers stay
//! visible and the outer-ring houses stay drawn (both Transit-only
//! exclusions), and the diurnality row blanks when the second wheel
//! shares the natal instant (solar-arc directions).
//!
//! The DualReturnChart renderer reuses the same dual-wheel stack with
//! return labels: the title reads `"<first> - <ReturnLabel>
//! <year|YYYY-MM>"` (a solar return the year alone, everything else
//! year-month), the aspect list `"Natal-Return Aspects"` (seven
//! columns), the outer grid `"<ReturnLabel> (Outer Wheel)"`, the
//! comparison tables pair the translated `"Natal"` with the generic
//! translated `"Return"` word (the specific return label lives only on
//! the outer header and in the width estimator, like the source), and the
//! info rows lead with the return moment. The return kind travels on
//! [`DualChartData::second_return_type`](crate::subjects::chart_data::DualChartData);
//! like Progression it keeps the outer-ring cusps and the visible outer
//! house ring (both Transit-only exclusions).
//!
//! Collision layout: [`crate::rendering::spreading::spread_around_wheel`] and
//! `house_number_half_extents` drive both house-number rings;
//! [`planet_display_adjustments`] ports the exact two-point/multi-point
//! planet grouping and [`indicator_display_adjustments`] the circular
//! indicator grouping (plus the tighter secondary ring,
//! [`secondary_indicator_display_adjustments`]); [`separate_collapsed_wedges`]
//! keeps collapsed sectors clickable with the source's proportional policy.
//!
//! Output variants: every `generate_*` entry
//! point runs the source post-processing step
//! ([`apply_svg_post_processing`] — optional CSS inlining and native decimal
//! SVG optimization, with quote normalization on the plain/fallback arms) with
//! per-render [`SvgRenderOptions`] (`minify`, `remove_css_variables`,
//! `custom_title`, style/ring/glyph-size overrides); the classic
//! wheel-only document uses the tight [`wheel_only_viewbox`] framing and
//! serves single and dual wheels, the modern dispatch reaches the
//! standalone dual-ring document, and the grid-only document serves the
//! dual rectangular union grid at the `(50, 250)` origin.
//!
//! Explicit gaps, each documented at the item that owns it: the
//! element/quality panel is wired (single wheels and non-transit duals
//! print the translated distributions; only Transit/Progression render
//! blanks via `_clear_element_quality_strings`), file-output lifecycle
//! and the full modern content-aware
//! planet-cluster model (clusters keep the radial-stack simplification).
//! Unsupported inputs fail with [`KerykeionError::UnsupportedCapability`],
//! never with placeholder art.
//!
//! # Units and conventions
//!
//! Classic-wheel pixels follow the source: the wheel centre is
//! `(340, 290)` with nominal radius `240`; wheel math uses absolute
//! ecliptic longitudes in `[0, 360)` rotated so the seventh-house cusp
//! (Descendant) sits at angle zero. The modern wheel lives on a
//! `100 × 100` canvas centred at `(50, 50)` with 0° at the top, rotated
//! `-90°` so the Ascendant sits at 9 o'clock. Floats interpolated into SVG
//! use Python `str(float)` rendering (integral values keep `.0`); see
//! [`svg_num`].

mod layout;
#[cfg(test)]
use layout::comparison_first_column_label;
use layout::describe_chart_parts;
pub use layout::{
    composite_chart_title, cusp_comparison_grid_origins, describe_chart,
    double_chart_aspect_columns, dual_canvas_layout, dual_required_width, dual_return_chart_title,
    dual_viewbox, full_height_column_capacity, house_comparison_extents,
    house_comparison_grid_width, modern_aspect_symbol_degrees, natal_chart_title,
    progression_aspect_list_title, progression_chart_title, render_chart_contents,
    resolve_glyph_id, return_aspect_list_title, right_panel_aspect_params, right_panel_triggered,
    single_canvas_layout, single_cusp_comparison_grid_origin, single_full_wheel_transform,
    single_minimum_width, single_required_width, single_return_chart_title,
    synastry_aspect_list_title, synastry_chart_title, synastry_right_panel_grid_origin,
    transit_aspect_list_title, transit_chart_title, transit_right_panel_grid_origin,
    wheel_growth_scale,
};
pub(crate) use layout::{
    native_grid_box, typed_house_grid_origin, typed_house_label_left, typed_point_grid_right_edge,
};

mod primitives;
pub(crate) use primitives::svg_float;
pub use primitives::{
    NativeSvgResources, RasterIo, SvgMinifyError, SvgOptimizeOptions, SvgOptionValue,
    SvgRasterError, SvgRasterFile, SvgRasterUrl, SvgResourceError, SvgResources,
    apply_svg_post_processing, apply_svg_post_processing_with_notices,
    apply_svg_post_processing_with_resources, convert_decimal_to_degree_string, degree_difference,
    degree_sum, draw_zodiac_slice, element_quality_strings, embed_svg_raster, escape_svg_text,
    fallback_minify_svg, hms_to_decimal_hours, info_row_clear_width,
    offset_components_to_decimal_hours, optimize_svg, optimize_svg_with_options,
    optimize_svg_with_resources, pack_single_bottom_block, substitute_template, svg_num,
    time_components_to_decimal_hours, timedelta_to_decimal_hours, wheel_only_viewbox, wheel_x,
    wheel_y,
};

mod public_helpers;
pub use public_helpers::{
    StructuralCircle, supplied_aspect_line, supplied_circle, supplied_house_cusps,
    supplied_zodiac_slice,
};

mod classic;
pub use classic::{
    ClassicAspectLineLayout, ClassicLayoutDiagnostic, ClassicPointSetting,
    classic_gauquelin_mid_offset, draw_all_aspect_lines, draw_aspect_line, draw_background_circle,
    draw_classic_planets, draw_degree_ring, draw_first_circle, draw_gauquelin_sector_hit_areas,
    draw_gauquelin_sector_hit_areas_with_radii, draw_gauquelin_sectors, draw_house_sectors,
    draw_houses_cusps_and_numbers, draw_second_circle, draw_supplied_planets,
    draw_supplied_planets_with_diagnostics, draw_third_circle, draw_zodiac_circle_slices,
    indicator_display_adjustments, label_separation_degrees, planet_display_adjustments,
    secondary_indicator_display_adjustments, separate_collapsed_wedges, single_point_radius,
    validate_classic_secondary,
};
use classic::{classic_aspect_lines, classic_house_sectors};
pub use wheel::houses::{
    ClassicCuspLayout, ClassicCuspPalette, SectorInput as ClassicHouseSectorInput,
    sectors as supplied_house_sectors,
};
pub use wheel::planets::{
    ExternalConnector, Layout as ClassicPlanetLayout, PointGlyph,
    external_lines as draw_external_natal_lines, point_svg as generate_dual_point_svg,
};

mod dual;
#[cfg(test)]
use dual::parse_metadata_float;
pub use dual::{
    PointPhysicalState, StateNumber, draw_dual_classic_planets, draw_dual_house_sectors_outer,
    draw_dual_houses_cusps_and_numbers, draw_dual_inner_glyphs, draw_dual_inner_indicators,
    draw_dual_secondary_points, draw_modern_zodiac_background_ring, draw_transit_ring,
    draw_transit_ring_degree_steps, is_dual_chart_type, motion_state_name, parse_chart_points,
    parse_indicators, physical_state_attributes, point_state_attributes, station_label,
};

mod modern;
#[cfg(test)]
use modern::modern_wedges_overlap;
pub use modern::{
    ModernAspect, ModernAspectSetting, ModernAspectValue, ModernPointSetting, ModernWheelLayout,
    ModernWheelPalette, ModernWheelSettings, draw_modern_aspect_core, draw_modern_cusp_ring,
    draw_modern_dual_horoscope, draw_modern_dual_parts, draw_modern_gauquelin_cusp_ring,
    draw_modern_gauquelin_house_ring, draw_modern_gauquelin_sectors, draw_modern_horoscope,
    draw_modern_house_sectors, draw_modern_single_parts, modern_gauquelin_sector_mid_angle,
};
#[cfg(test)]
use modern::{draw_modern_house_number_ring, draw_modern_ruler_ring};

mod metadata;
/// Shared checked SVG metadata parser stages.
pub use metadata::rebase_glyph_centers;
use metadata::{chart_point_attr, chart_point_tag_ranges, replace_ranges};

mod annotations;
mod assembly;
mod canvas;
pub mod ephemeris_notes;
pub use canvas::renderer_minimum_width;
mod data_view;
mod files;
pub use files::{write_svg_file, write_svg_file_with_receipt};
mod grids;
mod house_tables;
mod renderer;
mod selection;
mod variants;
pub use renderer::{
    ChartSection, DrawerPresentation, RenderPointSource, RendererError, SvgVariant,
    TemplateRenderer, TemplateValue, renderer_section_fields,
};
mod wheel_documents;

/// Selection over already converted optional point references.
pub mod preparation;

/// Typed filenames and ordered native output stages.
pub mod lifecycle;

/// Typed geometry, canvas choices and existing rendering kernels.
pub mod geometry_state;
/// Wheel geometry and SVG sections.
pub mod wheel;
pub use geometry_state::typed_initial_width as initial_renderer_width;

mod drawer;
pub(crate) use drawer::truncate_first_word;
use drawer::truncate_name_ellipsis;
pub use drawer::{
    default_filename_suffix, default_output_dir, rough_text_width, sanitize_output_basename,
};

#[cfg(test)]
mod tests;
use crate::analysis::aspects::Aspect;
#[cfg(test)]
use crate::analysis::aspects::AspectMovement;
use crate::analysis::house_comparison::HouseComparisonFactory;
use crate::configuration::chart_settings::{
    CelestialPointSetting, ChartAspectSetting as ChartPaletteAspect,
    build_dynamic_fixed_star_settings, build_dynamic_midpoint_settings,
    default_celestial_points_settings, default_chart_aspects_settings, default_chart_colors,
};
#[cfg(test)]
use crate::configuration::settings::HOUSE_WINDING_TOLERANCE_DEGREES;
use crate::configuration::translations::{ChartLanguage, Translator};
use crate::foundation::angles::{normalize_degree, planet_house};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::{ChartPoint, Subject};
use crate::foundation::numbers::round_half_even;
use crate::foundation::points::{AstrologicalPoint, MotionState};
use crate::foundation::utilities::{
    extract_year_from_iso, format_iso_display, inline_css_variables_in_svg,
};
use crate::rendering::aspect_grids::{
    AspectGridLayout, AspectSettings, GRID_ONLY_MARGIN, GridPlanet, TransitAspectListOptions,
    draw_aspect_grid_with_ids, draw_transit_aspect_list_with_settings, grid_only_viewbox,
};
use crate::rendering::chart_assets::{ChartTemplateName, ChartThemeName};
use crate::rendering::info_rows::{
    INFO_ROW_COUNT, InfoOptions, MOON_GLYPH_FOOTPRINT, NATAL_BLOCK_DROP,
};
#[cfg(test)]
use crate::rendering::modern_planet_ring::zodiac_wheel_angle;
use crate::rendering::side_grids::{
    CUSP_COMPARISON_GRID_GAP, CUSP_COMPARISON_GRID_RIGHT_MARGIN, CUSP_COMPARISON_GRID_STRIDE,
    GAUQUELIN_MAX_ROWS, GAUQUELIN_X_NUDGE, HOUSE_COMPARISON_GRID_X_FIRST,
    HOUSE_COMPARISON_GRID_X_SECOND, HOUSE_GRID_Y, MAIN_PLANET_GRID_X, PLANET_GRID_Y,
    SECOND_COLUMN_THRESHOLD, SECONDARY_PLANET_GRID_X, SINGLE_CUSP_COMPARISON_GRID_GAP,
    TRANSIT_HOUSE_COMPARISON_X, decode_grid_point_name, draw_cusp_comparison_grid,
    draw_gauquelin_unified_grid, draw_house_comparison_grid, draw_main_house_grid,
    draw_main_planet_grid, draw_secondary_house_grid, draw_secondary_planet_grid,
    draw_single_cusp_comparison_grid, draw_single_house_comparison_grid, gauquelin_column_width,
    gauquelin_grid_carries_oob_badges, gauquelin_grid_thresholds, main_house_grid_x,
    main_house_grid_x_shifted, planet_grid_column_width, secondary_house_grid_x,
    select_planet_grid_thresholds,
};
use crate::subjects::chart_data::{
    Angularity, ChartData, ChartType, ElementDistribution, QualityDistribution, Stellium,
    distribute_percentages_to_100,
};
use crate::techniques::returns::{ReturnType, return_label_keys};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Canvas and wheel constants
//
// `ChartDimensionsConfig`/`CircleRadiiConfig` spell these as ints upstream;
// the port widens the radii to `f64` because every consumer is float wheel
// geometry (all pinned values are exactly representable). Widths stay `u32`.
// ---------------------------------------------------------------------------

/// Default SVG canvas height in pixels for every chart type.
///
/// Port of `ChartDimensionsConfig.default_height`.
pub const DEFAULT_CHART_HEIGHT: u32 = 550;

/// Default SVG canvas width in pixels for single-wheel charts.
///
/// Port of `ChartDimensionsConfig.natal_width`.
pub const NATAL_CHART_WIDTH: u32 = 870;

/// Default SVG canvas width in pixels for dual-wheel charts with an aspect
/// list (the no-comparison arm of the dual width selection; synastry and
/// dual-return charts widen to [`SYNASTRY_CHART_WIDTH`] /
/// [`ULTRA_WIDE_CHART_WIDTH`]).
///
/// Port of `ChartDimensionsConfig.full_width`.
pub const FULL_CHART_WIDTH: u32 = 1250;

/// Default SVG canvas width for dual-wheel charts with an aspect table.
///
/// Port of `ChartDimensionsConfig.full_width_with_table`.
pub const FULL_CHART_WIDTH_WITH_TABLE: u32 = 1250;

/// Default SVG canvas width for synastry charts with house comparison grids.
///
/// Port of `ChartDimensionsConfig.synastry_width`.
pub const SYNASTRY_CHART_WIDTH: u32 = 1570;

/// Default SVG canvas width for dual-return charts with extended grids.
///
/// Port of `ChartDimensionsConfig.ultra_wide_width`.
pub const ULTRA_WIDE_CHART_WIDTH: u32 = 1320;

/// Nominal classic-wheel radius in pixels (centre to outer edge).
///
/// Port of `CircleRadiiConfig.main_radius`.
pub const MAIN_RADIUS: f64 = 240.0;

/// First-circle offset for the internal/single-wheel layout: no outer planet
/// ring, planets drawn inside the zodiac ring.
///
/// Port of `CircleRadiiConfig.single_wheel_first`.
pub const SINGLE_WHEEL_FIRST_CIRCLE: f64 = 0.0;

/// Second-circle offset (zodiac boundary) for the internal layout.
///
/// Port of `CircleRadiiConfig.single_wheel_second`.
pub const SINGLE_WHEEL_SECOND_CIRCLE: f64 = 36.0;

/// Third-circle offset (inner aspect area) for the internal layout.
///
/// Port of `CircleRadiiConfig.single_wheel_third`.
pub const SINGLE_WHEEL_THIRD_CIRCLE: f64 = 120.0;

/// First-circle offset for the external view (planets outside the zodiac).
///
/// Port of `CircleRadiiConfig.external_view_first`.
pub const EXTERNAL_VIEW_FIRST_CIRCLE: f64 = 56.0;

/// Second-circle offset for the external view.
///
/// Port of `CircleRadiiConfig.external_view_second`.
pub const EXTERNAL_VIEW_SECOND_CIRCLE: f64 = 92.0;

/// Third-circle offset for the external view.
///
/// Port of `CircleRadiiConfig.external_view_third`.
pub const EXTERNAL_VIEW_THIRD_CIRCLE: f64 = 112.0;

/// Classic-wheel centre x in SVG user units.
///
/// Port of `drawer._WHEEL_CENTRE_X`.
pub const WHEEL_CENTRE_X: f64 = 340.0;

/// Classic-wheel centre y in SVG user units.
///
/// Port of `drawer._WHEEL_CENTRE_Y`.
pub const WHEEL_CENTRE_Y: f64 = 290.0;

/// Classic-wheel radius used by the info-row chord geometry.
///
/// Port of `drawer._WHEEL_RADIUS`.
pub const WHEEL_RADIUS: f64 = 240.0;

/// Angular distance below which two planet markers count as one visual
/// group and are spread apart (degrees).
///
/// Port of `draw_planets.PLANET_GROUPING_THRESHOLD`.
pub const PLANET_GROUPING_THRESHOLD: f64 = 3.4;

/// Angular distance below which degree indicators count as overlapping
/// (degrees).
///
/// Port of `draw_planets.INDICATOR_GROUPING_THRESHOLD`.
pub const INDICATOR_GROUPING_THRESHOLD: f64 = 2.5;

/// Narrowest house wedge still drawn, so collapsed cusps keep a clickable
/// arc (degrees).
///
/// Port of `utils.MINIMUM_WEDGE_SPAN_DEGREES`.
pub const MINIMUM_WEDGE_SPAN_DEGREES: f64 = 1.0;

/// Font stack stamped on every chart root so text metrics match the source
/// ink tables on all hosts.
///
/// Port of `utils.CHART_TEXT_FONT_FAMILY`.
pub const CHART_TEXT_FONT_FAMILY: &str = "Arial, Helvetica, Liberation Sans, sans-serif";

/// Grid-line ink for direct aspect-grid renders.
///
/// The drawer itself reads the `paper_0` chart color for its grids (source
/// `chart_colors_settings["paper_0"]`); this constant survives for direct
/// emitter calls and tests that pass an explicit ink.
pub const ASPECT_GRID_STROKE: &str = "#000000";

/// Bottom-left origin of the single-wheel triangular aspect grid in the
/// full chart (`drawer._setup_single_chart_aspects` computes
/// `aspect_x = 510 + self._grid_x_shift`, so multi-column planet/house
/// layouts shift the grid right with them).
pub const SINGLE_ASPECT_GRID_X: i32 = 510;

/// Bottom-left origin ordinate of the single-wheel aspect grid (source
/// `draw_aspect_grid` defaults `x_start = 510`, `y_start = 468`).
pub const SINGLE_ASPECT_GRID_Y: i32 = 468;

/// Canvas width of a dual-wheel chart with the table-mode aspect grid.
///
/// Port of `ChartDimensionsConfig.full_width_with_table` (1250; the list
/// mode shares `full_width`, same value).
pub const DUAL_CHART_WIDTH: u32 = 1250;

/// Bottom-left origin of the dual-wheel rectangular aspect grid in table
/// mode (`GridPositionsConfig.transit_aspect_grid_x`).
pub const TRANSIT_ASPECT_GRID_X: i32 = 550;

/// Bottom-left origin ordinate of the dual-wheel aspect grid in table mode
/// (`GridPositionsConfig.transit_aspect_grid_y`).
pub const TRANSIT_ASPECT_GRID_Y: i32 = 450;

/// Inner-planet lane radius on dual-wheel charts for alternate points.
///
/// Port of `draw_planets.DUAL_CHART_PLANET_RADIUS_A`.
pub const DUAL_CHART_PLANET_RADIUS_A: f64 = 110.0;

/// Inner-planet lane radius on dual-wheel charts for default points.
///
/// Port of `draw_planets.DUAL_CHART_PLANET_RADIUS_B`.
pub const DUAL_CHART_PLANET_RADIUS_B: f64 = 130.0;

/// Planet lane radius on single-wheel classic charts for alternate points
/// (odd positions down the longitude-sorted list).
///
/// Port of the `_determine_point_radius` standard-natal arm: `74` when
/// `is_alternate_position` is set. Consecutive points sit on different
/// lanes so a crowd spreads across two rings instead of one.
pub const SINGLE_WHEEL_PLANET_RADIUS_A: f64 = 74.0;

/// Planet lane radius on single-wheel classic charts for default points
/// (even positions down the longitude-sorted list).
///
/// Port of the `_determine_point_radius` standard-natal arm: `94` when
/// `is_alternate_position` is unset.
pub const SINGLE_WHEEL_PLANET_RADIUS_B: f64 = 94.0;

/// Planet lane radius on single-wheel classic charts in external view.
///
/// Port of the `_determine_point_radius` external-view arm: every point
/// shares the outer ring (`10`) and true/adjusted positions are joined by
/// [`draw_external_natal_lines`].
pub const SINGLE_WHEEL_EXTERNAL_RADIUS: f64 = 10.0;

/// Outer (secondary) point lane radius on dual-wheel charts for alternate
/// points (the `18` branch of `_draw_secondary_points`; the toggle starts
/// unset, so the first point in longitude-sorted order takes the 26 lane
/// and alternation starts from the second point on).
pub const SECONDARY_POINT_RADIUS_A: f64 = 18.0;

/// Outer (secondary) point lane radius on dual-wheel charts for default
/// points (the `26` branch of `_draw_secondary_points`, taken by the first
/// point in longitude-sorted order).
pub const SECONDARY_POINT_RADIUS_B: f64 = 26.0;

/// Radial offset of the inner degree indicators on dual-wheel charts.
///
/// Port of `draw_planets.NATAL_INDICATOR_OFFSET`.
pub const NATAL_INDICATOR_OFFSET: f64 = 72.0;

/// Bottom-left origin of the triangular grid in the grid-only document
/// (`generate_aspect_grid_only_svg_string` passes `x_start = 50`,
/// `y_start = 250`; the dual-wheel grid-only path shares the same origin
/// through `draw_transit_aspect_grid`'s `x_indent = 50` / `y_indent = 250`
/// defaults).
pub const GRID_ONLY_ORIGIN_X: i32 = 50;
/// Bottom-left origin ordinate of the grid-only document.
pub const GRID_ONLY_ORIGIN_Y: i32 = 250;

/// Margin framing the classic wheel in the wheel-only document.
///
/// Port of the `ChartDrawer._wheel_only_viewbox` default (`margin = 25`).
/// See [`wheel_only_viewbox`].
pub const WHEEL_ONLY_MARGIN: i64 = 25;

/// Dash pattern of a separating aspect line on the classic wheel.
///
/// Port of `utils.SEPARATING_DASH_ARRAY`.
pub const SEPARATING_DASH_ARRAY: &str = "5 3.2";

/// Dash pattern of a separating aspect line in the modern aspect core.
///
/// Port of `draw_modern.SEPARATING_DASH_ARRAY_SCALED`, emitted as a
/// `stroke-dasharray` attribute on the core line exactly like the source;
/// the earlier `style`-string adaptation was retired when the modern
/// aspect core was rewritten to the pin.
pub const SEPARATING_DASH_ARRAY_SCALED: &str = "1.5 1";

/// Modern-wheel canvas centre on the `0 0 100 100` viewBox.
///
/// Port of `draw_modern.CENTER`.
pub const MODERN_CENTER: f64 = 50.0;

/// Modern aspect-core radius (ring 5).
///
/// Port of `draw_modern.R_ASPECT`.
pub const MODERN_R_ASPECT: f64 = 19.5;

/// Modern house-number ring inner radius (ring 4).
///
/// Port of `draw_modern.R_HOUSE_INNER`.
pub const MODERN_R_HOUSE_INNER: f64 = 19.5;

/// Modern house-number ring outer radius (ring 4).
///
/// Port of `draw_modern.R_HOUSE_OUTER`.
pub const MODERN_R_HOUSE_OUTER: f64 = 22.0;

/// Modern planet-band inner radius (ring 3).
///
/// Port of `draw_modern.R_PLANET_INNER`.
pub const MODERN_R_PLANET_INNER: f64 = 22.0;

/// Modern planet-band outer radius (ring 3).
///
/// Port of `draw_modern.R_PLANET_OUTER`.
pub const MODERN_R_PLANET_OUTER: f64 = 44.652;

/// Modern graduated-ruler inner radius (ring 2).
///
/// Port of `draw_modern.R_RULER_INNER`.
pub const MODERN_R_RULER_INNER: f64 = 44.652;

/// Modern graduated-ruler outer radius (ring 2).
///
/// Port of `draw_modern.R_RULER_OUTER`.
pub const MODERN_R_RULER_OUTER: f64 = 45.652;

/// Modern cusp/zodiac ring inner radius (ring 1).
///
/// Port of `draw_modern.R_CUSP_INNER`. The ring is `50.0 − 45.652 = 4.348`
/// units deep: the zodiac band it must match visually is 4.0 units deep in
/// the outer frame, and this ring lives inside the 0.92 wrapper, so it needs
/// `4.0 / 0.92 = 4.348` of its own to look the same weight.
pub const MODERN_R_CUSP_INNER: f64 = 45.652;

/// Modern cusp/zodiac ring outer radius (ring 1).
///
/// Port of `draw_modern.R_CUSP_OUTER` (the wheel rim).
pub const MODERN_R_CUSP_OUTER: f64 = 50.0;

/// Cusp-ring reading text size: degrees and minutes at each house cusp.
///
/// Port of `draw_modern.CUSP_FONT_SIZE`.
pub const MODERN_CUSP_FONT_SIZE: f64 = 1.9;

/// How far the degree and minute texts sit either side of the cusp line.
///
/// Port of `draw_modern.CUSP_TEXT_OFFSET_DEGREES`: the offset is what makes
/// a cusp reading a band of ring rather than a point, and therefore what two
/// neighbouring cusps have to clear. At 4.0° the three parts read as one
/// reading, with about half a character of air between the glyph and the
/// digits either side; below 3.5° they start to touch.
pub const MODERN_CUSP_TEXT_OFFSET_DEGREES: f64 = 4.0;

/// Scale of the sign glyph on the cusp line, sized against the text beside
/// it rather than by eye.
///
/// Port of `draw_modern.CUSP_GLYPH_SCALE`: a sign glyph inks 13.45 units of
/// half-height in its native box against the 5.0-per-10-of-font a line of
/// digits inks, so at 0.12 it stood 1.61 times taller than the numbers it
/// sits between (the ordinary case, not the worst — seven of the twelve
/// signs share that height). The glyph stays a little taller than the digits
/// on purpose: matching the inked extents exactly makes the glyph look
/// smaller than them, because part of its ink is a descender the numbers do
/// not have.
pub const MODERN_CUSP_GLYPH_SCALE: f64 = 0.085;

/// How far the ring shrinks once even the staggered lanes run out; below
/// this the text stops being worth reading, so the ring keeps the size and
/// takes the overlap.
///
/// Port of `draw_modern.CUSP_MIN_SCALE`.
pub const MODERN_CUSP_MIN_SCALE: f64 = 0.62;

/// Distance of a cusp reading from the wheel's rim, in the 100-unit frame:
/// the middle of the band, so the reading has the same air above and below.
///
/// Port of `draw_modern.CUSP_LABEL_Y` (`(R_CUSP_OUTER − R_CUSP_INNER) / 2`).
pub const MODERN_CUSP_LABEL_Y: f64 = (MODERN_R_CUSP_OUTER - MODERN_R_CUSP_INNER) / 2.0;

/// Clear air between the ring's edge and a reading.
///
/// Port of `draw_modern.CUSP_RING_MARGIN`.
pub const MODERN_CUSP_RING_MARGIN: f64 = 0.15;

/// Clear air between the two stagger lanes.
///
/// Port of `draw_modern.CUSP_LANE_GUTTER`.
pub const MODERN_CUSP_LANE_GUTTER: f64 = 0.3;

/// Modern zodiac-background ring inner radius (ring 0, optional).
///
/// Port of `draw_modern.R_ZODIAC_BG_INNER`.
pub const MODERN_R_ZODIAC_BG_INNER: f64 = 46.0;

/// Modern zodiac-background ring outer radius (ring 0, optional).
///
/// Port of `draw_modern.R_ZODIAC_BG_OUTER`.
pub const MODERN_R_ZODIAC_BG_OUTER: f64 = 50.0;

/// Scale applied to the modern chart when the zodiac background ring is
/// drawn, so the rings fit inside it.
///
/// Port of `draw_modern.ZODIAC_BG_SCALE` (`46 / 50 = 0.92`).
pub const MODERN_ZODIAC_BG_SCALE: f64 = 0.92;

/// Scale of the modern aspect-core frame.
///
/// Port of `draw_modern.ASPECT_CORE_SCALE`.
pub const MODERN_ASPECT_CORE_SCALE: f64 = 0.37;

/// Width of an aspect chord inside the modern core.
///
/// Port of `draw_modern.ASPECT_LINE_WIDTH`.
pub const MODERN_ASPECT_LINE_WIDTH: f64 = 0.32;

/// Scale of an aspect glyph at an aspect-core chord midpoint.
///
/// Port of `draw_modern.ASPECT_GLYPH_SCALE` (the glyph box is `10 × 10`,
/// hence the pin's `translate(-5 -5)` centring).
pub const MODERN_ASPECT_GLYPH_SCALE: f64 = 0.58;

/// Minimum separation between two rendered icons of the same aspect type
/// in the modern core, in core-local units.
///
/// Port of `draw_modern._draw_aspect_core`'s `icon_collision_threshold`.
pub const MODERN_ASPECT_ICON_COLLISION: f64 = 8.0;

/// Aspect name to chord-midpoint glyph id degrees in the modern core.
///
/// Port of `draw_modern.ASPECT_DEGREE_MAP`: both `"inconjunct"` and
/// `"quincunx"` resolve to `150`. A name missing here renders no icon,
/// exactly like the pin's `""` fallback.
pub const MODERN_ASPECT_DEGREE_MAP: [(&str, i32); 12] = [
    ("conjunction", 0),
    ("opposition", 180),
    ("square", 90),
    ("trine", 120),
    ("sextile", 60),
    ("semi-square", 45),
    ("sesquiquadrate", 135),
    ("inconjunct", 150),
    ("quincunx", 150),
    ("semi-sextile", 30),
    ("quintile", 72),
    ("biquintile", 144),
];

/// Modern house-number font size in viewBox units (ring 4).
///
/// Port of `draw_modern.HOUSE_NUMBER_FONT_SIZE`.
pub const MODERN_HOUSE_NUMBER_FONT_SIZE: f64 = 1.5;

/// Modern house-number text baseline: numbers sit at this y, so their ring
/// radius is `MODERN_CENTER − MODERN_HOUSE_TEXT_Y`.
///
/// Port of `draw_modern._draw_house_ring`'s `text_y` default (`29.25`).
pub const MODERN_HOUSE_TEXT_Y: f64 = 29.25;

/// Modern dual-wheel aspect-core radius: smaller than the single-wheel core
/// to make room for the two planet rings.
///
/// Port of `draw_modern.SYN_R_ASPECT`.
pub const MODERN_SYN_R_ASPECT: f64 = 12.5;

/// Modern dual-wheel house-number ring inner radius (narrower, pushed
/// inward).
///
/// Port of `draw_modern.SYN_R_HOUSE_INNER`.
pub const MODERN_SYN_R_HOUSE_INNER: f64 = 12.5;

/// Modern dual-wheel house-number ring outer radius.
///
/// Port of `draw_modern.SYN_R_HOUSE_OUTER`.
pub const MODERN_SYN_R_HOUSE_OUTER: f64 = 15.5;

/// Modern dual-wheel inner planet ring (first subject) inner radius.
///
/// Port of `draw_modern.SYN_R_INNER_PLANET_INNER`.
pub const MODERN_SYN_R_INNER_PLANET_INNER: f64 = 15.5;

/// Modern dual-wheel inner planet ring (first subject) outer radius.
///
/// Port of `draw_modern.SYN_R_INNER_PLANET_OUTER`.
pub const MODERN_SYN_R_INNER_PLANET_OUTER: f64 = 29.5;

/// Modern dual-wheel outer planet ring (second subject) inner radius: the
/// shared boundary with the inner ring.
///
/// Port of `draw_modern.SYN_R_OUTER_PLANET_INNER`.
pub const MODERN_SYN_R_OUTER_PLANET_INNER: f64 = 29.5;

/// Modern dual-wheel outer planet ring (second subject) outer radius: flush
/// against the ruler, like the single-wheel planet ring.
///
/// Port of `draw_modern.SYN_R_OUTER_PLANET_OUTER` (`= R_RULER_INNER`).
pub const MODERN_SYN_R_OUTER_PLANET_OUTER: f64 = MODERN_R_RULER_INNER;

/// Modern dual-wheel house-number text baseline.
///
/// Port of the `text_y=36.0` argument of the dual
/// `draw_modern._draw_house_ring` call.
pub const MODERN_SYN_HOUSE_TEXT_Y: f64 = 36.0;

/// Zodiac sign short ids in order (Aries = 0), matching the `<symbol>`
/// ids shipped in every SVG template.
///
/// Port of the `type` argument convention of `utils.draw_zodiac_slice`
/// (`"Ari"`, `"Tau"`, ...).
pub const ZODIAC_SIGN_IDS: [&str; 12] = [
    "Ari", "Tau", "Gem", "Can", "Leo", "Vir", "Lib", "Sco", "Sag", "Cap", "Aqu", "Pis",
];

/// Zodiac sign names in order (Aries = 0).
pub const ZODIAC_SIGN_NAMES: [&str; 12] = [
    "Aries",
    "Taurus",
    "Gemini",
    "Cancer",
    "Leo",
    "Virgo",
    "Libra",
    "Scorpio",
    "Sagittarius",
    "Capricorn",
    "Aquarius",
    "Pisces",
];

/// Point names that ship with their own `<symbol id="...">` in the SVG
/// templates. Anything else falls back to the generic `#FixedStar` glyph
/// (catalog stars, future dynamic points), and pair-specific midpoint names
/// share `#Midpoint`.
///
/// Port of `chart_defaults.KNOWN_GLYPH_NAMES`.
pub const KNOWN_GLYPH_NAMES: &[&str] = &[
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
    "Mean_North_Lunar_Node",
    "True_North_Lunar_Node",
    "Mean_South_Lunar_Node",
    "True_South_Lunar_Node",
    "Chiron",
    "Pholus",
    "Mean_Lilith",
    "True_Lilith",
    "Earth",
    "Interpolated_Lilith",
    "Mean_Priapus",
    "True_Priapus",
    "Interpolated_Perigee",
    "White_Moon",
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
    "Midpoint",
    "Pars_Fortunae",
    "Pars_Spiritus",
    "Pars_Amoris",
    "Pars_Fidei",
    "Ascendant",
    "Medium_Coeli",
    "Descendant",
    "Imum_Coeli",
    "Vertex",
    "Anti_Vertex",
    "East_Point",
    "Cupido",
    "Hades",
    "Zeus",
    "Kronos",
    "Apollon",
    "Admetos",
    "Vulkanus",
    "Poseidon",
];

// ---------------------------------------------------------------------------
// Style and size vocabularies
// ---------------------------------------------------------------------------

/// Wheel rendering style.
///
/// Spellings are the source `KerykeionChartStyle` literals; the drawer
/// default is [`ChartStyle::Modern`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ChartStyle {
    /// Traditional circles wheel (`drawer` geometry, pixels).
    Classic,
    /// Concentric-rings wheel (`draw_modern` geometry, `100 × 100` canvas).
    #[default]
    Modern,
}

impl ChartStyle {
    /// Source literal (`"classic"`, `"modern"`).
    pub fn as_str(self) -> &'static str {
        match self {
            ChartStyle::Classic => "classic",
            ChartStyle::Modern => "modern",
        }
    }

    /// Parse a source literal (case-sensitive, like the source).
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::UnknownValue`] with setting `"chart style"`
    /// for any other spelling.
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "classic" => Ok(ChartStyle::Classic),
            "modern" => Ok(ChartStyle::Modern),
            _ => Err(KerykeionError::UnknownValue {
                setting: "chart style",
                value: value.to_owned(),
            }),
        }
    }
}

impl fmt::Display for ChartStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Modern planet-cluster size profile.
///
/// The source stamps non-default sizes on the root as `kr:glyphsize` (both
/// `draw_modern.py` emitters: natal and dual); `"medium"` stays unstamped
/// (its absence *is* the default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum GlyphSize {
    /// Compact clusters.
    Small,
    /// Default clusters (unstamped on the SVG root).
    #[default]
    Medium,
    /// Expanded clusters.
    Large,
}

impl GlyphSize {
    /// Source literal (`"small"`, `"medium"`, `"large"`).
    pub fn as_str(self) -> &'static str {
        match self {
            GlyphSize::Small => "small",
            GlyphSize::Medium => "medium",
            GlyphSize::Large => "large",
        }
    }

    /// Parse a source `KerykeionGlyphSize` literal (case-sensitive).
    ///
    /// The pin spells the refusal `Glyph size {value!r} is not available.
    /// Allowed values: small, medium, large.`; the typed error here is
    /// [`KerykeionError::UnknownValue`] with `setting == "glyph size"`
    /// (rendered `'{value}' is not a valid glyph size!`).
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::UnknownValue`] with setting `"glyph size"`
    /// for any other spelling.
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "small" => Ok(GlyphSize::Small),
            "medium" => Ok(GlyphSize::Medium),
            "large" => Ok(GlyphSize::Large),
            _ => Err(KerykeionError::UnknownValue {
                setting: "glyph size",
                value: value.to_owned(),
            }),
        }
    }
}

impl fmt::Display for GlyphSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Aspect-panel shape for dual-wheel charts.
///
/// Port of the `double_chart_aspect_grid_type` constructor argument
/// (`Literal["list", "table"]`, default `"list"`): `"list"` renders the
/// multi-column [`crate::rendering::aspect_grids::draw_transit_aspect_list`] panel, `"table"` the rectangular
/// [`crate::rendering::aspect_grids::draw_transit_aspect_grid`] matrix. Any other spelling fails construction
/// with the source message (single-quoted `!r` rendering).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum DoubleChartAspectGridType {
    /// Multi-column aspect list (source default).
    #[default]
    List,
    /// Rectangular aspect matrix.
    Table,
}

impl DoubleChartAspectGridType {
    /// Source literal (`"list"`, `"table"`).
    pub fn as_str(self) -> &'static str {
        match self {
            DoubleChartAspectGridType::List => "list",
            DoubleChartAspectGridType::Table => "table",
        }
    }

    /// Parse a source literal (case-sensitive, like the source).
    ///
    /// # Errors
    ///
    /// Returns [`KerykeionError::InvalidConfiguration`] with the source text
    /// (`double_chart_aspect_grid_type '<value>' is not valid. Use 'list' or
    /// 'table'.`) for any other spelling.
    ///
    /// ```rust
    /// use kerykeion_core::rendering::charts::DoubleChartAspectGridType;
    /// assert!(DoubleChartAspectGridType::parse("list").is_ok());
    /// assert!(DoubleChartAspectGridType::parse("TABLE").is_err());
    /// ```
    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "list" => Ok(DoubleChartAspectGridType::List),
            "table" => Ok(DoubleChartAspectGridType::Table),
            _ => Err(KerykeionError::InvalidConfiguration(format!(
                "double_chart_aspect_grid_type '{value}' is not valid. Use 'list' or 'table'."
            ))),
        }
    }
}

impl fmt::Display for DoubleChartAspectGridType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Active-point count above which dual-wheel aspect panels move into a
/// full-height right-side panel instead of the bottom-anchored layout.
///
/// Port of `ChartDrawer._RIGHT_PANEL_POINTS_THRESHOLD`. Default charts stay
/// on the standard layout; only crowded custom charts cross it.
pub const RIGHT_PANEL_POINTS_THRESHOLD: usize = 24;

/// Layout parameters of the right-panel aspect list/grid.
///
/// Port of the dict returned by `ChartDrawer._get_right_panel_aspect_params`:
/// the group origin inside the `Aspect_List` template group plus the column
/// geometry. `y_offset` aligns the list title just under the chart title;
/// `x_offset` parks the panel right of the left content; crowded short
/// charts use the compact 12 px / 85 px spacing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RightPanelAspectParams {
    /// Horizontal origin of the aspect group, in pixels.
    pub x_offset: i64,
    /// Vertical origin of the aspect group, in pixels.
    pub y_offset: i64,
    /// Rows per column (at least 14, more when the height allows).
    pub aspects_per_column: usize,
    /// Vertical stride between rows, in pixels.
    pub line_height: i64,
    /// Horizontal stride between columns, in pixels.
    pub column_width: i64,
}

// ---------------------------------------------------------------------------
// Dual-wheel canvas layout
// ---------------------------------------------------------------------------

/// Vertical white-space above the SVG canvas folded into the dynamic viewBox.
///
/// Port of `ChartDrawer._VERTICAL_PADDING_TOP` (the bottom twin follows).
pub const VERTICAL_PADDING_TOP: i64 = 15;

/// Vertical white-space below the SVG canvas folded into the dynamic viewBox.
///
/// Port of `ChartDrawer._VERTICAL_PADDING_BOTTOM`.
pub const VERTICAL_PADDING_BOTTOM: i64 = 15;

/// Rows per column of the standard dual aspect list.
///
/// Port of `ChartDrawer._ASPECT_LIST_ASPECTS_PER_COLUMN`.
pub const ASPECT_LIST_ASPECTS_PER_COLUMN: usize = 14;

/// Horizontal stride between standard dual aspect-list columns, in pixels.
///
/// Port of `ChartDrawer._ASPECT_LIST_COLUMN_WIDTH`.
pub const ASPECT_LIST_COLUMN_WIDTH: i64 = 105;

/// Active-point count that still fits the default dual canvas height.
///
/// Port of the `base_rows = 14` gate in
/// `ChartDrawer._apply_synastry_height_adjustment`: all dual wheels
/// (Transit as well as Synastry — `_apply_dynamic_height_adjustment` routes
/// every dual wheel through the synastry arm) grow past this count.
pub const DUAL_LAYOUT_BASE_ROWS: usize = 14;

/// Vertical stride of one single-column dual planet-grid row, in pixels.
///
/// Port of `synastry_row_height = 15` in
/// `ChartDrawer._apply_synastry_height_adjustment`.
pub const DUAL_LAYOUT_ROW_HEIGHT: f64 = 15.0;

/// Extra vertical padding per point row for the house-comparison tables that
/// grow alongside the dual planet grids, in pixels.
///
/// Port of `comparison_padding_per_row = 4`.
pub const DUAL_LAYOUT_COMPARISON_PADDING_PER_ROW: f64 = 4.0;

/// Breathing room appended after the farthest drawn group when the canvas
/// auto-sizes, in pixels.
///
/// Port of the `padding = 20` default in `ChartDrawer.__init__` (consumed by
/// `_estimate_required_width_full` and `_minimum_width_for_chart_type`).
pub const DUAL_CANVAS_PADDING: i64 = 20;

/// Per-row height of the single-wheel planet/house grids, in pixels.
///
/// Port of `ChartDrawer._ROW_HEIGHT`. Dual layout math reads it only through
/// the `row_height_ratio` that scales the top shift onto the taller dual
/// rows.
pub const SINGLE_GRID_ROW_HEIGHT: f64 = 8.0;

/// Pixels of top shift per extra active point, in pixels.
///
/// Port of `ChartDrawer._TOP_SHIFT_FACTOR`.
pub const TOP_SHIFT_FACTOR: i64 = 2;

/// Cap on the top-shift drift, in pixels.
///
/// Port of `ChartDrawer._MAX_TOP_SHIFT`.
pub const MAX_TOP_SHIFT: i64 = 80;

/// Canvas height from which a single wheel may grow, in pixels.
///
/// Port of `ChartDrawer._WHEEL_GROWTH_MIN_HEIGHT`: below 800 the canvas is
/// the ordinary one and there is nothing to spend, so the scale stays 1.0.
pub const WHEEL_GROWTH_MIN_HEIGHT: f64 = 800.0;

/// Canvas height from which a single wheel takes the tall growth scale.
///
/// Port of `ChartDrawer._WHEEL_GROWTH_TALL_HEIGHT`. The single-wheel height
/// formula caps at 806 (52 points), so the factory path only ever reaches
/// [`WHEEL_GROWTH_SCALE`]; the tall arm is pinned by direct-height probes.
pub const WHEEL_GROWTH_TALL_HEIGHT: f64 = 1000.0;

/// Wheel growth scale on tall single-wheel canvases.
///
/// Port of `ChartDrawer._WHEEL_GROWTH_SCALE` (1.15 below
/// [`WHEEL_GROWTH_TALL_HEIGHT`]).
pub const WHEEL_GROWTH_SCALE: f64 = 1.15;

/// Wheel growth scale on very tall single-wheel canvases.
///
/// Port of `ChartDrawer._WHEEL_GROWTH_SCALE_TALL` (1.45 at or above
/// [`WHEEL_GROWTH_TALL_HEIGHT`]).
pub const WHEEL_GROWTH_SCALE_TALL: f64 = 1.45;

/// Active-point count that still fits the default single canvas height.
///
/// Port of the `active_points_count <= 20` gate in
/// `ChartDrawer._apply_dynamic_height_adjustment` (single arm): up to 20
/// points the height stays at [`DEFAULT_CHART_HEIGHT`] with default
/// offsets.
pub const SINGLE_LAYOUT_BASE_POINTS: usize = 20;

/// Vertical group offsets of a dual chart canvas, in SVG user units.
///
/// Port of `drawer.VerticalOffsetsConfig` (defaults `wheel 50`, `grid 0`,
/// `aspect_grid 50`, `aspect_list 50`, `title 0`, `elements 0`, `qualities 0`,
/// `lunar_phase 518`, `bottom_left 0`). The template consumes them as the
/// `*_translate_y` group origins plus the wheel transform; see
/// [`dual_canvas_layout`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerticalOffsets {
    /// Vertical origin of the wheel group.
    pub wheel: f64,
    /// Vertical origin of the planet/house data grids.
    pub grid: f64,
    /// Vertical origin of the aspect grid (table mode).
    pub aspect_grid: f64,
    /// Vertical origin of the aspect list (list mode).
    pub aspect_list: f64,
    /// Vertical origin of the chart title.
    pub title: f64,
    /// Vertical origin of the element percentages.
    pub elements: f64,
    /// Vertical origin of the quality percentages.
    pub qualities: f64,
    /// Vertical origin of the lunar-phase disc.
    pub lunar_phase: f64,
    /// Vertical origin of the bottom-left info block.
    pub bottom_left: f64,
}

impl Default for VerticalOffsets {
    fn default() -> Self {
        VerticalOffsets {
            wheel: 50.0,
            grid: 0.0,
            aspect_grid: 50.0,
            aspect_list: 50.0,
            title: 0.0,
            elements: 0.0,
            qualities: 0.0,
            lunar_phase: 518.0,
            bottom_left: 0.0,
        }
    }
}

impl VerticalOffsets {
    /// Move the wheel and bottom-anchored groups down by `delta` SVG pixels.
    pub fn shift_bottom_anchored_elements(&mut self, delta: f64) {
        self.wheel += delta;
        self.aspect_grid += delta;
        self.aspect_list += delta;
        self.lunar_phase += delta;
        self.bottom_left += delta;
    }

    /// Move the data grid by `shift` pixels and the top text by half as much.
    pub fn shift_top_elements(&mut self, shift: f64) {
        self.grid += shift;
        let half = shift / 2.0;
        self.title += half;
        self.elements += half;
        self.qualities += half;
    }
}

/// Canvas height plus group offsets of a dual-wheel chart.
///
/// Result of [`dual_canvas_layout`]: the grown height (never below
/// [`DEFAULT_CHART_HEIGHT`]) and the shifted [`VerticalOffsets`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DualCanvasLayout {
    /// Canvas height in pixels.
    pub height: f64,
    /// Shifted group origins.
    pub offsets: VerticalOffsets,
}

/// Canvas height plus group offsets of a single-wheel chart.
///
/// Result of [`single_canvas_layout`]: the grown height (never below
/// [`DEFAULT_CHART_HEIGHT`]) and the shifted [`VerticalOffsets`]. The
/// source computes the same `VerticalOffsetsConfig` values; the struct
/// is shared with the dual layout because the template consumes both
/// through the same `*_translate_y` keys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SingleCanvasLayout {
    /// Canvas height in pixels.
    pub height: f64,
    /// Shifted group origins.
    pub offsets: VerticalOffsets,
}

/// Inputs of the dual auto-size width estimate.
///
/// Bundles the canvas state [`dual_required_width`] reads so the estimate
/// stays a seven-argument-clippy-clean pure function of one value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DualWidthInputs {
    /// Dual chart kind (Synastry adds the secondary houses grid).
    pub chart_type: ChartType,
    /// Aspect-panel shape.
    pub mode: DoubleChartAspectGridType,
    /// [`right_panel_triggered`] decision for the configured panel mode.
    pub right_panel: bool,
    /// Aspect-grid row count (union of both subjects).
    pub union_rows: usize,
    /// Dual aspect total (sizes the list columns).
    pub aspect_count: usize,
    /// Grown canvas height (sizes the standard list columns).
    pub canvas_height: f64,
    /// [`right_panel_aspect_params`] result for the grown canvas.
    pub panel: RightPanelAspectParams,
    /// Wheel radius (the dual wheel never grows; [`MAIN_RADIUS`]).
    pub main_radius: f64,
}

// ---------------------------------------------------------------------------
// Drawer options
// ---------------------------------------------------------------------------

/// Rendering options for [`ChartDrawer`], mirroring the `ChartDrawer`
/// constructor arguments (theme, style, dual aspect-panel shape, the natal
/// external view, the per-render ring/glyph overrides and every `show_*`
/// display flag, plus title, sizing, language and settings tables).
///
/// Source defaults: theme `"classic"`, style `"modern"`, no external view,
/// opaque background, degree indicators and aspect icons shown, dual aspect
/// panels as `"list"`, no out-of-bounds badges, separating-aspect dashes
/// off, house-position comparison shown, cusp-position comparison hidden.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartDrawerOptions {
    /// CSS theme, or `None` for an unstyled chart (the source
    /// `set_up_theme(None)` arm: an empty `$color_style_tag` substitution,
    /// so the document carries no theme sheet and takes its colours from
    /// the host).
    pub theme: Option<ChartThemeName>,
    /// Wheel style.
    pub style: ChartStyle,
    /// Aspect-panel shape for dual-wheel charts (source default `"list"`).
    pub double_chart_aspect_grid_type: DoubleChartAspectGridType,
    /// Natal-only external view: planets outside the zodiac ring
    /// (classic style only; warned and ignored for modern).
    pub external_view: bool,
    /// Transparent background instead of the theme paper color.
    pub transparent_background: bool,
    /// Show degree position indicators (classic style only).
    pub show_degree_indicators: bool,
    /// Show aspect glyphs at line midpoints (classic style only).
    pub show_aspect_icons: bool,
    /// Show station marks (`SR`/`SD`) at a stopping point's glyph foot
    /// instead of the retrograde ℞ (classic style only).
    pub show_motion_state: bool,
    /// Dash the aspect lines that are separating, leaving applying aspects
    /// solid (source default `false`).
    ///
    /// Port of `ChartDrawer(show_aspect_movement)`: the classic wheel and
    /// the modern aspect core both dash separating lines on request; the
    /// movement itself is always present in the `kr:aspectmovement`
    /// metadata.
    pub show_aspect_movement: bool,
    /// Show the colored zodiac background ring (modern style only).
    pub show_zodiac_background_ring: bool,
    /// Modern planet-cluster size profile (source `glyph_size="medium"`).
    ///
    /// The typed field is valid by construction: the pin's constructor-time
    /// `_validate_glyph_size` refusal has no fallible path here — free-text
    /// spellings go through [`GlyphSize::parse`], which reports
    /// [`KerykeionError::UnknownValue`] instead of the source
    /// `KerykeionException` text.
    pub glyph_size: GlyphSize,
    /// Draw the out-of-bounds badge past the retrograde glyph in the
    /// dual-wheel side tables (source default `false`).
    pub show_out_of_bounds: bool,
    /// Draw the house-position comparison grid(s) on dual-wheel charts
    /// (source default `true`).
    pub show_house_position_comparison: bool,
    /// Draw the cusp-position comparison grid(s) on dual-wheel charts
    /// (source default `false`).
    pub show_cusp_position_comparison: bool,
    /// Print the chart's diurnality line in the bottom-left info panel
    /// (source default `true`).
    pub show_diurnality: bool,
    /// Print the synastry relationship-score rows (source default
    /// `false`).
    pub show_relationship_score: bool,
    /// Mark a polar-substituted house system on the info rows (source
    /// default `false`).
    pub show_polar_fallback_note: bool,
    /// Include omitted and approximate point notes, default `false`.
    pub show_ephemeris_notes: bool,
    /// Overrides for the optional footer labels. Use [`Self::capture_ephemeris_note_labels`].
    pub ephemeris_note_labels: std::collections::BTreeMap<String, String>,
    /// Append the ayanamsa offset to the sidereal zodiac line (source
    /// default `false`).
    pub show_ayanamsa_value: bool,
    /// Override the auto-generated chart title.
    pub custom_title: Option<String>,
    /// Grow the canvas to fit the content (source default `true`).
    ///
    /// Port of `ChartDrawer(auto_size)`: with it off the width freezes at
    /// the initial 870 and the grid shift stays 0, while the height still
    /// grows and the wheel never takes the growth scale.
    pub auto_size: bool,
    /// Safety padding appended to the auto-sized width (source default 20).
    ///
    /// Port of `ChartDrawer(padding)`.
    pub padding: i64,
    /// Chart label language (source default `"EN"`).
    ///
    /// Port of `ChartDrawer(chart_language)`: every auto-generated title,
    /// description, info-row and grid label reads the selected pack
    /// through [`Translator`], falling back to English and then
    /// the call-site default exactly like `ChartDrawer._translate`.
    pub chart_language: ChartLanguage,
    /// Complete caller-defined language code, outside the shipped enum.
    ///
    /// With a code, construction validates `language_pack` through
    /// [`Translator::with_custom_language`]. New codes require a complete
    /// schema-valid pack; shipped codes retain partial-pack merging. The
    /// typed `chart_language` is only the fallback table for a new code,
    /// not a replacement identity. `None` keeps shipped-language selection.
    pub custom_language_code: Option<String>,
    /// Caller label overrides merged over the selected language pack
    /// (source default `None`).
    ///
    /// Port of `ChartDrawer(language_pack)`: the single-language partial
    /// block (`{"domification": "...", "celestial_points": {"Sun": "..."}}`),
    /// flattened and validated by [`Translator::with_pack`]. A pack that
    /// fails validation rejects [`ChartDrawer::new`] with
    /// [`KerykeionError::InvalidConfiguration`], where the source raises a
    /// pydantic `ValidationError` out of `_load_language_settings`.
    pub language_pack: Option<serde_json::Value>,
    /// Custom chart paint table (source default [`default_chart_colors`]).
    ///
    /// Port of `ChartDrawer(colors_settings)`: logical paint names
    /// (`paper_0`, `zodiac_icon_3`, …) to theme `var(--…)` references. A
    /// caller-reduced map falls back to the default table per key
    /// (documented adaptation: the source would raise `KeyError` at render).
    pub colors_settings: HashMap<String, String>,
    /// Custom celestial-point display settings (source default
    /// [`default_celestial_points_settings`]).
    ///
    /// Port of `ChartDrawer(celestial_points_settings)`: per-point template
    /// slot, glyph ink, element weight and grid label. The drawer clones the
    /// map and extends it with synthetic fixed-star entries for catalog
    /// stars on the subjects (source `_configure_active_celestial_points`).
    pub celestial_points_settings: Vec<CelestialPointSetting>,
    /// Custom aspect ink settings (source default
    /// [`default_chart_aspects_settings`]).
    ///
    /// Port of `ChartDrawer(aspects_settings)`: per-degree line/glyph ink.
    /// A caller-reduced list falls back to the default table per degree
    /// (documented adaptation, same as [`ChartDrawerOptions::colors_settings`]).
    pub aspects_settings: Vec<ChartPaletteAspect>,
}

impl ChartDrawerOptions {
    /// Capture optional `ephemeris_omitted_points` and
    /// `ephemeris_approximate_positions` labels before a binding validates the
    /// remaining language settings. The caller retains its original mapping.
    ///
    /// # Errors
    /// A recognized label must be a string, even when notes are disabled.
    pub fn capture_ephemeris_note_labels(
        pack: Option<&serde_json::Value>,
    ) -> Result<std::collections::BTreeMap<String, String>> {
        ephemeris_notes::overrides(pack)
    }
}

impl Default for ChartDrawerOptions {
    fn default() -> Self {
        ChartDrawerOptions {
            theme: Some(ChartThemeName::Classic),
            style: ChartStyle::Modern,
            double_chart_aspect_grid_type: DoubleChartAspectGridType::List,
            external_view: false,
            transparent_background: false,
            show_degree_indicators: true,
            show_aspect_icons: true,
            show_motion_state: false,
            show_aspect_movement: false,
            show_zodiac_background_ring: true,
            glyph_size: GlyphSize::Medium,
            show_out_of_bounds: false,
            show_house_position_comparison: true,
            show_cusp_position_comparison: false,
            show_diurnality: true,
            show_relationship_score: false,
            show_polar_fallback_note: false,
            show_ephemeris_notes: false,
            ephemeris_note_labels: Default::default(),
            show_ayanamsa_value: false,
            custom_title: None,
            auto_size: true,
            padding: 20,
            chart_language: ChartLanguage::En,
            custom_language_code: None,
            language_pack: None,
            colors_settings: default_chart_colors(),
            celestial_points_settings: default_celestial_points_settings(),
            aspects_settings: default_chart_aspects_settings(),
        }
    }
}

/// First info-row baseline of the template grid.
pub const INFO_ROW_FIRST_Y: f64 = 452.0;

/// Baseline step between adjacent info rows.
pub const INFO_ROW_STEP: f64 = 14.0;

/// Legacy last-row baseline the non-natal panels measure their drift from.
pub const INFO_ROW_LEGACY_LAST_Y: f64 = 508.0;

/// Template height of the natal moon glyph the disc follows.
pub const NATAL_MOON_GLYPH_Y: f64 = 438.0;

/// Template keys of the element/quality panel, in source emission order.
///
/// Port of the nine `template_dict[…_string]` assignments in
/// `ChartDrawer._create_template_dictionary` (plus the matching blanks in
/// `_clear_element_quality_strings`): four element rows under the
/// `elements` header, four quality rows under `qualities`.
pub const ELEMENT_QUALITY_KEYS: [&str; 9] = [
    "elements_string",
    "fire_string",
    "earth_string",
    "air_string",
    "water_string",
    "qualities_string",
    "cardinal_string",
    "fixed_string",
    "mutable_string",
];
///
/// Port of `utils._HOUSE_NUMBER_FONT_SIZE`.
pub const HOUSE_NUMBER_FONT_SIZE: f64 = 14.0;

/// Air wanted between two classic house numbers, halved into each label's
/// own half-extent so a pair gets the whole of it.
///
/// Port of `utils._HOUSE_NUMBER_GUTTER`. Zero is deliberate: when four cusps
/// share three degrees the numbers have nowhere honest to go, and the source
/// keeps them against each other rather than marching them out of the houses
/// they name.
pub(crate) const HOUSE_NUMBER_GUTTER: f64 = 0.0;

/// Cap height of a digit as a fraction of the font size.
///
/// Figures in the fonts these charts pin have no descender, so this is their
/// whole inked height. Port of `utils._DIGIT_CAP_HEIGHT_RATIO`.
pub(crate) const DIGIT_CAP_HEIGHT_RATIO: f64 = 0.716;

// ---------------------------------------------------------------------------
// Classic transit and synastry geometry
// ---------------------------------------------------------------------------

/// Display settings row for one dual-wheel point.
///
/// Mirrors the `available_planets_setting` entries the source `draw_planets`
/// dual path reads: only `name` (lane/sort identity and glyph fallback),
/// `color` (glyph, tick and label ink) and the optional `glyph_id` override
/// (dynamic catalog stars share the generic `FixedStar` symbol) are
/// consumed. The drawer builds these from its [`ChartDrawerOptions::celestial_points_settings`]
/// table (plus synthetic fixed-star entries).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DualPointSetting {
    /// Point name (`"Sun"`, `"First_House"`, ...).
    pub name: String,
    /// Glyph, tick and label ink.
    pub color: String,
    /// Explicit SVG symbol id, or `None` to resolve through
    /// [`resolve_glyph_id`].
    #[serde(default)]
    pub glyph_id: Option<String>,
}

impl DualPointSetting {
    /// Build a row with the given ink and no glyph override.
    pub fn new(name: &str, color: &str) -> Self {
        DualPointSetting {
            name: name.to_owned(),
            color: color.to_owned(),
            glyph_id: None,
        }
    }
}

/// One rendered celestial point, as the SVG describes it.
///
/// Port of `svg_metadata.ChartPointTag` (frozen dataclass): the owning ring
/// (`"0"` for a single chart or the dual inner ring, `"1"` for the dual
/// outer ring), the wheel angle the point is drawn at after decluttering,
/// and the optional physical-state run the emitters splice in (see
/// [`point_state_attributes`]). `angularities` holds every angle the point
/// stands on, closest first, as `(angle, degrees)` pairs; it is empty when
/// the point stands on none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartPointTag {
    /// Point identity, echoing the renderer's `kr:slug`.
    pub slug: String,
    /// Owning ring: `"0"` (single chart / dual inner) or `"1"` (dual outer).
    pub horoscope: String,
    /// Wheel angle the point is drawn at, after decluttering.
    pub display_angle: f64,
    /// Zodiac sign code, when the tag carries one.
    pub sign: Option<String>,
    /// Position within the sign in degrees, when the tag carries one.
    pub sign_position: Option<f64>,
    /// Whether the tag carries `kr:retrograde="true"`.
    pub retrograde: bool,
    /// Motion state (`kr:motionstate`), when the tag carries one.
    pub motion_state: Option<String>,
    /// Daily motion (`kr:speed`), when the tag carries one.
    pub speed: Option<f64>,
    /// Declination in degrees (`kr:declination`), when the tag carries one.
    pub declination: Option<f64>,
    /// Whether the tag carries `kr:oob="true"` (out of bounds).
    pub out_of_bounds: bool,
    /// Every angle the point stands on, closest first, as
    /// `(angle, degrees)` pairs; empty when it stands on none — near the
    /// poles it can stand on two, like the source field comment records.
    pub angularities: Vec<(String, f64)>,
    /// House whose stellium the point belongs to (`kr:stellium`).
    pub stellium: Option<String>,
    /// Fixed stars: catalogue brightness (`kr:magnitude`).
    pub magnitude: Option<f64>,
    /// Discovery stars: the point that surfaced this one (`kr:nearpoint`).
    pub near_point: Option<String>,
    /// Discovery stars: arc to that point in degrees (`kr:orb`).
    pub orb: Option<f64>,
}

/// One tether line, anchored at its point's true wheel angle.
///
/// Port of `svg_metadata.IndicatorTag` (frozen dataclass).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndicatorTag {
    /// Point identity, echoing the renderer's `kr:slug`.
    pub slug: String,
    /// Owning ring: `"0"` (single chart / dual inner) or `"1"` (dual outer).
    pub horoscope: String,
    /// Wheel angle the point truly stands at (before decluttering).
    pub true_angle: f64,
}

// ---------------------------------------------------------------------------
// ChartDrawer
// ---------------------------------------------------------------------------

/// Per-render output options for the [`ChartDrawer`] string entry points.
///
/// Port of the keyword arguments on the source `generate_*_svg_string`
/// methods (`minify`, `remove_css_variables`, `custom_title`, `style`,
/// `show_zodiac_background_ring`, `glyph_size` — each defaulting to the
/// constructor value when omitted). `None` keeps the drawer default;
/// `Some` overrides it for that render only. `custom_title` is honored by
/// the full-chart render only — the source wheel-only/grid-only methods
/// take no title parameter, so it is ignored there.
///
/// ```rust
/// use kerykeion_core::rendering::charts::SvgRenderOptions;
/// let opts = SvgRenderOptions { minify: true, ..Default::default() };
/// assert!(opts.minify && !opts.remove_css_variables);
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SvgRenderOptions {
    /// Optimize SVG paths, styles, groups and lengths with the default five
    /// significant decimal digits. Malformed or unsupported SVG falls back
    /// to [`fallback_minify_svg`] after a warning.
    pub minify: bool,
    /// Inline theme `var(--kerykeion-…)` definitions into the document.
    pub remove_css_variables: bool,
    /// Override the auto-generated full-chart title for this render.
    pub custom_title: Option<String>,
    /// Wheel style for this render (`None` keeps the drawer default).
    pub style: Option<ChartStyle>,
    /// Colored zodiac background ring for this render, modern style only
    /// (`None` keeps the drawer default).
    pub show_zodiac_background_ring: Option<bool>,
    /// Modern planet-cluster size for this render (`None` keeps the
    /// drawer default).
    pub glyph_size: Option<GlyphSize>,
}

/// Rendered SVG output: the document text plus the template it was built
/// from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedChart {
    /// Full SVG document text.
    pub svg: String,
    /// Template the document was substituted into.
    pub template: ChartTemplateName,
    /// Wheel style that drew the wheel content.
    pub style: ChartStyle,
}

#[derive(Clone, Copy)]
struct SiderealNameService<'a>(&'a crate::rendering::info_rows::SiderealNameLookup<'a>);

impl std::fmt::Debug for SiderealNameService<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SiderealNameService")
    }
}

/// SVG chart renderer for already-computed chart data.
///
/// Takes a [`ChartData`] from the chart-data factory and renders single
/// wheels (Natal, Composite, SingleReturnChart) in classic or modern
/// style, plus dual Transit/Synastry/Progression/DualReturnChart wheels
/// in the classic or modern style, through the embedded templates.
/// [`ChartDrawer::with_stored_options`] borrows the same admitted chart fields
/// when supplied percentage metadata requires lossless integer storage.
///
/// ```rust
/// use kerykeion_core::rendering::charts::{ChartDrawer, ChartDrawerOptions, ChartStyle};
/// use kerykeion_core::subjects::chart_data::{ChartType, SingleChartData};
/// # use kerykeion_core::foundation::models::Subject;
/// # fn subject() -> Subject { todo!() }
/// # fn data(s: Subject) -> SingleChartData { todo!() }
/// ```
#[derive(Debug)]
pub struct ChartDrawer<'a> {
    data: data_view::ChartSource<'a>,
    /// Explicit display channels supplied by the public drawer at a render boundary.
    display_points: Option<DisplayPoints<'a>>,
    ephemeris_note_subjects: Option<&'a [crate::foundation::models::SubjectRef<'a>]>,
    /// Enabled application layout output service, borrowed for this render.
    layout_diagnostics: Option<classic::LayoutDiagnosticSink<'a>>,
    sidereal_name_service: Option<SiderealNameService<'a>>,
    options: ChartDrawerOptions,
    /// Per-point display settings: the caller's
    /// [`ChartDrawerOptions::celestial_points_settings`] clone extended with
    /// synthetic fixed-star entries for catalog stars carried on the
    /// subjects (source `planets_settings` after
    /// `_configure_active_celestial_points`).
    planets_settings: Vec<CelestialPointSetting>,
    /// Active setting names in display-table order, followed by the dynamic
    /// fixed-star and midpoint channels. Each subject keeps only populated rows.
    active_setting_names: Vec<String>,
    /// Selected language plus caller overrides, resolving every chart
    /// label through [`Translator::translate`] (source `ChartDrawer._translate`
    /// over `_load_language_settings`).
    translator: Translator,
    /// Percentage labels checked during construction against immutable chart data.
    /// Reused by full-chart assembly; Transit/Progression keep blank panels.
    element_quality_rows: [(&'static str, String); 9],
    /// Classic-only options already reported by
    /// [`ChartDrawer::warn_classic_only_options`], so a reused drawer
    /// warns once per option rather than once per render (source
    /// `_warned_classic_only`).
    warned_classic_only: RefCell<HashSet<&'static str>>,
}

/// Typed point channels, separate from current subject metadata and house fields.
#[derive(Debug, Clone, Copy)]
struct DisplayPoints<'a> {
    first: &'a [ChartPoint],
    second: &'a [ChartPoint],
}

/// Classic wheel fragments shared by the full-chart and wheel-only paths.
struct ClassicWheelParts {
    make_zodiac: String,
    background_circle: String,
    first_circle: String,
    second_circle: String,
    third_circle: String,
    degree_ring: String,
    make_houses: String,
    make_house_sectors: String,
    /// Thirty-six transparent click sectors, empty when no drawn point has a sector.
    make_gauquelin_sectors: String,
    make_planets: String,
    make_aspects: String,
}
