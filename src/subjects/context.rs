//! Semantic XML serialization of supplied astrology models and context metadata.
//!
//! Converters accept typed models or admitted views and return owned XML text,
//! sharing the formatting policy used by Python's `kerykeion.to_context` facade.
//! They perform no astronomical calculation or interpretation. Missing optional
//! values are omitted; present empty text and nested records retain each
//! converter's documented attribute/container shape rather than disappearing.
//! Model borrowing does not require a deep copy of the caller's data.
//!
//! Python-to-Rust mapping: `SIGN_FULL_NAMES` is [`sign_full_name`]; the `_xe`
//! / `_attrs` / `_sc` / `_o` / `_c` / `_el` helpers are the private
//! `xml_text`, `Attrs`, `self_closing`, `open_tag`, `close_tag`, `element`
//! items; each `*_to_context` function maps one-to-one onto the
//! same-named Python function, and [`to_context`] is the main dispatcher.
//!
//! Faithful-reproduction notes:
//!
//! - Attribute quoting reproduces `xml.sax.saxutils.quoteattr` exactly:
//!   `&`, `<`, `>` plus tab/LF/CR become entity/character references, then a
//!   value containing `"` (but no `'`) is wrapped in single quotes, otherwise
//!   in double quotes with `"` escaped as `&quot;`. Text nodes escape `&`,
//!   `<`, `>` only. Both strip XML-1.0-illegal control characters first via
//!   the same control-character predicate as `strip_illegal_control_chars`.
//! - Fixed-precision numbers use Rust `{:.N}` display formatting, including
//!   half-to-even ties and the effects of the stored binary representation
//!   (such as `2.675 -> "2.67"`). Display precision is not an accuracy guarantee.
//!   Degree strings go through `format_degrees_below_bound` /
//!   `format_absolute_degrees` with the source default of 2 decimals, so a
//!   rounded value never crosses its sign cusp.
//! - The subject `<planets>` section is driven by the subject's own active
//!   points (axes and lunar nodes skipped there, unconditional `<axes>`
//!   section in `AXES_AND_NODES_IN_READING_ORDER`); a point name of
//!   `East_Point` in the active list is dropped from both sections, exactly
//!   like the source, whose axes loop never names it. See the docstring on
//!   [`astrological_subject_to_context`].
//! - `to_context` takes a [`ContextValue`] enum: Rust has no dynamic
//!   dispatch over model types, so the Python `TypeError` arms (unsupported
//!   type, ambiguous empty list) have no analogue — passing an empty
//!   [`ContextValue::Midpoints`] slice is the explicit empty-midpoints entry
//!   point, like calling `midpoints_to_context([])` directly.
//! - The subject path renders `<active_midpoints>` from the subject's own
//!   `active_midpoints` field (defaulting to `[]` like the pin; factories
//!   populate it via `MidpointFactory::compute_active_midpoint_points` and
//!   the drawer reads it for dynamic midpoint settings); midpoint sets held
//!   separately from the subject are serialized through
//!   [`ContextValue::Midpoints`]. Use
//!   [`subject_with_midpoints_to_context`] when the caller holds separately
//!   computed midpoint points for the same subject.
//! - The moon-overview visibility `viewing_conditions` block (with its nested
//!   `recommended_equipment`) and the events `optimal_viewing_period` block
//!   (with its `recommendation` items) render only when the corresponding
//!   model fields are populated; the factory itself never populates them, so
//!   factory output keeps the absent shape — `<visibility ... />` and
//!   `<events ... />` self-close exactly like the source.

use crate::analysis::aspects::Aspect;
use crate::analysis::house_comparison::{HouseComparison, PointInHouse};
use crate::analysis::midpoints::Midpoint;
use crate::foundation::enums::{Element, Quality};
use crate::foundation::models::{ChartPoint, LunarPhase, Subject};
use crate::foundation::numbers::float_text::Fixed;
use crate::foundation::points::{AstrologicalPoint, LunarPhaseStage};
use crate::sky::moon_phase::MoonPhaseOverview;
use crate::subjects::chart_data::{
    AnySubject, ChartSubjectRef, DualChartData, ElementDistribution, QualityDistribution,
    SingleChartData,
};
use crate::subjects::composite::CompositeSubject;
use crate::techniques::progressions::SolarArcResult;
use crate::techniques::returns::ReturnSubject;
use crate::techniques::transits::{TransitMoment, TransitsRange};
mod chart_sections;
mod chart_views;
/// Canonical house-field order shared by typed subject and chart sections.
pub mod charts;
mod composition;
mod input;
/// Supplied distribution percentages and canonical attribute ordering.
pub mod model_fields;
mod moon_overview;
/// Shared typed/runtime XML primitives without a language dependency.
pub mod primitives;
mod subject_sections;
pub use input::{
    ContextCivilLabel, ContextDateTime, ContextDuration, LunarContext, MoonContext, PointContext,
    SunContext,
};

pub use chart_views::{ChartContext, RelationshipContext};

use crate::foundation::utilities::{format_absolute_degrees, format_degrees_below_bound};

// ---------------------------------------------------------------------------
// Sign names, element/quality/stage spellings
// ---------------------------------------------------------------------------

/// Full English sign name for a three-letter source code.
///
/// Port of `SIGN_FULL_NAMES`: unknown codes pass through unchanged, like the
/// source `dict.get(code, code)`.
///
/// ```rust
/// use kerykeion_core::subjects::context::sign_full_name;
/// assert_eq!(sign_full_name("Ari"), "Aries");
/// assert_eq!(sign_full_name("Xyz"), "Xyz");
/// ```
pub fn sign_full_name(code: &str) -> &str {
    match code {
        "Ari" => "Aries",
        "Tau" => "Taurus",
        "Gem" => "Gemini",
        "Can" => "Cancer",
        "Leo" => "Leo",
        "Vir" => "Virgo",
        "Lib" => "Libra",
        "Sco" => "Scorpio",
        "Sag" => "Sagittarius",
        "Cap" => "Capricorn",
        "Aqu" => "Aquarius",
        "Pis" => "Pisces",
        other => other,
    }
}

/// Source spelling of an [`Element`] (`"Fire"`, `"Earth"`, ...).
fn element_name(element: Element) -> &'static str {
    match element {
        Element::Fire => "Fire",
        Element::Earth => "Earth",
        Element::Air => "Air",
        Element::Water => "Water",
    }
}

/// Source spelling of a [`Quality`] (`"Cardinal"`, `"Fixed"`, `"Mutable"`).
fn quality_name(quality: Quality) -> &'static str {
    match quality {
        Quality::Cardinal => "Cardinal",
        Quality::Fixed => "Fixed",
        Quality::Mutable => "Mutable",
    }
}

/// Source spelling of a [`LunarPhaseStage`] (`"waxing"` / `"waning"`).
fn stage_name(stage: LunarPhaseStage) -> &'static str {
    match stage {
        LunarPhaseStage::Waxing => "waxing",
        LunarPhaseStage::Waning => "waning",
    }
}

// ---------------------------------------------------------------------------
// XML primitives
// ---------------------------------------------------------------------------

/// Escape a value for use as XML text content (source `_xe`).
///
/// Strips XML-1.0-illegal control characters first, then escapes `&`, `<`,
/// `>` — `quoteattr`/`escape` pass control characters through verbatim,
/// producing a document a conforming parser then rejects.
///
/// ```rust
/// use kerykeion_core::subjects::context::xml_text;
/// assert_eq!(xml_text("a<b>&\"c\""), "a&lt;b&gt;&amp;\"c\"");
/// assert_eq!(xml_text("a\x01b"), "ab");
/// ```
pub fn xml_text(value: &str) -> String {
    primitives::typed_text(value)
}

/// Quote a value for use as an XML attribute (source `quoteattr`).
///
/// Mirrors `xml.sax.saxutils.quoteattr` exactly: strip illegal controls,
/// escape `&`, `<`, `>` plus tab/LF/CR as character references, then wrap in
/// single quotes when the value contains `"` but no `'`, otherwise in double
/// quotes with `"` escaped as `&quot;`.
///
/// ```rust
/// use kerykeion_core::subjects::context::quote_attr;
/// assert_eq!(quote_attr("Rome"), "\"Rome\"");
/// assert_eq!(quote_attr("say \"hi\""), "'say \"hi\"'");
/// assert_eq!(quote_attr("a'b\"c"), "\"a'b&quot;c\"");
/// assert_eq!(quote_attr("a\nb"), "\"a&#10;b\"");
/// ```
pub fn quote_attr(value: &str) -> String {
    primitives::typed_attribute(value)
}

/// Ordered XML attribute set (source `_attrs`).
///
/// Each present value is escaped as it is appended. The buffer includes each
/// attribute's leading space and retains the caller's insertion order.
#[derive(Debug, Default)]
struct Attrs {
    encoded: String,
}

impl Attrs {
    /// Empty attribute set.
    fn new() -> Self {
        Self::default()
    }

    /// Add a present attribute.
    fn set(&mut self, key: &'static str, value: impl AsRef<str>) -> &mut Self {
        // Points and aspects, nearly all elements, need 100 to 230 bytes.
        self.encoded
            .reserve(if self.encoded.is_empty() { 240 } else { 0 });
        self.encoded.push(' ');
        self.encoded.push_str(key);
        self.encoded.push('=');
        primitives::append_attribute(&mut self.encoded, value.as_ref());
        self
    }

    /// Add an attribute unless the value is `None` (source `_attrs` skips
    /// `None` values).
    fn set_opt(&mut self, key: &'static str, value: Option<impl AsRef<str>>) -> &mut Self {
        if let Some(value) = value {
            self.set(key, value);
        }
        self
    }
}

/// Create a self-closing XML tag: `<tag key="value" />` (source `_sc`).
fn self_closing(tag: &str, attrs: &Attrs) -> String {
    ["<", tag, &attrs.encoded, " />"].concat()
}

/// Create an opening XML tag: `<tag key="value">` (source `_o`).
fn open_tag(tag: &str, attrs: &Attrs) -> String {
    ["<", tag, &attrs.encoded, ">"].concat()
}

/// Create a closing XML tag: `</tag>` (source `_c`).
fn close_tag(tag: &str) -> String {
    format!("</{tag}>")
}

/// Create an XML element with text content, or empty string when `text` is
/// `None` (source `_el`).
fn element(tag: &str, text: Option<impl AsRef<str>>, attrs: &Attrs) -> String {
    let Some(text) = text else {
        return String::new();
    };
    let mut output = open_tag(tag, attrs);
    primitives::append_text(&mut output, text.as_ref());
    output.push_str("</");
    output.push_str(tag);
    output.push('>');
    output
}

/// Render a float the way a source `str(float)` interpolation does.
///
/// Integral finite magnitudes below 1e15 print with `.1` (`8.0`, never
/// `8`), `NaN` prints `nan`, everything else uses Rust display (whose output
/// coincides with Python `str` for these ranges, including `inf`).
fn python_float(value: f64) -> String {
    if (1e-4..1e15).contains(&value.abs()) {
        crate::foundation::numbers::python_float_repr(value)
    } else if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.1}")
    } else if value.is_nan() {
        "nan".to_owned()
    } else {
        format!("{value}")
    }
}

// ---------------------------------------------------------------------------
// Subject section ordering
// ---------------------------------------------------------------------------

/// Point names skipped by the `<planets>` loop (source `axes_section_names`).
///
/// `East_Point` is listed here but in no reading order below: like the
/// source, an `East_Point` entry in the active list is dropped from both
/// sections.
const AXES_SECTION_NAMES: [&str; 7] = [
    "Ascendant",
    "Descendant",
    "Medium_Coeli",
    "Imum_Coeli",
    "Vertex",
    "Anti_Vertex",
    "East_Point",
];

/// Unconditional `<axes>` section order (source
/// `AXES_AND_NODES_IN_READING_ORDER`).
const AXES_AND_NODES_IN_READING_ORDER: [AstrologicalPoint; 10] = [
    AstrologicalPoint::Ascendant,
    AstrologicalPoint::Descendant,
    AstrologicalPoint::MediumCoeli,
    AstrologicalPoint::ImumCoeli,
    AstrologicalPoint::Vertex,
    AstrologicalPoint::AntiVertex,
    AstrologicalPoint::MeanNorthLunarNode,
    AstrologicalPoint::TrueNorthLunarNode,
    AstrologicalPoint::MeanSouthLunarNode,
    AstrologicalPoint::TrueSouthLunarNode,
];

/// Previous fixed planet sets, used when a subject carries no active-point
/// list (source fallback inside `astrological_subject_to_context` for
/// older/reduced models).
const LEGACY_ACTIVE_POINTS: [AstrologicalPoint; 25] = [
    AstrologicalPoint::Sun,
    AstrologicalPoint::Moon,
    AstrologicalPoint::Mercury,
    AstrologicalPoint::Venus,
    AstrologicalPoint::Mars,
    AstrologicalPoint::Jupiter,
    AstrologicalPoint::Saturn,
    AstrologicalPoint::Uranus,
    AstrologicalPoint::Neptune,
    AstrologicalPoint::Pluto,
    AstrologicalPoint::Chiron,
    AstrologicalPoint::MeanLilith,
    AstrologicalPoint::TrueLilith,
    AstrologicalPoint::Ceres,
    AstrologicalPoint::Pallas,
    AstrologicalPoint::Juno,
    AstrologicalPoint::Vesta,
    AstrologicalPoint::Ascendant,
    AstrologicalPoint::Descendant,
    AstrologicalPoint::MediumCoeli,
    AstrologicalPoint::ImumCoeli,
    AstrologicalPoint::Vertex,
    AstrologicalPoint::AntiVertex,
    AstrologicalPoint::TrueNorthLunarNode,
    AstrologicalPoint::TrueSouthLunarNode,
];

// ---------------------------------------------------------------------------
// Individual model converters
// ---------------------------------------------------------------------------

/// Transform a [`ChartPoint`] into an XML `<point />` element.
///
/// Non-qualitative description with position, sign, element, quality, house
/// placement and motion status (source `kerykeion_point_to_context`).
///
/// ```rust
/// use kerykeion_core::subjects::context::kerykeion_point_to_context;
/// use kerykeion_core::foundation::enums::{Element, Quality, Sign};
/// use kerykeion_core::foundation::models::ChartPoint;
/// use kerykeion_core::foundation::points::PointType;
/// # let point = ChartPoint {
/// #     name: "Sun".to_owned(), quality: Quality::Cardinal, element: Element::Earth,
/// #     sign: Sign::Cap, sign_num: 9, position: 10.81, abs_pos: 280.81,
/// #     emoji: "♑".to_owned(), point_type: PointType::AstrologicalPoint, house: None,
/// #     retrograde: Some(false), speed: Some(1.0195), motion_state: None,
/// #     declination: Some(-23.0), ecliptic_latitude: None, magnitude: None,
/// #     source: None, precision_class: None, ephemeris_coverage_start_jd: None,
/// #     ephemeris_coverage_end_jd: None, source_reviewed: None, near_point: None,
/// #     orb: None, aspect: None, longitude: None, latitude: None, degree: None,
/// #     gauquelin_sector: None, azimuth: None, altitude_above_horizon: None,
/// #     is_out_of_bounds: None, decan_number: None, decan_ruler: None,
/// #     term_ruler: None, essential_dignity: None, dignity_score: None,
/// #     nakshatra: None, nakshatra_number: None, nakshatra_pada: None,
/// #     nakshatra_lord: None,
/// # };
/// let xml = kerykeion_point_to_context(&point);
/// assert!(xml.starts_with(r#"<point name="Sun" position="10.81" sign="Capricorn""#));
/// ```
pub fn kerykeion_point_to_context(point: &ChartPoint) -> String {
    point_fields_to_context(point.into())
}

/// Render the supplied typed point fields with the canonical XML formatter.
/// Positions are degrees; omitted optional fields remain absent. The view does
/// not require unrelated glyph, point-kind or analytical model fields.
pub fn point_fields_to_context(point: PointContext<'_>) -> String {
    let mut attrs = Attrs::new();
    attrs
        .set("name", point.name)
        .set(
            "position",
            format_degrees_below_bound(point.position, 30.0, 2),
        )
        .set("sign", sign_full_name(point.sign.code()))
        .set("abs_pos", format_absolute_degrees(point.abs_pos, 2))
        .set("quality", quality_name(point.quality))
        .set("element", element_name(point.element));
    if let Some(house) = point.house {
        attrs.set("house", house.as_str().replace('_', " "));
    }
    if let Some(retrograde) = point.retrograde {
        attrs.set("motion", if retrograde { "retrograde" } else { "direct" });
    }
    if let Some(speed) = point.speed {
        attrs.set("speed", Fixed(speed).with_decimals(4));
    }
    if let Some(declination) = point.declination {
        attrs.set("declination", Fixed(declination).with_decimals(2));
    }
    attrs.set_opt("source", point.source);
    attrs.set_opt("precision_class", point.precision_class);
    self_closing("point", &attrs)
}

/// Transform a [`LunarPhase`] into an XML `<lunar_phase />` element
/// (source `lunar_phase_to_context`).
///
/// All four attributes are always present; `degrees_between` renders `:.2f`
/// (source example:
/// `<lunar_phase name="Waning Gibbous" phase="20" degrees_between="254.32" emoji="🌖" />`).
pub fn lunar_phase_to_context(lunar_phase: &LunarPhase) -> String {
    lunar_fields_to_context(LunarContext {
        name: lunar_phase.moon_phase_name.as_str(),
        phase: lunar_phase.moon_phase,
        degrees_between: lunar_phase.degrees_between_s_m,
        emoji: lunar_phase.moon_emoji.as_str(),
    })
}

/// Render the four supplied lunar fields without deriving unused phase metadata.
/// The name, day and glyph are retained; separation renders to two decimal places.
pub fn lunar_fields_to_context(lunar: LunarContext<'_>) -> String {
    let mut attrs = Attrs::new();
    attrs
        .set("name", lunar.name)
        .set("phase", lunar.phase.to_string())
        .set(
            "degrees_between",
            Fixed(lunar.degrees_between).with_decimals(2),
        )
        .set("emoji", lunar.emoji);
    self_closing("lunar_phase", &attrs)
}

/// Transform an [`Aspect`] into an XML `<aspect />` element.
///
/// Natal charts use `p1`/`p2` plus the movement verdict; synastry/dual
/// charts name both owners, with the second owner rewritten to `"Transit"`
/// on transit charts (source `aspect_to_context`).
pub fn aspect_to_context(aspect: &Aspect, is_synastry: bool, is_transit: bool) -> String {
    let mut attrs = Attrs::new();
    if is_synastry {
        let p2_owner = if is_transit {
            "Transit"
        } else {
            aspect.p2_owner.as_str()
        };
        attrs
            .set("type", &aspect.aspect)
            .set("p1_name", &aspect.p1_name)
            .set("p1_owner", &aspect.p1_owner)
            .set("p2_name", &aspect.p2_name)
            .set("p2_owner", p2_owner)
            .set("orb", Fixed(aspect.orbit).with_decimals(2))
            .set("angle", aspect.aspect_degrees.to_string());
    } else {
        attrs
            .set("type", &aspect.aspect)
            .set("p1", &aspect.p1_name)
            .set("p2", &aspect.p2_name)
            .set("orb", Fixed(aspect.orbit).with_decimals(2))
            .set("angle", aspect.aspect_degrees.to_string())
            .set("movement", aspect.aspect_movement.as_str().to_lowercase());
    }
    self_closing("aspect", &attrs)
}

/// Transform a [`PointInHouse`] into an XML `<point_in_house />` element.
///
/// When `is_transit` is set, any owner equal to `transit_subject_name` is
/// rewritten to `"Transit"`, matching the section-header substitution so the
/// same entity never appears under two names. House and sign labels retain
/// caller text, including canonical `First_House` names, without humanization.
/// The `projected_house`,
/// `projected_house_number` and `projected_house_owner` attributes are always
/// present; `owner_house` / `owner_house_number` are omitted when the point
/// has no owner house.
pub fn point_in_house_to_context(
    point_in_house: &PointInHouse,
    is_transit: bool,
    transit_subject_name: Option<&str>,
) -> String {
    let owner = |name: &str| -> String {
        if is_transit && transit_subject_name == Some(name) {
            "Transit".to_owned()
        } else {
            name.to_owned()
        }
    };
    let mut attrs = Attrs::new();
    attrs
        .set("point_name", point_in_house.point_name.clone())
        .set("point_owner", owner(&point_in_house.point_owner_name))
        .set(
            "degree",
            format_degrees_below_bound(point_in_house.point_degree, 30.0, 2),
        )
        .set("sign", point_in_house.point_sign.as_str());
    if let Some(house) = &point_in_house.point_owner_house_name
        && !house.is_empty()
    {
        attrs.set("owner_house", house.as_str());
    }
    if let Some(number) = point_in_house.point_owner_house_number {
        attrs.set("owner_house_number", number.to_string());
    }
    attrs
        .set(
            "projected_house",
            point_in_house.projected_house_name.as_str(),
        )
        .set(
            "projected_house_number",
            point_in_house.projected_house_number.to_string(),
        )
        .set(
            "projected_house_owner",
            owner(&point_in_house.projected_house_owner_name),
        );
    self_closing("point_in_house", &attrs)
}

/// Transform a [`HouseComparison`] into an XML `<house_overlay>` element.
///
/// Bidirectional house overlay analysis; on transit charts the transit role
/// (always the second subject) is rewritten to `"Transit"` in section
/// headers and per-point owners alike (source
/// `house_comparison_to_context`). The four sections render in source order
/// (`first_points_in_second`, `second_points_in_first`,
/// `first_cusps_in_second`, `second_cusps_in_first`), each omitted entirely
/// when its list is empty.
pub fn house_comparison_to_context(house_comparison: &HouseComparison, is_transit: bool) -> String {
    composition::houses(house_comparison, is_transit)
}

/// Transform an [`ElementDistribution`] into an XML
/// `<element_distribution />` element (source
/// `element_distribution_to_context`).
///
/// Integer `N%` rendering, e.g.
/// `<element_distribution fire="25%" earth="20%" air="30%" water="25%" />`.
pub fn element_distribution_to_context(distribution: &ElementDistribution) -> String {
    chart_views::distribution(Some(distribution), None)
}

/// Transform a [`QualityDistribution`] into an XML `<quality_distribution />`
/// element (source `quality_distribution_to_context`).
///
/// Integer `N%` rendering, e.g.
/// `<quality_distribution cardinal="33%" fixed="40%" mutable="27%" />`.
pub fn quality_distribution_to_context(distribution: &QualityDistribution) -> String {
    chart_views::distribution(None, Some(distribution))
}

/// Admit and render lossless stored percentage metadata through the live policy.
/// Plain integer percentages retain their exact arbitrary precision; no factory,
/// allocator or typed model is constructed and no total is recalculated.
///
/// # Errors
/// Returns the same complete distribution field failures or checked float error.
pub fn stored_distribution_to_context(
    name: &str,
    document: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<String> {
    let prepared =
        crate::foundation::model_validation::document::distribution_from_raw_model_document(
            name, document,
        )?;
    let elements = crate::foundation::model_validation::document::distribution_model_kind(name)
        .ok_or_else(|| {
            crate::KerykeionError::InternalError(
                "admitted distribution declaration disappeared".into(),
            )
        })?;
    Ok(chart_views::distribution_stored(&prepared, elements))
}

/// Admit a stored single/dual chart and render its supplied metadata losslessly.
/// The complete chart declaration and canonical subject readers retain ownership
/// of field errors, defaults and class selection. Borrowed distribution operands
/// reach the existing chart and percentage policies without an i64 projection,
/// a chart calculation or a substitute typed chart. Other fields keep their
/// existing checked typed domains in the field owner shared with reports and SVG.
///
/// # Errors
/// Returns the same ordered chart/child validation errors or checked scalar,
/// subject and declaration failures from the existing model readers.
pub fn stored_chart_to_context(
    name: &str,
    document: &crate::foundation::json::Value,
) -> crate::foundation::error::Result<String> {
    let prepared =
        crate::subjects::chart_data::StoredChartDocument::from_model_document(name, document)?;
    Ok(chart_views::stored_chart(&prepared))
}

// ---------------------------------------------------------------------------
// Subject charts
// ---------------------------------------------------------------------------

/// Transform a [`Subject`] into a comprehensive XML `<chart>` element.
///
/// Complete description with metadata, planetary positions, house cusps and
/// lunar phase (source `astrological_subject_to_context`). Always renders the
/// natal `<birth_data>` form: the `<transit_data>` form is used internally
/// for the second subject of a transit chart (see
/// [`dual_chart_data_to_context`], which routes through the shared renderer
/// with the transit flag set).
///
/// The `<planets>` section follows the subject's own active points while
/// `<axes>` always shows the horizon, meridian, Vertex pair and both lunar
/// nodes; an `East_Point` active entry appears in neither, exactly like the
/// source. The `<active_midpoints>` section renders the subject's own
/// `active_midpoints` field (present only when non-empty, like the source
/// branch over `getattr(subject, "active_midpoints", None) or []`) — see
/// [`subject_with_midpoints_to_context`] for separately computed midpoint
/// points.
pub fn astrological_subject_to_context(subject: &Subject) -> String {
    subject_with_midpoints_to_context(subject, &subject.active_midpoints)
}

/// Transform a [`Subject`] with separately computed midpoint points into an
/// XML `<chart>` element.
///
/// Same as [`astrological_subject_to_context`], plus an
/// `<active_midpoints>` section rendered from `midpoints` instead of the
/// subject's own field (the pin has no such second entry point: it always
/// reads `subject.active_midpoints`, so this is a Rust-side convenience for
/// callers holding separately computed points — pass the output of
/// [`MidpointFactory::compute_active_midpoint_points`](crate::analysis::midpoints::MidpointFactory::compute_active_midpoint_points)
/// here).
pub fn subject_with_midpoints_to_context(subject: &Subject, midpoints: &[ChartPoint]) -> String {
    subject_chart_context(subject, false, midpoints)
}

/// Shared subject renderer with the transit-data flag.
fn subject_chart_context(
    subject: &Subject,
    is_transit_subject: bool,
    midpoints: &[ChartPoint],
) -> String {
    chart_views::subject(
        chart_views::Model::Subject(subject, Some(midpoints)),
        is_transit_subject,
    )
}

/// Transform a [`CompositeSubject`] into an XML `<chart>` element.
///
/// The composite branch emits a `<composite_info>` header naming the actual
/// parents, requested anchor and resulting frame rather than a `<birth_data>`
/// block. Both midpoint and Davison charts read points, cusps and inherited
/// fields from their single [`CompositeSubject::subject`] base. Supplied
/// optional metadata is neither replaced by parent fields nor used to recast
/// the chart (source `astrological_subject_to_context` composite branch).
pub fn composite_subject_to_context(subject: &CompositeSubject) -> String {
    chart_views::subject(chart_views::Model::Composite(subject), false)
}

/// Transform a [`ReturnSubject`] into an XML `<chart>` element.
///
/// The return chart is a sibling of the natal subject, not a subclass, and
/// lacks split year/month/day fields. When longitude, latitude and its local
/// ISO string are present, the `<birth_data>` block partitions the stored text
/// exactly like the source `PlanetReturnModel` branch; otherwise it is omitted.
/// Nullable city/nation/timezone attributes stay omitted, with no date or place
/// inferred. A `<return_info>` header always retains the explicit return kind.
pub fn return_subject_to_context(subject: &ReturnSubject) -> String {
    chart_views::subject(chart_views::Model::Return(subject), false)
}

/// Borrow a canonical subject class without flattening its identity or fields.
///
/// The referenced native model owns validation and storage. This view neither
/// copies a subject nor infers its class from chart labels or optional metadata.
#[derive(Clone, Copy)]
pub enum ChartSubject<'a> {
    /// A dated natal/event subject.
    Subject(&'a Subject),
    /// A midpoint or Davison composite with its original parents and provenance.
    Composite(&'a CompositeSubject),
    /// A planetary return with its explicit return kind.
    Return(&'a ReturnSubject),
}

impl<'a> From<ChartSubjectRef<'a>> for ChartSubject<'a> {
    /// Borrow the same canonical owner without inferring a class from fields.
    fn from(value: ChartSubjectRef<'a>) -> Self {
        match value {
            ChartSubjectRef::Dated(v) => Self::Subject(v),
            ChartSubjectRef::Composite(v) => Self::Composite(v),
            ChartSubjectRef::Return(v) => Self::Return(v),
        }
    }
}

impl<'a> ChartSubject<'a> {
    /// Select the existing borrowed field adapter for this admitted model class.
    fn model(self) -> chart_views::Model<'a> {
        match self {
            Self::Subject(value) => chart_views::Model::Subject(value, None),
            Self::Composite(value) => chart_views::Model::Composite(value),
            Self::Return(value) => chart_views::Model::Return(value),
        }
    }
}

/// Render a supplied canonical subject with the requested birth/transit role.
/// The subject class and all fields remain owned by the caller's typed model;
/// the same section renderer handles dated, composite and return subjects.
pub fn chart_subject_to_context(subject: ChartSubject<'_>, is_transit_subject: bool) -> String {
    chart_views::subject(subject.model(), is_transit_subject)
}

/// Render a single chart using its admitted canonical subject's live fields.
///
/// The same chart policy reads supplied analyses/configuration from the original
/// chart and the original subject through its existing class adapter. No model
/// dump, geometry, chart construction or subject-class inference runs here.
pub fn single_chart_data_with_subject_to_context<S>(
    chart: &SingleChartData<S>,
    subject: ChartSubject<'_>,
) -> String {
    chart_views::single_document(chart, subject.model())
}

/// Render a dual chart while retaining each admitted canonical subject class.
///
/// The caller's model reader owns the first/second union restrictions. Borrowed
/// fields feed the same section/role/transit policy; no copied subject or second
/// serializer is introduced. The native default chart types remain unchanged.
pub fn dual_chart_data_with_subjects_to_context<F, S>(
    chart: &DualChartData<F, S>,
    first: ChartSubject<'_>,
    second: ChartSubject<'_>,
) -> String {
    chart_views::dual_document(chart, first.model(), second.model())
}

// ---------------------------------------------------------------------------
// Chart-data converters
// ---------------------------------------------------------------------------

/// Transform a [`SingleChartData`] into an XML `<chart_analysis>` element
/// (source `single_chart_data_to_context`).
///
/// Section order is fixed: indented subject `<chart>`, element and quality
/// distributions, the `<aspects>` block in natal form (omitted when there are
/// no aspects), then the active-points / active-aspects lines.
pub fn single_chart_data_to_context(chart_data: &SingleChartData) -> String {
    chart_views::chart(chart_views::Model::Single(chart_data), false)
}

/// Transform a [`DualChartData`] into an XML `<chart_analysis>` element.
///
/// In a transit chart the transit role is always the second subject: its
/// real name is rewritten to `"Transit"` in section headers and per-point
/// owners so the same entity never appears under two names, its wrapper tag
/// is `<transit_subject>` (not `<second_subject>`), and its chart block uses
/// the `<transit_data>` form (source `dual_chart_data_to_context`). The relationship
/// score carries no `max` attribute — the score is an open-ended additive
/// sum, so value/max would read over 100%; the description conveys the level
/// (source `dual_chart_data_to_context`).
pub fn dual_chart_data_to_context(chart_data: &DualChartData) -> String {
    chart_views::chart(chart_views::Model::Dual(chart_data), true)
}

// ---------------------------------------------------------------------------
// Transit converters
// ---------------------------------------------------------------------------

/// Transform a [`TransitMoment`] into an XML `<transit_moment>` element
/// (source `transit_moment_to_context`).
///
/// A moment with no aspects self-closes with `aspects="0"`; a populated
/// moment nests an `<aspects count="N">` block whose entries use the
/// synastry/transit aspect form.
pub fn transit_moment_to_context(transit: &TransitMoment) -> String {
    chart_views::moment(transit)
}

/// Transform a [`TransitsRange`] into an XML `<transit_analysis>` element
/// (source `transits_time_range_to_context`).
///
/// The header carries `moments` (always), `subject` (omitted without a natal
/// subject), and `from_date`/`to_date` from the first/last series dates
/// (omitted without dates).
pub fn transits_time_range_to_context(transits: &TransitsRange) -> String {
    chart_views::range(transits)
}

// ---------------------------------------------------------------------------
// Moon-phase overview converter
// ---------------------------------------------------------------------------

/// Transform a [`MoonPhaseOverview`] into an XML `<moon_phase_overview>`
/// element.
///
/// Comprehensive lunar phase, Sun info and location context; every
/// optional/`None` field is omitted (source `moon_phase_overview_to_context`).
pub fn moon_phase_overview_to_context(overview: &MoonPhaseOverview) -> String {
    moon_overview::native(overview)
}

/// Render canonical overview fields with supplied datetime/duration values.
/// The input view only supplies typed fields; the existing predictive renderer
/// owns every XML section, omission, ordering and display rule.
pub fn moon_fields_to_context(overview: MoonContext<'_>) -> String {
    moon_overview::supplied(overview)
}

/// Render an admitted stored Moon overview through the same XML policy.
/// Exact integer metadata remains borrowed. Shared temporal primitives provide
/// datetime isoformat and duration labels; no field, event or observation is
/// calculated or admitted through a second model.
///
/// # Errors
/// Returns a checked primitive projection failure before the infallible native
/// formatting policy runs. Canonical field admission remains with the document.
pub fn stored_moon_overview_to_context(
    overview: &crate::sky::moon_phase::StoredMoonOverviewDocument,
) -> crate::foundation::error::Result<String> {
    moon_overview::stored(overview.document())
}

// ---------------------------------------------------------------------------
// Predictive-astrology model converters
// ---------------------------------------------------------------------------

/// Transform a [`SolarArcResult`] into an XML `<solar_arc_analysis>`
/// element.
///
/// Solar-arc value, all directed-point positions and every directed-to-natal
/// aspect (source `solar_arc_to_context`). The `<directed_points>` and
/// `<directed_natal_aspects>` sections are omitted when empty; `sign_changed`
/// renders lowercase (`str(bool).lower()`).
pub fn solar_arc_to_context(model: &SolarArcResult) -> String {
    let mut root_attrs = Attrs::new();
    root_attrs
        .set("natal", model.natal_name.clone())
        .set("target", model.target_iso_utc_datetime.clone())
        .set("arc", format!("{:.4}", model.solar_arc));
    let mut lines = vec![open_tag("solar_arc_analysis", &root_attrs)];

    if !model.directed_points.is_empty() {
        let mut points_attrs = Attrs::new();
        points_attrs.set("count", model.directed_points.len().to_string());
        lines.push(format!("  {}", open_tag("directed_points", &points_attrs)));
        for point in &model.directed_points {
            let mut point_attrs = Attrs::new();
            point_attrs
                .set("name", point.name.clone())
                .set("natal_sign", sign_full_name(&point.natal_sign))
                .set("directed_sign", sign_full_name(&point.directed_sign))
                .set("natal_pos", format_absolute_degrees(point.natal_abs_pos, 2))
                .set(
                    "directed_pos",
                    format_absolute_degrees(point.directed_abs_pos, 2),
                )
                .set(
                    "position",
                    format_degrees_below_bound(point.directed_position, 30.0, 2),
                )
                .set("sign_changed", point.sign_changed.to_string());
            lines.push(format!("    {}", self_closing("point", &point_attrs)));
        }
        lines.push(format!("  {}", close_tag("directed_points")));
    }

    if !model.directed_to_natal_aspects.is_empty() {
        let mut aspects_attrs = Attrs::new();
        aspects_attrs.set("count", model.directed_to_natal_aspects.len().to_string());
        lines.push(format!(
            "  {}",
            open_tag("directed_natal_aspects", &aspects_attrs)
        ));
        for aspect in &model.directed_to_natal_aspects {
            let mut aspect_attrs = Attrs::new();
            aspect_attrs
                .set("directed", aspect.directed_point.clone())
                .set("natal", aspect.natal_point.clone())
                .set("type", aspect.aspect.clone())
                .set("degrees", aspect.aspect_degrees.to_string())
                .set("orb", format!("{:.2}", aspect.orb));
            lines.push(format!("    {}", self_closing("aspect", &aspect_attrs)));
        }
        lines.push(format!("  {}", close_tag("directed_natal_aspects")));
    }

    lines.push(close_tag("solar_arc_analysis"));
    lines.join("\n")
}

/// Transform a midpoint slice into an XML `<midpoints_analysis>` element.
///
/// Pair, longitude, sign/position, 90° modulus and any third-point
/// activations per midpoint (source `midpoints_to_context`).
///
/// ```rust
/// use kerykeion_core::subjects::context::midpoints_to_context;
/// assert_eq!(
///     midpoints_to_context(&[]),
///     "<midpoints_analysis count=\"0\" activated=\"0\">\n</midpoints_analysis>"
/// );
/// ```
pub fn midpoints_to_context(midpoints: &[Midpoint]) -> String {
    let activated = midpoints
        .iter()
        .filter(|midpoint| !midpoint.aspects_to_midpoint.is_empty())
        .count();
    let mut root_attrs = Attrs::new();
    root_attrs
        .set("count", midpoints.len().to_string())
        .set("activated", activated.to_string());
    let mut lines = vec![open_tag("midpoints_analysis", &root_attrs)];

    for midpoint in midpoints {
        let mut midpoint_attrs = Attrs::new();
        midpoint_attrs
            .set("pair", format!("{}/{}", midpoint.point_a, midpoint.point_b))
            .set(
                "abs_pos",
                format_absolute_degrees(midpoint.midpoint_abs_pos, 2),
            )
            .set("sign", sign_full_name(&midpoint.midpoint_sign))
            .set(
                "position",
                format_degrees_below_bound(midpoint.midpoint_position, 30.0, 2),
            )
            .set("modulus_90", format!("{:.2}", midpoint.midpoint_modulus_90));
        if midpoint.aspects_to_midpoint.is_empty() {
            lines.push(format!("  {}", self_closing("midpoint", &midpoint_attrs)));
        } else {
            lines.push(format!("  {}", open_tag("midpoint", &midpoint_attrs)));
            for activation in &midpoint.aspects_to_midpoint {
                let mut activation_attrs = Attrs::new();
                activation_attrs
                    .set("point", activation.point_name.clone())
                    .set("aspect", activation.aspect.clone())
                    .set("degrees", activation.aspect_degrees.to_string())
                    .set("orb", format!("{:.2}", activation.orb));
                lines.push(format!(
                    "    {}",
                    self_closing("activation", &activation_attrs)
                ));
            }
            lines.push(format!("  {}", close_tag("midpoint")));
        }
    }

    lines.push(close_tag("midpoints_analysis"));
    lines.join("\n")
}

// ---------------------------------------------------------------------------
// Main dispatcher
// ---------------------------------------------------------------------------

/// Any model the context serializer accepts (source `to_context` input
/// union).
///
/// Midpoints travel as an explicit slice: the Python dispatcher routes a
/// non-empty `list[MidpointModel]` to `midpoints_to_context`, and an empty
/// slice is that explicit empty-midpoints entry point.
pub enum ContextValue<'a> {
    /// A single chart point.
    Point(&'a ChartPoint),
    /// A lunar-phase summary.
    LunarPhase(&'a LunarPhase),
    /// A natal/event subject (natal `<birth_data>` form).
    Subject(&'a Subject),
    /// A composite relationship chart.
    Composite(&'a CompositeSubject),
    /// A planetary return chart.
    Return(&'a ReturnSubject),
    /// A single aspect (natal form).
    Aspect(&'a Aspect),
    /// A single-chart analysis.
    SingleChartData(&'a SingleChartData),
    /// A dual-chart analysis.
    DualChartData(&'a DualChartData),
    /// Single analysis retaining its actual dated, composite or return class.
    CanonicalSingleChartData(&'a SingleChartData<AnySubject>),
    /// Dual analysis retaining each admitted canonical subject class separately.
    CanonicalDualChartData(&'a DualChartData<AnySubject, AnySubject>),
    /// An elemental temperament.
    ElementDistribution(&'a ElementDistribution),
    /// A modality temperament.
    QualityDistribution(&'a QualityDistribution),
    /// One transit snapshot.
    TransitMoment(&'a TransitMoment),
    /// A transit-moment series.
    TransitsRange(&'a TransitsRange),
    /// One point-in-house placement (non-transit spelling; the transit
    /// rewrite applies only through chart-data paths).
    PointInHouse(&'a PointInHouse),
    /// A bidirectional house comparison (non-transit spelling; the transit
    /// rewrite applies only through chart-data paths).
    HouseComparison(&'a HouseComparison),
    /// A lunar-phase overview.
    MoonPhaseOverview(&'a MoonPhaseOverview),
    /// A solar-arc result.
    SolarArc(&'a SolarArcResult),
    /// A midpoint set.
    Midpoints(&'a [Midpoint]),
}

/// Convert any supported model to its XML context representation.
///
/// Automatically routes to the matching converter (source `to_context`).
/// The Python `TypeError` arms have no analogue: Rust's type system only
/// admits supported inputs, and an empty [`ContextValue::Midpoints`] slice
/// serializes as the explicit zero-count analysis.
///
/// ```rust
/// use kerykeion_core::subjects::chart_data::ElementDistribution;
/// use kerykeion_core::subjects::context::{ContextValue, to_context};
/// # let distribution = ElementDistribution {
/// #     fire: 3.0, earth: 3.0, air: 2.0, water: 2.0,
/// #     fire_percentage: 30, earth_percentage: 30, air_percentage: 20, water_percentage: 20,
/// # };
/// let xml = to_context(ContextValue::ElementDistribution(&distribution));
/// assert_eq!(xml, r#"<element_distribution fire="30%" earth="30%" air="20%" water="20%" />"#);
/// ```
pub fn to_context(model: ContextValue<'_>) -> String {
    match model {
        ContextValue::Point(value) => kerykeion_point_to_context(value),
        ContextValue::LunarPhase(value) => lunar_phase_to_context(value),
        ContextValue::Subject(value) => astrological_subject_to_context(value),
        ContextValue::Composite(value) => composite_subject_to_context(value),
        ContextValue::Return(value) => return_subject_to_context(value),
        ContextValue::Aspect(value) => aspect_to_context(value, false, false),
        ContextValue::SingleChartData(value) => single_chart_data_to_context(value),
        ContextValue::DualChartData(value) => dual_chart_data_to_context(value),
        ContextValue::CanonicalSingleChartData(value) => {
            single_chart_data_with_subject_to_context(value, value.subject.as_ref().into())
        }
        ContextValue::CanonicalDualChartData(value) => dual_chart_data_with_subjects_to_context(
            value,
            value.first_subject.as_ref().into(),
            value.second_subject.as_ref().into(),
        ),
        ContextValue::ElementDistribution(value) => element_distribution_to_context(value),
        ContextValue::QualityDistribution(value) => quality_distribution_to_context(value),
        ContextValue::TransitMoment(value) => transit_moment_to_context(value),
        ContextValue::TransitsRange(value) => transits_time_range_to_context(value),
        ContextValue::PointInHouse(value) => point_in_house_to_context(value, false, None),
        ContextValue::HouseComparison(value) => house_comparison_to_context(value, false),
        ContextValue::MoonPhaseOverview(value) => moon_phase_overview_to_context(value),
        ContextValue::SolarArc(value) => solar_arc_to_context(value),
        ContextValue::Midpoints(value) => midpoints_to_context(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::enums::HouseName;
    use crate::foundation::enums::Sign;
    use crate::foundation::points::{LunarPhaseEmoji, LunarPhaseName, MotionState, PointType};

    fn sample_point() -> ChartPoint {
        ChartPoint {
            name: "Sun".to_owned(),
            quality: Quality::Cardinal,
            element: Element::Earth,
            sign: Sign::Cap,
            sign_num: 9,
            position: 10.81,
            abs_pos: 280.81,
            emoji: "♑".to_owned(),
            point_type: PointType::AstrologicalPoint,
            house: Some(HouseName::FirstHouse),
            retrograde: Some(false),
            speed: Some(1.0195),
            motion_state: Some(MotionState::Average),
            declination: Some(-23.0),
            ecliptic_latitude: None,
            magnitude: None,
            source: None,
            precision_class: None,
            ephemeris_coverage_start_jd: None,
            ephemeris_coverage_end_jd: None,
            source_reviewed: None,
            near_point: None,
            orb: None,
            aspect: None,
            longitude: None,
            latitude: None,
            degree: None,
            gauquelin_sector: None,
            azimuth: None,
            altitude_above_horizon: None,
            is_out_of_bounds: None,
            decan_number: None,
            decan_ruler: None,
            term_ruler: None,
            essential_dignity: None,
            dignity_score: None,
            nakshatra: None,
            nakshatra_number: None,
            nakshatra_pada: None,
            nakshatra_lord: None,
        }
    }

    #[test]
    fn quote_attr_branches_match_python() {
        // Plain values take double quotes.
        assert_eq!(quote_attr("Rome"), "\"Rome\"");
        // A double quote (without a single quote) takes single quotes.
        assert_eq!(quote_attr("say \"hi\""), "'say \"hi\"'");
        // Both quote kinds: double quotes with &quot; escapes.
        assert_eq!(quote_attr("a'b\"c"), "\"a'b&quot;c\"");
        // Control escapes mirror quoteattr's entity table.
        assert_eq!(quote_attr("a\tb\nc\rd"), "\"a&#9;b&#10;c&#13;d\"");
        // Markup is escaped before quoting.
        assert_eq!(quote_attr("a<b>&"), "\"a&lt;b&gt;&amp;\"");
        // Illegal controls are stripped first.
        assert_eq!(quote_attr("a\x01b\x7fc"), "\"abc\"");
    }

    #[test]
    fn text_escapes_markup_but_keeps_quotes() {
        assert_eq!(xml_text("a<b>&\"c\""), "a&lt;b&gt;&amp;\"c\"");
        assert_eq!(xml_text("plain"), "plain");
    }

    #[test]
    fn point_renders_source_example() {
        // Docstring example from the source kerykeion_point_to_context.
        assert_eq!(
            kerykeion_point_to_context(&sample_point()),
            "<point name=\"Sun\" position=\"10.81\" sign=\"Capricorn\" abs_pos=\"280.81\" \
             quality=\"Cardinal\" element=\"Earth\" house=\"First House\" motion=\"direct\" \
             speed=\"1.0195\" declination=\"-23.00\" />"
        );
    }

    #[test]
    fn point_omits_absent_optionals() {
        let mut point = sample_point();
        point.house = None;
        point.retrograde = None;
        point.speed = None;
        point.declination = None;
        assert_eq!(
            kerykeion_point_to_context(&point),
            "<point name=\"Sun\" position=\"10.81\" sign=\"Capricorn\" abs_pos=\"280.81\" \
             quality=\"Cardinal\" element=\"Earth\" />"
        );
    }

    #[test]
    fn point_reports_retrograde_and_provenance() {
        let mut point = sample_point();
        point.retrograde = Some(true);
        point.source = Some("Swiss".to_owned());
        point.precision_class = Some("ephemeris".to_owned());
        let xml = kerykeion_point_to_context(&point);
        assert!(xml.contains("motion=\"retrograde\""));
        assert!(xml.contains("source=\"Swiss\""));
        assert!(xml.contains("precision_class=\"ephemeris\""));
    }

    #[test]
    fn lunar_phase_renders_source_example() {
        let phase = LunarPhase {
            degrees_between_s_m: 254.32,
            moon_phase: 20,
            moon_emoji: LunarPhaseEmoji::WaningGibbous,
            moon_phase_name: LunarPhaseName::WaningGibbous,
            major_phase: LunarPhaseName::FullMoon,
            stage: crate::foundation::points::LunarPhaseStage::Waning,
        };
        assert_eq!(
            lunar_phase_to_context(&phase),
            "<lunar_phase name=\"Waning Gibbous\" phase=\"20\" degrees_between=\"254.32\" emoji=\"🌖\" />"
        );
    }

    #[test]
    fn aspect_natal_carries_movement() {
        let aspect = Aspect {
            p1_name: "Mercury".to_owned(),
            p1_owner: "Karl".to_owned(),
            p1_abs_pos: 100.0,
            p2_name: "Saturn".to_owned(),
            p2_owner: "Karl".to_owned(),
            p2_abs_pos: 110.02,
            aspect: "conjunction".to_owned(),
            orbit: 10.02,
            aspect_degrees: 0,
            diff: 10.02,
            p1: 2,
            p2: 6,
            p1_speed: 1.0,
            p2_speed: 0.05,
            aspect_movement: crate::analysis::aspects::AspectMovement::Applying,
        };
        assert_eq!(
            aspect_to_context(&aspect, false, false),
            "<aspect type=\"conjunction\" p1=\"Mercury\" p2=\"Saturn\" orb=\"10.02\" angle=\"0\" \
             movement=\"applying\" />"
        );
        assert_eq!(
            aspect_to_context(&aspect, true, false),
            "<aspect type=\"conjunction\" p1_name=\"Mercury\" p1_owner=\"Karl\" p2_name=\"Saturn\" \
             p2_owner=\"Karl\" orb=\"10.02\" angle=\"0\" />"
        );
        assert_eq!(
            aspect_to_context(&aspect, true, true),
            "<aspect type=\"conjunction\" p1_name=\"Mercury\" p1_owner=\"Karl\" p2_name=\"Saturn\" \
             p2_owner=\"Transit\" orb=\"10.02\" angle=\"0\" />"
        );
    }

    #[test]
    fn midpoints_empty_is_explicit_entry_point() {
        assert_eq!(
            midpoints_to_context(&[]),
            "<midpoints_analysis count=\"0\" activated=\"0\">\n</midpoints_analysis>"
        );
    }

    #[test]
    fn python_float_matches_str_float() {
        assert_eq!(python_float(8.0), "8.0");
        assert_eq!(python_float(0.0), "0.0");
        assert_eq!(python_float(10.02), "10.02");
        assert_eq!(python_float(f64::NAN), "nan");
        assert_eq!(python_float(f64::INFINITY), "inf");
    }

    #[test]
    fn transit_moment_empty_self_closes() {
        let moment = TransitMoment {
            date: "2026-01-01T00:00:00Z".to_owned(),
            aspects: vec![],
            subject: None,
        };
        assert_eq!(
            transit_moment_to_context(&moment),
            "<transit_moment date=\"2026-01-01T00:00:00Z\" aspects=\"0\" />"
        );
    }
}
