//! Chart drawer grids implementation.

use super::ChartDrawer;
use super::drawer::truncate_name_ellipsis;
use super::{
    AspectGridLayout, AspectSettings, ChartPoint, ChartType, DoubleChartAspectGridType,
    GAUQUELIN_X_NUDGE, HOUSE_GRID_Y, MAIN_PLANET_GRID_X, PLANET_GRID_Y, RightPanelAspectParams,
    SECONDARY_PLANET_GRID_X, TRANSIT_ASPECT_GRID_X, TRANSIT_ASPECT_GRID_Y,
    TransitAspectListOptions, draw_aspect_grid_with_ids, draw_gauquelin_unified_grid,
    draw_main_house_grid, draw_main_planet_grid, draw_secondary_house_grid,
    draw_secondary_planet_grid, draw_transit_aspect_list_with_settings, main_house_grid_x,
    main_house_grid_x_shifted, secondary_house_grid_x, synastry_right_panel_grid_origin,
    transit_right_panel_grid_origin,
};
use crate::rendering::side_grids::PlanetGridOptions;

impl<'a> ChartDrawer<'a> {
    /// Triangular aspect grid for the single-wheel chart at the given
    /// bottom-left origin.
    ///
    /// Port of `ChartDrawer._setup_single_chart_aspects` (grid half; the
    /// aspect lines ship with [`draw_all_aspect_lines`](crate::rendering::charts::draw_all_aspect_lines)).
    pub(super) fn single_aspect_grid(&self, x_start: i32, y_start: i32) -> String {
        let planets = self.grid_planets();
        let settings = self.aspect_grid_settings();
        draw_aspect_grid_with_ids(
            &self.chart_color("paper_0"),
            &planets,
            self.single_aspects(),
            AspectGridLayout::Triangular {
                x: x_start.into(),
                y: y_start.into(),
            },
            Some(AspectSettings::Palette(settings)),
            Some(&self.grid_setting_ids()),
        )
    }

    /// Rectangular transit aspect grid of the dual chart at the table-mode
    /// origin (`550, 450`), over the union of both subjects' rows.
    ///
    /// Port of `TransitChartRenderer.setup_aspects` /
    /// `SynastryChartRenderer.setup_aspects` (table arms outside right-panel
    /// mode; both anchor at the same origin). Aspect lines ship separately
    /// on the `r − 160` ring.
    pub(super) fn dual_aspect_grid(&self) -> String {
        let dual = self.dual_data();
        let planets = self.dual_aspect_grid_planets();
        let settings = self.dual_aspect_settings();
        draw_aspect_grid_with_ids(
            &self.chart_color("paper_0"),
            &planets,
            dual.aspects,
            AspectGridLayout::Rectangular {
                x: TRANSIT_ASPECT_GRID_X.into(),
                y: TRANSIT_ASPECT_GRID_Y.into(),
                cell_size: 14,
            },
            Some(AspectSettings::Palette(settings)),
            Some(&self.grid_setting_ids()),
        )
    }

    /// Rectangular transit aspect grid parked in the right-side panel.
    ///
    /// Port of the `setup_aspects` table arms in right-panel mode: Transit
    /// (and the Progression renderer inheriting its aspects arm) hangs the
    /// grid off the panel origin
    /// ([`transit_right_panel_grid_origin`]), Synastry aligns its top near
    /// the chart title ([`synastry_right_panel_grid_origin`]) — and
    /// DualReturnChart shares the Synastry formula (`target_top -
    /// aspect_list + grid_total_h` off the same title-anchored top);
    /// all three read the union rows of [`ChartDrawer::dual_aspect_grid_planets`].
    fn dual_aspect_grid_right_panel(&self, panel: &RightPanelAspectParams) -> String {
        let dual = self.dual_data();
        let rows = self.dual_aspect_grid_planets();
        let settings = self.dual_aspect_settings();
        let (grid_x, grid_y) = match dual.chart_type {
            ChartType::Transit | ChartType::Progression => {
                transit_right_panel_grid_origin(panel.x_offset, panel.y_offset, rows.len())
            }
            _ => synastry_right_panel_grid_origin(
                panel.x_offset,
                self.dual_panel_aspect_list_y(),
                self.dual_panel_title_y(),
                rows.len(),
            ),
        };
        draw_aspect_grid_with_ids(
            &self.chart_color("paper_0"),
            &rows,
            dual.aspects,
            AspectGridLayout::Rectangular {
                x: grid_x.into(),
                y: grid_y.into(),
                cell_size: 14,
            },
            Some(AspectSettings::Palette(settings)),
            Some(&self.grid_setting_ids()),
        )
    }

    /// Multi-column aspect list of the dual chart at the default origin
    /// (`565, 273`, 14 rows per column, grown chart height).
    ///
    /// Port of the `setup_aspects` list arms outside right-panel mode: the
    /// call passes only `chart_height` (the grown canvas height — dynamic
    /// growth lives in [`dual_canvas_layout`](crate::rendering::charts::dual_canvas_layout)) plus the DualReturnChart
    /// seven-column wrap (every other renderer keeps the six-column
    /// source default).
    pub(super) fn dual_aspect_list(
        &self,
        chart_height: f64,
    ) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
        let dual = self.dual_data();
        let settings = self.dual_aspect_settings();
        draw_transit_aspect_list_with_settings(
            &self.dual_aspect_list_title(),
            dual.aspects,
            AspectSettings::Palette(settings),
            &TransitAspectListOptions {
                chart_height: Some(chart_height),
                max_columns: self.dual_aspect_list_max_columns(),
                ..TransitAspectListOptions::default()
            },
        )
    }

    /// Multi-column aspect list parked in the right-side panel.
    ///
    /// Port of the `setup_aspects` list arms in right-panel mode: column
    /// geometry and group origin come from
    /// [`right_panel_aspect_params`](crate::rendering::charts::right_panel_aspect_params), the height from the grown canvas.
    fn dual_aspect_list_right_panel(
        &self,
        panel: &RightPanelAspectParams,
        chart_height: f64,
    ) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
        let dual = self.dual_data();
        let settings = self.dual_aspect_settings();
        draw_transit_aspect_list_with_settings(
            &self.dual_aspect_list_title(),
            dual.aspects,
            AspectSettings::Palette(settings),
            &TransitAspectListOptions {
                aspects_per_column: panel.aspects_per_column,
                column_width: panel.column_width,
                line_height: panel.line_height,
                max_columns: self.dual_aspect_list_max_columns(),
                chart_height: Some(chart_height),
                x_offset: panel.x_offset,
                y_offset: panel.y_offset,
            },
        )
    }

    /// The dual aspect template keys (`makeAspectGrid`,
    /// `makeDoubleChartAspectList`) for the configured panel shape.
    ///
    /// Both modes blank `makeAspectGrid` (the triangular single-wheel grid
    /// never appears on dual charts) and draw the aspect lines separately
    /// on the `r − 160` ring. In right-panel mode the panel moves into the
    /// full-height right-side group: list columns take the
    /// [`right_panel_aspect_params`](crate::rendering::charts::right_panel_aspect_params) geometry, the table parks at the
    /// per-type origin ([`transit_right_panel_grid_origin`] /
    /// [`synastry_right_panel_grid_origin`]).
    pub(super) fn dual_aspect_section(
        &self,
        panel: &RightPanelAspectParams,
        chart_height: f64,
    ) -> Result<(String, String), crate::rendering::aspect_grids::AspectListError> {
        if self.is_dual_right_panel_mode() {
            return Ok(match self.options.double_chart_aspect_grid_type {
                DoubleChartAspectGridType::Table => {
                    (String::new(), self.dual_aspect_grid_right_panel(panel))
                }
                DoubleChartAspectGridType::List => (
                    String::new(),
                    self.dual_aspect_list_right_panel(panel, chart_height)?,
                ),
            });
        }
        Ok(match self.options.double_chart_aspect_grid_type {
            DoubleChartAspectGridType::Table => (String::new(), self.dual_aspect_grid()),
            DoubleChartAspectGridType::List => {
                (String::new(), self.dual_aspect_list(chart_height)?)
            }
        })
    }

    /// Transit/Synastry/Progression/DualReturnChart `setup_grids` arms: side tables and lunar disc.
    ///
    /// Port of `TransitChartRenderer.setup_grids` /
    /// `SynastryChartRenderer.setup_grids` /
    /// `DualReturnChartRenderer.setup_grids` (grid half only; the wheel layers
    /// render inline in [`render_dual_full`](ChartDrawer::render_dual_full)).
    /// The Progression renderer inherits the Transit arm, so it shares the
    /// Transit branches below with only its outer-wheel label differing:
    ///
    /// - the main houses grid chains past the main planet grid
    ///   ([`main_house_grid_x`]), blanked when a first-subject point
    ///   carries a Gauquelin sector (the shared `_setup_main_houses_grid`
    ///   arm — the houses table has no sector form, and dual wheels never
    ///   draw the single-wheel unified table in its place);
    /// - Transit-like charts render no secondary houses grid; Synastry and
    ///   DualReturnChart chain it past their planet grid
    ///   ([`secondary_house_grid_x`]);
    /// - the main planet grid is titled `"{first} (Inner Wheel)"`, the
    ///   secondary `"{outer} (Outer Wheel)"` (Transit names the outer wheel
    ///   `Transit`, Progression `Progression`, DualReturnChart the return
    ///   label; Synastry truncates both names at 18 chars);
    /// - Transit-like charts and DualReturnChart draw the second subject's
    ///   lunar-phase disc (`d.geolat` is the second-moment latitude);
    ///   Synastry draws none.
    ///
    /// Text renders in the drawer's `paper_0` chart color (source
    /// `chart_colors_settings["paper_0"]`); grid titles, wheel
    /// labels and point names resolve through the drawer [`Translator`](crate::rendering::charts::Translator).
    /// A non-finite elongation cannot arise
    /// from the subject factory, so a hand-built one degrades to a blank
    /// disc here rather than failing the whole chart.
    ///
    /// Gauquelin contract: dual wheels never draw the unified table or the
    /// 36-sector ring (every dual `setup_grids` renderer draws the main
    /// planet grid directly and blanks `makeGauquelinSectors`), while the
    /// shared `_setup_main_houses_grid` arm still blanks the main houses
    /// grid when a first-subject point carries a sector. The required-width
    /// estimate needs no sector arm either: the unified table peaks at
    /// `645 + 246 = 891` but the secondary planet grid always contributes
    /// `910 + 80 = 990` (proven equal on Transit/Synastry stubs with and
    /// without sectors).
    ///
    /// # Errors
    ///
    /// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
    /// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
    /// Original selection gates retain paths that do not format degrees.
    pub(super) fn dual_side_grids(
        &self,
    ) -> std::result::Result<
        (String, String, String, String, String),
        crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
    > {
        let dual = self.dual_data();
        let chart_type = dual.chart_type;
        let first_points: Vec<&ChartPoint> = self.render_points(dual.first_subject);
        let second_points: Vec<&ChartPoint> = self.render_points(dual.second_subject);
        let first_houses = dual.first_subject.houses();
        let second_houses = dual.second_subject.houses();
        let show_oob = self.options.show_out_of_bounds;
        let ink_owned = self.chart_color("paper_0");
        let ink = ink_owned.as_str();
        // Dual wheels never draw the unified Gauquelin table: every dual
        // `setup_grids` renderer (`Transit` / `Synastry` / `Progression` /
        // `DualReturnChart`) draws the main planet grid directly and blanks
        // `makeGauquelinSectors`, while the shared `_setup_main_houses_grid`
        // still blanks the main houses grid when a first-subject point
        // carries a sector. The main planet grid below therefore always
        // renders (a pre-existing port blanked it alongside the houses
        // grid); only `main_houses` keeps the sector gate.
        let gauquelin = first_points
            .iter()
            .any(|point| point.gauquelin_sector.is_some());
        let cusp_label = self.translate("cusp", "Cusp");
        let main_houses = if gauquelin {
            String::new()
        } else {
            draw_main_house_grid(
                &first_houses,
                &cusp_label,
                ink,
                main_house_grid_x(&first_points, show_oob, &cusp_label)?,
                HOUSE_GRID_Y,
            )?
        };
        let inner_wheel = self.translate("inner_wheel", "Inner Wheel");
        let outer_wheel = self.translate("outer_wheel", "Outer Wheel");
        let (first_title, second_title) =
            if chart_type == ChartType::Transit || chart_type == ChartType::Progression {
                (
                    format!(
                        "{0} ({inner_wheel})",
                        truncate_name_ellipsis(dual.first_subject.name(), 50)
                    ),
                    format!("{} ({outer_wheel})", self.dual_outer_wheel_label()),
                )
            } else if chart_type == ChartType::DualReturnChart {
                (
                    format!(
                        "{0} ({inner_wheel})",
                        truncate_name_ellipsis(dual.first_subject.name(), 50)
                    ),
                    format!("{} ({outer_wheel})", self.dual_return_label()),
                )
            } else {
                (
                    format!(
                        "{0} ({inner_wheel})",
                        truncate_name_ellipsis(dual.first_subject.name(), 18)
                    ),
                    format!(
                        "{0} ({outer_wheel})",
                        truncate_name_ellipsis(dual.second_subject.name(), 18)
                    ),
                )
            };
        let main_planets = draw_main_planet_grid(
            &first_points,
            PlanetGridOptions {
                title: "",
                subject_name: &first_title,
                chart_type,
                text_color: ink,
                x_position: MAIN_PLANET_GRID_X,
                y_position: PLANET_GRID_Y,
                show_out_of_bounds: show_oob,
            },
            self.translator(),
        )?;
        let second_planets = draw_secondary_planet_grid(
            &second_points,
            PlanetGridOptions {
                title: "",
                subject_name: &second_title,
                chart_type,
                text_color: ink,
                x_position: SECONDARY_PLANET_GRID_X,
                y_position: PLANET_GRID_Y,
                show_out_of_bounds: show_oob,
            },
            self.translator(),
        )?;
        let second_cusp_label = self.translate("cusp", "Cusp");
        let second_houses =
            if chart_type == ChartType::Synastry || chart_type == ChartType::DualReturnChart {
                draw_secondary_house_grid(
                    &second_houses,
                    &second_cusp_label,
                    ink,
                    secondary_house_grid_x(&second_points, show_oob, &second_cusp_label)?,
                    HOUSE_GRID_Y,
                )?
            } else {
                String::new()
            };
        let lunar = if chart_type == ChartType::Synastry {
            String::new()
        } else {
            // The legacy lunar helper ignores latitude; invoke its same native
            // render owner directly rather than fabricate optional metadata.
            match dual.second_subject.lunar_phase() {
                Some(phase) => crate::rendering::side_grids::moon_phase::native_render(
                    phase.degrees_between_s_m,
                )
                .unwrap_or_default(),
                None => String::new(),
            }
        };
        Ok((
            main_planets,
            second_planets,
            main_houses,
            second_houses,
            lunar,
        ))
    }

    /// Natal/Composite/SingleReturnChart `setup_grids` arms: side tables and lunar disc.
    ///
    /// Port of `NatalChartRenderer.setup_grids` /
    /// `CompositeChartRenderer.setup_grids` /
    /// `SingleReturnChartRenderer.setup_grids` (grid half only; the wheel
    /// layers render inline in [`render_full`](ChartDrawer::render_full)):
    ///
    /// - the main houses grid chains past the main planet grid
    ///   ([`main_house_grid_x_shifted`]), blanked when a Gauquelin sector is
    ///   present (the unified grid replaces both tables);
    /// - the main planet grid carries the source title/subject pair
    ///   (`"Points for"` plus the subject name, `"first & second"` for
    ///   composites) — single-wheel charts print no header
    ///   (`DOUBLE_CHART_TYPES` only), so the pair is structural;
    /// - Natal and SingleReturnChart draw the subject's lunar-phase disc
    ///   (a hand-built subject without phase data degrades to a blank disc
    ///   rather than failing the whole chart); Composite draws none, like
    ///   the source (`makeLunarPhase` is unconditionally `""` there).
    ///
    /// Text renders in the classic `paper_0` ink (`"#000000"`); grid
    /// titles and point names resolve through the drawer [`Translator`](crate::rendering::charts::Translator)
    /// (source `setup_grids` over `self._translate` and the drawer's
    /// language model).
    ///
    /// # Errors
    ///
    /// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
    /// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
    /// Original selection gates retain paths that do not format degrees.
    pub(super) fn single_side_grids(
        &self,
    ) -> std::result::Result<
        (String, String, String),
        crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
    > {
        let single = self.single_data();
        let subject = &single.subject;
        let points: Vec<&ChartPoint> = self.render_points(subject);
        let houses = subject.houses();
        let show_oob = self.options.show_out_of_bounds;
        let shift = self.effective_grid_x_shift();
        let ink_owned = self.chart_color("paper_0");
        let ink = ink_owned.as_str();
        let gauquelin = self.single_gauquelin_active();
        let single_cusp_label = self.translate("cusp", "Cusp");
        let main_houses = if gauquelin {
            String::new()
        } else {
            draw_main_house_grid(
                &houses,
                &single_cusp_label,
                ink,
                main_house_grid_x_shifted(&points, show_oob, shift, &single_cusp_label)?,
                HOUSE_GRID_Y,
            )?
        };
        let title = self.translate("planets_and_house", "Points for");
        let (title, subject_name) = if single.chart_type == ChartType::Composite {
            let info = single
                .composite_info
                .as_ref()
                .expect("Composite wheels carry parents (checked in new())");
            (
                title,
                format!(
                    "{} {} {}",
                    info.first_subject().name,
                    self.translate("and_word", "&"),
                    info.second_subject().name
                ),
            )
        } else {
            (title, subject.name().to_owned())
        };
        let main_planets = if gauquelin {
            draw_gauquelin_unified_grid(
                &points,
                ink,
                MAIN_PLANET_GRID_X + shift + GAUQUELIN_X_NUDGE,
                PLANET_GRID_Y,
                show_oob,
                self.translator(),
            )?
        } else {
            draw_main_planet_grid(
                &points,
                PlanetGridOptions {
                    title: &title,
                    subject_name: &subject_name,
                    chart_type: single.chart_type,
                    text_color: ink,
                    x_position: MAIN_PLANET_GRID_X + shift,
                    y_position: PLANET_GRID_Y,
                    show_out_of_bounds: show_oob,
                },
                self.translator(),
            )?
        };
        let lunar = if single.chart_type == ChartType::Composite {
            String::new()
        } else {
            match subject.lunar_phase() {
                Some(phase) => crate::rendering::side_grids::moon_phase::native_render(
                    phase.degrees_between_s_m,
                )
                .unwrap_or_default(),
                None => String::new(),
            }
        };
        Ok((main_planets, main_houses, lunar))
    }
}
