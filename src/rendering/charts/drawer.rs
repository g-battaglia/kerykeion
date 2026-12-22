//! Construct drawers over existing chart data and prepare display/file names.
//!
//! Construction borrows typed or admitted stored data; it does not calculate a
//! new subject or write output. Filename helpers return stems/paths only. Rendering
//! and saving remain separate operations on the resulting [`ChartDrawer`].

use super::{
    ChartData, ChartDrawer, ChartDrawerOptions, ChartLanguage, ChartPoint, ChartType, HashSet,
    KerykeionError, PathBuf, RefCell, Result, Translator, build_dynamic_fixed_star_settings,
    build_dynamic_midpoint_settings, return_label_keys,
};

/// Replace path separators and traversal-like sequences in a filename stem.
///
/// Subject names and custom filenames are user-controlled and may hold
/// path separators or traversal sequences. Nul bytes, `/` and `\` become
/// `_`, every `..` sequence collapses to `_` (repeated until none
/// remains), leading dots (hidden files / relative tricks) become
/// underscores, and an empty result falls back to `"_"`.
///
/// `name` is a stem, not a directory or a path to open. The result has no added
/// extension, and no filesystem access occurs. This is the chart naming policy,
/// not a general platform filename validator: reserved device names, filename
/// length limits and other operating-system restrictions are not checked.
///
/// ```rust
/// use kerykeion_core::rendering::charts::sanitize_output_basename;
/// assert_eq!(sanitize_output_basename("John Lennon"), "John Lennon");
/// assert_eq!(sanitize_output_basename("a/b\\c"), "a_b_c");
/// assert_eq!(sanitize_output_basename("...hidden"), "_.hidden");
/// assert_eq!(sanitize_output_basename(""), "_");
/// ```
pub fn sanitize_output_basename(name: &str) -> String {
    let mut value = name.to_owned();
    for pattern in ["\0", "/", "\\"] {
        value = value.replace(pattern, "_");
    }
    while value.contains("..") {
        value = value.replace("..", "_");
    }
    // Leading dots are ASCII, so their character count is also a byte offset.
    let leading_dots = value.chars().take_while(|&ch| ch == '.').count();
    value = format!("{}{}", "_".repeat(leading_dots), &value[leading_dots..]);
    if value.is_empty() {
        "_".to_owned()
    } else {
        value
    }
}

/// Build the default, unsanitized file stem for a chart and output variant.
///
/// # Arguments
///
/// * `data`: already-computed chart data; naming uses the single/first subject's
///   name, chart type and optional secondary return kind.
/// * `external_view`: selects the `ExternalNatal` alias only for Natal charts
///   whose `suffix` is exactly `" - Classic Wheel Only"` or
///   `" - Aspect Grid Only"`. It does not rename other chart types or suffixes.
/// * `suffix`: appended verbatim, including any desired separator/spacing.
///
/// A `DualReturnChart` stem also includes the English return label obtained through
/// [`return_label_keys`], using `"Return"` when no specific kind is available.
/// This label is not localized. No extension or output directory is added and
/// no file is opened. See [`sanitize_output_basename`] and
/// [`ChartDrawer::default_filename`] for the surrounding naming lifecycle.
pub fn default_filename_suffix(data: &ChartData, external_view: bool, suffix: &str) -> String {
    source_filename_suffix(
        super::data_view::ChartSource::Typed(data),
        external_view,
        suffix,
    )
}

/// Apply the shared stem policy to typed or admitted stored field views.
///
/// Both variants read the original subject name without reconstructing a model.
/// The supplied suffix remains verbatim; sanitization and file creation belong
/// to later output stages.
pub(super) fn source_filename_suffix(
    data: super::data_view::ChartSource<'_>,
    external_view: bool,
    suffix: &str,
) -> String {
    let (chart_type, first_name, second_return_type) = match data.is_dual() {
        false => {
            let view = super::data_view::single_data(data);
            (view.chart_type, view.subject.name(), None)
        }
        true => {
            let view = super::data_view::dual_data(data);
            (
                view.chart_type,
                view.first_subject.name(),
                view.second_return_type,
            )
        }
    };
    if chart_type == ChartType::DualReturnChart {
        let (_, english_label) = return_label_keys(second_return_type);
        return format!(
            "{first_name} - {} Chart - {english_label}{suffix}",
            chart_type.as_str()
        );
    }
    let alias = (suffix == " - Classic Wheel Only" || suffix == " - Aspect Grid Only")
        && external_view
        && chart_type == ChartType::Natal;
    let chart_type_name = if alias {
        "ExternalNatal"
    } else {
        chart_type.as_str()
    };
    format!("{first_name} - {chart_type_name} Chart{suffix}")
}

/// Default output directory for chart files: the user's home directory.
///
/// Reads nonempty `HOME`, then nonempty `USERPROFILE`, on every platform.
/// These are environment values, not a platform account-database lookup. Relative
/// paths are returned as supplied; this helper does not expand `~`, check that a
/// directory exists, create it or test write permissions. It selects a path only;
/// errors opening or creating chart output belong to the later save operation.
///
/// # Errors
///
/// Returns [`KerykeionError::IoError`] when no home directory can be
/// determined because both environment values are absent or empty.
pub fn default_output_dir() -> Result<PathBuf> {
    for key in ["HOME", "USERPROFILE"] {
        if let Some(dir) = std::env::var_os(key) {
            let dir = PathBuf::from(dir);
            if !dir.as_os_str().is_empty() {
                return Ok(dir);
            }
        }
    }
    Err(KerykeionError::io_diagnostic(
        String::new(),
        "Could not determine the home directory: set HOME (or USERPROFILE on Windows) or pass an explicit output path.",
        std::io::ErrorKind::NotFound,
    ))
}

/// Truncate a display name by Unicode scalar count, including an ellipsis.
///
/// Names within `max_length` pass through unchanged. Longer names retain
/// `max_length − 1` scalars followed by `"…"`; neither bytes nor grapheme clusters
/// determine the budget. This preserves the required ellipsis on chart/grid
/// titles, including names containing supplementary-plane characters.
///
/// Compatibility limit: for a nonempty name with `max_length == 0`, this helper
/// returns a bare ellipsis, whereas the Python negative slice keeps all but the
/// last character before adding the ellipsis. The established callers use
/// positive budgets (8, 18 or 50), for which the rules agree.
pub(super) fn truncate_name_ellipsis(name: &str, max_length: usize) -> String {
    if name.chars().count() <= max_length {
        name.to_owned()
    } else {
        let kept: String = name.chars().take(max_length.saturating_sub(1)).collect();
        format!("{kept}…")
    }
}

/// Trim a name and truncate its first ASCII-space-delimited part.
///
/// Leading/trailing whitespace is removed before splitting on the literal space
/// character, not on all Unicode whitespace: an embedded tab does not end the
/// first part. An empty part falls back to the trimmed whole name. The
/// `max_length` scalar budget and zero-budget caveat are those of
/// [`truncate_name_ellipsis`]. House-comparison labels use this first-name form;
/// the dual diurnality row in [`crate::rendering::info_rows`] uses the same rule at width 50.
pub(crate) fn truncate_first_word(name: &str, max_length: usize) -> String {
    let stripped = name.trim();
    let first = stripped.split(' ').next().unwrap_or("");
    truncate_name_ellipsis(if first.is_empty() { stripped } else { first }, max_length)
}

/// Estimate text width in SVG pixels for canvas auto-sizing.
///
/// `text` is display text, not markup; `font_size` is the required size in SVG
/// pixels. For nonempty text the estimate is `max(s, n × s × 0.7)`, where `s` is
/// `font_size` and `n` is the Unicode scalar count; empty text has width `0.0`.
/// No font shaping or grapheme measurement is performed.
///
/// This deliberately generous average, used for planet grids, legends and canvas
/// sizing, is not the measured glyph table
/// ([`crate::rendering::glyph_metrics::estimate_text_width`]). Substituting measured advances
/// changes established baseline placement and canvas width. Python's optional
/// font size of 12 is a required argument here; callers choose the size explicitly.
///
/// ```rust
/// use kerykeion_core::rendering::charts::rough_text_width;
/// assert_eq!(rough_text_width("", 10.0), 0.0);
/// assert_eq!(rough_text_width("Sun", 10.0), 21.0);
/// ```
pub fn rough_text_width(text: &str, font_size: f64) -> f64 {
    super::layout::typed_rough_text_width(text, font_size)
}
impl<'a> ChartDrawer<'a> {
    /// Build a drawer using [`ChartDrawerOptions::default`].
    ///
    /// The defaults select the classic color theme, modern wheel style, English
    /// labels, medium glyphs, automatic sizing with 20 SVG pixels of padding and
    /// list-style dual aspect panels. No custom title or language pack is supplied;
    /// all display-flag/table defaults are listed in [`ChartDrawerOptions`].
    ///
    /// `data` is already computed and remains borrowed for the drawer's lifetime:
    /// think of a read-only view of an existing Python model, not a new subject
    /// factory call. Construction does not render SVG, save files or select an
    /// output directory.
    ///
    /// # Errors
    ///
    /// Uses the same chart-kind, composite-parent and checked percentage-panel
    /// validation as [`Self::with_options`].
    pub fn new(data: &'a ChartData) -> Result<Self> {
        Self::with_options(data, ChartDrawerOptions::default())
    }

    /// Build a drawer over already-computed chart data with explicit options.
    ///
    /// # Arguments
    ///
    /// * `data`: borrowed chart data, retained rather than copied/recalculated.
    /// * `options`: owned display/localization/settings values. Start with
    ///   [`ChartDrawerOptions::default`] for the defaults used by [`Self::new`].
    ///
    /// Construction validates translation, chart shape and percentage panels before
    /// returning the drawer. Point settings are copied/extended for dynamic fixed
    /// stars and active midpoints; the input chart data is not mutated. Rendering
    /// and output-file creation are separate operations.
    ///
    /// Single `Natal`, `Composite` and `SingleReturnChart` charts render in
    /// either style; dual `Transit`, `Synastry`, `Progression` and
    /// `DualReturnChart` charts render in the classic or the modern style
    /// as requested. A `Composite` wheel needs its parents alongside
    /// (the actual canonical model, or legacy
    /// [`SingleChartData::composite_info`](crate::subjects::chart_data::SingleChartData::composite_info)); without them construction
    /// fails here (not mid-render) with
    /// [`KerykeionError::UnsupportedCapability`].
    ///
    /// # Errors
    ///
    /// Returns `UnsupportedCapability` for a `Composite` wheel without
    /// parent metadata. The typed composite chart-data entry point supplies
    /// these parents; manually assembled chart data must supply them too.
    /// Percentage-panel conversion/capacity errors propagate here, before a
    /// renderer is returned. Immutable chart data and private translator/options
    /// permit the checked labels to be reused without a later numeric failure.
    ///
    /// Returns `InvalidConfiguration` when `options.language_pack` fails
    /// pack validation (the Python API reports a Pydantic validation error);
    /// see [`Translator::with_pack`]. A
    /// custom code requires a pack; a new code requires a complete model,
    /// validated by [`Translator::with_custom_language`]. The
    /// Python API's other constructor-time value checks (unknown `theme`,
    /// `chart_language` or `double_chart_aspect_grid_type` raising
    /// `KerykeionException`) have no Rust counterpart: the typed
    /// [`ChartThemeName`](crate::rendering::charts::ChartThemeName), [`ChartLanguage`] and
    /// [`DoubleChartAspectGridType`](crate::rendering::charts::DoubleChartAspectGridType) fields are valid by construction.
    pub fn with_options(data: &'a ChartData, options: ChartDrawerOptions) -> Result<Self> {
        Self::with_source(super::data_view::ChartSource::Typed(data), options)
    }

    /// Build a drawer over an already-admitted stored chart document.
    ///
    /// `data` remains borrowed for the drawer's lifetime and `options` is owned,
    /// as in [`Self::with_options`]. This is not a JSON parsing or rendering step:
    /// it retains the stored subjects/analyses and lossless percentage metadata.
    /// Labels are still allocated from supplied float totals; stored percentage
    /// integers do not alter SVG geometry or the allocator inputs.
    ///
    /// # Errors
    /// Returns the same option, chart-kind, composite-parent and checked panel
    /// errors as [`Self::with_options`], before a renderer is returned.
    pub fn with_stored_options(
        data: &'a crate::subjects::chart_data::StoredChartDocument,
        options: ChartDrawerOptions,
    ) -> Result<Self> {
        Self::with_source(super::data_view::ChartSource::Stored(data), options)
    }

    /// Initialize either data view in the same order: validate translation,
    /// activate declared/dynamic settings, validate chart shape, then prepare
    /// percentage labels. Return no drawer if any checked stage fails.
    fn with_source(
        data: super::data_view::ChartSource<'a>,
        mut options: ChartDrawerOptions,
    ) -> Result<Self> {
        let translator = match (&options.custom_language_code, &options.language_pack) {
            (Some(code), Some(pack)) => Translator::with_custom_language(code, pack)?,
            (Some(code), None) => {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "language_pack is required for custom language {code}"
                )));
            }
            (None, Some(pack)) => Translator::with_pack(options.chart_language, pack)?,
            (None, None) => Translator::new(options.chart_language),
        };
        let direct_labels = super::ephemeris_notes::overrides(options.language_pack.as_ref())?;
        options.ephemeris_note_labels.extend(direct_labels);
        let subjects = data.subjects();
        let active_points = data.active_points();
        let mut planets_settings = options.celestial_points_settings.clone();
        let mut active_setting_names: Vec<String> = planets_settings
            .iter_mut()
            .filter(|setting| active_points.contains(&setting.name))
            .map(|setting| {
                setting.is_active = Some(true);
                setting.name.clone()
            })
            .collect();
        for is_midpoint in [false, true] {
            let mut names = Vec::new();
            for subject in &subjects {
                let channel = if is_midpoint {
                    subject.active_midpoints()
                } else {
                    subject.fixed_stars()
                };
                for point in channel {
                    if !point.name.is_empty() && !names.contains(&point.name) {
                        names.push(point.name.clone());
                    }
                }
            }
            let extras = if is_midpoint {
                build_dynamic_midpoint_settings(&names, &planets_settings)
            } else {
                build_dynamic_fixed_star_settings(&names, &planets_settings)
            };
            for mut extra in extras {
                extra.is_active = Some(true);
                active_setting_names.push(extra.name.clone());
                planets_settings.push(extra);
            }
            // A dynamic channel can contain a point with an existing static
            // setting. The source activates it after newly generated entries.
            for name in names {
                if !active_setting_names.contains(&name)
                    && let Some(setting) = planets_settings
                        .iter_mut()
                        .find(|setting| setting.name == name)
                {
                    setting.is_active = Some(true);
                    active_setting_names.push(name);
                }
            }
        }
        let element_quality_rows = match data.is_dual() {
            false => {
                let single = super::data_view::single_data(data);
                match single.chart_type {
                    ChartType::Natal | ChartType::SingleReturnChart => {},
                    ChartType::Composite if single.composite_info.is_some() => {},
                    ChartType::Composite => return Err(KerykeionError::UnsupportedCapability {
                        operation: "rendering Composite charts without parent metadata".to_owned(),
                        reason: "Composite wheels require composite_info with both parent subjects".to_owned(),
                    }),
                    _ => return Err(KerykeionError::UnsupportedCapability {
                        operation: format!("rendering {} charts", single.chart_type.as_str()),
                        reason: "this renderer slice draws Natal, Composite and SingleReturnChart single-wheel charts".to_owned(),
                    }),
                }
                super::primitives::element_quality_strings_from_totals(
                    &translator,
                    single.element_totals,
                    single.quality_totals,
                )?
            }
            true => {
                let dual = super::data_view::dual_data(data);
                if !matches!(
                    dual.chart_type,
                    ChartType::Transit
                        | ChartType::Synastry
                        | ChartType::Progression
                        | ChartType::DualReturnChart
                ) {
                    return Err(KerykeionError::UnsupportedCapability {
                        operation: format!("rendering {} charts", dual.chart_type.as_str()),
                        reason: "dual wheels draw Transit, Synastry, Progression and DualReturnChart data only".to_owned(),
                    });
                }
                super::primitives::element_quality_strings_from_totals(
                    &translator,
                    dual.element_totals,
                    dual.quality_totals,
                )?
            }
        };
        Ok(ChartDrawer {
            data,
            display_points: None,
            ephemeris_note_subjects: None,
            layout_diagnostics: None,
            sidereal_name_service: None,
            options,
            planets_settings,
            active_setting_names,
            translator,
            element_quality_rows,
            warned_classic_only: RefCell::new(HashSet::new()),
        })
    }

    /// Replace native display-point selection with two explicit ordered channels.
    ///
    /// `first` and `second` borrow already-converted points for the first/single
    /// and second subject respectively. Empty slices are explicit empty channels,
    /// not a request to fall back to native selection. Their order drives wheel
    /// glyphs, indicators and point tables; subject names, houses and other
    /// metadata still come from the chart.
    ///
    /// Returns this drawer with the borrowed channels attached; their storage must
    /// remain available as long as the drawer uses it. No positions or settings
    /// are recalculated. Omitting this call keeps native selection.
    #[must_use]
    pub fn with_display_points(
        mut self,
        first: &'a [ChartPoint],
        second: &'a [ChartPoint],
    ) -> Self {
        self.display_points = Some(super::DisplayPoints { first, second });
        self
    }

    /// Use the supplied note subjects in order, preserving identities selected by the caller.
    /// `None` uses the chart's own subjects and composite parents.
    #[must_use]
    pub fn with_ephemeris_note_subjects(
        mut self,
        subjects: Option<&'a [crate::foundation::models::SubjectRef<'a>]>,
    ) -> Self {
        self.ephemeris_note_subjects = subjects;
        self
    }

    /// Attach or clear the borrowed Classic-layout diagnostic callback.
    ///
    /// `diagnostics = Some(callback)` enables the established group messages before
    /// point output; `None` clears the service and performs no diagnostic projection
    /// or formatting. The callback/storage must remain available for the drawer's
    /// lifetime. This method only attaches it: callback invocation and any returned
    /// error occur during rendering, not here.
    ///
    /// The callback's original checked error stops rendering. Modern and grid-only
    /// documents also retain these diagnostics from shared Classic preparation.
    /// The callback owns delivery of its messages; it is not an SVG text field.
    #[must_use]
    #[allow(
        clippy::type_complexity,
        reason = "The established public diagnostic callback type is part of the rendering API."
    )]
    pub fn with_layout_diagnostics(
        mut self,
        diagnostics: Option<
            &'a (
                    dyn Fn(
                &super::ClassicLayoutDiagnostic,
            ) -> std::result::Result<
                (),
                crate::rendering::aspect_grids::AspectListError,
            > + Sync
                ),
        >,
    ) -> Self {
        self.layout_diagnostics = diagnostics.map(super::classic::LayoutDiagnosticSink);
        self
    }

    /// Attach a borrowed service that resolves the displayed sidereal mode name.
    ///
    /// The service runs during information-row setup of a configured sidereal
    /// wheel. The drawer adds the localized prefix and fits the resulting row.
    /// A lookup error stops rendering. Tropical wheels and the default offline
    /// drawer use their embedded labels.
    #[must_use]
    pub fn with_sidereal_name_lookup(
        mut self,
        lookup: &'a crate::rendering::info_rows::SiderealNameLookup<'a>,
    ) -> Self {
        let subject = self.first_subject_fields();
        if subject.zodiac_type() == crate::foundation::enums::ZodiacType::Sidereal
            && subject.sidereal_mode().is_some()
        {
            self.sidereal_name_service = Some(super::SiderealNameService(lookup));
        }
        self
    }

    /// Record the classic-only option warnings already handled by the caller.
    ///
    /// A binding that delivers these diagnostics through its own logger can
    /// supply their option names before rendering. The drawer skips those names
    /// when sending warnings to the Rust logger.
    #[must_use]
    pub fn with_reported_classic_only_warnings(
        mut self,
        names: impl IntoIterator<Item = &'static str>,
    ) -> Self {
        self.warned_classic_only.get_mut().extend(names);
        self
    }

    /// Resolve `key` as unescaped display text in the drawer's language.
    ///
    /// The caller's `language_pack` override wins when present, otherwise the
    /// selected language pack, then English, then the explicit `default` text.
    /// The returned owned string is a label, not an SVG fragment; escaping belongs
    /// to its eventual text-output stage. This does not change the selected pack.
    /// Drawer titles/descriptions and info/grid passes use the same [`Translator`].
    #[must_use]
    pub fn translate(&self, key: &str, default: &str) -> String {
        self.translator.translate(key, default)
    }

    /// Selected shipped label table, or English fallback for a custom code.
    ///
    /// This infallible typed accessor cannot represent new language codes;
    /// [`Self::chart_language_code`] preserves their actual identity. Its
    /// fallback table does not bypass complete-pack validation.
    #[must_use]
    pub fn chart_language(&self) -> ChartLanguage {
        self.translator.language()
    }

    /// Actual selected language code, including caller-defined complete packs.
    ///
    /// Reads the validated translator identity without lookup or coercion;
    /// falls back to the shipped enum's code only when no custom code exists.
    /// Returns a read-only string view owned by the drawer, rather than allocating
    /// a new label or replacing a custom code with the English fallback identity.
    #[must_use]
    pub fn chart_language_code(&self) -> &str {
        self.translator
            .custom_code()
            .unwrap_or(self.translator.language().as_code())
    }
}
