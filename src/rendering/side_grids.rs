//! Dual-wheel side tables: planet/house grids and the lunar-phase disc.
//!
//! Port of the side-grid half of `kerykeion/charts/utils.py` at the pin
//! (`draw_main_house_grid`, `draw_secondary_house_grid`,
//! `draw_main_planet_grid`, `draw_secondary_planet_grid`,
//! `out_of_bounds_badge_svg`, `planet_grid_column_width`,
//! `abbreviate_point_name`, `calculate_moon_phase_chart_params`,
//! `make_lunar_phase`) plus the grid-layout helpers
//! (`_select_planet_grid_thresholds`, `_planet_grid_layout_position`,
//! `_grid_point_label`) and the `ChartDrawer` grid-placement helpers
//! (`_planet_grid_right_edge`, `_house_grid_left_extent`,
//! `_main_house_grid_x`, `_secondary_house_grid_x`) from
//! `kerykeion/charts/drawer.py`.
//!
//! The emitters are pure string builders over caller-supplied [`ChartPoint`]
//! rows (comparison grids over a caller-supplied [`HouseComparison`]): they
//! need no backend, no subject factory and no chart data.
//! [`ChartDrawer`](crate::rendering::charts::ChartDrawer) wires the Transit/Synastry
//! `setup_grids` arms (which side grids render, their titles and chained
//! x positions), the Transit `makeLunarPhase` arm and both
//! `setup_house_comparison` arms (single + dual comparison grids with the
//! estimator-driven cusp origins); the bottom-left packing pass and info rows
//! are translated through the drawer [`Translator`].
//!
//! Conventions shared by all emitters (mirroring the source):
//!
//! - Point labels decode through the drawer's [`Translator`] over the
//!   selected pack's `celestial_points` table
//!   ([`decode_grid_point_name`], capped by [`abbreviate_point_name`]).
//!   Unknown (dynamic) names fall back to the underscore-to-space slug.
//!   The English-only table (`EN_CELESTIAL_POINT_LABELS`, transcribed from
//!   the pin's `translation_strings.LANGUAGE_SETTINGS["EN"]["celestial_points"]`)
//!   backs [`decode_grid_point_name_en`] for unit probes; the default
//!   translator renders the same English labels.
//! - Grid text renders in the drawer's `paper_0` chart color, passed in by
//!   the caller (source `chart_colors_settings["paper_0"]`).
//! - Glyph ids resolve through [`resolve_glyph_id`](crate::rendering::charts::resolve_glyph_id) from the bare point
//!   name only, like the source: the pin's side-grid emitters call
//!   `_resolve_point_glyph_id(name)` with no settings argument
//!   (`utils.py` at the pin: `draw_main_planet_grid`, `draw_secondary_planet_grid`,
//!   `draw_house_comparison_grid`, `draw_single_house_comparison_grid`), so a
//!   per-point `glyph_id` settings override never reaches a side grid. The
//!   settings-aware two-argument form belongs to the triangular/transit
//!   aspect-grid headers ([`crate::rendering::aspect_grids`]) and the wheel
//!   point emitter: known names keep their own symbol, pair
//!   midpoints share `Midpoint`, anything else (catalog stars, future
//!   dynamic points) falls back to `FixedStar`. Locked byte-exact by
//!   `tests/rendering/side_grid_glyphs_conformance.rs` over
//!   `validation/references/reference-side-grid-glyphs/`.
//! - `latitude` on [`make_lunar_phase`] is accepted and ignored, like the
//!   source's backward-compatibility parameter.

use std::borrow::Cow;
use std::collections::HashSet;

use crate::analysis::house_comparison::HouseComparison;
use crate::configuration::translations::Translator;
use crate::foundation::error::KerykeionError;
use crate::foundation::models::ChartPoint;
use crate::rendering::aspect_grids::AspectListError;
use crate::rendering::glyph_metrics::estimate_text_width;
use crate::subjects::chart_data::ChartType;

/// Shared current/typed moon parameter and disc composition owner.
pub mod moon_phase;

mod comparison_tables;

/// Shared borrowed house-cusp table composition and current helper ordering.
pub mod house_table;

/// Shared borrowed planet/Gauquelin table, label and layout policy.
pub mod point_table;

/// X position of the main planet grid (primary subject), pixels.
///
/// Port of `ChartDrawer._MAIN_PLANET_GRID_X` (`DEFAULT_GRID_POSITIONS.main_planet_x`).
pub const MAIN_PLANET_GRID_X: i64 = 645;
/// X position of the main houses grid (primary subject), pixels.
///
/// Port of `ChartDrawer._MAIN_HOUSES_GRID_X`. The drawn grid may sit further
/// right: [`main_house_grid_x`] chains it past the planet grid.
pub const MAIN_HOUSES_GRID_X: i64 = 750;
/// X position of the secondary planet grid, pixels.
///
/// Port of `ChartDrawer._SECONDARY_PLANET_GRID_X`.
pub const SECONDARY_PLANET_GRID_X: i64 = 910;
/// X position of the secondary houses grid, pixels.
///
/// Port of `ChartDrawer._SECONDARY_HOUSES_GRID_X`. The drawn grid may sit
/// further right: [`secondary_house_grid_x`] chains it past the grid.
pub const SECONDARY_HOUSES_GRID_X: i64 = 1015;
/// X of the first dual house-comparison grid, pixels.
///
/// Port of `ChartDrawer._HOUSE_COMPARISON_GRID_X_FIRST`
/// (`DEFAULT_GRID_POSITIONS.house_comparison_first_x`).
pub const HOUSE_COMPARISON_GRID_X_FIRST: i64 = 1090;
/// X of the second dual house-comparison grid, pixels.
///
/// Port of `ChartDrawer._HOUSE_COMPARISON_GRID_X_SECOND`
/// (`DEFAULT_GRID_POSITIONS.house_comparison_second_x`).
pub const HOUSE_COMPARISON_GRID_X_SECOND: i64 = 1290;
/// X of the single (Transit/Progression) house-comparison grid, pixels.
///
/// Port of `ChartDrawer._TRANSIT_HOUSE_COMPARISON_X`
/// (`DEFAULT_GRID_POSITIONS.transit_house_comparison_x`).
pub const TRANSIT_HOUSE_COMPARISON_X: i64 = 980;
/// Gap between the rightmost house-comparison grid and the cusp block.
///
/// Port of `ChartDrawer._CUSP_COMPARISON_GRID_GAP`.
pub const CUSP_COMPARISON_GRID_GAP: f64 = 50.0;
/// Stride between the two dual cusp-comparison grids, pixels.
///
/// Port of `ChartDrawer._CUSP_COMPARISON_GRID_STRIDE`: the two cusp grids
/// sit one stride apart with nothing between them.
pub const CUSP_COMPARISON_GRID_STRIDE: i64 = 160;
/// Air kept right of the cusp block so the canvas never ends on its last
/// column.
///
/// Port of `ChartDrawer._CUSP_COMPARISON_GRID_RIGHT_MARGIN`, spelled at all
/// four width-estimation sites upstream.
pub const CUSP_COMPARISON_GRID_RIGHT_MARGIN: f64 = 45.0;
/// Gap between the single house-comparison grid and its cusp grid.
///
/// Port of `ChartDrawer._SINGLE_CUSP_COMPARISON_GRID_GAP`: narrower than
/// the dual gap because the block that follows is one grid, not two.
pub const SINGLE_CUSP_COMPARISON_GRID_GAP: f64 = 40.0;
/// X of a printed comparison-grid name cell, pixels.
///
/// Port of `utils._HOUSE_COMPARISON_NAME_X`: the glyph sits at the grid
/// origin and the decoded point name starts here.
pub const HOUSE_COMPARISON_NAME_X: f64 = 15.0;
/// Gap between one comparison column's ink and the next column, pixels.
///
/// Port of `utils._HOUSE_COMPARISON_GUTTER`.
pub const HOUSE_COMPARISON_GUTTER: f64 = 8.0;
/// Bold headers ink wider than the book-weight estimator measures.
///
/// Port of `utils._BOLD_WIDTH_FACTOR`: the [`estimate_text_width`] table
/// measures book weight, so header strings carry this factor.
pub const BOLD_WIDTH_FACTOR: f64 = 1.06;
/// Y position of both house grids, pixels (source `y_position` default).
pub const HOUSE_GRID_Y: i64 = 30;
/// Y position of both planet grids, pixels (source `y_position` default).
pub const PLANET_GRID_Y: i64 = 0;

/// X anchor of a planet-grid row's right-aligned degree reading.
///
/// Port of `utils._GRID_READING_RIGHT`. The reading is anchored at its end
/// so every row hands the sign glyph the same gap.
pub const GRID_READING_RIGHT: i64 = 61;
/// X of the sign glyph inside a planet-grid row.
///
/// Port of `utils._GRID_SIGN_X`.
pub const GRID_SIGN_X: i64 = 63;
/// X of the retrograde mark inside a planet-grid row.
///
/// Port of `utils._GRID_RETROGRADE_X`.
pub const GRID_RETROGRADE_X: i64 = 74;
/// Fixed planet-grid column stride, pixels.
///
/// Port of `utils._GRID_COLUMN_WIDTH`. [`planet_grid_column_width`] widens
/// it when the printed names need more room.
pub const GRID_COLUMN_WIDTH: i64 = 125;
/// Right edge of a planet-grid row's own content, pixels.
///
/// Port of `utils._GRID_ROW_CONTENT_RIGHT`: the retrograde glyph sits at 74
/// at half scale, so the row's ink stops just past it — or past the
/// out-of-bounds badge when one is drawn.
pub const GRID_ROW_CONTENT_RIGHT: f64 = 87.0;
/// Gap between one column's content and the next column's name, pixels.
///
/// Port of `utils._GRID_COLUMN_GUTTER`.
pub const GRID_COLUMN_GUTTER: f64 = 8.0;
/// Planets per column before the planet grid opens a second column.
///
/// Port of `utils._SECOND_COLUMN_THRESHOLD`.
pub const SECOND_COLUMN_THRESHOLD: usize = 20;
/// Planets per two columns before the third column opens.
///
/// Port of `utils._THIRD_COLUMN_THRESHOLD`.
pub const THIRD_COLUMN_THRESHOLD: usize = 28;
/// Planets per three columns before the fourth column opens.
///
/// Port of `utils._FOURTH_COLUMN_THRESHOLD`.
pub const FOURTH_COLUMN_THRESHOLD: usize = 36;

/// Out-of-bounds badge text drawn past the retrograde glyph.
///
/// Port of `utils.OUT_OF_BOUNDS_BADGE`.
pub const OUT_OF_BOUNDS_BADGE: &str = "OOB";
/// X of the out-of-bounds badge inside a planet-grid row.
///
/// Port of `utils.OUT_OF_BOUNDS_BADGE_X`.
pub const OUT_OF_BOUNDS_BADGE_X: i64 = 84;
/// Widest a point name may print before [`abbreviate_point_name`] cuts it.
///
/// Port of `utils._GRID_NAME_MAX_WIDTH`.
pub const GRID_NAME_MAX_WIDTH: f64 = 56.0;
/// Font size of planet-grid rows, points (source constant, inlined).
pub const GRID_FONT_SIZE: f64 = 10.0;

/// Whether a chart type draws the dual-wheel side tables with headers.
///
/// Port of `utils.DOUBLE_CHART_TYPES`
/// (`"Synastry"`, `"Transit"`, `"DualReturnChart"`, `"Progression"`).
pub fn is_double_chart_type(chart_type: ChartType) -> bool {
    matches!(
        chart_type,
        ChartType::Synastry
            | ChartType::Transit
            | ChartType::DualReturnChart
            | ChartType::Progression
    )
}

/// Whether a chart type uses the transit-style secondary header (offset
/// title, no `"title name"` prefix).
///
/// Port of `utils._TRANSIT_LIKE_HEADER_TYPES`
/// (`"Transit"`, `"Progression"`). DualReturnChart is deliberately absent:
/// its outer grid renders through the `"title name"` branch (with an
/// empty title, hence the leading space), pinned by the
/// `side_second_planets_dual_return` conformance case.
pub fn is_transit_like_header(chart_type: ChartType) -> bool {
    matches!(chart_type, ChartType::Transit | ChartType::Progression)
}

/// English grid labels for chart points, by internal point name.
///
/// Transcribed from the pin's
/// `settings/translation_strings.LANGUAGE_SETTINGS["EN"]["celestial_points"]`
/// (76 entries). This table backs [`decode_grid_point_name_en`] for unit
/// probes; production rendering decodes through the drawer's [`Translator`]
/// ([`decode_grid_point_name`]) over the selected pack, which carries the
/// same 76 keys in all ten languages.
const EN_CELESTIAL_POINT_LABELS: [(&str, &str); 76] = [
    ("Sun", "Sun"),
    ("Moon", "Moon"),
    ("Mercury", "Mercury"),
    ("Venus", "Venus"),
    ("Mars", "Mars"),
    ("Jupiter", "Jupiter"),
    ("Saturn", "Saturn"),
    ("Uranus", "Uranus"),
    ("Neptune", "Neptune"),
    ("Pluto", "Pluto"),
    ("Ascendant", "Asc"),
    ("Medium_Coeli", "Mc"),
    ("Descendant", "Dsc"),
    ("Imum_Coeli", "Ic"),
    ("True_North_Lunar_Node", "N. Node (T)"),
    ("Mean_North_Lunar_Node", "N. Node (M)"),
    ("Chiron", "Chiron"),
    ("Mean_Lilith", "Lilith"),
    ("True_South_Lunar_Node", "S. Node (T)"),
    ("Mean_South_Lunar_Node", "S. Node (M)"),
    ("True_Lilith", "Lilith (T)"),
    ("Earth", "Earth"),
    ("Pholus", "Pholus"),
    ("Ceres", "Ceres"),
    ("Pallas", "Pallas"),
    ("Juno", "Juno"),
    ("Vesta", "Vesta"),
    ("Eris", "Eris"),
    ("Sedna", "Sedna"),
    ("Haumea", "Haumea"),
    ("Makemake", "Makemake"),
    ("Ixion", "Ixion"),
    ("Orcus", "Orcus"),
    ("Quaoar", "Quaoar"),
    ("Regulus", "Regulus"),
    ("Spica", "Spica"),
    ("Aldebaran", "Aldebaran"),
    ("Antares", "Antares"),
    ("Sirius", "Sirius"),
    ("Fomalhaut", "Fomalhaut"),
    ("Algol", "Algol"),
    ("Betelgeuse", "Betelgeuse"),
    ("Canopus", "Canopus"),
    ("Procyon", "Procyon"),
    ("Arcturus", "Arcturus"),
    ("Pollux", "Pollux"),
    ("Deneb", "Deneb"),
    ("Altair", "Altair"),
    ("Rigel", "Rigel"),
    ("Achernar", "Achernar"),
    ("Capella", "Capella"),
    ("Vega", "Vega"),
    ("Alcyone", "Alcyone"),
    ("Alphecca", "Alphecca"),
    ("Algorab", "Algorab"),
    ("Deneb_Algedi", "Deneb Algedi"),
    ("Alkaid", "Alkaid"),
    ("Pars_Fortunae", "Part of Fortune"),
    ("Pars_Spiritus", "Part of Spirit"),
    ("Pars_Amoris", "Part of Love"),
    ("Pars_Fidei", "Part of Faith"),
    ("Vertex", "Vertex"),
    ("Anti_Vertex", "Anti-Vertex"),
    ("Interpolated_Perigee", "Interpolated Perigee"),
    ("White_Moon", "White Moon"),
    ("Interpolated_Lilith", "Interpolated Lilith"),
    ("Mean_Priapus", "Mean Priapus"),
    ("True_Priapus", "True Priapus"),
    ("Cupido", "Cupido"),
    ("Hades", "Hades"),
    ("Zeus", "Zeus"),
    ("Kronos", "Kronos"),
    ("Apollon", "Apollon"),
    ("Admetos", "Admetos"),
    ("Vulkanus", "Vulkanus"),
    ("Poseidon", "Poseidon"),
];

/// Decode a point name to its English grid label.
///
/// Port of `utils.get_decoded_kerykeion_celestial_point_name` restricted to
/// the English table: table hits return the label, dynamic names (fixed
/// stars, pair midpoints such as `"Sun_Moon_Midpoint"`) fall back to the
/// slug with underscores replaced by spaces.
///
/// ```rust
/// use kerykeion_core::rendering::side_grids::decode_grid_point_name_en;
/// assert_eq!(decode_grid_point_name_en("Ascendant"), "Asc");
/// assert_eq!(decode_grid_point_name_en("Sun_Moon_Midpoint"), "Sun Moon Midpoint");
/// ```
pub fn decode_grid_point_name_en(name: &str) -> Cow<'_, str> {
    for (key, label) in EN_CELESTIAL_POINT_LABELS {
        if key == name {
            return Cow::Borrowed(label);
        }
    }
    Cow::Owned(name.replace('_', " "))
}

/// Decode a point name through the drawer's [`Translator`].
///
/// Port of `utils.get_decoded_kerykeion_celestial_point_name`: the selected
/// language pack's `celestial_points` table is read first (every shipped
/// pack carries the same 76 keys, so the English-fallback arm never fires
/// on static names); dynamic names (fixed stars, pair midpoints such as
/// `"Sun_Moon_Midpoint"`) fall back to the underscore-to-space slug, exactly
/// like the source.
///
/// ```rust
/// use kerykeion_core::rendering::side_grids::decode_grid_point_name;
/// use kerykeion_core::configuration::translations::Translator;
/// let labels = Translator::default();
/// assert_eq!(decode_grid_point_name(&labels, "Ascendant"), "Asc");
/// assert_eq!(
///     decode_grid_point_name(&labels, "Sun_Moon_Midpoint"),
///     "Sun Moon Midpoint"
/// );
/// ```
pub fn decode_grid_point_name(translator: &Translator, name: &str) -> String {
    translator.translate(&format!("celestial_points.{name}"), &name.replace('_', " "))
}

/// Shorten a grid label with a full stop until it inks no wider than
/// `max_width`.
///
/// Port of `utils.abbreviate_point_name`: a trailing parenthesised marker
/// (`"(T)"`/`"(M)"`, 1–3 chars) survives the cut while the head is
/// shortened (`"Nordknoten (T)"` becomes `"Nordkn. (T)"`), because dropping
/// the marker would merge the true lunar node with the mean one. Cutting by
/// inked width (via [`estimate_text_width`]) rather than by character count
/// is what keeps the grid aligned in every language.
///
/// ```rust
/// use kerykeion_core::rendering::side_grids::abbreviate_point_name;
/// assert_eq!(abbreviate_point_name("Sun", 56.0, 10.0), "Sun");
/// ```
pub fn abbreviate_point_name(name: &str, max_width: f64, font_size: f64) -> String {
    point_table::abbreviation(name, max_width, font_size)
}

/// The name a planet grid prints: English-decoded, then capped.
///
/// Port of `utils._grid_point_label`: one function for both grids and for
/// the stride that spaces their columns — a stride measured on the full
/// name while the row draws the short one leaves a gap nobody asked for,
/// and the reverse overlaps.
///
/// ```rust
/// use kerykeion_core::rendering::side_grids::grid_point_label;
/// assert_eq!(grid_point_label("Ascendant"), "Asc");
/// assert_eq!(grid_point_label("Sun"), "Sun");
/// ```
pub fn grid_point_label(name: &str) -> String {
    abbreviate_point_name(
        &decode_grid_point_name_en(name),
        GRID_NAME_MAX_WIDTH,
        GRID_FONT_SIZE,
    )
}

/// The name a planet grid prints in the drawer's language: translated-decoded,
/// then capped.
///
/// Port of `utils._grid_point_label` over the drawer's [`Translator`] (source
/// `get_decoded_kerykeion_celestial_point_name(point.name,
/// drawer._language_model.celestial_points)`): the stride that spaces the
/// columns and the row it draws both read this function, so a translated
/// name and its column reservation cannot drift apart.
///
/// ```rust
/// use kerykeion_core::rendering::side_grids::grid_point_label_with;
/// use kerykeion_core::configuration::translations::Translator;
/// let labels = Translator::default();
/// assert_eq!(grid_point_label_with(&labels, "Ascendant"), "Asc");
/// ```
pub fn grid_point_label_with(translator: &Translator, name: &str) -> String {
    abbreviate_point_name(
        &decode_grid_point_name(translator, name),
        GRID_NAME_MAX_WIDTH,
        GRID_FONT_SIZE,
    )
}

/// Column stride wide enough that a name never lands on the row before it.
///
/// Port of `utils.planet_grid_column_width`: a row draws rightward from its
/// origin while its right-aligned name extends leftward into whatever the
/// previous column left behind, so the stride is measured from the names
/// actually being drawn. An ordinary chart keeps the fixed 125 px stride.
/// The pin's `font_size` parameter (default `10.0`) has no Rust counterpart:
/// names are always inked at [`GRID_FONT_SIZE`], the only size the grids use.
///
/// ```rust
/// use kerykeion_core::rendering::side_grids::planet_grid_column_width;
/// assert_eq!(planet_grid_column_width(&["Sun".to_owned(), "Moon".to_owned()], false), 125);
/// ```
pub fn planet_grid_column_width(names: &[String], show_out_of_bounds: bool) -> i64 {
    planet_grid_column_width_at_font(names, show_out_of_bounds, GRID_FONT_SIZE)
}

/// Width of a public point-name column at its requested font size in SVG pixels.
/// The same content/gutter rule is shared with the default sidebar layout.
#[must_use]
pub fn planet_grid_column_width_at_font(
    names: &[String],
    show_out_of_bounds: bool,
    font_size: f64,
) -> i64 {
    let content_right = match column_stride_by(
        GRID_ROW_CONTENT_RIGHT,
        || Ok::<_, std::convert::Infallible>(show_out_of_bounds),
        || Ok(OUT_OF_BOUNDS_BADGE_X as f64 + estimate_text_width(OUT_OF_BOUNDS_BADGE, 7.0)),
        |width, expanded| Ok(expanded.unwrap_or(width)),
    ) {
        Ok(value) => value,
        Err(never) => match never {},
    };
    let widest = names
        .iter()
        .map(|name| estimate_text_width(name, font_size))
        .fold(0.0_f64, f64::max);
    (GRID_COLUMN_WIDTH as f64).max((content_right + widest + GRID_COLUMN_GUTTER).ceil()) as i64
}

/// Column thresholds for the planet grids, by chart type and point count.
///
/// Port of `utils._select_planet_grid_thresholds`: double-wheel charts get
/// effectively infinite thresholds (single-column layout); single-wheel
/// charts with more than 20 points spread evenly across up to four columns
/// instead of the fixed `(20, 28, 36)`.
///
/// ```rust
/// use kerykeion_core::subjects::chart_data::ChartType;
/// use kerykeion_core::rendering::side_grids::select_planet_grid_thresholds;
/// assert_eq!(select_planet_grid_thresholds(ChartType::Transit, 8), (1_000_000, 1_000_008, 1_000_016));
/// assert_eq!(select_planet_grid_thresholds(ChartType::Natal, 8), (20, 28, 36));
/// ```
pub fn select_planet_grid_thresholds(
    chart_type: ChartType,
    num_points: usize,
) -> (usize, usize, usize) {
    if is_double_chart_type(chart_type) {
        return (1_000_000, 1_000_008, 1_000_016);
    }
    if num_points <= SECOND_COLUMN_THRESHOLD {
        return (
            SECOND_COLUMN_THRESHOLD,
            THIRD_COLUMN_THRESHOLD,
            FOURTH_COLUMN_THRESHOLD,
        );
    }
    let max_rows = SECOND_COLUMN_THRESHOLD;
    let rows_per_col = match balanced_rows_by(
        &num_points,
        &max_rows,
        |left, right| Ok::<_, std::convert::Infallible>(left.div_ceil(*right)),
        |columns| Ok(columns.clamp(1, 4)),
    ) {
        Ok(value) => value,
        Err(never) => match never {},
    };
    (rows_per_col, rows_per_col * 2, rows_per_col * 3)
}

/// Grid position of the `index`-th planet: horizontal offset and row.
///
/// Port of `utils._planet_grid_layout_position`: later columns grow
/// leftward (negative offset) from the grid origin. The pin defaults
/// (`thresholds=None` → `(20, 28, 36)`, `column_width=None` → `125`) are
/// parameters here because every pin call site already passes them
/// explicitly, so no caller observes the difference.
///
/// ```rust
/// use kerykeion_core::rendering::side_grids::planet_grid_layout_position;
/// assert_eq!(planet_grid_layout_position(0, (20, 28, 36), 125).unwrap(), (0, 0));
/// assert_eq!(planet_grid_layout_position(21, (20, 28, 36), 125).unwrap(), (-125, 1));
/// ```
/// # Errors
///
/// Returns overflow when the exact horizontal offset exceeds signed i64;
/// threshold selection and row subtraction retain ordinary native values.
pub fn planet_grid_layout_position(
    index: usize,
    thresholds: (usize, usize, usize),
    column_width: i64,
) -> Result<(i64, usize), AspectListError> {
    point_table::layout(index, thresholds, column_width, false)
}

/// The out-of-bounds badge for a point, or nothing when it is inside.
///
/// Port of `utils.out_of_bounds_badge_svg`: the badge sits past the
/// retrograde glyph so a table that gains it keeps every column where it
/// was. The pin takes the point object and reads
/// `getattr(point, "is_out_of_bounds", None)`; Rust takes the resolved bool
/// (callers pass `point.is_out_of_bounds == Some(true)`) so the emitters and
/// the width estimators share one predicate with no output difference.
pub fn out_of_bounds_badge_svg(is_out_of_bounds: bool, text_color: &str) -> String {
    point_table::badge(is_out_of_bounds, text_color)
}

/// Normalized geometric parameters of the Moon-phase icon.
///
/// Port of the `calculate_moon_phase_chart_params` result dict: `phase_angle`
/// is the 0–360° Sun–Moon elongation, `illuminated_fraction` the bright
/// share in `[0, 1]`, `shadow_ellipse_rx` the signed horizontal radius of
/// the terminator ellipse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoonPhaseChartParams {
    /// Normalized Sun–Moon elongation, 0–360°.
    pub phase_angle: f64,
    /// Bright share of the disc in `[0, 1]`.
    pub illuminated_fraction: f64,
    /// Signed horizontal radius of the terminator ellipse (10·cos φ).
    pub shadow_ellipse_rx: f64,
}

/// Normalize a Sun–Moon elongation into Moon-disc geometry.
///
/// Port of `utils.calculate_moon_phase_chart_params`: the modulo is the
/// Python floor modulo (negative elongations wrap into range), and the
/// illuminated fraction is clamped against float spillover.
///
/// ```rust
/// use kerykeion_core::rendering::side_grids::calculate_moon_phase_chart_params;
/// let params = calculate_moon_phase_chart_params(180.0).unwrap();
/// assert_eq!(params.phase_angle, 180.0);
/// assert!((params.illuminated_fraction - 1.0).abs() < 1e-12);
/// ```
pub fn calculate_moon_phase_chart_params(
    degrees_between_sun_and_moon: f64,
) -> Result<MoonPhaseChartParams, KerykeionError> {
    moon_phase::native_parameters(degrees_between_sun_and_moon)
}

/// SVG fragment rendering the Moon's illuminated phase.
///
/// Port of `utils.make_lunar_phase`: the phase geometry derives purely from
/// the Sun–Moon elongation; the terminator is an ellipse whose width tracks
/// the illuminated fraction. `latitude` is unused, retained for backward
/// compatibility with older call sites.
///
/// ```rust
/// use kerykeion_core::rendering::side_grids::make_lunar_phase;
/// let new = make_lunar_phase(0.0, 41.9).unwrap();
/// assert!(new.contains("moonPhaseCutOffCircle"));
/// ```
pub fn make_lunar_phase(
    degrees_between_sun_and_moon: f64,
    _latitude: f64,
) -> Result<String, KerykeionError> {
    moon_phase::native_render(degrees_between_sun_and_moon)
}

/// Shared house-grid renderer behind both subjects.
///
/// Port of `draw_main_house_grid` / `draw_secondary_house_grid` (kept
/// separate upstream for API compatibility though they share the
/// implementation): one row per cusp, `Cusp` label right-aligned at x=40,
/// sign glyph at 40, degree reading at 53, 14 px rows from y=10. The pin
/// names the label parameter `house_cusp_generale_name_label` (default
/// `"Cusp"`); Rust shortens it to `cusp_label`.
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
fn draw_house_grid(
    houses: &[&ChartPoint],
    cusp_label: &str,
    text_color: &str,
    x_position: i64,
    y_position: i64,
) -> std::result::Result<String, crate::rendering::charts::wheel::aspect_primitives::ArithmeticError>
{
    house_table::draw(houses, cusp_label, text_color, x_position, y_position)
}

/// SVG table of the primary subject's house cusps.
///
/// Port of `utils.draw_main_house_grid`.
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn draw_main_house_grid(
    houses: &[&ChartPoint],
    cusp_label: &str,
    text_color: &str,
    x_position: i64,
    y_position: i64,
) -> std::result::Result<String, crate::rendering::charts::wheel::aspect_primitives::ArithmeticError>
{
    draw_house_grid(houses, cusp_label, text_color, x_position, y_position)
}

/// SVG table of the secondary subject's house cusps.
///
/// Port of `utils.draw_secondary_house_grid`.
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn draw_secondary_house_grid(
    houses: &[&ChartPoint],
    cusp_label: &str,
    text_color: &str,
    x_position: i64,
    y_position: i64,
) -> std::result::Result<String, crate::rendering::charts::wheel::aspect_primitives::ArithmeticError>
{
    draw_house_grid(houses, cusp_label, text_color, x_position, y_position)
}

/// Header, ink and pixel placement of a planet grid.
#[derive(Debug, Clone, Copy)]
pub struct PlanetGridOptions<'a> {
    /// Printed title for a two-wheel chart.
    pub title: &'a str,
    /// Subject label printed when the chart uses a header.
    pub subject_name: &'a str,
    /// Chart kind selecting the header and column thresholds.
    pub chart_type: ChartType,
    /// CSS fill for labels and out-of-bounds badges.
    pub text_color: &'a str,
    /// Horizontal origin of the grid in pixels.
    pub x_position: i64,
    /// Vertical origin of the grid in pixels.
    pub y_position: i64,
    /// Whether to reserve space for and render out-of-bounds badges.
    pub show_out_of_bounds: bool,
}

/// SVG table of the primary subject's points with its header.
///
/// Port of `utils.draw_main_planet_grid`: the whole block wraps in one `<g>`
/// so it repositions via the group transform; dual charts always print the
/// `"{title} {subject}"` header. Columns grow leftward past 20 points on
/// single-wheel charts only (dual thresholds are effectively infinite).
/// Point names decode through `translator` (source
/// `get_decoded_kerykeion_celestial_point_name` over the drawer's language
/// model).
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn draw_main_planet_grid(
    points: &[&ChartPoint],
    options: PlanetGridOptions<'_>,
    translator: &Translator,
) -> Result<String, AspectListError> {
    point_table::planets(points, options, translator, false)
}

/// SVG table of the secondary subject's points with its header.
///
/// Port of `utils.draw_secondary_planet_grid`: transit-like charts
/// (`Transit`, `Progression`) print the bare subject name shifted 50 px
/// left; other dual charts print the `"{title} {subject}"` header in place.
/// (DualReturnChart passes an empty title upstream, so its header renders
/// with a leading space — pinned by the `side_second_planets_dual_return`
/// conformance case.) Point names decode through `translator` (source
/// `get_decoded_kerykeion_celestial_point_name` over the drawer's language
/// model).
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn draw_secondary_planet_grid(
    points: &[&ChartPoint],
    options: PlanetGridOptions<'_>,
    translator: &Translator,
) -> Result<String, AspectListError> {
    point_table::planets(points, options, translator, true)
}

/// Right edge of a point table relative to its translated origin.
///
/// Port of `ChartDrawer._planet_grid_right_edge`: 87 px, or past the
/// out-of-bounds badge when one is drawn.
pub fn planet_grid_right_edge(points: &[&ChartPoint], show_out_of_bounds: bool) -> f64 {
    crate::rendering::charts::typed_point_grid_right_edge(points, show_out_of_bounds)
}

/// Width by which localized cusp labels extend left of the grid origin.
///
/// Port of `ChartDrawer._house_grid_left_extent`: `"{cusp_label} 10:"` (the
/// widest cusp caption, with the drawer-translated `cusp` label) minus the
/// 40 px the label may use left of x=40.
pub fn house_grid_left_extent(cusp_label: &str) -> f64 {
    crate::rendering::charts::typed_house_label_left(cusp_label)
}

/// X of the main houses grid: past the main planet grid without overlap.
///
/// Port of `ChartDrawer._main_house_grid_x` with the dual `_grid_x_shift`
/// of 0: the chained position wins over the 750 px default via `ceil`.
/// The shift is 0 on every dual chart (`is_dual_wheel` short-circuits
/// `_calculate_grid_x_shift`) and whenever `auto_size` is off, so this
/// shift-free form covers the whole dual path. `cusp_label` is the
/// drawer-translated `cusp` word (source `_house_grid_left_extent` reads it
/// through `self._translate`), so long translations push the chained origin
/// rightward.
/// # Errors
///
/// Returns a checked integral-conversion error when the selected origin
/// cannot fit signed i64. Model and option gates retain ordinary behavior.
pub fn main_house_grid_x(
    main_points: &[&ChartPoint],
    show_out_of_bounds: bool,
    cusp_label: &str,
) -> Result<i64, AspectListError> {
    crate::rendering::charts::typed_house_grid_origin(
        true,
        main_points,
        show_out_of_bounds,
        0,
        cusp_label,
    )
}

/// X of the secondary houses grid: past the secondary planet grid.
///
/// Port of `ChartDrawer._secondary_house_grid_x` (dual `_grid_x_shift`
/// is 0): the chained position wins over the 1015 px default via `ceil`.
/// `cusp_label` is the drawer-translated `cusp` word, as above.
/// # Errors
///
/// Returns a checked integral-conversion error when the selected origin
/// cannot fit signed i64. No saturating origin is returned.
pub fn secondary_house_grid_x(
    second_points: &[&ChartPoint],
    show_out_of_bounds: bool,
    cusp_label: &str,
) -> Result<i64, AspectListError> {
    crate::rendering::charts::typed_house_grid_origin(
        false,
        second_points,
        show_out_of_bounds,
        0,
        cusp_label,
    )
}

/// X of the main houses grid with an explicit grid shift.
///
/// Port of `ChartDrawer._main_house_grid_x`: the `minimum_x` default and the
/// chained position past the planet grid both move right by `shift` (the
/// single-wheel multi-column overlap guard; dual charts always pass 0).
/// `cusp_label` is the drawer-translated `cusp` word, as above.
/// # Errors
///
/// Returns overflow when the exact shifted origin exceeds signed i64,
/// rather than clamping a caller-provided shift.
pub fn main_house_grid_x_shifted(
    main_points: &[&ChartPoint],
    show_out_of_bounds: bool,
    shift: i64,
    cusp_label: &str,
) -> Result<i64, AspectListError> {
    crate::rendering::charts::typed_house_grid_origin(
        true,
        main_points,
        show_out_of_bounds,
        shift,
        cusp_label,
    )
}

/// Width of one Gauquelin unified-grid column, pixels.
///
/// Port of `utils._GAUQUELIN_COLUMN_WIDTH` (220) plus
/// `utils._GAUQUELIN_OOB_BADGE_WIDTH` (26) when the table carries
/// out-of-bounds badges.
pub const GAUQUELIN_COLUMN_WIDTH: i64 = 220;
/// Extra width of a Gauquelin column when out-of-bounds badges render.
///
/// Port of `utils._GAUQUELIN_OOB_BADGE_WIDTH`.
pub const GAUQUELIN_OOB_BADGE_WIDTH: i64 = 26;
/// Gauquelin points per column before the unified grid opens another column.
///
/// Port of `utils._GAUQUELIN_MAX_ROWS`.
pub const GAUQUELIN_MAX_ROWS: usize = 18;
/// Gauquelin sectors drawn with the plus-zone highlight.
///
/// Port of `utils._GAUQUELIN_PLUS_ZONES` (`{36, 1, 9, 10, 18, 19, 27, 28}`).
pub const GAUQUELIN_PLUS_ZONES: [i32; 8] = [36, 1, 9, 10, 18, 19, 27, 28];
/// Leftward nudge of the unified Gauquelin grid from the planet-grid origin.
///
/// Port of the `gauquelin_x_nudge = -30` in
/// `ChartDrawer._setup_main_planet_grid`: the unified grid (220 px) replaces
/// both the planet grid (80 px) and the house grid (120 px), and centering it
/// in the same footprint requires a leftward nudge.
pub const GAUQUELIN_X_NUDGE: i64 = -30;
/// Warning color of plus-zone sector values.
///
/// Port of the `plus_zone_color` default of
/// `utils.draw_gauquelin_unified_grid`
/// (`"var(--kerykeion-color-warning, #e6a817)"`).
pub const GAUQUELIN_PLUS_ZONE_COLOR: &str = "var(--kerykeion-color-warning, #e6a817)";

/// Width of one Gauquelin unified-grid column, with badges when carried.
///
/// Port of `utils.gauquelin_column_width`: the table widens itself only when
/// a body actually needs the badge, so the estimator asks the same question
/// rather than reserving on the option alone.
///
/// ```rust
/// use kerykeion_core::rendering::side_grids::gauquelin_column_width;
/// assert_eq!(gauquelin_column_width(false), 220);
/// assert_eq!(gauquelin_column_width(true), 246);
/// ```
pub fn gauquelin_column_width(with_out_of_bounds: bool) -> i64 {
    let result = column_stride_by(
        GAUQUELIN_COLUMN_WIDTH,
        || Ok::<_, std::convert::Infallible>(with_out_of_bounds),
        || Ok(GAUQUELIN_OOB_BADGE_WIDTH),
        |width, extra| Ok(width + extra.unwrap_or(0)),
    );
    match result {
        Ok(value) => value,
        Err(never) => match never {},
    }
}

/// Shared stride option policy, preserving the raw width before option truth.
///
/// The optional badge is read only for an enabled option. Caller primitives
/// decide addition and the zero operand without narrowing their numeric types.
pub fn column_stride_by<V, E>(
    width: V,
    enabled: impl FnOnce() -> Result<bool, E>,
    extra: impl FnOnce() -> Result<V, E>,
    add: impl FnOnce(V, Option<V>) -> Result<V, E>,
) -> Result<V, E> {
    let extra = if enabled()? { Some(extra()?) } else { None };
    add(width, extra)
}

/// Shared balanced row policy for at most four columns.
///
/// The quotient/ceiling and clamp services preserve each frontend's number and
/// callable protocols. First compute required columns, clamp them, then compute
/// rows using that selected column count. Errors stop subsequent operations.
pub fn balanced_rows_by<V, E>(
    count: &V,
    maximum: &V,
    mut ceil_divide: impl FnMut(&V, &V) -> Result<V, E>,
    clamp: impl FnOnce(V) -> Result<V, E>,
) -> Result<V, E> {
    let columns = clamp(ceil_divide(count, maximum)?)?;
    ceil_divide(count, &columns)
}

/// Column thresholds of the Gauquelin unified grid.
///
/// Port of `utils._gauquelin_grid_thresholds`: up to 18 points the historic
/// `(18, 36, 54)` thresholds hold; past that the points spread evenly across
/// up to four columns.
///
/// ```rust
/// use kerykeion_core::rendering::side_grids::gauquelin_grid_thresholds;
/// assert_eq!(gauquelin_grid_thresholds(10), (18, 36, 54));
/// assert_eq!(gauquelin_grid_thresholds(40), (14, 28, 42));
/// ```
pub fn gauquelin_grid_thresholds(n: usize) -> (usize, usize, usize) {
    if n <= GAUQUELIN_MAX_ROWS {
        return (
            GAUQUELIN_MAX_ROWS,
            GAUQUELIN_MAX_ROWS * 2,
            GAUQUELIN_MAX_ROWS * 3,
        );
    }
    let rows_per_col = match balanced_rows_by(
        &n,
        &GAUQUELIN_MAX_ROWS,
        |left, right| Ok::<_, std::convert::Infallible>(left.div_ceil(*right)),
        |columns| Ok(columns.clamp(1, 4)),
    ) {
        Ok(value) => value,
        Err(never) => match never {},
    };
    (rows_per_col, rows_per_col * 2, rows_per_col * 3)
}

/// Grid position of the `index`-th Gauquelin point: offset and row.
///
/// Port of `utils._gauquelin_grid_layout_position`: later columns grow
/// leftward (negative offset) from the grid origin.
///
/// ```rust
/// use kerykeion_core::rendering::side_grids::{gauquelin_grid_layout_position, gauquelin_grid_thresholds};
/// let thresholds = gauquelin_grid_thresholds(10);
/// assert_eq!(gauquelin_grid_layout_position(0, thresholds, 220).unwrap(), (0, 0));
/// assert_eq!(gauquelin_grid_layout_position(19, thresholds, 220).unwrap(), (-220, 1));
/// ```
/// # Errors
///
/// Returns overflow when the exact horizontal offset exceeds signed i64;
/// no clamp or saturating cast replaces the selected column calculation.
pub fn gauquelin_grid_layout_position(
    index: usize,
    thresholds: (usize, usize, usize),
    column_width: i64,
) -> Result<(i64, usize), AspectListError> {
    point_table::layout(index, thresholds, column_width, true)
}

/// Whether a Gauquelin table widens itself for out-of-bounds badges.
///
/// Port of `ChartDrawer._gauquelin_grid_carries_oob_badges`: the grid widens
/// only when a body actually needs the badge, so the option alone reserves
/// nothing.
///
/// ```rust
/// use kerykeion_core::foundation::models::ChartPoint;
/// use kerykeion_core::rendering::side_grids::gauquelin_grid_carries_oob_badges;
/// let points: Vec<&ChartPoint> = vec![];
/// assert!(!gauquelin_grid_carries_oob_badges(&points, true));
/// ```
pub fn gauquelin_grid_carries_oob_badges(points: &[&ChartPoint], show_out_of_bounds: bool) -> bool {
    show_out_of_bounds
        && points
            .iter()
            .any(|point| point.is_out_of_bounds == Some(true))
}

/// Unified Gauquelin table replacing both the planet grid and the house grid.
///
/// Port of `utils.draw_gauquelin_unified_grid`: one row per point carrying
/// a `gauquelin_sector`, in subject order, with the translated name, sign
/// glyph, longitude (plus ` R`/` OOB` markers), declination and sector
/// columns. (The table/column headers stay literal, like the source.)
/// The declination renders `DD°MM'SS&quot;N|S` with trunc-toward-zero
/// components and `>= 0 → N`, exactly like the source; the entity (not a
/// literal `"`) follows the pin's own comment pointing at
/// `convert_decimal_to_degree_string`.
/// Sector values in a plus zone render in the warning color and bold.
/// Tables past 18 points open up to four columns growing leftward with a
/// replicated header per column; the row density follows the point count
/// (14/10, 12/9, 10/8 px row height/font size). Returns the empty string
/// when no point carries a sector.
///
/// Name truncation mirrors the source exactly: overlong decoded names are cut
/// to `max_name_len - 1` characters plus a full stop (by Unicode scalar, like
/// the Python slice).
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn draw_gauquelin_unified_grid(
    points: &[&ChartPoint],
    text_color: &str,
    x_position: i64,
    y_position: i64,
    show_out_of_bounds: bool,
    translator: &Translator,
) -> std::result::Result<String, crate::rendering::charts::wheel::aspect_primitives::ArithmeticError>
{
    point_table::gauquelin(
        points,
        text_color,
        x_position,
        y_position,
        show_out_of_bounds,
        translator,
    )
}

/// Draw the public Gauquelin table with its supplied plus-zone CSS ink.
/// The same point selection, row layout and metadata owner is used by the
/// default chart drawer. Returns its checked numeric and indexing errors.
pub fn draw_gauquelin_grid_with_ink(
    points: &[&ChartPoint],
    text_color: &str,
    x: i64,
    y: i64,
    show: bool,
    translator: Option<&Translator>,
    plus_zone_color: &str,
) -> Result<String, AspectListError> {
    point_table::gauquelin_with_ink(points, text_color, x, y, show, translator, plus_zone_color)
}

/// X origins of the value columns of a house-comparison table.
///
/// Port of `utils._house_comparison_columns`: each column starts at its
/// historic floor (`90.0`, or `90.0`/`140.0` for the two-column tables)
/// unless the printed content — the widest decoded point name, or a bold
/// header — outgrows it, in which case it moves right by exactly the
/// overflow plus the gutter. A table of short English words therefore lands
/// exactly where it always did, and only the tables that outgrew their
/// offsets move.
///
/// `headers` are the printed header labels (first: the point column; rest:
/// the value columns), `names` the decoded point names actually printed,
/// `minimum_x` the historic floor per value column. All strings are inked
/// with [`estimate_text_width`] at `font_size` (the source default `10.0`).
///
///
/// # Errors
///
/// Returns an index error when a required header is absent, preserving the
/// source header-read stage rather than inventing a column label.
/// ```rust
/// use kerykeion_core::rendering::side_grids::house_comparison_columns;
/// // Short English tables keep their historic offsets.
/// assert_eq!(
///     house_comparison_columns(&["Return Point", "Natal House"], &["Sun", "Moon"], &[90.0], 10.0).unwrap(),
///     vec![90.0],
/// );
/// ```
pub fn house_comparison_columns(
    headers: &[&str],
    names: &[&str],
    minimum_x: &[f64],
    font_size: f64,
) -> Result<Vec<f64>, AspectListError> {
    comparison_tables::columns(headers, names, minimum_x, font_size)
}

/// Subject selection, heading, ink and pixel placement for a comparison grid.
#[derive(Debug, Clone, Copy)]
pub struct ComparisonGridOptions<'a> {
    /// Selects the first subject for 1, and the second subject otherwise.
    pub owner_subject_number: u8,
    /// CSS fill of the table's printed text.
    pub text_color: &'a str,
    /// Printed table heading.
    pub title: &'a str,
    /// Horizontal origin of the table in pixels.
    pub x_position: i64,
    /// Vertical origin of the table in pixels.
    pub y_position: i64,
}

/// SVG table comparing one side's points across both house systems.
///
/// Port of `utils.draw_house_comparison_grid`: the dual (Synastry /
/// DualReturnChart) two-column table. `points_owner_subject_number`
/// selects the side (`1`: first subject's points in the second houses;
/// `2`: the reverse), `active_points` (source `AstrologicalPoint`
/// spellings) filters the rows in comparison order with first-wins dedup,
/// `return_label`/`radix_label` head the value columns. The title renders
/// even when empty (the second dual grid passes `""`). Point names decode
/// through `translator` (source `get_decoded_kerykeion_celestial_point_name`
/// over the drawer's language model).
///
/// # Errors
///
/// Propagates checked header selections from the shared column policy.
pub fn draw_house_comparison_grid(
    comparison: &HouseComparison,
    active_points: &HashSet<String>,
    options: ComparisonGridOptions<'_>,
    point_label: &str,
    house_labels: [&str; 2],
    translator: &Translator,
) -> Result<String, AspectListError> {
    let [owner_house, projected_house] = house_labels;
    comparison_tables::house(
        comparison,
        active_points,
        options,
        point_label,
        owner_house,
        Some(projected_house),
        translator,
    )
}

/// SVG table comparing the outer wheel's points against the natal houses.
///
/// Port of `utils.draw_single_house_comparison_grid`: the Transit /
/// Progression one-column table (`points_owner_subject_number` is `2` on
/// those charts — the outer wheel's points in the natal houses, as the pin's
/// Transit `setup_house_comparison` call site passes literally).
/// Otherwise identical to [`draw_house_comparison_grid`] with the
/// `natal_house_label` value column. Point names decode through
/// `translator` (source `get_decoded_kerykeion_celestial_point_name` over
/// the drawer's language model).
///
/// # Errors
///
/// Propagates checked header selections from the shared column policy.
pub fn draw_single_house_comparison_grid(
    comparison: &HouseComparison,
    active_points: &HashSet<String>,
    options: ComparisonGridOptions<'_>,
    point_label: &str,
    natal_house_label: &str,
    translator: &Translator,
) -> Result<String, AspectListError> {
    comparison_tables::house(
        comparison,
        active_points,
        options,
        point_label,
        natal_house_label,
        None,
        translator,
    )
}

/// SVG table comparing one side's cusps against the reciprocal houses.
///
/// Port of `utils.draw_cusp_comparison_grid`: unlike the point tables the
/// value columns sit at the fixed `0`/`70` offsets (no estimator), the
/// title is 12 px bold, there is no active-points filter, and an empty
/// cusp list renders nothing at all (`""`). The owner cell prints the
/// short cusp label — the last whitespace-separated word of
/// `owner_cusp_label` (`"Cusp"` when it is empty) — plus the owner house
/// number, or `"-"` when the owner house is unknown. Word boundaries include
/// the ASCII information separators U+001C through U+001F.
///
/// # Errors
///
/// A nonempty whitespace-only owner label returns an index error when rows
/// exist. An empty selected cusp list returns before label inspection.
pub fn draw_cusp_comparison_grid(
    comparison: &HouseComparison,
    options: ComparisonGridOptions<'_>,
    owner_cusp_label: &str,
    projected_house_label: &str,
) -> Result<String, AspectListError> {
    comparison_tables::cusp(comparison, options, owner_cusp_label, projected_house_label)
}

/// SVG table comparing the outer wheel's cusps against the natal houses.
///
/// Port of `utils.draw_single_cusp_comparison_grid`: a straight delegation
/// to [`draw_cusp_comparison_grid`] upstream, and here too.
///
/// # Errors
///
/// Propagates the selected cusp-label error from [`draw_cusp_comparison_grid`].
pub fn draw_single_cusp_comparison_grid(
    comparison: &HouseComparison,
    options: ComparisonGridOptions<'_>,
    owner_cusp_label: &str,
    projected_house_label: &str,
) -> Result<String, AspectListError> {
    draw_cusp_comparison_grid(comparison, options, owner_cusp_label, projected_house_label)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Check label splitting before XML escaping, including the C0 separators
    /// recognized by the public chart utility and an empty reciprocal grid.
    #[test]
    fn comparison_columns_and_whitespace_cusp_label_keep_checked_index_errors() {
        assert_eq!(
            house_comparison_columns(&[], &[], &[], 10.0),
            Err(AspectListError::Index("list index out of range"))
        );
        let comparison = HouseComparison {
            first_subject_name: "A".into(),
            second_subject_name: "B".into(),
            first_points_in_second_houses: vec![],
            second_points_in_first_houses: vec![],
            first_cusps_in_second_houses: vec![crate::analysis::house_comparison::PointInHouse {
                point_name: "First_House".into(),
                point_degree: 0.0,
                point_sign: "Ari".into(),
                point_owner_name: "A".into(),
                point_owner_house_number: Some(1),
                point_owner_house_name: None,
                projected_house_number: 1,
                projected_house_name: "First_House".into(),
                projected_house_owner_name: "B".into(),
            }],
            second_cusps_in_first_houses: vec![],
        };
        let options = ComparisonGridOptions {
            owner_subject_number: 1,
            text_color: "ink",
            title: "Title",
            x_position: 0,
            y_position: 0,
        };
        for separator in [' ', '\t', '\u{a0}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{1f}'] {
            let label = format!("Owner{separator}A&B{separator}");
            let svg = draw_cusp_comparison_grid(&comparison, options, &label, "House").unwrap();
            assert!(svg.contains(">A&amp;B 1</text>"), "{label:?}");
            assert_eq!(
                draw_cusp_comparison_grid(&comparison, options, &format!(" {separator} "), "House"),
                Err(AspectListError::Index("list index out of range"))
            );
        }
        let empty = draw_cusp_comparison_grid(&comparison, options, "", "House").unwrap();
        assert!(empty.contains(">Cusp 1</text>"));
        // The early empty side never reads/splits the malformed owner label.
        assert_eq!(
            draw_cusp_comparison_grid(
                &comparison,
                ComparisonGridOptions {
                    owner_subject_number: 2,
                    ..options
                },
                "   ",
                "House"
            )
            .unwrap(),
            ""
        );
    }

    #[test]
    fn en_labels_cover_shortened_names() {
        assert_eq!(decode_grid_point_name_en("Medium_Coeli"), "Mc");
        assert_eq!(
            decode_grid_point_name_en("True_North_Lunar_Node"),
            "N. Node (T)"
        );
        assert_eq!(
            decode_grid_point_name_en("Pars_Fortunae"),
            "Part of Fortune"
        );
    }

    #[test]
    fn en_table_has_all_pinned_entries() {
        assert_eq!(EN_CELESTIAL_POINT_LABELS.len(), 76);
    }

    #[test]
    fn default_translator_matches_en_table() {
        // The generated ten-language table must render the same English
        // labels the transcribed table pins: every static key resolves
        // through the selected pack (the English-fallback arm never fires
        // on shipped names), dynamic names fall back to the slug.
        let translator = Translator::default();
        for (key, label) in EN_CELESTIAL_POINT_LABELS {
            assert_eq!(decode_grid_point_name(&translator, key), label, "{key}");
            assert_eq!(
                grid_point_label_with(&translator, key),
                grid_point_label(key),
                "{key}"
            );
        }
        assert_eq!(
            decode_grid_point_name(&translator, "Sun_Moon_Midpoint"),
            "Sun Moon Midpoint"
        );
    }

    #[test]
    fn balanced_thresholds_spread_points_evenly() {
        assert_eq!(
            select_planet_grid_thresholds(ChartType::Natal, 57),
            (19, 38, 57)
        );
    }

    #[test]
    fn fourth_column_grows_leftward() {
        assert_eq!(
            planet_grid_layout_position(40, (20, 28, 36), 125).unwrap(),
            (-375, 4)
        );
    }

    #[test]
    fn wide_names_widen_the_stride() {
        let names = vec!["N. Node (M)".to_owned()];
        let width = planet_grid_column_width(&names, false);
        assert!(width > GRID_COLUMN_WIDTH);
        // The stride is measured on the printed (abbreviated) label.
        let printed = grid_point_label("Mean_North_Lunar_Node");
        let expected =
            (GRID_ROW_CONTENT_RIGHT + estimate_text_width(&printed, 10.0) + GRID_COLUMN_GUTTER)
                .ceil() as i64;
        assert_eq!(width, expected.max(GRID_COLUMN_WIDTH));
    }

    #[test]
    fn invalid_elongation_is_rejected() {
        let error = calculate_moon_phase_chart_params(f64::NAN).unwrap_err();
        assert!(matches!(error, KerykeionError::InvalidConfiguration(_)));
    }

    #[test]
    fn negative_elongations_wrap_like_python() {
        let params = calculate_moon_phase_chart_params(-10.0).unwrap();
        assert_eq!(params.phase_angle, 350.0);
    }

    #[test]
    fn short_comparison_tables_keep_historic_offsets() {
        assert_eq!(
            house_comparison_columns(
                &["Return Point", "Natal House"],
                &["Sun", "Moon"],
                &[90.0],
                10.0
            )
            .unwrap(),
            vec![90.0]
        );
        assert_eq!(
            house_comparison_columns(&["A Point", "A", "B"], &["Sun"], &[90.0, 140.0], 10.0)
                .unwrap(),
            vec![90.0, 140.0]
        );
    }

    #[test]
    fn wide_comparison_names_push_columns_right() {
        let columns = house_comparison_columns(
            &["Return Point", "Return", "Radix"],
            &["Interpolated Perigee decoded long"],
            &[90.0, 140.0],
            10.0,
        )
        .unwrap();
        assert!(columns[0] > 90.0);
        assert!(columns[1] > columns[0]);
    }

    #[test]
    fn empty_cusp_comparison_renders_nothing() {
        let comparison = HouseComparison {
            first_subject_name: "A".to_owned(),
            second_subject_name: "B".to_owned(),
            first_points_in_second_houses: Vec::new(),
            second_points_in_first_houses: Vec::new(),
            first_cusps_in_second_houses: Vec::new(),
            second_cusps_in_first_houses: Vec::new(),
        };
        assert_eq!(
            draw_cusp_comparison_grid(
                &comparison,
                ComparisonGridOptions {
                    owner_subject_number: 1,
                    text_color: "#000000",
                    title: "Cusps",
                    x_position: 1090,
                    y_position: 0
                },
                "A Cusp",
                "B House"
            )
            .unwrap(),
            ""
        );
        assert_eq!(
            draw_single_cusp_comparison_grid(
                &comparison,
                ComparisonGridOptions {
                    owner_subject_number: 2,
                    text_color: "#000000",
                    title: "Cusps",
                    x_position: 980,
                    y_position: 0
                },
                "T Cusp",
                "N House"
            )
            .unwrap(),
            ""
        );
    }

    #[test]
    fn point_name_helpers_match_pin_probes() {
        // Live-pin literals (`kerykeion/charts/utils.py` at `f7608a1d`,
        // `KERYKEION_LEB_MODE=auto`, ephemeral `git archive` probe):
        // marker-preserving cuts, whitespace normalization, non-marker
        // parens (4-char, nested, unclosed) cut as plain text.
        assert_eq!(abbreviate_point_name("Sun", 56.0, 10.0), "Sun");
        assert_eq!(
            abbreviate_point_name("Nordknoten (T)", 56.0, 10.0),
            "Nordkn. (T)"
        );
        assert_eq!(
            abbreviate_point_name("Nordknoten (T)   ", 56.0, 10.0),
            "Nordkn. (T)"
        );
        assert_eq!(
            abbreviate_point_name("Mean Node (M)", 56.0, 10.0),
            "Mean. (M)"
        );
        assert_eq!(
            abbreviate_point_name("South Node (True)", 56.0, 10.0),
            "South Nod."
        );
        assert_eq!(
            abbreviate_point_name("A very long name (ABCD)", 56.0, 10.0),
            "A very long."
        );
        assert_eq!(
            abbreviate_point_name("A very long name (T))", 56.0, 10.0),
            "A very long."
        );
        assert_eq!(
            abbreviate_point_name("A very long name without marker at all times", 56.0, 10.0),
            "A very long."
        );
        assert_eq!(
            abbreviate_point_name("0123456789 (12)", 56.0, 10.0),
            "01234. (12)"
        );
        assert_eq!(
            abbreviate_point_name("XXXXXXXXXXXXXXXXXXXXXXXXXXXXXX", 56.0, 10.0),
            "XXXXXXX."
        );
        assert_eq!(abbreviate_point_name("", 56.0, 10.0), "");
        // Decode + grid-label arms over the same probe session.
        assert_eq!(
            decode_grid_point_name_en("Sun_Moon_Midpoint"),
            "Sun Moon Midpoint"
        );
        assert_eq!(grid_point_label("Pars_Fortunae"), "Part of Fort.");
        assert_eq!(grid_point_label("Sun_Moon_Midpoint"), "Sun Moon.");
        assert_eq!(grid_point_label("True_North_Lunar_Node"), "N. Node (T)");
    }

    #[test]
    fn grid_layout_offsets_are_checked_without_clamping() {
        for layout in [planet_grid_layout_position, gauquelin_grid_layout_position] {
            assert_eq!(layout(0, (20, 28, 36), i64::MIN).unwrap(), (0, 0));
            assert_eq!(layout(25, (20, 28, 36), i64::MAX).unwrap(), (-i64::MAX, 5));
            assert_eq!(
                layout(25, (20, 28, 36), i64::MIN),
                Err(AspectListError::Overflow(
                    "integer exceeds native signed capacity"
                ))
            );
            assert_eq!(
                layout(40, (20, 28, 36), i64::MAX),
                Err(AspectListError::Overflow(
                    "integer exceeds native signed capacity"
                ))
            );
            assert_eq!(
                layout(usize::MAX, (20, 28, 36), 0).unwrap(),
                (0, usize::MAX - 36)
            );
        }
    }

    #[test]
    fn house_origin_shift_retains_checked_capacity() {
        assert_eq!(
            main_house_grid_x_shifted(&[], false, 10, "Cusp").unwrap(),
            760
        );
        assert_eq!(
            main_house_grid_x_shifted(&[], false, i64::MAX, "Cusp"),
            Err(AspectListError::Overflow(
                "integer exceeds native signed capacity"
            ))
        );
    }
}
