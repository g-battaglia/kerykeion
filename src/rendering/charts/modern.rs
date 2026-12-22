//! Internal charts modern implementation.

use super::{Aspect, ChartPoint, ChartType, GlyphSize, HashMap};

/// Scalar metadata supplied to the public modern-wheel dictionary API.
/// Numeric kinds retain their original SVG spelling; text is escaped by the
/// existing renderer. This is presentation data, never an executable policy.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(untagged)]
pub enum ModernAspectValue {
    /// An ordinary signed integer.
    Integer(i64),
    /// A floating-point value in the field's declared units.
    Float(f64),
    /// Literal supplied metadata.
    Text(String),
    /// A boolean metadata flag.
    Boolean(bool),
    /// An explicitly absent supplied metadata value.
    None,
}
fn zero_coordinate() -> ModernAspectValue {
    ModernAspectValue::Integer(0)
}
fn empty_metadata() -> ModernAspectValue {
    ModernAspectValue::Text(String::new())
}

/// Already computed aspect fields consumed by a modern wheel.
/// All defaults match the public dictionary renderer; unused analytical fields
/// are not required merely to draw a supplied aspect.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct ModernAspect {
    /// Aspect name used to choose its configured ink.
    #[serde(default)]
    pub aspect: String,
    /// First endpoint's absolute longitude, in degrees.
    #[serde(default = "zero_coordinate")]
    pub p1_abs_pos: ModernAspectValue,
    /// Second endpoint's absolute longitude, in degrees.
    #[serde(default = "zero_coordinate")]
    pub p2_abs_pos: ModernAspectValue,
    /// First endpoint's public name.
    #[serde(default)]
    pub p1_name: String,
    /// Second endpoint's public name.
    #[serde(default)]
    pub p2_name: String,
    /// Orb metadata, in degrees when numeric.
    #[serde(default = "empty_metadata")]
    pub orbit: ModernAspectValue,
    /// Exact aspect angle metadata, in degrees when numeric.
    #[serde(default = "empty_metadata")]
    pub aspect_degrees: ModernAspectValue,
    /// Endpoint separation metadata, in degrees when numeric.
    #[serde(default = "empty_metadata")]
    pub diff: ModernAspectValue,
    /// Applying, separating or static metadata.
    #[serde(default)]
    pub aspect_movement: String,
}
fn default_point_ink() -> Option<String> {
    Some("var(--kerykeion-chart-color-paper-0, #333333)".to_owned())
}
fn default_aspect_ink() -> Option<String> {
    Some("var(--kerykeion-modern-stroke, #b0b0bf)".to_owned())
}
/// One public modern-wheel point color declaration.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct ModernPointSetting {
    /// Point name, normalized by the shared drawing kernel.
    pub name: String,
    /// Ink; a missing key uses the renderer's default, while null remains null.
    #[serde(default = "default_point_ink")]
    pub color: Option<String>,
}
/// One public modern-wheel aspect color declaration.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct ModernAspectSetting {
    /// Aspect name matched by the shared drawing kernel.
    pub name: String,
    /// Ink; a missing key uses the renderer's default, while null disables it.
    #[serde(default = "default_aspect_ink")]
    pub color: Option<String>,
}

/// Orientation, glyph size and optional ink for a modern wheel.
#[derive(Clone, Copy, Debug)]
pub struct ModernWheelLayout<Size = GlyphSize> {
    /// Seventh-house cusp in degrees, used to orient the wheel.
    pub seventh: f64,
    /// Whether to paint the zodiac background ring.
    pub ring: bool,
    /// Whether to paint glyphs for station and motion states.
    pub motion: bool,
    /// Whether to dash the chords of separating aspects.
    pub movement: bool,
    /// Glyph size used to lay out point markers.
    pub glyph_size: Size,
}

/// Display settings supplied by the caller of a modern wheel.
#[derive(Clone, Copy, Debug)]
pub struct ModernWheelSettings<'a> {
    /// Per-point CSS ink in the caller's row order.
    pub points: &'a [ModernPointSetting],
    /// Per-aspect CSS ink in the caller's row order.
    pub aspects: &'a [ModernAspectSetting],
}

/// Resolved ink supplied to a modern wheel using computed aspects.
#[derive(Clone, Copy, Debug)]
pub struct ModernWheelPalette<'a> {
    /// Point names to CSS ink.
    pub points: &'a HashMap<String, String>,
    /// Aspect names to CSS ink.
    pub aspects: &'a HashMap<String, String>,
    /// CSS ink for a point with no configured color.
    pub fallback: &'a str,
}

/// Render a supplied modern wheel with explicitly converted public settings.
/// Longitudes are degrees; all geometry remains in the existing shared kernel.
/// Unknown glyph sizes return the same named-key error as the public table.
/// Missing, null and empty ink disable an aspect before endpoint validation.
/// Checked geometry and indexing failures are returned without retries.
pub fn draw_modern_single_parts(
    points: &[&ChartPoint],
    houses: &[&ChartPoint],
    aspects: &[ModernAspect],
    layout: ModernWheelLayout<&str>,
    settings: ModernWheelSettings<'_>,
    gauquelin: bool,
    cusps: Option<&[f64]>,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    let ModernWheelLayout {
        seventh,
        ring,
        motion,
        movement,
        glyph_size,
    } = layout;
    let ModernWheelSettings {
        points: point_settings,
        aspects: aspect_settings,
    } = settings;
    if !matches!(glyph_size, "small" | "medium" | "large") {
        return Err(
            crate::rendering::aspect_grids::AspectListError::TemplateKey(glyph_size.to_owned()),
        );
    }
    use super::wheel::modern;
    let aspects = aspects
        .iter()
        .map(modern::sections::AspectRef::Supplied)
        .collect::<Vec<_>>();
    let point_colors = supplied_point_colors(point_settings);
    let aspect_colors = aspect_settings
        .iter()
        .map(|v| (v.name.clone(), v.color.clone()))
        .collect();
    modern::render(modern::Wheel {
        points,
        houses,
        aspects: &aspects,
        point_colors: &point_colors,
        aspect_colors: &aspect_colors,
        seventh,
        background: ring,
        motion,
        movement,
        glyph_size: supplied_size(glyph_size),
        kind: modern::WheelKind::Single { gauquelin, cusps },
    })
}

/// Render a supplied dual modern wheel using the same typed section kernel.
/// Longitudes are degrees, and the first subject owns the cusp ring. No subject
/// calculation or ephemeris lookup occurs. Missing, null and empty ink
/// disable an aspect before endpoint validation. Returns checked geometry errors.
pub fn draw_modern_dual_parts(
    first: &[&ChartPoint],
    houses: &[&ChartPoint],
    second: &[&ChartPoint],
    aspects: &[ModernAspect],
    layout: ModernWheelLayout<&str>,
    settings: ModernWheelSettings<'_>,
    chart_type: &str,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    let ModernWheelLayout {
        seventh,
        ring,
        motion,
        movement,
        glyph_size,
    } = layout;
    let ModernWheelSettings {
        points: point_settings,
        aspects: aspect_settings,
    } = settings;
    if !matches!(glyph_size, "small" | "medium" | "large") {
        return Err(
            crate::rendering::aspect_grids::AspectListError::TemplateKey(glyph_size.to_owned()),
        );
    }
    use super::wheel::modern;
    let aspects = aspects
        .iter()
        .map(modern::sections::AspectRef::Supplied)
        .collect::<Vec<_>>();
    let point_colors = supplied_point_colors(point_settings);
    let aspect_colors = aspect_settings
        .iter()
        .map(|v| (v.name.clone(), v.color.clone()))
        .collect();
    modern::render(modern::Wheel {
        points: first,
        houses,
        aspects: &aspects,
        point_colors: &point_colors,
        aspect_colors: &aspect_colors,
        seventh,
        background: ring,
        motion,
        movement,
        glyph_size: supplied_size(glyph_size),
        kind: modern::WheelKind::Dual { second, chart_type },
    })
}

/// Draw the modern cusp ring: the outermost ring with zodiac sign glyphs and
/// cusp degree/minute readings (ring 1).
///
/// Each house cusp gets a `Cusp` group carrying `[minutes'][sign][degrees°]`
/// spread around the cusp line, with the shrink-fit device (`fit`),
/// the `_cusp_lanes` stagger, the intercepted-sign pass and the
/// upper/lower-half layouts. `houses` are the ordered house points
/// (carrying the `kr:*` metadata); `horoscope_id` is the owner subject id
/// emitted as `kr:horoscope` on each `Cusp` (`"0"` = first subject,
/// `"1"` = second), matching the classic engine.
///
/// Port of `draw_modern._draw_cusp_ring`. The divider lines live on the
/// house ring and the planet-ring division lines, like the source — this
/// ring carries the annulus background, the readings and the intercepted
/// signs only.
///
/// A cusp's reading is a spread, not one string: minutes at −4°(scaled),
/// the sign glyph on the line, degrees at +4°, so each one occupies about
/// thirteen degrees of ring at full size. The ring answers crowding by
/// resizing itself with one factor for all twelve — a ring of readings at
/// four different sizes looks like a mistake — and, past the stagger scale,
/// by alternating the crowded readings between two radial lanes. Only the
/// last of the three cases still has a floor (`CUSP_MIN_SCALE`), for skies
/// no arrangement can fix.
///
/// ```rust
/// use kerykeion_core::rendering::charts::draw_modern_cusp_ring;
/// use kerykeion_core::foundation::angles::point_from_degree;
/// use kerykeion_core::foundation::points::PointType;
/// let houses: Vec<kerykeion_core::foundation::models::ChartPoint> = (0..12)
///     .map(|i| point_from_degree(i as f64 * 30.0, "First_House", PointType::House).unwrap())
///     .collect();
/// let refs: Vec<&kerykeion_core::foundation::models::ChartPoint> = houses.iter().collect();
/// let svg = draw_modern_cusp_ring(&refs, 180.0, true, Some("0")).unwrap();
/// assert_eq!(svg.matches("kr:node=\"Cusp\"").count(), 12);
/// assert!(svg.contains("kr:horoscope=\"0\""));
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn draw_modern_cusp_ring(
    houses: &[&ChartPoint],
    seventh_house_degree_ut: f64,
    show_zodiac_background_ring: bool,
    horoscope_id: Option<&str>,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    use super::wheel::modern::sections;
    sections::cusp_ring(
        houses,
        seventh_house_degree_ut,
        show_zodiac_background_ring,
        horoscope_id,
    )
}

/// Draw the modern white graduated annulus using three dashed full circles.
/// The 360/72/36 evenly spaced marks represent 1°/5°/10°. Dash lengths and
/// stroke widths are SVG units in the 100-unit wheel; the ring is independent
/// of cusp longitude, so the graduations remain uniform on unequal houses.
#[cfg(test)]
pub(super) fn draw_modern_ruler_ring()
-> Result<String, crate::rendering::aspect_grids::AspectListError> {
    Ok(crate::rendering::modern_planet_ring::native_ruler_ring())
}

/// Draw the filled house annulus, cusp dividers and twelve upright numbers.
/// Radii and `text_y` are SVG units in the 100-unit wheel; cusps are absolute
/// zodiac degrees. Numbers use the true house direction and least-movement
/// spreading, reserving the width of "12" at the emitted font size. The
/// compensating rotations keep each number upright after the wheel's -90°
/// rotation. Angular houses use the heavier divider; owner metadata identifies
/// the first subject. The pure reference caller supplies the same explicit
/// inner divider radius and first-subject id as its pinned fixture generator.
/// Invalid cusp counts retain the checked Source geometry error.
/// # Errors
///
/// Propagates checked scalar, division, math-domain and subscript failures from
/// the consumed shared geometry policy before returning an SVG/placement value.
#[cfg(test)]
pub(super) fn draw_modern_house_number_ring(
    cusps: &[f64],
    _house_numbers: &[u8],
    seventh_house_degree_ut: f64,
    house_inner_r: f64,
    house_outer_r: f64,
    text_y: f64,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    use super::wheel::modern::sections;
    sections::house_ring(sections::HouseRing {
        cusps,
        seventh: seventh_house_degree_ut,
        line_inner: house_inner_r,
        numbers: true,
        inner: house_inner_r,
        outer: house_outer_r,
        text_y,
        owner: Some("0"),
    })
}

/// Wheel-angle midpoint of Gauquelin sector `i` (0-indexed).
///
/// The midpoint of the descending span from boundary `i` to boundary
/// `i + 1` (wrapping past sector 36 to sector 1), so the sector number
/// sits centred in its own wedge.
///
/// Port of `draw_modern._gauquelin_sector_mid_angle`.
///
/// ```rust
/// use kerykeion_core::rendering::charts::modern_gauquelin_sector_mid_angle;
/// let wheel: Vec<f64> = (0..36).map(|i| (360.0 - i as f64 * 10.0) % 360.0).collect();
/// assert!((modern_gauquelin_sector_mid_angle(&wheel, 0).unwrap() - 355.0).abs() < 1e-9);
/// assert!((modern_gauquelin_sector_mid_angle(&wheel, 35).unwrap() - 5.0).abs() < 1e-9);
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn modern_gauquelin_sector_mid_angle(
    cusps_wheel: &[f64],
    i: usize,
) -> Result<f64, crate::rendering::aspect_grids::AspectListError> {
    super::wheel::houses::midpoint(cusps_wheel, i)
}

/// Draw the modern Gauquelin cusp ring: 36 sector lines with sector numbers.
///
/// Replaces the 12-house cusp ring on Gauquelin charts. Angular sectors
/// (1, 10, 19, 28) draw thicker lines and bold numbers; each number sits
/// at its sector midpoint, counter-rotated upright against the wheel
/// rotation. The source's `show_zodiac_background_ring` parameter is
/// omitted: the pin accepts it but never reads it.
///
/// Port of `draw_modern._draw_gauquelin_cusp_ring`.
///
/// ```rust
/// use kerykeion_core::rendering::charts::draw_modern_gauquelin_cusp_ring;
/// let svg = draw_modern_gauquelin_cusp_ring(120.0, None).unwrap();
/// assert_eq!(svg.matches("<line").count(), 36);
/// assert!(svg.contains(">1</text>"));
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn draw_modern_gauquelin_cusp_ring(
    seventh_house_degree_ut: f64,
    gauquelin_cusps: Option<&[f64]>,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    use super::wheel::modern::sections;
    sections::gauquelin_cusp_ring(seventh_house_degree_ut, gauquelin_cusps)
}

/// Draw the modern Gauquelin house ring: 36 sector markers.
///
/// Replaces the house-number ring on Gauquelin charts: 36 division lines
/// with angular sectors (1, 10, 19, 28) drawn heavier, over the house-ring
/// fill. Carries no numbers; the sector identities live in the cusp ring
/// above.
///
/// Port of `draw_modern._draw_gauquelin_house_ring`.
///
/// ```rust
/// use kerykeion_core::rendering::charts::draw_modern_gauquelin_house_ring;
/// let svg = draw_modern_gauquelin_house_ring(120.0, None).unwrap();
/// assert_eq!(svg.matches("<line").count(), 36);
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn draw_modern_gauquelin_house_ring(
    seventh_house_degree_ut: f64,
    gauquelin_cusps: Option<&[f64]>,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    use super::wheel::modern::sections;
    sections::gauquelin_house_ring(seventh_house_degree_ut, gauquelin_cusps)
}

/// Draw the 36 transparent Gauquelin-sector wedges for pointer targeting.
///
/// The Gauquelin variant of the house click-sectors: on a Gauquelin chart
/// the visible cusp/house rings are the 36-sector variants, so the hit
/// areas must match them. Each wedge is tagged
/// `kr:node="GauquelinSector"` with its 1-based `kr:sector`. Cusps
/// descend (diurnal direction), so both arc sweeps run opposite to the
/// 12-house wedges and the span reads start-minus-end.
///
/// Port of `draw_modern._draw_gauquelin_sectors_modern`. `inner_r` /
/// `outer_r` are the house-ring inner edge and the cusp-ring outer edge
/// (the source defaults `R_HOUSE_INNER` / `R_CUSP_OUTER`; its caller
/// passes the outer radius explicitly).
///
/// ```rust
/// use kerykeion_core::rendering::charts::draw_modern_gauquelin_sectors;
/// let svg = draw_modern_gauquelin_sectors(120.0, None, 19.5, 50.0).unwrap();
/// assert_eq!(svg.matches("kr:node=\"GauquelinSector\"").count(), 36);
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn draw_modern_gauquelin_sectors(
    seventh_house_degree_ut: f64,
    gauquelin_cusps: Option<&[f64]>,
    inner_r: f64,
    outer_r: f64,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    use super::wheel::modern::sections;
    sections::gauquelin_sectors(seventh_house_degree_ut, gauquelin_cusps, inner_r, outer_r)
}

/// Whether the twelve modern click wedges cover any longitude more than once.
///
/// Port of the `draw_modern._wedges_overlap` predicate (imported there from
/// `utils`): twelve arcs that run the same way and add to a full turn share
/// only their endpoints, and any other ring has at least one longitude under
/// two wedges at once. An empty ring trivially overlaps, like the source's
/// `len(set([])) != 1`.
#[cfg(test)]
pub(super) fn modern_wedges_overlap(
    spans: &[f64],
    reversed_wedges: &[bool],
) -> Result<bool, crate::rendering::aspect_grids::AspectListError> {
    Ok(super::wheel::houses::overlap(spans, reversed_wedges))
}

/// Draw the twelve transparent house-sector wedges for interactive
/// highlighting (modern style).
///
/// `cusps` are the twelve ordered cusp longitudes; `seventh_house_degree_ut`
/// orients the wheel. Each wedge is tagged `kr:node="HouseSector"` with its
/// 1-based `kr:house` (plus `kr:horoscope` when `horoscope_id` is set, as the
/// dual-wheel caller passes `"0"`). Wedges narrower than
/// [`super::MINIMUM_WEDGE_SPAN_DEGREES`] are widened through
/// [`super::separate_collapsed_wedges`] so they stay clickable; where the ring does
/// not tile, the sub-minimum arm moves only the wedge's own end and the
/// widest-first repaint puts the narrowest wedge on top, like the source.
/// A cusp count other than twelve yields no wedges (the cusp/house rings
/// degrade the same way; the source indexes twelve unconditionally).
///
/// Port of `draw_modern._draw_house_sectors_modern`. `inner_r` / `outer_r`
/// are the house-ring inner edge and the cusp-ring outer edge (the source
/// defaults `R_HOUSE_INNER` / `R_CUSP_OUTER`; the dual caller passes the
/// synastric inner radius explicitly).
///
/// ```rust
/// use kerykeion_core::rendering::charts::draw_modern_house_sectors;
/// let cusps = [100.0, 125.5, 150.3, 175.0, 200.7, 225.2, 280.0, 305.5, 330.3, 355.0, 20.7, 60.2];
/// let svg = draw_modern_house_sectors(&cusps, 280.0, 19.5, 50.0, None).unwrap();
/// assert_eq!(svg.matches("kr:node=\"HouseSector\"").count(), 12);
/// ```
/// # Errors
///
/// Propagates checked scalar, division, math-domain and subscript failures from
/// the consumed shared geometry policy before returning an SVG/placement value.
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn draw_modern_house_sectors(
    cusps: &[f64],
    seventh_house_degree_ut: f64,
    inner_r: f64,
    outer_r: f64,
    horoscope_id: Option<&str>,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    use super::wheel::modern::sections;
    sections::house_sectors(
        cusps,
        seventh_house_degree_ut,
        inner_r,
        outer_r,
        horoscope_id,
    )
}

/// Draw the modern aspect core: chord lines inside `core_radius` with small
/// glyphs at the chord midpoints.
///
/// Port of `draw_modern._draw_aspect_core` (`core_radius` is `R_ASPECT` on
/// single wheels, `SYN_R_ASPECT` on dual wheels). Chords compute on the
/// wheel circle and are then mapped into the `ASPECT_CORE_SCALE` local
/// frame; each aspect group carries the
/// `translate(CENTER CENTER) scale(s) translate(-CENTER -CENTER)` transform
/// so the scaled frame stays centred on the wheel — a bare `scale(s)`
/// would drag every chord toward the SVG origin.
/// `aspect_name_inks` maps aspect names to line/glyph ink (the drawer's
/// resolved settings, defaults first so custom entries win, like the
/// source's `color_map`); an aspect whose name is absent — declination
/// parallels with the default set, unknown names — draws nothing, and an
/// entry with an empty ink is skipped, both like the source. Icons resolve
/// their glyph id through [`super::modern_aspect_symbol_degrees`] and dedupe
/// same-type icons closer than [`super::MODERN_ASPECT_ICON_COLLISION`].
/// `show_aspect_movement` dashes separating lines with a
/// `stroke-dasharray` attribute (source default `false`).
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn draw_modern_aspect_core(
    aspects: &[Aspect],
    aspect_name_inks: &HashMap<String, String>,
    seventh_house_degree_ut: f64,
    core_radius: f64,
    show_aspect_movement: bool,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    use super::wheel::modern::sections;
    let aspects = aspects
        .iter()
        .map(sections::AspectRef::Computed)
        .collect::<Vec<_>>();
    let colors = aspect_name_inks
        .iter()
        .map(|(name, color)| (name.clone(), Some(color.clone())))
        .collect();
    sections::aspect_core(
        &aspects,
        &colors,
        seventh_house_degree_ut,
        core_radius,
        show_aspect_movement,
    )
}

/// Generate the complete modern concentric-rings horoscope content.
///
/// Single-wheel natal arm of `draw_modern.draw_modern_horoscope`: background
/// circle, cusp ring, ruler ring, planet band, house numbers and aspect
/// core, optionally wrapped in the zodiac-background ring (which scales the
/// inner chart by [`super::MODERN_ZODIAC_BG_SCALE`]). The root carries
/// `kr:node="ModernHoroscope"`, the `-90°` rotation putting the Ascendant
/// at 9 o'clock, and `kr:glyphsize` for non-default sizes only.
///
/// `houses` are the ordered house points (carrying the `kr:*` metadata the
/// cusp ring stamps); the cusp longitudes read off them double as the
/// division-line source for the planet band. `show_motion_state` opts the
/// marker row into station labels.
/// `show_aspect_movement` dashes separating lines in the aspect core,
/// leaving applying aspects solid (source default `false`).
/// `gauquelin_sectors` with `gauquelin_cusps` swaps the 12-house cusp,
/// division-line, house-number and click-sector layers for the 36-sector
/// Gauquelin variants (see [`draw_modern_gauquelin_cusp_ring`]); the
/// drawer sets them from the subject's Gauquelin state, like the source's
/// `_generate_modern_content`.
///
/// Dual wheels draw through [`draw_modern_dual_horoscope`], which never
/// takes the Gauquelin arms, like the source.
/// # Errors
///
/// Propagates checked scalar, division, math-domain and subscript failures from
/// the consumed shared geometry policy before returning an SVG/placement value.
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn draw_modern_horoscope(
    points: &[&ChartPoint],
    houses: &[&ChartPoint],
    aspects: &[Aspect],
    layout: ModernWheelLayout,
    palette: ModernWheelPalette<'_>,
    gauquelin_sectors: bool,
    gauquelin_cusps: Option<&[f64]>,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    let ModernWheelLayout {
        seventh: seventh_house_degree_ut,
        ring: show_zodiac_background_ring,
        motion: show_motion_state,
        movement: show_aspect_movement,
        glyph_size,
    } = layout;
    let ModernWheelPalette {
        points: colors,
        aspects: aspect_name_inks,
        fallback: fallback_color,
    } = palette;
    use super::wheel::modern;
    let aspects = aspects
        .iter()
        .map(modern::sections::AspectRef::Computed)
        .collect::<Vec<_>>();
    let point_colors = point_colors(points.iter().copied(), colors, fallback_color);
    let aspect_colors = aspect_name_inks
        .iter()
        .map(|(name, color)| (name.clone(), Some(color.clone())))
        .collect();
    modern::render(modern::Wheel {
        points,
        houses,
        aspects: &aspects,
        point_colors: &point_colors,
        aspect_colors: &aspect_colors,
        seventh: seventh_house_degree_ut,
        background: show_zodiac_background_ring,
        motion: show_motion_state,
        movement: show_aspect_movement,
        glyph_size,
        kind: modern::WheelKind::Single {
            gauquelin: gauquelin_sectors,
            cusps: gauquelin_cusps,
        },
    })
}

/// Dual-wheel arm of `draw_modern.draw_modern_dual_horoscope`: the flat
/// concentric dual-ring layout on the `100 × 100` canvas.
///
/// The first subject owns the inner planet ring (`15.5–29.5`) and the
/// shared cusp/ruler/house rings; the second subject owns the outer planet
/// ring (`29.5–44.652`, flush against the ruler); cross-chart aspects draw
/// in the smaller (`12.5`) core. The root carries
/// `kr:node="ModernDualHoroscope"`, the source `kr:charttype` (`"Transit"`,
/// `"Synastry"`, `"Progression"` or `"DualReturnChart"`), the `-90°`
/// rotation putting the Ascendant at 9 o'clock, and `kr:glyphsize` for
/// non-default sizes only.
///
/// The ring helpers are the content-aware emitters the single-wheel
/// [`draw_modern_horoscope`] uses: each ring's clusters place from their
/// measured ink through the `dual_outer` / `dual_inner` profiles, the
/// planet rings stamp their owner as `kr:horoscope` (`"0"` first, `"1"`
/// second), `cusps_first` doubles as both rings' division-line source, and
/// `show_motion_state` opts the marker rows into station labels.
/// `show_aspect_movement` dashes separating lines in the aspect core,
/// leaving applying aspects solid (source default `false`). The
/// transparent 12-house click sectors ride after the house-number ring with
/// the synastric inner radius, stamped `kr:horoscope="0"`; the dual-wheel
/// Gauquelin arms do not exist upstream (no gap).
///
/// # Example
///
/// ```rust
/// use kerykeion_core::rendering::charts::{draw_modern_dual_horoscope, GlyphSize, ModernWheelLayout, ModernWheelPalette};
/// use kerykeion_core::subjects::chart_data::ChartType;
/// use kerykeion_core::foundation::angles::point_from_degree;
/// use kerykeion_core::foundation::enums::HouseName;
/// use kerykeion_core::foundation::points::PointType;
/// use std::collections::HashMap;
/// let colors: HashMap<String, String> = HashMap::new();
/// let aspect_name_inks: HashMap<String, String> = HashMap::new();
/// let houses: Vec<_> = HouseName::ORDERED.iter().enumerate()
///     .map(|(i, house)| point_from_degree(i as f64 * 30.0, house.as_str(), PointType::House).unwrap())
///     .collect();
/// let house_refs: Vec<_> = houses.iter().collect();
/// let svg = draw_modern_dual_horoscope(
///     &[], &[], &house_refs, &[],
///     ModernWheelLayout {
///         seventh: 300.0, ring: true, motion: false, movement: false,
///         glyph_size: GlyphSize::Medium,
///     },
///     ModernWheelPalette { points: &colors, aspects: &aspect_name_inks, fallback: "#000" },
///     ChartType::Transit,
/// ).unwrap();
/// assert!(svg.contains(r#"kr:node="ModernDualHoroscope" kr:charttype="Transit""#));
/// ```
/// # Errors
///
/// Propagates checked scalar, division, math-domain and subscript failures from
/// the consumed shared geometry policy before returning an SVG/placement value.
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn draw_modern_dual_horoscope(
    points_first: &[&ChartPoint],
    points_second: &[&ChartPoint],
    houses_first: &[&ChartPoint],
    aspects: &[Aspect],
    layout: ModernWheelLayout,
    palette: ModernWheelPalette<'_>,
    chart_type: ChartType,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    let ModernWheelLayout {
        seventh: seventh_house_degree_ut,
        ring: show_zodiac_background_ring,
        motion: show_motion_state,
        movement: show_aspect_movement,
        glyph_size,
    } = layout;
    let ModernWheelPalette {
        points: colors,
        aspects: aspect_name_inks,
        fallback: fallback_color,
    } = palette;
    use super::wheel::modern;
    let aspects = aspects
        .iter()
        .map(modern::sections::AspectRef::Computed)
        .collect::<Vec<_>>();
    let point_colors = point_colors(
        points_first.iter().chain(points_second).copied(),
        colors,
        fallback_color,
    );
    let aspect_colors = aspect_name_inks
        .iter()
        .map(|(name, color)| (name.clone(), Some(color.clone())))
        .collect();
    modern::render(modern::Wheel {
        points: points_first,
        houses: houses_first,
        aspects: &aspects,
        point_colors: &point_colors,
        aspect_colors: &aspect_colors,
        seventh: seventh_house_degree_ut,
        background: show_zodiac_background_ring,
        motion: show_motion_state,
        movement: show_aspect_movement,
        glyph_size,
        kind: modern::WheelKind::Dual {
            second: points_second,
            chart_type: chart_type.as_str(),
        },
    })
}

/// Resolve a glyph-size spelling after the public named-key check above.
fn supplied_size(value: &str) -> GlyphSize {
    match value {
        "small" => GlyphSize::Small,
        "large" => GlyphSize::Large,
        _ => GlyphSize::Medium,
    }
}
/// Input settings keep last-name-wins order and distinguish null from absence.
fn supplied_point_colors(values: &[ModernPointSetting]) -> HashMap<String, Option<String>> {
    values
        .iter()
        .map(|v| (v.name.to_lowercase().replace(' ', "_"), v.color.clone()))
        .collect()
}
/// Project already resolved native point ink using the same public name keys.
fn point_colors<'a>(
    points: impl Iterator<Item = &'a ChartPoint>,
    colors: &HashMap<String, String>,
    fallback: &str,
) -> HashMap<String, Option<String>> {
    points
        .map(|p| {
            (
                p.name.to_lowercase().replace(' ', "_"),
                Some(
                    colors
                        .get(&p.name)
                        .map_or(fallback, String::as_str)
                        .to_owned(),
                ),
            )
        })
        .collect()
}
