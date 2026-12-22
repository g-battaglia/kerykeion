//! Dual-wheel info rows: top-left identity block and bottom-left info block.
//!
//! Port of `InfoSectionBuilder` plus the `TransitChartRenderer` /
//! `SynastryChartRenderer` `setup_info_sections` arms from
//! `kerykeion/charts/drawer.py` at the pin, with the text primitives they
//! stand on (`format_location_string`, `format_datetime_with_timezone`,
//! `convert_latitude/longitude_coordinate_to_string`,
//! `ChartDrawer._truncate_name`, `truncate_to_width`,
//! `subject_states_a_diurnality`, `has_visible_text`) from
//! `kerykeion/charts/utils.py`, `kerykeion/charts/drawer.py` and
//! `kerykeion/settings/config_constants.py`.
//!
//! Everything here resolves its labels through a [`Translator`]
//! (source `InfoSectionBuilder._translate` over the drawer's language
//! settings): label and value keys (`domification`, `houses`,
//! `perspective_type`, `lunar_phase` + phase names, `diurnal`/
//! `nocturnal`/`diurnality`, `relationship_score` + band,
//! `north`/`south`/`east`/`west` (+ `_letter`), `location`,
//! `latitude`, `longitude`, `day_of_week` + `weekdays.<day>`,
//! `chart_info_natal_label`, `chart_info_transit_label`,
//! `chart_info_progression_label`, `Transit`, `progression`,
//! `zodiac`/`tropical`/`ayanamsa`, `houses_system_<code>` +
//! `polar_fallback`, `composite_chart`/`midpoints`, `info`/`type` +
//! return labels). The conformance suites pin the English pack output
//! byte-exact; the translated suite pins the other nine packs.
//!
//! [`ChartDrawer`](crate::rendering::charts::ChartDrawer) wires the
//! Transit/Synastry/Progression/DualReturnChart arms through
//! [`transit_info_sections`] / [`synastry_info_sections`] /
//! [`progression_info_sections`] / [`dual_return_info_sections`] into
//! `render_dual_full` (`top_left_0..5`, `bottom_left_0..5`), and the
//! Natal/Composite/SingleReturnChart arms through
//! [`natal_info_sections`] / [`composite_info_sections`] /
//! [`single_return_info_sections`] into `render_full`.
//!
//! Conventions mirrored from the source:
//!
//! - Row budgets come from [`crate::rendering::charts::info_row_clear_width`] (wheel
//!   chord at 10 px text) except the dual diurnality line, which is capped
//!   by [`DIURNALITY_ROW_CLEAR_WIDTH`] (measured on its own row) — see
//!   [`dual_diurnality_info`].
//! - Widths are measured with the glyph table
//!   ([`crate::rendering::glyph_metrics::estimate_text_width`]), not the rough
//!   [`crate::rendering::charts::rough_text_width`] canvas average.
//! - `room > 0` / `<= budget` comparisons keep the source's strictness:
//!   a fit exactly on the budget passes, an overrun truncates.
//! - Wheel names on the dual diurnality line are first words at width 50
//!   (the pin `ChartDrawer._truncate_name` `truncate_at_space` arm: strip,
//!   first word, stripped-whole fallback), cut by measured width below.

use std::borrow::Cow;

use crate::analysis::relationship::RelationshipScore;
use crate::configuration::translations::Translator;
use crate::foundation::enums::ZodiacType;
use crate::foundation::models::{LunarPhase, Subject, SubjectRef};
use crate::foundation::systems::{Perspective, SiderealMode};
use crate::foundation::utilities::format_iso_display;
use crate::rendering::aspect_grids::AspectListError;
use crate::rendering::charts::{
    convert_decimal_to_degree_string, info_row_clear_width, truncate_first_word,
};
use crate::rendering::glyph_metrics::estimate_text_width;
use crate::techniques::returns::{ReturnType, return_label_keys};

/// Shared row-budget and measured-text fitting for typed and live frontends.
pub mod fitting;

/// Shared current/typed coordinate, location and local datetime label policies.
pub mod utilities;

/// Shared typed/live measured-name allocation and final row-width guard.
pub mod names;

/// Slot count of the bottom-left info block.
///
/// Port of `drawer._INFO_ROW_COUNT`.
pub const INFO_ROW_COUNT: usize = 6;

/// Drop of the natal bottom-left block below the template baselines.
///
/// Port of `drawer._NATAL_BLOCK_DROP`: the natal block's last line closes
/// level with the foot of the aspect grid (measured there, at y 532 —
/// chosen by eye from three renders 3 px apart), so the block drops 7 px
/// where the disc-less panels reclaim [`MOON_GLYPH_FOOTPRINT`]. Consumed by
/// the natal panel fit and the drawer packing pass.
pub const NATAL_BLOCK_DROP: f64 = 7.0;

/// Dead space a moonless panel reclaims under the info block, pixels.
///
/// Port of `drawer._MOON_GLYPH_FOOTPRINT`: the 10 px gap the disc holds
/// below the last line plus its own 20 px of height. Panels that draw no
/// disc (Synastry) slide their rows down by this and measure them on the
/// wider chord they then sit on.
pub const MOON_GLYPH_FOOTPRINT: f64 = 30.0;

/// Ceiling width of the dual diurnality row, pixels.
///
/// Port of `drawer.DIURNALITY_ROW_CLEAR_WIDTH`: the binding measurement is
/// the chord at the text top (y = 522 − 10 = 512 — centre (340, 290),
/// r = 240 — 228.8 px clear from x = 20), and the constant sits just
/// under it at 228.0; the 258.6 px baseline chord overstates the room by
/// 13%. A panel that lands the line higher gets the smaller of this and
/// its own row budget (see [`dual_diurnality_info`]).
pub const DIURNALITY_ROW_CLEAR_WIDTH: f64 = 228.0;

/// Default length cap for [`format_location_string`].
///
/// Port of the `max_length=35` default.
pub const LOCATION_MAX_LENGTH: usize = 35;

/// Font size every info row is measured at, pixels.
///
/// Port of the `font_size=10.0` default shared by `truncate_to_width`
/// and the row budgets.
pub const INFO_TEXT_FONT_SIZE: f64 = 10.0;

/// Ellipsis appended by [`truncate_to_width`].
///
/// Port of the `ellipsis_symbol="…"` default.
pub const INFO_ELLIPSIS: &str = "…";

/// Info-row display switches mirrored from `ChartDrawer`.
///
/// Source defaults: diurnality on, everything else off.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InfoOptions {
    /// Print the diurnality line (source `show_diurnality=True`).
    pub show_diurnality: bool,
    /// Print the synastry relationship-score rows
    /// (source `show_relationship_score=False`).
    pub show_relationship_score: bool,
    /// Mark a polar-substituted house system with `*` / `* (polar
    /// fallback)` (source `show_polar_fallback_note=False`).
    pub show_polar_fallback_note: bool,
    /// Append the ayanamsa offset to the sidereal zodiac line
    /// (source `show_ayanamsa_value=False`).
    pub show_ayanamsa_value: bool,
}

impl Default for InfoOptions {
    fn default() -> Self {
        InfoOptions {
            show_diurnality: true,
            show_relationship_score: false,
            show_polar_fallback_note: false,
            show_ayanamsa_value: false,
        }
    }
}

/// Shorten `location` to `max_length` code points, mirroring
/// `utils.format_location_string`.
///
/// A long `"first, middle, last"` keeps its ends (`"first, last"`);
/// anything still too long is cut with `"..."`. Lengths count code
/// points (`len()`), not bytes or graphemes, and nothing is stripped
/// first: `"Rome," + " Italy"` keeps both spaces (the pinned double
/// space in the doctest below).
///
/// ```rust
/// use kerykeion_core::rendering::info_rows::format_location_string;
/// assert_eq!(format_location_string("Rome", 35), "Rome");
/// assert_eq!(
///     format_location_string("Rome, Metropolitan City of Rome, Italy", 35),
///     "Rome,  Italy"
/// );
/// ```
pub fn format_location_string(location: &str, max_length: usize) -> String {
    utilities::native_location(location, max_length)
}

/// Shorten a location using a signed public character budget.
/// Negative limits retain the existing prefix-slice semantics; units are
/// Unicode scalar characters, not display width or UTF-8 bytes.
#[must_use]
pub fn format_location_string_signed(location: &str, max_length: i64) -> String {
    utilities::native_location_signed(location, max_length)
}

/// Render an ISO local datetime as `"YYYY-MM-DD HH:MM [±HH:MM]"`,
/// mirroring `utils.format_datetime_with_timezone`.
///
/// The offset is rounded to the minute (bankers), so a longitude-based
/// LMT offset like `+00:39:58` labels `[+00:40]`; a missing offset labels
/// `[+00:00]`. Negative-year and year-zero ISO strings
/// (`"-0500-…"`, `"0000-…"`) take the manual branch, since
/// `datetime.fromisoformat` cannot parse them.
///
/// ```rust
/// use kerykeion_core::rendering::info_rows::format_datetime_with_timezone;
/// assert_eq!(
///     format_datetime_with_timezone("2000-01-01T12:00:00+01:00").unwrap(),
///     "2000-01-01 12:00 [+01:00]"
/// );
/// assert_eq!(
///     format_datetime_with_timezone("-0500-03-21T12:00:00+01:35").unwrap(),
///     "-0500-03-21 12:00 [+01:35]"
/// );
/// ```
/// # Errors
///
/// Malformed ISO fields or missing extended-year delimiters produce an
/// invalid-value error. Parsed dates retain the underlying cause on failure.
/// Host formatting failures propagate unchanged.
pub fn format_datetime_with_timezone(iso: &str) -> Result<String, AspectListError> {
    utilities::native_datetime(iso)
}

/// Render a decimal-degree coordinate as `D°M'SS" <label>`, mirroring
/// `utils._convert_coordinate_to_string`.
///
/// The sign selects the label (negative takes `negative_label`); the
/// magnitude rounds to whole seconds with bankers rounding (the source's
/// `int(round(coord * 3600))`, where `round()` ties to even).
///
/// ```rust
/// use kerykeion_core::rendering::info_rows::convert_coordinate_to_string;
/// assert_eq!(convert_coordinate_to_string(12.5, "N", "S").unwrap(), "12°30'0\" N");
/// assert_eq!(convert_coordinate_to_string(-0.2, "E", "W").unwrap(), "0°12'0\" W");
/// ```
/// # Errors
///
/// Returns Value for a NaN integral conversion or Overflow for an infinite
/// seconds operand. Finite coordinates retain exact arbitrary integral seconds.
pub fn convert_coordinate_to_string(
    coord: f64,
    positive_label: &str,
    negative_label: &str,
) -> Result<String, AspectListError> {
    utilities::native_coordinate(coord, positive_label, negative_label)
}

/// Render a latitude with `N`/`S` abbreviations, mirroring
/// `utils.convert_latitude_coordinate_to_string` with the English
/// `"N"`/`"S"` labels.
/// # Errors
///
/// Returns Value for a NaN integral conversion or Overflow for an infinite
/// seconds operand. Finite coordinates retain exact arbitrary integral seconds.
pub fn convert_latitude_coordinate_to_string(coord: f64) -> Result<String, AspectListError> {
    convert_coordinate_to_string(coord, "N", "S")
}

/// Render a longitude with `E`/`W` abbreviations, mirroring
/// `utils.convert_longitude_coordinate_to_string` with the English
/// `"E"`/`"W"` labels.
/// # Errors
///
/// Returns Value for a NaN integral conversion or Overflow for an infinite
/// seconds operand. Finite coordinates retain exact arbitrary integral seconds.
pub fn convert_longitude_coordinate_to_string(coord: f64) -> Result<String, AspectListError> {
    convert_coordinate_to_string(coord, "E", "W")
}

/// Whether `text` puts any ink on the page, mirroring
/// `config_constants.has_visible_text`.
///
/// `str::trim` is not enough: zero-width spaces, joiners, bidi marks,
/// word joiners, soft hyphens and lone combining marks leave no ink but
/// survive trimming — a one-zero-width-space wheel name once rendered a
/// row reading "\u{200b} Nocturnal · Antonio Nocturnal", a value with no
/// owner. The pin tests `unicodedata.category` against
/// (`Cf`, `Mn`, `Me`, `Cc`); combining marks measure zero through the
/// glyph table here, and the format characters below are excluded
/// explicitly because width tables disagree on some of them (notably the
/// soft hyphen).
/// Unassigned and private-use code points also read as invisible here —
/// the source counts them visible by category default, but no rendered
/// name can rely on an unassigned glyph; documented as an adaptation.
///
/// ```rust
/// use kerykeion_core::rendering::info_rows::has_visible_text;
/// assert!(has_visible_text("Natal"));
/// assert!(!has_visible_text("   "));
/// assert!(!has_visible_text("\u{200d}"));
/// assert!(!has_visible_text("\u{200b}"));
/// ```
pub fn has_visible_text(text: &str) -> bool {
    crate::configuration::chart_settings::has_visible_codepoints(text.chars().map(u32::from))
}

/// Whether a subject's `is_diurnal` describes the chart drawn for it.
///
/// Port of `config_constants.subject_states_a_diurnality`: the single
/// source of truth for a rule the SVG panel and the text report both
/// apply so the two cannot drift. The value means something only for
/// Earth-centred perspectives (elsewhere the drawn Sun is not the one
/// measured, or there is no Sun at all) and only when the engine
/// produced one (a midpoint composite leaves it `None`). The drawer's
/// `show_diurnality=False` gate stays at the call site
/// ([`diurnality_value`]).
///
/// ```rust
/// use kerykeion_core::rendering::info_rows::subject_states_a_diurnality;
/// use kerykeion_core::foundation::systems::Perspective;
/// assert!(subject_states_a_diurnality(Perspective::ApparentGeocentric, Some(true)));
/// assert!(!subject_states_a_diurnality(Perspective::Heliocentric, Some(true)));
/// assert!(!subject_states_a_diurnality(Perspective::ApparentGeocentric, None));
/// ```
pub fn subject_states_a_diurnality(perspective: Perspective, is_diurnal: Option<bool>) -> bool {
    perspective.is_earth_centred() && is_diurnal.is_some()
}

/// Shorten `text` until the glyph table fits `budget` pixels at
/// `font_size`, mirroring `drawer.truncate_to_width`.
///
/// Text within budget passes through untouched; empty text stays empty
/// rather than becoming a bare ellipsis. Overlong text keeps its first
/// fitting code points plus `ellipsis_symbol`, always keeping at least
/// one character of non-empty input — returning nothing would leave the
/// value on the diurnality row with no owner, the ambiguity the wheel
/// names exist to remove. The overshoot is bounded by one glyph plus the
/// ellipsis. *budget* is in pixels at *font_size* (the info panel's 10 px
/// is the only in-module caller, but the size stays a parameter after a
/// 16 px caller measured against a hardcoded size overran by 53%).
/// Cuts by code point, not grapheme cluster, like the source: a
/// Devanagari conjunct or emoji ZWJ sequence can lose its tail, a quality
/// limit rather than a layout one since the pieces are charged
/// individually and the row never overruns.
///
/// ```rust
/// use kerykeion_core::rendering::info_rows::truncate_to_width;
/// assert_eq!(truncate_to_width("Short", 228.0, "…", 10.0), "Short");
/// assert_eq!(truncate_to_width("", 0.0, "…", 10.0), "");
/// ```
pub fn truncate_to_width(text: &str, budget: f64, ellipsis_symbol: &str, font_size: f64) -> String {
    fitting::truncate_native(text, budget, ellipsis_symbol, font_size)
}

/// Display name of a sidereal mode on the zodiac info line.
///
/// Port of the `ephe.get_ayanamsa_name(getattr(ephe, "SIDM_" + mode))`
/// arm of `ChartDrawer._get_zodiac_info`. The strings below are the
/// names the pinned product's backend reports for each mode, observed
/// read-only through the reference environment at the pin (ephemeral
/// probe, not a vendored fixture) — the same provenance as the
/// `house_name` strings behind [`crate::foundation::systems::HouseSystem::name`].
/// `User` reports the empty string, like the backend.
pub fn sidereal_mode_display_name(mode: SiderealMode) -> &'static str {
    match mode {
        SiderealMode::FaganBradley => "Fagan/Bradley",
        SiderealMode::Lahiri => "Lahiri",
        SiderealMode::Deluce => "De Luce",
        SiderealMode::Raman => "Raman",
        SiderealMode::Ushashashi => "Usha/Shashi",
        SiderealMode::Krishnamurti => "Krishnamurti",
        SiderealMode::DjwhalKhul => "Djwhal Khul",
        SiderealMode::Yukteshwar => "Yukteshwar",
        SiderealMode::JnBhasin => "J.N. Bhasin",
        SiderealMode::BabylKugler1 => "Babylonian/Kugler 1",
        SiderealMode::BabylKugler2 => "Babylonian/Kugler 2",
        SiderealMode::BabylKugler3 => "Babylonian/Kugler 3",
        SiderealMode::BabylHuber => "Babylonian/Huber",
        SiderealMode::BabylEtpsc => "Babylonian/Eta Piscium",
        SiderealMode::Aldebaran15Tau => "Babylonian/Aldebaran = 15 Tau",
        SiderealMode::Hipparchos => "Hipparchos",
        SiderealMode::Sassanian => "Sassanian",
        SiderealMode::J2000 => "J2000",
        SiderealMode::J1900 => "J1900",
        SiderealMode::B1950 => "B1950",
        SiderealMode::Aryabhata => "Aryabhata",
        SiderealMode::Aryabhata522 => "Aryabhata 522",
        SiderealMode::AryabhataMsun => "Aryabhata, mean Sun",
        SiderealMode::Galcent0Sag => "Galact. Center = 0 Sag",
        SiderealMode::GalcentCochrane => "Cochrane (Gal.Center = 0 Cap)",
        SiderealMode::GalcentMulaWilhelm => "Dhruva/Gal.Center/Mula (Wilhelm)",
        SiderealMode::GalcentRgilbrand => "Galactic Center (Gil Brand)",
        SiderealMode::GalequFiorenza => "Galactic Equator (Fiorenza)",
        SiderealMode::GalequIau1958 => "Galactic Equator (IAU1958)",
        SiderealMode::GalequMula => "Galactic Equator mid-Mula",
        SiderealMode::GalequTrue => "Galactic Equator",
        SiderealMode::GalalignMardyks => "Skydram (Mardyks)",
        SiderealMode::KrishnamurtiVp291 => "Krishnamurti-Senthilathiban",
        SiderealMode::Lahiri1940 => "Lahiri 1940",
        SiderealMode::LahiriIcrc => "Lahiri ICRC",
        SiderealMode::LahiriVp285 => "Lahiri VP285",
        SiderealMode::Suryasiddhanta => "Suryasiddhanta",
        SiderealMode::SuryasiddhantaMsun => "Suryasiddhanta, mean Sun",
        SiderealMode::SsCitra => "SS Citra",
        SiderealMode::SsRevati => "SS Revati",
        SiderealMode::TrueCitra => "True Citra",
        SiderealMode::TrueMula => "True Mula (Chandra Hari)",
        SiderealMode::TruePushya => "True Pushya (PVRN Rao)",
        SiderealMode::TrueRevati => "True Revati",
        SiderealMode::TrueSheoran => "\"Vedic\"/Sheoran",
        SiderealMode::BabylBritton => "Babylonian/Britton",
        SiderealMode::ValensMoon => "Vettius Valens",
        SiderealMode::User => "",
    }
}

/// Python display spelling of an optional nominal text value, without storage mutation.
fn display_text(value: Option<&str>) -> &str {
    value.unwrap_or("None")
}

/// Retain the selected location-length failure rather than inventing text.
fn location_text(value: Option<&str>) -> Result<&str, AspectListError> {
    value.ok_or_else(|| {
        AspectListError::Application(crate::KerykeionError::InvalidType(
            "object of type 'NoneType' has no len()".into(),
        ))
    })
}

/// Retain the first selected coordinate comparison failure for a missing value.
fn coordinate_value(value: Option<f64>) -> Result<f64, AspectListError> {
    value.ok_or_else(|| {
        AspectListError::Application(crate::KerykeionError::InvalidType(
            "'<' not supported between instances of 'NoneType' and 'float'".into(),
        ))
    })
}

/// Retain the selected ISO-prefix read failure without an empty-string substitute.
fn iso_text(value: Option<&str>) -> Result<&str, AspectListError> {
    value.ok_or_else(|| {
        AspectListError::Application(crate::KerykeionError::MissingField {
            name: "startswith",
            message: "'NoneType' object has no attribute 'startswith'".into(),
        })
    })
}

/// Zodiac/ayanamsa info line for the drawer's first subject.
///
/// Port of `ChartDrawer._get_zodiac_info` (via
/// `InfoSectionBuilder.build_zodiac_info`). Tropical subjects print
/// `"Zodiac: Tropical"`. Sidereal subjects print `"Ayanamsa: <mode>"`,
/// with the offset in degrees/minutes appended when
/// `show_ayanamsa_value` is set — degrees and minutes, not seconds: the
/// panel escapes its own text and the seconds symbol would reach the
/// reader as a literal `&quot;`. On a dual chart whose second subject
/// carries a visibly different offset the bare line stands (one line
/// cannot state two offsets, and printing the first's would state
/// something false about the outer wheel). Offsets compare as rendered
/// `"2"`-format strings, so two values rounding to the same degrees and
/// minutes count as the same claim — hiding the value for a difference
/// no reader could see would be its own dishonesty.
///
/// A `None` second subject is the single-wheel shape; sidereal subjects
/// always carry a concrete mode (enforced at construction), so the
/// `None`-mode arm is unreachable and renders the bare `"Ayanamsa: "`
/// rather than failing the chart.
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn zodiac_info(
    subject: &Subject,
    second_subject: Option<&Subject>,
    show_ayanamsa_value: bool,
    translator: &Translator,
) -> std::result::Result<String, crate::rendering::charts::wheel::aspect_primitives::ArithmeticError>
{
    zodiac_info_with_subjects(
        subject.into(),
        second_subject.map(Into::into),
        show_ayanamsa_value,
        translator,
    )
}

/// Borrowed variant of [`zodiac_info`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn zodiac_info_with_subjects(
    subject: SubjectRef<'_>,
    second_subject: Option<SubjectRef<'_>>,
    show_ayanamsa_value: bool,
    translator: &Translator,
) -> std::result::Result<String, crate::rendering::charts::wheel::aspect_primitives::ArithmeticError>
{
    zodiac_info_with_name_lookup(
        subject,
        second_subject,
        show_ayanamsa_value,
        translator,
        None,
    )
}

/// The plain template rows written before a renderer resolves a sidereal name.
///
/// A standalone zodiac row has no preceding fields. A complete info section
/// supplies six top rows and any preceding bottom rows in template write order.
#[derive(Clone, Copy, Debug, Default)]
pub struct SiderealNameRowPrefix<'a> {
    top: Option<&'a [String; INFO_ROW_COUNT]>,
    bottom: &'a [&'a str],
    rewritten_key: Option<&'static str>,
}

impl<'a> SiderealNameRowPrefix<'a> {
    fn new(top: &'a [String; INFO_ROW_COUNT], bottom: &'a [&'a str]) -> Self {
        Self {
            top: Some(top),
            bottom,
            rewritten_key: None,
        }
    }

    fn before_progression(top: &'a [String; INFO_ROW_COUNT]) -> Self {
        // Progression first uses the Transit rows, then relabels the outer
        // moment after the inherited info stage succeeds.
        Self {
            rewritten_key: Some("top_left_3"),
            ..Self::new(top, &[""])
        }
    }

    /// Iterate over the preceding template keys and their unescaped values.
    pub fn fields(self) -> impl Iterator<Item = (&'static str, &'a str)> {
        const TOP: [&str; INFO_ROW_COUNT] = [
            "top_left_0",
            "top_left_1",
            "top_left_2",
            "top_left_3",
            "top_left_4",
            "top_left_5",
        ];
        // Transit writes one bottom row and Synastry writes two before lookup.
        const BOTTOM: [&str; 2] = ["bottom_left_0", "bottom_left_1"];
        self.top
            .into_iter()
            .flat_map(|rows| TOP.into_iter().zip(rows.iter().map(String::as_str)))
            .chain(BOTTOM.into_iter().zip(self.bottom.iter().copied()))
    }

    /// Iterate over keys already written that the renderer keeps after lookup.
    pub fn retained_keys(self) -> impl Iterator<Item = &'static str> {
        self.fields()
            .map(|(key, _)| key)
            .filter(move |key| Some(*key) != self.rewritten_key)
    }
}

/// Optional display-name service for a single rendering call.
///
/// The lookup receives the first subject's named sidereal mode and any
/// preceding template rows. It supplies plain display text, which may be
/// empty. Core owns offset formatting, localization, row fitting and escaping.
pub type SiderealNameLookup<'a> =
    dyn Fn(SiderealMode, SiderealNameRowPrefix<'_>) -> Result<String, AspectListError> + Sync + 'a;

/// Format the zodiac row with an optional borrowed sidereal display-name service.
///
/// Tropical subjects and subjects without a mode do not call the service.
/// Without one, use Core's offline display labels.
///
/// # Errors
///
/// Propagates a lookup failure or a checked offset-formatting error.
pub fn zodiac_info_with_name_lookup(
    subject: SubjectRef<'_>,
    second_subject: Option<SubjectRef<'_>>,
    show_ayanamsa_value: bool,
    translator: &Translator,
    lookup: Option<&SiderealNameLookup<'_>>,
) -> Result<String, AspectListError> {
    zodiac_info_with_pending_rows(
        subject,
        second_subject,
        show_ayanamsa_value,
        translator,
        lookup,
        SiderealNameRowPrefix::default(),
    )
}

fn zodiac_info_with_pending_rows(
    subject: SubjectRef<'_>,
    second_subject: Option<SubjectRef<'_>>,
    show_ayanamsa_value: bool,
    translator: &Translator,
    lookup: Option<&SiderealNameLookup<'_>>,
    rows: SiderealNameRowPrefix<'_>,
) -> Result<String, AspectListError> {
    if subject.zodiac_type() == ZodiacType::Tropical {
        return Ok(format!(
            "{}: {}",
            translator.translate("zodiac", "Zodiac"),
            translator.translate("tropical", "Tropical")
        ));
    }
    let mode_name = match (subject.sidereal_mode(), lookup) {
        (Some(mode), Some(lookup)) => Cow::Owned(lookup(mode, rows)?),
        (Some(mode), None) => Cow::Borrowed(sidereal_mode_display_name(mode)),
        (None, _) => Cow::Borrowed(""),
    };
    let mut line = format!(
        "{}: {mode_name}",
        translator.translate("ayanamsa", "Ayanamsa")
    );
    if show_ayanamsa_value && let Some(value) = subject.ayanamsa_value() {
        if let Some(second) = second_subject {
            let differs = if let Some(other) = second.ayanamsa_value() {
                convert_decimal_to_degree_string(other, "2")?
                    != convert_decimal_to_degree_string(value, "2")?
            } else {
                true
            };
            if differs {
                return Ok(line);
            }
        }
        line.push_str(&format!(
            " ({})",
            convert_decimal_to_degree_string(value, "2")?
        ));
    }
    Ok(line)
}

/// Whether the zodiac row names a sidereal offset, and so wants the last
/// line of a bottom-anchored panel.
///
/// Port of `InfoSectionBuilder.zodiac_row_carries_an_ayanamsa`: asked of
/// the subject (`zodiac_type == "Sidereal"`), not matched on the rendered
/// word `"Ayanamsa"` (right in English, wrong in the other nine
/// languages). Consumed by the single-wheel packing pass; dual panels
/// fix their rows by slot.
pub fn zodiac_row_carries_an_ayanamsa(subject: &Subject) -> bool {
    zodiac_row_carries_an_ayanamsa_with_subjects(subject.into())
}

/// Borrowed variant of [`zodiac_row_carries_an_ayanamsa`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn zodiac_row_carries_an_ayanamsa_with_subjects(subject: SubjectRef<'_>) -> bool {
    subject.zodiac_type() == ZodiacType::Sidereal
}

/// Effective house-system name of one wheel, with the polar-fallback mark.
///
/// Port of `InfoSectionBuilder._translated_house_system`: the chart has
/// always printed the system actually used
/// ([`Subject::effective_house_system_name`](crate::foundation::models::Subject::effective_house_system_name)),
/// resolved through the translator under `"houses_system_<code>"`
/// (the EN pack value coincides with the effective name, pinned by the
/// conformance rows), and with `show_polar_fallback_note` also admits
/// the substitution — `*` when `terse`, else `"* (<polar_fallback>)"`.
pub fn translated_house_system(
    subject: &Subject,
    terse: bool,
    show_polar_fallback_note: bool,
    translator: &Translator,
) -> String {
    translated_house_system_with_subjects(
        subject.into(),
        terse,
        show_polar_fallback_note,
        translator,
    )
}

/// Borrowed variant of [`translated_house_system`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn translated_house_system_with_subjects(
    subject: SubjectRef<'_>,
    terse: bool,
    show_polar_fallback_note: bool,
    translator: &Translator,
) -> String {
    let house_key = format!("houses_system_{}", subject.effective_house_system().code());
    let mut name = translator.translate(&house_key, &subject.effective_house_system_name());
    if show_polar_fallback_note && subject.main_house_fallback().is_some() {
        name.push('*');
        if !terse {
            name.push_str(&format!(
                " ({})",
                translator.translate("polar_fallback", "polar fallback")
            ));
        }
    }
    name
}

/// Effective house-system name(s) for one or two wheels.
///
/// Port of `InfoSectionBuilder._translated_house_systems`: a single
/// wheel prints its system; two wheels sharing the *rendered* name
/// (fallback marks included — one wheel can land on Porphyry natively
/// while the other was substituted there) print it once, otherwise
/// `"first / second"`.
pub fn translated_house_systems(
    first: &Subject,
    second: Option<&Subject>,
    terse: bool,
    show_polar_fallback_note: bool,
    translator: &Translator,
) -> String {
    translated_house_systems_with_subjects(
        first.into(),
        second.map(Into::into),
        terse,
        show_polar_fallback_note,
        translator,
    )
}

/// Borrowed variant of [`translated_house_systems`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn translated_house_systems_with_subjects(
    first: SubjectRef<'_>,
    second: Option<SubjectRef<'_>>,
    terse: bool,
    show_polar_fallback_note: bool,
    translator: &Translator,
) -> String {
    let first_system =
        translated_house_system_with_subjects(first, terse, show_polar_fallback_note, translator);
    match second {
        None => first_system,
        Some(second) => {
            let second_system = translated_house_system_with_subjects(
                second,
                terse,
                show_polar_fallback_note,
                translator,
            );
            if second_system != first_system {
                format!("{first_system} / {second_system}")
            } else {
                first_system
            }
        }
    }
}

/// Whether the house row is about to gain a fallback mark from either
/// wheel.
///
/// Port of `InfoSectionBuilder._marks_a_polar_fallback`.
pub fn marks_a_polar_fallback(
    first: &Subject,
    second: Option<&Subject>,
    show_polar_fallback_note: bool,
) -> bool {
    marks_a_polar_fallback_with_subjects(
        first.into(),
        second.map(Into::into),
        show_polar_fallback_note,
    )
}

/// Borrowed variant of [`marks_a_polar_fallback`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn marks_a_polar_fallback_with_subjects(
    first: SubjectRef<'_>,
    second: Option<SubjectRef<'_>>,
    show_polar_fallback_note: bool,
) -> bool {
    if !show_polar_fallback_note {
        return false;
    }
    if first.main_house_fallback().is_some() {
        return true;
    }
    second.is_some_and(|other| other.main_house_fallback().is_some())
}

/// Compose a house-system row, shedding the fallback wording before the
/// words break.
///
/// Port of `InfoSectionBuilder._fit_house_row`: the spelled-out note is
/// worth the room when there is room, but a mid-word cut (`"(pol…"`)
/// reads as damage — at row 1 the wheel leaves ~147 px while
/// `"Domification: Porphyry* (polar fallback)"` wants 180 — so an
/// overlong marked row drops to the bare asterisk, keeping the one thing
/// it must not lose (that a substitution happened), and only then to
/// [`truncate_to_width`]. Measuring happens solely when a mark is
/// actually added — an unmarked row returns exactly as composed, even
/// past the budget. `verbose`/`terse` are the row composed with
/// `terse=false/true`.
///
/// # Errors
///
/// Propagates finite power overflow from a selected row budget. Unfitted and
/// omitted rows preserve their original early-return gates.
pub fn fit_house_row(
    verbose: String,
    terse: String,
    first: &Subject,
    second: Option<&Subject>,
    show_polar_fallback_note: bool,
    row_index: u8,
) -> Result<String, AspectListError> {
    fit_house_row_with_subjects(
        verbose,
        terse,
        first.into(),
        second.map(Into::into),
        show_polar_fallback_note,
        row_index,
    )
}

/// Borrowed variant of [`fit_house_row`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn fit_house_row_with_subjects(
    verbose: String,
    terse: String,
    first: SubjectRef<'_>,
    second: Option<SubjectRef<'_>>,
    show_polar_fallback_note: bool,
    row_index: u8,
) -> Result<String, AspectListError> {
    if !marks_a_polar_fallback_with_subjects(first, second, show_polar_fallback_note) {
        return Ok(verbose);
    }
    let budget = info_row_clear_width(row_index, 0.0)?;
    if estimate_text_width(&verbose, INFO_TEXT_FONT_SIZE) <= budget {
        return Ok(verbose);
    }
    if estimate_text_width(&terse, INFO_TEXT_FONT_SIZE) <= budget {
        return Ok(terse);
    }
    Ok(truncate_to_width(
        &terse,
        budget,
        INFO_ELLIPSIS,
        INFO_TEXT_FONT_SIZE,
    ))
}

/// `"Domification: <system(s)>"` row.
///
/// Port of `InfoSectionBuilder.build_domification_info` (fitted at
/// `row_index`; the Transit arm relies on the default `1` while drawing
/// the row one slot lower).
///
/// # Errors
///
/// Propagates finite power overflow from a selected row budget. Unfitted and
/// omitted rows preserve their original early-return gates.
pub fn domification_info(
    first: &Subject,
    second: Option<&Subject>,
    options: &InfoOptions,
    row_index: u8,
    translator: &Translator,
) -> Result<String, AspectListError> {
    domification_info_with_subjects(
        first.into(),
        second.map(Into::into),
        options,
        row_index,
        translator,
    )
}

/// Borrowed variant of [`domification_info`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn domification_info_with_subjects(
    first: SubjectRef<'_>,
    second: Option<SubjectRef<'_>>,
    options: &InfoOptions,
    row_index: u8,
    translator: &Translator,
) -> Result<String, AspectListError> {
    let label = translator.translate("domification", "Domification");
    fit_house_row_with_subjects(
        format!(
            "{label}: {}",
            translated_house_systems_with_subjects(
                first,
                second,
                false,
                options.show_polar_fallback_note,
                translator
            )
        ),
        format!(
            "{label}: {}",
            translated_house_systems_with_subjects(
                first,
                second,
                true,
                options.show_polar_fallback_note,
                translator
            )
        ),
        first,
        second,
        options.show_polar_fallback_note,
        row_index,
    )
}

/// Compact `"<system(s)> Houses"` row for dual wheels.
///
/// Port of `InfoSectionBuilder.build_houses_system_info`: the system the
/// cusps came from, not the one requested, so a polar chart never reads
/// as the system it could not be cast in.
///
/// # Errors
///
/// Propagates finite power overflow from a selected row budget. Unfitted and
/// omitted rows preserve their original early-return gates.
pub fn houses_system_info(
    first: &Subject,
    second: Option<&Subject>,
    options: &InfoOptions,
    row_index: u8,
    translator: &Translator,
) -> Result<String, AspectListError> {
    houses_system_info_with_subjects(
        first.into(),
        second.map(Into::into),
        options,
        row_index,
        translator,
    )
}

/// Borrowed variant of [`houses_system_info`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn houses_system_info_with_subjects(
    first: SubjectRef<'_>,
    second: Option<SubjectRef<'_>>,
    options: &InfoOptions,
    row_index: u8,
    translator: &Translator,
) -> Result<String, AspectListError> {
    let houses = translator.translate("houses", "Houses");
    fit_house_row_with_subjects(
        format!(
            "{} {houses}",
            translated_house_systems_with_subjects(
                first,
                second,
                false,
                options.show_polar_fallback_note,
                translator
            )
        ),
        format!(
            "{} {houses}",
            translated_house_systems_with_subjects(
                first,
                second,
                true,
                options.show_polar_fallback_note,
                translator
            )
        ),
        first,
        second,
        options.show_polar_fallback_note,
        row_index,
    )
}

/// `"Perspective: <type>"` line for one subject.
///
/// Port of `ChartDrawer._get_perspective_string`: both the label and the
/// value resolve through the translator (`perspective_key` is the
/// lowercased value with spaces as underscores, e.g.
/// `"apparent_geocentric"`).
pub fn perspective_string(perspective: Perspective, translator: &Translator) -> String {
    let value = perspective.as_str();
    let key = value.to_lowercase().replace(' ', "_");
    format!(
        "{}: {}",
        translator.translate("perspective_type", "Perspective"),
        translator.translate(&key, value)
    )
}

/// Perspective row, fitted to its slot when one is given.
///
/// Port of `InfoSectionBuilder.build_perspective_info`: fixed-slot
/// renderers pass the landing slot (a row below can come back empty and
/// the packing then carries this row down onto a wider chord —
/// [`refit_perspective_to_landing`] rebuilds it there). Without the fit
/// the Russian apparent-geocentric string (198 px) ran 19 px under the
/// wheel from slot 3 (178.7 px clear). `drop` is how far the panel's
/// block sits below the template baselines (moonless panels reclaim
/// [`MOON_GLYPH_FOOTPRINT`]): fitted at the template height, the same
/// Russian string was cut in a slot it fit with 55 px to spare.
///
/// # Errors
///
/// Propagates finite power overflow from a selected row budget. Unfitted and
/// omitted rows preserve their original early-return gates.
pub fn perspective_info(
    perspective: Perspective,
    row_index: Option<u8>,
    drop: f64,
    translator: &Translator,
) -> Result<String, AspectListError> {
    let row = perspective_string(perspective, translator);
    Ok(match row_index {
        Some(index) => truncate_to_width(
            &row,
            info_row_clear_width(index, drop)?,
            INFO_ELLIPSIS,
            INFO_TEXT_FONT_SIZE,
        ),
        None => row,
    })
}

/// Rebuild the perspective row for the slot the packing lands it on.
///
/// Port of `InfoSectionBuilder.refit_perspective_to_landing`: a row
/// below can come back empty — every solar arc states no diurnality, a
/// subject without a moon writes no phase line — and the packing then
/// carries the perspective down onto a wider chord, still cut for the
/// narrower slot it left. Called last, once the rows below `written_index`
/// are final.
///
/// # Errors
///
/// Propagates finite power overflow from a selected row budget. Unfitted and
/// omitted rows preserve their original early-return gates.
pub fn refit_perspective_to_landing(
    bottom: &mut [String; INFO_ROW_COUNT],
    perspective: Perspective,
    written_index: usize,
    drop: f64,
    translator: &Translator,
) -> Result<(), AspectListError> {
    // A row at or beyond the last slot cannot move. Check before adding
    // one because the public renderer can supply any representable index.
    if written_index >= INFO_ROW_COUNT - 1 {
        return Ok(());
    }
    let blanks_below = ((written_index + 1)..INFO_ROW_COUNT)
        .filter(|&later| bottom[later].is_empty())
        .count();
    if blanks_below > 0 {
        bottom[written_index] = perspective_info(
            perspective,
            Some((written_index + blanks_below) as u8),
            drop,
            translator,
        )?;
    }
    Ok(())
}

/// Lunar-phase caption row.
///
/// Port of `InfoSectionBuilder.build_lunar_phase_info`: `"[prefix]<label>:
/// <name>"`, or `""` when the subject carries no phase. (The old
/// `"Lunation Day: 9"` row is gone: the phase already says where in the
/// cycle the moon is, in the words a reader thinks in, and the disc says
/// it again in a picture.) Both the label (`"lunar_phase"`, whose EN pack
/// value is `"Lunar phase"` — the one shipped label in this module that
/// differs from its call-site default `"Lunar Phase"`, pinned byte-exact
/// by the conformance rows) and the phase name (`phase_key`, e.g.
/// `"full_moon"`) resolve through the translator. A long row sheds the
/// wheel-name prefix first (the phase keeps its own words — the value is
/// what the row exists to say; cutting from the end would spend the
/// budget on `"Solar Return Lunar phase:"` and amputate the word the
/// reader came for), and only then truncates the whole row: measured in
/// Times/Helvetica/Arial advances, a Russian or French return line
/// reaches 274 px against the 229 the last row clears.
/// `row_index` is the slot the row lands on; `None` skips fitting (the
/// natal panel fits at placement).
///
/// # Errors
///
/// Propagates finite power overflow from a selected row budget. Unfitted and
/// omitted rows preserve their original early-return gates.
pub fn lunar_phase_info(
    lunar_phase: Option<&LunarPhase>,
    prefix: &str,
    row_index: Option<u8>,
    translator: &Translator,
) -> Result<String, AspectListError> {
    let Some(phase) = lunar_phase else {
        return Ok(String::new());
    };
    let phase_name = phase.moon_phase_name.as_str();
    let phase_key = phase_name.to_lowercase().replace(' ', "_");
    let named_phase = format!(
        "{}: {}",
        translator.translate("lunar_phase", "Lunar Phase"),
        translator.translate(&phase_key, phase_name)
    );
    let row = format!("{prefix}{named_phase}");
    let Some(index) = row_index else {
        return Ok(row);
    };
    let budget = info_row_clear_width(index, 0.0)?;
    if estimate_text_width(&row, INFO_TEXT_FONT_SIZE) <= budget {
        return Ok(row);
    }
    let room = budget - estimate_text_width(&named_phase, INFO_TEXT_FONT_SIZE);
    let row = if room > 0.0 {
        format!(
            "{}{named_phase}",
            truncate_to_width(prefix, room, INFO_ELLIPSIS, INFO_TEXT_FONT_SIZE)
        )
    } else {
        named_phase
    };
    if estimate_text_width(&row, INFO_TEXT_FONT_SIZE) <= budget {
        return Ok(row);
    }
    Ok(truncate_to_width(
        &row,
        budget,
        INFO_ELLIPSIS,
        INFO_TEXT_FONT_SIZE,
    ))
}

/// The phase row on its own, for panels that lay their rows out as a
/// list.
///
/// Port of `InfoSectionBuilder.build_lunar_phase_info_line`.
///
/// # Errors
///
/// Propagates finite power overflow from a selected row budget. Unfitted and
/// omitted rows preserve their original early-return gates.
pub fn lunar_phase_info_line(
    subject: &Subject,
    prefix: &str,
    translator: &Translator,
) -> Result<String, AspectListError> {
    lunar_phase_info_line_with_subjects(subject.into(), prefix, translator)
}

/// Borrowed variant of [`lunar_phase_info_line`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn lunar_phase_info_line_with_subjects(
    subject: SubjectRef<'_>,
    prefix: &str,
    translator: &Translator,
) -> Result<String, AspectListError> {
    lunar_phase_info(subject.lunar_phase(), prefix, None, translator)
}

/// The bare `"Diurnal"`/`"Nocturnal"` value, or `""` when it does not
/// apply.
///
/// Port of `InfoSectionBuilder._diurnality_value`: `""` when the caller
/// opted out (`show_diurnality`), when the perspective is not cast from
/// the Earth, or when `is_diurnal` is `None` (a midpoint composite
/// represents no single sky). The Earth gate is about the Sun, not the
/// horizon — a heliocentric chart excludes the centre-body Sun from its
/// points, while a Marscentric one draws a Sun that is not the measured
/// one (`is_diurnal` comes from a tropical geocentric Sun: on a Liverpool
/// chart that is 196° while the Marscentric wheel draws 354°). Seven of
/// the eleven perspectives are in that position. The `None` check is
/// explicit rather than the day-defaulting sect helper, which would label
/// a skyless chart diurnal.
pub fn diurnality_value(
    show_diurnality: bool,
    perspective: Perspective,
    is_diurnal: Option<bool>,
    translator: &Translator,
) -> String {
    if !show_diurnality || !subject_states_a_diurnality(perspective, is_diurnal) {
        return String::new();
    }
    if is_diurnal == Some(true) {
        translator.translate("diurnal", "Diurnal")
    } else {
        translator.translate("nocturnal", "Nocturnal")
    }
}

/// Single-wheel diurnality line with an explicit sect option.
///
/// Port of `InfoSectionBuilder.build_diurnality_info` over a composite
/// subject, whose `is_diurnal` is `None` on midpoint charts (no single
/// sky — the line stays blank rather than defaulting to day, exactly
/// like the source's explicit `is None` check) and `Some` on Davison
/// charts. [`diurnality_info`] also delegates here, preserving an unknown
/// sect on an externally supplied natal or return model. No horizon is inferred.
pub fn diurnality_info_opt(
    perspective: Perspective,
    is_diurnal: Option<bool>,
    show_diurnality: bool,
    translator: &Translator,
) -> String {
    let value = diurnality_value(show_diurnality, perspective, is_diurnal, translator);
    if value.is_empty() {
        return String::new();
    }
    format!(
        "{}: {value}",
        translator.translate("diurnality", "Diurnality")
    )
}

/// Single-wheel diurnality line.
///
/// Port of `InfoSectionBuilder.build_diurnality_info`
/// (`"Diurnality: <value>"`, or `""`). Whether the Sun stood above the
/// horizon is an observable fact shared by every tradition, so the
/// wording stays descriptive and leaves any one school's vocabulary for
/// what follows from it out of the neutral panel. Consumed by the
/// single-wheel panels; the dual arms use [`dual_diurnality_info`];
/// composite wheels use [`diurnality_info_opt`] with the composite sect.
pub fn diurnality_info(
    subject: &Subject,
    show_diurnality: bool,
    translator: &Translator,
) -> String {
    diurnality_info_with_subjects(subject.into(), show_diurnality, translator)
}

/// Borrowed variant of [`diurnality_info`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn diurnality_info_with_subjects(
    subject: SubjectRef<'_>,
    show_diurnality: bool,
    translator: &Translator,
) -> String {
    diurnality_info_opt(
        subject.perspective_type(),
        subject.is_diurnal(),
        show_diurnality,
        translator,
    )
}

/// One wheel's contribution to the dual diurnality line.
#[derive(Debug, Clone)]
pub struct DiurnalWheel<'a, I = &'a str> {
    /// Perspective the wheel was cast in.
    pub perspective: Perspective,
    /// Day/night flag (`None` for a skyless composite).
    pub is_diurnal: Option<bool>,
    /// Wheel owner's display name (borrowed label or truncated owned copy).
    pub wheel_name: Cow<'a, str>,
    /// ISO UTC instant (only read when `second_may_be_directed`).
    pub utc_datetime: I,
}

/// One diurnality line covering both wheels of a dual chart.
///
/// Port of `InfoSectionBuilder.build_dual_diurnality_info`: each value
/// stands behind its own wheel's name (`"Natal Nocturnal"` needs no
/// heading), joined by a single-spaced `" · "` with no `"Diurnality:"`
/// label. The values and separators are fixed text, so the wheel names
/// absorb whatever is left, cut by measured width rather than character
/// count — eight ideographs are twice the width of eight Latin letters,
/// and a character cap once sent a Chinese-named synastry clean under the
/// wheel while its test stayed green (water-filling: a name wanting less
/// than its equal share hands the remainder over). The row is capped by
/// [`DIURNALITY_ROW_CLEAR_WIDTH`] on its own slot, or the slot's chord
/// budget when that is narrower (row 4 clears 200 px against row 5's 229;
/// allocating row 5's width into row 4 draws 28 px under the wheel).
/// A value with no visible owner blanks the whole row rather than
/// leaving it readable as both wheels'; when neither wheel states a
/// value — or the fixed text alone overruns — the row is `""`, and the
/// built row is re-measured before return (water-filling can hand a long
/// name less than its own one-glyph floor while the other takes its full
/// share; constructed adversarially the row came out 5 px over).
///
/// `second_may_be_directed` is the Progression arm: a solar-arc
/// directed chart shares the natal instant while shifting every point,
/// so its `is_diurnal` answers for the birth, not the drawn wheel —
/// sharing the instant then blanks the line (twin synastries share an
/// instant innocently, and only the progression renderer asks). The pin's
/// same-object guard (`first is not second`) has no arm here — wheels
/// are values, so an aliased same subject passed twice still blanks —
/// but that shape is degenerate (a progression of a chart against
/// itself) and no caller builds it.
///
/// # Errors
///
/// Propagates finite power overflow from a selected row budget. Unfitted and
/// omitted rows preserve their original early-return gates.
pub fn dual_diurnality_info(
    first: Option<DiurnalWheel<'_>>,
    second: Option<DiurnalWheel<'_>>,
    second_may_be_directed: bool,
    row_index: u8,
    options: &InfoOptions,
    translator: &Translator,
) -> Result<String, AspectListError> {
    dual_diurnality_info_with_instants(
        first,
        second,
        second_may_be_directed,
        row_index,
        options,
        translator,
    )
}

/// Whether an actual supplied UTC value can identify a symbolic direction.
trait InstantPresence {
    /// Missing metadata cannot establish that two charts share an instant.
    fn is_present(&self) -> bool;
}
impl InstantPresence for &str {
    fn is_present(&self) -> bool {
        true
    }
}
impl InstantPresence for Option<&str> {
    fn is_present(&self) -> bool {
        self.is_some()
    }
}

/// Share row fitting and directed-instant comparison for actual optional metadata.
fn dual_diurnality_info_with_instants<I: PartialEq + InstantPresence>(
    first: Option<DiurnalWheel<'_, I>>,
    second: Option<DiurnalWheel<'_, I>>,
    second_may_be_directed: bool,
    row_index: u8,
    options: &InfoOptions,
    translator: &Translator,
) -> Result<String, AspectListError> {
    if second_may_be_directed
        && let (Some(first_ref), Some(second_ref)) = (first.as_ref(), second.as_ref())
        && first_ref.utc_datetime.is_present()
        && first_ref.utc_datetime == second_ref.utc_datetime
    {
        return Ok(String::new());
    }
    let mut labelled: Vec<(Cow<'_, str>, String)> = Vec::new();
    for wheel in [first, second].into_iter().flatten() {
        let value = diurnality_value(
            options.show_diurnality,
            wheel.perspective,
            wheel.is_diurnal,
            translator,
        );
        if value.is_empty() {
            continue;
        }
        if !has_visible_text(&wheel.wheel_name) {
            return Ok(String::new());
        }
        labelled.push((wheel.wheel_name, value));
    }
    if labelled.is_empty() {
        return Ok(String::new());
    }
    names::native_render(&labelled, row_index)
}

/// Synastry relationship-score rows: the value, then its band.
///
/// Port of `InfoSectionBuilder.build_relationship_score_info`: two
/// empty strings unless the option is on *and* the chart data actually
/// carries a score (the generic factory computes none — a chart drawn
/// from it prints nothing rather than a zero it never measured). Two
/// rows because the pair needs both the count and the band it falls in,
/// and the first row's ~134 px cannot hold
/// `"Relationship Score: 12 (Important)"` even in English.
///
/// # Errors
///
/// Propagates finite power overflow from a selected row budget. Unfitted and
/// omitted rows preserve their original early-return gates.
pub fn relationship_score_info(
    show_relationship_score: bool,
    score: Option<&RelationshipScore>,
    translator: &Translator,
) -> Result<(String, String), AspectListError> {
    relationship_score_info_view(
        show_relationship_score,
        score.map(crate::analysis::relationship::RelationshipScoreView::Typed),
        translator,
    )
}

/// Render the same score rows from an admitted typed or stored metadata owner.
/// The supplied value/band are displayed without scoring or integer narrowing;
/// original visibility gates, translation, measured widths and errors apply.
pub(crate) fn relationship_score_info_view(
    show_relationship_score: bool,
    score: Option<crate::analysis::relationship::RelationshipScoreView<'_>>,
    translator: &Translator,
) -> Result<(String, String), AspectListError> {
    if !show_relationship_score {
        return Ok((String::new(), String::new()));
    }
    let Some(score) = score else {
        return Ok((String::new(), String::new()));
    };
    let (score_value, score_description) = score.summary();
    let label = translator.translate("relationship_score", "Relationship Score");
    let description_key = format!(
        "relationship_score_{}",
        score_description.to_lowercase().replace(' ', "_")
    );
    let description = translator.translate(&description_key, score_description);
    Ok((
        truncate_to_width(
            &format!("{label}: {score_value}"),
            info_row_clear_width(0, 0.0)?,
            INFO_ELLIPSIS,
            INFO_TEXT_FONT_SIZE,
        ),
        truncate_to_width(
            &description,
            info_row_clear_width(1, 0.0)?,
            INFO_ELLIPSIS,
            INFO_TEXT_FONT_SIZE,
        ),
    ))
}

/// `"41°52'12\" N"` / `"12°29'36\" E"` coordinate pair.
///
/// Port of `InfoSectionBuilder.build_location_coordinates` with the
/// abbreviated labels the dual arms pass (`north_letter` etc.).
/// Rust subjects always carry coordinates (a missing location fails
/// construction), so the source's `lat is None` guards have no arm here.
/// # Errors
///
/// Returns Value for a NaN integral conversion or Overflow for an infinite
/// seconds operand. Finite coordinates retain exact arbitrary integral seconds.
pub fn location_coordinates(
    latitude: f64,
    longitude: f64,
    translator: &Translator,
) -> Result<(String, String), AspectListError> {
    Ok((
        convert_coordinate_to_string(
            latitude,
            &translator.translate("north_letter", "N"),
            &translator.translate("south_letter", "S"),
        )?,
        convert_coordinate_to_string(
            longitude,
            &translator.translate("east_letter", "E"),
            &translator.translate("west_letter", "W"),
        )?,
    ))
}

/// Rendered latitude/longitude with full `North`/`South`/`East`/`West`
/// words instead of the `N`/`S`/`E`/`W` abbreviations.
///
/// Port of `InfoSectionBuilder.build_location_coordinates` with its
/// default `use_abbreviations=False`: the DualReturnChart info panel
/// calls it without the flag (unlike Transit/Synastry/Progression, which
/// pass `True`), so its coordinate rows read `"41°54'0" North"`, not
/// `"41°54'0" N"`. Both the words and the letters resolve through the
/// translator.
///
/// ```rust
/// use kerykeion_core::rendering::info_rows::location_coordinates_words;
/// use kerykeion_core::configuration::translations::Translator;
/// assert_eq!(
///     location_coordinates_words(41.9, -74.006, &Translator::default()).unwrap().0.split(' ').last(),
///     Some("North"),
/// );
/// ```
/// # Errors
///
/// Returns Value for a NaN integral conversion or Overflow for an infinite
/// seconds operand. Finite coordinates retain exact arbitrary integral seconds.
pub fn location_coordinates_words(
    latitude: f64,
    longitude: f64,
    translator: &Translator,
) -> Result<(String, String), AspectListError> {
    Ok((
        convert_coordinate_to_string(
            latitude,
            &translator.translate("north", "North"),
            &translator.translate("south", "South"),
        )?,
        convert_coordinate_to_string(
            longitude,
            &translator.translate("east", "East"),
            &translator.translate("west", "West"),
        )?,
    ))
}

/// Rendered top-left + bottom-left rows of a dual chart.
#[derive(Debug, Clone, PartialEq)]
pub struct DualInfoRows {
    /// `top_left_0..5`: moments, places and coordinates.
    pub top: [String; INFO_ROW_COUNT],
    /// `bottom_left_0..5`: zodiac, houses, perspective, sect, phase.
    pub bottom: [String; INFO_ROW_COUNT],
}

/// Transit top-left / bottom-left rows.
///
/// Port of `TransitChartRenderer.setup_info_sections` (row text only;
/// the lunar disc keeps its [`crate::rendering::side_grids`] rendering, which reads
/// the same second-subject phase). The block is one row shorter than the
/// template since the lunation day left, and the gap is taken off the
/// top: the phase closes the block so the disc under it captions the
/// right row. The domification fit is taken at row 1 while the row
/// draws on slot 2, exactly like the source.
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn transit_info_sections(
    first: &Subject,
    second: &Subject,
    options: &InfoOptions,
    translator: &Translator,
) -> std::result::Result<
    DualInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    transit_info_sections_with_subjects(first.into(), second.into(), options, translator)
}

/// Borrowed variant of [`transit_info_sections`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn transit_info_sections_with_subjects(
    first: SubjectRef<'_>,
    second: SubjectRef<'_>,
    options: &InfoOptions,
    translator: &Translator,
) -> std::result::Result<
    DualInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    transit_info_sections_with_lookup(first, second, options, translator, None)
}

pub(crate) fn transit_info_sections_with_lookup(
    first: SubjectRef<'_>,
    second: SubjectRef<'_>,
    options: &InfoOptions,
    translator: &Translator,
    lookup: Option<&SiderealNameLookup<'_>>,
) -> std::result::Result<
    DualInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    let (natal_lat, natal_lon) = if let Some(latitude) = first.lat() {
        location_coordinates(latitude, coordinate_value(first.lng())?, translator)?
    } else {
        (String::new(), String::new())
    };
    let (transit_lat, transit_lon) = if let Some(latitude) = second.lat() {
        location_coordinates(latitude, coordinate_value(second.lng())?, translator)?
    } else {
        (String::new(), String::new())
    };
    let natal_dt = format_datetime_with_timezone(iso_text(first.iso_formatted_local_datetime())?)?;
    let natal_place = format!(
        "{}, {}",
        format_location_string(location_text(first.city())?, LOCATION_MAX_LENGTH),
        display_text(first.nation())
    );
    let transit_dt = second
        .iso_formatted_local_datetime()
        .map(format_datetime_with_timezone)
        .transpose()?
        .unwrap_or_default();
    let transit_place = format!(
        "{}, {}",
        format_location_string(location_text(second.city())?, LOCATION_MAX_LENGTH),
        display_text(second.nation())
    );
    let top = [
        format!(
            "{}: {natal_dt}",
            translator.translate("chart_info_natal_label", "Natal")
        ),
        natal_place,
        format!("{natal_lat}  ·  {natal_lon}"),
        format!(
            "{}: {transit_dt}",
            translator.translate("chart_info_transit_label", "Transit")
        ),
        transit_place,
        format!("{transit_lat}  ·  {transit_lon}"),
    ];
    let mut bottom = [
        String::new(),
        zodiac_info_with_pending_rows(
            first,
            Some(second),
            options.show_ayanamsa_value,
            translator,
            lookup,
            SiderealNameRowPrefix::new(&top, &[""]),
        )?,
        domification_info_with_subjects(first, Some(second), options, 1, translator)?,
        perspective_info(second.perspective_type(), Some(3), 0.0, translator)?,
        dual_diurnality_info_with_instants(
            Some(DiurnalWheel {
                perspective: first.perspective_type(),
                is_diurnal: first.is_diurnal(),
                wheel_name: Cow::Owned(translator.translate("chart_info_natal_label", "Natal")),
                utc_datetime: first.iso_formatted_utc_datetime(),
            }),
            Some(DiurnalWheel {
                perspective: second.perspective_type(),
                is_diurnal: second.is_diurnal(),
                wheel_name: Cow::Owned(translator.translate("chart_info_transit_label", "Transit")),
                utc_datetime: second.iso_formatted_utc_datetime(),
            }),
            false,
            4,
            options,
            translator,
        )?,
        lunar_phase_info(
            second.lunar_phase(),
            &format!("{} ", translator.translate("Transit", "Transit")),
            Some(5),
            translator,
        )?,
    ];
    // A heliocentric wheel states no diurnality and a moonless one no
    // phase: the packing then lands the perspective lower, and the fit
    // taken at row 3 follows it down.
    refit_perspective_to_landing(&mut bottom, second.perspective_type(), 3, 0.0, translator)?;
    Ok(DualInfoRows { top, bottom })
}

/// Progression top-left / bottom-left rows.
///
/// Port of `ProgressionChartRenderer.setup_info_sections` (row text only;
/// the lunar disc keeps its [`crate::rendering::side_grids`] rendering, which reads
/// the same second-subject phase): the Transit block relabelled to the
/// progressed wheel. The second-wheel label reads `"Progression"` on the
/// moment row, the diurnality row and the lunar-phase prefix; the
/// diurnality call passes `second_may_be_directed` so a solar-arc
/// directed chart — which shares the natal instant while shifting every
/// point — blanks the line instead of stating the birth's sect for the
/// drawn wheel. A secondary progression is cast for a real later moment
/// and keeps its line. The refit runs again after the rewrite: the rows
/// the Transit fit was taken against have just moved, and a directed
/// wheel blanking the diurnality lands the perspective a row lower, cut
/// for a chord narrower than the one it is drawn on.
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn progression_info_sections(
    first: &Subject,
    second: &Subject,
    options: &InfoOptions,
    translator: &Translator,
) -> std::result::Result<
    DualInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    progression_info_sections_with_subjects(first.into(), second.into(), options, translator)
}

/// Borrowed variant of [`progression_info_sections`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn progression_info_sections_with_subjects(
    first: SubjectRef<'_>,
    second: SubjectRef<'_>,
    options: &InfoOptions,
    translator: &Translator,
) -> std::result::Result<
    DualInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    progression_info_sections_with_lookup(first, second, options, translator, None)
}

pub(crate) fn progression_info_sections_with_lookup(
    first: SubjectRef<'_>,
    second: SubjectRef<'_>,
    options: &InfoOptions,
    translator: &Translator,
    lookup: Option<&SiderealNameLookup<'_>>,
) -> std::result::Result<
    DualInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    let (natal_lat, natal_lon) = location_coordinates(
        coordinate_value(first.lat())?,
        coordinate_value(first.lng())?,
        translator,
    )?;
    let (progressed_lat, progressed_lon) = location_coordinates(
        coordinate_value(second.lat())?,
        coordinate_value(second.lng())?,
        translator,
    )?;
    let natal_dt = format_datetime_with_timezone(iso_text(first.iso_formatted_local_datetime())?)?;
    let natal_place = format!(
        "{}, {}",
        format_location_string(location_text(first.city())?, LOCATION_MAX_LENGTH),
        display_text(first.nation())
    );
    let progressed_dt =
        format_datetime_with_timezone(iso_text(second.iso_formatted_local_datetime())?)?;
    let progressed_place = format!(
        "{}, {}",
        format_location_string(location_text(second.city())?, LOCATION_MAX_LENGTH),
        display_text(second.nation())
    );
    let (outer_label_key, outer_label_default) = if lookup.is_some() {
        ("chart_info_transit_label", "Transit")
    } else {
        ("chart_info_progression_label", "Progression")
    };
    let mut top = [
        format!(
            "{}: {natal_dt}",
            translator.translate("chart_info_natal_label", "Natal")
        ),
        natal_place,
        format!("{natal_lat}  ·  {natal_lon}"),
        format!(
            "{}: {progressed_dt}",
            translator.translate(outer_label_key, outer_label_default)
        ),
        progressed_place,
        format!("{progressed_lat}  ·  {progressed_lon}"),
    ];
    let zodiac = zodiac_info_with_pending_rows(
        first,
        Some(second),
        options.show_ayanamsa_value,
        translator,
        lookup,
        SiderealNameRowPrefix::before_progression(&top),
    )?;
    let mut bottom = [
        String::new(),
        zodiac,
        domification_info_with_subjects(first, Some(second), options, 1, translator)?,
        perspective_info(second.perspective_type(), Some(3), 0.0, translator)?,
        dual_diurnality_info_with_instants(
            Some(DiurnalWheel {
                perspective: first.perspective_type(),
                is_diurnal: first.is_diurnal(),
                wheel_name: Cow::Owned(translator.translate("chart_info_natal_label", "Natal")),
                utc_datetime: first.iso_formatted_utc_datetime(),
            }),
            Some(DiurnalWheel {
                perspective: second.perspective_type(),
                is_diurnal: second.is_diurnal(),
                wheel_name: Cow::Owned(
                    translator.translate("chart_info_progression_label", "Progression"),
                ),
                utc_datetime: second.iso_formatted_utc_datetime(),
            }),
            true,
            4,
            options,
            translator,
        )?,
        lunar_phase_info(
            second.lunar_phase(),
            &format!("{} ", translator.translate("progression", "Progression")),
            Some(5),
            translator,
        )?,
    ];
    refit_perspective_to_landing(&mut bottom, second.perspective_type(), 3, 0.0, translator)?;
    if lookup.is_some() {
        top[3] = format!(
            "{}: {progressed_dt}",
            translator.translate("chart_info_progression_label", "Progression")
        );
    }
    Ok(DualInfoRows { top, bottom })
}

/// DualReturnChart top-left / bottom-left rows.
///
/// Port of `DualReturnChartRenderer.setup_info_sections` (row text only;
/// the lunar disc keeps its [`crate::rendering::side_grids`] rendering, which reads
/// the same second-subject phase). Unlike every other dual panel this one
/// names the RETURN first: the top block leads with the return label +
/// moment + coordinates, then the natal name + moment + coordinates. The
/// bottom block sets slots 0–1 (zodiac, return-wheel domification) and
/// 3–5 (natal perspective, dual sect, return phase), leaving slot 2 blank
/// like the source, which never writes it.
///
/// The return label is the English default of [`return_label_keys`] for
/// `return_type` (`None` — a hand-built pair without return metadata —
/// reads `"Return"`, exactly like the source `getattr` fall-through). The
/// lunar-phase prefix drops any word the `"Lunar Phase"` label already
/// carries (`"Lunar Return"` → `"Return "`, `"Solar Return"` stays whole),
/// and the sect row pairs `"Natal"` with that same return label. A
/// moonless return moment writes no phase row and the perspective fit
/// follows it down the packing, as on the transit panel.
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn dual_return_info_sections(
    first: &Subject,
    second: &Subject,
    return_type: Option<ReturnType>,
    options: &InfoOptions,
    translator: &Translator,
) -> std::result::Result<
    DualInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    dual_return_info_sections_with_subjects(
        first.into(),
        second.into(),
        return_type,
        options,
        translator,
    )
}

/// Borrowed variant of [`dual_return_info_sections`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn dual_return_info_sections_with_subjects(
    first: SubjectRef<'_>,
    second: SubjectRef<'_>,
    return_type: Option<ReturnType>,
    options: &InfoOptions,
    translator: &Translator,
) -> std::result::Result<
    DualInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    dual_return_info_sections_with_lookup(first, second, return_type, options, translator, None)
}

pub(crate) fn dual_return_info_sections_with_lookup(
    first: SubjectRef<'_>,
    second: SubjectRef<'_>,
    return_type: Option<ReturnType>,
    options: &InfoOptions,
    translator: &Translator,
    lookup: Option<&SiderealNameLookup<'_>>,
) -> std::result::Result<
    DualInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    let (return_key, return_default) = return_label_keys(return_type);
    let return_label = translator.translate(return_key, return_default);
    // Full-word coordinates: the DualReturnChart panel calls
    // `build_location_coordinates` without the abbreviations flag.
    let (natal_lat, natal_lon) = location_coordinates_words(
        coordinate_value(first.lat())?,
        coordinate_value(first.lng())?,
        translator,
    )?;
    let (return_lat, return_lon) = location_coordinates_words(
        coordinate_value(second.lat())?,
        coordinate_value(second.lng())?,
        translator,
    )?;
    let return_dt =
        format_datetime_with_timezone(iso_text(second.iso_formatted_local_datetime())?)?;
    let natal_dt = format_datetime_with_timezone(iso_text(first.iso_formatted_local_datetime())?)?;
    let top = [
        format!("{return_label}:"),
        return_dt,
        format!("{return_lat} / {return_lon}"),
        first.name().to_owned(),
        natal_dt,
        format!("{natal_lat} / {natal_lon}"),
    ];
    // Words the phase label already carries add no information in front
    // of it (`"Lunar Return Lunar phase"` says the same word twice); a
    // solar return keeps its name whole, having nothing in common with
    // the label. The set is built from the translated label, exactly
    // like the source (`"Retour Lunaire Phase Lunaire"` dedups in
    // French too).
    let lunar_label = translator.translate("lunar_phase", "Lunar Phase");
    let label_words: std::collections::HashSet<String> = lunar_label
        .split(' ')
        .map(|word| word.to_lowercase())
        .collect();
    let wheel: Vec<&str> = return_label
        .split(' ')
        .filter(|word| !label_words.contains(&word.to_lowercase()))
        .collect();
    let prefix = if wheel.is_empty() {
        String::new()
    } else {
        format!("{} ", wheel.join(" "))
    };
    let mut bottom = [
        zodiac_info_with_pending_rows(
            first,
            Some(second),
            options.show_ayanamsa_value,
            translator,
            lookup,
            SiderealNameRowPrefix::new(&top, &[]),
        )?,
        domification_info_with_subjects(first, Some(second), options, 1, translator)?,
        String::new(),
        perspective_info(first.perspective_type(), Some(3), 0.0, translator)?,
        dual_diurnality_info_with_instants(
            Some(DiurnalWheel {
                perspective: first.perspective_type(),
                is_diurnal: first.is_diurnal(),
                wheel_name: Cow::Owned(translator.translate("chart_info_natal_label", "Natal")),
                utc_datetime: first.iso_formatted_utc_datetime(),
            }),
            Some(DiurnalWheel {
                perspective: second.perspective_type(),
                is_diurnal: second.is_diurnal(),
                wheel_name: Cow::Owned(return_label.clone()),
                utc_datetime: second.iso_formatted_utc_datetime(),
            }),
            false,
            4,
            options,
            translator,
        )?,
        lunar_phase_info(second.lunar_phase(), &prefix, Some(5), translator)?,
    ];
    // A moonless return moment writes no phase row; the perspective's fit
    // follows it down the packing, as on the transit panel.
    refit_perspective_to_landing(&mut bottom, first.perspective_type(), 3, 0.0, translator)?;
    Ok(DualInfoRows { top, bottom })
}

/// Rendered top-left + bottom-left rows of a single-wheel derived chart.
///
/// Same six-slot shape as [`DualInfoRows`]: the Composite and
/// SingleReturnChart renderers write the same `top_left_0..5` /
/// `bottom_left_0..5` template keys as the dual panels.
#[derive(Debug, Clone, PartialEq)]
pub struct SingleInfoRows {
    /// `top_left_0..5`: moments, places and coordinates.
    pub top: [String; INFO_ROW_COUNT],
    /// `bottom_left_0..5`: zodiac, houses, perspective, sect, phase.
    pub bottom: [String; INFO_ROW_COUNT],
}

/// Composite top-left / bottom-left rows.
///
/// Port of `CompositeChartRenderer.setup_info_sections` (row text only;
/// the panel draws no lunar disc). The top block names both parents
/// (name, `"%Y-%m-%d %H:%M"` moment, abbreviated coordinates) — note
/// the source asymmetry: the first pair joins with a blank, the second
/// with `" / "`. The bottom block carries the zodiac and the house
/// system of the composite wheel itself (`subject`), the FIRST parent's
/// perspective (fitted at row 3 when the composite states a sect, else
/// row 4, measured on the disc-less chord), the fixed
/// `"Composite Chart - Midpoints"` line, the composite sect
/// (`is_diurnal`: `None` on midpoint charts blanks the line, `Some` on
/// Davison charts states it), and a trailing blank.
///
/// `subject` supplies the stored composite points/configuration;
/// `first`/`second` are its actual parent charts. The borrowed canonical route
/// reads [`crate::subjects::composite::CompositeSubject::subject`] directly; the dated
/// wrapper preserves legacy callers. All labels resolve through `translator`
/// (source `InfoSectionBuilder._translate`).
///
/// ```rust
/// use kerykeion_core::rendering::info_rows::{InfoOptions, composite_info_sections};
/// # use kerykeion_core::foundation::models::Subject;
/// # fn wheel() -> Subject { todo!() }
/// # fn parent() -> Subject { todo!() }
/// // let rows = composite_info_sections(&wheel(), &parent(), &parent(), None, &InfoOptions::default());
/// // assert_eq!(rows.bottom[3], "Composite Chart - Midpoints");
/// ```
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn composite_info_sections(
    subject: &Subject,
    first: &Subject,
    second: &Subject,
    is_diurnal: Option<bool>,
    options: &InfoOptions,
    translator: &Translator,
) -> std::result::Result<
    SingleInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    composite_info_sections_with_subjects(
        subject.into(),
        first.into(),
        second.into(),
        is_diurnal,
        options,
        translator,
    )
}

/// Borrowed variant of [`composite_info_sections`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn composite_info_sections_with_subjects(
    subject: SubjectRef<'_>,
    first: SubjectRef<'_>,
    second: SubjectRef<'_>,
    is_diurnal: Option<bool>,
    options: &InfoOptions,
    translator: &Translator,
) -> std::result::Result<
    SingleInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    composite_info_sections_with_lookup(
        subject, first, second, is_diurnal, options, translator, None,
    )
}

pub(crate) fn composite_info_sections_with_lookup(
    subject: SubjectRef<'_>,
    first: SubjectRef<'_>,
    second: SubjectRef<'_>,
    is_diurnal: Option<bool>,
    options: &InfoOptions,
    translator: &Translator,
    lookup: Option<&SiderealNameLookup<'_>>,
) -> std::result::Result<
    SingleInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    let (first_lat, first_lng) = location_coordinates(
        coordinate_value(first.lat())?,
        coordinate_value(first.lng())?,
        translator,
    )?;
    let (second_lat, second_lng) = location_coordinates(
        coordinate_value(second.lat())?,
        coordinate_value(second.lng())?,
        translator,
    )?;
    let top = [
        first.name().to_owned(),
        format_iso_display(
            iso_text(first.iso_formatted_local_datetime())?,
            "%Y-%m-%d %H:%M",
        )
        .unwrap_or_default(),
        format!("{first_lat} {first_lng}"),
        second.name().to_owned(),
        format_iso_display(
            iso_text(second.iso_formatted_local_datetime())?,
            "%Y-%m-%d %H:%M",
        )
        .unwrap_or_default(),
        format!("{second_lat} / {second_lng}"),
    ];
    let diurnality = diurnality_info_opt(
        subject.perspective_type(),
        is_diurnal,
        options.show_diurnality,
        translator,
    );
    let bottom = [
        zodiac_info_with_pending_rows(
            subject,
            None,
            options.show_ayanamsa_value,
            translator,
            lookup,
            SiderealNameRowPrefix::new(&top, &[]),
        )?,
        houses_system_info_with_subjects(subject, None, options, 1, translator)?,
        perspective_info(
            first.perspective_type(),
            Some(if diurnality.is_empty() { 4 } else { 3 }),
            MOON_GLYPH_FOOTPRINT,
            translator,
        )?,
        format!(
            "{} - {}",
            translator.translate("composite_chart", "Composite Chart"),
            translator.translate("midpoints", "Midpoints")
        ),
        diurnality,
        String::new(),
    ];
    Ok(SingleInfoRows { top, bottom })
}

/// SingleReturnChart top-left / bottom-left rows.
///
/// Port of `SingleReturnChartRenderer.setup_info_sections` (row text
/// only; the lunar disc renders alongside in the side grids from the
/// same subject phase — on single wheels via `single_side_grids`
/// (Natal/SingleReturnChart; Composite draws none, like the source)
/// and on dual wheels via the `setup_grids` arms). The top block is the
/// return's own identity (`"Info:"`, timezone moment, `"city, nation"`,
/// full-word latitude/longitude rows, `"Type: <ReturnLabel>"`). The
/// bottom block carries the zodiac, the house system, the sect of the
/// return moment (a single-wheel return stands on its own — not the
/// nativity behind it), the perspective fitted at row 4, and the lunar
/// phase closing the block at row 5; a moonless return writes no phase
/// row and the perspective fit follows it down to row 5. Slot 2 is
/// never written, like the source. The return label is the English
/// default of [`return_label_keys`] for `return_type` (`None` reads
/// `"Return"`, exactly like the source `getattr` fall-through); both the
/// label keys and the `info`/`type`/`latitude`/`longitude` captions
/// resolve through `translator`.
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn single_return_info_sections(
    subject: &Subject,
    return_type: Option<ReturnType>,
    options: &InfoOptions,
    translator: &Translator,
) -> std::result::Result<
    SingleInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    single_return_info_sections_with_subjects(subject.into(), return_type, options, translator)
}

/// Borrowed variant of [`single_return_info_sections`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn single_return_info_sections_with_subjects(
    subject: SubjectRef<'_>,
    return_type: Option<ReturnType>,
    options: &InfoOptions,
    translator: &Translator,
) -> std::result::Result<
    SingleInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    single_return_info_sections_with_lookup(subject, return_type, options, translator, None)
}

pub(crate) fn single_return_info_sections_with_lookup(
    subject: SubjectRef<'_>,
    return_type: Option<ReturnType>,
    options: &InfoOptions,
    translator: &Translator,
    lookup: Option<&SiderealNameLookup<'_>>,
) -> std::result::Result<
    SingleInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    let (return_key, return_default) = return_label_keys(return_type);
    let return_label = translator.translate(return_key, return_default);
    let (lat_str, lon_str) = location_coordinates_words(
        coordinate_value(subject.lat())?,
        coordinate_value(subject.lng())?,
        translator,
    )?;
    let top = [
        format!("{}:", translator.translate("info", "Info")),
        format_datetime_with_timezone(iso_text(subject.iso_formatted_local_datetime())?)?,
        format!(
            "{}, {}",
            display_text(subject.city()),
            display_text(subject.nation())
        ),
        format!(
            "{}: {lat_str}",
            translator.translate("latitude", "Latitude")
        ),
        format!(
            "{}: {lon_str}",
            translator.translate("longitude", "Longitude")
        ),
        format!("{}: {return_label}", translator.translate("type", "Type")),
    ];
    let mut bottom = [
        zodiac_info_with_pending_rows(
            subject,
            None,
            options.show_ayanamsa_value,
            translator,
            lookup,
            SiderealNameRowPrefix::new(&top, &[]),
        )?,
        houses_system_info_with_subjects(subject, None, options, 1, translator)?,
        String::new(),
        diurnality_info_with_subjects(subject, options.show_diurnality, translator),
        perspective_info(subject.perspective_type(), Some(4), 0.0, translator)?,
        lunar_phase_info(subject.lunar_phase(), "", Some(5), translator)?,
    ];
    // A moonless return writes no phase row and the perspective closes
    // the block from the wider row 5.
    refit_perspective_to_landing(&mut bottom, subject.perspective_type(), 4, 0.0, translator)?;
    Ok(SingleInfoRows { top, bottom })
}

/// Synastry top-left / bottom-left rows.
///
/// Port of `SynastryChartRenderer.setup_info_sections` (row text only;
/// dual synastries draw no lunar disc). Rows 0–1 are the panel's spare
/// ones and the score takes both. The perspective is fitted on the
/// dropped, disc-less chord ([`MOON_GLYPH_FOOTPRINT`]); when both wheels
/// state no diurnality it closes the block instead. Diurnality names
/// are each wheel's first word, cut by measured width.
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn synastry_info_sections(
    first: &Subject,
    second: &Subject,
    score: Option<&RelationshipScore>,
    options: &InfoOptions,
    translator: &Translator,
) -> std::result::Result<
    DualInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    synastry_info_sections_with_subjects(first.into(), second.into(), score, options, translator)
}

/// Borrowed variant of [`synastry_info_sections`] for actual dated/base subjects.
///
/// Uses the same ordered row policy and original fields. Optional metadata is
/// never replaced by a location or instant. Only selected display operations
/// require a present operand; their existing typed errors propagate.
pub fn synastry_info_sections_with_subjects(
    first: SubjectRef<'_>,
    second: SubjectRef<'_>,
    score: Option<&RelationshipScore>,
    options: &InfoOptions,
    translator: &Translator,
) -> std::result::Result<
    DualInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    synastry_info_sections_with_score_view(
        first,
        second,
        score.map(crate::analysis::relationship::RelationshipScoreView::Typed),
        options,
        translator,
        None,
    )
}

/// Compose the original synastry rows with the actual typed/stored score owner.
/// Subjects, ordering, visibility and measured row errors retain the public
/// typed entry's policy; only supplied integer storage differs.
pub(crate) fn synastry_info_sections_with_score_view(
    first: SubjectRef<'_>,
    second: SubjectRef<'_>,
    score: Option<crate::analysis::relationship::RelationshipScoreView<'_>>,
    options: &InfoOptions,
    translator: &Translator,
    lookup: Option<&SiderealNameLookup<'_>>,
) -> std::result::Result<
    DualInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    let top = [
        format!("{}:", first.name()),
        format!(
            "{}, {}",
            display_text(first.city()),
            display_text(first.nation())
        ),
        format_datetime_with_timezone(iso_text(first.iso_formatted_local_datetime())?)?,
        format!("{}: ", second.name()),
        format!(
            "{}, {}",
            display_text(second.city()),
            display_text(second.nation())
        ),
        format_datetime_with_timezone(iso_text(second.iso_formatted_local_datetime())?)?,
    ];
    let (score_value, score_band) =
        relationship_score_info_view(options.show_relationship_score, score, translator)?;
    let zodiac = zodiac_info_with_pending_rows(
        first,
        Some(second),
        options.show_ayanamsa_value,
        translator,
        lookup,
        SiderealNameRowPrefix::new(&top, &[&score_value, &score_band]),
    )?;
    let mut bottom = [
        score_value,
        score_band,
        zodiac,
        houses_system_info_with_subjects(first, Some(second), options, 3, translator)?,
        perspective_info(
            first.perspective_type(),
            Some(4),
            MOON_GLYPH_FOOTPRINT,
            translator,
        )?,
        dual_diurnality_info_with_instants(
            Some(DiurnalWheel {
                perspective: first.perspective_type(),
                is_diurnal: first.is_diurnal(),
                wheel_name: Cow::Owned(truncate_first_word(first.name(), 50)),
                utc_datetime: first.iso_formatted_utc_datetime(),
            }),
            Some(DiurnalWheel {
                perspective: second.perspective_type(),
                is_diurnal: second.is_diurnal(),
                wheel_name: Cow::Owned(truncate_first_word(second.name(), 50)),
                utc_datetime: second.iso_formatted_utc_datetime(),
            }),
            false,
            5,
            options,
            translator,
        )?,
    ];
    refit_perspective_to_landing(
        &mut bottom,
        first.perspective_type(),
        4,
        MOON_GLYPH_FOOTPRINT,
        translator,
    )?;
    Ok(DualInfoRows { top, bottom })
}

/// Natal single-wheel top-left / bottom-left rows.
///
/// Port of `NatalChartRenderer.setup_info_sections` (row text only; the
/// lunar disc keeps its side-grid rendering, which reads the same
/// subject phase). The top block is the location/identity panel
/// (`"Location:"`, `"city, nation"`, full-word latitude/longitude rows,
/// the timezone moment, the weekday). The bottom block is the technical
/// panel, ordered longest-last because the wheel's chord stops narrowing
/// the rows towards the bottom: on a tropical chart the order is phase,
/// zodiac, diurnality, domification, perspective, while a sidereal chart
/// (whose zodiac row carries the ayanamasa) runs phase, diurnality,
/// domification, perspective, zodiac. Every row is built before
/// placement — a heliocentric chart states no diurnality and a moonless
/// subject no phase, and an empty row must not hold a slot — then the
/// drawn rows pack to the bottom (a missing line is taken off the top,
/// so the last line always closes the block) and each row is cut for
/// the slot it lands on with the [`NATAL_BLOCK_DROP`] fit. The house
/// system is the exception: always present, it is fitted once its
/// landing row is known. All labels resolve through `translator`.
///
/// ```rust
/// use kerykeion_core::rendering::info_rows::{InfoOptions, natal_info_sections};
/// # use kerykeion_core::foundation::models::Subject;
/// # fn wheel() -> Subject { todo!() }
/// // let rows = natal_info_sections(&wheel(), &InfoOptions::default());
/// // assert_eq!(rows.top[0], "Location:");
/// ```
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn natal_info_sections(
    subject: &Subject,
    options: &InfoOptions,
    translator: &Translator,
) -> std::result::Result<
    SingleInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    natal_info_sections_with_subjects(subject.into(), options, translator)
}

/// Borrowed variant of [`natal_info_sections`] for actual dated/base subjects.
///
/// Uses the drawer's zero coordinate defaults for the location rows. The
/// date row requires the original local ISO value and reports an error when
/// it is absent.
pub fn natal_info_sections_with_subjects(
    subject: SubjectRef<'_>,
    options: &InfoOptions,
    translator: &Translator,
) -> std::result::Result<
    SingleInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    natal_info_sections_with_lookup(subject, options, translator, None)
}

pub(crate) fn natal_info_sections_with_lookup(
    subject: SubjectRef<'_>,
    options: &InfoOptions,
    translator: &Translator,
    lookup: Option<&SiderealNameLookup<'_>>,
) -> std::result::Result<
    SingleInfoRows,
    crate::rendering::charts::wheel::aspect_primitives::ArithmeticError,
> {
    let (lat_str, lon_str) = location_coordinates_words(
        subject.lat().unwrap_or(0.0),
        subject.lng().unwrap_or(0.0),
        translator,
    )?;
    let weekday_key = format!("weekdays.{}", display_text(subject.day_of_week()));
    let weekday = translator.translate(&weekday_key, display_text(subject.day_of_week()));
    let top = [
        format!("{}:", translator.translate("location", "Location")),
        format!(
            "{}, {}",
            display_text(subject.city()),
            display_text(subject.nation())
        ),
        format!(
            "{}: {lat_str}",
            translator.translate("latitude", "Latitude")
        ),
        format!(
            "{}: {lon_str}",
            translator.translate("longitude", "Longitude")
        ),
        format_datetime_with_timezone(iso_text(subject.iso_formatted_local_datetime())?)?,
        format!(
            "{}: {weekday}",
            translator.translate("day_of_week", "Day of Week")
        ),
    ];
    let order = if zodiac_row_carries_an_ayanamsa_with_subjects(subject) {
        [
            "phase",
            "diurnality",
            "domification",
            "perspective",
            "zodiac",
        ]
    } else {
        [
            "phase",
            "zodiac",
            "diurnality",
            "domification",
            "perspective",
        ]
    };
    let phase = lunar_phase_info_line_with_subjects(subject, "", translator)?;
    let diurnality = diurnality_info_with_subjects(subject, options.show_diurnality, translator);
    let zodiac = zodiac_info_with_pending_rows(
        subject,
        None,
        options.show_ayanamsa_value,
        translator,
        lookup,
        SiderealNameRowPrefix::new(&top, &[]),
    )?;
    let perspective = perspective_info(subject.perspective_type(), None, 0.0, translator)?;
    let drawn: Vec<&str> = order
        .into_iter()
        .filter(|kind| {
            *kind == "domification"
                || match *kind {
                    "phase" => !phase.is_empty(),
                    "diurnality" => !diurnality.is_empty(),
                    "zodiac" => !zodiac.is_empty(),
                    "perspective" => !perspective.is_empty(),
                    _ => false,
                }
        })
        .collect();
    let mut bottom = [
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
    ];
    for (index, kind) in drawn
        .iter()
        .enumerate()
        .map(|(i, kind)| (i + INFO_ROW_COUNT - drawn.len(), kind))
    {
        let row = if *kind == "domification" {
            domification_info_with_subjects(subject, None, options, index as u8, translator)?
        } else {
            match *kind {
                "phase" => phase.clone(),
                "diurnality" => diurnality.clone(),
                "zodiac" => zodiac.clone(),
                _ => perspective.clone(),
            }
        };
        bottom[index] = truncate_to_width(
            &row,
            info_row_clear_width(index as u8, NATAL_BLOCK_DROP)?,
            INFO_ELLIPSIS,
            INFO_TEXT_FONT_SIZE,
        );
    }
    Ok(SingleInfoRows { top, bottom })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_transit_display_and_return_iso_order_follow_selected_fields() {
        let original: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-aspects/first_subject.json"
        )))
        .unwrap();
        let mut first = original.clone().into_base();
        let mut second = original.into_base();
        first.lat = None;
        first.lng = None;
        second.lat = None;
        second.lng = None;
        second.iso_formatted_local_datetime = None;
        let before = serde_json::to_value((&first, &second)).unwrap();
        let translator = Translator::default();
        let options = InfoOptions::default();
        let rows = transit_info_sections_with_subjects(
            (&first).into(),
            (&second).into(),
            &options,
            &translator,
        )
        .unwrap();
        assert_eq!(rows.top[2], "  ·  ");
        assert_eq!(rows.top[3], "Transit: ");
        assert_eq!(rows.top[5], "  ·  ");
        assert_eq!(serde_json::to_value((&first, &second)).unwrap(), before);
        // First ISO is still unconditional on the Transit source route.
        first.iso_formatted_local_datetime = None;
        let error = transit_info_sections_with_subjects(
            (&first).into(),
            (&second).into(),
            &options,
            &translator,
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("'NoneType' object has no attribute 'startswith'")
        );
        // Return's ISO read precedes Natal's parse, after both coordinate pairs.
        first.lat = Some(0.0);
        first.lng = Some(0.0);
        second.lat = Some(0.0);
        second.lng = Some(0.0);
        first.iso_formatted_local_datetime = Some("invalid ISO text".into());
        let error = dual_return_info_sections_with_subjects(
            (&first).into(),
            (&second).into(),
            Some(ReturnType::Solar),
            &options,
            &translator,
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("'NoneType' object has no attribute 'startswith'")
        );
    }

    #[test]
    fn checked_coordinate_keeps_source_arbitrary_integer_seconds() {
        assert_eq!(
            convert_coordinate_to_string(1e25, "N", "S").unwrap(),
            "10000000000000001049135240°32'0\" N"
        );
        assert!(matches!(
            convert_coordinate_to_string(1e308, "N", "S"),
            Err(AspectListError::Overflow(
                "cannot convert float infinity to integer"
            ))
        ));
        assert!(matches!(
            convert_coordinate_to_string(f64::NAN, "N", "S"),
            Err(AspectListError::Value(
                "cannot convert float NaN to integer"
            ))
        ));
        assert_eq!(
            format_datetime_with_timezone("20230615").unwrap(),
            "2023-06-15 00:00 [+00:00]"
        );
        assert!(format_datetime_with_timezone("2023-02-30").is_err());
        assert_eq!(
            format_datetime_with_timezone("0000-raw-fieldTabc+raw").unwrap(),
            "0000-raw-field abc [+raw]"
        );
    }

    /// Report failures from the display parser without wrapping them as
    /// subject creation errors. The extended-year path splits its fields directly.
    #[test]
    fn datetime_labels_preserve_value_errors_for_malformed_fields() {
        for (input, message, has_cause) in [
            ("invalid", "Invalid isoformat string: 'invalid'", true),
            ("2023-02-30", "day is out of range for month", true),
            ("2023-01-01T24:00", "hour must be in 0..23", true),
            (
                "-bad",
                "not enough values to unpack (expected 2, got 1)",
                false,
            ),
            (
                "0000-03-22",
                "not enough values to unpack (expected 2, got 1)",
                false,
            ),
        ] {
            let Err(AspectListError::Application(error)) = format_datetime_with_timezone(input)
            else {
                panic!("expected a checked date error for {input}");
            };
            assert_eq!(
                error.kind(),
                crate::foundation::error::ErrorKind::InvalidValue
            );
            assert_eq!(error.to_string(), message);
            assert_eq!(std::error::Error::source(&error).is_some(), has_cause);
        }
    }

    #[test]
    fn location_string_keeps_ends_and_double_space() {
        assert_eq!(format_location_string("Rome", LOCATION_MAX_LENGTH), "Rome");
        // No stripping upstream: "Rome," + " Italy" keeps both spaces.
        assert_eq!(
            format_location_string(
                "Rome, Metropolitan City of Rome, Italy",
                LOCATION_MAX_LENGTH
            ),
            "Rome,  Italy"
        );
        assert_eq!(
            format_location_string("A, B, C, D, E, F, G, H, I, J, K, L, M", LOCATION_MAX_LENGTH),
            "A,  M"
        );
        assert_eq!(
            format_location_string(
                "Supercalifragilistichespiralidoso plain name without commas at all here",
                LOCATION_MAX_LENGTH
            ),
            "Supercalifragilistichespiralidoso p..."
        );
    }

    #[test]
    fn datetime_formats_match_reference_probes() {
        assert_eq!(
            format_datetime_with_timezone("2000-01-01T12:00:00+01:00").unwrap(),
            "2000-01-01 12:00 [+01:00]"
        );
        // The reference delegates the CE year to strftime: glibc emits
        // "500" where macOS emits "0500". Keep the rest of the label exact.
        let early_year = crate::platform::strftime(
            crate::platform::CivilFields {
                year: 500,
                month: 3,
                day: 21,
                hour: 12,
                minute: 0,
                second: 0,
                weekday: 0,
                ordinal: 79,
            },
            "%Y",
        )
        .unwrap();
        assert_eq!(
            format_datetime_with_timezone("0500-03-21T12:00:00+01:00").unwrap(),
            format!("{early_year}-03-21 12:00 [+01:00]")
        );
        // Sub-minute LMT offsets round to the minute, bankers.
        assert_eq!(
            format_datetime_with_timezone("2000-01-01T12:00:00+00:39:58").unwrap(),
            "2000-01-01 12:00 [+00:40]"
        );
        assert_eq!(
            format_datetime_with_timezone("2000-01-01T12:00:00").unwrap(),
            "2000-01-01 12:00 [+00:00]"
        );
        assert_eq!(
            format_datetime_with_timezone("-0500-03-21T12:00:00+01:35").unwrap(),
            "-0500-03-21 12:00 [+01:35]"
        );
        assert_eq!(
            format_datetime_with_timezone("0000-06-15T08:00:00-05:00").unwrap(),
            "0000-06-15 08:00 [-05:00]"
        );
    }

    #[test]
    fn coordinate_strings_match_reference_probes() {
        assert_eq!(
            convert_latitude_coordinate_to_string(41.9).unwrap(),
            "41°54'0\" N"
        );
        assert_eq!(
            convert_latitude_coordinate_to_string(-33.8688).unwrap(),
            "33°52'8\" S"
        );
        assert_eq!(
            convert_latitude_coordinate_to_string(0.0).unwrap(),
            "0°0'0\" N"
        );
        // Negative zero is not negative: the positive label wins, like `coord < 0.0`.
        assert_eq!(
            convert_latitude_coordinate_to_string(-0.0).unwrap(),
            "0°0'0\" N"
        );
        assert_eq!(
            convert_longitude_coordinate_to_string(-179.9999999).unwrap(),
            "180°0'0\" W"
        );
        assert_eq!(
            convert_latitude_coordinate_to_string(0.0002777777777777778).unwrap(),
            "0°0'1\" N"
        );
        // Exact binary half-second ties (literals round-trip `coord * 3600`
        // bit-exact, probed live at the pin): bankers, like `round()`.
        assert_eq!(
            convert_coordinate_to_string(0.0001388888888888889, "N", "S").unwrap(),
            "0°0'0\" N"
        );
        assert_eq!(
            convert_coordinate_to_string(0.0004166666666666667, "N", "S").unwrap(),
            "0°0'2\" N"
        );
        assert_eq!(
            convert_coordinate_to_string(0.0006944444444444445, "N", "S").unwrap(),
            "0°0'2\" N"
        );
        assert_eq!(
            convert_coordinate_to_string(0.0009722222222222222, "N", "S").unwrap(),
            "0°0'4\" N"
        );
    }

    #[test]
    fn visible_text_ignores_format_and_combining_chars() {
        assert!(has_visible_text("Natal"));
        assert!(has_visible_text("été"));
        assert!(!has_visible_text("   "));
        assert!(!has_visible_text(""));
        assert!(!has_visible_text("\u{ad}"));
        assert!(!has_visible_text("\u{2060}"));
        // Lone combining mark: no ink on its own.
        assert!(!has_visible_text("\u{301}"));
    }

    #[test]
    fn truncation_matches_reference_probes() {
        assert_eq!(
            truncate_to_width(
                "Christopher Robin",
                100.0,
                INFO_ELLIPSIS,
                INFO_TEXT_FONT_SIZE
            ),
            "Christopher Robin"
        );
        assert_eq!(
            truncate_to_width("Natal Nocturnal", 50.0, INFO_ELLIPSIS, INFO_TEXT_FONT_SIZE),
            "Natal N…"
        );
        assert_eq!(
            truncate_to_width("", 0.0, INFO_ELLIPSIS, INFO_TEXT_FONT_SIZE),
            ""
        );
        // At least one char plus the ellipsis, even over budget.
        assert_eq!(
            truncate_to_width("AB", 0.0, INFO_ELLIPSIS, INFO_TEXT_FONT_SIZE),
            "A…"
        );
    }

    #[test]
    fn missing_selected_metadata_keeps_type_and_attribute_error_roles() {
        assert!(matches!(
            location_text(None),
            Err(AspectListError::Application(
                crate::KerykeionError::InvalidType(_)
            ))
        ));
        assert!(matches!(
            coordinate_value(None),
            Err(AspectListError::Application(
                crate::KerykeionError::InvalidType(_)
            ))
        ));
        assert!(matches!(
            iso_text(None),
            Err(AspectListError::Application(
                crate::KerykeionError::MissingField {
                    name: "startswith",
                    ..
                }
            ))
        ));
    }

    #[test]
    fn missing_utc_metadata_cannot_identify_a_symbolic_direction() {
        let translator = Translator::default();
        let options = InfoOptions::default();
        let render = |first, second| {
            let wheel = |name, instant| DiurnalWheel {
                perspective: Perspective::ApparentGeocentric,
                is_diurnal: Some(true),
                wheel_name: Cow::Borrowed(name),
                utc_datetime: instant,
            };
            dual_diurnality_info_with_instants(
                Some(wheel("First", first)),
                Some(wheel("Second", second)),
                true,
                4,
                &options,
                &translator,
            )
            .unwrap()
        };
        for instants in [(None, None), (None, Some("owned")), (Some("owned"), None)] {
            assert!(!render(instants.0, instants.1).is_empty());
        }
        assert!(render(Some("owned"), Some("owned")).is_empty());
        assert!(!render(Some("first"), Some("second")).is_empty());
    }

    #[test]
    fn diurnality_gates_match_source() {
        use crate::foundation::systems::Perspective;
        let translator = Translator::default();
        assert!(!subject_states_a_diurnality(
            Perspective::Heliocentric,
            Some(true)
        ));
        assert!(!subject_states_a_diurnality(
            Perspective::ApparentGeocentric,
            None
        ));
        assert_eq!(
            diurnality_value(
                true,
                Perspective::ApparentGeocentric,
                Some(false),
                &translator
            ),
            "Nocturnal"
        );
        assert_eq!(
            diurnality_value(
                false,
                Perspective::ApparentGeocentric,
                Some(true),
                &translator
            ),
            ""
        );
        assert_eq!(
            diurnality_value(true, Perspective::Topocentric, Some(true), &translator),
            "Diurnal"
        );
    }

    #[test]
    fn translated_labels_resolve_through_the_pack() {
        use crate::configuration::translations::ChartLanguage;
        use crate::foundation::systems::Perspective;
        let italian = Translator::new(ChartLanguage::It);
        // Value and label keys both translate (source `_translate` on
        // both halves of the `Perspective: <type>` row).
        assert_eq!(
            perspective_string(Perspective::ApparentGeocentric, &italian),
            "Prospettiva: Geocentrico Apparente"
        );
        assert_eq!(
            diurnality_value(true, Perspective::ApparentGeocentric, Some(true), &italian),
            "Diurno"
        );
        // Compass words translate on both the letter and the word arms.
        assert_eq!(
            location_coordinates(41.9, 12.5, &italian).unwrap(),
            ("41°54'0\" N".to_owned(), "12°30'0\" E".to_owned())
        );
        assert!(
            location_coordinates_words(41.9, 12.5, &italian)
                .unwrap()
                .0
                .ends_with("Nord")
        );
    }
}
