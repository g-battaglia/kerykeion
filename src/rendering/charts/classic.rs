//! Internal charts classic implementation.

use super::wheel::aspect_primitives::ArithmeticError;
use super::wheel::{circles as circle, houses as house, layers};

use super::{
    Aspect, ChartPaletteAspect, ChartPoint, DualPointSetting, HashMap,
    SINGLE_WHEEL_EXTERNAL_RADIUS, SINGLE_WHEEL_PLANET_RADIUS_A, SINGLE_WHEEL_PLANET_RADIUS_B,
    SINGLE_WHEEL_THIRD_CIRCLE, ZODIAC_SIGN_IDS, draw_zodiac_slice,
};

/// Draw the twelve zodiac slices of a single-wheel classic chart.
///
/// `seventh_house_degree_ut` anchors the wheel; `radius` is the main wheel
/// radius; `c1` is the inner offset (0 for the internal layout). Sign `i`
/// uses the `zodiac_bg_{i}` fill style of the active theme.
///
/// Port of `ChartDrawer._draw_zodiac_circle_slices` (single-wheel arm).
pub fn draw_zodiac_circle_slices(radius: f64, c1: f64, seventh_house_degree_ut: f64) -> String {
    classic_zodiac_slices(radius, c1, seventh_house_degree_ut, false, |num| {
        format!("var(--kerykeion-chart-color-zodiac-bg-{num})")
    })
}

/// Zodiac wedges using the drawer's resolved inks and the appropriate ring.
/// Dual charts keep wedges at the main radius and place sign glyphs 54 units
/// inward; single charts subtract `c1` from both the path and glyph radii.
pub(super) fn classic_zodiac_slices(
    radius: f64,
    c1: f64,
    seventh_house_degree_ut: f64,
    is_dual: bool,
    color: impl Fn(usize) -> String,
) -> String {
    let mut out = String::new();
    for (num, glyph_id) in ZODIAC_SIGN_IDS.iter().enumerate() {
        let style = format!("fill:{}; fill-opacity: 0.5;", color(num));
        out.push_str(&draw_zodiac_slice(
            c1,
            is_dual,
            seventh_house_degree_ut,
            num as u8,
            radius,
            &style,
            glyph_id,
        ));
    }
    out
}

/// Zodiac fragments built from the chart's integral configuration pixels.
pub(super) fn configured_zodiac_slices(
    radius: i64,
    inset: i64,
    cusp: f64,
    dual: bool,
    color: impl Fn(usize) -> String,
) -> String {
    let mut out = String::new();
    for (num, glyph) in ZODIAC_SIGN_IDS.iter().enumerate() {
        let style = format!("fill:{}; fill-opacity: 0.5;", color(num));
        out.push_str(&super::primitives::configured_zodiac_slice(
            inset, dual, cusp, num as u8, radius, &style, glyph,
        ));
    }
    out
}

/// Draw the background disc of the classic wheel.
///
/// Port of `utils.draw_background_circle`.
pub fn draw_background_circle(radius: f64, stroke_color: &str, fill_color: &str) -> String {
    circle::background(super::StateNumber::Float(radius), stroke_color, fill_color)
}

/// Draw the outer structural circle of a single-wheel classic chart.
///
/// The single-wheel API forwards to the typed circle painter;
/// dual structural circles consume that owner with their fixed offset.
pub fn draw_first_circle(radius: f64, stroke_color: &str, c1: f64) -> String {
    circle::first(
        super::StateNumber::Float(radius),
        stroke_color,
        false,
        super::StateNumber::Float(c1),
    )
}

/// Draw the second structural circle of a single-wheel classic chart.
///
/// Port of `utils.draw_second_circle` (single-wheel arm).
pub fn draw_second_circle(radius: f64, stroke_color: &str, fill_color: &str, c2: f64) -> String {
    circle::second(
        super::StateNumber::Float(radius),
        stroke_color,
        fill_color,
        false,
        super::StateNumber::Float(c2),
    )
}

/// Draw the third (inner aspect-area) circle of a single-wheel classic chart.
///
/// Port of `utils.draw_third_circle` (single-wheel arm).
pub fn draw_third_circle(radius: f64, stroke_color: &str, fill_color: &str, c3: f64) -> String {
    circle::third(
        super::StateNumber::Float(radius),
        stroke_color,
        fill_color,
        false,
        super::StateNumber::Float(c3),
    )
}

/// Structural circles from the integral pixel fields of the chart configuration.
pub(super) fn configured_circles(
    radius: i64,
    offsets: [i64; 3],
    dual: bool,
    paper: &str,
    inks: [&str; 3],
) -> [String; 4] {
    use super::StateNumber::Integer;
    let radius = Integer(radius);
    [
        circle::background(radius, paper, paper),
        circle::first(radius, inks[0], dual, Integer(offsets[0])),
        circle::second(radius, inks[1], paper, dual, Integer(offsets[1])),
        circle::third(radius, inks[2], paper, dual, Integer(offsets[2])),
    ]
}

/// Transit circles retain the same integral radius as the structural circles.
pub(super) fn configured_transit_ring(radius: i64, paper: &str, ink: &str) -> String {
    circle::transit(super::StateNumber::Integer(radius), paper, ink)
}

/// Draw the 72 five-degree tick marks around a single-wheel classic chart.
///
/// Port of `utils.draw_degree_ring`.
pub fn draw_degree_ring(
    radius: f64,
    c1: f64,
    seventh_house_degree_ut: f64,
    stroke_color: &str,
) -> String {
    circle::ticks(
        radius,
        seventh_house_degree_ut,
        Some(c1),
        Some(stroke_color),
    )
}

/// Give every wedge at least `minimum` degrees, out of what the widest can spare.
///
/// Two cusps inside the same whole degree collapse onto one offset when the
/// ring is quantised, and an arc whose endpoints coincide is dropped by the
/// SVG spec: a zero-area path that still declares `pointer-events: all` is a
/// house that can never be clicked.
///
/// The widths are adjusted and the boundaries rebuilt from them, walking the
/// twelve in house order. That is what keeps the boundaries **shared** — wedge
/// `i` ends exactly where wedge `i + 1` begins — and it is why the twelve
/// angles are not simply handed to [`crate::rendering::spreading::spread_around_wheel`]: that function
/// sorts what it is given and breaks ties by list index, which is not the
/// order round the wheel.
///
/// A wedge that had to grow takes its room from the wedges with room to give,
/// in proportion to what each has above the minimum, so the twelve still cover
/// exactly 360 degrees.
///
/// Port of `utils.separate_collapsed_wedges`. Inputs follow the original conditional copying, cardinality and index stages;
/// checked failures propagate rather than synthesizing replacement geometry.
/// # Errors
///
/// Propagates checked scalar, division, math-domain and subscript failures from
/// the consumed shared geometry policy before returning an SVG/placement value.
pub fn separate_collapsed_wedges(
    boundaries: &[f64],
    spans: &[f64],
    reversed_wedges: &[bool],
    minimum: f64,
) -> Result<(Vec<f64>, Vec<f64>), ArithmeticError> {
    crate::rendering::charts::wheel::layers::house_separate(
        boundaries,
        spans,
        reversed_wedges,
        minimum,
    )
}

/// Draw twelve transparent, clickable annular sectors from ordered cusp longitudes.
///
/// `radius` and `c1` are SVG units; longitudes and `seventh_house_degree_ut`
/// are degrees. The inner boundary uses [`SINGLE_WHEEL_THIRD_CIRCLE`]. The
/// compatibility palette arguments are retained, but click overlays have no
/// visible stroke. Supplied cusp fields retain their original checked index stages.
/// Cusp offsets truncate toward zero to agree with classic inner cusp lines.
/// Collapsed sectors are widened to one degree; crossing rings paint narrower
/// true houses last, with lower house numbers winning equal-width overlaps.
/// A pointer exactly on a shared cusp can belong to either closed SVG wedge.
/// # Errors
///
/// Propagates checked scalar, division, math-domain and subscript failures from
/// the consumed shared geometry policy before returning an SVG/placement value.
pub fn draw_house_sectors(
    cusps: &[f64],
    radius: f64,
    c1: f64,
    seventh_house_degree_ut: f64,
    _axis_colors: &[&str; 4],
    _standard_color: &str,
) -> Result<String, ArithmeticError> {
    classic_house_sectors(
        cusps,
        radius,
        c1,
        SINGLE_WHEEL_THIRD_CIRCLE,
        seventh_house_degree_ut,
        None,
        true,
    )
}

/// Emit invisible annular hit areas in the coordinate frame of their cusp lines.
/// `outer_offset`/`inner_offset` subtract from the main radius, in SVG units.
/// Inner rings quantize offsets; outer rings preserve the second subject's
/// precision while orienting to the first subject. Reversed arcs flip both
/// sweeps. On crossing rings, paint order follows exact rather than quantized
/// house widths; widening a collapsed arc can overlap its neighbours by the
/// source's bounded one-degree minimum. Short supplied cusp arrays propagate the shared checked failure.
/// # Errors
///
/// Propagates checked scalar, division, math-domain and subscript failures from
/// the consumed shared geometry policy before returning an SVG/placement value.
pub(super) fn classic_house_sectors(
    cusps: &[f64],
    radius: f64,
    outer_offset: f64,
    inner_offset: f64,
    seventh: f64,
    horoscope: Option<&str>,
    quantize: bool,
) -> Result<String, ArithmeticError> {
    layers::house_sectors(
        cusps,
        [radius, outer_offset, inner_offset].map(super::StateNumber::Float),
        seventh,
        horoscope,
        quantize,
    )
}

/// The same sector geometry with integral chart-configuration radii.
pub(super) fn configured_house_sectors(
    cusps: &[f64],
    radii: [i64; 3],
    seventh: f64,
    owner: Option<&str>,
    quantize: bool,
) -> Result<String, ArithmeticError> {
    layers::house_sectors(
        cusps,
        radii.map(super::StateNumber::Integer),
        seventh,
        owner,
        quantize,
    )
}

/// Midpoint offset of Gauquelin sector `i` (0-indexed) on the classic wheel.
///
/// Port of `utils._classic_gauquelin_mid_offset`: Gauquelin cusps run in the
/// diurnal (clockwise, descending) direction, so the midpoint is taken on the
/// `a → b` descending arc — the ascending midpoint would land in the
/// diametrically opposite sector.
///
/// ```rust
/// use kerykeion_core::rendering::charts::classic_gauquelin_mid_offset;
/// let offsets: Vec<f64> = (0..36).map(|i| -180.0 - i as f64 * 10.0).collect();
/// assert!((classic_gauquelin_mid_offset(&offsets, 0).unwrap() - 175.0).abs() < 1e-9);
/// ```
/// # Errors
///
/// Propagates checked scalar, division, math-domain and subscript failures from
/// the consumed shared geometry policy before returning an SVG/placement value.
pub fn classic_gauquelin_mid_offset(offsets: &[f64], i: usize) -> Result<f64, ArithmeticError> {
    crate::rendering::charts::wheel::layers::gauquelin_mid(offsets, i)
}

/// Draw the 36 Gauquelin sector divisions, replacing the 12-house ring.
///
/// Port of `utils.draw_gauquelin_sectors`: 36 sector lines between the inner
/// (`inner_r`) and outer (`outer_r`) radii plus the sector numbers 1–36 at
/// the ring middle. With `gauquelin_cusps` (36 zodiacal longitudes) the lines
/// follow the actual diurnal-arc boundaries oriented by the Descendant;
/// without them the equal pseudo-cusp fallback applies. Quadrant sectors
/// (every 9th) draw bolder and larger. This replaces `makeHouses`.
///
/// ```rust
/// use kerykeion_core::rendering::charts::draw_gauquelin_sectors;
/// let svg = draw_gauquelin_sectors(240.0, 0.0, 120.0, 100.0, "#000000", None).unwrap();
/// assert_eq!(svg.matches("<line ").count(), 36);
/// assert!(svg.contains(">36</text>"));
/// ```
/// # Errors
///
/// Propagates checked scalar, division, math-domain and subscript failures from
/// the consumed shared geometry policy before returning an SVG/placement value.
pub fn draw_gauquelin_sectors(
    radius: f64,
    inner_r: f64,
    outer_r: f64,
    seventh_house_degree_ut: f64,
    color: &str,
    gauquelin_cusps: Option<&[f64]>,
) -> Result<String, ArithmeticError> {
    house::gauquelin(
        radius,
        inner_r,
        outer_r,
        seventh_house_degree_ut,
        color,
        gauquelin_cusps,
    )
}

/// Draw the 36 transparent Gauquelin sector wedges for pointer targeting.
///
/// Port of `utils.draw_gauquelin_sector_hit_areas`: one annular wedge per
/// sector between the outer (`c1`) and inner (`c3`) circles, tagged
/// `kr:node="GauquelinSector"` with its 1-based `kr:sector`. The sweep flags
/// run clockwise on screen (descending cusps), opposite to the 12-house
/// version. This replaces `makeHouseSectors` in Gauquelin mode.
///
/// This configuration-oriented f64 entry preserves bare integral radii in
/// path attributes. The wheel coordinates always come from trigonometry.
/// [`draw_gauquelin_sector_hit_areas_with_radii`] additionally preserves an
/// explicitly supplied integer or floating-point radius kind.
///
/// ```rust
/// use kerykeion_core::rendering::charts::draw_gauquelin_sector_hit_areas;
/// let svg = draw_gauquelin_sector_hit_areas(240.0, 0.0, 120.0, 100.0, None).unwrap();
/// assert_eq!(svg.matches("kr:node=\"GauquelinSector\"").count(), 36);
/// ```
/// # Errors
///
/// Propagates checked scalar, division, math-domain and subscript failures from
/// the consumed shared geometry policy before returning an SVG/placement value.
pub fn draw_gauquelin_sector_hit_areas(
    radius: f64,
    c1: f64,
    c3: f64,
    seventh_house_degree_ut: f64,
    gauquelin_cusps: Option<&[f64]>,
) -> Result<String, ArithmeticError> {
    use bigdecimal::{FromPrimitive, ToPrimitive, num_bigint::BigInt};

    let configured_radius = |value: f64| -> Result<super::StateNumber, ArithmeticError> {
        if value.fract() == 0.0 {
            Ok(super::StateNumber::Integer(
                BigInt::from_f64(value).and_then(|n| n.to_i64()).ok_or(
                    ArithmeticError::Overflow("integer exceeds native signed capacity"),
                )?,
            ))
        } else {
            Ok(super::StateNumber::Float(value))
        }
    };
    draw_gauquelin_sector_hit_areas_with_radii(
        configured_radius(radius)?,
        configured_radius(c1)?,
        configured_radius(c3)?,
        seventh_house_degree_ut,
        gauquelin_cusps,
    )
}

/// Draw the 36 transparent Gauquelin hit wedges with supplied radius kinds.
///
/// Radii are SVG pixels; the cusp orientation and optional cusp values use
/// degrees. Integer and floating-point input kinds retain their exact path
/// attribute spelling, including an explicitly floating integral radius.
///
/// # Errors
///
/// Returns checked scalar, math-domain or missing-cusp errors from the same
/// house-wheel geometry kernel. Integral radius subtraction checks capacity.
pub fn draw_gauquelin_sector_hit_areas_with_radii(
    radius: super::StateNumber,
    c1: super::StateNumber,
    c3: super::StateNumber,
    seventh_house_degree_ut: f64,
    gauquelin_cusps: Option<&[f64]>,
) -> Result<String, ArithmeticError> {
    super::wheel::houses::gauquelin_hits(radius, c1, c3, seventh_house_degree_ut, gauquelin_cusps)
}

/// Degrees two labels of `label_width_px` need at `radius_px` so ink clears.
///
/// An arc of one degree is `2·π·r/360` long, so a label needs its own width
/// plus a gap, divided by that. Radius matters as much as the font: the same
/// "11" that sits comfortably on the natal ring has two thirds of the room
/// on a biwheel's inner ring.
///
/// Port of `utils.label_separation_degrees`. The pin's `gutter_px=3.0`
/// default is a parameter here because every pin call site already passes its
/// gutter explicitly, so no caller observes the difference.
pub fn label_separation_degrees(
    label_width_px: f64,
    radius_px: f64,
    gutter_px: f64,
) -> Result<f64, ArithmeticError> {
    crate::rendering::charts::wheel::layers::label_separation(label_width_px, radius_px, gutter_px)
}

/// Draw the twelve house cusp lines and house numbers of a single-wheel
/// classic chart.
///
/// Where each number wants to sit is the middle of its sector, and the
/// forward arc is what defines that middle — not [`super::degree_difference`],
/// which returns the *shorter* way round and would place the number outside
/// its own house whenever a house runs past 180°. Quadrant systems make
/// houses wildly unequal, and three or four numbers can then want the same
/// few degrees: they are spread apart by the least movement that separates
/// them ([`crate::rendering::spreading::spread_around_wheel`]), which keeps a crowd centred on the houses
/// it belongs to instead of sliding it into the neighbouring quadrant.
///
/// Cusp bases are truncated to whole degrees like the cusp lines these
/// numbers label; the middle is measured in the direction the houses run
/// (via [`crate::foundation::angles::house_spans`]), which above the polar circle is not always
/// forwards. Extents are measured on the ring the number is drawn on
/// (`radius − 48`), not the one the cusp line ends at.
///
/// Port of `utils.draw_houses_cusps_and_text_number` (single-wheel arm;
/// dual-chart arms use separate emitters). `houses` are the twelve ordered house
/// points (carrying the `kr:*` metadata); `house_numbers` maps each cusp to
/// its house number (normally 1–12 in order).
/// # Errors
///
/// Propagates checked scalar, division, math-domain and subscript failures from
/// the consumed shared geometry policy before returning an SVG/placement value.
pub fn draw_houses_cusps_and_numbers(
    houses: &[&ChartPoint],
    house_numbers: &[u8],
    seventh_house_degree_ut: f64,
    palette: house::ClassicCuspPalette<'_>,
    layout: house::ClassicCuspLayout,
) -> Result<String, ArithmeticError> {
    let house::ClassicCuspLayout {
        radius,
        c1,
        c3,
        external,
    } = layout;
    house::cusps(house::CuspInput {
        radius,
        first: houses,
        numbers: Some(house_numbers),
        second: None,
        standard: palette.standard,
        transit: None,
        axis: palette.axis,
        c1,
        c3,
        kind: super::ChartType::Natal,
        external,
        seventh: Some(seventh_house_degree_ut),
    })
}

/// Compute per-indicator display-longitude adjustments that stop degree
/// labels within [`super::INDICATOR_GROUPING_THRESHOLD`] degrees from overlapping.
///
/// Circular maximal runs of indicators closer than the threshold (measured
/// with [`super::degree_difference`], so a run straddling 0°/360° stays one group)
/// are spread with the fixed group table of
/// `draw_planets._apply_group_adjustments` (−1.5/+1.5 for pairs, wider for
/// larger crowds); isolated labels keep adjustment zero. Returns adjustments
/// aligned with the input order.
///
/// Port of `draw_planets._calculate_indicator_adjustments` /
/// `_group_close_indicators` / `_apply_group_adjustments` (primary arm; the
/// tighter secondary arm is [`secondary_indicator_display_adjustments`]).
/// Takes longitudes only: the source threads settings rows through for
/// exclusion/labels, which never affect the values on the single-wheel
/// call sites (neither passes a `chart_type` filter), so aligned inputs
/// give identical adjustments; the Transit house-cusp exclusion lives in
/// `secondary_adjustments_excluding`, mirroring the source's secondary
/// calculator, and the shorter-list safety net is the typed callers'
/// settings-bounded prefix.
///
/// ```rust
/// use kerykeion_core::rendering::charts::indicator_display_adjustments;
/// // Isolated labels are untouched.
/// assert_eq!(indicator_display_adjustments(&[0.0, 90.0]).unwrap(), vec![0.0, 0.0]);
/// // A close pair spreads symmetrically.
/// assert_eq!(indicator_display_adjustments(&[0.0, 1.0]).unwrap(), vec![-1.5, 1.5]);
/// ```
/// # Errors
///
/// Propagates checked scalar/index failures from the shared collision owner.
/// Existing empty/isolated inputs retain their original early return.
pub fn indicator_display_adjustments(
    longitudes: &[f64],
) -> std::result::Result<Vec<f64>, super::wheel::aspect_primitives::ArithmeticError> {
    crate::rendering::charts::wheel::layers::collision_adjustments(longitudes, Some(false))
}

/// Compute secondary-ring indicator adjustments with the tighter outer-ring
/// spacing (−1.0/+1.0 for pairs).
///
/// Port of `draw_planets._calculate_secondary_indicator_adjustments` with
/// the Transit exclusion factored into `secondary_adjustments_excluding`.
/// The grouping rule is shared with [`indicator_display_adjustments`]; only
/// the applied offsets differ. Wired through `secondary_adjustments_excluding`
/// into [`draw_dual_secondary_points`](crate::rendering::charts::draw_dual_secondary_points), which groups the kept sublist on its
/// own and maps the values back — exactly what the source does by filtering
/// its sorted index list first.
///
/// ```rust
/// use kerykeion_core::rendering::charts::secondary_indicator_display_adjustments;
/// assert_eq!(
///     secondary_indicator_display_adjustments(&[0.0, 1.0]).unwrap(),
///     vec![-1.0, 1.0]
/// );
/// ```
/// # Errors
///
/// Propagates checked scalar/index failures from the shared collision owner.
/// Existing empty/isolated inputs retain their original early return.
pub fn secondary_indicator_display_adjustments(
    longitudes: &[f64],
) -> std::result::Result<Vec<f64>, super::wheel::aspect_primitives::ArithmeticError> {
    crate::rendering::charts::wheel::layers::collision_adjustments(longitudes, Some(true))
}

/// Compute per-point display-longitude adjustments that stop markers within
/// [`super::PLANET_GROUPING_THRESHOLD`] degrees from overlapping.
///
/// Groups are maximal runs closer than the threshold, scanned circularly
/// starting just after the widest gap so a conjunction straddling 0°/360°
/// (e.g. 29°58' Pisces + 0°10' Aries) is one group, not two fragments.
/// Pairs split the overlap using the room on their outer sides (falling back
/// to shoving neighbours when neither side has room); crowds of three or
/// more spread evenly across the available space, or across whatever space
/// there is when a dense stellium over-subscribes it. Isolated points keep
/// adjustment zero. Returns adjustments aligned with the input order.
///
/// Port of `draw_planets._calculate_planet_adjustments` /
/// `_handle_two_point_group` / `_handle_multi_point_group` (with
/// `_get_adjacent_positions` folded into the wraparound loop). Takes
/// longitudes only: the source threads settings rows through for labels,
/// which never affect the values, so aligned inputs give identical
/// adjustments.
///
/// ```rust
/// use kerykeion_core::rendering::charts::planet_display_adjustments;
/// // Isolated points are untouched.
/// assert_eq!(planet_display_adjustments(&[0.0, 90.0]).unwrap(), vec![0.0, 0.0]);
/// // A close pair with room on both sides splits the overlap.
/// assert_eq!(planet_display_adjustments(&[0.0, 1.0, 180.0]).unwrap(), vec![-1.2, 1.2, 0.0]);
/// ```
/// # Errors
///
/// Propagates checked scalar/index failures from the shared collision owner.
/// Existing empty/isolated inputs retain their original early return.
pub fn planet_display_adjustments(
    longitudes: &[f64],
) -> std::result::Result<Vec<f64>, super::wheel::aspect_primitives::ArithmeticError> {
    crate::rendering::charts::wheel::layers::collision_adjustments(longitudes, None)
}

/// Lane radius of one single-wheel classic point.
///
/// Port of `draw_planets._determine_point_radius` (single-wheel arms):
/// every point shares [`SINGLE_WHEEL_EXTERNAL_RADIUS`] in external view;
/// otherwise consecutive points alternate between
/// [`SINGLE_WHEEL_PLANET_RADIUS_B`] (even positions down the
/// longitude-sorted list) and [`SINGLE_WHEEL_PLANET_RADIUS_A`] (odd
/// positions), so neighbours print on different rings instead of on top
/// of each other. The source's `point_name` (unused by the geometry) and
/// `chart_type` string test are folded into typed dispatch: callers pick
/// this helper (single wheel) or the dual lanes, so there is no runtime
/// membership check. Like the source, angles take no dedicated outer
/// lane — the pin docstring records the v6 decision that an angle is a
/// point, sharing the two alternating lanes.
///
/// ```rust
/// use kerykeion_core::rendering::charts::{single_point_radius, SINGLE_WHEEL_EXTERNAL_RADIUS,
///     SINGLE_WHEEL_PLANET_RADIUS_A, SINGLE_WHEEL_PLANET_RADIUS_B};
/// assert_eq!(single_point_radius(false, false), SINGLE_WHEEL_PLANET_RADIUS_B);
/// assert_eq!(single_point_radius(true, false), SINGLE_WHEEL_PLANET_RADIUS_A);
/// assert_eq!(single_point_radius(false, true), SINGLE_WHEEL_EXTERNAL_RADIUS);
/// assert_eq!(single_point_radius(true, true), SINGLE_WHEEL_EXTERNAL_RADIUS);
/// ```
pub fn single_point_radius(is_alternate_position: bool, external_view: bool) -> f64 {
    if external_view {
        SINGLE_WHEEL_EXTERNAL_RADIUS
    } else if is_alternate_position {
        SINGLE_WHEEL_PLANET_RADIUS_A
    } else {
        SINGLE_WHEEL_PLANET_RADIUS_B
    }
}

/// Draw the planet layer of a single-wheel classic natal chart.
///
/// Points are emitted in ascending-longitude order on alternating
/// [`SINGLE_WHEEL_PLANET_RADIUS_B`]/[`SINGLE_WHEEL_PLANET_RADIUS_A`] lanes
/// (every point shares [`SINGLE_WHEEL_EXTERNAL_RADIUS`] in external view),
/// placed with truncated whole-degree offsets (the shared
/// `_calculate_point_offset` helper) so glyphs align with the cusp lines. Crowds within
/// [`super::PLANET_GROUPING_THRESHOLD`] degrees are spread with
/// [`planet_display_adjustments`]. In external view each point gains its
/// [`super::draw_external_natal_lines`] connector; degree indicators (position-in-
/// sign text) sit one ring inward when `layout.show` is set and the wheel is
/// internal.
///
/// Each glyph goes through [`super::generate_dual_point_svg`] — the shared
/// `draw_planets._generate_point_svg` port — with `horoscope_id = None`
/// (single charts), scale `1.0` internal / `0.8` external, the settings-row
/// `glyph_id` override (dynamic catalog stars share the generic `FixedStar`
/// symbol) and `layout.motion` station ink, exactly like the source's
/// single-wheel arm. The template already wraps `$makePlanets` in its
/// `Planets_Wheel` group, so no wrapper is emitted.
///
/// Port of `draw_planets.draw_planets` (single-wheel arm). `points` and
/// `settings` are parallel and bound to the shorter slice. Use
/// [`draw_dual_classic_planets`](crate::rendering::charts::draw_dual_classic_planets)
/// with the second point and settings slices for a dual-wheel chart.
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::Value`] for a NaN floor or
/// [`crate::rendering::aspect_grids::AspectListError::Overflow`] for an infinite floor.
/// Original selection gates retain paths that do not format degrees.
pub fn draw_classic_planets(
    points: &[&ChartPoint],
    settings: &[DualPointSetting],
    layout: super::ClassicPlanetLayout,
) -> Result<String, ArithmeticError> {
    layers::draw_planets(layers::PlanetLayer {
        points,
        settings,
        secondary: None,
        layout,
    })
}

/// Display fields consumed by a supplied classic point setting.
/// The public mapping's label is consumed by the collision groups independently
/// of its name and symbol; unused calculation settings are not manufactured.
#[derive(Debug, Clone)]
pub struct ClassicPointSetting {
    /// Point identity and symbol fallback.
    pub name: String,
    /// Glyph and indicator CSS ink.
    pub color: String,
    /// Collision-group display label supplied by the caller.
    pub label: String,
    /// Explicit symbol override when present.
    pub glyph_id: Option<String>,
}

/// Check the required secondary-channel condition with the same drawing owner.
/// Does not calculate or render anything. A missing channel on a dual chart
/// returns the public Kerykeion application error before settings are consumed.
pub fn validate_classic_secondary(
    kind: super::ChartType,
    present: bool,
) -> std::result::Result<(), ArithmeticError> {
    crate::rendering::charts::wheel::layers::validate_secondary(kind, present)
}

/// Draw supplied classic-wheel point channels with their explicit geometry.
/// Coordinates are SVG pixels and absolute longitudes are degrees. The caller
/// supplies already computed points; no ephemeris calculation occurs. Missing
/// secondary points and checked geometric failures retain the shared errors.
pub fn draw_supplied_planets(
    points: &[&ChartPoint],
    settings: &[ClassicPointSetting],
    secondary: Option<(&[&ChartPoint], &[ClassicPointSetting])>,
    layout: super::ClassicPlanetLayout,
) -> Result<String, ArithmeticError> {
    draw_supplied_planets_with_diagnostics(points, settings, secondary, layout, None)
}

/// One already formatted application layout logging record.
/// Only enabled diagnostic sinks request these messages; disabled rendering
/// performs no group-label allocation or log formatting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassicLayoutDiagnostic {
    /// Complete Kerykeion DEBUG message, without transport-specific prefixes.
    pub message: String,
}

/// A borrowed application output service, retained only for one typed render.
#[derive(Clone, Copy)]
pub(super) struct LayoutDiagnosticSink<'a>(
    pub &'a (dyn Fn(&ClassicLayoutDiagnostic) -> Result<(), ArithmeticError> + Sync),
);

impl std::fmt::Debug for LayoutDiagnosticSink<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("LayoutDiagnosticSink")
    }
}

/// Draw supplied classic points with a typed application logging service.
/// The optional sink runs after crowd placement and before glyph output, in
/// group order. Its original failure is returned without retry or replacement.
/// Coordinates are SVG pixels; point longitudes and crowd offsets are degrees.
#[allow(
    clippy::type_complexity,
    reason = "The established public diagnostic callback type is part of the rendering API."
)]
pub fn draw_supplied_planets_with_diagnostics(
    points: &[&ChartPoint],
    settings: &[ClassicPointSetting],
    secondary: Option<(&[&ChartPoint], &[ClassicPointSetting])>,
    layout: super::ClassicPlanetLayout,
    diagnostics: Option<&(dyn Fn(&ClassicLayoutDiagnostic) -> Result<(), ArithmeticError> + Sync)>,
) -> Result<String, ArithmeticError> {
    layers::supplied_planets(
        layers::PlanetLayer {
            points,
            settings,
            secondary,
            layout,
        },
        diagnostics,
    )
}

/// Pixel geometry and display options for classic aspect lines.
#[derive(Debug, Clone, Copy)]
pub struct ClassicAspectLineLayout {
    /// Radius of the wheel in pixels.
    pub radius: f64,
    /// Radius of the inner aspect ring in pixels.
    pub aspect_ring: f64,
    /// Seventh-house cusp in degrees, used as the wheel orientation.
    pub seventh_house_degree_ut: f64,
    /// Whether to paint the matching aspect icon when it has room.
    pub show_aspect_icons: bool,
    /// Whether to dash the chords of separating aspects.
    pub show_aspect_movement: bool,
}

/// Draw one classic aspect line between two longitudes on the aspect ring.
///
/// Endpoints reuse the truncated-longitude convention of the source
/// (`int()` truncation before the wheel rotation); conjunction icons sit
/// slightly outside the ring on the circular mean, other icons at the line
/// midpoint; icons of the same degree collide through
/// `rendered_icon_positions`. Separating aspects dash only when
/// `show_aspect_movement` is set.
///
/// Port of `utils.draw_aspect_line` over the shared borrowed line policy.
/// Typed floating text retains `svg_num`; live helpers use their current
/// empty-spec formatting. This does not establish physical-frame identity.
///
/// # Errors
///
/// Returns checked value/overflow errors for NaN/infinite integer conversion,
/// math-domain failures or collision-distance exponent overflow.
pub fn draw_aspect_line(
    aspect: &Aspect,
    color: &str,
    layout: ClassicAspectLineLayout,
    rendered_icon_positions: &mut Vec<(f64, f64, i64)>,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    super::wheel::aspect_line::typed_render(aspect, color, layout, rendered_icon_positions, 16.0)
}

/// Draw all classic aspect lines of a single-wheel chart on the aspect ring.
///
/// Colors resolve per aspect degree from `aspect_colors` (keyed by degree,
/// like the `orb_color_*` template fields); unknown degrees use the
/// fallback ink.
///
/// Degree-keyed convenience API; the drawer uses its separate name selection
/// frontend over the same line policy.
///
/// # Errors
///
/// Propagates the first checked line primitive error before later aspects.
pub fn draw_all_aspect_lines(
    aspects: &[Aspect],
    aspect_colors: &HashMap<i32, String>,
    fallback_color: &str,
    layout: ClassicAspectLineLayout,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    let mut out = String::new();
    let mut rendered: Vec<(f64, f64, i64)> = Vec::new();
    for aspect in aspects {
        let color = i32::try_from(aspect.aspect_degrees)
            .ok()
            .and_then(|degree| aspect_colors.get(&degree))
            .map(String::as_str)
            .unwrap_or(fallback_color);
        out.push_str(&draw_aspect_line(aspect, color, layout, &mut rendered)?);
    }
    Ok(out)
}

/// Draw aspects in stored order using the first non-empty ink matched by name.
///
/// A setting with the same degree and a different name does not select a line.
/// Missing or empty colors omit the chord and icon. Icon collision state is
/// shared across all retained aspects, preserving their original paint order.
/// Radii are SVG units; orientation is the seventh cusp in ecliptic degrees.
///
/// # Errors
///
/// Propagates checked line primitive errors after first-name ink selection.
pub(super) fn classic_aspect_lines(
    radius: f64,
    aspect_ring: f64,
    aspects: &[Aspect],
    settings: &[ChartPaletteAspect],
    seventh: f64,
    icons: bool,
    movement: bool,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    let mut out = String::new();
    let mut rendered = Vec::new();
    let layout = ClassicAspectLineLayout {
        radius,
        aspect_ring,
        seventh_house_degree_ut: seventh,
        show_aspect_icons: icons,
        show_aspect_movement: movement,
    };
    for aspect in aspects {
        let mut rows = settings.iter();
        let selected = super::wheel::aspect_lookup::first_named(
            || Ok::<_, std::convert::Infallible>(rows.next()),
            |row| Ok(row.name == aspect.aspect),
            |row| Ok(*row),
        );
        let selected = match selected {
            Ok(value) => value,
            Err(never) => match never {},
        };
        if let Some((setting, _)) = selected
            && !setting.color.is_empty()
        {
            out.push_str(&draw_aspect_line(
                aspect,
                &setting.color,
                layout,
                &mut rendered,
            )?);
        }
    }
    Ok(out)
}
