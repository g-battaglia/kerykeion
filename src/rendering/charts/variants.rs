//! Chart drawer variants implementation.

use super::{
    AspectGridLayout, CHART_TEXT_FONT_FAMILY, ChartDrawer, ChartStyle, ChartTemplateName,
    GRID_ONLY_MARGIN, GRID_ONLY_ORIGIN_X, GRID_ONLY_ORIGIN_Y, HashMap, HashSet, RefCell,
    RenderedChart, SvgRenderOptions, apply_svg_post_processing, draw_aspect_grid_with_ids,
    escape_svg_text, grid_only_viewbox, substitute_template,
};

impl<'a> ChartDrawer<'a> {
    /// Build a shadow drawer only when per-render geometry overrides
    /// require different zodiac-ring or glyph-size options.
    ///
    /// Internal reads go through `self.options`, so delegating the render
    /// to the shadow drawer propagates the overrides without threading
    /// extra parameters through every helper. `custom_title` needs no
    /// resolution here: the title helpers already prefer the per-call
    /// value over the drawer default.
    pub(super) fn geometry_override(&self, options: &SvgRenderOptions) -> Option<ChartDrawer<'_>> {
        if options.show_zodiac_background_ring.is_none() && options.glyph_size.is_none() {
            return None;
        }
        let mut resolved = self.options.clone();
        if let Some(ring) = options.show_zodiac_background_ring {
            resolved.show_zodiac_background_ring = ring;
        }
        if let Some(glyph) = options.glyph_size {
            resolved.glyph_size = glyph;
        }
        Some(ChartDrawer {
            data: self.data,
            display_points: self.display_points,
            ephemeris_note_subjects: self.ephemeris_note_subjects,
            layout_diagnostics: self.layout_diagnostics,
            sidereal_name_service: self.sidereal_name_service,
            options: resolved,
            planets_settings: self.planets_settings.clone(),
            active_setting_names: self.active_setting_names.clone(),
            translator: self.translator.clone(),
            element_quality_rows: self.element_quality_rows.clone(),
            warned_classic_only: RefCell::new(HashSet::new()),
        })
    }

    /// Reuse a named modern, grid or annotation owner before template composition.
    ///
    /// Values are SVG text and all geometry/options come from this configured
    /// drawer. This typed projection does not establish live Source read order.
    /// Unknown internal names fail explicitly; public existing entry signatures
    /// and legacy malformed-metadata behavior remain unchanged.
    pub fn template_component(
        &self,
        name: &str,
        value: Option<&str>,
    ) -> crate::foundation::error::Result<String> {
        Ok(match name {
            "modern" => self
                .modern_wheel_inner()
                .map_err(crate::rendering::aspect_grids::AspectListError::into_library_error)?,
            "grid" => match self.data.is_dual() {
                false => self.single_aspect_grid(GRID_ONLY_ORIGIN_X, GRID_ONLY_ORIGIN_Y),
                true => {
                    let dual = self.dual_data();
                    draw_aspect_grid_with_ids(
                        &self.chart_color("paper_0"),
                        &self.dual_aspect_grid_planets(),
                        dual.aspects,
                        AspectGridLayout::Rectangular {
                            x: GRID_ONLY_ORIGIN_X.into(),
                            y: GRID_ONLY_ORIGIN_Y.into(),
                            cell_size: 14,
                        },
                        Some(super::AspectSettings::Palette(self.dual_aspect_settings())),
                        Some(&self.grid_setting_ids()),
                    )
                }
            },
            "projected" | "analysis" => {
                let value = value.ok_or_else(|| {
                    crate::foundation::error::KerykeionError::InternalError(
                        "metadata template component requires SVG text".to_owned(),
                    )
                })?;
                if name == "projected" {
                    self.inject_projected_house_metadata(value)
                } else {
                    self.inject_analysis_metadata(value)
                }
            }
            other => {
                return Err(crate::foundation::error::KerykeionError::InternalError(
                    format!("unknown private template component {other:?}"),
                ));
            }
        })
    }

    /// Prepare unescaped plain fields through the same typed section owners.
    ///
    /// The live common builder escapes these exactly once after its current
    /// section callbacks. SVG fragments stay unchanged. This is a checked typed
    /// projection boundary; live per-section field/helper observation is separate.
    ///
    /// # Errors
    ///
    /// Returns [`crate::rendering::aspect_grids::AspectListError`] for checked degree or capacity
    /// arithmetic and retained fragment configuration errors. Table mode skips orb
    /// text; point/house and optional ayanamsa fields retain their own format gates.
    pub fn template_payload_plain(
        &self,
        style: ChartStyle,
    ) -> Result<HashMap<String, String>, crate::rendering::aspect_grids::AspectListError> {
        Ok(match self.data.is_dual() {
            true => self.dual_template_payload_text(style, None, false, true)?.0,
            false => {
                self.single_template_payload_text(style, None, false, true)?
                    .0
            }
        })
    }

    /// Render the full SVG document with template and effective-style metadata.
    ///
    /// Substitutes the embedded `chart.xml` template using the constructor's
    /// style, language and settings. Classic-only options on a modern render are ignored;
    /// modern-only options on a classic render are ignored. Dual
    /// Transit/Synastry/Progression/DualReturnChart charts render the
    /// matching dual wheel (`render_dual_full`).
    ///
    /// The document always runs through [`apply_svg_post_processing`]
    /// with the default options (single quotes, no minification), exactly
    /// like the source; use [`ChartDrawer::render_with_options`]
    /// for minified / CSS-inlined output, a per-render title or
    /// style/ring/glyph-size overrides.
    ///
    /// # Errors
    ///
    /// Propagates [`crate::rendering::aspect_grids::AspectListError`] before document output.
    pub fn render(&self) -> Result<RenderedChart, crate::rendering::aspect_grids::AspectListError> {
        self.render_with_options(&SvgRenderOptions::default())
    }

    /// Prepare the full chart's existing template fields without emitting SVG.
    ///
    /// Both typed rendering and live drawer preparation consume these same
    /// fragment, info, grid and packing owners. Values are template text; pixel
    /// fields keep their existing typed spelling. The live common-state policy
    /// supplies its current dimensions/CSS rather than recomputing defaults.
    /// This performs no astronomy or Python work. It does not establish live
    /// per-section field-read parity beyond the caller's checked projection.
    ///
    /// # Errors
    ///
    /// Propagates [`crate::rendering::aspect_grids::AspectListError`] before substitution.
    pub fn template_payload(
        &self,
        style: ChartStyle,
        custom_title: Option<&str>,
    ) -> Result<HashMap<String, String>, crate::rendering::aspect_grids::AspectListError> {
        Ok(match self.data.is_dual() {
            true => self.dual_template_payload(style, custom_title)?.0,
            false => self.single_template_payload(style, custom_title)?.0,
        })
    }

    /// Render the full SVG document and metadata with per-render overrides.
    ///
    /// Port of the `generate_svg_string` keyword arguments (`minify`,
    /// `remove_css_variables`, `custom_title`, `style`,
    /// `show_zodiac_background_ring`, `glyph_size`): `None` keeps the
    /// drawer default for that render. The source re-validates the style
    /// and glyph size here; the typed [`SvgRenderOptions`] fields are
    /// valid by construction.
    ///
    /// # Errors
    ///
    /// Propagates [`crate::rendering::aspect_grids::AspectListError`] before post-processing.
    /// Other legacy typed fragment domains retain their existing boundaries.
    pub fn render_with_options(
        &self,
        options: &SvgRenderOptions,
    ) -> Result<RenderedChart, crate::rendering::aspect_grids::AspectListError> {
        self.render_with_postprocessor(options, &mut |svg, minify, css| {
            Ok(apply_svg_post_processing(svg, minify, css))
        })
    }

    /// Render through the existing document owner and invoke this checked
    /// postprocessor once at its original final stage. Current field/options
    /// reads and template/metadata errors precede the callback.
    ///
    /// # Errors
    /// Checked fragment failures and original callback failures propagate before
    /// output; no second render or temporary change to minify flags occurs.
    pub fn render_with_postprocessor<F>(
        &self,
        options: &SvgRenderOptions,
        postprocess: &mut F,
    ) -> Result<RenderedChart, crate::rendering::aspect_grids::AspectListError>
    where
        F: FnMut(
            &str,
            bool,
            bool,
        ) -> Result<String, crate::rendering::aspect_grids::AspectListError>,
    {
        let style = options.style.unwrap_or(self.options.style);
        let override_drawer = self.geometry_override(options);
        let drawer = override_drawer.as_ref().unwrap_or(self);
        self.warn_classic_only_options(style);
        let mut rendered = match drawer.data.is_dual() {
            true => drawer.render_dual_full(style, options.custom_title.as_deref()),
            false => drawer.render_full(style, options.custom_title.as_deref()),
        }?;
        self.append_ephemeris_notes(&mut rendered.svg)
            .map_err(crate::rendering::aspect_grids::AspectListError::Application)?;
        rendered.svg = postprocess(&rendered.svg, options.minify, options.remove_css_variables)?;
        Ok(rendered)
    }

    /// Render a standalone wheel (no grids or info panels) with its metadata.
    ///
    /// The classic style substitutes the embedded `wheel_only.xml`
    /// template with the same fragments as the full chart, framed by the
    /// tight [`wheel_only_viewbox`](crate::rendering::charts::wheel_only_viewbox); the modern style renders the
    /// standalone `modern_wheel.xml` document (fixed `0 0 100 100`
    /// canvas), like the source `generate_wheel_only_svg_string` style
    /// arm. Single and dual wheels are both supported; the source
    /// wheel-only method takes no title parameter, so a per-render
    /// `custom_title` is ignored here.
    ///
    /// The document always runs through [`apply_svg_post_processing`]
    /// with the default options (single quotes, no minification), exactly
    /// like the source; use
    /// [`ChartDrawer::render_wheel_with_options`] for
    /// minified / CSS-inlined output or per-render style/ring/glyph-size
    /// overrides.
    ///
    /// # Errors
    ///
    /// Classic degree labels propagate checked arithmetic before output; modern
    /// wheel-only content does not invoke this formatter. Existing fragment
    /// configuration errors retain their message and application category.
    pub fn render_wheel(
        &self,
    ) -> Result<RenderedChart, crate::rendering::aspect_grids::AspectListError> {
        self.render_wheel_with_options(&SvgRenderOptions::default())
    }

    /// Render a standalone wheel and metadata with per-render overrides.
    ///
    /// Port of the `generate_wheel_only_svg_string` keyword arguments
    /// (`minify`, `remove_css_variables`, `style`,
    /// `show_zodiac_background_ring`, `glyph_size`): `None` keeps the
    /// drawer default for that render.
    ///
    /// # Errors
    ///
    /// Classic degree labels propagate checked arithmetic before output; modern
    /// wheel-only content does not invoke this formatter. Existing fragment
    /// configuration errors retain their message and application category.
    pub fn render_wheel_with_options(
        &self,
        options: &SvgRenderOptions,
    ) -> Result<RenderedChart, crate::rendering::aspect_grids::AspectListError> {
        self.render_wheel_with_postprocessor(options, &mut |svg, minify, css| {
            Ok(apply_svg_post_processing(svg, minify, css))
        })
    }

    /// Render through the existing document owner and invoke this checked
    /// postprocessor once at its original final stage. Current field/options
    /// reads and template/metadata errors precede the callback.
    ///
    /// # Errors
    /// Checked fragment failures and original callback failures propagate before
    /// output; no second render or temporary change to minify flags occurs.
    pub fn render_wheel_with_postprocessor<F>(
        &self,
        options: &SvgRenderOptions,
        postprocess: &mut F,
    ) -> Result<RenderedChart, crate::rendering::aspect_grids::AspectListError>
    where
        F: FnMut(
            &str,
            bool,
            bool,
        ) -> Result<String, crate::rendering::aspect_grids::AspectListError>,
    {
        let style = options.style.unwrap_or(self.options.style);
        let override_drawer = self.geometry_override(options);
        let drawer = override_drawer.as_ref().unwrap_or(self);
        self.warn_classic_only_options(style);
        let mut rendered = match style {
            ChartStyle::Modern => drawer.modern_wheel_only_document(),
            ChartStyle::Classic => drawer.classic_wheel_only_document(),
        }?;
        self.append_ephemeris_notes(&mut rendered.svg)
            .map_err(crate::rendering::aspect_grids::AspectListError::Application)?;
        rendered.svg = postprocess(&rendered.svg, options.minify, options.remove_css_variables)?;
        Ok(rendered)
    }

    /// Render the standalone modern wheel (`modern_wheel.xml`, fixed
    /// `0 0 100 100` canvas), retaining template/style metadata.
    ///
    /// Single wheels draw the natal concentric rings, dual wheels the
    /// dual-ring layout; both read the drawer's zodiac-ring and
    /// glyph-size options. This is a Rust-only convenience entry point:
    /// the source reaches the same document through the `style="modern"`
    /// arm of `generate_wheel_only_svg_string`, which this method shares
    /// via [`ChartDrawer::render_wheel`]. The document
    /// always runs through [`apply_svg_post_processing`] with the default
    /// options (single quotes, no minification), exactly like the source.
    pub fn render_modern_wheel(
        &self,
    ) -> Result<RenderedChart, crate::rendering::aspect_grids::AspectListError> {
        self.render_modern_wheel_with_options(&SvgRenderOptions::default())
    }

    /// Render the standalone modern wheel with per-render options.
    ///
    /// Port of the `generate_wheel_only_svg_string` modern arm keyword
    /// arguments (`minify`, `remove_css_variables`,
    /// `show_zodiac_background_ring`, `glyph_size`).
    pub fn render_modern_wheel_with_options(
        &self,
        options: &SvgRenderOptions,
    ) -> Result<RenderedChart, crate::rendering::aspect_grids::AspectListError> {
        self.render_modern_wheel_with_postprocessor(options, &mut |svg, minify, css| {
            Ok(apply_svg_post_processing(svg, minify, css))
        })
    }

    /// Render through the existing document owner and invoke this checked
    /// postprocessor once at its original final stage. Current field/options
    /// reads and template/metadata errors precede the callback.
    ///
    /// # Errors
    /// Checked fragment failures and original callback failures propagate before
    /// output; no second render or temporary change to minify flags occurs.
    pub fn render_modern_wheel_with_postprocessor<F>(
        &self,
        options: &SvgRenderOptions,
        postprocess: &mut F,
    ) -> Result<RenderedChart, crate::rendering::aspect_grids::AspectListError>
    where
        F: FnMut(
            &str,
            bool,
            bool,
        ) -> Result<String, crate::rendering::aspect_grids::AspectListError>,
    {
        let override_drawer = self.geometry_override(options);
        let drawer = override_drawer.as_ref().unwrap_or(self);
        self.warn_classic_only_options(ChartStyle::Modern);
        let mut rendered = drawer.modern_wheel_only_document()?;
        self.append_ephemeris_notes(&mut rendered.svg)
            .map_err(crate::rendering::aspect_grids::AspectListError::Application)?;
        rendered.svg = postprocess(&rendered.svg, options.minify, options.remove_css_variables)?;
        Ok(rendered)
    }

    /// Render the standalone aspect grid and its template/style metadata.
    ///
    /// Single wheels substitute the embedded template with the triangular
    /// grid at the `(50, 250)` origin inside a tight
    /// [`grid_only_viewbox`]; dual wheels substitute the rectangular
    /// transit grid over the union rows at the same origin inside the
    /// dual [`grid_only_viewbox`] arm — the source
    /// `generate_aspect_grid_only_svg_string` grid branch. The document
    /// always runs through [`apply_svg_post_processing`] with the default
    /// options (single quotes, no minification), exactly like the source;
    /// use
    /// [`ChartDrawer::render_aspect_grid_with_options`]
    /// for minified / CSS-inlined output.
    ///
    /// # Errors
    ///
    /// Propagates shared template missing-key or malformed-token failures.
    pub fn render_aspect_grid(
        &self,
    ) -> Result<RenderedChart, crate::rendering::aspect_grids::AspectListError> {
        self.render_aspect_grid_with_options(&SvgRenderOptions::default())
    }

    /// Render the standalone aspect grid with per-render options.
    ///
    /// Port of the `generate_aspect_grid_only_svg_string` keyword
    /// arguments (`minify`, `remove_css_variables`).
    ///
    /// # Errors
    ///
    /// Propagates the first checked template error before SVG post-processing.
    pub fn render_aspect_grid_with_options(
        &self,
        options: &SvgRenderOptions,
    ) -> Result<RenderedChart, crate::rendering::aspect_grids::AspectListError> {
        self.render_aspect_grid_with_postprocessor(options, &mut |svg, minify, css| {
            Ok(apply_svg_post_processing(svg, minify, css))
        })
    }

    /// Render through the existing document owner and invoke this checked
    /// postprocessor once at its original final stage. Current field/options
    /// reads and template/metadata errors precede the callback.
    ///
    /// # Errors
    /// Checked fragment failures and original callback failures propagate before
    /// output; no second render or temporary change to minify flags occurs.
    pub fn render_aspect_grid_with_postprocessor<F>(
        &self,
        options: &SvgRenderOptions,
        postprocess: &mut F,
    ) -> Result<RenderedChart, crate::rendering::aspect_grids::AspectListError>
    where
        F: FnMut(
            &str,
            bool,
            bool,
        ) -> Result<String, crate::rendering::aspect_grids::AspectListError>,
    {
        self.emit_classic_layout_diagnostics()?;
        let (title, description, grid, viewbox) = match self.data.is_dual() {
            false => {
                let title = self.chart_title(None)?;
                let description = self.chart_description(&title);
                let planets = self.grid_planets();
                let viewbox = grid_only_viewbox(planets.len(), false, GRID_ONLY_MARGIN);
                let grid = self.single_aspect_grid(GRID_ONLY_ORIGIN_X, GRID_ONLY_ORIGIN_Y);
                (title, description, grid, viewbox)
            }
            true => {
                let dual = self.dual_data();
                let title = self.dual_chart_title(None)?;
                let description = self.dual_chart_description(&title);
                let rows = self.dual_aspect_grid_planets();
                let settings = self.dual_aspect_settings();
                let grid = draw_aspect_grid_with_ids(
                    &self.chart_color("paper_0"),
                    &rows,
                    dual.aspects,
                    AspectGridLayout::Rectangular {
                        x: GRID_ONLY_ORIGIN_X.into(),
                        y: GRID_ONLY_ORIGIN_Y.into(),
                        cell_size: 14,
                    },
                    Some(super::AspectSettings::Palette(settings)),
                    Some(&self.grid_setting_ids()),
                );
                let viewbox = grid_only_viewbox(rows.len(), true, GRID_ONLY_MARGIN);
                (title, description, grid, viewbox)
            }
        };
        self.resolve_projected_info_row()?;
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
        values.insert("viewbox".to_owned(), viewbox);
        values.insert("makeAspectGrid".to_owned(), grid);
        let svg = substitute_template(ChartTemplateName::AspectGridOnly.xml(), &values)?;
        let mut rendered = RenderedChart {
            svg,
            template: ChartTemplateName::AspectGridOnly,
            style: self.options.style,
        };
        self.append_ephemeris_notes(&mut rendered.svg)
            .map_err(crate::rendering::aspect_grids::AspectListError::Application)?;
        rendered.svg = postprocess(&rendered.svg, options.minify, options.remove_css_variables)?;
        Ok(rendered)
    }

    // ------------------------------------------------------------------
    // Classic-only option warnings
    // ------------------------------------------------------------------

    /// Classic-only options that are set but not yet reported, for a render
    /// in `effective_style`.
    ///
    /// Port of the `ChartDrawer._warn_classic_only_options` condition table:
    /// with the modern style, a set `external_view` or a non-default
    /// `show_degree_indicators = false` / `show_aspect_icons = false` is
    /// silently ignored by the modern renderer. Each entry is the drawer
    /// option name plus the exact warning text the source logs. Options
    /// already reported on this drawer are skipped, so a reused drawer
    /// warns once per option rather than once per render; any other style
    /// reports nothing.
    pub fn pending_classic_only_warnings(
        &self,
        effective_style: ChartStyle,
    ) -> Vec<(&'static str, String)> {
        if effective_style != ChartStyle::Modern {
            return Vec::new();
        }
        let warned = self.warned_classic_only.borrow();
        let candidates: [(&'static str, bool, &'static str); 3] = [
            (
                "external_view",
                self.options.external_view,
                "to keep the external layout",
            ),
            (
                "show_degree_indicators",
                !self.options.show_degree_indicators,
                "for it to take effect",
            ),
            (
                "show_aspect_icons",
                !self.options.show_aspect_icons,
                "for it to take effect",
            ),
        ];
        candidates
            .into_iter()
            .filter(|(name, is_set, _)| *is_set && !warned.contains(name))
            .map(|(name, _, remedy)| {
                let message = format!(
                    "{name} is a classic-style option and the modern style ignores it; \
                     pass style=\"classic\" {remedy}."
                );
                (name, message)
            })
            .collect()
    }

    /// Log each newly-set classic-only option ignored by a modern render.
    ///
    /// Port of `ChartDrawer._warn_classic_only_options`: the render still
    /// succeeds — the warning only makes the silence audible. Called by
    /// [`ChartDrawer::render_with_options`], the wheel-only
    /// renderers (the standalone modern entry counts as a modern render,
    /// like the source `generate_wheel_only_svg_string` modern arm) and
    /// the `save_*` file entry points through their `generate_*` call.
    /// The aspect-grid-only renderer takes no style and never warns, like
    /// the source. Repeated renders report each option once per drawer.
    pub(super) fn warn_classic_only_options(&self, effective_style: ChartStyle) {
        for (name, message) in self.pending_classic_only_warnings(effective_style) {
            self.warned_classic_only.borrow_mut().insert(name);
            log::warn!(target: "kerykeion_core::rendering::charts", "{message}");
        }
    }
}
