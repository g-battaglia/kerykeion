//! Chart drawer house tables implementation.

use super::ChartDrawer;
use super::drawer::truncate_first_word;
use super::{
    AstrologicalPoint, ChartType, HOUSE_COMPARISON_GRID_X_FIRST, HOUSE_COMPARISON_GRID_X_SECOND,
    HashSet, HouseComparisonFactory, TRANSIT_HOUSE_COMPARISON_X, cusp_comparison_grid_origins,
    draw_cusp_comparison_grid, draw_house_comparison_grid, draw_single_cusp_comparison_grid,
    draw_single_house_comparison_grid, house_comparison_extents, house_comparison_grid_width,
    single_cusp_comparison_grid_origin,
};
use crate::rendering::aspect_grids::AspectListError as Error;
use crate::rendering::side_grids::ComparisonGridOptions;

impl<'a> ChartDrawer<'a> {
    /// Estimated width of one house-comparison grid in the current locale.
    ///
    /// Port of `ChartDrawer._estimate_house_comparison_grid_width` over this
    /// chart's display names; the locale math lives in
    /// [`house_comparison_grid_width`]. The title bid reads the translated
    /// `"house_position_comparison"` label, like the source.
    fn estimate_house_comparison_grid_width(
        &self,
        column_labels: &[String],
        include_radix_column: bool,
        include_title: bool,
        minimum_width: f64,
    ) -> Result<i64, Error> {
        house_comparison_grid_width(
            column_labels,
            include_radix_column,
            include_title,
            minimum_width,
            &self.dual_active_point_display_names(),
            &self.translate("house_position_comparison", "House Position Comparison"),
        )
    }

    /// X origins of the two dual cusp-comparison grids.
    ///
    /// Port of `ChartDrawer._cusp_comparison_grid_origins`: past the wider
    /// of the two house-comparison grids plus [`CUSP_COMPARISON_GRID_GAP`](crate::rendering::charts::CUSP_COMPARISON_GRID_GAP),
    /// the second one stride ([`CUSP_COMPARISON_GRID_STRIDE`](crate::rendering::charts::CUSP_COMPARISON_GRID_STRIDE)) further.
    /// Deriving the origin from the same grid constants keeps the cusp
    /// block clear of the house tables it once overlapped.
    fn cusp_comparison_grid_origins(
        &self,
        first_columns: &[String],
        second_columns: &[String],
    ) -> Result<(i64, i64), Error> {
        cusp_comparison_grid_origins(
            self.estimate_house_comparison_grid_width(first_columns, true, true, 250.0)? as f64,
            self.estimate_house_comparison_grid_width(second_columns, true, false, 250.0)? as f64,
        )
    }

    /// X origin of the single cusp-comparison grid.
    ///
    /// Port of `ChartDrawer._single_cusp_comparison_grid_origin`: past the
    /// single house grid (sized by the estimator with the 170 px floor)
    /// plus [`SINGLE_CUSP_COMPARISON_GRID_GAP`](crate::rendering::charts::SINGLE_CUSP_COMPARISON_GRID_GAP).
    fn single_cusp_comparison_grid_origin(&self, column_labels: &[String]) -> Result<i64, Error> {
        single_cusp_comparison_grid_origin(self.estimate_house_comparison_grid_width(
            column_labels,
            false,
            true,
            170.0,
        )? as f64)
    }

    /// `makeHouseComparisonGrid` for Transit/Synastry/Progression/DualReturnChart.
    ///
    /// Port of `TransitChartRenderer.setup_house_comparison` /
    /// `SynastryChartRenderer.setup_house_comparison` /
    /// `DualReturnChartRenderer.setup_house_comparison`: blank unless at
    /// least one comparison switch is on, otherwise the single outer-wheel
    /// table(s) for Transit-like charts or the dual tables for Synastry and
    /// DualReturnChart — the latter pairing the translated `"Natal"` and
    /// generic `"Return"` words (not truncated subject names, and not the
    /// specific return label) with the `"Return Cusp"` owner label on its
    /// second cusp table — each followed by its cusp table(s) at the
    /// estimator-driven origins. The Progression renderer inherits the
    /// Transit arm with its own comparison labels (`"Progressed Point"` /
    /// `"Progressed Cusp"`), all resolved through the drawer translator.
    /// The comparison itself is
    /// recomputed from both subjects over the chart's resolved active
    /// points, like the source factory call; configuration/frame failures retain their existing application category
    /// and causal source instead of producing an empty comparison.
    ///
    /// # Errors
    ///
    /// Returns original factory failures and checked comparison text/layout errors.
    pub(super) fn dual_house_comparison(&self) -> Result<String, Error> {
        if !(self.options.show_house_position_comparison
            || self.options.show_cusp_position_comparison)
        {
            return Ok(String::new());
        }
        let dual = self.dual_data();
        let active: Vec<AstrologicalPoint> = dual
            .active_points
            .iter()
            .filter_map(|name| name.parse().ok())
            .collect();
        let comparison =
            HouseComparisonFactory::new(dual.first_subject, dual.second_subject, Some(active))
                .and_then(|factory| factory.get_house_comparison())
                .map_err(Error::Application)?;
        let active_set: HashSet<String> = dual.active_points.iter().cloned().collect();
        let ink = "var(--kerykeion-color-neutral-content)";
        let house_title = self.translate("house_position_comparison", "House Position Comparison");
        let cusp_title = self.translate("cusp_position_comparison", "Cusp Position Comparison");
        let point_word = self.translate("point", "Point");
        let cusp_word = self.translate("cusp", "Cusp");
        let house_word = self.translate("house", "House");
        if dual.chart_type == ChartType::Transit || dual.chart_type == ChartType::Progression {
            let point_label = self.dual_comparison_point_label();
            let cusp_label = self.dual_comparison_cusp_label();
            let house_position = self.translate("house_position", "House Position");
            let natal_house = self.translate("natal_house", "Natal House");
            let mut svg = String::new();
            if self.options.show_house_position_comparison {
                svg.push_str(&draw_single_house_comparison_grid(
                    &comparison,
                    &active_set,
                    ComparisonGridOptions {
                        owner_subject_number: 2,
                        text_color: ink,
                        title: &house_title,
                        x_position: TRANSIT_HOUSE_COMPARISON_X,
                        y_position: 0,
                    },
                    &point_label,
                    &house_position,
                    self.translator(),
                )?);
            }
            if self.options.show_cusp_position_comparison {
                let cusp_x = if self.options.show_house_position_comparison {
                    self.single_cusp_comparison_grid_origin(&[
                        point_label.clone(),
                        house_position.clone(),
                    ])?
                } else {
                    TRANSIT_HOUSE_COMPARISON_X
                };
                svg.push_str(&draw_single_cusp_comparison_grid(
                    &comparison,
                    ComparisonGridOptions {
                        owner_subject_number: 2,
                        text_color: ink,
                        title: &cusp_title,
                        x_position: cusp_x,
                        y_position: 0,
                    },
                    &cusp_label,
                    &natal_house,
                )?);
            }
            Ok(svg)
        } else if dual.chart_type == ChartType::DualReturnChart {
            // The source pairs the generic translated "Return" word here —
            // not the specific return label the outer-wheel header and the
            // width estimator use — plus the translated "Natal" word.
            let natal = self.translate("Natal", "Natal");
            let ret = self.translate("Return", "Return");
            let return_cusp = self.translate("return_cusp", "Return Cusp");
            let mut svg = String::new();
            if self.options.show_house_position_comparison {
                svg.push_str(&draw_house_comparison_grid(
                    &comparison,
                    &active_set,
                    ComparisonGridOptions {
                        owner_subject_number: 1,
                        text_color: ink,
                        title: &house_title,
                        x_position: HOUSE_COMPARISON_GRID_X_FIRST,
                        y_position: 0,
                    },
                    &format!("{natal} {point_word}"),
                    [&natal, &ret],
                    self.translator(),
                )?);
                svg.push_str(&draw_house_comparison_grid(
                    &comparison,
                    &active_set,
                    ComparisonGridOptions {
                        owner_subject_number: 2,
                        text_color: ink,
                        title: "",
                        x_position: HOUSE_COMPARISON_GRID_X_SECOND,
                        y_position: 0,
                    },
                    &point_word,
                    [&ret, &natal],
                    self.translator(),
                )?);
            }
            if self.options.show_cusp_position_comparison {
                let (first_x, second_x) = if self.options.show_house_position_comparison {
                    self.cusp_comparison_grid_origins(
                        &[format!("{natal} {point_word}"), natal.clone(), ret.clone()],
                        &[format!("{ret} {point_word}"), ret.clone(), natal.clone()],
                    )?
                } else {
                    (
                        HOUSE_COMPARISON_GRID_X_FIRST,
                        HOUSE_COMPARISON_GRID_X_SECOND,
                    )
                };
                svg.push_str(&draw_cusp_comparison_grid(
                    &comparison,
                    ComparisonGridOptions {
                        owner_subject_number: 1,
                        text_color: ink,
                        title: &cusp_title,
                        x_position: first_x,
                        y_position: 0,
                    },
                    &format!("{natal} {cusp_word}"),
                    &format!("{ret} {house_word}"),
                )?);
                svg.push_str(&draw_cusp_comparison_grid(
                    &comparison,
                    ComparisonGridOptions {
                        owner_subject_number: 2,
                        text_color: ink,
                        title: "",
                        x_position: second_x,
                        y_position: 0,
                    },
                    &return_cusp,
                    &format!("{natal} {house_word}"),
                )?);
            }
            Ok(svg)
        } else {
            let first_label = truncate_first_word(dual.first_subject.name(), 8);
            let second_label = truncate_first_word(dual.second_subject.name(), 8);
            let mut svg = String::new();
            if self.options.show_house_position_comparison {
                svg.push_str(&draw_house_comparison_grid(
                    &comparison,
                    &active_set,
                    ComparisonGridOptions {
                        owner_subject_number: 1,
                        text_color: ink,
                        title: &house_title,
                        x_position: HOUSE_COMPARISON_GRID_X_FIRST,
                        y_position: 0,
                    },
                    &format!("{first_label} {point_word}"),
                    [&first_label, &second_label],
                    self.translator(),
                )?);
                svg.push_str(&draw_house_comparison_grid(
                    &comparison,
                    &active_set,
                    ComparisonGridOptions {
                        owner_subject_number: 2,
                        text_color: ink,
                        title: "",
                        x_position: HOUSE_COMPARISON_GRID_X_SECOND,
                        y_position: 0,
                    },
                    &format!("{second_label} {point_word}"),
                    [&second_label, &first_label],
                    self.translator(),
                )?);
            }
            if self.options.show_cusp_position_comparison {
                let (first_x, second_x) = if self.options.show_house_position_comparison {
                    self.cusp_comparison_grid_origins(
                        &[
                            format!("{first_label} {point_word}"),
                            first_label.clone(),
                            second_label.clone(),
                        ],
                        &[
                            format!("{second_label} {point_word}"),
                            second_label.clone(),
                            first_label.clone(),
                        ],
                    )?
                } else {
                    (
                        HOUSE_COMPARISON_GRID_X_FIRST,
                        HOUSE_COMPARISON_GRID_X_SECOND,
                    )
                };
                svg.push_str(&draw_cusp_comparison_grid(
                    &comparison,
                    ComparisonGridOptions {
                        owner_subject_number: 1,
                        text_color: ink,
                        title: &cusp_title,
                        x_position: first_x,
                        y_position: 0,
                    },
                    &format!("{first_label} {cusp_word}"),
                    &format!("{second_label} {house_word}"),
                )?);
                svg.push_str(&draw_cusp_comparison_grid(
                    &comparison,
                    ComparisonGridOptions {
                        owner_subject_number: 2,
                        text_color: ink,
                        title: "",
                        x_position: second_x,
                        y_position: 0,
                    },
                    &format!("{second_label} {cusp_word}"),
                    &format!("{first_label} {house_word}"),
                )?);
            }
            Ok(svg)
        }
    }

    /// Right edges of the comparison block for canvas auto-sizing.
    ///
    /// Port of the comparison remainder of
    /// `ChartDrawer._estimate_required_width_full`: Synastry contributes
    /// both house grids plus the cusp block when shown, DualReturnChart
    /// the same shape with the fixed `"Natal"` + return labels,
    /// Transit-like
    /// charts the single grid plus its cusp block; empty when both switches are off.
    /// The caller applies the drawer's padding once to the rightmost edge.
    ///
    /// These edges affect automatic sizing only. Fixed-width charts use
    /// the chart-kind preset, or the full-width preset when both comparison
    /// grids are hidden.
    pub(super) fn dual_house_comparison_extents(&self) -> Result<Vec<f64>, Error> {
        let dual = self.dual_data();
        if dual.chart_type == ChartType::DualReturnChart {
            // The estimator reads the *specific* translated return label
            // (source `_estimate_required_width_full` resolves
            // `return_label_keys`), while the rendered comparison tables
            // pair the generic translated "Return" word — both preserved.
            return house_comparison_extents(
                dual.chart_type,
                self.options.show_house_position_comparison,
                self.options.show_cusp_position_comparison,
                &self.translate("Natal", "Natal"),
                &self.dual_return_label(),
                &self.dual_active_point_display_names(),
                self.translator(),
            );
        }
        house_comparison_extents(
            dual.chart_type,
            self.options.show_house_position_comparison,
            self.options.show_cusp_position_comparison,
            dual.first_subject.name(),
            dual.second_subject.name(),
            &self.dual_active_point_display_names(),
            self.translator(),
        )
    }
}
