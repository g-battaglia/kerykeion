//! Chart drawer selection implementation.

use super::ChartDrawer;
use super::{
    Aspect, AstrologicalPoint, CelestialPointSetting, ChartPaletteAspect, ChartPoint, ChartType,
    DualPointSetting, GridPlanet, HashMap, HashSet, TransitAspectListOptions, Translator,
    composite_chart_title, decode_grid_point_name, default_chart_aspects_settings,
    default_chart_colors, describe_chart_parts, dual_return_chart_title, natal_chart_title,
    progression_aspect_list_title, progression_chart_title, return_aspect_list_title,
    return_label_keys, right_panel_triggered, single_return_chart_title,
    synastry_aspect_list_title, synastry_chart_title, transit_aspect_list_title,
    transit_chart_title,
};
use crate::foundation::models::SubjectRef;

/// The Source default Return title reads startswith on its stored local ISO.
/// A missing value retains its nominal AttributeError; it never becomes
/// an invented instant, empty label or dated subject. Custom titles bypass it.
fn required_iso(
    subject: SubjectRef<'_>,
) -> Result<&str, crate::rendering::aspect_grids::AspectListError> {
    subject.iso_formatted_local_datetime().ok_or_else(|| {
        crate::rendering::aspect_grids::AspectListError::Application(
            crate::KerykeionError::MissingField {
                name: "startswith",
                message: "'NoneType' object has no attribute 'startswith'".into(),
            },
        )
    })
}

impl<'a> ChartDrawer<'a> {
    /// Translator behind [`ChartDrawer::translate`], for info-row and grid
    /// passes that resolve their own labels (source
    /// `InfoSectionBuilder._translate` over the same drawer settings).
    #[must_use]
    pub fn translator(&self) -> &Translator {
        &self.translator
    }

    /// Natal subject behind this chart.
    pub(super) fn single_subject(&self) -> SubjectRef<'_> {
        self.single_data().subject
    }

    /// Longitudinal aspects behind this chart.
    pub(super) fn single_aspects(&self) -> &[Aspect] {
        self.single_data().aspects
    }

    /// Available grid setting rows in the constructor's exact activation order.
    ///
    /// Repeated names consume successive configured rows, preserving each row's
    /// glyph and identity. Dynamic rows keep the constructor order: newly made
    /// settings precede previously existing settings activated by that channel.
    /// Single charts retain rows whose exact name occurs among collected points;
    /// dual charts retain the full active union, including unpopulated rows.
    fn available_grid_settings(&self) -> Vec<&CelestialPointSetting> {
        let collected_names: Option<HashSet<&str>> = if self.data.is_dual() {
            None
        } else {
            Some(
                self.render_points(self.single_subject())
                    .into_iter()
                    .map(|point| point.name.as_str())
                    .collect(),
            )
        };
        self.active_grid_settings()
            .into_iter()
            .filter(|setting| {
                collected_names
                    .as_ref()
                    .is_none_or(|names| names.contains(setting.name.as_str()))
            })
            .collect()
    }

    /// All configured active rows in their original activation order.
    pub(super) fn active_grid_settings(&self) -> Vec<&CelestialPointSetting> {
        let mut occurrences: HashMap<&str, usize> = HashMap::new();
        self.active_setting_names
            .iter()
            .filter_map(|name| {
                let occurrence = occurrences.entry(name.as_str()).or_default();
                let setting = self
                    .planets_settings
                    .iter()
                    .filter(|setting| setting.name == *name)
                    .nth(*occurrence);
                *occurrence += 1;
                setting
            })
            .collect()
    }

    /// Single-wheel grid rows, preserving each available display setting.
    ///
    /// Presence filtering follows the source's collected-point names; rows keep
    /// their configured order even when calculation order differs.
    pub(super) fn grid_planets(&self) -> Vec<GridPlanet> {
        self.available_grid_settings()
            .into_iter()
            .map(Self::grid_planet)
            .collect()
    }

    /// Build one grid header from its complete display-setting row.
    ///
    /// Duplicate point names can select distinct symbols. The public row ID
    /// remains 32-bit; every internal grid call supplies the aligned wide IDs
    /// from `grid_setting_ids`, so out-of-range IDs never match a truncated one.
    fn grid_planet(setting: &CelestialPointSetting) -> GridPlanet {
        GridPlanet {
            name: setting.name.clone(),
            id: i32::try_from(setting.id).unwrap_or(0),
            is_active: true,
            glyph_id: setting.glyph_id.clone(),
        }
    }

    /// Configured 64-bit identities aligned to the available grid rows.
    ///
    /// These override the public row IDs before filtering or reversal. A slice
    /// preserves repeated names with different settings, unlike a name map.
    pub(super) fn grid_setting_ids(&self) -> Vec<i64> {
        self.available_grid_settings()
            .into_iter()
            .map(|setting| setting.id)
            .collect()
    }

    /// Display aspect names and angles supplied to the drawer.
    ///
    /// Grid filtering and list symbols use the caller's display settings, not
    /// the chart's calculation orbs or the built-in aspect names. This preserves
    /// custom names, duplicate rows, full signed display degrees and order. The
    /// borrowed palette is not converted into calculation settings; its orb is
    /// unused when drawing.
    pub(super) fn aspect_grid_settings(&self) -> &[ChartPaletteAspect] {
        &self.options.aspects_settings
    }

    /// Dual chart behind this renderer.
    ///
    /// # Panics
    ///
    /// Panics on single shapes; [`ChartDrawer::new`] only builds dual
    /// renderers over `Transit`/`Synastry`/`Progression`/`DualReturnChart`
    /// data.
    pub(super) fn dual_data(&self) -> super::data_view::DualView<'_> {
        super::data_view::dual_data(self.data)
    }

    /// Auto-generated dual title, or the caller's override.
    ///
    /// Transit mirrors `_get_chart_title` (`"<name> - Transits for <date>"`
    /// — the EN `transits` value keeps its `for` —, 50-char ellipsis
    /// truncation; the quoted renders are the English ones); Progression
    /// `"Progression: <first> — <second>"` (em dash, no date); DualReturnChart
    /// mirrors `"<first> - <ReturnLabel> <year|YYYY-MM>"` (a solar return
    /// carries the year alone, everything else year-month — the title is
    /// unambiguous with the year alone only for the yearly recurrence);
    /// Synastry mirrors `"Synastry: <first> and <second>"`. Every label
    /// resolves through the drawer's [`Translator`] (source
    /// `ChartDrawer._translate`).
    pub(super) fn dual_chart_title(
        &self,
        custom: Option<&str>,
    ) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
        if let Some(title) = custom {
            return Ok(title.to_owned());
        }
        if let Some(title) = &self.options.custom_title {
            return Ok(title.clone());
        }
        let dual = self.dual_data();
        Ok(match dual.chart_type {
            ChartType::Transit => transit_chart_title(
                dual.first_subject.name(),
                required_iso(dual.second_subject)?,
                &self.translator,
            ),
            ChartType::Progression => progression_chart_title(
                dual.first_subject.name(),
                dual.second_subject.name(),
                &self.translator,
            ),
            ChartType::DualReturnChart => dual_return_chart_title(
                dual.first_subject.name(),
                required_iso(dual.second_subject)?,
                dual.second_return_type,
                &self.translator,
            ),
            _ => synastry_chart_title(
                dual.first_subject.name(),
                dual.second_subject.name(),
                &self.translator,
            ),
        })
    }

    /// One sentence for a reader who cannot see the wheel: title, moment,
    /// place, house system and contents behind the first subject.
    ///
    /// Shared with [`ChartDrawer::chart_description`]: the source renders
    /// one `_get_chart_description` for every chart kind, counting the
    /// first subject's points (`available_planets_setting` is filtered to
    /// the first subject's collected names even on dual wheels).
    pub(super) fn dual_chart_description(&self, title: &str) -> String {
        let dual = self.dual_data();
        super::layout::describe_chart_with_subject(
            title,
            dual.first_subject,
            self.render_points(dual.first_subject).len(),
            dual.aspects.len(),
            &self.translator,
        )
    }

    /// Chart paint for one logical color key.
    ///
    /// Port of the `chart_colors_settings[…]` reads: the caller's
    /// [`ChartDrawerOptions::colors_settings`](crate::rendering::charts::ChartDrawerOptions::colors_settings) wins per key, falling back to
    /// the default table (documented adaptation — the source would raise
    /// `KeyError` on a caller-reduced map at render).
    pub(super) fn chart_color(&self, key: &str) -> String {
        self.options
            .colors_settings
            .get(key)
            .cloned()
            .unwrap_or_else(|| {
                default_chart_colors()
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| "#000000".to_owned())
            })
    }

    /// Glyph, tick and label ink for one point name.
    ///
    /// Port of the `available_planets_setting[…]["color"]` reads: the
    /// drawer's settings table (catalog defaults plus synthetic fixed-star
    /// entries) wins; unknown names fall back to black, like the source
    /// template-dictionary seeding.
    pub(super) fn point_ink(&self, name: &str) -> String {
        self.planets_settings
            .iter()
            .find(|setting| setting.name == name)
            .map(|setting| setting.color.clone())
            .unwrap_or_else(|| "#000000".to_owned())
    }

    /// Line and glyph ink for one aspect degree.
    ///
    /// Port of the `aspects_settings` reads behind `orb_color_*`: the
    /// caller's [`ChartDrawerOptions::aspects_settings`](crate::rendering::charts::ChartDrawerOptions::aspects_settings) wins per degree,
    /// falling back to the default table (documented adaptation, same as
    /// [`ChartDrawer::chart_color`]).
    pub(super) fn aspect_ink(&self, degree: i64) -> String {
        self.options
            .aspects_settings
            .iter()
            .find(|setting| setting.degree == degree)
            .map(|setting| setting.color.clone())
            .unwrap_or_else(|| {
                default_chart_aspects_settings()
                    .iter()
                    .find(|setting| setting.degree == degree)
                    .map(|setting| setting.color.clone())
                    .unwrap_or_else(|| "#000000".to_owned())
            })
    }

    /// Axis cusp colors in ASC/MC/DSC/IC order.
    ///
    /// Port of `ChartDrawer._axis_cusp_colors`: each angle takes its ink
    /// from the drawer's settings table by point name, so custom
    /// `celestial_points_settings` (different order or length) cannot
    /// misassign them. A missing axis — or an explicitly empty ink, like
    /// the source `or fallback` rule — falls back to the
    /// `houses_radix_line` chart color.
    pub(super) fn axis_cusp_colors(&self) -> [String; 4] {
        let fallback = self.chart_color("houses_radix_line");
        let ink = |name: &str| {
            self.planets_settings
                .iter()
                .find(|setting| setting.name == name)
                .map(|setting| setting.color.clone())
                .filter(|color| !color.is_empty())
                .unwrap_or_else(|| fallback.clone())
        };
        [
            ink("Ascendant"),
            ink("Medium_Coeli"),
            ink("Descendant"),
            ink("Imum_Coeli"),
        ]
    }

    /// Collect populated display points in the drawer's active settings order.
    ///
    /// Standard subject attributes take precedence, then the fixed-star channel,
    /// then selected midpoints. Channel names compare without case and treat
    /// spaces, hyphens and underscores alike; the last duplicate channel entry
    /// wins. Uncomputed points are skipped independently for each subject. The
    /// chart's selected names determine static rows, while dynamic channels
    /// always render. Calculation order on `subject.active_points` is unrelated
    /// to this display order and is preserved on the subject.
    pub(super) fn render_points<'s>(
        &'s self,
        subject: impl Into<SubjectRef<'s>>,
    ) -> Vec<&'s ChartPoint> {
        let subject = subject.into();
        if let Some(channels) = self.display_points {
            let second = self
                .second_subject_fields()
                .is_some_and(|owner| match (owner, subject) {
                    (SubjectRef::Dated(owner), SubjectRef::Dated(subject)) => {
                        std::ptr::eq(owner, subject)
                    }
                    (SubjectRef::Base(owner), SubjectRef::Base(subject)) => {
                        std::ptr::eq(owner, subject)
                    }
                    _ => false,
                });
            return if second {
                channels.second
            } else {
                channels.first
            }
            .iter()
            .collect();
        }
        self.project_render_points(subject, |point, _| point)
    }

    /// Select points once with their original subject storage locations.
    pub(super) fn render_point_sources<'s>(
        &self,
        subject: impl Into<SubjectRef<'s>>,
    ) -> Vec<(&'s ChartPoint, super::renderer::RenderPointSource)> {
        self.project_render_points(subject, |point, source| (point, source))
    }

    /// Apply a typed projection at the shared ordered point-selection boundary.
    fn project_render_points<'s, T>(
        &self,
        subject: impl Into<SubjectRef<'s>>,
        project: impl Fn(&'s ChartPoint, super::renderer::RenderPointSource) -> T,
    ) -> Vec<T> {
        use super::renderer::RenderPointSource;
        let subject = subject.into();
        let slug = |name: &str| name.trim().to_lowercase().replace([' ', '-'], "_");
        self.active_setting_names
            .iter()
            .filter_map(|name| {
                let direct = AstrologicalPoint::parse(name).ok().and_then(|kind| {
                    subject
                        .point(kind)
                        .map(|point| (point, RenderPointSource::Field(kind)))
                });
                let target = slug(name);
                let selected = super::preparation::choose_point(
                    direct,
                    || {
                        Ok::<_, std::convert::Infallible>(
                            subject
                                .fixed_stars()
                                .iter()
                                .enumerate()
                                .rev()
                                .find(|(_, point)| slug(&point.name) == target)
                                .map(|(index, point)| (point, RenderPointSource::FixedStar(index))),
                        )
                    },
                    || {
                        Ok(subject
                            .active_midpoints()
                            .iter()
                            .enumerate()
                            .rev()
                            .find(|(_, point)| slug(&point.name) == target)
                            .map(|(index, point)| {
                                (point, RenderPointSource::ActiveMidpoint(index))
                            }))
                    },
                    |_| Ok(true),
                );
                match selected {
                    Ok(value) => value.map(|(point, source)| project(point, source)),
                    Err(never) => match never {},
                }
            })
            .collect()
    }

    /// Classic per-subject settings in the source's available-row order.
    ///
    /// Exact collected names filter the complete active setting rows. Repeated
    /// names retain each occurrence's own glyph and indicator ink, matching
    /// the classic renderer's index-based settings lookup. Modern rings keep
    /// their separate name-based palette and glyph lookup.
    pub(super) fn dual_point_settings<'s>(
        &'s self,
        subject: impl Into<SubjectRef<'s>>,
    ) -> Vec<DualPointSetting> {
        let collected_names: HashSet<&str> = self
            .render_points(subject)
            .into_iter()
            .map(|point| point.name.as_str())
            .collect();
        self.available_grid_settings()
            .into_iter()
            .filter(|setting| collected_names.contains(setting.name.as_str()))
            .map(|setting| DualPointSetting {
                glyph_id: setting.glyph_id.clone(),
                color: setting.color.clone(),
                name: setting.name.clone(),
            })
            .collect()
    }

    /// Preserve configured group labels only when application diagnostics need them.
    pub(super) fn classic_diagnostic_settings<'s>(
        &'s self,
        subject: impl Into<SubjectRef<'s>>,
    ) -> Vec<super::ClassicPointSetting> {
        let collected_names: HashSet<&str> = self
            .render_points(subject)
            .into_iter()
            .map(|point| point.name.as_str())
            .collect();
        self.available_grid_settings()
            .into_iter()
            .filter(|setting| collected_names.contains(setting.name.as_str()))
            .map(|setting| super::ClassicPointSetting {
                name: setting.name.clone(),
                label: setting.label.clone(),
                color: setting.color.clone(),
                glyph_id: setting.glyph_id.clone(),
            })
            .collect()
    }

    /// Modern and grid documents retain the shared Classic layout log stage.
    pub(super) fn emit_classic_layout_diagnostics(
        &self,
    ) -> Result<(), crate::rendering::aspect_grids::AspectListError> {
        let Some(sink) = self.layout_diagnostics else {
            return Ok(());
        };
        let subject = if self.data.is_dual() {
            self.dual_data().first_subject
        } else {
            self.single_subject()
        };
        let points = self.render_points(subject);
        let rows = self.classic_diagnostic_settings(subject);
        use super::wheel::planets;
        let settings = rows
            .iter()
            .map(|row| planets::Setting {
                name: &row.name,
                label: &row.label,
                color: &row.color,
                glyph: row.glyph_id.as_deref(),
            })
            .collect::<Vec<_>>();
        planets::layout_diagnostics(&points, &settings, sink.0)
    }

    /// Per-point palette for one dual subject, sourced from the drawer's
    /// settings table (see [`ChartDrawer::point_ink`]).
    pub(super) fn dual_point_colors<'s>(
        &'s self,
        subject: impl Into<SubjectRef<'s>>,
    ) -> (HashMap<String, String>, String) {
        let mut colors = HashMap::new();
        for point in self.render_points(subject) {
            colors.insert(point.name.clone(), self.point_ink(&point.name));
        }
        (colors, "#000000".to_owned())
    }

    /// Title of the dual aspect-list panel.
    ///
    /// Transit mirrors `_aspect_list_title`
    /// (`"<first-name> - Transit aspects"` — the EN `transit_aspects`
    /// value keeps the lowercase `a`, not the call-site default),
    /// Progression its override (`"<first-name> - Progression Aspects"`),
    /// DualReturnChart its own (`"Natal-Return Aspects"`, hyphenated EN
    /// `return_aspects` value); Synastry renders
    /// `"<first-name> - <second-name> Synastry aspects"`. The names are
    /// raw (unlike the chart title, the source never truncates these).
    /// Every label resolves through the drawer's [`Translator`].
    pub(super) fn dual_aspect_list_title(&self) -> String {
        let dual = self.dual_data();
        match dual.chart_type {
            ChartType::Transit => {
                transit_aspect_list_title(dual.first_subject.name(), &self.translator)
            }
            ChartType::Progression => {
                progression_aspect_list_title(dual.first_subject.name(), &self.translator)
            }
            ChartType::DualReturnChart => return_aspect_list_title(&self.translator),
            _ => synastry_aspect_list_title(
                dual.first_subject.name(),
                dual.second_subject.name(),
                &self.translator,
            ),
        }
    }

    /// Active-point counts of the two dual subjects (first, second).
    ///
    /// Each side counts the points actually collected for that subject, like
    /// the source `_count_active_planets` sides (the crowding-warning star
    /// exclusion does not apply to panel-mode selection).
    pub(super) fn dual_active_counts(&self) -> (usize, usize) {
        let dual = self.dual_data();
        (
            self.render_points(dual.first_subject).len(),
            self.render_points(dual.second_subject).len(),
        )
    }

    /// Dual-grid rows in the constructor's global active settings order.
    ///
    /// The source uses `all_available_planets_setting` for the square grid,
    /// independently of which subject populated each point. Selected settings
    /// absent from both subjects still have grid headers and cells; duplicate
    /// names retain each configured row's own identity and symbol.
    pub(super) fn dual_aspect_grid_planets(&self) -> Vec<GridPlanet> {
        self.available_grid_settings()
            .into_iter()
            .map(Self::grid_planet)
            .collect()
    }

    /// Whether this dual chart's aspect panel belongs in the full-height
    /// right-side panel.
    ///
    /// Port of `ChartDrawer._is_right_panel_mode`: single wheels never
    /// qualify (this method only runs on dual shapes); `"table"` decides on
    /// the union row count, `"list"` on the taller of the two per-subject
    /// columns; both compare strictly above
    /// [`RIGHT_PANEL_POINTS_THRESHOLD`](crate::rendering::charts::RIGHT_PANEL_POINTS_THRESHOLD).
    pub(super) fn is_dual_right_panel_mode(&self) -> bool {
        let (first, second) = self.dual_active_counts();
        right_panel_triggered(
            self.options.double_chart_aspect_grid_type,
            first,
            second,
            self.dual_aspect_grid_planets().len(),
        )
    }

    /// Display aspect settings shared by the dual grid and aspect list.
    ///
    /// Both source helpers consume the drawer's configured name/angle rows,
    /// including custom aliases, as in [`ChartDrawer::aspect_grid_settings`].
    pub(super) fn dual_aspect_settings(&self) -> &[ChartPaletteAspect] {
        self.aspect_grid_settings()
    }

    /// Column count after which shorter aspect-list columns bottom-align.
    ///
    /// Port of the `max_columns=7` keyword on both
    /// `DualReturnChartRenderer.setup_aspects` list arms (every other dual
    /// renderer keeps the six-column default).
    pub(super) fn dual_aspect_list_max_columns(&self) -> usize {
        if self.dual_data().chart_type == ChartType::DualReturnChart {
            7
        } else {
            TransitAspectListOptions::default().max_columns
        }
    }

    /// Whether any drawn point of the single wheel carries a Gauquelin sector.
    ///
    /// Port of the `has_gauquelin` probes in `_setup_main_houses_grid`,
    /// `_setup_main_planet_grid` and `_setup_gauquelin_sectors`: one probe
    /// for all three arms, so the wheel ring, the side tables and the
    /// hit-area wedges switch together.
    pub(super) fn single_gauquelin_active(&self) -> bool {
        self.render_points(self.single_subject())
            .iter()
            .any(|point| point.gauquelin_sector.is_some())
    }

    /// Active points of the single wheel.
    ///
    /// Port of the primary side of `_count_active_planets` (single wheels
    /// carry no second subject). Like [`ChartDrawer::single_grid_x_shift`],
    /// this counts the drawn points rather than the full settings table
    /// (which also covers inactive catalog entries).
    pub(super) fn single_active_count(&self) -> usize {
        self.render_points(self.single_subject()).len()
    }

    /// Translated label of the return wheel (`"Solar Return"`, …, `"Return"`).
    ///
    /// Port of `BaseChartRenderer._return_label`: the source resolves
    /// [`return_label_keys`] against the second subject through the drawer
    /// translator, falling through to the neutral `"Return"` for anything
    /// unmapped. Here the kind travels on
    /// [`DualChartData::second_return_type`](crate::subjects::chart_data::DualChartData),
    /// so only dual charts with a return pair call this.
    pub(super) fn dual_return_label(&self) -> String {
        let (key, default) = return_label_keys(self.dual_data().second_return_type);
        self.translate(key, default)
    }

    /// Translated label of the outer wheel in the secondary planet-grid header.
    ///
    /// Port of `TransitChartRenderer._outer_wheel_label`, its
    /// `ProgressionChartRenderer` override and the DualReturnChart
    /// return-label header: the source resolves `"transit"` / `"progression"`
    /// through the drawer translator, and the DualReturnChart arm the
    /// specific return label. Synastry never calls it: its header prints the
    /// partner name instead.
    pub(super) fn dual_outer_wheel_label(&self) -> String {
        match self.dual_data().chart_type {
            ChartType::Progression => self.translate("progression", "Progression"),
            ChartType::DualReturnChart => self.dual_return_label(),
            _ => self.translate("transit", "Transit"),
        }
    }

    /// Translated label of the outer-wheel points in single-table house-comparison grids.
    ///
    /// Port of `TransitChartRenderer._comparison_return_point_label` and
    /// its `ProgressionChartRenderer` override: `"Transit Point"` /
    /// `"Progressed Point"` resolved through the drawer translator.
    /// DualReturnChart renders dual tables instead (like Synastry), so it
    /// keeps the base-class blank of its own
    /// `get_comparison_point_label` override.
    pub(super) fn dual_comparison_point_label(&self) -> String {
        match self.dual_data().chart_type {
            ChartType::Progression => self.translate("progressed_point", "Progressed Point"),
            ChartType::DualReturnChart => String::new(),
            _ => self.translate("transit_point", "Transit Point"),
        }
    }

    /// Translated label of the outer-wheel cusps in single-table cusp-comparison grids.
    ///
    /// Port of `TransitChartRenderer._comparison_cusp_label` and its
    /// `ProgressionChartRenderer` override: `"Transit Cusp"` /
    /// `"Progressed Cusp"` resolved through the drawer translator.
    /// DualReturnChart inherits the blank base-class cusp label (it has no
    /// `_comparison_cusp_label` override) and renders dual cusp tables.
    pub(super) fn dual_comparison_cusp_label(&self) -> String {
        match self.dual_data().chart_type {
            ChartType::Progression => self.translate("progressed_cusp", "Progressed Cusp"),
            ChartType::DualReturnChart => String::new(),
            _ => self.translate("transit_cusp", "Transit Cusp"),
        }
    }

    /// Display names of this dual chart's active points in chart order.
    ///
    /// Port of `ChartDrawer._get_active_point_display_names`: each resolved
    /// point name renders through the drawer [`Translator`] (source
    /// `language_map.get(key) or fallback_map.get(key) or key` — the
    /// underscore-vs-space slug difference on dynamic names is invisible to
    /// the length-based [`rough_text_width`](crate::rendering::charts::rough_text_width) estimator, so the decoded form
    /// doubles here).
    pub(super) fn dual_active_point_display_names(&self) -> Vec<String> {
        self.dual_data()
            .active_points
            .iter()
            .map(|name| decode_grid_point_name(self.translator(), name))
            .collect()
    }

    /// Theme CSS for the `$color_style_tag` placeholder: the selected
    /// theme's raw custom-property sheet (the template wraps it in its own
    /// `<style kr:node="Theme_Colors_Tag">` shell), or an empty string for
    /// unstyled charts (the source `set_up_theme(None)` arm). The sheet is
    /// compile-time embedded ([`ChartThemeName::css`](crate::rendering::charts::ChartThemeName::css)), not read from disk
    /// like the source `_load_cached_file` path.
    pub(super) fn color_style_tag(&self) -> String {
        self.options
            .theme
            .map_or_else(String::new, |theme| theme.css().to_owned())
    }

    /// Auto-generated chart title (Natal `"<name> - Birth Chart"`,
    /// `Composite` and single-return arms, all 50-char truncated with
    /// ellipsis), or the caller's override. Every label resolves through
    /// the drawer's [`Translator`]. The trailing arm reads Natal: single
    /// renderers only ever carry Natal/Composite/SingleReturnChart data
    /// (checked in `new()`), so the source's explicit `Natal` arm and its
    /// unknown-type fallback coincide here by construction.
    pub(super) fn chart_title(
        &self,
        custom: Option<&str>,
    ) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
        if let Some(title) = custom {
            return Ok(title.to_owned());
        }
        if let Some(title) = &self.options.custom_title {
            return Ok(title.clone());
        }
        let single = self.single_data();
        Ok(match single.chart_type {
            ChartType::Composite => {
                let info = single
                    .composite_info
                    .as_ref()
                    .expect("Composite wheels carry parents (checked in new())");
                composite_chart_title(
                    &info.first_subject().name,
                    &info.second_subject().name,
                    &self.translator,
                )
            }
            ChartType::SingleReturnChart => single_return_chart_title(
                single.subject.name(),
                required_iso(single.subject)?,
                single.single_return_type,
                &self.translator,
            ),
            _ => natal_chart_title(self.single_subject().name(), &self.translator),
        })
    }

    /// Single chart behind this renderer.
    ///
    /// # Panics
    ///
    /// Panics on dual shapes; [`ChartDrawer::new`] only builds single
    /// renderers over `Natal`/`Composite`/`SingleReturnChart` data.
    pub(super) fn single_data(&self) -> super::data_view::SingleView<'_> {
        super::data_view::single_data(self.data)
    }

    /// One sentence for a reader who cannot see the wheel: title, moment,
    /// place, house system and contents.
    ///
    /// Shared with [`ChartDrawer::dual_chart_description`]: the source
    /// renders one `_get_chart_description` for every chart kind.
    pub(super) fn chart_description(&self, title: &str) -> String {
        let subject = self.single_subject();
        describe_chart_parts(
            title,
            subject,
            self.render_points(subject).len(),
            self.single_aspects().len(),
            &self.translator,
            self.single_data()
                .composite_info
                .as_ref()
                .is_none_or(|info| info.is_diurnal().is_some()),
        )
    }

    /// Per-point palette: every active point renders in its theme ink.
    ///
    /// Sourced from the drawer's settings table (see
    /// [`ChartDrawer::point_ink`]); unknown names fall back to black, like
    /// the source template-dictionary seeding.
    pub(super) fn point_colors(&self) -> (HashMap<String, String>, String) {
        let mut colors = HashMap::new();
        for point in self.render_points(self.single_subject()) {
            colors.insert(point.name.clone(), self.point_ink(&point.name));
        }
        (colors, "#000000".to_owned())
    }

    /// Per-degree aspect palette for the `orb_color_*` fields, sourced from
    /// the drawer's aspect settings (see [`ChartDrawer::aspect_ink`]).
    pub(super) fn aspect_colors(&self) -> (HashMap<i64, String>, String) {
        let mut colors = HashMap::new();
        for setting in default_chart_aspects_settings() {
            colors.insert(setting.degree, self.aspect_ink(setting.degree));
        }
        for setting in &self.options.aspects_settings {
            colors.insert(setting.degree, setting.color.clone());
        }
        (colors, "#000000".to_owned())
    }

    /// Per-name aspect ink for the modern core from the configured table.
    /// Later entries replace earlier entries of the same name; omitted
    /// aspects remain absent so the core applies its own fallback ink.
    pub(super) fn aspect_name_inks(&self) -> HashMap<String, String> {
        let mut inks = HashMap::new();
        for setting in &self.options.aspects_settings {
            inks.insert(setting.name.clone(), setting.color.clone());
        }
        inks
    }

    /// Ordered cusp longitudes plus house numbers of the natal subject.
    pub(super) fn cusp_table(&self) -> (Vec<f64>, Vec<u8>) {
        let houses = self.single_subject().houses();
        let cusps: Vec<f64> = houses.iter().map(|h| h.abs_pos).collect();
        let numbers: Vec<u8> = (1..=houses.len() as u8).collect();
        (cusps, numbers)
    }
}
