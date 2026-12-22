//! Chart drawer canvas implementation.

use super::ChartDrawer;
use super::{
    ChartPoint, ChartType, DualCanvasLayout, EXTERNAL_VIEW_FIRST_CIRCLE,
    EXTERNAL_VIEW_SECOND_CIRCLE, EXTERNAL_VIEW_THIRD_CIRCLE, GAUQUELIN_MAX_ROWS,
    MAIN_PLANET_GRID_X, MAIN_RADIUS, SECOND_COLUMN_THRESHOLD, SINGLE_WHEEL_FIRST_CIRCLE,
    SINGLE_WHEEL_SECOND_CIRCLE, SINGLE_WHEEL_THIRD_CIRCLE, SYNASTRY_CHART_WIDTH,
    SingleCanvasLayout, ULTRA_WIDE_CHART_WIDTH, decode_grid_point_name, dual_canvas_layout,
    gauquelin_column_width, gauquelin_grid_carries_oob_badges, gauquelin_grid_thresholds,
    planet_grid_column_width, select_planet_grid_thresholds, single_canvas_layout,
    single_minimum_width, single_required_width,
};

/// Minimum width in SVG pixels for a renderer and a rightmost wheel edge.
///
/// Uses the same checked truncation and preset floors as chart auto-sizing.
pub fn renderer_minimum_width(kind: ChartType, wheel_right: f64) -> i64 {
    let baseline = match kind {
        ChartType::Transit | ChartType::Progression => 450,
        ChartType::DualReturnChart => i64::from(ULTRA_WIDE_CHART_WIDTH) / 2,
        ChartType::Synastry => i64::from(SYNASTRY_CHART_WIDTH) / 2,
        _ => i64::from(super::NATAL_CHART_WIDTH),
    };
    super::layout::typed_minimum_width(wheel_right, baseline)
}

impl<'a> ChartDrawer<'a> {
    /// Minimum canvas width of this dual chart for a wheel whose right edge
    /// sits at `wheel_right`.
    ///
    /// Port of `TransitChartRenderer.get_minimum_width`
    /// (`max(int(wheel_right), 450)`, inherited by the Progression
    /// renderer), `SynastryChartRenderer.get_minimum_width`
    /// (`max(int(wheel_right), synastry_width // 2)`) and
    /// `DualReturnChartRenderer.get_minimum_width`
    /// (`max(int(wheel_right), ultra_wide_width // 2)`). Python `int()`
    /// truncates toward zero on these non-negative values, matching `as`.
    /// The auto-size pass in `render_dual_full` floors the
    /// [`dual_required_width`](crate::rendering::charts::dual_required_width) estimate with this; embedders sizing a canvas
    /// can use it directly.
    ///
    /// The initial presets are Transit/Progression 1250, Synastry 1570 and
    /// DualReturnChart 1320 SVG units.
    /// With automatic sizing enabled, content sizing replaces those presets
    /// and applies this minimum; with automatic sizing disabled, the drawer
    /// retains the configured preset dimensions.
    pub fn dual_minimum_width(&self, wheel_right: f64) -> i64 {
        renderer_minimum_width(self.dual_data().chart_type, wheel_right)
    }

    /// Read the configured drawer's initial renderer width before auto-sizing.
    pub fn initial_width(&self, comparisons: bool) -> i64 {
        super::initial_renderer_width(
            self.data.chart_type(),
            self.options.double_chart_aspect_grid_type == super::DoubleChartAspectGridType::Table,
            comparisons,
        )
    }

    /// Read the translated point-column label for this renderer.
    pub fn comparison_point_label(&self) -> String {
        match self.data.chart_type() {
            ChartType::Transit | ChartType::Progression => self.dual_comparison_point_label(),
            _ => String::new(),
        }
    }

    /// Read the translated cusp-column label for this renderer.
    pub fn comparison_cusp_label(&self) -> String {
        match self.data.chart_type() {
            ChartType::Transit | ChartType::Progression => self.dual_comparison_cusp_label(),
            _ => String::new(),
        }
    }

    /// Estimated right edge (SVG user units, before viewBox halving) of
    /// everything left of the right aspect panel.
    ///
    /// The shared typed/live left-content policy includes wheel, main/secondary
    /// grids and the existing translated comparison extents. The right aspect
    /// panel therefore starts after those grids, including cusp-only layouts.
    /// Models remain borrowed; no template or astronomical operation is run.
    ///
    /// # Errors
    ///
    /// Propagates checked comparison-origin conversions and arithmetic capacity
    /// failures from the selected visible grids.
    pub fn dual_left_content_right_edge(
        &self,
    ) -> Result<f64, crate::rendering::aspect_grids::AspectListError> {
        super::layout::typed_left_content(self)
    }

    /// Aspect-list group origin of the grown dual canvas.
    ///
    /// The right-panel table origin of Synastry reads the template-group
    /// offsets the grown layout computes; keep the read next to its writer
    /// ([`ChartDrawer::render_dual_full`]) so the two cannot drift apart.
    /// Dual wheels never grow their radius, so the offsets below always come
    /// from [`dual_canvas_layout`] at [`MAIN_RADIUS`].
    pub(super) fn dual_panel_aspect_list_y(&self) -> f64 {
        self.dual_grown_layout().offsets.aspect_list
    }

    /// Chart-title group origin of the grown dual canvas.
    ///
    /// Companion of [`ChartDrawer::dual_panel_aspect_list_y`].
    pub(super) fn dual_panel_title_y(&self) -> f64 {
        self.dual_grown_layout().offsets.title
    }

    /// Grown canvas layout of this dual chart: height plus group offsets.
    ///
    /// Shared by the aspect-panel geometry, the width estimate and the
    /// template substitution in [`ChartDrawer::render_dual_full`]; computing
    /// it once per call site keeps every consumer on the same canvas.
    /// The layout is chart-type-independent (the source applies the same
    /// dual-wheel growth to Transit, Synastry, Progression and
    /// DualReturnChart through `is_dual_wheel`).
    pub(super) fn dual_grown_layout(&self) -> DualCanvasLayout {
        let (first, second) = self.dual_active_counts();
        dual_canvas_layout(
            first.max(second),
            self.dual_data().aspects.len(),
            self.options.double_chart_aspect_grid_type,
            self.is_dual_right_panel_mode(),
            MAIN_RADIUS,
        )
    }

    /// Horizontal shift of the single-wheel side grids, pixels.
    ///
    /// Port of `ChartDrawer._calculate_grid_x_shift`: when many points are
    /// active the planet grid splits into left-growing columns that would
    /// overlap the wheel, so the whole grid block (planet + houses grids)
    /// moves right. Dual wheels keep single-column layouts and never shift.
    ///
    /// Adaptation: the non-Gauquelin point count is the number of drawn
    /// points rather than the active-settings count (the drawer settings
    /// table also covers inactive catalog entries). The estimator stride
    /// mirrors the source quirk exactly: it is measured on the full decoded
    /// names while the grid itself draws the abbreviated ones.
    fn single_grid_x_shift(&self) -> i64 {
        let subject = self.single_subject();
        let points: Vec<&ChartPoint> = self.render_points(subject);
        let show_oob = self.options.show_out_of_bounds;
        let gauquelin_count = points
            .iter()
            .filter(|point| point.gauquelin_sector.is_some())
            .count();
        let (n, column_width, thresholds) = if gauquelin_count > 0 {
            if gauquelin_count <= GAUQUELIN_MAX_ROWS {
                return 0;
            }
            let width =
                gauquelin_column_width(gauquelin_grid_carries_oob_badges(&points, show_oob));
            (
                gauquelin_count,
                width,
                gauquelin_grid_thresholds(gauquelin_count),
            )
        } else {
            let n = points.len();
            if n <= SECOND_COLUMN_THRESHOLD {
                return 0;
            }
            let decoded: Vec<String> = points
                .iter()
                .map(|point| decode_grid_point_name(self.translator(), &point.name))
                .collect();
            let width = planet_grid_column_width(&decoded, show_oob);
            (
                n,
                width,
                select_planet_grid_thresholds(self.single_data().chart_type, n),
            )
        };
        let thresholds = [thresholds.0, thresholds.1, thresholds.2];
        let num_columns = match super::geometry_state::column_count_by(|index| {
            Ok::<_, std::convert::Infallible>(n <= thresholds[index])
        }) {
            Ok(value) => value,
            Err(never) => match never {},
        };
        if num_columns <= 1 {
            return 0;
        }
        // Wheel right edge (translate-x 100 + diameter) plus the minimum gap.
        let wheel_right = 100.0 + 2.0 * MAIN_RADIUS;
        let gap = 20.0;
        let leftmost = MAIN_PLANET_GRID_X as f64 - (num_columns - 1) as f64 * column_width as f64;
        ((wheel_right + gap - leftmost) as i64).max(0)
    }

    /// Grown single-wheel canvas of this chart: height plus group offsets.
    ///
    /// Port of the single-wheel arm of
    /// `ChartDrawer._apply_dynamic_height_adjustment` via
    /// [`single_canvas_layout`]. (`_adjust_height_for_extended_aspect_columns`
    /// returns early on single wheels, so there is no second pass.)
    pub(super) fn single_grown_layout(&self) -> SingleCanvasLayout {
        single_canvas_layout(self.single_active_count())
    }

    /// Horizontal grid shift honoring the auto-size policy.
    ///
    /// Port of `_configure_dimensions_and_geometry`: fixed-width charts
    /// (`auto_size` off) keep the preset dimensions, so the shift stays 0.
    pub(super) fn effective_grid_x_shift(&self) -> i64 {
        if self.options.auto_size {
            self.single_grid_x_shift()
        } else {
            0
        }
    }

    /// Auto-sized single-wheel canvas width of this chart.
    ///
    /// Port of `_update_width_to_content` over the single-wheel arm of
    /// `_estimate_required_width_full` ([`single_required_width`]) floored
    /// by the inherited `get_minimum_width` ([`single_minimum_width`]).
    /// Renderers call this only when `auto_size` is on (mirroring the
    /// source's `if self.auto_size` gate); fixed-width charts keep the
    /// initial [`NATAL_CHART_WIDTH`](crate::rendering::charts::NATAL_CHART_WIDTH).
    pub(super) fn single_canvas_width(
        &self,
        grid_shift: i64,
    ) -> Result<i64, crate::rendering::aspect_grids::AspectListError> {
        let subject = self.single_subject();
        let points: Vec<&ChartPoint> = self.render_points(subject);
        let gauquelin_column = if points.iter().any(|point| point.gauquelin_sector.is_some()) {
            Some(gauquelin_column_width(gauquelin_grid_carries_oob_badges(
                &points,
                self.options.show_out_of_bounds,
            )))
        } else {
            None
        };
        let required = single_required_width(
            self.single_active_count().max(1),
            grid_shift,
            MAIN_RADIUS,
            gauquelin_column,
            self.options.padding,
        )?;
        let minimum = single_minimum_width(100.0 + 2.0 * MAIN_RADIUS + self.options.padding as f64);
        Ok(required.max(minimum))
    }

    /// Radii triple for the active classic layout.
    pub(super) fn classic_radii(&self) -> (f64, f64, f64) {
        if self.options.external_view && self.single_data().chart_type == ChartType::Natal {
            (
                EXTERNAL_VIEW_FIRST_CIRCLE,
                EXTERNAL_VIEW_SECOND_CIRCLE,
                EXTERNAL_VIEW_THIRD_CIRCLE,
            )
        } else {
            (
                SINGLE_WHEEL_FIRST_CIRCLE,
                SINGLE_WHEEL_SECOND_CIRCLE,
                SINGLE_WHEEL_THIRD_CIRCLE,
            )
        }
    }
}
