//! Chart drawer wheel documents implementation.

use super::ChartDrawer;
use super::classic::{configured_circles, configured_house_sectors, configured_zodiac_slices};
use super::wheel::{layers, planets as planet};
use super::{
    CHART_TEXT_FONT_FAMILY, ChartPoint, ChartStyle, ChartTemplateName, ClassicCuspLayout,
    ClassicCuspPalette, ClassicWheelParts, DEFAULT_CHART_HEIGHT, HashMap, MAIN_RADIUS,
    NATAL_CHART_WIDTH, RenderedChart, WHEEL_ONLY_MARGIN, classic_aspect_lines, draw_degree_ring,
    draw_gauquelin_sector_hit_areas, draw_gauquelin_sectors, draw_houses_cusps_and_numbers,
    draw_modern_dual_horoscope, draw_modern_horoscope, escape_svg_text, rebase_glyph_centers,
    substitute_template,
};

impl<'a> ChartDrawer<'a> {
    /// Classic wheel parts, kept as a struct so the full-chart and
    /// wheel-only paths share one builder.
    ///
    /// A drawn point carrying a Gauquelin sector replaces the twelve house
    /// divisions and hit areas with thirty-six divisions and transparent
    /// annular hit areas. Both exports use the subject's sector cusps and
    /// active layout radii; missing cusps use the helpers' descending 10°
    /// fallback. Sector identity and pointer targeting survive wheel export.
    ///
    /// # Errors
    ///
    /// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
    /// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
    /// Original selection gates retain paths that do not format degrees.
    pub(super) fn classic_wheel_parts(
        &self,
    ) -> std::result::Result<
        ClassicWheelParts,
        crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
    > {
        let subject = self.single_subject();
        let (c1, c2, c3) = self.classic_radii();
        let seventh = subject
            .house(crate::foundation::enums::HouseName::SeventhHouse)
            .abs_pos;
        let (cusps, numbers) = self.cusp_table();
        let planet_settings = self.dual_point_settings(subject);
        let points: Vec<&ChartPoint> = self.render_points(subject);
        let axis_owned = self.axis_cusp_colors();
        let axis = [
            &axis_owned[0][..],
            &axis_owned[1][..],
            &axis_owned[2][..],
            &axis_owned[3][..],
        ];
        let gauquelin = self.single_gauquelin_active();
        let gauquelin_cusps = subject.gauquelin_sector_cusps();
        let make_houses = if gauquelin {
            draw_gauquelin_sectors(
                MAIN_RADIUS,
                c1,
                c3,
                seventh,
                &self.chart_color("houses_radix_line"),
                gauquelin_cusps,
            )?
        } else {
            draw_houses_cusps_and_numbers(
                &subject.houses(),
                &numbers,
                seventh,
                ClassicCuspPalette {
                    standard: &self.chart_color("houses_radix_line"),
                    axis,
                    transit: None,
                },
                ClassicCuspLayout {
                    radius: MAIN_RADIUS,
                    c1,
                    c3,
                    external: self.options.external_view,
                },
            )?
        };
        let make_house_sectors = if gauquelin {
            String::new()
        } else {
            configured_house_sectors(
                &cusps,
                [MAIN_RADIUS as i64, c1 as i64, c3 as i64],
                seventh,
                None,
                true,
            )?
        };
        // These radii originate in integer configuration fields, not trig results.
        let [background_circle, first_circle, second_circle, third_circle] = configured_circles(
            MAIN_RADIUS as i64,
            [c1.max(0.0) as i64, c2 as i64, c3 as i64],
            false,
            &self.chart_color("paper_1"),
            [
                &self.chart_color("zodiac_radix_ring_2"),
                &self.chart_color("zodiac_radix_ring_1"),
                &self.chart_color("zodiac_radix_ring_0"),
            ],
        );
        let layout = planet::Layout {
            radius: MAIN_RADIUS,
            third: c3,
            seventh,
            kind: super::ChartType::Natal,
            first_circle: Some(super::SINGLE_WHEEL_FIRST_CIRCLE),
            external: self.options.external_view,
            show: self.options.show_degree_indicators,
            motion: self.options.show_motion_state,
        };
        Ok(ClassicWheelParts {
            make_zodiac: configured_zodiac_slices(
                MAIN_RADIUS as i64,
                c1 as i64,
                seventh,
                false,
                |num| self.chart_color(&format!("zodiac_bg_{num}")),
            ),
            background_circle,
            first_circle,
            second_circle,
            third_circle,
            degree_ring: draw_degree_ring(MAIN_RADIUS, c1, seventh, &self.chart_color("paper_0")),
            make_houses,
            make_house_sectors,
            make_gauquelin_sectors: if gauquelin {
                draw_gauquelin_sector_hit_areas(MAIN_RADIUS, c1, c3, seventh, gauquelin_cusps)?
            } else {
                String::new()
            },
            make_planets: if let Some(sink) = self.layout_diagnostics {
                layers::supplied_planets(
                    layers::PlanetLayer {
                        points: &points,
                        settings: &self.classic_diagnostic_settings(subject),
                        secondary: None,
                        layout,
                    },
                    Some(sink.0),
                )?
            } else {
                layers::draw_planets(layers::PlanetLayer {
                    points: &points,
                    settings: &planet_settings,
                    secondary: None,
                    layout,
                })?
            },
            make_aspects: classic_aspect_lines(
                MAIN_RADIUS,
                MAIN_RADIUS - c3,
                self.single_aspects(),
                &self.options.aspects_settings,
                seventh,
                self.options.show_aspect_icons,
                self.options.show_aspect_movement,
            )?,
        })
    }

    /// Modern wheel inner content on the `100 × 100` canvas.
    ///
    /// Dispatches to the single- or dual-wheel modern renderer: single
    /// wheels read the natal subject, dual wheels read both subjects with
    /// the first subject's houses shared by both rings (like the source's
    /// `_generate_modern_content`).
    pub(super) fn modern_wheel_inner(
        &self,
    ) -> std::result::Result<String, super::wheel::aspect_primitives::ArithmeticError> {
        match self.data.is_dual() {
            false => self.modern_single_wheel_inner(),
            true => self.modern_dual_wheel_inner(),
        }
    }

    /// Modern wheel inner content for single-wheel charts.
    ///
    /// Gauquelin mode follows the source's `_generate_modern_content`:
    /// any available point carrying a Gauquelin sector switches the cusp,
    /// division-line, house-number and click-sector layers to the 36-sector
    /// variants over the subject's sector-boundary longitudes.
    fn modern_single_wheel_inner(
        &self,
    ) -> std::result::Result<String, super::wheel::aspect_primitives::ArithmeticError> {
        let subject = self.single_subject();
        let houses = subject.houses();
        let (colors, fallback) = self.point_colors();
        let aspect_name_inks = self.aspect_name_inks();
        let points: Vec<&ChartPoint> = self.render_points(subject);
        draw_modern_horoscope(
            &points,
            &houses,
            self.single_aspects(),
            crate::rendering::charts::ModernWheelLayout {
                seventh: subject
                    .house(crate::foundation::enums::HouseName::SeventhHouse)
                    .abs_pos,
                ring: self.options.show_zodiac_background_ring,
                motion: self.options.show_motion_state,
                movement: self.options.show_aspect_movement,
                glyph_size: self.options.glyph_size,
            },
            crate::rendering::charts::ModernWheelPalette {
                points: &colors,
                aspects: &aspect_name_inks,
                fallback: &fallback,
            },
            self.single_gauquelin_active(),
            subject.gauquelin_sector_cusps(),
        )
    }

    /// Modern wheel inner content for dual-wheel charts.
    ///
    /// Both subjects' active points feed the two planet rings (first
    /// subject inner, second subject outer) over the first subject's
    /// houses; the point inks merge the per-subject dual palettes (first
    /// subject wins on a shared name, whose ink is name-derived and
    /// therefore identical). House numbers run `1–12` in cusp order, like
    /// the classic dual wheel.
    pub(super) fn modern_dual_wheel_inner(
        &self,
    ) -> std::result::Result<String, super::wheel::aspect_primitives::ArithmeticError> {
        let dual = self.dual_data();
        let first = dual.first_subject;
        let second = dual.second_subject;
        let first_houses = first.houses();
        let (first_colors, fallback) = self.dual_point_colors(first);
        let (second_colors, _) = self.dual_point_colors(second);
        let mut colors = first_colors;
        for (name, ink) in second_colors {
            colors.entry(name).or_insert(ink);
        }
        let first_points: Vec<&ChartPoint> = self.render_points(first);
        let second_points: Vec<&ChartPoint> = self.render_points(second);
        draw_modern_dual_horoscope(
            &first_points,
            &second_points,
            &first_houses,
            dual.aspects,
            crate::rendering::charts::ModernWheelLayout {
                seventh: first
                    .house(crate::foundation::enums::HouseName::SeventhHouse)
                    .abs_pos,
                ring: self.options.show_zodiac_background_ring,
                motion: self.options.show_motion_state,
                movement: self.options.show_aspect_movement,
                glyph_size: self.options.glyph_size,
            },
            crate::rendering::charts::ModernWheelPalette {
                points: &colors,
                aspects: &self.aspect_name_inks(),
                fallback: &fallback,
            },
            dual.chart_type,
        )
    }

    /// Classic wheel-only document shared by single and dual wheels.
    ///
    /// Single wheels reuse [`ChartDrawer::classic_wheel_parts`]; dual
    /// wheels reuse the Transit/Synastry/Progression/DualReturnChart ring
    /// fragments from [`ChartDrawer::dual_classic_wheel_values`] — the
    /// same keys the source `_create_template_dictionary` fills for the
    /// `wheel_only.xml` template on every chart shape.
    ///
    /// # Errors
    ///
    /// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
    /// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
    /// Original selection gates retain paths that do not format degrees.
    pub(super) fn classic_wheel_only_document(
        &self,
    ) -> std::result::Result<
        RenderedChart,
        crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
    > {
        let (title, description) = match self.data.is_dual() {
            false => {
                let title = self.chart_title(None)?;
                let description = self.chart_description(&title);
                (title, description)
            }
            true => {
                let title = self.dual_chart_title(None)?;
                let description = self.dual_chart_description(&title);
                (title, description)
            }
        };
        let mut values: HashMap<String, String> = HashMap::new();
        values.insert("color_style_tag".to_owned(), self.color_style_tag());
        values.insert("chart_width".to_owned(), NATAL_CHART_WIDTH.to_string());
        values.insert("chart_height".to_owned(), DEFAULT_CHART_HEIGHT.to_string());
        values.insert(
            "viewbox".to_owned(),
            super::primitives::wheel_only_viewbox_with_radius(
                super::StateNumber::Integer(MAIN_RADIUS as i64),
                WHEEL_ONLY_MARGIN,
            ),
        );
        values.insert("stringTitle".to_owned(), escape_svg_text(&title));
        values.insert(
            "stringDescription".to_owned(),
            escape_svg_text(&description),
        );
        values.insert(
            "chart_font_family".to_owned(),
            CHART_TEXT_FONT_FAMILY.to_owned(),
        );
        values.insert(
            "background_color".to_owned(),
            if self.options.transparent_background {
                "transparent".to_owned()
            } else {
                self.chart_color("paper_1")
            },
        );
        match self.data.is_dual() {
            false => {
                let parts = self.classic_wheel_parts()?;
                values.insert("makeZodiac".to_owned(), parts.make_zodiac);
                values.insert("background_circle".to_owned(), parts.background_circle);
                values.insert("first_circle".to_owned(), parts.first_circle);
                values.insert("second_circle".to_owned(), parts.second_circle);
                values.insert("third_circle".to_owned(), parts.third_circle);
                values.insert("transitRing".to_owned(), String::new());
                values.insert("degreeRing".to_owned(), parts.degree_ring);
                values.insert("makeHouses".to_owned(), parts.make_houses);
                values.insert("makeHouseSectors".to_owned(), parts.make_house_sectors);
                values.insert(
                    "makeGauquelinSectors".to_owned(),
                    parts.make_gauquelin_sectors,
                );
                values.insert("makePlanets".to_owned(), parts.make_planets);
                values.insert("makeAspects".to_owned(), parts.make_aspects);
            }
            true => {
                for (key, value) in self.dual_classic_wheel_values()? {
                    values.insert(key, value);
                }
            }
        }
        self.resolve_projected_info_row()?;
        let mut svg = substitute_template(ChartTemplateName::WheelOnly.xml(), &values)?;
        drop(values);
        // Classic wheel-local values rebase through the `translate(100,50)`
        // `wheel_only.xml` pins, then both metadata passes stamp the
        // finished markup — the source `generate_wheel_only_svg_string`
        // classic tail.
        svg = rebase_glyph_centers(&svg, 1.0, 100.0, 50.0);
        if self.data.chart_type().is_dual() {
            svg = self.inject_projected_house_metadata(&svg);
        }
        svg = self.inject_analysis_metadata(&svg);
        Ok(RenderedChart {
            svg,
            template: ChartTemplateName::WheelOnly,
            style: ChartStyle::Classic,
        })
    }

    /// Modern wheel-only document (`modern_wheel.xml`, fixed
    /// `0 0 100 100` canvas) for single and dual wheels.
    pub(super) fn modern_wheel_only_document(
        &self,
    ) -> std::result::Result<RenderedChart, super::wheel::aspect_primitives::ArithmeticError> {
        self.emit_classic_layout_diagnostics()?;
        let (title, description) = match self.data.is_dual() {
            false => {
                let title = self.chart_title(None)?;
                let description = self.chart_description(&title);
                (title, description)
            }
            true => {
                let title = self.dual_chart_title(None)?;
                let description = self.dual_chart_description(&title);
                (title, description)
            }
        };
        let mut values: HashMap<String, String> = HashMap::new();
        values.insert("color_style_tag".to_owned(), self.color_style_tag());
        values.insert(
            "background_color".to_owned(),
            if self.options.transparent_background {
                "transparent".to_owned()
            } else {
                self.chart_color("paper_1")
            },
        );
        values.insert(
            "chart_font_family".to_owned(),
            CHART_TEXT_FONT_FAMILY.to_owned(),
        );
        values.insert("stringTitle".to_owned(), escape_svg_text(&title));
        values.insert(
            "stringDescription".to_owned(),
            escape_svg_text(&description),
        );
        self.resolve_projected_info_row()?;
        values.insert("makeModernHoroscope".to_owned(), self.modern_wheel_inner()?);
        let mut svg = substitute_template(ChartTemplateName::ModernWheel.xml(), &values)?;
        drop(values);
        // The modern wheel-only frame already is root space, so no rebase
        // runs here; both metadata passes still stamp the finished markup —
        // the source `generate_wheel_only_svg_string` modern tail.
        if self.data.chart_type().is_dual() {
            svg = self.inject_projected_house_metadata(&svg);
        }
        svg = self.inject_analysis_metadata(&svg);
        Ok(RenderedChart {
            svg,
            template: ChartTemplateName::ModernWheel,
            style: ChartStyle::Modern,
        })
    }
}
