//! Single- and dual-wheel field assembly for the built-in templates.
//!
//! Canvas metadata and palette defaults share the `presentation` owner. Each
//! wheel retains its own geometry, layout, information rows and escape/pack
//! switches. Final substitution and SVG metadata belong to `renderer::output`.

mod presentation;

use super::ChartDrawer;
use super::classic::{
    configured_circles, configured_house_sectors, configured_transit_ring, configured_zodiac_slices,
};
use super::wheel::{houses as house, layers, planets as planet};
use super::{
    ChartPoint, ChartStyle, ChartType, DualWidthInputs, ELEMENT_QUALITY_KEYS, HashMap, InfoOptions,
    MAIN_RADIUS, NATAL_CHART_WIDTH, RenderedChart, SINGLE_ASPECT_GRID_X, SINGLE_ASPECT_GRID_Y,
    classic_aspect_lines, draw_transit_ring_degree_steps, escape_svg_text,
    pack_single_bottom_block, right_panel_aspect_params, single_full_wheel_transform,
    wheel_growth_scale,
};
use crate::rendering::aspect_grids::AspectListError;
use crate::rendering::info_rows::{
    INFO_ROW_COUNT, composite_info_sections_with_lookup, dual_return_info_sections_with_lookup,
    natal_info_sections_with_lookup, progression_info_sections_with_lookup,
    single_return_info_sections_with_lookup, synastry_info_sections_with_score_view,
    transit_info_sections_with_lookup, zodiac_info_with_name_lookup,
};

struct InfoRowBlocks {
    top: [String; INFO_ROW_COUNT],
    bottom: [String; INFO_ROW_COUNT],
}

impl<'a> ChartDrawer<'a> {
    fn info_rows(&self) -> Result<InfoRowBlocks, AspectListError> {
        let options = InfoOptions {
            show_diurnality: self.options.show_diurnality,
            show_relationship_score: self.options.show_relationship_score,
            show_polar_fallback_note: self.options.show_polar_fallback_note,
            show_ayanamsa_value: self.options.show_ayanamsa_value,
        };
        let labels = self.translator();
        let lookup = self.sidereal_name_service.map(|service| service.0);
        if self.data.is_dual() {
            let dual = self.dual_data();
            let first = dual.first_subject;
            let second = dual.second_subject;
            let rows = match dual.chart_type {
                ChartType::Transit => {
                    transit_info_sections_with_lookup(first, second, &options, labels, lookup)
                }
                ChartType::Progression => {
                    progression_info_sections_with_lookup(first, second, &options, labels, lookup)
                }
                ChartType::DualReturnChart => dual_return_info_sections_with_lookup(
                    first,
                    second,
                    dual.second_return_type,
                    &options,
                    labels,
                    lookup,
                ),
                _ => synastry_info_sections_with_score_view(
                    first,
                    second,
                    dual.relationship_score,
                    &options,
                    labels,
                    lookup,
                ),
            }?;
            return Ok(InfoRowBlocks {
                top: rows.top,
                bottom: rows.bottom,
            });
        }
        let single = self.single_data();
        let subject = single.subject;
        let rows = match single.chart_type {
            ChartType::Natal => natal_info_sections_with_lookup(subject, &options, labels, lookup),
            ChartType::Composite => {
                let composite = single
                    .composite_info
                    .as_ref()
                    .expect("Composite wheels carry parents (checked in new())");
                composite_info_sections_with_lookup(
                    subject,
                    composite.first_subject().into(),
                    composite.second_subject().into(),
                    composite.is_diurnal(),
                    &options,
                    labels,
                    lookup,
                )
            }
            ChartType::SingleReturnChart => single_return_info_sections_with_lookup(
                subject,
                single.single_return_type,
                &options,
                labels,
                lookup,
            ),
            _ => unreachable!(
                "single wheels are Natal, Composite or SingleReturnChart (checked in new())"
            ),
        }?;
        Ok(InfoRowBlocks {
            top: rows.top,
            bottom: rows.bottom,
        })
    }

    /// Set up only the unescaped information rows for a staged renderer.
    ///
    /// Replaces the six top and six bottom rows in `fields` with the drawer's
    /// current info settings and attached name service.
    ///
    /// # Errors
    ///
    /// A display-name or row-formatting failure leaves `fields` untouched.
    pub fn set_renderer_info_rows(
        &self,
        fields: &mut HashMap<String, String>,
    ) -> Result<(), AspectListError> {
        let rows = self.info_rows()?;
        for (prefix, rows) in [("top_left", rows.top), ("bottom_left", rows.bottom)] {
            for (index, row) in rows.into_iter().enumerate() {
                fields.insert(format!("{prefix}_{index}"), row);
            }
        }
        Ok(())
    }

    /// Wheel and grid projections omit the row but still run its display
    /// service at the equivalent point in the full template preparation.
    pub(super) fn resolve_projected_info_row(&self) -> Result<(), AspectListError> {
        if let Some(service) = self.sidereal_name_service {
            zodiac_info_with_name_lookup(
                self.first_subject_fields(),
                self.second_subject_fields(),
                self.options.show_ayanamsa_value,
                self.translator(),
                Some(service.0),
            )?;
        }
        Ok(())
    }

    /// Prepare classic dual-wheel ring fragments for full and wheel-only SVG.
    ///
    /// Transit, Synastry, Progression and DualReturnChart share zodiac slices,
    /// the transit ring and degree steps, background and three structural
    /// circles at `r − 36`, `r − 72` and `r − 160` SVG pixels, both subjects'
    /// cusps, numbers, sectors and planets, and cross-chart aspect lines on
    /// the `r − 160` ring. Inner house cusps use truncated degrees; outer
    /// cusps retain their stored precision. Optional diagnostics replace only
    /// the planet-layout entry point, not its drawing policy.
    ///
    /// This method does not build aspect panels, house-comparison grids,
    /// information rows or a document. Those belong to dual payload assembly.
    ///
    /// # Errors
    ///
    /// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
    /// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
    /// Original selection gates retain paths that do not format degrees.
    pub(super) fn dual_classic_wheel_values(
        &self,
    ) -> std::result::Result<
        HashMap<String, String>,
        crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
    > {
        let dual = self.dual_data();
        let chart_type = dual.chart_type;
        let first = dual.first_subject;
        let second = dual.second_subject;
        let seventh = first
            .house(crate::foundation::enums::HouseName::SeventhHouse)
            .abs_pos;
        let first_houses = first.houses();
        let second_houses = second.houses();
        let house_numbers: Vec<u8> = (1..=12).collect();
        let first_points: Vec<&ChartPoint> = self.render_points(first);
        let second_points: Vec<&ChartPoint> = self.render_points(second);
        let first_settings = self.dual_point_settings(first);
        let second_settings = self.dual_point_settings(second);
        let axis_owned = self.axis_cusp_colors();
        let axis = [
            &axis_owned[0][..],
            &axis_owned[1][..],
            &axis_owned[2][..],
            &axis_owned[3][..],
        ];
        let first_cusps: Vec<f64> = first_houses.iter().map(|h| h.abs_pos).collect();
        let second_cusps: Vec<f64> = second_houses.iter().map(|h| h.abs_pos).collect();
        let mut values = HashMap::new();
        let mut sectors = configured_house_sectors(
            &first_cusps,
            [MAIN_RADIUS as i64, 72, 160],
            seventh,
            Some("0"),
            true,
        )?;
        sectors.push_str(&configured_house_sectors(
            &second_cusps,
            [MAIN_RADIUS as i64, 36, 72],
            seventh,
            Some("1"),
            false,
        )?);
        values.insert(
            "makeZodiac".to_owned(),
            configured_zodiac_slices(MAIN_RADIUS as i64, 36, seventh, true, |num| {
                self.chart_color(&format!("zodiac_bg_{num}"))
            }),
        );
        values.insert(
            "transitRing".to_owned(),
            configured_transit_ring(
                MAIN_RADIUS as i64,
                &self.chart_color("paper_1"),
                &self.chart_color("zodiac_transit_ring_3"),
            ),
        );
        values.insert(
            "degreeRing".to_owned(),
            draw_transit_ring_degree_steps(MAIN_RADIUS, seventh),
        );
        let [background_circle, first_circle, second_circle, third_circle] = configured_circles(
            MAIN_RADIUS as i64,
            [36, 72, 160],
            true,
            &self.chart_color("paper_1"),
            [
                &self.chart_color("zodiac_transit_ring_2"),
                &self.chart_color("zodiac_transit_ring_1"),
                &self.chart_color("zodiac_transit_ring_0"),
            ],
        );
        values.insert("background_circle".to_owned(), background_circle);
        values.insert("first_circle".to_owned(), first_circle);
        values.insert("second_circle".to_owned(), second_circle);
        values.insert("third_circle".to_owned(), third_circle);
        values.insert(
            "makeHouses".to_owned(),
            house::cusps(house::CuspInput {
                radius: MAIN_RADIUS,
                first: &first_houses,
                numbers: Some(&house_numbers),
                second: Some(&second_houses),
                standard: &self.chart_color("houses_radix_line"),
                transit: Some(&self.chart_color("houses_transit_line")),
                axis,
                c1: 72.0,
                c3: 160.0,
                kind: chart_type,
                external: self.options.external_view,
                seventh: None,
            })?,
        );
        values.insert("makeHouseSectors".to_owned(), sectors);
        values.insert("makeGauquelinSectors".to_owned(), String::new());
        let layout = planet::Layout {
            radius: MAIN_RADIUS,
            third: super::SINGLE_WHEEL_THIRD_CIRCLE,
            seventh,
            kind: chart_type,
            first_circle: None,
            external: self.options.external_view,
            show: self.options.show_degree_indicators,
            motion: self.options.show_motion_state,
        };
        let planets = if let Some(sink) = self.layout_diagnostics {
            layers::supplied_planets(
                layers::PlanetLayer {
                    points: &first_points,
                    settings: &self.classic_diagnostic_settings(first),
                    secondary: Some((&second_points, &self.classic_diagnostic_settings(second))),
                    layout,
                },
                Some(sink.0),
            )?
        } else {
            layers::draw_planets(layers::PlanetLayer {
                points: &first_points,
                settings: &first_settings,
                secondary: Some((&second_points, &second_settings)),
                layout,
            })?
        };
        values.insert("makePlanets".to_owned(), planets);
        values.insert(
            "makeAspects".to_owned(),
            classic_aspect_lines(
                MAIN_RADIUS,
                MAIN_RADIUS - 160.0,
                dual.aspects,
                &self.options.aspects_settings,
                seventh,
                self.options.show_aspect_icons,
                self.options.show_aspect_movement,
            )?,
        );
        Ok(values)
    }

    /// Prepare dual template text and the wheel translation in SVG pixels.
    ///
    /// Existing layout, aspect, grid, info and packing owners fill the same
    /// fields in their previous order. The checked drawer guarantees a dual
    /// chart; this performs no model preparation or final document emission.
    #[allow(clippy::cast_possible_truncation)]
    pub(super) fn dual_template_payload(
        &self,
        style: ChartStyle,
        custom_title: Option<&str>,
    ) -> Result<(HashMap<String, String>, f64), crate::rendering::aspect_grids::AspectListError>
    {
        self.dual_template_payload_text(style, custom_title, true, true)
    }

    /// Share raw/plain template text preparation before final live escaping.
    /// Existing typed callers select escaping; fragments/pixel policy is unchanged.
    pub(super) fn dual_template_payload_text(
        &self,
        style: ChartStyle,
        custom_title: Option<&str>,
        escape: bool,
        pack: bool,
    ) -> Result<(HashMap<String, String>, f64), crate::rendering::aspect_grids::AspectListError>
    {
        let plain = |value: &str| {
            if escape {
                escape_svg_text(value)
            } else {
                value.to_owned()
            }
        };
        let dual = self.dual_data();
        let chart_type = dual.chart_type;
        let right_panel = self.is_dual_right_panel_mode();
        let layout = self.dual_grown_layout();
        let height = layout.height;
        let offsets = layout.offsets;
        let panel = right_panel_aspect_params(
            height,
            offsets.aspect_list,
            offsets.title,
            if right_panel {
                self.dual_left_content_right_edge()?
            } else {
                0.0
            },
        );
        let (aspect_grid, aspect_list) = self.dual_aspect_section(&panel, height)?;
        let width = self.dual_canvas_width(height, panel)?;
        let height_int = height as i64;
        let title = self.dual_chart_title(custom_title)?;
        let description = self.dual_chart_description(&title);
        let mut values: HashMap<String, String> = HashMap::new();
        self.insert_template_canvas_fields(&mut values, width, height_int, height);
        // The dual wheel never scales (`_wheel_growth_scale` gates on
        // single wheels), so the transform is the rounded wheel offset —
        // `translate(100,50)` on the default canvas, exactly like the
        // source's `round()` formatting.
        let wheel_y = offsets.wheel.round() as i64;
        values.insert(
            "full_wheel_transform".to_owned(),
            format!("translate(100,{wheel_y})"),
        );
        // `ChartTemplateModel` types every `*_translate_y` as `int`, so the
        // float offsets coerce by truncation; the layout values are
        // integer-valued, making the cast exact.
        let translate = |value: f64| (value as i64).to_string();
        values.insert(
            "houses_and_planets_translate_y".to_owned(),
            translate(offsets.grid),
        );
        values.insert(
            "aspect_grid_translate_y".to_owned(),
            translate(offsets.aspect_grid),
        );
        values.insert(
            "aspect_list_translate_y".to_owned(),
            translate(offsets.aspect_list),
        );
        values.insert("title_translate_y".to_owned(), translate(offsets.title));
        values.insert(
            "elements_translate_y".to_owned(),
            translate(offsets.elements),
        );
        values.insert(
            "qualities_translate_y".to_owned(),
            translate(offsets.qualities),
        );
        // `lunar_phase_translate_y` / `bottom_left_translate_y` are written
        // by the packing pass below, once the rows and the disc are known.
        self.insert_template_palette(&mut values);

        // Info rows: Transit/Synastry/Progression/DualReturnChart `setup_info_sections` arms
        // through the drawer translator. The element/quality keys stay blank
        // on dual wheels — Transit clears them, Synastry never sets them
        // (the template dictionary defaults them to "").
        values.insert("stringTitle".to_owned(), plain(&title));
        values.insert("stringDescription".to_owned(), plain(&description));
        // Core's offline info keeps its usual preparation order. A live
        // lookup runs after classic layout diagnostics, before SVG composition.
        let mut info = self
            .sidereal_name_service
            .is_none()
            .then(|| self.info_rows())
            .transpose()?;
        // Element/quality panel: the source pre-fills the translated
        // statistics block for every chart, then the Transit renderer (and
        // Progression through it) blanks it via
        // `_clear_element_quality_strings` — so only Transit/Progression
        // wheels render blanks while Synastry keeps the combined
        // distributions and DualReturnChart the first subject's.
        if chart_type == ChartType::Transit || chart_type == ChartType::Progression {
            for key in ELEMENT_QUALITY_KEYS {
                values.insert(key.to_owned(), String::new());
            }
        } else {
            for (key, row) in &self.element_quality_rows {
                values.insert((*key).to_owned(), plain(row));
            }
        }
        // Bottom rows pack in the drawer pass below, once the lunar disc
        // is known; the escaped insertion happens there.

        // Wheel content per style. The side tables, aspect panel and info
        // rows below are style-independent (the source fills them through
        // the shared `setup_grids` / aspect passes); only the wheel ring
        // differs — modern injects the dual concentric rings into the
        // background-circle slot and blanks the classic ring plus both
        // hit-area overlays, exactly like the single-wheel modern arm (the
        // source injects `_generate_modern_content` there for every shape).
        match style {
            ChartStyle::Classic => {
                for (key, value) in self.dual_classic_wheel_values()? {
                    values.insert(key, value);
                }
            }
            ChartStyle::Modern => {
                self.emit_classic_layout_diagnostics()?;
                if info.is_none() {
                    info = Some(self.info_rows()?);
                }
                let modern = self.modern_dual_wheel_inner()?;
                let scale = (2.0 * MAIN_RADIUS) / 100.0;
                let wrapped = format!("<g transform=\"scale({scale:.4})\">\n{modern}\n</g>");
                values.insert("background_circle".to_owned(), wrapped);
                for key in [
                    "makeZodiac",
                    "first_circle",
                    "second_circle",
                    "third_circle",
                    "transitRing",
                    "degreeRing",
                    "makeHouses",
                    "makePlanets",
                    "makeAspects",
                    "makeHouseSectors",
                    "makeGauquelinSectors",
                ] {
                    values.insert(key.to_owned(), String::new());
                }
            }
        }
        let info = match info {
            Some(rows) => rows,
            None => self.info_rows()?,
        };
        for (index, row) in info.top.iter().enumerate() {
            values.insert(format!("top_left_{index}"), plain(row));
        }
        let mut bottom_rows = info.bottom;
        values.insert("makeAspectGrid".to_owned(), aspect_grid);
        values.insert("makeDoubleChartAspectList".to_owned(), aspect_list);
        let (main_planets, second_planets, main_houses_grid, second_houses_grid, lunar) =
            self.dual_side_grids()?;
        values.insert("makeMainPlanetGrid".to_owned(), main_planets);
        values.insert("makeSecondaryPlanetGrid".to_owned(), second_planets);
        values.insert("makeMainHousesGrid".to_owned(), main_houses_grid);
        values.insert("makeSecondaryHousesGrid".to_owned(), second_houses_grid);
        values.insert("makeLunarPhase".to_owned(), lunar.clone());
        values.insert(
            "makeHouseComparisonGrid".to_owned(),
            self.dual_house_comparison()?,
        );

        // Drawer packing pass: every renderer fills all six bottom rows,
        // blanks included, so the rows pack to the bottom and the block
        // translates derive from the filled rows, the disc and the grown
        // canvas offsets, exactly like the source's post-renderer block.
        // Dual wheels never take the Natal arm; the `elif filled` drift is
        // measured off the legacy last row with the disc-less 30 px reclaim.
        let (lunar_phase_y, bottom_left_y) = if pack {
            pack_single_bottom_block(
                chart_type,
                &mut bottom_rows,
                !lunar.is_empty(),
                offsets.lunar_phase,
                offsets.bottom_left,
            )
        } else {
            (offsets.lunar_phase as i64, offsets.bottom_left as i64)
        };
        for (i, row) in bottom_rows.iter().enumerate() {
            values.insert(format!("bottom_left_{i}"), plain(row));
        }
        values.insert(
            "lunar_phase_translate_y".to_owned(),
            lunar_phase_y.to_string(),
        );
        values.insert(
            "bottom_left_translate_y".to_owned(),
            bottom_left_y.to_string(),
        );

        Ok((values, wheel_y as f64))
    }

    /// Sizes all visible dual panels with the same right padding, or keeps the fixed preset.
    pub(super) fn dual_canvas_width(
        &self,
        height: f64,
        panel: super::RightPanelAspectParams,
    ) -> Result<i64, crate::rendering::aspect_grids::AspectListError> {
        let dual = self.dual_data();
        let chart_type = dual.chart_type;
        let mode = self.options.double_chart_aspect_grid_type;
        let right_panel = self.is_dual_right_panel_mode();
        let union_rows = self.dual_aspect_grid_planets().len();
        Ok(if self.options.auto_size {
            let padding = self.options.padding;
            let mut required = super::layout::dual_width_with_padding(
                DualWidthInputs {
                    chart_type,
                    mode,
                    right_panel,
                    union_rows,
                    aspect_count: dual.aspects.len(),
                    canvas_height: height,
                    panel,
                    main_radius: MAIN_RADIUS,
                },
                padding,
            )?;
            // House-comparison block: the source appends these extents before
            // the single `+ padding`, so `max` against the padded core width
            // with the padding added here is exact.
            for edge in self.dual_house_comparison_extents()? {
                required =
                    required.max(super::layout::checked_width_integer(edge + padding as f64)?);
            }
            let minimum = self.dual_minimum_width(100.0 + 2.0 * MAIN_RADIUS + padding as f64);
            required.max(minimum)
        } else {
            super::geometry_state::typed_initial_width(
                chart_type,
                self.options.double_chart_aspect_grid_type
                    == super::DoubleChartAspectGridType::Table,
                self.options.show_house_position_comparison
                    || self.options.show_cusp_position_comparison,
            )
        })
    }

    /// Compose the existing dual payload and its current metadata passes.
    ///
    /// Fragments, pixels and wheel translation come from the single payload
    /// owner. This typed default consumes the embedded asset unchanged.
    pub(super) fn render_dual_full(
        &self,
        style: ChartStyle,
        custom_title: Option<&str>,
    ) -> Result<RenderedChart, crate::rendering::aspect_grids::AspectListError> {
        let (values, wheel_ty) = self.dual_template_payload(style, custom_title)?;
        self.compose_full_payload(&values, style, 1.0, wheel_ty)
    }

    /// Prepare single template text, growth ratio and wheel translation.
    ///
    /// Existing layout, fragment, info and packing owners fill the same fields
    /// in their previous order. Values use template text and SVG pixel units;
    /// the checked constructor has already admitted this chart's typed shape.
    ///
    /// # Errors
    ///
    /// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
    /// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
    /// Original selection gates retain paths that do not format degrees.
    pub(super) fn single_template_payload(
        &self,
        style: ChartStyle,
        custom_title: Option<&str>,
    ) -> std::result::Result<
        (HashMap<String, String>, f64, f64),
        crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
    > {
        self.single_template_payload_text(style, custom_title, true, true)
    }

    /// Share raw/plain template text preparation before final live escaping.
    /// Existing typed callers select escaping; fragments/pixel policy is unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
    /// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
    /// Original selection gates retain paths that do not format degrees.
    pub(super) fn single_template_payload_text(
        &self,
        style: ChartStyle,
        custom_title: Option<&str>,
        escape: bool,
        pack: bool,
    ) -> std::result::Result<
        (HashMap<String, String>, f64, f64),
        crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
    > {
        let plain = |value: &str| {
            if escape {
                escape_svg_text(value)
            } else {
                value.to_owned()
            }
        };
        let title = self.chart_title(custom_title)?;
        let description = self.chart_description(&title);
        // Grown single-wheel canvas: the height/offset layout follows the
        // active-point count (`_apply_dynamic_height_adjustment`, single
        // arm), the width reconciles against the drawn content under the
        // auto-size policy (`_update_width_to_content`), and the wheel
        // transform carries the growth scale — exactly like the source's
        // `__init__` tail plus template-dictionary block.
        let layout = self.single_grown_layout();
        let height = layout.height;
        let offsets = layout.offsets;
        let grid_shift = self.effective_grid_x_shift();
        let width = if self.options.auto_size {
            self.single_canvas_width(grid_shift)?
        } else {
            NATAL_CHART_WIDTH as i64
        };
        let growth = wheel_growth_scale(self.options.auto_size, false, height);
        let (_, wheel_ty, wheel_transform) =
            single_full_wheel_transform(offsets.wheel, MAIN_RADIUS, growth);
        let mut values: HashMap<String, String> = HashMap::new();
        #[allow(clippy::cast_possible_truncation)]
        let height_int = height as i64;
        self.insert_template_canvas_fields(&mut values, width, height_int, height);
        values.insert("full_wheel_transform".to_owned(), wheel_transform);
        // `ChartTemplateModel` types every `*_translate_y` as `int`, so the
        // float offsets coerce by truncation; the layout values are
        // integer-valued, making the cast exact.
        let translate = |value: f64| (value as i64).to_string();
        for (key, value) in [
            ("houses_and_planets_translate_y", offsets.grid),
            ("aspect_grid_translate_y", offsets.aspect_grid),
            ("aspect_list_translate_y", offsets.aspect_list),
            ("title_translate_y", offsets.title),
            ("elements_translate_y", offsets.elements),
            ("qualities_translate_y", offsets.qualities),
        ] {
            values.insert(key.to_owned(), translate(value));
        }
        // `lunar_phase_translate_y` / `bottom_left_translate_y` are written
        // by the packing pass below, once the rows and the disc are known.
        self.insert_template_palette(&mut values);

        // Info rows: the source-exact `setup_info_sections` arms, resolved
        // through the drawer translator (source
        // `InfoSectionBuilder._translate`). Natal panels render the
        // location/identity top block plus the longest-last bottom block
        // with blank rows packed off the top; Composite and
        // SingleReturnChart panels render their fixed-slot arms through
        // info_rows.
        values.insert("stringTitle".to_owned(), plain(&title));
        values.insert("stringDescription".to_owned(), plain(&description));
        let single = self.single_data();
        // Core's offline info keeps its usual preparation order. A live
        // lookup runs after classic layout diagnostics, before SVG composition.
        let mut info = self
            .sidereal_name_service
            .is_none()
            .then(|| self.info_rows())
            .transpose()?;
        // Bottom rows pack in the drawer pass below, once the lunar disc
        // is known; the escaped insertion happens there.
        // Element/quality panel: single wheels always show the translated
        // statistics block (only Transit/Progression renderers blank it via
        // `_clear_element_quality_strings`, and those are dual wheels).
        for (key, row) in &self.element_quality_rows {
            values.insert((*key).to_owned(), plain(row));
        }

        // Wheel content per style. The side tables and lunar disc below are
        // style-independent (the source fills them through the shared
        // `setup_grids` pass); only the wheel ring and its click wedges
        // differ — modern blanks the classic ring and both hit-area
        // overlays and draws its own sectors inside the modern wheel.
        match style {
            ChartStyle::Classic => {
                let parts = self.classic_wheel_parts()?;
                values.insert("makeZodiac".to_owned(), parts.make_zodiac);
                values.insert("background_circle".to_owned(), parts.background_circle);
                values.insert("first_circle".to_owned(), parts.first_circle);
                values.insert("second_circle".to_owned(), parts.second_circle);
                values.insert("third_circle".to_owned(), parts.third_circle);
                values.insert("transitRing".to_owned(), String::new());
                values.insert("degreeRing".to_owned(), parts.degree_ring);
                values.insert("makeHouses".to_owned(), parts.make_houses);
                values.insert("makePlanets".to_owned(), parts.make_planets);
                values.insert("makeAspects".to_owned(), parts.make_aspects);
                values.insert("makeHouseSectors".to_owned(), parts.make_house_sectors);
                values.insert(
                    "makeGauquelinSectors".to_owned(),
                    parts.make_gauquelin_sectors,
                );
            }
            ChartStyle::Modern => {
                self.emit_classic_layout_diagnostics()?;
                if info.is_none() {
                    info = Some(self.info_rows()?);
                }
                let modern = self.modern_wheel_inner()?;
                let scale = (2.0 * MAIN_RADIUS) / 100.0;
                let wrapped = format!("<g transform=\"scale({:.4})\">\n{modern}\n</g>", scale);
                values.insert("background_circle".to_owned(), wrapped);
                for key in [
                    "makeZodiac",
                    "first_circle",
                    "second_circle",
                    "third_circle",
                    "transitRing",
                    "degreeRing",
                    "makeHouses",
                    "makePlanets",
                    "makeAspects",
                    "makeHouseSectors",
                    "makeGauquelinSectors",
                ] {
                    values.insert(key.to_owned(), String::new());
                }
            }
        }
        let info = match info {
            Some(rows) => rows,
            None => self.info_rows()?,
        };
        for (index, row) in info.top.iter().enumerate() {
            values.insert(format!("top_left_{index}"), plain(row));
        }
        let mut bottom_rows = info.bottom;
        // Aspect grid: the triangular single-wheel grid is wired
        // (`_setup_single_chart_aspects`); the dual aspect list stays blank
        // on single charts, like the source. The side tables and lunar disc
        // are style-independent (`setup_grids`); the secondary grids and the
        // comparison panel stay blank on single wheels, never omitted (the
        // template requires every key).
        values.insert(
            "makeAspectGrid".to_owned(),
            self.single_aspect_grid(
                SINGLE_ASPECT_GRID_X + self.effective_grid_x_shift() as i32,
                SINGLE_ASPECT_GRID_Y,
            ),
        );
        values.insert("makeDoubleChartAspectList".to_owned(), String::new());
        let (main_planets, main_houses, lunar) = self.single_side_grids()?;
        values.insert("makeMainPlanetGrid".to_owned(), main_planets);
        values.insert("makeMainHousesGrid".to_owned(), main_houses);
        values.insert("makeLunarPhase".to_owned(), lunar.clone());
        for key in [
            "makeHouseComparisonGrid",
            "makeSecondaryHousesGrid",
            "makeSecondaryPlanetGrid",
        ] {
            values.insert(key.to_owned(), String::new());
        }

        // Drawer packing pass: every renderer fills all six bottom rows,
        // blanks included, so the rows pack to the bottom (downwards — the
        // chord widens as it descends) and the block translates derive from
        // the filled rows, the disc and the grown canvas offsets, exactly
        // like the source's post-renderer block.
        let (lunar_phase_y, bottom_left_y) = if pack {
            pack_single_bottom_block(
                single.chart_type,
                &mut bottom_rows,
                !lunar.is_empty(),
                offsets.lunar_phase,
                offsets.bottom_left,
            )
        } else {
            (offsets.lunar_phase as i64, offsets.bottom_left as i64)
        };
        for (i, row) in bottom_rows.iter().enumerate() {
            values.insert(format!("bottom_left_{i}"), plain(row));
        }
        values.insert(
            "lunar_phase_translate_y".to_owned(),
            lunar_phase_y.to_string(),
        );
        values.insert(
            "bottom_left_translate_y".to_owned(),
            bottom_left_y.to_string(),
        );

        Ok((values, growth, wheel_ty as f64))
    }

    /// Compose the existing single payload and its current metadata passes.
    ///
    /// Fragments, growth ratio and pixel translation share their existing
    /// owner with live template preparation. No second SVG engine runs.
    pub(super) fn render_full(
        &self,
        style: ChartStyle,
        custom_title: Option<&str>,
    ) -> Result<RenderedChart, crate::rendering::aspect_grids::AspectListError> {
        let (values, growth, wheel_ty) = self.single_template_payload(style, custom_title)?;
        self.compose_full_payload(&values, style, growth, wheel_ty)
    }
}
