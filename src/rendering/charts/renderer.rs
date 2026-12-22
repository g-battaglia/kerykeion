//! Customize prepared chart fields without replacing the native SVG renderer.
//!
//! A [`TemplateRenderer`] edits a dictionary much like a Python renderer's
//! template dictionary. Values are either plain display text or raw SVG according
//! to the field's role, not according to its Rust enum variant. Core prepares the
//! geometry, invokes the callback and packs bottom rows. Modern full-chart
//! replacement precedes text escaping; standalone wheel replacement occurs
//! during the following document-composition stage.
//! Postprocessing runs last; these entry points return text and never save files.

use super::{ChartDrawer, HashMap, RenderedChart, SvgRenderOptions};
use crate::rendering::aspect_grids::AspectListError;

mod fields;
mod output;

use fields::{belongs_to_section, escape_renderer_text_fields, into_renderer_text_fields};

/// Document shape requested from the same prepared chart and renderer callback.
///
/// Style is selected separately through [`SvgRenderOptions::style`]. All variants
/// still prepare the shared classic fields and invoke the extension before
/// document-specific replacements; a wheel-only request does not skip that work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SvgVariant {
    /// Complete chart: wheel, information panels and grids; accepts a custom title.
    Full,
    /// Standalone wheel with style-specific framing; ignores the per-render title.
    Wheel,
    /// Standalone aspect grid; ignores the per-render title and skips classic-only
    /// option warnings at this dispatch boundary.
    AspectGrid,
}

/// Key-selection group for [`renderer_section_fields`].
///
/// Selection copies only existing entries. It does not generate absent fragments,
/// impose drawing order or distinguish an empty value from a nonempty one.
#[derive(Clone, Copy, Debug)]
pub enum ChartSection {
    /// `background_circle`, `first_circle`, `second_circle`, `third_circle`,
    /// `transitRing` and `degreeRing`.
    Circles,
    /// Classic zodiac, houses, planets, wheel aspect lines and house overlays.
    Wheel,
    /// `makeAspectGrid` and `makeDoubleChartAspectList`.
    Aspects,
    /// `top_left_*` and `bottom_left_*` rows, `makeLunarPhase`, and the declared
    /// element/quality display keys.
    Info,
    /// Other `make*` tables, excluding wheel, aspects, lunar phase and house
    /// comparison fragments.
    Grids,
    /// `makeHouseComparisonGrid` only.
    Comparison,
}

/// Copy the prepared fields belonging to one renderer setup section.
///
/// # Arguments
///
/// * `fields`: prepared field names and values, typically from
///   [`ChartDrawer::renderer_sections`]. Values may be plain text or raw SVG.
/// * `section`: the exact key-selection rule described by [`ChartSection`].
///
/// # Returns
///
/// An independent map containing matching entries, including empty strings.
/// Neither the input nor its escaping is changed. Missing keys remain missing;
/// map iteration order is not a rendering order.
///
/// ```rust
/// use std::collections::HashMap;
/// use kerykeion_core::rendering::charts::{ChartSection, renderer_section_fields};
///
/// let prepared = HashMap::from([
///     ("makeAspects".into(), "<g />".into()),
///     ("top_left_1".into(), "A & B".into()),
/// ]);
/// let aspects = renderer_section_fields(&prepared, ChartSection::Wheel);
/// assert_eq!(aspects["makeAspects"], "<g />"); // Still raw SVG.
/// assert!(!aspects.contains_key("top_left_1"));
/// ```
#[must_use]
pub fn renderer_section_fields(
    fields: &HashMap<String, String>,
    section: ChartSection,
) -> HashMap<String, String> {
    fields
        .iter()
        .filter(|(key, _)| belongs_to_section(key, section))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

/// Original subject storage location of a selected chart point.
///
/// This projection lets a language binding retain the supplied public model
/// instance instead of reconstructing it from the typed drawing record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderPointSource {
    /// A declared public point field on the subject, identified by its typed name.
    Field(crate::foundation::points::AstrologicalPoint),
    /// Zero-based index in that subject's ordered fixed-star list.
    FixedStar(usize),
    /// Zero-based index in that subject's ordered active-midpoint list.
    ActiveMidpoint(usize),
}

/// Owned snapshot of display state returned by [`ChartDrawer::presentation`].
///
/// No SVG fragments or newly calculated astronomical positions are included.
/// Canvas dimensions and circle insets use SVG user-space pixels, not sky angles;
/// geographic coordinates use degrees. Parallel point-name/source vectors refer
/// to the same selected points in the same order.
#[derive(Debug)]
pub struct DrawerPresentation {
    /// Canvas width in SVG pixels.
    pub width: i64,
    /// Canvas height in SVG pixels.
    pub height: f64,
    /// Three classic circle inset radii, in SVG pixels.
    pub circle_radii: [f64; 3],
    /// `[latitude, longitude]` in degrees north/east. Missing coordinates become
    /// zero; composite coordinates are the arithmetic means of the parents.
    pub coordinates: [f64; 2],
    /// Display city, or `"Unknown"` for a missing/empty city. Composite charts
    /// deliberately return an empty string rather than a parent city.
    pub location: String,
    /// Raw Fire, Earth, Air and Water weights, in that order; not percentages.
    pub element_totals: [f64; 4],
    /// Raw Cardinal, Fixed and Mutable weights, in that order; not percentages.
    pub quality_totals: [f64; 3],
    /// Declared settings extended by the selected dynamic points.
    pub points: Vec<crate::configuration::chart_settings::CelestialPointSetting>,
    /// Complete active settings union in activation order.
    pub active_settings: Vec<crate::configuration::chart_settings::CelestialPointSetting>,
    /// Active settings populated by the first subject.
    pub first_settings: Vec<crate::configuration::chart_settings::CelestialPointSetting>,
    /// Active settings populated by the second subject.
    pub second_settings: Vec<crate::configuration::chart_settings::CelestialPointSetting>,
    /// Names actually populated by the first subject, in display order.
    pub first_point_names: Vec<String>,
    /// Original model locations for the first subject, in the same order.
    pub first_point_sources: Vec<RenderPointSource>,
    /// Names populated by the second subject, in display order; empty for a
    /// single-subject chart.
    pub second_point_names: Vec<String>,
    /// Second-subject model locations, aligned with `second_point_names`; empty
    /// for a single-subject chart.
    pub second_point_sources: Vec<RenderPointSource>,
    /// Notice text when more than 24 first-subject settings remain after excluding
    /// fixed-star names from either subject. `None` means no notice; this accessor
    /// returns the message but does not emit it.
    pub crowding_notice: Option<String>,
}

/// Caller customization of prepared chart template fields.
///
/// Geometry, chart selection and built-in fragments remain Core operations. The
/// mutable map is the working template dictionary; `prepared_sections` is the
/// read-only native preparation available to setup methods. Implementations may
/// add, replace or remove entries. An absent required substitution key is an
/// error; an existing empty string is a deliberate empty substitution.
///
/// Plain display text must be supplied unescaped: Core escapes designated text
/// fields later. SVG-fragment and styling fields are inserted as markup, not
/// escaped as text; treat caller-supplied fragments as trusted content. Choosing
/// [`TemplateValue::Text`] does not itself select either escaping policy.
///
/// # Field schema
///
/// The working map starts with prepared values **except** the five
/// [`ChartSection`] groups, `chart_font_family`, `lunar_phase_translate_y` and
/// `bottom_left_translate_y`. Core then supplies its element/quality rows and
/// empty `makeHouseSectors`/`makeGauquelinSectors` fragments. Canvas dimensions
/// `chart_width`/`chart_height` are floats; remaining `*_translate_y` values are
/// integers, all in SVG pixels. Other initial values are text. The read-only
/// `prepared_sections` map retains the native preparation, including section
/// values omitted from the working map; omitted sections are not automatically
/// copied back after the callback.
///
/// After packing, exactly these present keys pass through
/// [`crate::rendering::charts::escape_svg_text`]: `stringTitle`, `stringDescription`,
/// `top_left_0` through `top_left_5`, `bottom_left_0` through `bottom_left_5`,
/// `elements_string`, `fire_string`, `earth_string`, `air_string`, `water_string`,
/// `qualities_string`, `cardinal_string`, `fixed_string` and `mutable_string`.
/// Other keys are not escaped by this dictionary stage; raw fragments must
/// already contain any escaping needed inside their own markup.
///
/// See [`ChartDrawer::render_variant_with_renderer_and_postprocessor`] for the
/// subsequent field replacements and complete processing order.
///
/// # Example
///
/// This adapter restores all native prepared values, then changes only the full
/// chart's plain title. It accepts an existing drawer rather than fabricating
/// chart data or a supposedly complete template dictionary. The render call is
/// shown inside a function; executing it requires the caller's prepared drawer.
///
/// ```rust
/// use std::{collections::HashMap, convert::Infallible};
/// use kerykeion_core::rendering::charts::{
///     ChartDrawer, RenderedChart, RendererError, SvgRenderOptions,
///     TemplateRenderer, TemplateValue,
/// };
///
/// struct Retitle;
/// impl TemplateRenderer for Retitle {
///     type Error = Infallible;
///
///     fn render(
///         &mut self,
///         fields: &mut HashMap<String, TemplateValue>,
///         prepared_sections: &HashMap<String, String>,
///     ) -> Result<(), Self::Error> {
///         fields.extend(prepared_sections.iter().map(|(key, value)| {
///             (key.clone(), TemplateValue::Text(value.clone()))
///         }));
///         // Supply plain text: Core escapes the ampersand later.
///         fields.insert("stringTitle".into(), TemplateValue::Text("A & B".into()));
///         Ok(())
///     }
/// }
///
/// fn titled_chart(
///     drawer: &ChartDrawer<'_>,
/// ) -> Result<RenderedChart, RendererError<Infallible>> {
///     drawer.render_with_renderer(&SvgRenderOptions::default(), &mut Retitle)
/// }
/// ```
pub trait TemplateRenderer {
    /// Caller-defined failure, preserved as [`RendererError::Callback`].
    type Error;

    /// Edit the working dictionary once after native preparation succeeds.
    ///
    /// * `fields`: initialized scalar template values, mutable for this call.
    /// * `prepared_sections`: original, unpacked classic preparation. Use
    ///   [`renderer_section_fields`] to select a setup group without changing it.
    ///
    /// Return `Ok(())` to continue. Neither map is retained by Core after the
    /// render call; mutations do not change the borrowed chart data.
    ///
    /// # Errors
    ///
    /// Return the original extension error to stop before packing, composition
    /// and postprocessing. Core preserves it as [`RendererError::Callback`].
    fn render(
        &mut self,
        fields: &mut HashMap<String, TemplateValue>,
        prepared_sections: &HashMap<String, String>,
    ) -> Result<(), Self::Error>;

    /// Apply the host's chart-template declaration to the completed fields.
    ///
    /// Core has added layout values and escaped the display text. This is the
    /// point where a binding can validate its public template model and
    /// supply its declared defaults. Next, Core selects the wheel or grid
    /// projection and substitutes the SVG template.
    ///
    /// # Errors
    ///
    /// A declaration error stops before output and is returned as
    /// [`RendererError::Callback`]. The default accepts the supplied fields.
    fn validate_chart_template(
        &mut self,
        _fields: &mut HashMap<String, TemplateValue>,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// Declared scalar values supplied to a chart renderer's template dictionary.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum TemplateValue {
    /// Unescaped display text, styling or raw SVG; the template key determines
    /// which text fields Core escapes before substitution.
    Text(String),
    /// An integral canvas translation in pixels.
    Integer(i64),
    /// A canvas dimension in pixels.
    Float(f64),
}
impl TemplateValue {
    fn text(&self) -> std::borrow::Cow<'_, str> {
        use std::borrow::Cow;
        match self {
            Self::Text(value) => Cow::Borrowed(value),
            Self::Integer(value) => Cow::Owned(value.to_string()),
            Self::Float(value) => Cow::Owned(super::svg_num(*value)),
        }
    }

    /// Consume the scalar using the existing decimal or SVG float format.
    fn into_text(self) -> String {
        match self {
            Self::Text(value) => value,
            number => number.text().into_owned(),
        }
    }
}

/// A checked native template error or an unchanged caller-renderer failure.
#[derive(Debug)]
pub enum RendererError<E> {
    /// Checked native preparation, fragment, metadata, substitution or
    /// postprocessor failure.
    Template(AspectListError),
    /// Original extension failure, without formatting or reclassification.
    Callback(E),
}

impl<'a> ChartDrawer<'a> {
    /// Prepare classic renderer fields without running a custom renderer.
    ///
    /// Uses the drawer's data/options, no per-render title override, and leaves
    /// bottom rows unpacked and text unescaped. Element/quality keys are removed
    /// except for dual Transit/Progression charts, whose clearing fields remain.
    /// This is preparation, not a complete SVG document or a saved file.
    ///
    /// # Errors
    ///
    /// Propagates checked layout/fragment errors from single- or dual-chart
    /// preparation, including failures from an attached layout diagnostic sink.
    pub fn renderer_sections(&self) -> Result<HashMap<String, String>, AspectListError> {
        let fields = if self.data.is_dual() {
            self.dual_template_payload_text(super::ChartStyle::Classic, None, false, false)?
                .0
        } else {
            self.single_template_payload_text(super::ChartStyle::Classic, None, false, false)?
                .0
        };
        Ok(self.section_fields(fields))
    }

    /// Keep only rows the selected renderer actually writes to the callback.
    fn section_fields(&self, mut fields: HashMap<String, String>) -> HashMap<String, String> {
        let kind = self.data.chart_type();
        // Return charts reserve a blank third row for packing. A placeholder
        // must not overwrite content supplied by a custom renderer.
        if matches!(
            kind,
            super::ChartType::SingleReturnChart | super::ChartType::DualReturnChart
        ) {
            fields.remove("bottom_left_2");
        }
        let clears_distributions = matches!(
            kind,
            super::ChartType::Transit | super::ChartType::Progression
        );
        if !clears_distributions {
            for key in super::ELEMENT_QUALITY_KEYS {
                fields.remove(key);
            }
        }
        fields
    }

    /// Return the single subject, or the first subject of a dual chart.
    ///
    /// The result is a read-only view into the drawer's existing data, not a new
    /// subject calculation or a cloned Python-style model. Its references remain
    /// tied to the drawer borrow.
    pub fn first_subject_fields(&self) -> crate::foundation::models::SubjectRef<'_> {
        if self.data.is_dual() {
            self.dual_data().first_subject
        } else {
            self.single_data().subject
        }
    }

    /// Return a read-only second-subject view for a dual chart, otherwise `None`.
    ///
    /// As with [`Self::first_subject_fields`], no model is copied or recalculated;
    /// the view refers to data already held by this drawer.
    pub fn second_subject_fields(&self) -> Option<crate::foundation::models::SubjectRef<'_>> {
        self.data.is_dual().then(|| self.dual_data().second_subject)
    }

    /// Build the two relationship-score display rows used by the full chart.
    ///
    /// Uses the drawer's `show_relationship_score` option (default `false`), the
    /// dual chart's optional score, and the selected translator. A single chart
    /// supplies no score. These are display rows for later packing/escaping, not
    /// a complete SVG document; no score is calculated here.
    ///
    /// # Returns
    ///
    /// `(value_row, description_row)`: the first row is the translated
    /// `"Relationship Score"` label followed by `": "` and the supplied score value;
    /// the second is the translated band description. Each is fitted to its own
    /// information-row width with the established ellipsis policy. The description
    /// lookup key is `relationship_score_` plus the supplied band's lowercase text
    /// with spaces replaced by underscores; the supplied band is the fallback.
    /// If visibility is off or no score is available, returns two empty strings,
    /// not `None` or empty SVG fragments. A single chart therefore returns empty
    /// rows even when visibility is enabled. Text remains unescaped at this stage.
    ///
    /// # Errors
    ///
    /// Propagates checked width calculation errors for information rows 0 and 1.
    /// Hidden or absent scores return before those width calculations.
    pub fn relationship_score_rows(&self) -> Result<(String, String), AspectListError> {
        crate::rendering::info_rows::relationship_score_info_view(
            self.options.show_relationship_score,
            if self.data.is_dual() {
                self.dual_data().relationship_score
            } else {
                None
            },
            self.translator(),
        )
    }
    /// Snapshot prepared display state without rendering fragments or astronomy.
    ///
    /// Returns owned names/settings and model-location indices so an adapter can
    /// keep its original public point objects. See [`DrawerPresentation`] for
    /// units, ordering and missing-location defaults. The display location comes
    /// from the second subject for Transit, DualReturnChart and Progression,
    /// otherwise the first subject; composites use their parents' mean location.
    /// A crowding notice is returned as data, not logged by this method.
    ///
    /// # Errors
    /// Existing checked layout and comparison arithmetic failures propagate.
    pub fn presentation(&self) -> Result<DrawerPresentation, AspectListError> {
        let (width, height, subject, element_totals) = if self.data.is_dual() {
            let layout = self.dual_grown_layout();
            let right = self.is_dual_right_panel_mode();
            let panel = super::right_panel_aspect_params(
                layout.height,
                layout.offsets.aspect_list,
                layout.offsets.title,
                if right {
                    self.dual_left_content_right_edge()?
                } else {
                    0.0
                },
            );
            let data = self.dual_data();
            let subject = if matches!(
                data.chart_type,
                super::ChartType::Transit
                    | super::ChartType::DualReturnChart
                    | super::ChartType::Progression
            ) {
                data.second_subject
            } else {
                data.first_subject
            };
            (
                self.dual_canvas_width(layout.height, panel)?,
                layout.height,
                subject,
                data.element_totals,
            )
        } else {
            let data = self.single_data();
            let width = if self.options.auto_size {
                self.single_canvas_width(self.effective_grid_x_shift())?
            } else {
                i64::from(super::NATAL_CHART_WIDTH)
            };
            (
                width,
                self.single_grown_layout().height,
                data.subject,
                data.element_totals,
            )
        };
        let (location, latitude, longitude) = if !self.data.is_dual()
            && let Some(composite) = self.single_data().composite_info
        {
            (
                String::new(),
                (composite.first_subject().lat + composite.second_subject().lat) / 2.0,
                (composite.first_subject().lng + composite.second_subject().lng) / 2.0,
            )
        } else {
            (
                subject
                    .city()
                    .filter(|value| !value.is_empty())
                    .unwrap_or("Unknown")
                    .to_owned(),
                subject.lat().unwrap_or(0.0),
                subject.lng().unwrap_or(0.0),
            )
        };
        let radii = if self.data.is_dual() {
            (
                super::SINGLE_WHEEL_FIRST_CIRCLE,
                super::SINGLE_WHEEL_SECOND_CIRCLE,
                super::SINGLE_WHEEL_THIRD_CIRCLE,
            )
        } else {
            self.classic_radii()
        };
        let first = self.first_subject_fields();
        let first_selected = self.render_point_sources(first);
        let first_point_names: Vec<_> = first_selected
            .iter()
            .map(|(point, _)| point.name.clone())
            .collect();
        let first_point_sources = first_selected
            .into_iter()
            .map(|(_, source)| source)
            .collect();
        let second_selected = self
            .second_subject_fields()
            .map(|subject| self.render_point_sources(subject))
            .unwrap_or_default();
        let second_point_names: Vec<String> = second_selected
            .iter()
            .map(|(point, _)| point.name.clone())
            .collect();
        let second_point_sources = second_selected
            .into_iter()
            .map(|(_, source)| source)
            .collect();
        let dynamic_stars: Vec<_> = self
            .data
            .subjects()
            .into_iter()
            .flat_map(|subject| subject.fixed_stars())
            .map(|point| point.name.as_str())
            .collect();
        let active_settings: Vec<_> = self.active_grid_settings().into_iter().cloned().collect();
        let first_settings: Vec<_> = active_settings
            .iter()
            .filter(|point| first_point_names.contains(&point.name))
            .cloned()
            .collect();
        let second_settings: Vec<_> = active_settings
            .iter()
            .filter(|point| second_point_names.contains(&point.name))
            .cloned()
            .collect();
        let crowding_count = first_settings
            .iter()
            .filter(|point| !dynamic_stars.contains(&point.name.as_str()))
            .count();
        Ok(DrawerPresentation {
            width,
            height,
            circle_radii: [radii.0, radii.1, radii.2],
            coordinates: [latitude, longitude],
            location,
            element_totals,
            quality_totals: if self.data.is_dual() { self.dual_data().quality_totals } else { self.single_data().quality_totals },
            points: self.planets_settings.clone(),
            active_settings,
            first_settings,
            second_settings,
            first_point_names,
            second_point_names,
            first_point_sources,
            second_point_sources,
            crowding_notice: (crowding_count > 24).then(|| format!("ChartDrawer detected {crowding_count} active celestial points; rendering may look crowded beyond 24.")),
        })
    }
    /// Render a full chart with a custom field renderer and native postprocessing.
    ///
    /// * `options`: per-call options; the default disables minification and CSS
    ///   variable removal and supplies no title/style/ring/glyph override.
    /// * `renderer`: edits the working fields once if preparation succeeds.
    ///   Its template declaration runs after packing and escaping.
    ///
    /// Returns owned SVG text plus template/style metadata, without writing files.
    /// Native postprocessing uses `options.minify` and
    /// `options.remove_css_variables`; the optimizer can warn and use its fallback
    /// on malformed/unsupported SVG. For the full ordering and classic-only option
    /// warnings, see [`Self::render_variant_with_renderer_and_postprocessor`].
    ///
    /// # Errors
    /// Returns the original callback failure or an existing checked fragment,
    /// template or metadata error before producing output.
    pub fn render_with_renderer<R: TemplateRenderer>(
        &self,
        options: &SvgRenderOptions,
        renderer: &mut R,
    ) -> Result<RenderedChart, RendererError<R::Error>> {
        self.render_with_renderer_and_postprocessor(options, renderer, &mut |svg, minify, css| {
            Ok(super::apply_svg_post_processing(svg, minify, css))
        })
    }

    /// Render a full chart using an explicitly supplied postprocessor.
    ///
    /// Equivalent to [`Self::render_variant_with_renderer_and_postprocessor`] with
    /// [`SvgVariant::Full`]. `options` and `renderer` have the same meaning as in
    /// [`Self::render_with_renderer`]. `postprocess` receives the completed SVG,
    /// minify flag and CSS-variable-removal flag, in that order. Its returned text
    /// replaces the document; native postprocessing is not additionally applied.
    ///
    /// This boundary lets an I/O adapter release its execution lock while native
    /// image resources are read. The renderer itself neither opens an output file
    /// nor takes ownership of terminal delivery.
    ///
    /// # Errors
    ///
    /// Preserves the original extension failure as [`RendererError::Callback`];
    /// native preparation/composition and postprocessor errors use
    /// [`RendererError::Template`].
    pub fn render_with_renderer_and_postprocessor<R, F>(
        &self,
        options: &SvgRenderOptions,
        renderer: &mut R,
        postprocess: &mut F,
    ) -> Result<RenderedChart, RendererError<R::Error>>
    where
        R: TemplateRenderer,
        F: FnMut(&str, bool, bool) -> Result<String, AspectListError>,
    {
        self.render_variant_with_renderer_and_postprocessor(
            SvgVariant::Full,
            options,
            renderer,
            postprocess,
        )
    }

    /// Render a selected document with custom field and postprocessing callbacks.
    ///
    /// # Arguments
    ///
    /// * `variant`: full chart, standalone wheel or standalone aspect grid.
    /// * `options`: per-render style/ring/glyph overrides (`None` keeps drawer
    ///   settings), title override for `Full` only, and two postprocessing flags.
    ///   Defaults leave overrides absent and both flags `false`. For `Full`,
    ///   `Some("")` supplies an empty title; `None` uses the drawer's custom title
    ///   when present, then its generated default. The callback may replace the
    ///   prepared title like any other permitted field.
    /// * `renderer`: mutable callback receiving classic working fields and
    ///   read-only native preparation, even when modern output was requested.
    /// * `postprocess`: callback receiving `(&svg, minify, remove_css_variables)`;
    ///   it returns the final SVG text and is called once only after composition.
    ///
    /// Apply render overrides and issue classic-only warnings for non-grid
    /// variants. Prepare native classic fields and invoke [`TemplateRenderer::render`].
    /// Pack the returned bottom rows and lunar-disc placement, escape display
    /// text, then apply [`TemplateRenderer::validate_chart_template`]. Project
    /// the completed fields to SVG text and compose the selected variant with
    /// its modern wheel, framing and metadata. The postprocessor receives the
    /// composed SVG. See [`TemplateRenderer`] for the escaped-key list.
    ///
    /// # Field replacements
    ///
    /// Core restores `chart_font_family` after packing, overriding any renderer
    /// value. Packing rewrites `bottom_left_0` through `bottom_left_5` (missing rows
    /// start empty) and the pixel offsets `lunar_phase_translate_y` and
    /// `bottom_left_translate_y`. A lunar disc is present for packing only when
    /// `makeLunarPhase` exists and is nonempty.
    ///
    /// For modern `Full` output, `background_circle` becomes the native modern
    /// wheel, and Core empties `makeZodiac`, `first_circle`, `second_circle`,
    /// `third_circle`, `transitRing`, `degreeRing`, `makeHouses`, `makePlanets`,
    /// `makeAspects`, `makeHouseSectors` and `makeGauquelinSectors`.
    /// After text escaping, modern `Wheel` composition instead replaces
    /// `makeModernHoroscope` and sets `viewbox` to `"0 0 100 100"`;
    /// classic `Wheel` replaces `viewbox` with its
    /// tight wheel framing. `AspectGrid` replaces both `viewbox` and
    /// `makeAspectGrid` with the native grid framing/component, so a callback grid
    /// fragment is not the final standalone grid.
    ///
    /// Full/wheel composition then applies glyph-coordinate rebasing where
    /// applicable, projected-house metadata and analysis metadata before
    /// postprocessing. Grid-only output projects the aspect grid and substitutes
    /// its own template.
    ///
    /// # Returns
    ///
    /// Owned [`RenderedChart`] with the postprocessor's text and the composed
    /// template/style metadata. No file is created. Both file and string adapters
    /// can use this same owner; no alternate SVG engine runs.
    ///
    /// # Errors
    ///
    /// Preparation, layout-diagnostic, packing-related composition, metadata,
    /// missing-template-key and postprocessor failures retain the checked native
    /// error in [`RendererError::Template`]. A renderer failure is preserved without
    /// formatting as [`RendererError::Callback`]. A failure prevents subsequent
    /// stages from running; callbacks' own side effects are not rolled back.
    pub fn render_variant_with_renderer_and_postprocessor<R, F>(
        &self,
        variant: SvgVariant,
        options: &SvgRenderOptions,
        renderer: &mut R,
        postprocess: &mut F,
    ) -> Result<RenderedChart, RendererError<R::Error>>
    where
        R: TemplateRenderer,
        F: FnMut(&str, bool, bool) -> Result<String, AspectListError>,
    {
        let style = options.style.unwrap_or(self.options.style);
        let override_drawer = self.geometry_override(options);
        let drawer = override_drawer.as_ref().unwrap_or(self);
        if variant != SvgVariant::AspectGrid {
            self.warn_classic_only_options(style);
        }
        let title = if variant == SvgVariant::Full {
            options.custom_title.as_deref()
        } else {
            None
        };
        let (fields, growth, wheel_y) = if drawer.data.is_dual() {
            let (fields, y) = drawer
                .dual_template_payload_text(super::ChartStyle::Classic, title, false, false)
                .map_err(RendererError::Template)?;
            (fields, 1.0, y)
        } else {
            drawer
                .single_template_payload_text(super::ChartStyle::Classic, title, false, false)
                .map_err(RendererError::Template)?
        };
        let prepared_sections = drawer.section_fields(fields);
        let mut fields = drawer
            .initial_renderer_fields(&prepared_sections)
            .map_err(RendererError::Template)?;
        renderer
            .render(&mut fields, &prepared_sections)
            .map_err(RendererError::Callback)?;
        // The renderer owns the plain rows and lunar-disc presence. Finish
        // the common template before narrowing it to an output variant.
        drawer.pack_renderer_bottom_fields(&mut fields);
        fields.insert(
            "chart_font_family".to_owned(),
            TemplateValue::Text(super::CHART_TEXT_FONT_FAMILY.to_owned()),
        );
        escape_renderer_text_fields(&mut fields);
        renderer
            .validate_chart_template(&mut fields)
            .map_err(RendererError::Callback)?;
        let mut fields = into_renderer_text_fields(fields);
        drawer
            .replace_renderer_modern_full_fields(&mut fields, style, variant)
            .map_err(RendererError::Template)?;
        let mut result = drawer
            .compose_renderer_variant(variant, &mut fields, style, growth, wheel_y)
            .map_err(RendererError::Template)?;
        drawer
            .append_ephemeris_notes(&mut result.svg)
            .map_err(AspectListError::Application)
            .map_err(RendererError::Template)?;
        result.svg = postprocess(&result.svg, options.minify, options.remove_css_variables)
            .map_err(RendererError::Template)?;
        Ok(result)
    }
}
