//! Aspect grids and aspect lists for chart SVG output.
//!
//! Port of the grid half of `kerykeion/charts/utils.py` at the pin
//! (`draw_aspect_grid`, `draw_transit_aspect_grid`,
//! `draw_transit_aspect_list`) plus the grid-only framing helper
//! `ChartDrawer._grid_only_viewbox` from `kerykeion/charts/drawer.py`.
//!
//! The three emitters are pure string builders over caller-supplied planet
//! and aspect rows: they need no backend, no subject factory and no chart
//! data. [`ChartDrawer`](crate::rendering::charts::ChartDrawer) wires all three arms —
//! the triangular grid in the full single-wheel chart and the grid-only
//! document, the transit grid/list in the dual-wheel table/list modes —
//! and byte-exact conformance tests on synthetic inputs cover the emitters
//! directly.
//!
//! Conventions of the two grid emitters:
//!
//! - Only rows with `is_active` set render; the caller keeps the flag so the
//!   filter lives in one place, exactly like the source's
//!   `planet["is_active"]` comprehension.
//! - Aspects whose name has no settings entry (declination parallels with
//!   the default set, which share `aspect_degrees == 0` with conjunctions)
//!   are skipped up front when settings are supplied; `None` keeps every
//!   aspect, preserving the legacy behaviour for external callers.
//! - Glyph ids resolve through
//!   [`resolve_glyph_id`]. A per-row
//!   `glyph_id` override mirrors the source `point_setting["glyph_id"]`
//!   branch. The drawer preserves each configured row's glyph, including
//!   duplicate names with different symbols.
//! - Lengths are whole pixels; the `(x + 2) * 2.5` glyph anchors are floats
//!   rendered with [`svg_num`](crate::rendering::charts::svg_num) (Python `str(float)`
//!   semantics, integral values keep `.0`).
//!
//! The checked list instead keeps every supplied aspect row and selects the
//! first matching settings name. Missing names or a literal None degree omit
//! only the orb glyph; zero and empty degree values remain selected. Original
//! signed strides feed shared column arithmetic, with zero division checked
//! before empty emission. Degree floors use exact arbitrary integers; NaN,
//! infinity and native count overflow return [`AspectListError`].

use serde::{Deserialize, Serialize};

/// Typed list layout and row painting.
mod list_native;
/// Borrowed row projection for the typed grid painter.
mod native;

/// Borrowed calculation or palette settings for the same internal render policy.
pub(crate) use native::Settings as AspectSettings;

use crate::analysis::aspects::planet_id;
use crate::analysis::aspects::{Aspect, AspectSetting};
use crate::foundation::models::ChartPoint;
use crate::rendering::charts::resolve_glyph_id;

/// Source-worded checked arithmetic failures from the shared aspect owners.
pub use crate::rendering::charts::wheel::aspect_primitives::ArithmeticError as AspectListError;

/// Pixel edge of one grid cell.
///
/// Port of the `box_size = 14` local in `draw_aspect_grid` (also the
/// `box_size: int = 14` default of `draw_transit_aspect_grid`).
pub const ASPECT_GRID_BOX_SIZE: i32 = 14;

/// Default margin around the tight grid-only `viewBox`, in pixels.
///
/// Port of `ChartDrawer._grid_only_viewbox(margin: int = 10)`.
pub const GRID_ONLY_MARGIN: i32 = 10;

/// One planet row of an aspect grid.
///
/// Owned mirror of the planet-dict rows the source emitters read
/// (`name`, `id`, `is_active`, plus the optional `glyph_id` settings
/// override).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridPlanet {
    /// Point name (`"Sun"`, `"Medium_Coeli"`, ...).
    pub name: String,
    /// Numeric point id used to match aspect endpoints.
    pub id: i32,
    /// Only active rows render; inactive rows are skipped with no cell.
    pub is_active: bool,
    /// Explicit SVG symbol id, mirroring the source `point_setting`
    /// `"glyph_id"` branch (an empty override falls back to the table,
    /// like the source's `and glyph_id` truthiness gate). `None` resolves
    /// through [`resolve_glyph_id`].
    #[serde(default)]
    pub glyph_id: Option<String>,
}

impl GridPlanet {
    /// Build an active grid row from a subject point.
    ///
    /// The id follows [`planet_id`] (unknown names resolve to `0`, like the
    /// source `planet_id_lookup.get(name, 0)` endpoint default in
    /// `aspects/factory.py`); the drawer passes already-active points, so
    /// `is_active` is `true` and `glyph_id` is `None`. Callers can supply a
    /// symbol override on the returned row.
    pub fn active(point: &ChartPoint) -> Self {
        GridPlanet {
            id: planet_id(&point.name),
            name: point.name.clone(),
            is_active: true,
            glyph_id: None,
        }
    }

    /// SVG symbol id for this row: the explicit override when set, else the
    /// shared glyph table.
    fn glyph(&self) -> &str {
        self.glyph_id
            .as_deref()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| resolve_glyph_id(&self.name))
    }
}

/// Display row accepted by the public dictionary-based grid helpers.
/// IDs retain the ordinary signed-i64 domain independently of the older Rust
/// GridPlanet convenience API. No calculation model is manufactured.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct SuppliedGridPlanet {
    /// Public point name and fallback symbol id.
    pub name: String,
    /// Supplied endpoint identity.
    pub id: i64,
    /// Whether the row is drawn.
    pub is_active: bool,
    /// Optional explicit symbol id.
    #[serde(default)]
    pub glyph_id: Option<String>,
}
impl SuppliedGridPlanet {
    fn glyph(&self) -> &str {
        self.glyph_id
            .as_deref()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| resolve_glyph_id(&self.name))
    }
}
/// Already computed endpoints and angle consumed by a grid cell.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct SuppliedGridAspect {
    /// First endpoint id.
    pub p1: i64,
    /// Second endpoint id.
    pub p2: i64,
    /// Symbol angle in degrees.
    pub aspect_degrees: i64,
    /// Optional name used only when a settings-name filter is supplied.
    #[serde(default)]
    pub aspect: Option<String>,
}

/// Display-only aspect settings accepted by the public list helper.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct SuppliedAspectSetting {
    /// Name matched in declaration order.
    pub name: String,
    /// Symbol degree metadata; missing or null leaves the glyph absent.
    #[serde(default)]
    pub degree: Option<crate::rendering::charts::ModernAspectValue>,
}

/// Pixel geometry of a triangular or rectangular aspect grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AspectGridLayout {
    /// A single-wheel grid whose cells use the standard glyph size.
    Triangular {
        /// Horizontal origin in pixels.
        x: i64,
        /// Vertical origin in pixels.
        y: i64,
    },
    /// A full ordered-pair grid with an explicit size per cell.
    Rectangular {
        /// Horizontal origin in pixels.
        x: i64,
        /// Vertical origin in pixels.
        y: i64,
        /// Signed cell edge length in pixels.
        cell_size: i64,
    },
}

/// Geometry of the supplied aspect list, including signed count inputs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SuppliedAspectListLayout {
    /// Maximum rows before wrapping into a new column.
    pub aspects_per_column: i64,
    /// Horizontal stride between columns in pixels.
    pub column_width: i64,
    /// Vertical stride between rows in pixels.
    pub line_height: i64,
    /// Column count after which shorter columns bottom-align.
    pub max_columns: i64,
    /// Optional total chart height in pixels for shared-baseline columns.
    pub chart_height: Option<f64>,
    /// Horizontal origin of the list in pixels.
    pub x_offset: i64,
    /// Vertical origin of the list in pixels.
    pub y_offset: i64,
}

/// Draw the public aspect list with signed layout inputs.
/// No calculation settings, model fields or positive count are manufactured.
/// The existing list owner handles zero/negative strides and selected metadata.
/// Returns its checked division, numeric, indexing and capacity errors.
pub fn draw_supplied_transit_aspect_list(
    title: &str,
    aspects: &[Aspect],
    settings: &[SuppliedAspectSetting],
    layout: SuppliedAspectListLayout,
) -> Result<String, AspectListError> {
    crate::rendering::charts::wheel::aspect_list::render(
        title,
        aspects,
        AspectSettings::Supplied(settings),
        layout,
    )
}

/// Draw a public triangular or rectangular grid from its supplied row fields.
/// Coordinates and cell size are signed SVG pixels. The shared grid policy owns
/// selection, ordering, symbols and markup; missing calculation fields are not
/// invented. The caller's optional setting names preserve the original filter.
#[must_use]
pub fn draw_supplied_aspect_grid(
    stroke: &str,
    planets: &[SuppliedGridPlanet],
    aspects: &[SuppliedGridAspect],
    layout: AspectGridLayout,
    settings: Option<&[String]>,
) -> String {
    native::render_supplied(stroke, planets, aspects, layout, settings)
}

/// Draw the triangular aspect grid of a single-wheel chart.
///
/// Every active planet gets a glyph cell on the diagonal; every unordered
/// pair above it gets a cell carrying one `orb{degrees}` symbol per
/// recorded aspect (first wins nothing — all matches render, preserving
/// order, which matters for synastry-style multi-match lists). Cells draw
/// even when the pair has no aspect.
///
/// Port of `utils.draw_aspect_grid`: `510`/`468` are the pin signature
/// defaults for `x_start`/`y_start`. The full-chart call site
/// (`_setup_single_chart_aspects`) passes `510 + _grid_x_shift` — the drawer
/// replicates the shift, `y` stays `468` — while the grid-only document
/// uses `50`/`250`.
///
/// ```rust
/// use kerykeion_core::rendering::aspect_grids::{GridPlanet, draw_aspect_grid};
/// let planets = vec![
///     GridPlanet { name: "Sun".to_owned(), id: 0, is_active: true, glyph_id: None },
///     GridPlanet { name: "Moon".to_owned(), id: 1, is_active: false, glyph_id: None },
/// ];
/// let grid = draw_aspect_grid("#000000", &planets, &[], 50, 250, None);
/// assert!(grid.contains("xlink:href=\"#Sun\""));
/// assert!(!grid.contains("xlink:href=\"#Moon\""));
/// ```
pub fn draw_aspect_grid(
    stroke_color: &str,
    planets: &[GridPlanet],
    aspects: &[Aspect],
    x_start: i32,
    y_start: i32,
    aspects_settings: Option<&[AspectSetting]>,
) -> String {
    draw_aspect_grid_with_ids(
        stroke_color,
        planets,
        aspects,
        AspectGridLayout::Triangular {
            x: x_start.into(),
            y: y_start.into(),
        },
        aspects_settings.map(AspectSettings::Calculation),
        None,
    )
}

/// Draw the selected layout using exact configured display-setting identities.
///
/// The public row model retains its existing 32-bit ID API. Display settings
/// have 64-bit IDs; widening both these and stored aspect endpoints avoids
/// truncation and accidental Sun matches for dynamic stars or midpoints.
/// Overrides are aligned to the original row indices, before active filtering
/// or reversal, so duplicate names retain distinct IDs. Missing overrides
/// retain the public row ID.
pub(crate) fn draw_aspect_grid_with_ids(
    stroke_color: &str,
    planets: &[GridPlanet],
    aspects: &[Aspect],
    layout: AspectGridLayout,
    aspects_settings: Option<AspectSettings<'_>>,
    setting_ids: Option<&[i64]>,
) -> String {
    native::render(
        stroke_color,
        planets,
        aspects,
        layout,
        aspects_settings,
        setting_ids,
    )
}

/// Draw the rectangular aspect grid of a dual-wheel chart.
///
/// Unlike the triangular natal grid this is a full matrix: every ordered
/// `(row, column)` pair gets a cell, and only aspects recorded in that
/// exact endpoint order (`p1` = row planet, `p2` = column planet) render —
/// a reversed aspect does not mirror. Row-label cells redraw inside the
/// body loop exactly like the source (the first cell of each row is
/// emitted twice).
///
/// Port of `utils.draw_transit_aspect_grid` (defaults `x_indent = 50`,
/// `y_indent = 250`, `box_size = 14`).
pub fn draw_transit_aspect_grid(
    stroke_color: &str,
    planets: &[GridPlanet],
    aspects: &[Aspect],
    x_indent: i32,
    y_indent: i32,
    box_size: i32,
    aspects_settings: Option<&[AspectSetting]>,
) -> String {
    draw_aspect_grid_with_ids(
        stroke_color,
        planets,
        aspects,
        AspectGridLayout::Rectangular {
            x: x_indent.into(),
            y: y_indent.into(),
            cell_size: box_size.into(),
        },
        aspects_settings.map(AspectSettings::Calculation),
        None,
    )
}

/// Layout knobs of [`draw_transit_aspect_list`].
///
/// Defaults reproduce the source signature (`aspects_per_column = 14`,
/// `column_width = 100`, `line_height = 14`, `max_columns = 6`,
/// `chart_height = None`, `x_offset = 565`, `y_offset = 273`). Integer knobs
/// widen to `i64` (the capacity arithmetic stays integral) and
/// `chart_height` to `Option<f64>`, mirroring the source
/// `Optional[Union[int, float]]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitAspectListOptions {
    /// Maximum rows before wrapping into a new column.
    pub aspects_per_column: usize,
    /// Horizontal stride between columns, in pixels.
    pub column_width: i64,
    /// Vertical stride between rows, in pixels.
    pub line_height: i64,
    /// Column count after which shorter columns bottom-align.
    pub max_columns: usize,
    /// Total chart height; unlocks the taller shared-baseline columns.
    pub chart_height: Option<f64>,
    /// Horizontal origin of the list group, in pixels.
    pub x_offset: i64,
    /// Vertical origin of the list group, in pixels.
    pub y_offset: i64,
}

impl Default for TransitAspectListOptions {
    fn default() -> Self {
        TransitAspectListOptions {
            aspects_per_column: 14,
            column_width: 100,
            line_height: 14,
            max_columns: 6,
            chart_height: None,
            x_offset: 565,
            y_offset: 273,
        }
    }
}

/// Draw the multi-column aspect list panel of dual-wheel charts.
///
/// Each row shows the two endpoint glyphs, the symbol selected by the first
/// matching setting name, and checked degree text in format `"3"`. A missing
/// setting omits the orb symbol. Columns wrap after
/// `aspects_per_column` rows; past `max_columns` shorter columns
/// bottom-align; from the 11th column on every column shares one baseline
/// and grows upwards.
///
/// Port of `utils.draw_transit_aspect_list`. The source accepts a
/// `celestial_point_language` model but only normalizes it — no label in
/// the emitted markup is ever translated (endpoints render as glyph
/// symbols) — so the Rust signature drops that parameter instead of
/// threading a dead model through every call. The binding validates that public
/// argument before entering this typed service. Zero strides fail before empty-list
/// emission; nonpositive row counts and negative strides retain source layout.
/// Typed scalar overflow returns AspectListError instead of clamping.
pub fn draw_transit_aspect_list(
    grid_title: &str,
    aspects: &[Aspect],
    aspects_settings: &[AspectSetting],
    options: &TransitAspectListOptions,
) -> Result<String, AspectListError> {
    draw_transit_aspect_list_with_settings(
        grid_title,
        aspects,
        AspectSettings::Calculation(aspects_settings),
        options,
    )
}

/// Draw the same list over borrowed palette or calculation field primitives.
///
/// The drawer preserves full signed palette metadata while the public wrapper
/// retains its calculation-setting signature. Both invoke the same policy.
///
/// # Errors
/// Propagates the existing list primitive and layout errors unchanged.
pub(crate) fn draw_transit_aspect_list_with_settings(
    grid_title: &str,
    aspects: &[Aspect],
    aspects_settings: AspectSettings<'_>,
    options: &TransitAspectListOptions,
) -> Result<String, AspectListError> {
    list_native::render(grid_title, aspects, aspects_settings, options)
}

/// Tight `viewBox` framing a standalone aspect grid.
///
/// Mirrors `ChartDrawer._grid_only_viewbox`: the triangular single-wheel
/// grid grows right and up from `(50, 250)` with no extra left column,
/// while the dual-wheel `N × N` grid adds the header column at
/// `x0 - box`. `n` counts the active grid planets (at least one, so an
/// empty chart still frames one cell); `margin` pads every side.
///
/// ```rust
/// use kerykeion_core::rendering::aspect_grids::grid_only_viewbox;
/// assert_eq!(grid_only_viewbox(5, false, 10), "40 170 90 104");
/// ```
pub fn grid_only_viewbox(planet_count: usize, dual: bool, margin: i32) -> String {
    crate::rendering::charts::native_grid_box(planet_count, dual, margin)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planet(name: &str, id: i32, is_active: bool) -> GridPlanet {
        GridPlanet {
            name: name.to_owned(),
            id,
            is_active,
            glyph_id: None,
        }
    }

    #[test]
    fn empty_grids_render_no_cells() {
        assert_eq!(draw_aspect_grid("#000", &[], &[], 50, 250, None), "");
        assert_eq!(
            draw_transit_aspect_grid("#000", &[], &[], 50, 250, 14, None),
            ""
        );
        let options = TransitAspectListOptions::default();
        assert_eq!(
            draw_transit_aspect_list("Title", &[], &[], &options).unwrap(),
            "<g transform=\"translate(565,273)\"><text y=\"-15\" x=\"0\" style=\"fill: var(--kerykeion-chart-color-paper-0); font-size: 14px;\">Title:</text></g>"
        );
    }

    #[test]
    fn grid_only_viewbox_frames_single_and_dual_grids() {
        assert_eq!(grid_only_viewbox(5, false, 10), "40 170 90 104");
        assert_eq!(grid_only_viewbox(5, true, 10), "26 170 104 104");
        assert_eq!(grid_only_viewbox(0, false, 10), "40 226 34 48");
    }

    #[test]
    fn inactive_planets_leave_no_cells() {
        let planets = vec![planet("Sun", 0, false), planet("Moon", 1, false)];
        let grid = draw_aspect_grid("#000", &planets, &[], 50, 250, None);
        assert_eq!(grid, "");
    }

    #[test]
    fn glyph_override_wins_over_table() {
        let planets = vec![GridPlanet {
            name: "Custom".to_owned(),
            id: 0,
            is_active: true,
            glyph_id: Some("Sun".to_owned()),
        }];
        let grid = draw_aspect_grid("#000", &planets, &[], 50, 250, None);
        assert!(grid.contains("xlink:href=\"#Sun\""));
        assert!(!grid.contains("#Custom"));
    }

    #[test]
    fn unknown_names_fall_back_to_fixed_star() {
        let planets = vec![planet("Sirius", 1000, true)];
        let grid = draw_aspect_grid("#000", &planets, &[], 50, 250, None);
        assert!(grid.contains("xlink:href=\"#FixedStar\""));
    }

    #[test]
    fn checked_empty_list_does_not_hide_zero_or_negative_stride() {
        let mut options = TransitAspectListOptions {
            line_height: 0,
            ..TransitAspectListOptions::default()
        };
        assert_eq!(
            draw_transit_aspect_list("Title", &[], &[], &options),
            Err(AspectListError::ZeroDivision("division by zero"))
        );
        options.line_height = -14;
        assert!(
            draw_transit_aspect_list("Title", &[], &[], &options)
                .unwrap()
                .ends_with("Title:</text></g>")
        );
        options.aspects_per_column = 0;
        assert!(draw_transit_aspect_list("Title", &[], &[], &options).is_ok());
    }

    #[test]
    fn generated_panel_strides_and_capacity_are_positive() {
        for height in [-20.0, 0.0, 550.0, 800.5] {
            let panel =
                crate::rendering::charts::right_panel_aspect_params(height, 50.0, 0.0, 990.0);
            assert!(panel.line_height > 0);
            assert!(panel.aspects_per_column > 0);
            let options = TransitAspectListOptions {
                aspects_per_column: panel.aspects_per_column,
                line_height: panel.line_height,
                column_width: panel.column_width,
                chart_height: Some(height),
                x_offset: panel.x_offset,
                y_offset: panel.y_offset,
                ..TransitAspectListOptions::default()
            };
            assert!(draw_transit_aspect_list("Title", &[], &[], &options).is_ok());
        }
    }
}
