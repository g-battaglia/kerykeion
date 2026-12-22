//! Internal charts dual implementation.

use super::wheel::aspect_primitives::ArithmeticError;
use super::wheel::{circles as circle, houses as house, layers, planets as planet};

use super::{
    ChartPoint, ChartPointTag, ChartType, DualPointSetting, IndicatorTag, MotionState, Result,
    SINGLE_WHEEL_THIRD_CIRCLE, classic_house_sectors,
};

/// Whether a chart type renders two concentric wheels.
///
/// Port of `utils.DOUBLE_CHART_TYPES`: Synastry, Transit, DualReturnChart
/// and Progression. All four dual types plus the Natal, Composite and
/// SingleReturnChart single wheels construct in [`ChartDrawer::new`](crate::rendering::charts::ChartDrawer::new).
/// The constructor rejects incomplete data such as a composite wheel
/// without parent metadata.
pub fn is_dual_chart_type(chart_type: ChartType) -> bool {
    matches!(
        chart_type,
        ChartType::Synastry
            | ChartType::Transit
            | ChartType::DualReturnChart
            | ChartType::Progression
    )
}

/// Source spelling of a motion state for the `kr:motionstate` attribute.
///
/// The subject models serialize [`MotionState`] with these snake-case
/// literals (`"stationary_retrograde"`, ...), which is what the chart
/// metadata echoes.
pub fn motion_state_name(state: MotionState) -> &'static str {
    match state {
        MotionState::Retrograde => "retrograde",
        MotionState::Stationary => "stationary",
        MotionState::StationaryRetrograde => "stationary_retrograde",
        MotionState::StationaryDirect => "stationary_direct",
        MotionState::Slow => "slow",
        MotionState::Average => "average",
        MotionState::Fast => "fast",
    }
}

/// Station mark drawn at the foot of a stopping point's glyph.
///
/// Port of `utils.STATION_LABELS`: only a body resolving its turn
/// (`stationary_retrograde`/`stationary_direct`) takes the motion-state spot,
/// and only when the caller opts into motion-state marks; anything else
/// (including bare `stationary`, which the source dict likewise misses, and
/// plain retrograde, which keeps its ℞) yields `None`.
pub fn station_label(state: MotionState) -> Option<&'static str> {
    match state {
        MotionState::StationaryRetrograde => Some("SR"),
        MotionState::StationaryDirect => Some("SD"),
        _ => None,
    }
}

/// The `kr:` attributes describing a point's physical state.
///
/// Emitted only when the model actually carries the value: silence means
/// "this chart does not compute it", which differs from zero or false, and
/// `kr:oob` appears only when the body *is* out of bounds, matching
/// `kr:retrograde`. Numeric values are rounded to the precision each
/// quantity is read at (speed 6, declination 4, magnitude 2, orb 4).
///
/// This is the single sentence every point serializer speaks (the pin's
/// uniformity rule: an attribute only two of them emitted would be worse
/// than one none of them emit): the classic primary ring and the dual
/// inner ring share [`super::generate_dual_point_svg`], the dual outer ring goes
/// through [`draw_dual_secondary_points`], and the modern ring through
/// `draw_single_planet_in_ring`, all splicing this run unchanged.
/// `kr:motionstate` carries the closed 7-value [`MotionState`] vocabulary;
/// the pin reads an open attribute off the point, so an arbitrary upstream
/// string (or an empty one) has no Rust spelling — unrepresentable inputs
/// cannot arise from the typed subject models.
///
/// Port of `svg_metadata.point_state_attributes`. Returns the run with a
/// leading space, ready to splice into a `ChartPoint` tag, or the empty
/// string when the point states nothing.
pub fn point_state_attributes(point: &ChartPoint) -> String {
    physical_state_attributes(&PointPhysicalState {
        motion_state: point.motion_state.map(motion_state_name),
        speed: point.speed.map(StateNumber::Float),
        declination: point.declination.map(StateNumber::Float),
        out_of_bounds: point.is_out_of_bounds.unwrap_or(false),
        magnitude: point.magnitude.map(StateNumber::Float),
        near_point: point.near_point.as_deref(),
        orb: point.orb.map(StateNumber::Float),
    })
}

/// Numeric state metadata, preserving integral versus floating-point spelling.
#[derive(Debug, Clone, Copy)]
pub enum StateNumber {
    /// An integral supplied state value within the ordinary i64 domain.
    Integer(i64),
    /// A binary64 state value in the units of its field.
    Float(f64),
}
impl StateNumber {
    /// Convert a declared numeric length at a mixed floating calculation.
    pub(crate) fn number(self) -> f64 {
        match self {
            Self::Integer(value) => value as f64,
            Self::Float(value) => value,
        }
    }
    /// Preserve integer versus floating lexical origin in SVG attributes.
    pub(crate) fn text(self) -> String {
        match self {
            Self::Integer(value) => value.to_string(),
            Self::Float(value) => super::svg_num(value),
        }
    }
    /// Add typed pixel lengths, keeping integral configuration arithmetic exact.
    pub(crate) fn add(self, other: Self) -> Self {
        match (self, other) {
            (Self::Integer(a), Self::Integer(b)) => Self::Integer(a + b),
            _ => Self::Float(self.number() + other.number()),
        }
    }
    /// Subtract typed pixel lengths before any trigonometric conversion.
    pub(crate) fn subtract(self, other: Self) -> Self {
        match (self, other) {
            (Self::Integer(a), Self::Integer(b)) => Self::Integer(a - b),
            _ => Self::Float(self.number() - other.number()),
        }
    }

    fn rounded(self, places: usize) -> String {
        match self {
            Self::Integer(value) => value.to_string(),
            Self::Float(value) => {
                let value = crate::foundation::numbers::round_half_even(value, places);
                crate::foundation::numbers::python_float_repr(value)
            }
        }
    }
}

/// Optional physical fields consumed by the public SVG state formatter.
#[derive(Debug, Default)]
pub struct PointPhysicalState<'a> {
    /// Motion classification, when computed.
    pub motion_state: Option<&'a str>,
    /// Ecliptic speed in degrees per day.
    pub speed: Option<StateNumber>,
    /// Declination in degrees north of the equator.
    pub declination: Option<StateNumber>,
    /// Whether the point is outside the obliquity boundary.
    pub out_of_bounds: bool,
    /// Visual magnitude for a fixed star.
    pub magnitude: Option<StateNumber>,
    /// Nearest point name for discovery results.
    pub near_point: Option<&'a str>,
    /// Discovery separation in degrees.
    pub orb: Option<StateNumber>,
}

/// Format supplied physical fields through the same serializer as chart points.
/// Text is escaped only where the metadata vocabulary requires it; missing
/// values are omitted and the result has one leading space when nonempty.
#[must_use]
pub fn physical_state_attributes(point: &PointPhysicalState<'_>) -> String {
    let mut attributes = Vec::new();
    if let Some(value) = point.motion_state {
        attributes.push(format!("kr:motionstate=\"{value}\""));
    }
    for (name, value, precision) in [
        ("speed", point.speed, 6),
        ("declination", point.declination, 4),
    ] {
        if let Some(value) = value {
            attributes.push(format!("kr:{name}=\"{}\"", value.rounded(precision)));
        }
    }
    if point.out_of_bounds {
        attributes.push("kr:oob=\"true\"".to_owned());
    }
    if let Some(value) = point.magnitude {
        attributes.push(format!("kr:magnitude=\"{}\"", value.rounded(2)));
    }
    if let Some(value) = point.near_point {
        attributes.push(format!(
            "kr:nearpoint=\"{}\"",
            super::escape_svg_text(value)
        ));
    }
    if let Some(value) = point.orb {
        attributes.push(format!("kr:orb=\"{}\"", value.rounded(4)));
    }
    if attributes.is_empty() {
        String::new()
    } else {
        format!(" {}", attributes.join(" "))
    }
}

/// Read the first `kr:{name}="value"` (single or double quotes, independent)
/// from a tag blob.
///
/// Port of the pinned `svg_metadata._attribute` helper: the value must be
/// non-empty and quote-free; absence yields `None`.
pub(super) fn metadata_attribute(blob: &str, name: &str) -> Option<String> {
    let needle = format!("kr:{name}=");
    let bytes = blob.as_bytes();
    let mut from = 0;
    while let Some(pos) = blob[from..].find(&needle) {
        let mut k = from + pos + needle.len();
        if k < bytes.len() && (bytes[k] == b'\'' || bytes[k] == b'"') {
            k += 1;
            let value_start = k;
            while k < bytes.len() && bytes[k] != b'\'' && bytes[k] != b'"' {
                k += 1;
            }
            if k > value_start && k < bytes.len() && (bytes[k] == b'\'' || bytes[k] == b'"') {
                return Some(blob[value_start..k].to_owned());
            }
        }
        from += pos + 1;
    }
    None
}

/// Historical parser controls use the current shared native float grammar.
/// Unicode digits/sign/underscore admission and failures remain with that owner.
#[cfg(test)]
pub(super) fn parse_metadata_float(text: &str) -> Option<f64> {
    crate::foundation::numbers::number_text::parse_py_float(text)
}

/// Every ChartPoint group in document order through the shared checked owner.
/// Missing slugs skip the tag; absent numeric fields remain None. Invalid
/// numeric state or angularity distances return the original conversion message;
/// no tag/pair is silently dropped. Scanner grammar is unchanged.
pub fn parse_chart_points(svg: &str) -> Result<Vec<ChartPointTag>> {
    super::metadata::points(svg)
}
/// Every Indicator group in document order through the shared checked owner.
/// Missing slugs skip the tag and absent horoscope is ring0. Existing scanner
/// grammar and native numeric conversion failures are preserved.
pub fn parse_indicators(svg: &str) -> Result<Vec<IndicatorTag>> {
    super::metadata::indicators(svg)
}

/// Draw the outer transit ring of a dual-wheel chart: a wide translucent
/// band at `radius − 18` carrying the secondary wheel, plus its hairline
/// outer edge.
///
/// Port of `utils.draw_transit_ring`.
///
/// ```rust
/// use kerykeion_core::rendering::charts::draw_transit_ring;
/// let svg = draw_transit_ring(240.0, "#fff", "#000");
/// assert!(svg.contains("r=\"222.0\""));
/// assert!(svg.contains("stroke-width: 36px"));
/// ```
pub fn draw_transit_ring(radius: f64, paper_1_color: &str, ring_3_color: &str) -> String {
    circle::transit(StateNumber::Float(radius), paper_1_color, ring_3_color)
}

/// Draw the 72 transit-ring degree ticks at 5° steps, rotated so the
/// seventh-house cusp sits at angle zero.
///
/// Port of `utils.draw_transit_ring_degree_steps` (red `#F00` ticks, like
/// the source).
pub fn draw_transit_ring_degree_steps(radius: f64, seventh_house_degree_ut: f64) -> String {
    circle::ticks(radius, seventh_house_degree_ut, None, None)
}

/// Draw the inner (first-subject) glyphs of a dual-wheel chart.
///
/// Glyphs alternate down the sorted points between the
/// [`super::DUAL_CHART_PLANET_RADIUS_B`] (130) and
/// [`super::DUAL_CHART_PLANET_RADIUS_A`] (110) lanes at `×0.8` scale with
/// `horoscope="0"` metadata. `points`/`settings` are parallel (bound to
/// the shorter, like the source); `radius` is the main radius and
/// `seventh_house_degree_ut` the first subject's seventh cusp.
///
/// Port of `draw_planets.draw_planets` §5 (dual arm). The degree
/// indicators ship separately ([`draw_dual_inner_indicators`]) because the
/// source draws the whole secondary ring between the inner glyphs and
/// their indicators. This public helper uses the internal layout; the drawer
/// additionally supports external-view connecting lines.
/// # Errors
///
/// Propagates the original zero-scale division and checked numeric failures
/// from the shared borrowed point/collision owner before later SVG emission.
pub fn draw_dual_inner_glyphs(
    points: &[&ChartPoint],
    settings: &[DualPointSetting],
    radius: f64,
    seventh_house_degree_ut: f64,
    show_motion_state: bool,
) -> std::result::Result<String, ArithmeticError> {
    dual_inner_glyphs(
        points,
        settings,
        radius,
        seventh_house_degree_ut,
        show_motion_state,
        false,
    )
}

/// Draw primary dual glyphs and optional external-view connecting lines.
///
/// Uses the two dual glyph lanes irrespective of external view. Connectors
/// run from the true whole-degree longitude at `radius - 120` to the
/// displaced glyph centre, with the settings ink and unmodified metadata.
fn dual_inner_glyphs(
    points: &[&ChartPoint],
    settings: &[DualPointSetting],
    radius: f64,
    seventh_house_degree_ut: f64,
    show_motion_state: bool,
    external_view: bool,
) -> std::result::Result<String, ArithmeticError> {
    layers::draw_planets(layers::PlanetLayer {
        points,
        settings,
        secondary: Some((&[], &[])),
        layout: planet::Layout {
            radius,
            third: SINGLE_WHEEL_THIRD_CIRCLE,
            seventh: seventh_house_degree_ut,
            kind: ChartType::Transit,
            first_circle: None,
            external: external_view,
            show: false,
            motion: show_motion_state,
        },
    })
}

/// Degree indicators of the inner dual ring: radial ticks across the inner
/// boundary plus horizontal degree labels on the wide spreading pass.
///
/// Port of `draw_planets._draw_inner_point_indicators` (input order, 8px
/// labels, `horoscope="0"` indicator nodes). The caller gates on the
/// indicators flag: the glyphs above are chart content and always render.
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn draw_dual_inner_indicators(
    points: &[&ChartPoint],
    settings: &[DualPointSetting],
    radius: f64,
    seventh_house_degree_ut: f64,
) -> std::result::Result<String, crate::rendering::charts::wheel::aspect_primitives::ArithmeticError>
{
    crate::rendering::charts::wheel::layers::inner_indicators(
        points,
        settings,
        radius,
        seventh_house_degree_ut,
    )
}

/// Draw the outer (second-subject) points of a dual-wheel chart plus their
/// degree indicators.
///
/// The glyphs are always drawn — they are chart content, not an indicator —
/// while `show_degree_indicators` gates only the tick lines and degree
/// labels. Glyphs alternate between the [`super::SECONDARY_POINT_RADIUS_B`] (26)
/// and [`super::SECONDARY_POINT_RADIUS_A`] (18) lanes with `horoscope="1"`
/// metadata and the tighter secondary spreading table; on Transit charts
/// the house cusps are excluded from the outer ring. Retrograde bodies keep
/// the ℞ foot mark (or the `SR`/`SD` station mark with `show_motion_state`).
///
/// Port of `draw_planets._draw_secondary_points`. `chart_type` selects the
/// Transit exclusion only; DualReturn/Progression render like Synastry
/// here (their label hooks live in the drawer wiring).
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn draw_dual_secondary_points(
    points: &[&ChartPoint],
    settings: &[DualPointSetting],
    radius: f64,
    seventh_house_degree_ut: f64,
    chart_type: ChartType,
    show_degree_indicators: bool,
    show_motion_state: bool,
) -> std::result::Result<String, crate::rendering::charts::wheel::aspect_primitives::ArithmeticError>
{
    crate::rendering::charts::wheel::layers::secondary_points(
        points,
        settings,
        radius,
        seventh_house_degree_ut,
        chart_type,
        show_degree_indicators,
        show_motion_state,
    )
}

/// Draw the planet layer of a dual-wheel classic chart.
///
/// Validates the shape (dual types require the second subject's points),
/// then draws the inner glyphs, the whole secondary ring, and the inner
/// indicators according to the layout. The seventh cusp orients the wheel.
///
/// Port of `draw_planets.draw_planets` (dual arm).
///
/// # Errors
///
/// Returns `InvalidConfiguration` when a dual chart type has no secondary
/// points (source `KerykeionException`). Degree floors preserve their message:
/// NaN returns `InvalidConfiguration`; infinity returns `InternalError`.
pub fn draw_dual_classic_planets(
    first_points: &[&ChartPoint],
    first_settings: &[DualPointSetting],
    second_points: Option<(&[&ChartPoint], &[DualPointSetting])>,
    layout: super::ClassicPlanetLayout,
) -> Result<String> {
    layers::draw_planets(layers::PlanetLayer {
        points: first_points,
        settings: first_settings,
        secondary: second_points,
        layout,
    })
    .map_err(ArithmeticError::into_library_error)
}

/// Draw the twelve house cusp lines and numbers of both dual-wheel rings.
///
/// Inner ring: truncated whole-degree bases from `r − 160` to `r − 72`
/// with numbers on the `r − 84` ring (least-movement spread, extents
/// measured where the labels land). Outer ring: full-precision bases from
/// `r − 36` to `r`, oriented on the *first* subject's wheel with numbers
/// on the `r − 8` ring. Outer-ring angular cusps keep their axis colors;
/// the rest use the transit ink; on Transit charts the whole outer ring
/// renders invisible (`fill-opacity 0` / `stroke-opacity 0`) while keeping
/// its hit-test geometry, on every other dual chart type at `.4` / `.3`.
///
/// Port of `utils.draw_houses_cusps_and_text_number` (dual arm).
/// `house_numbers` maps each cusp to its house number (normally 1–12).
/// # Errors
///
/// Propagates checked scalar, division, math-domain and subscript failures from
/// the consumed shared geometry policy before returning an SVG/placement value.
pub fn draw_dual_houses_cusps_and_numbers(
    radius: f64,
    first_houses: &[&ChartPoint],
    house_numbers: &[u8],
    second_houses: &[&ChartPoint],
    palette: house::ClassicCuspPalette<'_>,
    chart_type: ChartType,
) -> std::result::Result<String, ArithmeticError> {
    house::cusps(house::CuspInput {
        radius,
        first: first_houses,
        numbers: Some(house_numbers),
        second: Some(second_houses),
        standard: palette.standard,
        transit: palette.transit,
        axis: palette.axis,
        c1: 72.0,
        c3: 160.0,
        kind: chart_type,
        external: false,
        seventh: None,
    })
}

/// Draw the outer-ring house sectors (clickable wedges) of a dual-wheel
/// chart: exact-offset wedges between `r − 72` and `r − 36`, oriented on
/// the first subject's wheel with `horoscope="1"` metadata.
///
/// Second-ring arm of `utils.draw_house_sectors` (`horoscope_id="1"`,
/// `seventh_house_abs_override` = first seventh, no whole-degree
/// quantization — the outer cusp lines keep full precision, and the wedges
/// follow the lines they bound). The inner ring reuses
/// [`draw_house_sectors`](crate::rendering::charts::draw_house_sectors); collapse-proofing and wedge direction follow the
/// same single-wheel convention there.
/// # Errors
///
/// Propagates checked scalar, division, math-domain and subscript failures from
/// the consumed shared geometry policy before returning an SVG/placement value.
pub fn draw_dual_house_sectors_outer(
    second_cusps: &[f64],
    radius: f64,
    first_seventh_house_degree_ut: f64,
    _axis_colors: &[&str; 4],
    _standard_color: &str,
) -> std::result::Result<String, ArithmeticError> {
    classic_house_sectors(
        second_cusps,
        radius,
        36.0,
        72.0,
        first_seventh_house_degree_ut,
        Some("1"),
        false,
    )
}

// ---------------------------------------------------------------------------
// Modern-wheel fragments (100 x 100 canvas)
// ---------------------------------------------------------------------------

/// Draw the modern zodiac-background ring (outermost, optional).
///
/// Port of `draw_modern._draw_zodiac_background_ring`: twelve 30° annular
/// wedges from [`super::MODERN_R_ZODIAC_BG_INNER`] to [`super::MODERN_R_ZODIAC_BG_OUTER`]
/// in the theme `modern-zodiac-bg-N` fills at the shared
/// `modern-zodiac-bg-opacity`, each carrying a centred sign glyph (native
/// 32-unit symbol at scale `0.09`, counter-rotated upright inside the
/// wheel's `rotate(-90°)` group) plus a transparent full-slice highlight
/// overlay for frontend focus styling, closed by inner/outer border
/// circles. The inner chart is scaled by [`MODERN_ZODIAC_BG_SCALE`](crate::rendering::charts::MODERN_ZODIAC_BG_SCALE) to fit
/// inside it; see [`draw_modern_horoscope`](crate::rendering::charts::draw_modern_horoscope).
///
/// Wheel angles follow the source exactly (`abs − seventh + 180`,
/// floored to `[0, 360)`, placed with `radians(−w − 90)`); the emitted
/// endpoints coincide with the wheel-local Cartesian projection, and the arc
/// sweep flags are the source's (outer `0`, inner `1`) — the previously
/// shipped inverted flags bowed both arcs the wrong way and scalloped the
/// ring boundaries.
pub fn draw_modern_zodiac_background_ring(
    seventh_house_degree_ut: f64,
) -> std::result::Result<String, crate::rendering::aspect_grids::AspectListError> {
    crate::rendering::modern_planet_ring::native_zodiac_background(seventh_house_degree_ut)
}
