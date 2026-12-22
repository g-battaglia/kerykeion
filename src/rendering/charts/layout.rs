//! Internal charts layout implementation.

mod vertical;

mod horizontal;

mod width_checked;

mod side_tables;

use crate::rendering::aspect_grids::AspectListError as Error;

use super::{
    ChartType, DoubleChartAspectGridType, DualCanvasLayout, DualWidthInputs, KNOWN_GLYPH_NAMES,
    MODERN_ASPECT_DEGREE_MAP, NATAL_CHART_WIDTH, RIGHT_PANEL_POINTS_THRESHOLD, ReturnType,
    RightPanelAspectParams, SingleCanvasLayout, Subject, Translator, VERTICAL_PADDING_BOTTOM,
    VERTICAL_PADDING_TOP, WHEEL_GROWTH_MIN_HEIGHT, WHEEL_GROWTH_SCALE, WHEEL_GROWTH_SCALE_TALL,
    WHEEL_GROWTH_TALL_HEIGHT, extract_year_from_iso, format_iso_display, return_label_keys,
    truncate_first_word, truncate_name_ellipsis,
};

/// Borrowed typed point-table edge over the shared option/max policy, pixels.
/// Fixed native badge/font primitives perform no integral conversion.
pub(crate) fn typed_point_grid_right_edge(points: &[&super::ChartPoint], show: bool) -> f64 {
    side_tables::point_right(points, show)
}

/// Typed localized cusp-caption left extent over shared max/subtraction, pixels.
/// Current native text measurement stays infallible and models remain borrowed.
pub(crate) fn typed_house_label_left(label: &str) -> f64 {
    side_tables::label_left(label)
}

/// Checked typed origin forwarding for main/secondary house tables, SVG pixels.
/// Exact shifts and selected ceil/max conversions retain their capacity errors;
/// the shared policy is also consumed by current live drawer helpers.
pub(crate) fn typed_house_grid_origin(
    main: bool,
    points: &[&super::ChartPoint],
    show: bool,
    shift: i64,
    label: &str,
) -> Result<i64, Error> {
    side_tables::origin(main, points, show, shift, label)
}

/// Chord-midpoint glyph id degrees for an aspect name, or `None` when the
/// name is unknown (declination parallels, unconfigured names).
///
/// Port of `draw_modern.ASPECT_DEGREE_MAP.get(aspect_name, "")`.
pub fn modern_aspect_symbol_degrees(aspect_name: &str) -> Option<i32> {
    MODERN_ASPECT_DEGREE_MAP
        .iter()
        .find(|(name, _)| *name == aspect_name)
        .map(|(_, degree)| *degree)
}

/// Resolve the SVG `<symbol>` id for a point name.
///
/// Pair-specific midpoint names (`"Sun_Moon_Midpoint"`) share the generic
/// `"Midpoint"` glyph; known names resolve to themselves; anything else
/// (catalog fixed stars, future dynamic points) falls back to
/// `"FixedStar"`, whose unified symbol ships in every template.
///
/// Port of `chart_defaults.resolve_glyph_id`.
///
/// The pin's non-string arm (`str(name)`) has no Rust spelling: the typed
/// `&str` parameter makes non-string input unrepresentable, so every call
/// site passes a point name directly.
///
/// ```rust
/// use kerykeion_core::rendering::charts::resolve_glyph_id;
/// assert_eq!(resolve_glyph_id("Sun"), "Sun");
/// assert_eq!(resolve_glyph_id("Sun_Moon_Midpoint"), "Midpoint");
/// assert_eq!(resolve_glyph_id("Sirius"), "FixedStar");
/// ```
pub fn resolve_glyph_id(name: &str) -> &str {
    if name == "Midpoint" || name.ends_with("_Midpoint") {
        return "Midpoint";
    }
    if KNOWN_GLYPH_NAMES.contains(&name) {
        // Return the canonical table spelling (identical to `name` here).
        return KNOWN_GLYPH_NAMES
            .iter()
            .find(|&&n| n == name)
            .copied()
            .unwrap_or(name);
    }
    "FixedStar"
}

/// Whether the given dual point counts select the right-panel layout.
///
/// Pure predicate behind the drawer's `is_dual_right_panel_mode` check:
/// `"table"` decides on the union row count, `"list"` on the taller of the
/// two per-subject columns; both compare strictly above
/// [`RIGHT_PANEL_POINTS_THRESHOLD`]. Split out so the 24/25 boundary is
/// unit-coverable without a 25-point subject.
///
/// ```rust
/// use kerykeion_core::rendering::charts::{DoubleChartAspectGridType, right_panel_triggered};
/// assert!(!right_panel_triggered(DoubleChartAspectGridType::List, 24, 24, 24));
/// assert!(right_panel_triggered(DoubleChartAspectGridType::List, 24, 25, 25));
/// assert!(right_panel_triggered(DoubleChartAspectGridType::Table, 1, 1, 25));
/// ```
pub fn right_panel_triggered(
    mode: DoubleChartAspectGridType,
    first: usize,
    second: usize,
    union_rows: usize,
) -> bool {
    let count = if mode == DoubleChartAspectGridType::Table {
        union_rows
    } else {
        first.max(second)
    };
    count > RIGHT_PANEL_POINTS_THRESHOLD
}

/// Compute right-panel aspect geometry for explicit layout inputs.
///
/// Port of `ChartDrawer._get_right_panel_aspect_params`. `chart_height` is
/// the canvas height, `aspect_list_y`/`title_y` are the template-group
/// vertical offsets of the aspect list and the chart title, and `left_edge`
/// is the estimated right edge of everything left of the panel (see
/// [`ChartDrawer::dual_left_content_right_edge`](crate::rendering::charts::ChartDrawer::dual_left_content_right_edge)). Python `int()` truncates
/// toward zero on these non-negative values, matching the `as i64` casts.
///
/// ```rust
/// use kerykeion_core::rendering::charts::right_panel_aspect_params;
/// let params = right_panel_aspect_params(550.0, 50.0, 0.0, 990.0);
/// assert_eq!((params.x_offset, params.y_offset), (970, -17));
/// assert_eq!((params.line_height, params.column_width), (12, 85));
/// assert_eq!(params.aspects_per_column, 41);
/// ```
pub fn right_panel_aspect_params(
    chart_height: f64,
    aspect_list_y: f64,
    title_y: f64,
    left_edge: f64,
) -> RightPanelAspectParams {
    horizontal::panel(chart_height, aspect_list_y, title_y, left_edge)
}

/// Compute the dynamic canvas height and group offsets of a dual-wheel chart.
///
/// Port of `ChartDrawer._apply_dynamic_height_adjustment` (dual arm, i.e.
/// `_apply_synastry_height_adjustment`, which serves every dual wheel
/// through `is_dual_wheel` — Transit, Progression, Synastry and
/// DualReturnChart) followed by `_adjust_height_for_extended_aspect_columns`.
///
/// `active_points` is the taller of the two per-subject columns
/// (`_count_active_planets` takes the max), `aspect_count` the dual aspect
/// total, `right_panel` the [`right_panel_triggered`] decision for the
/// configured panel mode, and `main_radius` the wheel radius (the dual wheel
/// never grows, so this is [`MAIN_RADIUS`](crate::rendering::charts::MAIN_RADIUS); kept explicit so the diameter
/// math stays reviewable).
///
/// Layout rules, in source order:
///
/// - Title starts at `-10`; both grids and title drift down with the extra
///   rows (`extra = max(active − 14, 0)`, capped shifts, 36 px minimum
///   title-to-grid gap).
/// - Right-panel mode overlaps wheel and grids vertically: the wheel parks
///   with its bottom on the grid content bottom, the height fits the taller
///   of the two, and the aspect list keeps its default origin (it renders
///   full-height from the top, so it is never pushed down).
/// - Standard mode stacks the wheel below the grids and pushes every
///   bottom-anchored group (wheel, aspect grid, aspect list, lunar phase,
///   bottom-left block) down by the full growth.
/// - List mode outside right-panel mode additionally grows the canvas while
///   aspect columns past the 11th would clip (14 rows each, 273 px group
///   origin, 40 px bottom margin, 18 px title clearance).
///
/// ```rust
/// use kerykeion_core::rendering::charts::{DoubleChartAspectGridType, dual_canvas_layout};
/// // Default-size subjects keep the nominal canvas and origins.
/// let layout = dual_canvas_layout(8, 3, DoubleChartAspectGridType::List, false, 240.0);
/// assert_eq!(layout.height, 550.0);
/// assert_eq!((layout.offsets.grid, layout.offsets.title), (48.0, 2.0));
/// assert_eq!((layout.offsets.wheel, layout.offsets.aspect_list), (50.0, 50.0));
/// ```
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn dual_canvas_layout(
    active_points: usize,
    aspect_count: usize,
    mode: DoubleChartAspectGridType,
    right_panel: bool,
    main_radius: f64,
) -> DualCanvasLayout {
    vertical::dual(active_points, aspect_count, mode, right_panel, main_radius)
}

/// Compute the dynamic canvas height and group offsets of a single-wheel chart.
///
/// Port of the single-wheel arm of
/// `ChartDrawer._apply_dynamic_height_adjustment` (Natal, Composite and
/// SingleReturnChart): up to [`SINGLE_LAYOUT_BASE_POINTS`](super::SINGLE_LAYOUT_BASE_POINTS) points the
/// canvas keeps [`DEFAULT_CHART_HEIGHT`](super::DEFAULT_CHART_HEIGHT) with default offsets; beyond
/// that the triangular aspect grid (14 px boxes growing upward from
/// y = 468) and the planet/house rows (8 px each) push the height to
/// `550 + max(8 · extra, 14 · n − 468 − 50 − 15)`, the top block drifts
/// by `min(2 · extra, 80)` (halved for the title/element/quality rows)
/// and every bottom-anchored group rides the full delta. Single wheels
/// never take the right-panel branch, so the aspect list always rides
/// down too.
///
/// ```rust
/// use kerykeion_core::rendering::charts::single_canvas_layout;
/// let layout = single_canvas_layout(21);
/// assert_eq!(layout.height, 558.0);
/// assert_eq!((layout.offsets.wheel, layout.offsets.grid, layout.offsets.title), (58.0, 2.0, 1.0));
/// ```
pub fn single_canvas_layout(active_points: usize) -> SingleCanvasLayout {
    vertical::single(active_points)
}

/// How much larger than nominal a wheel draws.
///
/// Port of `ChartDrawer._wheel_growth_scale`: 1.0 unless the canvas was
/// auto-sized, is a single wheel and reaches [`WHEEL_GROWTH_MIN_HEIGHT`]
/// (then [`WHEEL_GROWTH_SCALE`], or [`WHEEL_GROWTH_SCALE_TALL`] at or
/// above [`WHEEL_GROWTH_TALL_HEIGHT`]). A scale of 1.0 is never written
/// into the transform, so every ordinary chart stays byte for byte what
/// it was.
///
/// ```rust
/// use kerykeion_core::rendering::charts::wheel_growth_scale;
/// assert_eq!(wheel_growth_scale(true, false, 806.0), 1.15);
/// assert_eq!(wheel_growth_scale(false, false, 900.0), 1.0);
/// assert_eq!(wheel_growth_scale(true, true, 1500.0), 1.0);
/// ```
pub fn wheel_growth_scale(auto_size: bool, is_dual_wheel: bool, height: f64) -> f64 {
    vertical::infallible(super::wheel::template::growth_by(
        || 1.0,
        || Ok::<_, std::convert::Infallible>(auto_size),
        || Ok(is_dual_wheel),
        |tall| {
            Ok(height
                < if tall {
                    WHEEL_GROWTH_TALL_HEIGHT
                } else {
                    WHEEL_GROWTH_MIN_HEIGHT
                })
        },
        |tall| {
            Ok(if tall {
                WHEEL_GROWTH_SCALE_TALL
            } else {
                WHEEL_GROWTH_SCALE
            })
        },
    ))
}

/// Minimal canvas width containing every drawn group of a single-wheel chart.
///
/// Port of the single-wheel arm of
/// `ChartDrawer._estimate_required_width_full`: the wheel footprint
/// (`100 + 2r`), the main planet/houses grids at the shifted origins —
/// or the unified Gauquelin grid (`645 + shift + column`) when
/// `gauquelin_column_width` is `Some` — and the triangular aspect grid
/// at `560 + shift + 14 · max(rows, 1)`, plus the single `padding`.
///
/// # Errors
///
/// Returns conversion errors for NaN/infinite selected widths, or overflow when
/// arithmetic or the final signed i64 pixel count exceeds native capacity.
///
/// ```rust
/// use kerykeion_core::rendering::charts::{MAIN_RADIUS, single_required_width};
/// assert_eq!(single_required_width(14, 0, MAIN_RADIUS, None, 20).unwrap(), 890);
/// ```
pub fn single_required_width(
    aspect_rows: usize,
    grid_shift: i64,
    main_radius: f64,
    gauquelin_column_width: Option<i64>,
    padding: i64,
) -> Result<i64, Error> {
    horizontal::single(
        aspect_rows,
        grid_shift,
        main_radius,
        gauquelin_column_width,
        padding,
    )
}

/// Baseline width protecting a single wheel from compression.
///
/// Port of `BaseChartRenderer.get_minimum_width` as inherited by the
/// Natal, Composite and SingleReturnChart renderers:
/// `max(int(wheel_right), natal_width)`. Python `int()` truncates toward
/// zero on these non-negative values, matching `as`.
///
/// ```rust
/// use kerykeion_core::rendering::charts::{MAIN_RADIUS, single_minimum_width};
/// assert_eq!(single_minimum_width(100.0 + 2.0 * MAIN_RADIUS + 20.0), 870);
/// ```
pub fn single_minimum_width(wheel_right: f64) -> i64 {
    typed_minimum_width(wheel_right, i64::from(NATAL_CHART_WIDTH))
}

/// `Full_Wheel` group transform of a single-wheel chart.
///
/// Port of the template-dictionary block feeding `$full_wheel_transform`:
/// the wheel bottom sits at `wheel_offset + 2r` and the rounded
/// `translate(100, ty)` carries the growth scale only when it differs
/// from 1.0 (`round()`, not the float, so ordinary charts keep the
/// `translate(100,50)` spelling). The `scale({s})` interpolation matches
/// Python `:g` on the only values this port ever passes (1.15, 1.45).
///
/// Returns `(scale, translate_y, transform)`; callers feed `scale` into
/// the glyph-centre rebase (classic) or composed with the modern ring
/// scale (modern `scale * wheel_scale`, like the source).
///
/// ```rust
/// use kerykeion_core::rendering::charts::{MAIN_RADIUS, single_full_wheel_transform};
/// assert_eq!(single_full_wheel_transform(306.0, MAIN_RADIUS, 1.15).2, "translate(100,234) scale(1.15)");
/// ```
pub fn single_full_wheel_transform(
    wheel_offset: f64,
    main_radius: f64,
    scale: f64,
) -> (f64, i64, String) {
    let wheel_bottom = wheel_offset + 2.0 * main_radius;
    #[allow(clippy::cast_possible_truncation)]
    let translate_y = (wheel_bottom - 2.0 * main_radius * scale).round() as i64;
    let transform = if scale == 1.0 {
        format!("translate(100,{translate_y})")
    } else {
        format!("translate(100,{translate_y}) scale({scale})")
    };
    (scale, translate_y, transform)
}

/// Row capacity of a full-height dual aspect-list column.
///
/// Port of `ChartDrawer._calculate_full_height_column_capacity`: 14 rows by
/// default; taller canvases fit more, capped by the title clearance above
/// the 273 px group origin (`None` height keeps the default).
///
/// ```rust
/// use kerykeion_core::rendering::charts::full_height_column_capacity;
/// assert_eq!(full_height_column_capacity(None), 14);
/// assert_eq!(full_height_column_capacity(Some(550.0)), 16);
/// ```
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn full_height_column_capacity(chart_height: Option<f64>) -> usize {
    horizontal::full_capacity(chart_height)
}

/// Columns needed by the standard dual aspect list for `total_aspects`.
///
/// Port of `ChartDrawer._calculate_double_chart_aspect_columns`: the first
/// 10 columns keep the legacy 14-row layout, further columns use the
/// full-height capacity. Zero aspects need zero columns (callers floor the
/// width math at one).
///
/// ```rust
/// use kerykeion_core::rendering::charts::double_chart_aspect_columns;
/// assert_eq!(double_chart_aspect_columns(0, 550.0), 0);
/// assert_eq!(double_chart_aspect_columns(28, 550.0), 2);
/// ```
pub fn double_chart_aspect_columns(total_aspects: usize, chart_height: f64) -> usize {
    horizontal::columns(total_aspects, chart_height)
}

/// Right-panel table origin for a Transit chart.
///
/// Port of the `TransitChartRenderer.setup_aspects` table arm: the grid parks
/// at the panel `x_offset`, and its bottom (`y_indent`, header row) sits one
/// `grid_size + 30` below the panel origin, where `grid_size = 14 × rows`
/// over `max(union_rows, 1)`.
///
/// ```rust
/// use kerykeion_core::rendering::charts::transit_right_panel_grid_origin;
/// assert_eq!(transit_right_panel_grid_origin(970, -17, 3), (970, 55));
/// ```
#[allow(clippy::cast_possible_truncation)]
pub fn transit_right_panel_grid_origin(
    x_offset: i64,
    y_offset: i64,
    union_rows: usize,
) -> (i32, i32) {
    let rows = union_rows.max(1) as i64;
    let grid_size = 14 * rows;
    let grid_y = (y_offset + grid_size + 30) as i32;
    (x_offset as i32, grid_y)
}

/// Right-panel table origin for a Synastry chart.
///
/// Port of the `SynastryChartRenderer.setup_aspects` table arm: like
/// [`transit_right_panel_grid_origin`] in x, but the grid top aligns near
/// the chart title (`title_y + 20`) instead of hanging off the panel
/// origin, so it additionally reads the template-group origins.
///
/// ```rust
/// use kerykeion_core::rendering::charts::synastry_right_panel_grid_origin;
/// assert_eq!(synastry_right_panel_grid_origin(970, 50.0, 2.0, 3), (970, 28));
/// ```
#[allow(clippy::cast_possible_truncation)]
pub fn synastry_right_panel_grid_origin(
    x_offset: i64,
    aspect_list_y: f64,
    title_y: f64,
    union_rows: usize,
) -> (i32, i32) {
    let rows = union_rows.max(1) as i64;
    let grid_total_h = (rows + 1) * 14;
    let target_top = title_y + 20.0;
    let grid_y = (target_top - aspect_list_y + grid_total_h as f64) as i32;
    (x_offset as i32, grid_y)
}

/// Minimal canvas width containing every drawn dual group, in pixels.
///
/// Port of the dual remainder of `ChartDrawer._estimate_required_width_full`
/// (comparison-grid extents join through the drawer's borrowed
/// [`ChartDrawer::dual_left_content_right_edge`](crate::rendering::charts::ChartDrawer::dual_left_content_right_edge)):
/// wheel footprint, main and
/// secondary planet/houses grids (the secondary houses grid only on
/// Synastry and DualReturnChart — dual `_grid_x_shift` is always 0), plus
/// the aspect panel — standard list (`565 + columns × 105`), standard table
/// (`550 + 14 × (rows + 1)`), right-panel list
/// (`50 + x_offset + columns × column_width`), right-panel table
/// (`50 + x_offset + 14 × (rows + 1)`) — with the `+ 20` safety padding.
///
/// `panel` is the [`right_panel_aspect_params`] result for the grown canvas
/// (only read in right-panel mode); `canvas_height` sizes the standard list
/// columns via [`double_chart_aspect_columns`].
///
/// The source's gauquelin arm (`645 + shift + column width` replacing both
/// main extents) is deliberately not a parameter: on dual wheels it can
/// never win the max. The unified table peaks at `645 + 246 = 891` (with
/// out-of-bounds badges) while the secondary planet grid always
/// contributes `910 + 80 = 990`, and the standard main extents peak at
/// `750 + 120 = 870` — proven equal on Transit/Synastry stubs with and
/// without sectors (`1010` / `1155` both ways; the drawn grids stay
/// standard regardless — see `ChartDrawer::dual_side_grids`).
///
/// # Errors
///
/// Returns conversion errors for NaN/infinite selected widths, or overflow when
/// arithmetic or the final signed i64 pixel count exceeds native capacity.
///
/// ```rust
/// use kerykeion_core::rendering::charts::{DoubleChartAspectGridType, DualWidthInputs, dual_required_width, right_panel_aspect_params};
/// use kerykeion_core::subjects::chart_data::ChartType;
/// let panel = right_panel_aspect_params(550.0, 50.0, 0.0, 990.0);
/// assert_eq!(
///     dual_required_width(DualWidthInputs {
///         chart_type: ChartType::Transit,
///         mode: DoubleChartAspectGridType::List,
///         right_panel: false,
///         union_rows: 8,
///         aspect_count: 3,
///         canvas_height: 550.0,
///         panel,
///         main_radius: 240.0,
///     }).unwrap(),
///     1010,
/// );
/// ```
#[allow(clippy::cast_possible_truncation)]
pub fn dual_required_width(inputs: DualWidthInputs) -> Result<i64, Error> {
    horizontal::dual(inputs, super::DUAL_CANVAS_PADDING)
}

/// Sizes a drawer's dual panels with its own horizontal padding in SVG units.
///
/// # Errors
///
/// Returns a layout error if an extent or the padded width cannot be represented.
pub(super) fn dual_width_with_padding(inputs: DualWidthInputs, padding: i64) -> Result<i64, Error> {
    horizontal::dual(inputs, padding)
}

/// Estimated width of one house-comparison grid in the current locale.
///
/// Port of `ChartDrawer._estimate_house_comparison_grid_width`: the name
/// column (`15 + widest display name`), the value columns (`90`, plus
/// `140` with the radix column, each plus the widest of `"12"` / `"-"` /
/// `"0"`), the historic header offsets (`0` / `77`, plus `132` with the
/// radix column) and the 14 px title all bid for the width, floored by
/// `minimum_width` (source default `250.0`). All ink uses the rough
/// [`rough_text_width`](crate::rendering::charts::rough_text_width) estimator (10 px body, 14 px title), and the
/// `int()` coercion truncates.
///
/// `display_names` are the printed point labels in the current locale
/// (see [`ChartDrawer::dual_active_point_display_names`](crate::rendering::charts::ChartDrawer));
/// the drawer method of the same name feeds its own chart's names.
/// `title` is the printed 14 px table title in the current locale (source
/// `self._translate("house_position_comparison", ...)`); it is only read
/// when `include_title` holds.
///
/// # Errors
///
/// Returns conversion errors for a selected NaN/infinite estimate or overflow
/// when the integral pixel width exceeds native signed capacity.
///
/// ```rust
/// use kerykeion_core::rendering::charts::house_comparison_grid_width;
/// use kerykeion_core::configuration::translations::Translator;
/// let labels = Translator::default();
/// let title = labels.translate("house_position_comparison", "House Position Comparison");
/// let labels = [String::from("Transit Point"), String::from("House Position")];
/// // The 25-char title at 14 px outbids every other candidate
/// // (`25 * (14 * 0.7)` is `244.999…` in binary floating point, and the
/// // `int()` coercion truncates — exactly like the source).
/// assert_eq!(
///     house_comparison_grid_width(&labels, false, true, 170.0, &["Sun".to_owned()], &title).unwrap(),
///     244,
/// );
/// ```
pub fn house_comparison_grid_width(
    column_labels: &[String],
    include_radix_column: bool,
    include_title: bool,
    minimum_width: f64,
    display_names: &[String],
    title: &str,
) -> Result<i64, Error> {
    horizontal::house_grid(
        column_labels,
        include_radix_column,
        include_title,
        minimum_width,
        display_names,
        title,
    )
}

/// X origins of the two dual cusp-comparison grids from their house-grid
/// widths.
///
/// Port of the arithmetic half of
/// `ChartDrawer._cusp_comparison_grid_origins`: past the wider house grid
/// plus [`CUSP_COMPARISON_GRID_GAP`](super::CUSP_COMPARISON_GRID_GAP), the second one stride
/// ([`CUSP_COMPARISON_GRID_STRIDE`](super::CUSP_COMPARISON_GRID_STRIDE)) further.
///
/// # Errors
///
/// Returns conversion errors for a selected NaN/infinite edge or overflow
/// when either integral pixel origin exceeds native signed capacity.
///
/// ```rust
/// use kerykeion_core::rendering::charts::cusp_comparison_grid_origins;
/// assert_eq!(cusp_comparison_grid_origins(250.0, 250.0).unwrap(), (1590, 1750));
/// ```
pub fn cusp_comparison_grid_origins(
    first_grid_width: f64,
    second_grid_width: f64,
) -> Result<(i64, i64), Error> {
    horizontal::cusp_origins(first_grid_width, second_grid_width)
}

/// X origin of the single cusp-comparison grid from its house-grid width.
///
/// Port of the arithmetic half of
/// `ChartDrawer._single_cusp_comparison_grid_origin`: past the single
/// house grid plus [`SINGLE_CUSP_COMPARISON_GRID_GAP`](super::SINGLE_CUSP_COMPARISON_GRID_GAP).
///
/// # Errors
///
/// Returns conversion errors for a NaN/infinite edge or overflow when the
/// integral pixel origin exceeds native signed capacity.
///
/// ```rust
/// use kerykeion_core::rendering::charts::single_cusp_comparison_grid_origin;
/// assert_eq!(single_cusp_comparison_grid_origin(250.0).unwrap(), 1270);
/// ```
pub fn single_cusp_comparison_grid_origin(grid_width: f64) -> Result<i64, Error> {
    horizontal::single_cusp_origin(grid_width)
}

/// First-column label of the single house-comparison grid from the
/// renderer's point/cusp labels.
///
/// Port of `max(filter(None, [point, cusp]), key=len, default="")` at the
/// `_estimate_required_width_full` Transit site: blanks drop out, the longer
/// label (in characters) heads the grid, the point label holds ties (first
/// maximal wins), and a blank pair yields `""` — the caller then contributes
/// no extents, like the source's `if comparison_label:` gate.
pub(super) fn comparison_first_column_label(point_label: String, cusp_label: String) -> String {
    match (point_label.is_empty(), cusp_label.is_empty()) {
        (true, true) => String::new(),
        (false, true) => point_label,
        (true, false) => cusp_label,
        (false, false) => {
            if cusp_label.chars().count() > point_label.chars().count() {
                cusp_label
            } else {
                point_label
            }
        }
    }
}

/// Right edges of the house-comparison block for canvas auto-sizing.
///
/// Port of the comparison remainder of
/// `ChartDrawer._estimate_required_width_full`: Synastry contributes both
/// house grids (first-word subject labels, 8-char ellipsis form),
/// DualReturnChart both grids with the fixed `"Natal"` + return labels,
/// plus the cusp block when shown; Transit-like charts the single grid
/// plus its cusp block; empty when both switches are off. The caller adds
/// the [`DUAL_CANVAS_PADDING`](crate::rendering::charts::DUAL_CANVAS_PADDING) after the max, exactly like the source's
/// single `+ padding` over all extents.
///
/// The single-grid first column is the renderer's comparison label: the
/// longer (in characters) of its point/cusp labels with the point label
/// holding ties — source `max(filter(None, ...), key=len, default="")`.
/// Shipped packs split either way (`"Transit Point"` beats `"Transit Cusp"`
/// in English, while e.g. Italian `"Cuspide di transito"` beats
/// `"Punto di transito"`), and a blank pair contributes nothing, like the
/// source's `if comparison_label:` gate. The cusp-grid origin beside it
/// keeps the point label alone, exactly like the source's
/// `_single_cusp_comparison_grid_origin` call site.
///
/// For `DualReturnChart` the name parameters are already display labels
/// (translated `"Natal"` and the translated return label): the source
/// derives them from the translation pack rather than the subject names
/// and prints them whole, so they enter the estimator verbatim (no
/// first-word truncation).
///
/// Point/house labels resolve through `translator` (source
/// `self._translate("transit_point" | "transit_cusp" | "progressed_point" |
/// "progressed_cusp" | "point" | "house_position" |
/// "house_position_comparison", ...)` at the width-estimation sites).
///
/// # Errors
///
/// Propagates checked numeric errors from the visible comparison-width and
/// cusp-origin services; hidden comparison grids return an empty vector.
///
/// ```rust
/// use kerykeion_core::rendering::charts::house_comparison_extents;
/// use kerykeion_core::subjects::chart_data::ChartType;
/// use kerykeion_core::configuration::translations::Translator;
/// let translator = Translator::default();
/// // Hidden grids contribute nothing.
/// assert!(house_comparison_extents(ChartType::Synastry, false, false, "A", "B", &[], &translator).unwrap().is_empty());
/// // A Transit house grid starts at x=980.
/// let edges = house_comparison_extents(
///     ChartType::Transit, true, false, "A", "B", &["Sun".to_owned()], &translator,
/// ).unwrap();
/// assert_eq!(edges, vec![980.0 + 244.0]);
/// ```
pub fn house_comparison_extents(
    chart_type: ChartType,
    show_house_position_comparison: bool,
    show_cusp_position_comparison: bool,
    first_name: &str,
    second_name: &str,
    display_names: &[String],
    translator: &Translator,
) -> Result<Vec<f64>, Error> {
    if !(show_house_position_comparison || show_cusp_position_comparison) {
        return Ok(Vec::new());
    }
    let comparison_title =
        translator.translate("house_position_comparison", "House Position Comparison");
    if chart_type == ChartType::Transit || chart_type == ChartType::Progression {
        let progressed = chart_type == ChartType::Progression;
        let (point_key, point_default) = horizontal::comparison_label(progressed, false);
        let (cusp_key, cusp_default) = horizontal::comparison_label(progressed, true);
        let point_label = translator.translate(point_key, point_default);
        let cusp_label = translator.translate(cusp_key, cusp_default);
        let comparison_label = comparison_first_column_label(point_label, cusp_label);
        if comparison_label.is_empty() {
            return Ok(Vec::new());
        }
        let columns = [
            comparison_label,
            translator.translate("house_position", "House Position"),
        ];
        let width = house_comparison_grid_width(
            &columns,
            false,
            true,
            170.0,
            display_names,
            &comparison_title,
        )? as f64;
        Ok(horizontal::transit_edges(
            width,
            show_house_position_comparison,
            show_cusp_position_comparison,
        ))
    } else {
        // Synastry truncates both names to their first word; DualReturnChart
        // pairs the fixed pack labels ("Natal" + return label) whole — the
        // caller passes them ready-made as the name parameters.
        let (first_label, second_label) = if chart_type == ChartType::DualReturnChart {
            (first_name.to_owned(), second_name.to_owned())
        } else {
            (
                truncate_first_word(first_name, 8),
                truncate_first_word(second_name, 8),
            )
        };
        let point_word = translator.translate("point", "Point");
        let first_columns = [
            format!("{first_label} {point_word}"),
            first_label.clone(),
            second_label.clone(),
        ];
        let second_columns = [
            format!("{second_label} {point_word}"),
            second_label.clone(),
            first_label.clone(),
        ];
        let first_width = house_comparison_grid_width(
            &first_columns,
            true,
            true,
            250.0,
            display_names,
            &comparison_title,
        )? as f64;
        let second_width = house_comparison_grid_width(
            &second_columns,
            true,
            false,
            250.0,
            display_names,
            &comparison_title,
        )? as f64;
        Ok(horizontal::pair_edges(
            [first_width, second_width],
            show_cusp_position_comparison,
        ))
    }
}

/// Dynamic `viewBox` for a canvas of the given width and height.
///
/// Port of `ChartDrawer._dynamic_viewbox`: `0 −15 W (int(H) + 30)`. The
/// source helper is chart-type agnostic, so both the dual route and the
/// single full-chart route share this spelling (the `dual_` name marks
/// where it landed, not a dual-only restriction).
///
/// ```rust
/// use kerykeion_core::rendering::charts::dual_viewbox;
/// assert_eq!(dual_viewbox(1010, 550.0), "0 -15 1010 580");
/// ```
#[allow(clippy::cast_possible_truncation)]
pub fn dual_viewbox(width: i64, height: f64) -> String {
    let viewbox_height = height as i64 + VERTICAL_PADDING_TOP + VERTICAL_PADDING_BOTTOM;
    format!("0 {} {width} {viewbox_height}", -VERTICAL_PADDING_TOP)
}

/// Chart title of a DualReturnChart pair.
///
/// Port of the `DualReturnChart` arm of `ChartDrawer._get_chart_title`:
/// `"<first> - <ReturnLabel> <year|YYYY-MM>"` with the source 50-char
/// name truncation. The label resolves through `translator` from the
/// [`return_label_keys`] key/default pair, so English renders the pack
/// values (`"Solar Return"`, ..., neutral `"Return"`) and other languages
/// their own.
/// A solar return recurs yearly, the others within a year, so only the
/// solar title carries the year alone. `None` (a hand-built pair without
/// return metadata) reads the neutral `"Return"` label with the
/// year-month arm, exactly like the source `getattr` fall-through.
/// (`Some(Solar)` is the flattened `PlanetReturnModel` + `"Solar"` gate:
/// only return pairs carry a kind, so a duck-typed non-model carrying a
/// `return_type` attribute — which the source months — is unspellable in
/// typed Rust, a documented type-level adaptation.)
///
/// [`ChartDrawer`](crate::rendering::charts::ChartDrawer) delegates here; the conformance suite pins the three
/// arms (solar year, lunar year-month, neutral year-month) byte-exact in
/// English and Italian.
///
/// ```rust
/// use kerykeion_core::rendering::charts::dual_return_chart_title;
/// use kerykeion_core::techniques::returns::ReturnType;
/// use kerykeion_core::configuration::translations::Translator;
/// let labels = Translator::default();
/// assert_eq!(
///     dual_return_chart_title("John Doe", "2021-03-20T12:00:00+01:00", Some(ReturnType::Solar), &labels),
///     "John Doe - Solar Return 2021",
/// );
/// assert_eq!(
///     dual_return_chart_title("John Doe", "2021-06-15T08:30:00-04:00", Some(ReturnType::Lunar), &labels),
///     "John Doe - Lunar Return 2021-06",
/// );
/// assert_eq!(
///     dual_return_chart_title("John Doe", "2021-06-15T08:30:00-04:00", None, &labels),
///     "John Doe - Return 2021-06",
/// );
/// ```
pub fn dual_return_chart_title(
    first_name: &str,
    second_iso: &str,
    return_type: Option<ReturnType>,
    translator: &Translator,
) -> String {
    let (key, default) = return_label_keys(return_type);
    let label = translator.translate(key, default);
    let moment = if return_type == Some(ReturnType::Solar) {
        extract_year_from_iso(second_iso)
            .map(|year| year.to_string())
            .unwrap_or_default()
    } else {
        format_iso_display(second_iso, "%Y-%m").unwrap_or_default()
    };
    typed_title(
        "DualReturnChart",
        &[truncate_name_ellipsis(first_name, 50), label, moment],
    )
}

/// Auto-generated title of a `SingleReturnChart` wheel.
///
/// Port of the `ChartDrawer._get_chart_title` `SingleReturnChart` arm:
/// `"<name> - <ReturnLabel> <year|YYYY-MM>"`, with the same solar
/// year-alone rule as [`dual_return_chart_title`] (a solar return
/// recurs yearly, the others within a year). The label resolves through
/// `translator` from the [`return_label_keys`] key/default pair
/// (`None` reads `"Return"` with a year-month stamp, exactly like the
/// source `getattr` fall-through).
///
/// ```rust
/// use kerykeion_core::rendering::charts::single_return_chart_title;
/// use kerykeion_core::techniques::returns::ReturnType;
/// use kerykeion_core::configuration::translations::Translator;
/// let labels = Translator::default();
/// assert_eq!(
///     single_return_chart_title("John Doe", "2021-03-20T12:00:00+01:00", Some(ReturnType::Solar), &labels),
///     "John Doe - Solar Return 2021",
/// );
/// assert_eq!(
///     single_return_chart_title("John Doe", "2021-06-15T08:30:00-04:00", None, &labels),
///     "John Doe - Return 2021-06",
/// );
/// ```
pub fn single_return_chart_title(
    name: &str,
    iso: &str,
    return_type: Option<ReturnType>,
    translator: &Translator,
) -> String {
    dual_return_chart_title(name, iso, return_type, translator)
}

/// Apply the same title punctuation used by current raw drawer helpers.
fn typed_title(kind: &str, fields: &[String]) -> String {
    vertical::infallible(super::wheel::template::title_by(
        kind,
        fields,
        str::to_owned,
        |value| Ok::<_, std::convert::Infallible>(value.clone()),
    ))
    .concat()
}

/// Auto-generated title of a `Natal` wheel.
///
/// Port of the `ChartDrawer._get_chart_title` `Natal` arm:
/// `"<name> - <birth_chart>"` (the call-site default is `"Natal"`; the
/// EN pack value — and the English render — is `"Birth Chart"`),
/// 50-char ellipsis truncation.
///
/// ```rust
/// use kerykeion_core::rendering::charts::natal_chart_title;
/// use kerykeion_core::configuration::translations::Translator;
/// assert_eq!(
///     natal_chart_title("John Doe", &Translator::default()),
///     "John Doe - Birth Chart",
/// );
/// ```
pub fn natal_chart_title(name: &str, translator: &Translator) -> String {
    let label = translator.translate("birth_chart", "Natal");
    typed_title("Natal", &[truncate_name_ellipsis(name, 50), label])
}

/// Auto-generated title of a `Transit` dual wheel.
///
/// Port of the `ChartDrawer._get_chart_title` `Transit` arm:
/// `"<name> - <transits> <YYYY-MM-DD>"` (the call-site default is
/// `"Transits"`; the EN pack value — and the English render — keeps its
/// `for`: `"Transits for"`), 50-char ellipsis truncation.
///
/// ```rust
/// use kerykeion_core::rendering::charts::transit_chart_title;
/// use kerykeion_core::configuration::translations::Translator;
/// assert_eq!(
///     transit_chart_title("John Doe", "2020-06-15T08:30:00-04:00", &Translator::default()),
///     "John Doe - Transits for 2020-06-15",
/// );
/// ```
pub fn transit_chart_title(first_name: &str, second_iso: &str, translator: &Translator) -> String {
    let label = translator.translate("transits", "Transits");
    let date = format_iso_display(second_iso, "%Y-%m-%d").unwrap_or_default();
    typed_title(
        "Transit",
        &[truncate_name_ellipsis(first_name, 50), label, date],
    )
}

/// Auto-generated title of a `Synastry` dual wheel.
///
/// Port of the `ChartDrawer._get_chart_title` `Synastry` arm:
/// `"<synastry_chart>: <first> <and_word> <second>"` (call-site defaults
/// `"Synastry"` / `"&"`; the EN pack values — and the English render —
/// are `"Synastry"` / `"and"`), each name 50-char ellipsis-truncated.
///
/// ```rust
/// use kerykeion_core::rendering::charts::synastry_chart_title;
/// use kerykeion_core::configuration::translations::Translator;
/// assert_eq!(
///     synastry_chart_title("John Doe", "Jane Doe", &Translator::default()),
///     "Synastry: John Doe and Jane Doe",
/// );
/// ```
pub fn synastry_chart_title(
    first_name: &str,
    second_name: &str,
    translator: &Translator,
) -> String {
    let kind = translator.translate("synastry_chart", "Synastry");
    let and_word = translator.translate("and_word", "&");
    typed_title(
        "Synastry",
        &[
            kind,
            truncate_name_ellipsis(first_name, 50),
            and_word,
            truncate_name_ellipsis(second_name, 50),
        ],
    )
}

/// Auto-generated title of a `Progression` dual wheel.
///
/// Port of the `ChartDrawer._get_chart_title` `Progression` arm:
/// `"<progression>: <first> — <second>"` (em dash, no date; a missing
/// second subject renders the empty name, like the source `""`),
/// each name 50-char ellipsis-truncated. The source `""` arm is
/// unspellable here by construction: dual data always carries both
/// subjects (`DualChartData.second_subject` is not optional).
///
/// ```rust
/// use kerykeion_core::rendering::charts::progression_chart_title;
/// use kerykeion_core::configuration::translations::Translator;
/// assert_eq!(
///     progression_chart_title("John Doe", "Jane Doe", &Translator::default()),
///     "Progression: John Doe — Jane Doe",
/// );
/// ```
pub fn progression_chart_title(
    first_name: &str,
    second_name: &str,
    translator: &Translator,
) -> String {
    let kind = translator.translate("progression", "Progression");
    typed_title(
        "Progression",
        &[
            kind,
            truncate_name_ellipsis(first_name, 50),
            truncate_name_ellipsis(second_name, 50),
        ],
    )
}

/// Title of the Transit aspect-list panel.
///
/// Port of `TransitChartRenderer._aspect_list_title`:
/// `"<first-name> - <transit_aspects>"` (the call-site default is
/// `"Transit Aspects"`; the EN pack value — and the English render —
/// spells it `"Transit aspects"`, lowercase `a`). Raw name, never
/// truncated.
///
/// ```rust
/// use kerykeion_core::rendering::charts::transit_aspect_list_title;
/// use kerykeion_core::configuration::translations::Translator;
/// assert_eq!(
///     transit_aspect_list_title("John Doe", &Translator::default()),
///     "John Doe - Transit aspects",
/// );
/// ```
pub fn transit_aspect_list_title(first_name: &str, translator: &Translator) -> String {
    let label = translator.translate("transit_aspects", "Transit Aspects");
    format!("{first_name} - {label}")
}

/// Title of the Synastry aspect-list panel.
///
/// Port of the `SynastryChartRenderer.setup_aspects` title:
/// `"<first-name> - <second-name> <synastry_aspects>"` (call-site default
/// `"Synastry Aspects"`; the EN pack value — and the English render — is
/// `"Synastry aspects"`). Raw names, never truncated.
///
/// ```rust
/// use kerykeion_core::rendering::charts::synastry_aspect_list_title;
/// use kerykeion_core::configuration::translations::Translator;
/// assert_eq!(
///     synastry_aspect_list_title("John Doe", "Jane Doe", &Translator::default()),
///     "John Doe - Jane Doe Synastry aspects",
/// );
/// ```
pub fn synastry_aspect_list_title(
    first_name: &str,
    second_name: &str,
    translator: &Translator,
) -> String {
    let label = translator.translate("synastry_aspects", "Synastry Aspects");
    format!("{first_name} - {second_name} {label}")
}

/// Title of the DualReturnChart aspect-list panel.
///
/// Port of the `DualReturnChartRenderer.setup_aspects` title: the
/// `return_aspects` label (call-site default `"Natal to Return Aspects"`;
/// the EN pack value — and the English render — is the hyphenated
/// `"Natal-Return Aspects"`).
///
/// ```rust
/// use kerykeion_core::rendering::charts::return_aspect_list_title;
/// use kerykeion_core::configuration::translations::Translator;
/// assert_eq!(
///     return_aspect_list_title(&Translator::default()),
///     "Natal-Return Aspects",
/// );
/// ```
pub fn return_aspect_list_title(translator: &Translator) -> String {
    translator.translate("return_aspects", "Natal to Return Aspects")
}

/// Title of the Progression aspect-list panel.
///
/// Port of `ProgressionChartRenderer._aspect_list_title`:
/// `"<first-name> - <progression_aspects>"`. Raw name, never truncated.
///
/// ```rust
/// use kerykeion_core::rendering::charts::progression_aspect_list_title;
/// use kerykeion_core::configuration::translations::Translator;
/// assert_eq!(
///     progression_aspect_list_title("John Doe", &Translator::default()),
///     "John Doe - Progression Aspects",
/// );
/// ```
pub fn progression_aspect_list_title(first_name: &str, translator: &Translator) -> String {
    let label = translator.translate("progression_aspects", "Progression Aspects");
    format!("{first_name} - {label}")
}

/// Auto-generated title of a `Composite` wheel.
///
/// Port of the `ChartDrawer._get_chart_title` `Composite` arm:
/// `"<composite_chart>: <first> <and_word> <second>"`, each parent name
/// truncated at 50 characters like every other auto-generated title.
/// The call-site defaults are `"Composite"` / `"&"`; the EN pack values —
/// and the English render — are `"Composite Chart"` / `"and"`.
///
/// ```rust
/// use kerykeion_core::rendering::charts::composite_chart_title;
/// use kerykeion_core::configuration::translations::Translator;
/// assert_eq!(
///     composite_chart_title("Karl Schmidt", "Jane Doe", &Translator::default()),
///     "Composite Chart: Karl Schmidt and Jane Doe",
/// );
/// ```
pub fn composite_chart_title(
    first_name: &str,
    second_name: &str,
    translator: &Translator,
) -> String {
    let kind = translator.translate("composite_chart", "Composite");
    let and_word = translator.translate("and_word", "&");
    typed_title(
        "Composite",
        &[
            kind,
            truncate_name_ellipsis(first_name, 50),
            and_word,
            truncate_name_ellipsis(second_name, 50),
        ],
    )
}

/// Render a `chart_contents` label pattern with the counted points/aspects.
///
/// Port of the `counted.format(points=..., aspects=...)` step of
/// `ChartDrawer._get_chart_description`: `{points}` and `{aspects}` fill
/// in, `{{`/`}}` escape to literal braces (like Python `str.format`), and
/// anything else brace-shaped (an unclosed `{`, an unknown field, a
/// `{points.foo}` attribute or `{points[0]}` index) fails with `None` so
/// the caller falls back to the plain `"N points, M aspects"` line instead
/// of failing the whole chart — exactly the source `try/except`
/// contract.
///
/// ```rust
/// use kerykeion_core::rendering::charts::render_chart_contents;
/// assert_eq!(render_chart_contents("{points} points, {aspects} aspects", 14, 5), Some("14 points, 5 aspects".to_owned()));
/// assert_eq!(render_chart_contents("{{points}}: {points}", 14, 5), Some("{points}: 14".to_owned()));
/// assert_eq!(render_chart_contents("{points", 14, 5), None);
/// assert_eq!(render_chart_contents("{unknown}", 14, 5), None);
/// assert_eq!(render_chart_contents("plain", 14, 5), Some("plain".to_owned()));
/// ```
#[must_use]
pub fn render_chart_contents(pattern: &str, points: usize, aspects: usize) -> Option<String> {
    let mut out = String::with_capacity(pattern.len());
    let mut chars = pattern.chars().peekable();
    while let Some(char) = chars.next() {
        match char {
            '{' => match chars.next() {
                Some('{') => out.push('{'),
                Some('}') => return None,
                Some(first) => {
                    let mut field = String::from(first);
                    let closed = loop {
                        match chars.next() {
                            Some('}') => break true,
                            Some(next) => field.push(next),
                            None => break false,
                        }
                    };
                    if !closed {
                        return None;
                    }
                    match field.as_str() {
                        "points" => out.push_str(&points.to_string()),
                        "aspects" => out.push_str(&aspects.to_string()),
                        _ => return None,
                    }
                }
                None => return None,
            },
            '}' => match chars.next() {
                Some('}') => out.push('}'),
                _ => return None,
            },
            _ => out.push(char),
        }
    }
    Some(out)
}

/// One sentence for a reader who cannot see the wheel.
///
/// Port of `ChartDrawer._get_chart_description`, shared by the single and
/// dual render paths: the title, the subject moment (`"%Y-%m-%d %H:%M"`,
/// raw on the pathological unparseable ISO), the `"city, nation"` place,
/// the effective house system under its `houses_system_<id>` label, and
/// the counted contents line (the translated `chart_contents` pattern with
/// the plain `"N points, M aspects"` fall-through). Empty parts drop out;
/// the sentence always ends with a dot.
///
/// `points`/`aspects` are the drawer's counted rows (first-subject points
/// even on dual wheels, where the source `available_planets_setting` is
/// already filtered to the first subject's collected names).
///
/// Marked `no_run`: it needs a backend-computed subject, so the same
/// description call is exercised end to end by the chart-language
/// conformance tests instead.
///
/// ```rust,no_run
/// use kerykeion_core::rendering::charts::describe_chart;
/// use kerykeion_core::configuration::translations::Translator;
/// # use kerykeion_core::foundation::models::Subject;
/// # fn subject() -> Subject { unimplemented!() }
/// let line = describe_chart("John Doe - Birth Chart", &subject(), 14, 5, &Translator::default());
/// assert!(line.ends_with('.'));
/// ```
#[must_use]
pub fn describe_chart(
    title: &str,
    subject: &Subject,
    points: usize,
    aspects: usize,
    translator: &Translator,
) -> String {
    describe_chart_with_subject(title, subject.into(), points, aspects, translator)
}

/// Describe the actual borrowed owner, with no default for missing metadata.
/// Existing dated callers use the public wrapper; base returns omit unavailable
/// instant/place text and retain the same stored house system and item counts.
pub(super) fn describe_chart_with_subject(
    title: &str,
    subject: crate::foundation::models::SubjectRef<'_>,
    points: usize,
    aspects: usize,
    translator: &Translator,
) -> String {
    describe_chart_parts(title, subject, points, aspects, translator, true)
}

/// Describe a drawable chart, omitting moment/place when the wheel represents
/// no single sky (a midpoint composite). All remaining sections retain their
/// translated order and counted contents; empty sections are omitted.
pub(super) fn describe_chart_parts(
    title: &str,
    subject: crate::foundation::models::SubjectRef<'_>,
    points: usize,
    aspects: usize,
    translator: &Translator,
    has_moment_and_place: bool,
) -> String {
    let mut parts = vec![title.to_owned()];
    if has_moment_and_place
        && let Some(iso) = subject
            .iso_formatted_local_datetime()
            .filter(|s| !s.is_empty())
    {
        parts.push(format_iso_display(iso, "%Y-%m-%d %H:%M").unwrap_or_else(|_| iso.to_owned()));
    }
    let place = [subject.city(), subject.nation()]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    if has_moment_and_place && !place.is_empty() {
        parts.push(place);
    }
    let system = subject.effective_house_system();
    parts.push(translator.translate(
        &format!("houses_system_{}", system.code()),
        &subject.effective_house_system_name(),
    ));
    let pattern = translator.translate("chart_contents", "{points} points, {aspects} aspects");
    parts.push(
        render_chart_contents(&pattern, points, aspects)
            .unwrap_or_else(|| format!("{points} points, {aspects} aspects")),
    );
    let mut out = parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(". ");
    out.push('.');
    out
}

/// Minimum pixel width over the shared max/int policy and typed baseline.
///
/// The wheel retains the existing f64-to-i64 conversion domain, followed by the
/// integral preset comparison. Typed primitives are infallible; live conversion
/// and getter errors are handled by the same policy through their own adapter.
pub(super) fn typed_minimum_width(wheel: f64, baseline: i64) -> i64 {
    horizontal::minimum(wheel, baseline)
}

/// Historical rough pixel advance over the shared native numeric order.
///
/// UTF-8 text contributes its Unicode scalar count; font size remains f64.
/// Empty text returns zero before numeric reads, otherwise the shared two float
/// conversions and maximum select the result. Typed primitives are infallible;
/// this is the rough estimate, independent of the measured glyph table.
pub(super) fn typed_rough_text_width(text: &str, font: f64) -> f64 {
    horizontal::rough(text, font)
}

/// Borrowed dual left edge over the shared extent and comparison owners.
///
/// Values use pixels; canonical chart models are not copied. Checked comparison
/// origins and selected native numeric capacity failures propagate.
pub(super) fn typed_left_content(drawer: &super::ChartDrawer<'_>) -> Result<f64, Error> {
    horizontal::left(drawer)
}

/// Integral typed frontend for the shared grid-only viewbox policy.
pub(crate) fn native_grid_box(count: usize, dual: bool, margin: i32) -> String {
    horizontal::grid_box(count, dual, margin)
}

/// Typed frontend preserving integral configuration and floating radius spelling.
pub(super) fn native_wheel_box(radius: super::StateNumber, margin: i64) -> String {
    horizontal::wheel_box(radius, margin)
}

/// Checked native pixel/count conversion consumed by full-layout reconciliation.
/// Source int errors and the standalone signed-capacity boundary propagate.
pub(super) fn checked_width_integer(value: f64) -> Result<i64, Error> {
    width_checked::integer(vertical::Scalar::Float(value))
}

#[cfg(test)]
mod width_prerequisites {
    use super::super::rough_text_width;
    use super::{double_chart_aspect_columns, full_height_column_capacity, single_minimum_width};

    #[test]
    fn native_capacity_and_columns_keep_source_arithmetic() {
        assert_eq!(full_height_column_capacity(None), 14);
        if usize::BITS == 64 {
            // Source / and ceil round the quotient before exact integral +10.
            assert_eq!(
                double_chart_aspect_columns(usize::MAX, 550.0),
                1_152_921_504_606_846_986u64 as usize
            );
        }
        for (height, expected) in [
            (-100.0, 14),
            (0.0, 14),
            (550.0, 16),
            (1000.0, 32),
            (2000.0, 32),
        ] {
            assert_eq!(full_height_column_capacity(Some(height)), expected);
        }
        for (total, expected) in [(0, 0), (1, 1), (28, 2), (140, 10), (141, 11), (200, 14)] {
            assert_eq!(double_chart_aspect_columns(total, 550.0), expected);
        }
    }

    #[test]
    fn native_rough_estimator_remains_distinct_from_measured_glyphs() {
        assert_eq!(rough_text_width("", f64::NAN), 0.0);
        assert_eq!(rough_text_width("Sun", 10.0), 21.0);
        assert_eq!(rough_text_width("界", 10.0), 10.0);
        assert_eq!(rough_text_width("Sun", -10.0), -10.0);
        assert_eq!(single_minimum_width(600.5), 870);
        assert_eq!(single_minimum_width(1000.5), 1000);
    }
}
