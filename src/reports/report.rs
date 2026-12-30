//! Human-readable ASCII text reports for subjects, charts and techniques.
//!
//! [`ReportGenerator`] borrows already-computed models and renders ordered
//! sections or a complete report without astronomical calculations. Tables use
//! the `simple_ascii_tables` presentation conventions: outer and inner column
//! borders, a heading separator after the first row, one space of padding per
//! side, left justification, and a title embedded in the top border. A title
//! wider than its table is silently omitted. Terminal-width wrapping,
//! justification overrides and per-row separators are not supported.
//!
//! Covered inputs are also listed in the upstream report guide
//! (<https://www.kerykeion.net/python-library/docs/v6/report>).
//!
//! # Model coverage
//!
//! Every model the source generator accepts is accepted here: natal-style
//! [`Subject`] charts, midpoint/Davison
//! [`CompositeSubject`] charts,
//! [`ReturnSubject`] charts, single- and
//! dual-subject [`chart data`](crate::subjects::chart_data), moon-phase overviews,
//! profections, firdaria, horary indicators, mutual receptions, dominants
//! and zodiacal releasing. The source raises `TypeError` for anything else;
//! the Rust [`ReportModel`] enum is exhaustive by construction, so there is
//! no runtime rejection to mirror.
//!
//! # Rendering contract
//!
//! - Numbers render exactly like the source's f-string/`str()` calls:
//!   [`python_float`] reproduces `str(float)` (integral magnitudes keep
//!   their `.0`), degree fields use
//!   [`crate::foundation::utilities::format_degrees_below_bound`]
//!   / [`crate::foundation::utilities::format_absolute_degrees`]
//!   with two decimals so values never round across their cusp, and
//!   durations use [`crate::foundation::calendar_utilities::duration_hhmm`].
//! - User-controlled strings (names, cities, owners) pass through
//!   [`sanitize`] (terminal-control stripping) exactly where the
//!   source sanitizes them; fixed table vocabulary is never sanitized.
//! - Column widths count East-Asian wide characters (emoji) as two columns,
//!   like the source width helper; sign emoji drop their variation selector
//!   first ([`sign_emoji`]).
//!
//! All three canonical subject classes borrow their own stored fixed-star and
//! midpoint channels. Composite parents remain provenance, not replacement rows.
//!
//! # Known gaps
//!
//! - Fixed-star constellation labels use caller-supplied catalog metadata via
//!   [`ReportGenerator::with_catalog_metadata`]. The legacy constructor has no
//!   configured metadata service and omits that column; no catalog is vendored
//!   or inferred from the subject's already-computed positions.
//!
//! Signed prefix slicing is available through [`PresentationLimit`]; the
//! existing usize constructor keeps its original signature.

/// Shared source-compatible presentation limits.
pub mod presentation;

use presentation::PresentationLimit;

mod native_generation;
/// Report kinds and signed presentation limits are shared with native callers.
pub mod orchestration;
use orchestration::Kind as ReportKind;

mod charts;
/// Typed consumed standalone report data.
pub mod data;
mod model;
mod points;
/// Subject section names used by native report consumers.
pub mod subject_sections;
/// Concrete ASCII table layout and checked failures.
pub mod table;
mod techniques;
mod value;

use crate::analysis::aspects::{ActiveAspectConfig, Aspect, AspectMovement};
use crate::analysis::dominants::Dominants;
use crate::analysis::horary::{HoraryConsiderationKey, HoraryIndicators};
use crate::analysis::house_comparison::HouseComparison;
use crate::analysis::receptions::MutualReceptions;
use crate::foundation::models::{ChartPoint, LunarPhase, PolarHouseFallback, Subject};
use crate::foundation::systems::Perspective;
use crate::foundation::utilities::{available_points, houses_list, strip_illegal_control_chars};
use crate::sky::fixed_stars::{FixedStarMetadata, find_star};
use crate::sky::moon_phase::MoonPhaseOverview;
use crate::subjects::chart_data::{
    AnySubject, ChartSubjectRef, DualChartData, ElementDistribution, QualityDistribution,
    SingleChartData,
};
use crate::subjects::composite::CompositeSubject;
use crate::techniques::firdaria::Firdaria;
use crate::techniques::profections::Profections;
use crate::techniques::returns::{ReturnSubject, ReturnType};
use crate::techniques::zodiacal_releasing::ZodiacalReleasing;

// ---------------------------------------------------------------------------
// Symbol tables (source module constants)
// ---------------------------------------------------------------------------

/// Glyph per longitudinal aspect name, keyed like the source `AspectName`
/// literals (`"conjunction"`, ...). Unknown names render with no glyph.
///
/// Port of `ASPECT_SYMBOLS`: the `parallel` / `contra-parallel` rows are
/// declination aspects sharing the same table.
pub fn aspect_symbol(aspect_name: &str) -> &'static str {
    match aspect_name.to_ascii_lowercase().as_str() {
        "conjunction" => "☌",
        "opposition" => "☍",
        "trine" => "△",
        "square" => "□",
        "sextile" => "⚹",
        "quincunx" => "⚻",
        "semi-sextile" => "⚺",
        "semi-square" => "∠",
        "sesquiquadrate" => "⚼",
        "quintile" => "Q",
        "biquintile" => "bQ",
        "parallel" => "∥",
        "contra-parallel" => "⋕",
        _ => "",
    }
}

/// Arrow per aspect-movement literal.
///
/// Port of `MOVEMENT_SYMBOLS` (`"Applying"` → `"→"`, `"Separating"` →
/// `"←"`, `"Static"` → `"="`).
pub fn movement_symbol(movement: AspectMovement) -> &'static str {
    match movement {
        AspectMovement::Applying => "→",
        AspectMovement::Separating => "←",
        AspectMovement::Static => "=",
    }
}

/// Reader-facing label per horary consideration key.
///
/// Port of `HORARY_CONSIDERATION_LABELS`: the model keys are stable facts,
/// these labels restate them without adding doctrinal reading.
pub fn horary_consideration_label(key: HoraryConsiderationKey) -> &'static str {
    match key {
        HoraryConsiderationKey::AscEarlyDegree => "Ascendant below 3°",
        HoraryConsiderationKey::AscLateDegree => "Ascendant at or past 27°",
        HoraryConsiderationKey::AscJudgeable => "Ascendant in the judgeable degrees",
        HoraryConsiderationKey::MoonVoid => "Moon void of course",
        HoraryConsiderationKey::MoonNotVoid => "Moon not void of course",
        HoraryConsiderationKey::SaturnInFirst => "Saturn in the 1st house",
        HoraryConsiderationKey::SaturnInSeventh => "Saturn in the 7th house",
    }
}

// ---------------------------------------------------------------------------
// Small rendering helpers (source private functions)
// ---------------------------------------------------------------------------

/// Replace underscores with spaces for display.
///
/// Port of `_humanize`.
pub fn humanize(name: &str) -> String {
    name.replace('_', " ")
}

/// Capitalize like Python `str.capitalize()`: first character upper, the
/// rest lower. Used for status words (`"favorable"` → `"Favorable"`).
fn capitalize(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
    }
}

/// Sanitize an untrusted subject-provided string for terminal-safe output.
///
/// Port of `_san`: strips XML-1.0-illegal / terminal-control characters so
/// a birth `name`/`city`/`nation` cannot rewrite the window title, clear
/// the screen, or drive OSC-52 clipboard writes. Ordinary printable content
/// renders identically.
pub fn sanitize(value: &str) -> String {
    strip_illegal_control_chars(value)
}

/// Zodiac sign emoji without the trailing VS16 variation selector.
///
/// Port of `_sign_emoji`: the ASCII-table width helper counts U+FE0F as one
/// column while a conformant terminal renders it as zero-width; dropping it
/// keeps the column separators aligned.
pub fn sign_emoji(emoji: &str) -> String {
    emoji.replace('️', "")
}

/// Render a float the way a source `str(float)` interpolation does.
///
/// Integral finite magnitudes below 1e15 keep their `.0` (`8.0`, never
/// `8`), `NaN` prints `nan`, everything else uses Rust display (whose
/// shortest-round-trip output coincides with Python `str` for these
/// ranges, including `inf`).
pub fn python_float(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.1}")
    } else if value.is_nan() {
        "nan".to_owned()
    } else {
        format!("{value}")
    }
}

/// Whether `is_diurnal` describes the chart drawn for this subject.
///
/// Port of `subject_states_a_diurnality`: the value means something only
/// when the chart is cast from the Earth (otherwise the drawn Sun is not
/// the one measured, or there is no Sun at all) and the engine actually
/// produced one (a midpoint composite represents no single sky and leaves
/// it `None`).
fn states_diurnality(perspective: Perspective, is_diurnal: Option<bool>) -> bool {
    matches!(
        perspective,
        Perspective::ApparentGeocentric | Perspective::TrueGeocentric | Perspective::Topocentric
    ) && is_diurnal.is_some()
}

// ---------------------------------------------------------------------------
// ASCII table engine (source `simple_ascii_tables.AsciiTable` defaults)
// ---------------------------------------------------------------------------

/// Visible column width of a cell: East-Asian wide/fullwidth characters
/// count two, everything else one.
///
/// Port of `visible_width` (ANSI-escape stripping excluded: report cells
/// never contain escapes; control characters are stripped by [`sanitize`]
/// before they reach the table).
fn visible_width(cell: &str) -> usize {
    // No ASCII character, control characters included, is two columns wide.
    if cell.is_ascii() {
        return cell.len();
    }
    cell.chars()
        .map(|c| {
            if unicode_width::UnicodeWidthChar::width(c) == Some(2) {
                2
            } else {
                1
            }
        })
        .sum()
}

/// Column width from a supplied Unicode East Asian Width declaration.
/// Wide/fullwidth classes occupy two columns; other classes occupy one.
/// The declaration version belongs to the caller's Unicode metadata service.
pub fn unicode_column_width(category: &str) -> usize {
    if matches!(category, "F" | "W") { 2 } else { 1 }
}

/// Remove only source ANSI color sequences for measuring visible cell width.
/// Output text is retained verbatim; unmatched escapes remain visible cells.
pub(crate) fn without_color(text: &str) -> String {
    without_color_points(&text.chars().map(u32::from).collect::<Vec<_>>())
        .into_iter()
        .map(|c| {
            char::from_u32(c).expect("color stripping retains only scalars from the input string")
        })
        .collect()
}

/// Remove source ANSI color spans from a lossless Unicode scalar/code-unit view.
/// Surrogates and unmatched escapes are retained; this changes measurement only.
pub fn without_color_points(points: &[u32]) -> Vec<u32> {
    without_color_points_by(points, |point| (48..=57).contains(&point))
}

/// Remove color spans using a caller Unicode decimal-character declaration.
/// The classification version is supplied metadata; span policy stays shared.
pub fn without_color_points_by(points: &[u32], is_decimal: impl Fn(u32) -> bool) -> Vec<u32> {
    let mut result = Vec::new();
    let mut at = 0;
    while at < points.len() {
        if points[at] == 27 && points.get(at + 1) == Some(&91) {
            let mut end = at + 2;
            while points.get(end).is_some_and(|c| is_decimal(*c) || *c == 59) {
                end += 1;
            }
            if end > at + 2 && points.get(end) == Some(&109) {
                at = end + 1;
                continue;
            }
        }
        result.push(points[at]);
        at += 1;
    }
    result
}

/// Draw a bordered ASCII table over string rows with an optional title.
///
/// Port of `AsciiTable(table_data, title=...).table` under the defaults the
/// report relies on: outer border, inner column borders, one heading
/// separator after the first row, `padding_left = padding_right = 1`, left
/// justification, no per-row separators. Multi-line cells are split and the
/// row grows vertically, mirroring `align_and_pad_cell`/`build_row`; the
/// report never produces any, but names flowing through [`sanitize`] keep
/// their newlines so the shape stays total.
///
/// # Errors
///
/// Returns TableError for inconsistent multiline rows, preserving the source
/// row diagnostic without panicking or truncating cell contents.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::reports::report::ascii_table;
/// let rows = vec![vec!["Field".to_owned(), "Value".to_owned()],
///                 vec!["Name".to_owned(), "Marco".to_owned()]];
/// let table = ascii_table(&rows, Some("Birth Data")).unwrap();
/// assert!(table.contains("Marco"));
/// assert!(table.starts_with("+Birth Data"));
/// ```
pub fn ascii_table(rows: &[Vec<String>], title: Option<&str>) -> Result<String, table::TableError> {
    ascii_table_by(rows, title, visible_width)
}

/// Render a table using a caller-supplied Unicode column-width service.
///
/// Reuses the table policy over owned string cells, with no model reads or
/// callbacks beyond column width. Missing titles become empty text.
///
/// # Errors
///
/// Returns TableError for inconsistent multiline rows instead of truncating cells.
pub fn ascii_table_by(
    rows: &[Vec<String>],
    title: Option<&str>,
    visible_width: impl Fn(&str) -> usize,
) -> Result<String, table::TableError> {
    table::render(&table::Strings(visible_width), rows, title.unwrap_or(""))
}

// ---------------------------------------------------------------------------
// Report model dispatch
// ---------------------------------------------------------------------------

/// Any model [`ReportGenerator`] renders.
///
/// Mirrors the source constructor's accepted union (`ChartDataModel`,
/// `AstrologicalSubjectModel`, `MoonPhaseOverviewModel`, `ProfectionsModel`,
/// `FirdariaModel`, `HoraryIndicatorsModel`, `MutualReceptionsModel`,
/// `DominantsModel`, `ZodiacalReleasingModel` — with composite and return
/// subjects accepted wherever a natal subject is). The enum is exhaustive by
/// construction, so the source `TypeError` for unsupported models has no
/// Rust analogue.
#[derive(Debug, Clone, Copy)]
pub enum ReportModel<'a> {
    /// Already converted standalone technique fields.
    Technique(&'a data::Technique),
    /// A natal-style subject.
    Subject(&'a Subject),
    /// A midpoint or Davison composite subject.
    Composite(&'a CompositeSubject),
    /// A return subject (cast at the return instant).
    Return(&'a ReturnSubject),
    /// A single-subject chart analysis.
    SingleChart(&'a SingleChartData),
    /// A two-subject chart analysis.
    DualChart(&'a DualChartData),
    /// A single chart borrowing its actual dated, composite or return class.
    CanonicalSingleChart(&'a SingleChartData<AnySubject>),
    /// A dual chart borrowing its distinct admitted canonical subject classes.
    CanonicalDualChart(&'a DualChartData<AnySubject, AnySubject>),
    /// An admitted stored chart retaining exact supplied integer percentages.
    /// All other operands use the same canonical subject and scalar readers.
    StoredChart(&'a crate::subjects::chart_data::StoredChartDocument),
    /// A moon-phase overview.
    MoonPhaseOverview(&'a MoonPhaseOverview),
    /// Admitted supplied Moon fields retaining exact integer metadata.
    StoredMoonOverview(&'a crate::sky::moon_phase::StoredMoonOverviewDocument),
    /// Annual profections.
    Profections(&'a Profections),
    /// Admitted stored profections retaining exact age and house metadata.
    StoredProfections(&'a crate::techniques::profections::StoredProfectionsDocument),
    /// Persian time-lord periods.
    Firdaria(&'a Firdaria),
    /// Admitted stored firdaria with exact supplied integer metadata.
    StoredFirdaria(&'a crate::techniques::firdaria::StoredFirdariaDocument),
    /// Horary significators and considerations.
    Horary(&'a HoraryIndicators),
    /// Admitted stored horary fields retaining exact house-number metadata.
    StoredHorary(&'a crate::analysis::horary::StoredHoraryDocument),
    /// Mutual receptions.
    Receptions(&'a MutualReceptions),
    /// Chart dominants.
    Dominants(&'a Dominants),
    /// Admitted stored dominant categories retaining exact supplied ranks.
    StoredDominants(&'a crate::analysis::dominants::StoredDominantsDocument),
    /// Zodiacal releasing periods.
    ZodiacalReleasing(&'a ZodiacalReleasing),
    /// Admitted stored releasing fields retaining exact recursive level metadata.
    StoredZodiacalReleasing(
        &'a crate::techniques::zodiacal_releasing::StoredZodiacalReleasingDocument,
    ),
}

/// One of the three subject shapes, behind the source `SubjectLike` alias.
///
/// Composite and return models extend the same base model upstream, so every
/// report helper is written against this view. Composite and return metadata
/// borrow their actual optional base fields; absent values remain `None` and
/// neither class gains the dated-only civil fields.
#[derive(Debug, Clone, Copy)]
enum SubjectView<'a> {
    Natal(&'a Subject),
    Composite(&'a CompositeSubject),
    Return(&'a ReturnSubject),
}

impl<'a> From<ChartSubjectRef<'a>> for SubjectView<'a> {
    /// Preserve the class of the actual canonical owner in report row guards.
    fn from(value: ChartSubjectRef<'a>) -> Self {
        match value {
            ChartSubjectRef::Dated(v) => Self::Natal(v),
            ChartSubjectRef::Composite(v) => Self::Composite(v),
            ChartSubjectRef::Return(v) => Self::Return(v),
        }
    }
}

impl<'a> SubjectView<'a> {
    fn name(self) -> &'a str {
        match self {
            SubjectView::Natal(subject) => &subject.name,
            SubjectView::Composite(composite) => &composite.name,
            SubjectView::Return(return_subject) => &return_subject.subject.name,
        }
    }

    fn perspective(self) -> Perspective {
        match self {
            SubjectView::Natal(subject) => subject.perspective_type,
            SubjectView::Composite(composite) => composite.perspective_type,
            SubjectView::Return(return_subject) => return_subject.subject.perspective_type,
        }
    }

    fn is_diurnal(self) -> Option<bool> {
        match self {
            SubjectView::Natal(subject) => subject.is_diurnal,
            SubjectView::Composite(composite) => composite.is_diurnal,
            SubjectView::Return(return_subject) => return_subject.subject.is_diurnal,
        }
    }

    fn city(self) -> Option<&'a str> {
        match self {
            SubjectView::Natal(subject) => Some(subject.city.as_str()),
            SubjectView::Composite(v) => v.subject.city.as_deref(),
            SubjectView::Return(return_subject) => return_subject.subject.city.as_deref(),
        }
    }

    fn nation(self) -> Option<&'a str> {
        match self {
            SubjectView::Natal(subject) => Some(subject.nation.as_str()),
            SubjectView::Composite(v) => v.subject.nation.as_deref(),
            SubjectView::Return(return_subject) => return_subject.subject.nation.as_deref(),
        }
    }

    fn lat(self) -> Option<f64> {
        match self {
            SubjectView::Natal(subject) => Some(subject.lat),
            SubjectView::Composite(v) => v.subject.lat,
            SubjectView::Return(return_subject) => return_subject.subject.lat,
        }
    }

    fn lng(self) -> Option<f64> {
        match self {
            SubjectView::Natal(subject) => Some(subject.lng),
            SubjectView::Composite(v) => v.subject.lng,
            SubjectView::Return(return_subject) => return_subject.subject.lng,
        }
    }

    fn tz_str(self) -> Option<&'a str> {
        match self {
            SubjectView::Natal(subject) => Some(subject.tz_str.as_str()),
            SubjectView::Composite(v) => v.subject.tz_str.as_deref(),
            SubjectView::Return(return_subject) => return_subject.subject.tz_str.as_deref(),
        }
    }

    fn day_of_week(self) -> Option<&'a str> {
        match self {
            SubjectView::Natal(subject) => Some(subject.day_of_week.as_str()),
            SubjectView::Composite(v) => v.subject.day_of_week.as_deref(),
            SubjectView::Return(return_subject) => return_subject.subject.day_of_week.as_deref(),
        }
    }

    fn iso_local(self) -> Option<&'a str> {
        match self {
            SubjectView::Natal(subject) => Some(subject.iso_formatted_local_datetime.as_str()),
            SubjectView::Composite(v) => v.subject.iso_formatted_local_datetime.as_deref(),
            SubjectView::Return(return_subject) => return_subject
                .subject
                .iso_formatted_local_datetime
                .as_deref(),
        }
    }

    fn julian_day(self) -> Option<f64> {
        match self {
            SubjectView::Natal(subject) => Some(subject.julian_day),
            SubjectView::Composite(v) => v.subject.julian_day,
            SubjectView::Return(return_subject) => return_subject.subject.julian_day,
        }
    }

    fn return_type(self) -> Option<ReturnType> {
        match self {
            SubjectView::Return(return_subject) => Some(return_subject.return_type),
            SubjectView::Natal(_) | SubjectView::Composite(_) => None,
        }
    }

    fn zodiac_type(self) -> String {
        match self {
            SubjectView::Natal(subject) => subject.zodiac_type.to_string(),
            SubjectView::Composite(composite) => composite.zodiac_type.to_string(),
            SubjectView::Return(return_subject) => return_subject.subject.zodiac_type.to_string(),
        }
    }

    fn sidereal_mode(self) -> Option<String> {
        match self {
            SubjectView::Natal(subject) => subject.sidereal_mode.map(|mode| mode.to_string()),
            SubjectView::Composite(composite) => {
                composite.sidereal_mode.map(|mode| mode.to_string())
            }
            SubjectView::Return(return_subject) => return_subject
                .subject
                .sidereal_mode
                .map(|mode| mode.to_string()),
        }
    }

    fn houses_system_name(self) -> &'a str {
        match self {
            SubjectView::Natal(subject) => &subject.houses_system_name,
            SubjectView::Composite(composite) => &composite.houses_system_name,
            SubjectView::Return(return_subject) => &return_subject.subject.houses_system_name,
        }
    }

    fn houses_system_code(self) -> char {
        match self {
            SubjectView::Natal(subject) => subject.houses_system_identifier.code(),
            SubjectView::Composite(composite) => composite.houses_system_identifier.code(),
            SubjectView::Return(return_subject) => {
                return_subject.subject.houses_system_identifier.code()
            }
        }
    }

    fn polar_fallbacks(self) -> &'a [PolarHouseFallback] {
        match self {
            SubjectView::Natal(subject) => &subject.polar_house_fallbacks,
            SubjectView::Composite(composite) => &composite.polar_house_fallbacks,
            SubjectView::Return(return_subject) => &return_subject.subject.polar_house_fallbacks,
        }
    }

    /// The record describing this chart's own houses, if one exists.
    ///
    /// Port of `_main_house_fallback`: charts can carry an ancillary
    /// Gauquelin-sector record alongside the houses, so the match runs on
    /// the requested identifier rather than taking the first record.
    fn main_house_fallback(self) -> Option<&'a PolarHouseFallback> {
        crate::foundation::models::house_defaults::first_matching(
            self.polar_fallbacks()
                .iter()
                .map(Ok::<_, std::convert::Infallible>),
            |fallback| {
                Ok(fallback.requested_house_system_identifier
                    == self.houses_system_code().to_string())
            },
        )
        .expect("native record access is infallible")
    }

    /// Name of the system the cusps were really computed with.
    ///
    /// Port of `effective_houses_system_name`.
    fn effective_houses_system_name(self) -> String {
        let selected = self
            .main_house_fallback()
            .and_then(|fallback| fallback.used_house_system_name.as_deref());
        crate::foundation::models::house_defaults::effective_text(selected)
            .unwrap_or_else(|| self.houses_system_name())
            .to_owned()
    }

    fn coincident_house_cusps(self) -> &'a [Vec<u8>] {
        match self {
            SubjectView::Natal(subject) => &subject.coincident_house_cusps,
            SubjectView::Composite(composite) => &composite.coincident_house_cusps,
            SubjectView::Return(return_subject) => &return_subject.subject.coincident_house_cusps,
        }
    }

    fn active_points_count(self) -> usize {
        match self {
            SubjectView::Natal(subject) => subject.active_points.len(),
            SubjectView::Composite(composite) => composite.active_points.len(),
            SubjectView::Return(return_subject) => return_subject.subject.active_points.len(),
        }
    }

    /// Calculated points in `active_points` order.
    ///
    /// Port of `_collect_celestial_points` minus the report-level grouping:
    /// natal subjects read through
    /// [`available_points`] (active but
    /// absent entries are skipped, like the source's dict misses),
    /// composites and returns resolve each active name against their own
    /// point table.
    fn collect_points(self) -> Vec<&'a ChartPoint> {
        match self {
            SubjectView::Natal(subject) => available_points(subject),
            SubjectView::Composite(composite) => composite
                .active_points
                .iter()
                .filter_map(|point| composite.point(*point))
                .collect(),
            SubjectView::Return(return_subject) => return_subject
                .subject
                .active_points
                .iter()
                .filter_map(|point| return_subject.subject.point(*point))
                .collect(),
        }
    }

    /// House cusps in `houses_names_list` order.
    ///
    /// Every canonical class reads its own twelve stored cusps in its declared
    /// house-name order. Composite factory geometry is already stored in that
    /// real body. An empty vector renders as the source's
    /// `"No houses data available."`.
    fn collect_houses(self) -> Vec<&'a ChartPoint> {
        match self {
            SubjectView::Natal(subject) => houses_list(subject),
            SubjectView::Return(return_subject) => houses_list(&return_subject.subject),
            SubjectView::Composite(composite) => houses_list(composite.subject.as_ref()),
        }
    }

    /// Catalog fixed stars attached to the chart.
    ///
    /// Each canonical class retains its own stored channel. An absent/empty
    /// channel renders no rows; parents cannot replace composite fields.
    fn fixed_stars(self) -> &'a [ChartPoint] {
        match self {
            SubjectView::Natal(subject) => &subject.fixed_stars,
            SubjectView::Composite(v) => &v.subject.fixed_stars,
            SubjectView::Return(return_subject) => &return_subject.subject.fixed_stars,
        }
    }

    /// Stored active midpoint points, without pairwise calculation.
    ///
    /// Return and composite subjects borrow their actual base body. No parent
    /// snapshot or pairwise calculation supplies missing midpoint values.
    fn active_midpoints(self) -> &'a [ChartPoint] {
        match self {
            SubjectView::Natal(subject) => &subject.active_midpoints,
            SubjectView::Return(return_subject) => &return_subject.subject.active_midpoints,
            SubjectView::Composite(v) => &v.subject.active_midpoints,
        }
    }

    fn lunar_phase(self) -> Option<&'a LunarPhase> {
        match self {
            SubjectView::Natal(subject) => subject.lunar_phase.as_ref(),
            SubjectView::Composite(composite) => composite.lunar_phase.as_ref(),
            SubjectView::Return(return_subject) => return_subject.subject.lunar_phase.as_ref(),
        }
    }
}

// ---------------------------------------------------------------------------
// Generator
// ---------------------------------------------------------------------------

/// Public report symbols captured at the start of a call.
/// Missing maps use the canonical native symbols; a supplied empty map disables them.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReportSettings<'a> {
    /// Aspect-name glyphs, keyed by lowercase aspect name.
    pub aspect_symbols: Option<&'a std::collections::HashMap<String, String>>,
    /// Movement arrows, keyed by the public movement literal.
    pub movement_symbols: Option<&'a std::collections::HashMap<String, String>>,
    /// Reader-facing horary consideration labels.
    pub horary_labels: Option<&'a std::collections::HashMap<String, String>>,
}

/// Generate textual reports for astrological data models.
///
/// Chart-data models, raw subjects and standalone technique results select
/// their layout through [`ReportModel`]. Defaults taken at
/// construction (`include_aspects`, `max_aspects`) can be overridden per
/// [`generate_report`](ReportGenerator::generate_report) call.
///
/// # Example
///
/// This empty, already-computed result needs no backend or data files.
///
/// ```rust
/// use kerykeion_core::analysis::receptions::MutualReceptions;
/// use kerykeion_core::reports::report::{ReportGenerator, ReportModel};
///
/// let receptions = MutualReceptions { receptions: Vec::new() };
/// let text = ReportGenerator::with_defaults(ReportModel::Receptions(&receptions))
///     .generate_report(None, None)?;
/// assert!(text.contains("No mutual receptions between the classical planets."));
/// # Ok::<(), kerykeion_core::reports::report::table::TableError>(())
/// ```
#[derive(Debug, Clone, Copy)]
pub struct ReportGenerator<'a> {
    model: ReportModel<'a>,
    include_aspects_default: bool,
    max_aspects_default: PresentationLimit,
    catalog_metadata: Option<&'a [FixedStarMetadata]>,
    composite_subject: Option<&'a CompositeSubject>,
    settings: ReportSettings<'a>,
    chart_type_override: Option<&'a str>,
}

impl<'a> ReportGenerator<'a> {
    /// Use caller-captured public symbols for this report only.
    pub fn with_settings(mut self, settings: ReportSettings<'a>) -> Self {
        self.settings = settings;
        self
    }

    /// Retain the public generator's current chart label without changing its model kind.
    pub fn with_chart_type(mut self, chart_type: &'a str) -> Self {
        self.chart_type_override = Some(chart_type);
        self
    }

    /// Render a prepared technique through its existing section owner.
    /// Other model classes retain the checked InvalidModel refusal.
    fn technique_sections(self) -> Result<Vec<String>, table::TableError> {
        let ReportModel::Technique(model) = self.model else {
            return Err(table::TableError::InvalidModel);
        };
        match model {
            data::Technique::Moon(model) => techniques::moon(model),
            data::Technique::Profections(model) => techniques::profections(model),
            data::Technique::Firdaria(model) => techniques::firdaria(model),
            data::Technique::Horary(model) => techniques::horary(model, self.settings),
            data::Technique::Receptions(model) => techniques::receptions(model),
            data::Technique::Dominants(model) => techniques::dominants(model),
            data::Technique::Releasing(model) => techniques::releasing(model),
        }
    }

    /// Create a generator over `model`.
    ///
    /// `include_aspects` selects the aspects section for chart reports and
    /// `max_aspects` caps its rows; both are defaults that
    /// [`generate_report`](ReportGenerator::generate_report) may override.
    pub fn new(model: ReportModel<'a>, include_aspects: bool, max_aspects: Option<usize>) -> Self {
        ReportGenerator {
            model,
            include_aspects_default: include_aspects,
            max_aspects_default: max_aspects.into(),
            catalog_metadata: None,
            composite_subject: None,
            settings: ReportSettings::default(),
            chart_type_override: None,
        }
    }

    /// Create a generator with a source-compatible signed presentation limit.
    ///
    /// Unlike the existing usize constructor this also represents negative
    /// prefix slicing. Index coercion is a caller service; report rendering
    /// remains independent of Python and reads already-computed models.
    pub fn with_presentation_limit(
        model: ReportModel<'a>,
        include_aspects: bool,
        limit: PresentationLimit,
    ) -> Self {
        ReportGenerator {
            model,
            include_aspects_default: include_aspects,
            max_aspects_default: limit,
            catalog_metadata: None,
            composite_subject: None,
            settings: ReportSettings::default(),
            chart_type_override: None,
        }
    }

    /// Create a generator with the source constructor defaults
    /// (`include_aspects = True`, no cap).
    pub fn with_defaults(model: ReportModel<'a>) -> Self {
        ReportGenerator::new(model, true, None)
    }

    /// Retain the original composite for a single composite-chart report.
    ///
    /// The wheel's generic subject omits composite parent/type metadata. This
    /// additive borrowed link lets the existing shared section policy read the
    /// actual composite without a model copy, serialization or astronomy.
    /// It is used only by single charts whose kind is Composite; other models
    /// retain their existing subject. Missing linkage returns a checked error.
    pub fn with_composite_subject(mut self, subject: &'a CompositeSubject) -> Self {
        self.composite_subject = Some(subject);
        self
    }

    /// Attach already-available descriptive catalog metadata for fixed stars.
    ///
    /// The existing shared lookup and section kernels select constellation
    /// labels without reading a catalog, computing positions or changing the
    /// model. Metadata is borrowed in caller order for this generator's lifetime;
    /// caller service/configuration owns obtaining and refreshing it. An empty
    /// catalog behaves like an unresolved lookup. The existing typed find lookup
    /// normalization remains unchanged. Without this explicit linkage the legacy
    /// constructor has no metadata source and still omits constellation labels.
    /// Rendering propagates table errors through the checked report API.
    pub fn with_catalog_metadata(mut self, catalog: &'a [FixedStarMetadata]) -> Self {
        self.catalog_metadata = Some(catalog);
        self
    }

    /// Whether this immutable report model has a nonempty fixed-star section.
    ///
    /// Reads the existing primary/secondary subject views and their stored star
    /// lists. Configured callers use this before acquiring descriptive metadata;
    /// an empty report or a standalone technique does not need a catalog read.
    /// It neither loads data nor computes positions, and has no failure path.
    /// Every class borrows its own channel, including composites. This is a
    /// typed-model query, not a live Python snapshot.
    pub fn needs_catalog_metadata(self) -> bool {
        let descriptor = self.descriptor();
        [descriptor.primary, descriptor.secondary]
            .into_iter()
            .flatten()
            .any(|subject| !subject.fixed_stars().is_empty())
    }

    /// Dispatch kind from the shared borrowed model descriptor.
    fn kind(self) -> ReportKind {
        self.descriptor().kind
    }

    /// The chart-type label driving titles and role names
    /// (`"Natal"`, `"Synastry"`, ..., `"Subject"` for raw subjects,
    /// `"MoonPhaseOverview"` / technique names for standalone results).
    fn chart_type(self) -> &'a str {
        if let Some(label) = self.chart_type_override {
            return label;
        }
        self.descriptor().chart_type
    }

    /// Borrow the original primary model; never synthesize composite linkage.
    fn primary_subject(self) -> Option<SubjectView<'a>> {
        self.descriptor().primary
    }

    /// Borrow the original secondary model, absent on subjects and single charts.
    fn secondary_subject(self) -> Option<SubjectView<'a>> {
        self.descriptor().secondary
    }

    /// Build the report content without printing it.
    ///
    /// None arguments use construction defaults. Renders source-ordered sections
    /// before joining nonempty sections to the newline-stripped title banner.
    /// Models are borrowed; presentation does not call an ephemeris.
    ///
    /// # Errors
    ///
    /// Propagates TableError from any subject, chart or technique section.
    pub fn generate_report(
        self,
        include_aspects: Option<bool>,
        max_aspects: Option<Option<usize>>,
    ) -> Result<String, table::TableError> {
        native_generation::generate(self, include_aspects, max_aspects)
    }

    /// Render source-ordered sections without a title or stdout side effect.
    ///
    /// Signed limits use the shared prefix policy; stored models remain borrowed.
    /// Returns the first TableError from a section, without rendering later ones.
    pub fn sections_with_limit(
        self,
        include_aspects: bool,
        max_aspects: PresentationLimit,
    ) -> Result<Vec<String>, table::TableError> {
        native_generation::sections(self, include_aspects, max_aspects)
    }

    /// Render the existing typed title banner separately from its sections.
    /// This permits live caller orchestration to retain its own title call stage.
    pub fn title_banner(self) -> String {
        self.build_title()
    }

    /// Print the generated report to stdout.
    ///
    /// Port of `print_report` (the pin's `print` ends the report with a
    /// newline before `call` emits the `None` payload). Table errors propagate
    /// before any stdout write.
    pub fn print_report(
        self,
        include_aspects: Option<bool>,
        max_aspects: Option<Option<usize>>,
    ) -> Result<(), table::TableError> {
        println!("{}", self.generate_report(include_aspects, max_aspects)?);
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Report builders
// ---------------------------------------------------------------------------

impl<'a> ReportGenerator<'a> {
    /// Compose the ten existing subject sections from the captured typed view.
    /// Section text stays in source order, including empty sections; the
    /// first table failure propagates before any later section is rendered.
    fn build_subject_report(self) -> Result<Vec<String>, table::TableError> {
        subject_sections::compose(|section| self.subject_section(section, section.title()))
    }

    /// Render one existing typed subject section without composing other sections.
    /// Uses the captured native primary view and its established section kernel.
    /// No calculation, mutable-language-object admission or new renderer is run.
    /// An absent title becomes empty; table errors propagate unchanged.
    ///
    /// # Panics
    /// Panics when the captured model has no primary subject: a standalone
    /// technique result or a composite whose optional subject linkage is absent.
    pub fn subject_section(
        self,
        section: subject_sections::SubjectSection,
        title: Option<&str>,
    ) -> Result<String, table::TableError> {
        use subject_sections::SubjectSection;
        let subject = self
            .primary_subject()
            .expect("subject section needs a subject");
        let title = title.unwrap_or("");
        match section {
            SubjectSection::Data => self.subject_data_report(subject, title),
            SubjectSection::Points => self.celestial_points_report(subject, title),
            SubjectSection::Lots => self.lots_report(subject, title),
            SubjectSection::Stars => self.fixed_stars_report(subject, title),
            SubjectSection::Midpoints => self.midpoints_report(subject, title),
            SubjectSection::Houses => self.houses_report(subject, title),
            SubjectSection::Dignities => self.dignities_report(subject, title),
            SubjectSection::Nakshatras => self.nakshatra_report(subject, title),
            SubjectSection::Gauquelin => self.gauquelin_report(subject, title),
            SubjectSection::LunarPhase => self.lunar_phase_report(subject),
        }
    }

    // ------------------------------------------------------------------
    // Titles and labels (source `_banner`, `_build_title`,
    // `_primary_subject_label`, `_subject_role_labels`, `_extract_year`,
    // `_format_date_iso`, `_return_type_label`)
    // ------------------------------------------------------------------

    /// Resolve return identity from the subject variant or explicit chart metadata.
    ///
    /// Raw return views carry their kind. Flattened single/primary/secondary chart
    /// subjects use the matching owned chart field, identified by reference
    /// identity; natal and composite views otherwise return None. Display names
    /// never determine classification, date/time omission or return labels.
    /// Missing metadata remains unavailable instead of being guessed.
    fn chart_return_type(self, view: SubjectView<'a>) -> Option<ReturnType> {
        match (self.model, view) {
            (_, SubjectView::Return(returned)) => Some(returned.return_type),
            (ReportModel::SingleChart(chart), SubjectView::Natal(subject))
                if std::ptr::eq(subject, &chart.subject) =>
            {
                chart.single_return_type
            }
            (ReportModel::DualChart(chart), SubjectView::Natal(subject))
                if std::ptr::eq(subject, &chart.second_subject) =>
            {
                chart.second_return_type
            }
            (ReportModel::DualChart(chart), SubjectView::Natal(subject))
                if std::ptr::eq(subject, &chart.first_subject) =>
            {
                chart.first_return_type
            }
            _ => None,
        }
    }

    /// Banner title of the whole report.
    ///
    /// Shared technique/chart policies sanitize stored subject names before
    /// formatting and character-count separators. Return/date labels use their
    /// existing owners; progressions title by name because their stored instant
    /// is an internal ephemeris date rather than the requested target year.
    /// No calculation or owned model document is used to build this banner.
    fn build_title(self) -> String {
        let title = match self.model {
            ReportModel::Technique(model) => technique_title(model),
            ReportModel::MoonPhaseOverview(model) => {
                format!("Moon Phase Overview — {}", model.datestamp)
            }
            ReportModel::StoredMoonOverview(model) => format!(
                "Moon Phase Overview — {}",
                stored_label(model.document(), &["datestamp"])
            ),
            ReportModel::Profections(model) => {
                format!("Annual Profections — Age {}", model.current.age)
            }
            ReportModel::StoredProfections(model) => format!(
                "Annual Profections — Age {}",
                stored_label(model.document(), &["current", "age"])
            ),
            ReportModel::Firdaria(model) => format!(
                "Firdaria — {} Chart",
                if model.is_diurnal { "Day" } else { "Night" }
            ),
            ReportModel::StoredFirdaria(model) => format!(
                "Firdaria — {} Chart",
                if stored_label(model.document(), &["is_diurnal"]) == "True" {
                    "Day"
                } else {
                    "Night"
                }
            ),
            ReportModel::Horary(_) | ReportModel::StoredHorary(_) => "Horary Indicators".into(),
            ReportModel::Receptions(_) => "Mutual Receptions".into(),
            ReportModel::Dominants(model) => {
                format!("Chart Dominants — {}", humanize(&model.strategy_name))
            }
            ReportModel::StoredDominants(model) => format!(
                "Chart Dominants — {}",
                humanize(&stored_label(model.document(), &["strategy_name"]))
            ),
            ReportModel::ZodiacalReleasing(model) => format!(
                "Zodiacal Releasing — Lot of {}",
                capitalize(model.lot.as_str())
            ),
            ReportModel::StoredZodiacalReleasing(model) => format!(
                "Zodiacal Releasing — Lot of {}",
                capitalize(&stored_label(model.document(), &["lot"]))
            ),
            _ => return self.chart_title(),
        };
        charts::banner(&title)
    }

    // ------------------------------------------------------------------
    // Subject sections (source `_subject_data_report`,
    // `_celestial_points_report`, `_lots_report`, `_dignities_report`,
    // `_nakshatra_report`, `_gauquelin_report`, `_points_table`,
    // `_fixed_stars_report`, `_midpoints_report`, `_collect_celestial_points`,
    // `_houses_report`, `_lunar_phase_report`)
    // ------------------------------------------------------------------

    // ------------------------------------------------------------------
    // Chart-data sections (source `_elements_report`, `_qualities_report`,
    // `_angularities_report`, `_stelliums_report`,
    // `_active_configuration_report`, `_aspects_report`,
    // `_house_comparison_report`, `_render_point_in_house_table`,
    // `_render_cusp_in_house_table`, `_relationship_score_report`)
    // ------------------------------------------------------------------

    /// Aspect rows with glyphs and movement arrows, honouring the row cap.
    ///
    /// Port of `_aspects_report`: single charts show five columns, dual
    /// charts add both owners (sanitized); the title counts the cap exactly
    /// like the source (`"Aspects (showing N of M)"` whenever capped).
    fn aspects_report(
        self,
        aspects: &[Aspect],
        is_dual: bool,
        max_aspects: PresentationLimit,
    ) -> Result<String, table::TableError> {
        if aspects.is_empty() {
            return Ok(String::new());
        }
        let total_aspects = aspects.len();
        let shown: Vec<&Aspect> = aspects
            .iter()
            .take(max_aspects.count(total_aspects))
            .collect();
        let mut aspects_table: Vec<Vec<String>> = vec![if is_dual {
            vec![
                "Point 1".to_owned(),
                "Owner 1".to_owned(),
                "Aspect".to_owned(),
                "Point 2".to_owned(),
                "Owner 2".to_owned(),
                "Orb".to_owned(),
                "Movement".to_owned(),
            ]
        } else {
            vec![
                "Point 1".to_owned(),
                "Aspect".to_owned(),
                "Point 2".to_owned(),
                "Orb".to_owned(),
                "Movement".to_owned(),
            ]
        }];
        for aspect in shown {
            let symbol = self.settings.aspect_symbols.map_or_else(
                || aspect_symbol(&aspect.aspect),
                |symbols| {
                    symbols
                        .get(&aspect.aspect.to_lowercase())
                        .map(String::as_str)
                        .unwrap_or("")
                },
            );
            let aspect_cell = if symbol.is_empty() {
                aspect.aspect.clone()
            } else {
                format!("{} {symbol}", aspect.aspect)
            };
            let movement = format!(
                "{} {}",
                aspect.aspect_movement.as_str(),
                self.settings.movement_symbols.map_or_else(
                    || movement_symbol(aspect.aspect_movement),
                    |symbols| symbols
                        .get(aspect.aspect_movement.as_str())
                        .map(String::as_str)
                        .unwrap_or("")
                )
            );
            let movement = movement.trim().to_owned();
            if is_dual {
                aspects_table.push(vec![
                    humanize(&aspect.p1_name),
                    sanitize(&aspect.p1_owner),
                    aspect_cell,
                    humanize(&aspect.p2_name),
                    sanitize(&aspect.p2_owner),
                    format!("{:.2}°", aspect.orbit),
                    movement,
                ]);
            } else {
                aspects_table.push(vec![
                    humanize(&aspect.p1_name),
                    aspect_cell,
                    humanize(&aspect.p2_name),
                    format!("{:.2}°", aspect.orbit),
                    movement,
                ]);
            }
        }
        let title = if max_aspects.is_limited() {
            format!(
                "Aspects (showing {} of {total_aspects})",
                aspects_table.len() - 1
            )
        } else {
            "Aspects".to_owned()
        };
        ascii_table(&aspects_table, Some(&title))
    }
}

/// Format a prepared technique's title without re-reading its original model.
fn technique_title(model: &data::Technique) -> String {
    match model {
        data::Technique::Moon(model) => format!("Moon Phase Overview — {}", model.datestamp),
        data::Technique::Profections(model) => {
            format!("Annual Profections — Age {}", model.current.age)
        }
        data::Technique::Firdaria(model) => format!(
            "Firdaria — {} Chart",
            if model.is_diurnal { "Day" } else { "Night" }
        ),
        data::Technique::Horary(_) => "Horary Indicators".into(),
        data::Technique::Receptions(_) => "Mutual Receptions".into(),
        data::Technique::Dominants(model) => {
            format!("Chart Dominants — {}", humanize(&model.strategy_name))
        }
        data::Technique::Releasing(model) => {
            format!("Zodiacal Releasing — Lot of {}", capitalize(&model.lot))
        }
    }
}
/// Read admitted title metadata without converting exact integers to floats.
///
/// Stored readers must supply canonical object nodes along `path` and a final
/// String, Integer or Bool. The current preparation chain deserializes each
/// supported native declaration, serializes it and canonicalizes integer nodes
/// in `model_document_errors::stored_value`; privacy alone is not this proof.
///
/// # Panics
///
/// Panics if an internal caller supplies a missing field, a non-object path node
/// or another scalar category. This is a representation precondition, not a
/// general guarantee for arbitrary lossless JSON documents.
fn stored_label(mut model: &crate::foundation::json::Value, path: &[&str]) -> String {
    use crate::foundation::json::Value;
    for name in path {
        let Value::Object(fields) = model else {
            unreachable!("admitted report title object");
        };
        model = &fields
            .iter()
            .find(|(key, _)| key == name)
            .expect("admitted report title field")
            .1;
    }
    match model {
        Value::String(value) => value.clone(),
        Value::Integer(value) => value.to_string(),
        Value::Bool(value) => if *value { "True" } else { "False" }.into(),
        _ => unreachable!("admitted report title scalar"),
    }
}

// ---------------------------------------------------------------------------
// Reading-order vocabularies (source `config_constants` aliases)
// ---------------------------------------------------------------------------

/// Angles first, in chart reading order (source `AXIAL_POINTS`).
const ANGLE_NAMES: [&str; 4] = ["Ascendant", "Medium_Coeli", "Descendant", "Imum_Coeli"];

/// Ten main planets in canonical report order (source `MAIN_PLANETS`).
const MAIN_PLANET_NAMES: [&str; 10] = [
    "Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn", "Uranus", "Neptune", "Pluto",
];

/// North lunar nodes in canonical report order (source `LUNAR_NODES`).
const NODE_NAMES: [&str; 2] = ["Mean_North_Lunar_Node", "True_North_Lunar_Node"];

/// Arabic Parts, with a table of their own (source `_LOTS`).
const LOT_NAMES: [&str; 4] = [
    "Pars_Fortunae",
    "Pars_Spiritus",
    "Pars_Amoris",
    "Pars_Fidei",
];

// ---------------------------------------------------------------------------
// Focused unit tests (source-exact table/shaping rules)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banner_width_counts_characters_not_bytes() {
        let banner = charts::banner("A — B");
        let separator = banner.lines().nth(1).unwrap_or("");
        assert_eq!(separator, "=====");
    }

    #[test]
    fn wide_title_is_dropped_from_the_top_border() {
        let rows = vec![vec!["a".to_owned()]];
        let table = ascii_table(&rows, Some("a title far wider than the table itself")).unwrap();
        assert!(table.starts_with("+---+"));
    }

    #[test]
    fn python_float_keeps_integral_magnitudes() {
        assert_eq!(python_float(8.0), "8.0");
        assert_eq!(python_float(3.5), "3.5");
        assert_eq!(python_float(f64::NAN), "nan");
    }

    #[test]
    fn motion_symbols_match_the_source_table() {
        assert_eq!(aspect_symbol("conjunction"), "☌");
        assert_eq!(aspect_symbol("contra-parallel"), "⋕");
        assert_eq!(aspect_symbol("unknown aspect"), "");
        assert_eq!(movement_symbol(AspectMovement::Applying), "→");
        assert_eq!(movement_symbol(AspectMovement::Static), "=");
    }

    #[test]
    fn return_labels_require_explicit_metadata() {
        assert_eq!(
            crate::techniques::returns::return_label_keys(Some(ReturnType::Solar)).1,
            "Solar Return"
        );
        assert_eq!(
            crate::techniques::returns::return_label_keys(Some(ReturnType::LunarNodeCrossing)).1,
            "Node Return"
        );
        assert_eq!(
            crate::techniques::returns::return_label_keys(None).1,
            "Return"
        );
        assert!(ReturnType::parse("Marco Rossi Solar Return").is_err());
        assert!(ReturnType::parse("Solar Return Party").is_err());
    }

    #[test]
    fn typed_point_view_keeps_finite_precision_and_explicit_plus() {
        let mut point = crate::foundation::angles::point_from_degree(
            1.0,
            "Synthetic",
            crate::foundation::points::PointType::AstrologicalPoint,
        )
        .unwrap();
        point.magnitude = Some(2.675);
        point.speed = Some(1.0);
        point.declination = Some(-3.125);
        let model = crate::analysis::receptions::MutualReceptions {
            receptions: Vec::new(),
        };
        let text = ReportGenerator::with_defaults(ReportModel::Receptions(&model))
            .points_table(&[&point], "TABLE", &std::collections::HashMap::new())
            .unwrap();
        assert!(text.contains("+2.67") && text.contains("+1.0000°/d") && text.contains("-3.12°"));
    }

    #[test]
    fn reading_order_puts_angles_planets_nodes_first() {
        let points = [
            "Chiron",
            "Moon",
            "True_North_Lunar_Node",
            "Descendant",
            "Sun",
        ]
        .map(|name| {
            crate::foundation::angles::point_from_degree(
                1.0,
                name,
                crate::foundation::points::PointType::AstrologicalPoint,
            )
            .unwrap()
        });
        let sorted = points::ordered(points.iter().collect());
        let offsets = [
            "Descendant",
            "Sun",
            "Moon",
            "True_North_Lunar_Node",
            "Chiron",
        ]
        .map(|name| sorted.iter().position(|point| point.name == name).unwrap());
        assert!(offsets.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
