//! Shared numerical, geometric and formatting utilities.
//!
//! Canonical home of the helpers from `kerykeion.utilities.core` that more
//! than one family needs, plus the terrestrial-frame constants from the same
//! module. Several of these arrived earlier as private copies inside single
//! families (`wrap_180`, `circular_mean`, `jd_to_iso_utc`); those copies now
//! delegate here so the transforms cannot drift apart again.
//!
//! # Scope and explicit gaps
//!
//! Ported here: `wrap_180`, `circular_mean`, `circular_sort`,
//! `is_point_between`, `normalize_zodiac_type`, `get_number_from_name`,
//! `get_house_name`, `get_house_number`, `strip_illegal_control_chars`,
//! logging-level parsing (adapted, see [`parse_log_level`]),
//! `format_absolute_degrees`, `format_degrees_below_bound`,
//! `format_timedelta_hhmm`, `format_iso_display`, `extract_year_from_iso`,
//! `inline_css_variables_in_svg`, `check_and_adjust_polar_latitude`, the
//! lunation-day index helpers (`_get_lunar_phase_index`,
//! `get_moon_emoji_from_phase_int`, `get_moon_phase_name_from_phase_int`),
//! `resolve_sect_is_diurnal`, the subject point-list readers
//! (`get_houses_list`, `get_available_astrological_points_list`),
//! `TERRESTRIAL_PERSPECTIVES`, the shared bankers-rounding helper
//! [`round_half_even`](crate::foundation::numbers::round_half_even), and the ISO-8601 duration serde module
//! [`iso_duration_opt`] (a Rust-side serialization shape with no pin
//! symbol: pydantic `timedelta` JSON behaviour, covered by the duration serialization tests).
//!
//! Already owned elsewhere and only referenced here: `normalize_degree`,
//! `angular_separation`, `house_spans`, `cusps_are_a_house_division`,
//! `coincident_cusp_groups`, `angle_is_its_cusp`, `angle_house_identities`,
//! `get_planet_house` (as [`crate::foundation::angles::planet_house`]), the
//! degree-based lunar-phase windows and `calculate_moon_phase`
//! ([`crate::foundation::angles`]), `classify_motion_state` ([`crate::foundation::angles`]),
//! `validate_latitude`, `validate_longitude_strict`, `normalize_longitude`
//! ([`crate::foundation::angles`]), the Julian-day calendar core ([`crate::foundation::time`]),
//! `find_common_active_points` ([`crate::analysis::aspects`]),
//! `distribute_percentages_to_100` ([`crate::subjects::chart_data`]),
//! `has_terrestrial_frame` ([`crate::subjects::chart_data`]),
//! `require_same_frame` ([`crate::analysis::aspects`]), `datetime_to_julian` /
//! `julian_to_datetime` (as [`crate::foundation::angles::julian_day_from_utc`] and
//! [`crate::foundation::time::julian_day_to_iso_datetime`], proleptic-Gregorian both
//! ways), and the predictive range helpers
//! ([`crate::techniques::predictive`]). Timezone fold/gap diagnosis lives in
//! [`crate::foundation::time`]; the ephemeris-data downloader maps to the data-path
//! diagnostics owned by the adapter crates.

use std::collections::HashMap;

pub mod css_protocol;

pub mod utility_ingress;
use std::time::Duration;

use crate::configuration::settings::POLAR_LATITUDE_LIMIT;
use crate::foundation::enums::{HouseName, ZodiacType};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::{ChartPoint, Subject};
use crate::foundation::points::{LunarPhaseEmoji, LunarPhaseName};

/// Sum caller-ordered binary64 terms with the existing compensated owner.
/// The original units are retained; empty input is zero and non-finite values
/// follow the same documented accumulation. This is not arbitrary-precision
/// summation and performs no conversion, validation, sorting or IO.
pub fn sum_floats(values: impl IntoIterator<Item = f64>) -> f64 {
    super::numbers::compensated_sum(values)
}

// ---------------------------------------------------------------------------
// Circular arithmetic
// ---------------------------------------------------------------------------

/// Wrap an angle in degrees into the signed range `[-180, 180)`.
///
/// Exactly 180° maps to −180° (the same meridian/separation). Rust
/// `rem_euclid` on the positive divisor reproduces Python floor-modulo here;
/// a naive `%` remainder keeps the dividend's sign and would e.g. map
/// −190° to −190° instead of 170°.
pub fn wrap_180(angle: f64) -> f64 {
    (angle + 180.0).rem_euclid(360.0) - 180.0
}

/// Circular mean of two longitudes, in `[0, 360)`.
///
/// Port of `circular_mean`: the vector mean, which handles the 0°/360° seam
/// correctly. Exactly antipodal inputs (180° apart, resultant below 1e-12)
/// have no unique circular mean and resolve deterministically to the plain
/// average of the normalized positions. A result that rounds to exactly
/// 360.0 folds back to 0.0.
pub fn circular_mean(first: f64, second: f64) -> f64 {
    /// Keep scalar sine separate from cosine: the paired Darwin primitive
    /// can round differently and change the final midpoint longitude.
    #[inline(never)]
    fn scalar_sine(radians: f64) -> f64 {
        radians.sin()
    }

    let first_rad = first.to_radians();
    let second_rad = second.to_radians();
    let x = (first_rad.cos() + second_rad.cos()) / 2.0;
    let y = (scalar_sine(first_rad) + scalar_sine(second_rad)) / 2.0;
    if x.hypot(y) < 1e-12 {
        return crate::foundation::angles::modulo_degrees(
            (crate::foundation::angles::modulo_degrees(first)
                + crate::foundation::angles::modulo_degrees(second))
                / 2.0,
        );
    }
    let mut mean = y.atan2(x).to_degrees();
    if mean < 0.0 {
        mean += 360.0;
    }
    crate::foundation::angles::modulo_degrees(mean)
}

/// Sort longitudes in circular clockwise progression from the first element.
///
/// Port of `circular_sort`: the first element stays first (it is the
/// reference); the rest order by clockwise distance from it with a stable
/// sort, so equal distances keep their input order.
///
/// The source rejects an empty list and non-numeric elements with
/// `ValueError`. An empty slice is the same error here; non-numeric elements
/// are unrepresentable in a typed `&[f64]`, and non-finite ones (`NaN`,
/// infinities) are rejected explicitly instead of sorting unpredictably.
pub fn circular_sort(degrees: &[f64]) -> Result<Vec<f64>> {
    Ok(circular_sort_indices(degrees)?
        .into_iter()
        .map(|index| degrees[index])
        .collect())
}

/// Stable circular ordering as original zero-based input indices.
///
/// The first item remains first; the rest sort by clockwise distance in degrees.
/// Empty or non-finite input returns the same admission error as circular_sort.
/// Returning indices lets typed boundaries preserve original scalar types.
pub fn circular_sort_indices(degrees: &[f64]) -> Result<Vec<usize>> {
    circular_indices_from_normalized(
        &degrees
            .iter()
            .map(|value| crate::foundation::angles::modulo_degrees(*value))
            .collect::<Vec<_>>(),
    )
}

/// One stable sort over already normalized concrete degree inputs.
fn circular_indices_from_normalized(degrees: &[f64]) -> Result<Vec<usize>> {
    if degrees.is_empty() {
        return Err(KerykeionError::InvalidConfiguration(
            "Input list cannot be empty".into(),
        ));
    }
    if let Some(bad) = degrees.iter().find(|value| !value.is_finite()) {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "All elements must be finite numbers, found: {bad}"
        )));
    }
    let mut indices: Vec<usize> = (0..degrees.len()).collect();
    let reference = degrees[0];
    indices[1..].sort_by(|first, second| {
        let distance = |index: usize| {
            let delta = degrees[index] - reference;
            if delta < 0.0 { delta + 360.0 } else { delta }
        };
        distance(*first)
            .partial_cmp(&distance(*second))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(indices)
}

/// Whether `candidate` lies on the circle arc from `start` to `end`.
///
/// Port of `is_point_between`: the arc is start-inclusive and end-exclusive
/// (a candidate within floating-point closeness of `start` belongs to the
/// arc, one close to `end` does not). A span wider than 180° is rejected
/// unless `allow_reflex` is set — quadrant house systems never produce one,
/// while non-quadrant systems (e.g. Horizon) legitimately do.
pub fn is_point_between(
    start_angle: f64,
    end_angle: f64,
    candidate: f64,
    allow_reflex: bool,
) -> Result<bool> {
    point_between_normalized(
        crate::foundation::angles::modulo_degrees(start_angle),
        crate::foundation::angles::modulo_degrees(end_angle),
        crate::foundation::angles::modulo_degrees(candidate),
        allow_reflex,
    )
}

/// Arc membership after the caller's single typed normalization stage.
fn point_between_normalized(start: f64, end: f64, target: f64, allow_reflex: bool) -> Result<bool> {
    let span = (end - start).rem_euclid(360.0);
    if span > 180.0 && !allow_reflex {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "The angle between start and end point is not allowed to exceed 180°, yet is: {span}"
        )));
    }
    if is_close(target, start) {
        return Ok(true);
    }
    if is_close(target, end) {
        return Ok(false);
    }
    Ok((target - start).rem_euclid(360.0) < span)
}

/// Python `math.isclose` with the call site's tolerances
/// (`rel_tol=1e-9`, `abs_tol=1e-12`).
fn is_close(a: f64, b: f64) -> bool {
    (a - b).abs() <= (1e-9 * a.abs().max(b.abs())).max(1e-12)
}

/// Admit a bounded native fixed-format precision.
/// Negative precision retains the public formatting ValueError; excessive
/// output sizes fail clearly rather than allocating an unbounded string.
pub fn degree_precision(decimals: i64) -> Result<usize> {
    if decimals < 0 {
        return Err(KerykeionError::InvalidConfiguration(
            "Format specifier missing precision".into(),
        ));
    }
    usize::try_from(decimals)
        .ok()
        .filter(|value| *value <= 1024)
        .ok_or_else(|| {
            KerykeionError::InvalidConfiguration(
                "degree formatting precision must not exceed 1024".into(),
            )
        })
}

/// Normalize a signed input index for an admitted ordinary sequence length.
/// Negative indices count from the end; missing entries return a clear error.
pub fn checked_sequence_index(index: i64, len: usize) -> Result<usize> {
    let index = if index < 0 {
        len as i128 + i128::from(index)
    } else {
        i128::from(index)
    };
    usize::try_from(index)
        .ok()
        .filter(|index| *index < len)
        .ok_or_else(|| KerykeionError::InvalidConfiguration("cusp index is out of range".into()))
}

/// A declared ordinary integer or binary64 degree input.
///
/// Integer modulo remains exact through the native i64 domain. This is owned
/// input data, not an arithmetic service or a caller-object protocol.
#[derive(Clone, Copy, Debug)]
pub enum DegreeInput {
    /// A Boolean accepted by the ordinary integer input domain.
    Boolean(bool),
    /// An ordinary integral degree value.
    Integer(i64),
    /// An ordinary floating degree value.
    Float(f64),
}

impl DegreeInput {
    /// Binary64 projection for operations with floating degree constants.
    pub fn real(self) -> f64 {
        match self {
            Self::Boolean(value) => u8::from(value) as f64,
            Self::Integer(value) => value as f64,
            Self::Float(value) => value,
        }
    }

    /// Reduce degrees with an integer divisor, preserving integral exactness.
    pub fn modulo(self) -> Self {
        match self {
            Self::Boolean(value) => Self::Integer(if value { 1 } else { 0 }),
            Self::Integer(value) => Self::Integer(value.rem_euclid(360)),
            Self::Float(value) => Self::Float(crate::foundation::angles::modulo_degrees(value)),
        }
    }

    /// Exact integral value when the input belongs to the integer domain.
    pub fn integer(self) -> Option<i64> {
        match self {
            Self::Boolean(value) => Some(if value { 1 } else { 0 }),
            Self::Integer(value) => Some(value),
            Self::Float(_) => None,
        }
    }

    /// Source-facing ordinary scalar text for application diagnostics.
    pub fn display(self) -> String {
        match self {
            Self::Boolean(value) => if value { "True" } else { "False" }.into(),
            Self::Integer(value) => value.to_string(),
            Self::Float(value) => crate::reports::report::python_float(value),
        }
    }
}

/// Shortest degree separation, retaining integral subtraction before float math.
pub fn angular_separation_inputs(first: DegreeInput, second: DegreeInput) -> f64 {
    let difference = match (first.integer(), second.integer()) {
        (Some(first), Some(second)) => (i128::from(first) - i128::from(second)) as f64,
        _ => first.real() - second.real(),
    };
    crate::foundation::angles::angular_separation(difference, 0.0)
}

/// Arc membership for the declared integer/float input domain.
///
/// Integer modulo remains integral; the shared arc kernel owns closeness and
/// membership. Refused reflex arcs retain the original integral/float span text.
pub fn point_between_inputs(
    start: DegreeInput,
    end: DegreeInput,
    target: DegreeInput,
    allow_reflex: bool,
) -> Result<bool> {
    let start = start.modulo();
    let end = end.modulo();
    let target = target.modulo();
    let span = match (start, end) {
        (DegreeInput::Integer(start), DegreeInput::Integer(end)) => {
            DegreeInput::Integer((end - start).rem_euclid(360))
        }
        _ => DegreeInput::Float((end.real() - start.real()).rem_euclid(360.0)),
    };
    if span.real() > 180.0 && !allow_reflex {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "The angle between start and end point is not allowed to exceed 180°, yet is: {}",
            span.display()
        )));
    }
    point_between_normalized(start.real(), end.real(), target.real(), true)
}

/// Lunar summary with exact integral Sun-Moon subtraction before modulo.
/// The shared lunar summary owns every phase/window decision and output field.
pub fn moon_phase_inputs(
    moon: DegreeInput,
    sun: DegreeInput,
) -> (crate::foundation::models::LunarPhase, DegreeInput) {
    match (moon.integer(), sun.integer()) {
        (Some(moon), Some(sun)) => {
            let separation = (i128::from(moon) - i128::from(sun)).rem_euclid(360) as i64;
            (
                crate::foundation::angles::calculate_moon_phase(separation as f64, 0.0),
                DegreeInput::Integer(separation),
            )
        }
        _ => {
            let phase = crate::foundation::angles::calculate_moon_phase(moon.real(), sun.real());
            let separation = DegreeInput::Float(phase.degrees_between_s_m);
            (phase, separation)
        }
    }
}

/// Circular stable input ordering retaining exact integer modulo.
///
/// The same index sorter owns the ordering; this projection only normalizes
/// concrete integer coordinates before conversion to binary64.
pub fn circular_sort_inputs(degrees: &[DegreeInput]) -> Result<Vec<usize>> {
    circular_indices_from_normalized(
        &degrees
            .iter()
            .map(|value| value.modulo().real())
            .collect::<Vec<_>>(),
    )
}

/// Validate an ordinary coordinate while retaining its diagnostic spelling.
/// Values are degrees; latitude is [-90,90], longitude is [-180,180].
pub fn validate_coordinate_input(value: DegreeInput, latitude: bool) -> Result<f64> {
    let result = if latitude {
        crate::foundation::angles::validate_latitude(value.real())
    } else {
        crate::foundation::angles::validate_longitude_strict(value.real())
    };
    result.map_err(|_| {
        let (label, limit) = if latitude {
            ("Latitude", 90)
        } else {
            ("Longitude", 180)
        };
        KerykeionError::InvalidCoordinates(format!(
            "{label} {} is out of range; it must be between -{limit} and {limit} degrees.",
            value.display()
        ))
    })
}

/// Apply the native polar cap and return its public optional log message.
/// Input and output are latitude degrees; invalid coordinates return unchanged
/// validation errors. Logging itself belongs to the calling application's sink.
pub fn polar_latitude_input(value: DegreeInput) -> Result<(f64, Option<String>)> {
    let latitude = validate_coordinate_input(value, true)?;
    let adjusted = latitude.clamp(-POLAR_LATITUDE_LIMIT, POLAR_LATITUDE_LIMIT);
    let message = (adjusted != latitude)
        .then(|| format!("Latitude capped at {adjusted:.0}° to keep house calculations stable."));
    Ok((adjusted, message))
}

/// Lookup a point identifier in a captured public configuration table.
/// Unknown names preserve the Kerykeion application diagnostic; the boundary
/// may attach the underlying missing-key cause without repeating the lookup.
pub fn configured_point_number(name: &str, table: &HashMap<String, i32>) -> Result<i32> {
    table.get(name).copied().ok_or_else(|| {
        KerykeionError::ApplicationError(format!("Error in getting number from name! Name: {name}"))
    })
}

/// House-name conversion retaining Boolean spelling in invalid-input errors.
/// The shared integer house declaration owns the 1 through 12 admission.
pub fn house_name_input(number: DegreeInput) -> Result<HouseName> {
    let value = number
        .integer()
        .and_then(|value| u8::try_from(value).ok())
        .and_then(|value| get_house_name(value).ok());
    value.ok_or_else(|| {
        KerykeionError::InvalidConfiguration(format!("Invalid house number: {}", number.display()))
    })
}

/// Resolve a house spelling with the shared closed house-name declaration.
pub fn house_number_from_name(name: &str) -> Result<u8> {
    HouseName::ORDERED
        .into_iter()
        .find(|house| house.as_str() == name)
        .map(HouseName::number)
        .ok_or_else(|| KerykeionError::InvalidConfiguration(format!("Invalid house name: {name}")))
}

/// Locate a planet in typed cusp data, retaining original scalar diagnostics.
/// Degrees and the public tolerance feed the existing native house kernel.
/// A no-house calculation failure formats the same declared list values;
/// short input retains the kernel's explicit admission error.
pub fn planet_house_inputs(
    planet: DegreeInput,
    cusps: &[DegreeInput],
    tolerance: f64,
) -> Result<HouseName> {
    let values = cusps.iter().map(|value| value.real()).collect::<Vec<_>>();
    crate::foundation::angles::planet_house_with_tolerances(
        planet.real(),
        &values,
        crate::configuration::settings::HOUSE_WINDING_TOLERANCE_DEGREES,
        tolerance,
    )
    .map_err(|error| match error {
        KerykeionError::BackendFailure(_) => KerykeionError::BackendFailure(format!(
            "Error in house calculation, planet: {}, houses: [{}]",
            planet.display(),
            cusps
                .iter()
                .map(|value| value.display())
                .collect::<Vec<_>>()
                .join(", ")
        )),
        other => other,
    })
}

/// Admit a declared phase day before the shared eight-phase lookup.
/// Days are 1 through 28; negatives and larger integers retain the same
/// application failure without narrowing to an unsigned C argument.
pub fn phase_day_input(day: DegreeInput) -> Result<u8> {
    let value = day
        .integer()
        .and_then(|day| u8::try_from(day).ok())
        .filter(|day| (1..=28).contains(day));
    value.ok_or_else(|| {
        KerykeionError::ApplicationError(format!(
            "Error in lunar phase calculation! Phase: {}",
            day.display()
        ))
    })
}

// ---------------------------------------------------------------------------
// Names, identifiers and types
// ---------------------------------------------------------------------------

/// Normalize a zodiac-type string to its canonical form.
///
/// Accepts any case plus the legacy `"tropic"` spelling (no surrounding
/// whitespace trimming, like the source); anything else is an `UnknownValue`
/// error naming the setting and value (rendered `'<value>' is not a valid
/// zodiac type!`). The source's accepted-values sentence is not carried in
/// the message; it lives in the doc-coverage map as a known adaptation.
pub fn normalize_zodiac_type(value: &str) -> Result<ZodiacType> {
    match value.to_ascii_lowercase().as_str() {
        "tropical" | "tropic" => Ok(ZodiacType::Tropical),
        "sidereal" => Ok(ZodiacType::Sidereal),
        _ => Err(KerykeionError::UnknownValue {
            setting: "zodiac type",
            value: value.to_owned(),
        }),
    }
}

/// Native ephemeris identifier for an astrological point name.
///
/// Port of `get_number_from_name` over the full `POINT_NUMBER_MAP`: bodies
/// with native identifiers plus the synthetic ones (south nodes 1000 /
/// 1100, White Moon 56, angles 9900–9903). Points that can never be looked up
/// by identifier (Vertex, Arabic parts, fixed stars, TNOs) are absent here by
/// design — the same documented contract as the source map.
///
/// The message is carried by the shared `UnknownValue` variant (rendered as
/// `'X' is not a valid astrological point!`); the source text
/// (`Error in getting number from name! Name: X`) is preserved in the
/// doc-coverage map as a known adaptation.
pub fn get_number_from_name(name: &str) -> Result<i32> {
    point_number_entries()
        .find_map(|(point, number)| (point == name).then_some(number))
        .ok_or_else(|| KerykeionError::UnknownValue {
            setting: "astrological point",
            value: name.to_owned(),
        })
}

/// Native and synthetic point identifiers in public table order.
///
/// Directly calculable bodies appear first, followed by south nodes, White Moon
/// and the four angles. Synthetic identifiers describe points and must not be
/// passed to an ephemeris position call.
pub fn point_number_entries() -> impl Iterator<Item = (&'static str, i32)> {
    crate::configuration::settings::STANDARD_PLANETS_ORDERED
        .iter()
        .map(|(point, id)| (point.as_str(), *id))
        .chain([
            ("Mean_South_Lunar_Node", 1000),
            ("True_South_Lunar_Node", 1100),
            ("White_Moon", 56),
            ("Ascendant", 9900),
            ("Descendant", 9901),
            ("Medium_Coeli", 9902),
            ("Imum_Coeli", 9903),
        ])
}

/// House name for a house number (1–12).
///
/// Port of `get_house_name`; out-of-range numbers fail instead of wrapping.
pub fn get_house_name(house_number: u8) -> Result<HouseName> {
    HouseName::from_number(house_number).ok_or_else(|| {
        KerykeionError::InvalidConfiguration(format!("Invalid house number: {house_number}"))
    })
}

/// House number (1–12) for a house name.
///
/// Port of `get_house_number`; infallible over the closed enum, kept as a
/// named function so call sites read like the source.
pub fn get_house_number(house_name: HouseName) -> u8 {
    house_name.number()
}

// ---------------------------------------------------------------------------
// Subject point-list readers
// ---------------------------------------------------------------------------

/// Resolve ordered names through a fallible caller field service.
/// Every result, including an explicit absent value, is retained. Iteration
/// and resolution stop on the first original error; no selection or coercion
/// is performed. Typed callers may retain their documented optional projection.
///
/// ```
/// use kerykeion_core::foundation::utilities::collect_ordered;
/// let names = [Ok("first"), Ok("absent"), Err("unread failure")];
/// let result = collect_ordered(names, |name| if name == "absent" {
///     Err("field failure")
/// } else { Ok(Some(name)) });
/// assert_eq!(result, Err("field failure"));
/// ```
pub fn collect_ordered<N, V, E>(
    names: impl IntoIterator<Item = std::result::Result<N, E>>,
    mut resolve: impl FnMut(N) -> std::result::Result<V, E>,
) -> std::result::Result<Vec<V>, E> {
    names.into_iter().map(|name| resolve(name?)).collect()
}

/// Ordered declared field names for point and house collection boundaries.
/// Preserves duplicates and empty selections; this only lowers supplied names.
/// Public adapters resolve each returned field on the original model once.
pub fn collection_fields(names: &[String]) -> Vec<String> {
    match collect_ordered(
        names.iter().map(Ok::<_, std::convert::Infallible>),
        |name| Ok(name.to_lowercase()),
    ) {
        Ok(fields) => fields,
        Err(error) => match error {},
    }
}

/// House points in the subject's `houses_names_list` order.
///
/// Port of `get_houses_list` over common subject fields, independent of
/// required/optional location metadata. House fields are
/// non-optional on every model, so every listed house resolves.
pub fn houses_list<M>(subject: &Subject<M>) -> Vec<&ChartPoint> {
    ordered_house_points(subject).collect()
}

pub(crate) fn ordered_house_points<M>(
    subject: &Subject<M>,
) -> impl ExactSizeIterator<Item = &ChartPoint> {
    subject
        .houses_names_list
        .iter()
        .map(|name| house_point(subject, *name))
}

/// One required house cusp point by name.
fn house_point<M>(subject: &Subject<M>, name: HouseName) -> &ChartPoint {
    match name {
        HouseName::FirstHouse => &subject.first_house,
        HouseName::SecondHouse => &subject.second_house,
        HouseName::ThirdHouse => &subject.third_house,
        HouseName::FourthHouse => &subject.fourth_house,
        HouseName::FifthHouse => &subject.fifth_house,
        HouseName::SixthHouse => &subject.sixth_house,
        HouseName::SeventhHouse => &subject.seventh_house,
        HouseName::EighthHouse => &subject.eighth_house,
        HouseName::NinthHouse => &subject.ninth_house,
        HouseName::TenthHouse => &subject.tenth_house,
        HouseName::EleventhHouse => &subject.eleventh_house,
        HouseName::TwelfthHouse => &subject.twelfth_house,
    }
}

/// Active point objects of a subject, in `active_points` order.
///
/// Port of `get_available_astrological_points_list` over the common fields
/// of either metadata owner. Points
/// listed as active but uncomputed (`None` on the model, e.g. a reduced
/// calculation set) are skipped via [`Subject::point`]. That skip is a
/// deliberate adaptation, not a source rule: the source propagates whatever
/// the subscript returns — including `None` entries for declared-but-empty
/// fields — and raises `AttributeError` for undeclared names. `None`-shape
/// parity for serialized payloads therefore stays with the chart-data /
/// ephemeris layers that own those shapes, not with this drawer-oriented
/// reader.
pub fn available_points<M>(subject: &Subject<M>) -> Vec<&ChartPoint> {
    ordered_available_points(subject).collect()
}

pub(crate) fn ordered_available_points<M>(
    subject: &Subject<M>,
) -> impl Iterator<Item = &ChartPoint> {
    subject
        .active_points
        .iter()
        .filter_map(|point| subject.point(*point))
}

// ---------------------------------------------------------------------------
// Sect, polar latitude, terrestrial frame
// ---------------------------------------------------------------------------

/// Perspectives whose longitudes share the angles' Earth frame.
///
/// Port of `TERRESTRIAL_PERSPECTIVES`. Heliocentric, barycentric and
/// planetocentric charts measure from elsewhere; motion classification
/// against geocentric mean motions and house overlays are meaningless there.
pub const TERRESTRIAL_PERSPECTIVES: [&str; 3] =
    ["Apparent Geocentric", "True Geocentric", "Topocentric"];

/// Sect (day/night) default: day when unknown.
///
/// Resolve a sect-dependent calculation branch without changing stored metadata.
/// Known day/night values are returned unchanged; unknown sect selects the
/// documented day-rule default. This has no units and cannot fail. It does not
/// assert a real horizon or supply a display value: unknown subject metadata
/// remains `None`, and techniques requiring a measured sect must reject it.
pub fn resolve_sect_is_diurnal(is_diurnal: Option<bool>) -> bool {
    is_diurnal.unwrap_or(true)
}

/// Clamp a polar latitude to ±66° for house-calculation stability.
///
/// Narrow use only, exactly like the source: this must never sanitize the
/// persisted observer latitude (that would corrupt topocentric positions and
/// whole-sign/equal cusps). It survives for outputs whose shape itself needs
/// it — the Gauquelin sector cusps — while quadrant systems use the
/// engine-level polar fallback recorded on the subject.
///
/// The cap notice goes through the `log` crate at `info` level. Unlike the
/// CSS-inliner warning below, it carries no explicit target, so it is
/// recorded under the default module-path target (`kerykeion_core::foundation::utilities`)
/// rather than the source's dotted logger name (`kerykeion.utilities`):
/// unifying the two is logging-infrastructure work, not a value change.
pub fn check_and_adjust_polar_latitude(latitude: f64) -> Result<f64> {
    crate::foundation::angles::validate_latitude(latitude)?;
    if latitude > POLAR_LATITUDE_LIMIT {
        log::info!(
            "Latitude capped at {POLAR_LATITUDE_LIMIT:.0}° to keep house calculations stable."
        );
        Ok(POLAR_LATITUDE_LIMIT)
    } else if latitude < -POLAR_LATITUDE_LIMIT {
        log::info!(
            "Latitude capped at -{POLAR_LATITUDE_LIMIT:.0}° to keep house calculations stable."
        );
        Ok(-POLAR_LATITUDE_LIMIT)
    } else {
        Ok(latitude)
    }
}

// ---------------------------------------------------------------------------
// Lunation-day (1–28) approximate lookups
// ---------------------------------------------------------------------------

/// Index (0–7) into the lunar name/emoji tables for a lunation day.
///
/// Port of `_get_lunar_phase_index`. Approximate by construction: the 28 bins
/// are offset from the events (bin 1 begins at the conjunction instead of
/// straddling it), so callers that hold the separation in degrees must use
/// [`crate::foundation::angles::lunar_phase_name_from_degrees`] instead. Days outside
/// 1–28 fail; day 0 and negatives used to fall through to Waxing Crescent.
pub fn lunar_phase_day_index(phase_day: u8) -> Result<usize> {
    match phase_day {
        0 => Err(KerykeionError::BackendFailure(format!(
            "Error in lunar phase calculation! Phase: {phase_day}"
        ))),
        1 => Ok(0),
        2..=6 => Ok(1),
        7..=9 => Ok(2),
        10..=13 => Ok(3),
        14 => Ok(4),
        15..=19 => Ok(5),
        20..=22 => Ok(6),
        23..=28 => Ok(7),
        _ => Err(KerykeionError::BackendFailure(format!(
            "Error in lunar phase calculation! Phase: {phase_day}"
        ))),
    }
}

/// Approximate emoji for a lunation day (see [`lunar_phase_day_index`]).
pub fn moon_emoji_from_phase_day(phase_day: u8) -> Result<LunarPhaseEmoji> {
    const EMOJIS: [LunarPhaseEmoji; 8] = [
        LunarPhaseEmoji::New,
        LunarPhaseEmoji::WaxingCrescent,
        LunarPhaseEmoji::FirstQuarter,
        LunarPhaseEmoji::WaxingGibbous,
        LunarPhaseEmoji::Full,
        LunarPhaseEmoji::WaningGibbous,
        LunarPhaseEmoji::LastQuarter,
        LunarPhaseEmoji::WaningCrescent,
    ];
    Ok(EMOJIS[lunar_phase_day_index(phase_day)?])
}

/// Approximate phase name for a lunation day (see [`lunar_phase_day_index`]).
pub fn moon_phase_name_from_phase_day(phase_day: u8) -> Result<LunarPhaseName> {
    const NAMES: [LunarPhaseName; 8] = [
        LunarPhaseName::NewMoon,
        LunarPhaseName::WaxingCrescent,
        LunarPhaseName::FirstQuarter,
        LunarPhaseName::WaxingGibbous,
        LunarPhaseName::FullMoon,
        LunarPhaseName::WaningGibbous,
        LunarPhaseName::LastQuarter,
        LunarPhaseName::WaningCrescent,
    ];
    Ok(NAMES[lunar_phase_day_index(phase_day)?])
}

// ---------------------------------------------------------------------------
// Text sanitizing and logging
// ---------------------------------------------------------------------------

/// Drop XML-1.0-illegal / terminal-control characters from a stringified value.
///
/// Port of `strip_illegal_control_chars`: everything below 0x20 except
/// tab/LF/CR, plus DEL. Shared by the XML context serializer and the report
/// generator so free-text fields (name/city/nation) cannot smuggle control
/// sequences into documents.
pub fn strip_illegal_control_chars(value: &str) -> String {
    value
        .chars()
        .filter(|c| !utility_ingress::illegal_control(*c as u32))
        .collect()
}

/// Logging level selected by a source `setup_logging` level string.
///
/// Adaptation: the source configures the process-global root logger
/// (`basicConfig` + `setLevel`), which a library must not do to its host.
/// This parses the same case-insensitive level names (invalid → `INFO`, like
/// the source default) and returns a [`log::LevelFilter`] the application
/// applies to its own logger. The `kerykeion.utilities` target name is kept
/// on the messages that set it explicitly (the CSS-inliner warning); the
/// polar-cap notice above uses the default module-path target instead.
pub fn parse_log_level(level: &str) -> log::LevelFilter {
    match utility_ingress::logging_level(level) {
        10 => log::LevelFilter::Debug,
        30 => log::LevelFilter::Warn,
        40 => log::LevelFilter::Error,
        50 => log::LevelFilter::Off,
        _ => log::LevelFilter::Info,
    }
}

// ---------------------------------------------------------------------------
// Degree / ISO formatting
// ---------------------------------------------------------------------------

/// Format a within-sign position so rounding never crosses its sign cusp.
///
/// Port of `format_degrees_below_bound`: a value within ~0.005° of
/// `upper_bound` would naively print as the cusp itself (`"30.00"`, i.e. 0°
/// of the next sign); it clamps to the largest value strictly below the cusp
/// so the number stays consistent with the sign label.
pub fn format_degrees_below_bound(value: f64, upper_bound: f64, decimals: usize) -> String {
    let rounded = crate::foundation::numbers::round_half_even(value, decimals);
    let clamped = if rounded >= upper_bound {
        upper_bound - 10_f64.powi(-(decimals as i32))
    } else {
        rounded
    };
    crate::foundation::numbers::float_text::Fixed(clamped).with_decimals(decimals)
}

/// Format a longitude so the number never contradicts the sign beside it.
///
/// Port of `format_absolute_degrees`: the ceiling that matters is the point's
/// own sign boundary (149.99687° would round to `"150.00"`, zero degrees of
/// Virgo, on a row that says Leo), or 360° in the final sign.
pub fn format_absolute_degrees(value: f64, decimals: usize) -> String {
    let sign_ceiling = 30.0 * ((value.div_euclid(30.0) as i64) + 1) as f64;
    format_degrees_below_bound(value, sign_ceiling.min(360.0), decimals)
}

/// Format signed whole seconds as `H:MM:SS`, with a day prefix outside one day.
///
/// Negative values use a signed day count and a nonnegative clock remainder.
pub(crate) fn format_clock_duration(total_seconds: i32) -> String {
    let days = total_seconds.div_euclid(86_400);
    let remainder = total_seconds.rem_euclid(86_400);
    let hours = remainder / 3_600;
    let minutes = (remainder % 3_600) / 60;
    let seconds = remainder % 60;
    let clock = format!("{hours}:{minutes:02}:{seconds:02}");
    match days {
        0 => clock,
        -1 | 1 => format!("{days} day, {clock}"),
        _ => format!("{days} days, {clock}"),
    }
}

/// Render a duration as `H:MM`, rounded to whole minutes.
///
/// Port of `format_timedelta_hhmm`, shared by the report and context
/// serializers for e.g. the Sun's day length. Rounding is half-up (the
/// source avoids `round()`'s ties-to-even here, which would render 0:30 as
/// 0:00); callers always pass non-negative durations.
pub fn format_timedelta_hhmm(duration: Duration) -> String {
    let total_minutes = (duration.as_secs() + 30) / 60;
    format!("{}:{:02}", total_minutes / 60, total_minutes % 60)
}

/// ISO-8601 duration serde for `Option<chrono::Duration>` fields.
///
/// The pinned schemas carry `day_length` as a `timedelta`, which pydantic v2
/// serializes in JSON mode as an ISO-8601 duration string (`PT10H24M3S`,
/// `P1DT2H3M4S`, `P2D`, `PT0.5S`) and accepts back either in that form or as
/// a plain number of seconds. Both `day_length` sites (`SunTimes`,
/// `MoonPhaseSunInfo`) use this module via `#[serde(with = ...)]` so the two
/// shapes cannot drift apart.
///
/// Emitter rules, probed at the pin: years fold `days // 365` (`P1Y`,
/// `P1Y30D`; months are never emitted), zero components are omitted
/// (`PT10H3S`, `PT5M`), a missing time part drops the `T` (`P2D`), and the
/// zero duration is `PT0S`. Fractional seconds carry up to microsecond
/// precision with trailing zeros stripped (`PT1.5S`, `PT3.000001S`);
/// negatives take a leading `-` (`-PT5S`).
///
/// Text input uses the locked canonical duration parser, including ISO forms,
/// clock and day-prefixed clock forms. Numeric seconds keep microsecond rounding.
/// The existing Python-construction Serde adapter admits booleans as zero/one
/// second; canonical JSON model admission rejects them through `iso_duration_opt::admit_json`.
/// Structured failures feed either the legacy Serde wrapper or model diagnostics.
pub mod iso_duration_opt {
    use chrono::Duration;
    use serde::{Deserializer, Serializer, de};

    /// Serialize `Some` duration as an ISO-8601 string, `None` as null.
    pub fn serialize<S: Serializer>(
        value: &Option<Duration>,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::Error as _;
        match value {
            Some(duration) => {
                let text = format_iso_duration(*duration).map_err(S::Error::custom)?;
                serializer.serialize_some(&text)
            }
            None => serializer.serialize_none(),
        }
    }

    /// Render a duration the way the pin's JSON mode does.
    fn format_iso_duration(duration: Duration) -> std::result::Result<String, String> {
        let total_micros = duration.num_microseconds().ok_or_else(|| {
            format!("duration {duration} is out of microsecond range for ISO-8601 output")
        })?;
        let (sign, total_micros) = if total_micros < 0 {
            ("-", total_micros.saturating_abs())
        } else {
            ("", total_micros)
        };
        let days = total_micros / 86_400_000_000;
        let mut rest = total_micros % 86_400_000_000;
        let hours = rest / 3_600_000_000;
        rest %= 3_600_000_000;
        let minutes = rest / 60_000_000;
        rest %= 60_000_000;
        let seconds = rest / 1_000_000;
        let micros = rest % 1_000_000;

        let years = days / 365;
        let days = days % 365;
        let mut out = String::with_capacity(16);
        out.push_str(sign);
        out.push('P');
        if years != 0 {
            out.push_str(&format!("{years}Y"));
        }
        if days != 0 {
            out.push_str(&format!("{days}D"));
        }
        if hours != 0 || minutes != 0 || seconds != 0 || micros != 0 {
            out.push('T');
            if hours != 0 {
                out.push_str(&format!("{hours}H"));
            }
            if minutes != 0 {
                out.push_str(&format!("{minutes}M"));
            }
            if seconds != 0 || micros != 0 {
                if micros == 0 {
                    out.push_str(&format!("{seconds}S"));
                } else {
                    let fraction = format!("{micros:06}").trim_end_matches('0').to_owned();
                    out.push_str(&format!("{seconds}.{fraction}S"));
                }
            }
        } else if years == 0 && days == 0 {
            out.push_str("T0S");
        }
        Ok(out)
    }

    /// Failure reason for [`parse_iso_duration`].
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct IsoDurationError(pub String);

    impl std::fmt::Display for IsoDurationError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}", self.0)
        }
    }

    /// Structured failure from the existing duration owner before Serde formatting.
    /// JSON and Python construction differ only in raw boolean dispatch. The
    /// locked dependency owns the single text grammar and normalization kernel.
    pub(crate) enum DurationFailure {
        /// JSON booleans and non-scalar values do not denote a timedelta.
        Type,
        /// Exact dependency parser/normalization failure, with its public metadata.
        Parse(speedate::ParseError),
        /// Retain the existing checked refusal of non-finite numeric seconds.
        NonFinite(f64),
        /// A canonical duration could not fit the existing chrono representation.
        Capacity,
    }

    impl std::fmt::Display for DurationFailure {
        /// Forward dependency details to the existing thin Serde-facing formatter.
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::Type => f.write_str("invalid duration input type"),
                Self::Parse(error) => {
                    f.write_str(crate::foundation::time::temporal_parse_detail(error))
                }
                Self::NonFinite(value) => write!(f, "invalid duration seconds: {value}"),
                Self::Capacity => f.write_str("duration exceeds native chrono capacity"),
            }
        }
    }

    /// Preserve the dependency's normalized sign, whole seconds and microseconds.
    /// Chrono construction is checked without multiplying the complete duration
    /// into a narrower microsecond integer. No datetime or timezone is selected.
    fn project_duration(
        value: speedate::Duration,
    ) -> std::result::Result<Duration, DurationFailure> {
        Duration::try_seconds(value.signed_total_seconds())
            .and_then(|seconds| {
                seconds.checked_add(&Duration::microseconds(i64::from(
                    value.signed_microseconds(),
                )))
            })
            .ok_or(DurationFailure::Capacity)
    }

    /// Parse duration text once through the locked canonical dependency.
    /// ISO quantities, clock and day-prefixed clock forms use its same parser;
    /// its exact failure enum is retained before legacy or model formatting.
    fn duration_text(text: &str) -> std::result::Result<Duration, DurationFailure> {
        project_duration(speedate::Duration::parse_str(text).map_err(DurationFailure::Parse)?)
    }

    /// Parse canonical duration text through the existing shared owner.
    ///
    /// ISO years/months/weeks use the dependency's fixed day scales. Clock and
    /// day-prefixed clock forms are admitted by that same parser. The original
    /// checked return type and Serde-facing error wrapper remain available.
    pub fn parse_iso_duration(text: &str) -> std::result::Result<Duration, IsoDurationError> {
        duration_text(text).map_err(|error| {
            IsoDurationError(format!("invalid ISO-8601 duration {text:?}: {error}"))
        })
    }

    /// Read numeric seconds through the same dependency normalization kernel.
    /// Canonical numeric seconds use half-away microsecond rounding. Splitting
    /// whole seconds avoids a premature total-microsecond capacity restriction. The
    /// canonical day limit is checked by the dependency before chrono projection.
    fn duration_seconds(seconds: f64) -> std::result::Result<Duration, DurationFailure> {
        if !seconds.is_finite() {
            return Err(DurationFailure::NonFinite(seconds));
        }
        let magnitude = seconds.abs();
        let day = (magnitude / 86_400.0).trunc();
        if day > 999_999_999.0 {
            return Err(DurationFailure::Parse(
                speedate::ParseError::DurationDaysTooLarge,
            ));
        }
        let rest = magnitude - day * 86_400.0;
        let second = rest.trunc();
        let microsecond = ((rest - second) * 1_000_000.0).round();
        let value = speedate::Duration::new(
            !seconds.is_sign_negative(),
            day as u32,
            second as u32,
            microsecond as u32,
        )
        .map_err(DurationFailure::Parse)?;
        project_duration(value)
    }

    /// Keep existing Serde entry points as forwarding scalar adapters.
    fn duration_from_secs_f64<E: de::Error>(seconds: f64) -> std::result::Result<Duration, E> {
        duration_seconds(seconds).map_err(E::custom)
    }

    /// Admit one present JSON timedelta through the same text/number owners.
    /// The declared Optional wrapper handles null. Unlike Python construction,
    /// JSON booleans are type errors; no caller document is normalized or copied.
    pub(crate) fn admit_json(
        value: &serde_json::Value,
    ) -> std::result::Result<Duration, DurationFailure> {
        match value {
            serde_json::Value::String(value) => duration_text(value),
            serde_json::Value::Number(value) => {
                duration_seconds(value.as_f64().expect("JSON number has a float projection"))
            }
            _ => Err(DurationFailure::Type),
        }
    }

    struct OptVisitor;

    impl<'de> de::Visitor<'de> for OptVisitor {
        type Value = Option<Duration>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(
                f,
                "null, an ISO-8601 duration string or a number of seconds"
            )
        }

        fn visit_none<E: de::Error>(self) -> std::result::Result<Option<Duration>, E> {
            Ok(None)
        }

        fn visit_unit<E: de::Error>(self) -> std::result::Result<Option<Duration>, E> {
            Ok(None)
        }

        fn visit_some<D: Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> std::result::Result<Option<Duration>, D::Error> {
            deserializer.deserialize_any(OptInnerVisitor).map(Some)
        }

        fn visit_bool<E: de::Error>(self, value: bool) -> std::result::Result<Option<Duration>, E> {
            duration_from_secs_f64(if value { 1.0 } else { 0.0 }).map(Some)
        }

        fn visit_i64<E: de::Error>(self, value: i64) -> std::result::Result<Option<Duration>, E> {
            duration_from_secs_f64(value as f64).map(Some)
        }

        fn visit_u64<E: de::Error>(self, value: u64) -> std::result::Result<Option<Duration>, E> {
            duration_from_secs_f64(value as f64).map(Some)
        }

        fn visit_f64<E: de::Error>(self, value: f64) -> std::result::Result<Option<Duration>, E> {
            duration_from_secs_f64(value).map(Some)
        }

        fn visit_str<E: de::Error>(self, value: &str) -> std::result::Result<Option<Duration>, E> {
            parse_iso_duration(value)
                .map(Some)
                .map_err(|err| E::custom(err.to_string()))
        }

        fn visit_string<E: de::Error>(
            self,
            value: String,
        ) -> std::result::Result<Option<Duration>, E> {
            self.visit_str(&value)
        }
    }

    struct OptInnerVisitor;

    impl<'de> de::Visitor<'de> for OptInnerVisitor {
        type Value = Duration;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "an ISO-8601 duration string or a number of seconds")
        }

        fn visit_bool<E: de::Error>(self, value: bool) -> std::result::Result<Duration, E> {
            duration_from_secs_f64(if value { 1.0 } else { 0.0 })
        }

        fn visit_i64<E: de::Error>(self, value: i64) -> std::result::Result<Duration, E> {
            duration_from_secs_f64(value as f64)
        }

        fn visit_u64<E: de::Error>(self, value: u64) -> std::result::Result<Duration, E> {
            duration_from_secs_f64(value as f64)
        }

        fn visit_f64<E: de::Error>(self, value: f64) -> std::result::Result<Duration, E> {
            duration_from_secs_f64(value)
        }

        fn visit_str<E: de::Error>(self, value: &str) -> std::result::Result<Duration, E> {
            parse_iso_duration(value).map_err(|err| E::custom(err.to_string()))
        }

        fn visit_string<E: de::Error>(self, value: String) -> std::result::Result<Duration, E> {
            self.visit_str(&value)
        }
    }

    /// Deserialize `None`/null, an ISO-8601 string or plain seconds.
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Option<Duration>, D::Error> {
        deserializer.deserialize_option(OptVisitor)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn emitter_matches_pin_shapes() {
            let cases = [
                (0, "PT0S"),
                (3_600_000_000 * 10 + 3_000_000, "PT10H3S"),
                (300_000_000, "PT5M"),
                (3_000_001, "PT3.000001S"),
                (1_500_000, "PT1.5S"),
                (1, "PT0.000001S"),
                ((24 * 3_600 + 30 * 60) * 1_000_000, "P1DT30M"),
                (2 * 86_400_000_000, "P2D"),
                (365 * 86_400_000_000, "P1Y"),
                (366 * 86_400_000_000, "P1Y1D"),
                (395 * 86_400_000_000, "P1Y30D"),
                (-5_000_000, "-PT5S"),
            ];
            for (micros, want) in cases {
                let got = format_iso_duration(Duration::microseconds(micros)).unwrap();
                assert_eq!(got, want, "{micros} micros");
                let back = parse_iso_duration(&got).unwrap();
                assert_eq!(back, Duration::microseconds(micros), "round trip {got}");
            }
        }

        #[test]
        fn parser_accepts_pin_inputs() {
            assert_eq!(parse_iso_duration("P1W").unwrap(), Duration::days(7));
            assert_eq!(parse_iso_duration("P1M").unwrap(), Duration::days(30));
            // A trailing `T` with an empty time section is accepted at the
            // pin, so it parses here too.
            assert_eq!(parse_iso_duration("P1DT").unwrap(), Duration::days(1));
            assert_eq!(parse_iso_duration("+PT5S").unwrap(), Duration::seconds(5));
            assert_eq!(parse_iso_duration("PT1.5H").unwrap(), Duration::minutes(90));
            assert_eq!(
                parse_iso_duration("P1Y2M3W4DT5H6M7S").unwrap(),
                Duration::days(450)
                    + Duration::hours(5)
                    + Duration::minutes(6)
                    + Duration::seconds(7)
            );
            assert_eq!(
                parse_iso_duration("P1DT2H3M4S").unwrap(),
                Duration::days(1)
                    + Duration::hours(2)
                    + Duration::minutes(3)
                    + Duration::seconds(4)
            );
            assert_eq!(
                parse_iso_duration("PT10H24M3.5S").unwrap(),
                Duration::microseconds(37_443_500_000)
            );
        }

        #[test]
        fn numeric_duration_seconds_use_canonical_microsecond_rounding() {
            for (seconds, expected) in [
                (0.0000005, Duration::microseconds(1)),
                (0.0000015, Duration::microseconds(2)),
                (
                    86_400.0000005,
                    Duration::days(1) + Duration::microseconds(1),
                ),
            ] {
                assert_eq!(
                    deserialize(serde_json::json!(seconds)).unwrap(),
                    Some(expected),
                    "raw numeric duration seconds {seconds}"
                );
            }
        }

        #[test]
        fn parser_rejects_garbage() {
            for bad in [
                "",
                "P",
                "PT",
                "10H",
                "P1X",
                "PT5",
                "P1H2M3S",
                "not-a-duration",
                "P-1D",
            ] {
                assert!(parse_iso_duration(bad).is_err(), "{bad:?}");
            }
        }
    }
}

/// Format local ISO display text through the shared calendar display policy.
///
/// Modern fields retain their local civil time and fixed offset before current
/// native host strftime. BCE/year-zero inputs use the source's raw six-token
/// replacements in order, without range validation or integer normalization.
/// The existing two-argument entry uses the Python 3.12 primitive baseline;
/// explicit newer profiles are available without changing its signature.
/// No Python runtime or provider is required. Malformed input/host failures keep
/// InvalidDateTime; broader datetime ISO grammar, exact parser diagnostics and
/// non-Unix host/locale domains remain required rather than an approved subset.
pub fn format_iso_display(iso_datetime: &str, fmt: &str) -> Result<String> {
    format_iso_display_for_profile(
        iso_datetime,
        fmt,
        crate::foundation::time::IsoDisplayProfile::Python312,
    )
}

/// Format ISO display using an explicit datetime primitive version.
/// The same shared application policy applies to all profiles; only documented
/// ISO offset primitive behavior changes. Local fields, host locale/platform and
/// existing typed errors remain intact. This additive API requires no Python.
pub fn format_iso_display_for_profile(
    iso_datetime: &str,
    fmt: &str,
    profile: crate::foundation::time::IsoDisplayProfile,
) -> Result<String> {
    crate::foundation::calendar_utilities::native_iso_display(iso_datetime, fmt, profile)
}

/// Extract the calendar year from an ISO datetime string, including BCE.
///
/// Port of `extract_year_from_iso`: a leading `-` negates the year, unsigned
/// `0000` is year 0 (= 1 BCE); modern inputs read the year field directly.
pub fn extract_year_from_iso(iso_datetime: &str) -> Result<i32> {
    let (year_text, _, _, _, _, _) = split_iso_for_display(iso_datetime)?;
    year_text.parse::<i32>().map_err(|_| {
        KerykeionError::InvalidDateTime(format!("Invalid ISO datetime: '{iso_datetime}'"))
    })
}

/// Read the local civil date parts off an ISO datetime string, including BCE.
///
/// Splits `[-]YYYY-MM-DD[Thh:mm[:ss][offset]]` with the same shape guard as
/// `split_iso_for_display`: a leading `-`
/// negates the year, unsigned `0000` is year 0 (= 1 BCE), the time and
/// offset only decide where the date part ends. The offset is stripped —
/// the parts read are the wall-clock parts, which is what a chart's local
/// civil fields record. Seconds are dropped: the subject model keeps
/// minute precision, like the factory's `minute` input.
///
/// Returns `(year, month, day, hour, minute)` with astronomical year
/// numbering (`0` = 1 BCE, `-1` = 2 BCE).
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidDateTime`] on an unparseable shape or
/// an out-of-range part (month 1–12, day 1–31, hour 0–23, minute 0–59).
///
/// ```rust
/// use kerykeion_core::foundation::utilities::civil_parts_from_local_iso;
/// assert_eq!(civil_parts_from_local_iso("2025-06-14T23:38:16+02:00").unwrap(), (2025, 6, 14, 23, 38));
/// assert_eq!(civil_parts_from_local_iso("-0044-03-15T12:00:00").unwrap(), (-44, 3, 15, 12, 0));
/// assert!(civil_parts_from_local_iso("not-a-date").is_err());
/// ```
pub fn civil_parts_from_local_iso(iso_datetime: &str) -> Result<(i32, u8, u8, u8, u8)> {
    let invalid =
        || KerykeionError::InvalidDateTime(format!("Invalid ISO datetime: '{iso_datetime}'"));
    let (year_text, month, day, hour, minute, _) = split_iso_for_display(iso_datetime)?;
    let year: i32 = year_text.parse().map_err(|_| invalid())?;
    let (month, day, hour, minute) = (
        u8::try_from(month).map_err(|_| invalid())?,
        u8::try_from(day).map_err(|_| invalid())?,
        u8::try_from(hour).map_err(|_| invalid())?,
        u8::try_from(minute).map_err(|_| invalid())?,
    );
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
        return Err(invalid());
    }
    Ok((year, month, day, hour, minute))
}

/// Split an ISO datetime into display fields.
///
/// Accepts `[-]YYYY-MM-DD[Thh:mm[:ss][offset]]`; the time and offset only
/// decide where the date part ends (the offset is stripped, like the source).
/// Only field shapes are checked (digit runs, `T` separator, `u32` parse):
/// month/day ranges and non-`T` separators are not validated — callers pass
/// factory-produced ISO strings, so the check is a shape guard, not a
/// calendar validator like the source's `datetime.fromisoformat` path.
fn split_iso_for_display(iso_datetime: &str) -> Result<(String, u32, u32, u32, u32, u32)> {
    let (negative, rest) = match iso_datetime.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, iso_datetime),
    };
    let (date_part, time_part) = match rest.find('T') {
        Some(index) => (&rest[..index], Some(&rest[index + 1..])),
        None => (rest, None),
    };
    let mut date_fields = date_part.split('-');
    let (year_digits, month_text, day_text) =
        match (date_fields.next(), date_fields.next(), date_fields.next()) {
            (Some(y), Some(m), Some(d))
                if y.len() >= 4
                    && y.bytes().all(|b| b.is_ascii_digit())
                    && m.len() == 2
                    && d.len() == 2 =>
            {
                (y, m, d)
            }
            _ => {
                return Err(KerykeionError::InvalidDateTime(format!(
                    "Invalid ISO datetime: '{iso_datetime}'"
                )));
            }
        };
    if date_fields.next().is_some() {
        return Err(KerykeionError::InvalidDateTime(format!(
            "Invalid ISO datetime: '{iso_datetime}'"
        )));
    }
    let year_text = if negative {
        format!("-{year_digits}")
    } else {
        year_digits.to_owned()
    };
    let month: u32 = month_text.parse().map_err(|_| {
        KerykeionError::InvalidDateTime(format!("Invalid ISO datetime: '{iso_datetime}'"))
    })?;
    let day: u32 = day_text.parse().map_err(|_| {
        KerykeionError::InvalidDateTime(format!("Invalid ISO datetime: '{iso_datetime}'"))
    })?;
    let (hour, minute, second) = match time_part {
        None => (0, 0, 0),
        Some(time) => {
            let bare = strip_iso_offset(time);
            let mut fields = bare.split(':');
            let parse = |field: Option<&str>| -> Result<u32> {
                field
                    .unwrap_or("00")
                    .split('.')
                    .next()
                    .unwrap_or("00")
                    .parse()
                    .map_err(|_| {
                        KerykeionError::InvalidDateTime(format!(
                            "Invalid ISO datetime: '{iso_datetime}'"
                        ))
                    })
            };
            (
                parse(fields.next())?,
                parse(fields.next())?,
                parse(fields.next())?,
            )
        }
    };
    Ok((year_text, month, day, hour, minute, second))
}

/// Cut a trailing `Z`/`±HH:MM` offset off an ISO time part.
fn strip_iso_offset(time: &str) -> &str {
    let body = time.strip_suffix(['Z', 'z']).unwrap_or(time);
    let bytes = body.as_bytes();
    let mut index = bytes.len();
    while index > 0 {
        let byte = bytes[index - 1];
        if byte == b'+' || byte == b'-' {
            return &body[..index - 1];
        }
        if byte == b':' || byte == b'.' || byte.is_ascii_digit() {
            index -= 1;
        } else {
            break;
        }
    }
    body
}

// ---------------------------------------------------------------------------
// SVG CSS inlining
// ---------------------------------------------------------------------------

/// Replace CSS custom properties with their values in SVG content.
///
/// The text is scanned without a full CSS parser: `<style>` blocks are
/// scanned manually, `--name: value;` declarations
/// collected, `var(--name[, fallback])` references substituted (the fallback
/// may itself hold one level of parentheses, e.g. a nested `var()` or
/// `rgba(...)`), and the style blocks removed. Nested references resolve over
/// repeated passes (at most ten, then the partially-inlined SVG is returned).
/// Only exhaustion of all ten substitution passes produces a warning; an early
/// fixpoint does not. Malformed references outside the source usage pattern
/// remain unchanged. Warnings use the `log` crate's `kerykeion.utilities` target.
///
/// This is a string conversion, not a complete CSS cascade evaluator or an
/// SVG validator. All style blocks are removed, including unrelated selector
/// rules; use it on custom-property-only stylesheets or review that loss.
/// Explicit SVG coordinates are not recalculated. There is no I/O and no
/// returned error: unresolved references may remain, so converters that do not
/// support custom properties must check the returned string before rendering.
///
/// # Example
///
/// ```
/// use kerykeion_core::foundation::utilities::inline_css_variables_in_svg;
/// let svg = r#"<svg><style>:root { --ink: red; }</style><path fill="var(--ink)" d="M0 0"/></svg>"#;
/// let inlined = inline_css_variables_in_svg(svg);
/// assert_eq!(inlined, r#"<svg><path fill="red" d="M0 0"/></svg>"#);
/// assert!(svg.contains("var(--ink)")); // borrowed input remains unchanged
/// ```
pub fn inline_css_variables_in_svg(svg_content: &str) -> String {
    let (processed, limit_reached) = inline_css_variables_with_warning(svg_content);
    if limit_reached {
        log::warn!(
            target: "kerykeion.utilities",
            "inline_css_variables_in_svg reached the substitution pass limit (10); returning the partially inlined SVG (possible circular CSS variable references)."
        );
    }
    processed
}

/// Inline string CSS references and report the original ten-pass warning branch.
///
/// This is the same bounded conversion as [`inline_css_variables_in_svg`],
/// without emitting a log itself. A caller chooses its existing logging service.
/// The Boolean is true only when all ten passes changed the string, even if the
/// last pass removed the final reference. Early fixed points and inputs outside
/// the usage pattern do not warn. Style blocks are removed; this is not a CSS
/// cascade or SVG validator. No I/O, coordinates, or astronomical data are used.
/// Reference names use the current Rust Unicode alphanumeric primitive; this
/// does not reproduce another interpreter's versioned Unicode word table.
pub fn inline_css_variables_with_warning(svg_content: &str) -> (String, bool) {
    let (without_styles, variables) = extract_css_variables(svg_content);
    let mut remaining = 0..10;
    css_protocol::passes(
        without_styles,
        || Ok::<_, std::convert::Infallible>(remaining.next().is_some()),
        |processed| {
            let (substituted, matched) = substitute_css_variables(processed, &variables);
            Ok(if !matched || substituted == *processed {
                None
            } else {
                Some(substituted)
            })
        },
    )
    .expect("string substitution has no fallible primitives")
}

/// Remove `<style>` blocks, collecting `--name → value` declarations.
fn extract_css_variables(svg: &str) -> (String, HashMap<String, String>) {
    let mut variables = HashMap::new();
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    // ASCII delimiter matches are always on UTF-8 boundaries, so byte-search
    // offsets can safely slice Unicode SVG text without changing its contents.
    while let Some(start) = memchr::memmem::find(rest.as_bytes(), b"<style") {
        out.push_str(&rest[..start]);
        let after_open = match rest[start..].find('>') {
            Some(index) => start + index + 1,
            None => {
                out.push_str(&rest[start..]);
                return (out, variables);
            }
        };
        let close = match memchr::memmem::find(&rest.as_bytes()[after_open..], b"</style>") {
            Some(index) => after_open + index,
            None => {
                out.push_str(&rest[start..]);
                return (out, variables);
            }
        };
        collect_declarations(&rest[after_open..close], &mut variables);
        rest = &rest[close + "</style>".len()..];
    }
    out.push_str(rest);
    (out, variables)
}

/// Collect `--name: value;` declarations from one style block.
///
/// Mirrors the source's finditer scan: a declaration is recognized anywhere
/// in the block (including inside rule bodies after a selector), not only
/// at declaration boundaries.
fn collect_declarations(block: &str, variables: &mut HashMap<String, String>) {
    let bytes = block.as_bytes();
    let mut index = 0;
    while index + 2 < bytes.len() {
        let Some(offset) = memchr::memmem::find(&bytes[index..], b"--") else {
            break;
        };
        let mut cursor = index + offset + 2;
        while cursor < bytes.len()
            && (bytes[cursor].is_ascii_alphanumeric()
                || bytes[cursor] == b'-'
                || bytes[cursor] == b'_')
        {
            cursor += 1;
        }
        let name = &block[index + offset..cursor];
        if name.len() <= 2 {
            // A bare `--` carries no variable name (the source pattern needs
            // at least one name character); skip it.
            index = cursor;
            continue;
        }
        let rest = block[cursor..].trim_start();
        let Some(value) = rest.strip_prefix(':') else {
            index = cursor;
            continue;
        };
        // The source pattern only matches declarations closed by `;`; an
        // unterminated tail defines nothing and its references resolve empty.
        let Some(end) = value.find(';') else {
            index = cursor;
            continue;
        };
        if end == 0 {
            index = cursor;
            continue;
        }
        variables.insert(name.to_owned(), value[..end].trim().to_owned());
        // A finditer match consumes the entire declaration through its semicolon.
        // Variable-looking text in that value is not another overlapping match.
        index = block.len() - value.len() + end + 1;
    }
}

/// One substitution pass over `var(--name[, fallback])` references.
fn substitute_css_variables(svg: &str, variables: &HashMap<String, String>) -> (String, bool) {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    let mut matched = false;
    while let Some(start) = memchr::memmem::find(rest.as_bytes(), b"var(") {
        out.push_str(&rest[..start]);
        let inner_start = start + "var(".len();
        match scan_balanced(&rest[inner_start..]) {
            Some((inner, consumed)) => {
                let (name, fallback) = split_var_arguments(inner);
                let name = name.trim();
                if !name.strip_prefix("--").is_some_and(|name| {
                    !name.is_empty()
                        && name
                            .chars()
                            .all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '-')
                }) {
                    out.push_str("var(");
                    rest = &rest[inner_start..];
                    continue;
                }
                matched = true;
                if let Some(value) = variables.get(name) {
                    out.push_str(value);
                } else if let Some(fallback) = fallback {
                    out.push_str(fallback.trim());
                }
                rest = &rest[inner_start + consumed..];
            }
            None => {
                // A failed outer match does not prevent a later or inner match.
                out.push_str("var(");
                rest = &rest[inner_start..];
            }
        }
    }
    out.push_str(rest);
    (out, matched)
}

/// Scan a parenthesized span with one level of nested parens; returns the
/// borrowed inner text and the bytes consumed including the closing paren.
/// The reference is scoped to the current substitution input, avoiding a copy
/// without changing the nesting checks or taking ownership of mutable output.
fn scan_balanced(text: &str) -> Option<(&str, usize)> {
    let mut depth = 0usize;
    let mut end = None;
    for (index, ch) in text.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                if depth == 0 {
                    end = Some(index);
                    break;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    let end = end?;
    // Reject a second nesting level: the source pattern only balances one.
    let inner = &text[..end];
    let mut inner_depth = 0usize;
    for ch in inner.chars() {
        match ch {
            '(' => {
                inner_depth += 1;
                if inner_depth > 1 {
                    return None;
                }
            }
            ')' => inner_depth -= 1,
            _ => {}
        }
    }
    Some((inner, end + 1))
}

/// Split `var()` arguments at the first top-level comma.
fn split_var_arguments(inner: &str) -> (&str, Option<&str>) {
    let mut depth = 0usize;
    for (index, ch) in inner.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => return (&inner[..index], Some(&inner[index + 1..])),
            _ => {}
        }
    }
    (inner, None)
}

/// Render a native string with Python quote selection and escape spelling.
///
/// Single quotes are used unless the value contains a single quote but no
/// double quote. Backslashes, the selected delimiter, newline/carriage-return/
/// tab and ASCII controls retain Python's escape spelling. Other scalars are
/// printable only in Unicode categories L, M, N, P and S, plus ASCII space;
/// nonprintable values use `\xhh`, `\uhhhh` or `\Uhhhhhhhh` with lowercase hex digits.
///
/// Printability uses the locked Rust regex Unicode profile, currently regex
/// 1.13.1 / regex-syntax 0.8.11 with Unicode 16.0.0 tables. It does not consult
/// the host Python interpreter or normalize text. Live Python-object adapters
/// that request interpreter repr retain that separate runtime behavior.
/// Used for string diagnostics containing `{value!r}`; no IO or fallible parsing.
///
/// ```
/// assert_eq!(kerykeion_core::foundation::utilities::python_repr_str("\u{ad}"), "'\\xad'");
/// ```
pub fn python_repr_str(value: &str) -> String {
    python_repr_codepoints(value.chars().map(u32::from))
}

/// Render an actual POSIX filesystem string through Python surrogateescape repr.
///
/// Valid UTF-8 keeps the shared scalar repr behavior. Every rejected byte in
/// 0x80..0xff represents U+DC80..U+DCFF and is rendered as a literal Unicode
/// escape; no filesystem bytes are replaced or normalized. Quote choice and
/// control escaping use the same owner as ordinary strings. This is a display
/// primitive, not an OS-path conversion or an alternate filesystem encoding.
/// Scalar printability follows the same locked Unicode profile. No IO occurs.
#[cfg(unix)]
pub fn python_repr_os_str(value: &std::ffi::OsStr) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut remaining = value.as_bytes();
    let mut points = Vec::with_capacity(remaining.len());
    while !remaining.is_empty() {
        match std::str::from_utf8(remaining) {
            Ok(text) => {
                points.extend(text.chars().map(u32::from));
                break;
            }
            Err(error) => {
                let (valid, rest) = remaining.split_at(error.valid_up_to());
                let prefix = std::str::from_utf8(valid)
                    .expect("valid_up_to identifies a valid UTF-8 prefix");
                points.extend(prefix.chars().map(u32::from));
                let count = error.error_len().unwrap_or(rest.len());
                points.extend(rest[..count].iter().map(|byte| 0xdc00 + u32::from(*byte)));
                remaining = &rest[count..];
            }
        }
    }
    python_repr_codepoints(points)
}

/// Render Unicode UTF-16 units with the same scalar repr rules.
///
/// Valid pairs form a scalar; isolated surrogates remain Python Unicode points
/// and are escaped. This transport primitive performs no filesystem decoding,
/// normalization or IO. Scalar printability uses the same locked Unicode profile
/// as [`python_repr_str`]. Every u16 sequence has a valid Python Unicode spelling.
pub fn python_repr_wide(value: &[u16]) -> String {
    python_repr_codepoints(
        char::decode_utf16(value.iter().copied())
            .map(|unit| unit.map_or_else(|error| u32::from(error.unpaired_surrogate()), u32::from)),
    )
}

/// Render original Python Unicode code points with the shared scalar repr rules.
///
/// Each value in `0..=0x10ffff` is one original code point. Surrogates remain
/// independent points, including adjacent high/low values; they are escaped
/// without UTF-16 pairing. Quote selection examines the complete operand before
/// escaping. No decoding, normalization or IO occurs. Scalar printability uses
/// the same locked Unicode profile as [`python_repr_str`].
///
/// # Errors
/// Returns [`KerykeionError::InvalidConfiguration`] for a value outside Python's
/// Unicode range, before rendering any part of the operand.
pub fn python_repr_points(value: &[u32]) -> Result<String> {
    if value.iter().any(|point| *point > 0x10ffff) {
        return Err(KerykeionError::InvalidConfiguration(
            "Unicode code point is outside range(0x110000)".into(),
        ));
    }
    Ok(python_repr_codepoints(value.iter().copied()))
}

/// Escape admitted scalars with one cached Unicode-category matcher.
/// Quote choice examines the complete operand; isolated surrogates bypass scalar
/// printability and keep their literal escapes. The same locked regex profile
/// and x/u/U widths serve every native string carrier. No normalization or IO
/// occurs; the fixed category expression cannot fail to compile.
fn python_repr_codepoints(value: impl IntoIterator<Item = u32>) -> String {
    use std::sync::OnceLock;
    static PRINTABLE: OnceLock<regex::Regex> = OnceLock::new();
    let printable = PRINTABLE.get_or_init(|| {
        regex::Regex::new(r"^[\p{L}\p{M}\p{N}\p{P}\p{S} ]$").expect("valid printable categories")
    });
    let points: Vec<_> = value.into_iter().collect();
    let quote = if points.contains(&u32::from('\'')) && !points.contains(&u32::from('"')) {
        '"'
    } else {
        '\''
    };
    let mut result = String::new();
    result.push(quote);
    for point in points {
        match char::from_u32(point) {
            None if (0xd800..=0xdfff).contains(&point) => {
                result.push_str(&format!("\\u{point:04x}"));
            }
            Some('\\') => result.push_str("\\\\"),
            Some('\n') => result.push_str("\\n"),
            Some('\r') => result.push_str("\\r"),
            Some('\t') => result.push_str("\\t"),
            Some(character) if character == quote => {
                result.push('\\');
                result.push(character);
            }
            Some(character) if point < 32 || character == '\u{007f}' => {
                result.push_str(&format!("\\x{point:02x}"));
            }
            Some(character) if !printable.is_match(&character.to_string()) => {
                if point <= 0xff {
                    result.push_str(&format!("\\x{point:02x}"));
                } else if point <= 0xffff {
                    result.push_str(&format!("\\u{point:04x}"));
                } else {
                    result.push_str(&format!("\\U{point:08x}"));
                }
            }
            Some(character) => result.push(character),
            None => unreachable!("only scalar or Unicode surrogate points are admitted"),
        }
    }
    result.push(quote);
    result
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::points::AstrologicalPoint;
    use std::str::FromStr;

    #[test]
    fn typed_arc_inputs_keep_exact_integer_modulo_and_absolute_endpoint_tolerance() {
        use DegreeInput::{Float, Integer};
        let base = 1_i64 << 60;
        assert!(
            point_between_inputs(Integer(base), Integer(base + 30), Integer(base + 10), false)
                .unwrap()
        );
        assert!(point_between_inputs(Integer(0), Integer(30), Float(1e-13), false).unwrap());
        assert!(
            !point_between_inputs(Float(30.0), Float(-1e-15), Float(359.9999999), true).unwrap()
        );
        assert_eq!(
            angular_separation_inputs(Integer(base + 10), Integer(base + 1)),
            9.0
        );
    }

    #[test]
    fn circular_input_order_retains_divisor_rounded_edge_and_stable_ties() {
        use DegreeInput::{Float, Integer};
        assert_eq!(
            circular_sort_inputs(&[Float(0.0), Float(-1e-15), Float(10.0)]).unwrap(),
            vec![0, 2, 1]
        );
        assert_eq!(
            circular_sort_inputs(&[Integer(1), Integer(361), Integer(-359)]).unwrap(),
            vec![0, 1, 2]
        );
    }

    #[test]
    fn python_repr_str_matches_quote_choice() {
        assert_eq!(python_repr_str("abc"), "'abc'");
        assert_eq!(python_repr_str(""), "''");
        assert_eq!(python_repr_str("it's"), "\"it's\"");
        assert_eq!(python_repr_str("say \"hi\""), "'say \"hi\"'");
    }

    #[test]
    fn python_repr_str_escapes_backslashes_and_ascii_controls() {
        assert_eq!(python_repr_str("bad\n\t\\\u{0000}"), "'bad\\n\\t\\\\\\x00'");
        assert_eq!(python_repr_str("\r\u{0008}\u{007f}"), "'\\r\\x08\\x7f'");
        assert_eq!(python_repr_str("it's\\bad"), "\"it's\\\\bad\"");
        assert_eq!(python_repr_str("a'\"\\"), "'a\\'\"\\\\'");
    }

    #[test]
    fn python_repr_unicode_printability_is_shared_across_string_carriers() {
        let value = "\u{ad}";
        let expected = "'\\xad'";
        assert_eq!(python_repr_str(value), expected);
        assert_eq!(python_repr_wide(&[0xad]), expected);
        assert_eq!(python_repr_points(&[0xad]).unwrap(), expected);
        assert_eq!(
            python_repr_points(&[0xd800, 0xad, 0xdcff]).unwrap(),
            "'\\ud800\\xad\\udcff'"
        );
        assert_eq!(python_repr_str("'\"\\\u{ad}"), "'\\'\"\\\\\\xad'");
        #[cfg(unix)]
        assert_eq!(python_repr_os_str(std::ffi::OsStr::new(value)), expected);
    }

    #[cfg(unix)]
    #[test]
    fn filesystem_repr_keeps_invalid_bytes_distinct_from_valid_utf8_and_escapes() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        for (bytes, expected) in [
            (b"\xff".as_slice(), "'\\udcff'"),
            (b"\xc3\xbf".as_slice(), "'ÿ'"),
            (b"'\xff\\\n".as_slice(), "\"'\\udcff\\\\\\n\""),
            (b"\xc3(\xe2\x82".as_slice(), "'\\udcc3(\\udce2\\udc82'"),
            (b"\\udcff".as_slice(), "'\\\\udcff'"),
        ] {
            assert_eq!(python_repr_os_str(OsStr::from_bytes(bytes)), expected);
        }
        for text in ["", "simple", "it's", "both'\"", "é\n\\"] {
            assert_eq!(python_repr_os_str(OsStr::new(text)), python_repr_str(text));
        }
    }

    #[test]
    fn wrap_180_matches_source_edges() {
        assert_eq!(wrap_180(0.0), 0.0);
        assert_eq!(wrap_180(180.0), -180.0);
        assert_eq!(wrap_180(-180.0), -180.0);
        assert_eq!(wrap_180(350.0), -10.0);
        assert_eq!(wrap_180(-190.0), 170.0);
        assert!((wrap_180(359.999) + 0.001).abs() < 1e-9);
    }

    /// A paired sine/cosine call changes the final longitude by two ULPs on Apple silicon.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn circular_mean_preserves_scalar_rounding_across_the_seam() {
        let first = std::hint::black_box(348.08601722872186);
        let second = std::hint::black_box(35.85643518966775);
        let expected = 11.971226209194798_f64;
        assert_eq!(circular_mean(first, second).to_bits(), expected.to_bits());
        assert_eq!(circular_mean(second, first).to_bits(), expected.to_bits());
    }

    #[test]
    fn circular_mean_handles_seam_and_antipodes() {
        // Across the seam the mean is 0°, not 180°.
        assert!((circular_mean(350.0, 10.0) - 0.0).abs() < 1e-9);
        assert!((circular_mean(90.0, 180.0) - 135.0).abs() < 1e-9);
        // Antipodal: deterministic plain average of normalized positions.
        assert!((circular_mean(0.0, 180.0) - 90.0).abs() < 1e-12);
        assert!((circular_mean(10.0, 190.0) - 100.0).abs() < 1e-12);
    }

    #[test]
    fn circular_sort_orders_from_reference() {
        assert_eq!(
            circular_sort(&[90.0, 0.0, 180.0, 91.0]).unwrap(),
            vec![90.0, 91.0, 180.0, 0.0]
        );
        assert_eq!(circular_sort(&[45.0]).unwrap(), vec![45.0]);
        assert!(circular_sort(&[]).is_err());
        assert!(circular_sort(&[10.0, f64::NAN]).is_err());
    }

    #[test]
    fn point_between_start_inclusive_end_exclusive() {
        assert!(is_point_between(0.0, 90.0, 0.0, false).unwrap());
        assert!(is_point_between(0.0, 90.0, 45.0, false).unwrap());
        assert!(!is_point_between(0.0, 90.0, 90.0, false).unwrap());
        assert!(!is_point_between(0.0, 90.0, 180.0, false).unwrap());
        // Wrap: 350°→10° contains 0°.
        assert!(is_point_between(350.0, 10.0, 0.0, false).unwrap());
        // Reflex span needs the opt-in; quadrant systems never produce one.
        assert!(is_point_between(0.0, 200.0, 100.0, true).unwrap());
        assert!(is_point_between(0.0, 200.0, 100.0, false).is_err());
    }

    #[test]
    fn zodiac_type_normalization() {
        assert_eq!(
            normalize_zodiac_type("tropical").unwrap(),
            ZodiacType::Tropical
        );
        assert_eq!(
            normalize_zodiac_type("Tropic").unwrap(),
            ZodiacType::Tropical
        );
        assert_eq!(
            normalize_zodiac_type("SIDEREAL").unwrap(),
            ZodiacType::Sidereal
        );
        assert!(normalize_zodiac_type("galactic").is_err());
    }

    #[test]
    fn point_numbers_cover_native_and_synthetic_ids() {
        assert_eq!(get_number_from_name("Sun").unwrap(), 0);
        assert_eq!(get_number_from_name("Chiron").unwrap(), 15);
        assert_eq!(get_number_from_name("Poseidon").unwrap(), 47);
        assert_eq!(get_number_from_name("Mean_South_Lunar_Node").unwrap(), 1000);
        assert_eq!(get_number_from_name("True_South_Lunar_Node").unwrap(), 1100);
        assert_eq!(get_number_from_name("White_Moon").unwrap(), 56);
        assert_eq!(get_number_from_name("Ascendant").unwrap(), 9900);
        assert_eq!(get_number_from_name("Imum_Coeli").unwrap(), 9903);
        // Derived points without identifiers stay absent, like the source map.
        assert!(get_number_from_name("Vertex").is_err());
        assert!(AstrologicalPoint::from_str("Sun").is_ok());
    }

    #[test]
    fn house_name_round_trip() {
        assert_eq!(get_house_name(1).unwrap(), HouseName::FirstHouse);
        assert_eq!(get_house_name(12).unwrap(), HouseName::TwelfthHouse);
        assert!(get_house_name(0).is_err());
        assert!(get_house_name(13).is_err());
        assert_eq!(get_house_number(HouseName::SeventhHouse), 7);
    }

    #[test]
    fn lunar_day_index_branches_and_rejections() {
        assert_eq!(lunar_phase_day_index(1).unwrap(), 0);
        assert_eq!(lunar_phase_day_index(6).unwrap(), 1);
        assert_eq!(lunar_phase_day_index(8).unwrap(), 2);
        assert_eq!(lunar_phase_day_index(14).unwrap(), 4);
        assert_eq!(lunar_phase_day_index(21).unwrap(), 6);
        assert_eq!(lunar_phase_day_index(28).unwrap(), 7);
        assert!(lunar_phase_day_index(0).is_err());
        assert_eq!(
            moon_emoji_from_phase_day(14).unwrap(),
            LunarPhaseEmoji::Full
        );
        assert_eq!(
            moon_phase_name_from_phase_day(1).unwrap(),
            LunarPhaseName::NewMoon
        );
    }

    #[test]
    fn control_chars_stripped() {
        assert_eq!(
            strip_illegal_control_chars("a\x00b\x1bc\x7fd\te\nf\rg"),
            "abcd\te\nf\rg"
        );
        assert_eq!(strip_illegal_control_chars("Città ★"), "Città ★");
    }

    #[test]
    fn log_levels_parse_with_info_default() {
        assert_eq!(parse_log_level("debug"), log::LevelFilter::Debug);
        assert_eq!(parse_log_level("WARNING"), log::LevelFilter::Warn);
        assert_eq!(parse_log_level("critical"), log::LevelFilter::Off);
        assert_eq!(parse_log_level("verbose"), log::LevelFilter::Info);
    }

    #[test]
    fn degree_formatting_holds_cusps() {
        // 29.999 within a sign must not print as the next cusp.
        assert_eq!(format_degrees_below_bound(29.999, 30.0, 2), "29.99");
        assert_eq!(format_degrees_below_bound(10.5, 30.0, 2), "10.50");
        // Sign-ceiling guard: 149.99687 is Leo, not 150.00 Virgo.
        assert_eq!(format_absolute_degrees(149.99687, 2), "149.99");
        assert_eq!(format_absolute_degrees(359.999, 2), "359.99");
        assert_eq!(format_absolute_degrees(10.5, 2), "10.50");
    }

    #[test]
    fn timedelta_half_up_minutes() {
        assert_eq!(
            format_timedelta_hhmm(Duration::from_secs(3600 + 30 * 60)),
            "1:30"
        );
        assert_eq!(format_timedelta_hhmm(Duration::from_secs(0)), "0:00");
    }

    #[test]
    fn standalone_iso_display_uses_local_host_and_raw_ancient_policy() {
        assert_eq!(
            format_iso_display("2023-06-15 00:30:12+01:30", "%Y-%m-%d %H:%M|%z").unwrap(),
            "2023-06-15 00:30|+0130"
        );
        assert_eq!(
            format_iso_display("-0500-3-2T1:2:3.4+01:30", "%Y|%m|%d|%H|%M|%S|%%Y").unwrap(),
            "-0500|3|2|1|2|3.4|%-0500"
        );
        assert_eq!(
            format_iso_display("0000-3", "%Y-%m-%d %H:%M:%S").unwrap(),
            "0000-3-01 00:00:00"
        );
        assert!(format_iso_display("2023-02-30T00:00:00", "%Y").is_err());
        assert_eq!(
            format_iso_display("2023-06-15T14:30:12", "🌓%Y\0%j").unwrap(),
            "🌓2023\x00166"
        );
        for (profile, expected) in [
            (
                crate::foundation::time::IsoDisplayProfile::Python312,
                "+0000|UTC",
            ),
            (
                crate::foundation::time::IsoDisplayProfile::Python313,
                "+000000.500000|UTC+00:00:00.500000",
            ),
            (
                crate::foundation::time::IsoDisplayProfile::Python314,
                "+000000.500000|UTC+00:00:00.500000",
            ),
        ] {
            assert_eq!(
                format_iso_display_for_profile("2023-06-15T14:30:12+00:00:00.5", "%z|%Z", profile)
                    .unwrap(),
                expected
            );
        }
    }

    #[test]
    fn iso_display_and_year_extraction() {
        assert_eq!(
            format_iso_display("1990-01-01T12:00:00+01:00", "%Y-%m-%d %H:%M").unwrap(),
            "1990-01-01 12:00"
        );
        assert_eq!(
            format_iso_display("-0500-03-21T12:00:00+01:35", "%Y-%m-%d").unwrap(),
            "-0500-03-21"
        );
        assert_eq!(
            format_iso_display("0000-01-01T00:00:00Z", "%Y").unwrap(),
            "0000"
        );
        assert_eq!(
            extract_year_from_iso("-0500-03-21T12:00:00Z").unwrap(),
            -500
        );
        assert_eq!(extract_year_from_iso("0000-01-01T00:00:00Z").unwrap(), 0);
        assert_eq!(extract_year_from_iso("1940-05-06T00:00:00Z").unwrap(), 1940);
        assert!(format_iso_display("not-a-date", "%Y").is_err());
    }

    #[test]
    fn css_variables_inline_with_fallback() {
        let svg = "<svg><style>:root { --ink: #111; }</style><circle stroke=\"var(--ink)\" fill=\"var(--missing, #fff)\"/></svg>";
        let out = inline_css_variables_in_svg(svg);
        assert!(!out.contains("<style"));
        assert!(out.contains("stroke=\"#111\""));
        assert!(out.contains("fill=\"#fff\""));
        // Nested references resolve over repeated passes (probed source output).
        let nested =
            "<svg><style>a{--a: var(--b);} :root{--b: red;}</style><r fill=\"var(--a)\"/></svg>";
        assert_eq!(
            inline_css_variables_in_svg(nested),
            "<svg><r fill=\"red\"/></svg>"
        );
        // An unterminated declaration defines nothing (probed source output).
        let unterminated = "<svg><style>--x: 1</style><r fill=\"var(--x)\"/></svg>";
        assert_eq!(
            inline_css_variables_in_svg(unterminated),
            "<svg><r fill=\"\"/></svg>"
        );
    }

    #[test]
    fn css_source_pattern_leaves_malformed_uses_and_empty_declarations() {
        assert_eq!(inline_css_variables_in_svg("var(foo)"), "var(foo)");
        assert_eq!(
            inline_css_variables_in_svg("var(--x) var(foo)"),
            " var(foo)"
        );
        assert_eq!(
            inline_css_variables_in_svg("<style>--x:;</style>var(--x, red)"),
            "red"
        );
        assert_eq!(
            inline_css_variables_in_svg("var(--x, var(--y, red))"),
            "red"
        );
    }

    #[test]
    fn css_source_warning_is_only_ten_changed_passes() {
        let fixed = "<style>--x: var(--x);</style>var(--x)";
        assert_eq!(
            inline_css_variables_with_warning(fixed),
            ("var(--x)".into(), false)
        );
        assert_eq!(
            inline_css_variables_with_warning("var(foo)"),
            ("var(foo)".into(), false)
        );
        for (count, warn) in [(9, false), (10, true)] {
            let mut svg = String::from("<style>");
            for n in 0..count {
                svg.push_str(&format!("--v{n}: "));
                if n + 1 == count {
                    svg.push_str("red;");
                } else {
                    svg.push_str(&format!("var(--v{});", n + 1));
                }
            }
            svg.push_str("</style>var(--v0)");
            assert_eq!(
                inline_css_variables_with_warning(&svg),
                ("red".into(), warn)
            );
        }
    }

    #[test]
    fn css_declarations_do_not_overlap_inside_another_value() {
        let css = "<style>--outer: --inner: red;</style>var(--inner, blue)";
        assert_eq!(inline_css_variables_in_svg(css), "blue");
    }

    #[test]
    fn polar_latitude_clamps_at_66() {
        assert_eq!(check_and_adjust_polar_latitude(89.0).unwrap(), 66.0);
        assert_eq!(check_and_adjust_polar_latitude(-80.0).unwrap(), -66.0);
        assert_eq!(check_and_adjust_polar_latitude(41.9).unwrap(), 41.9);
        assert!(check_and_adjust_polar_latitude(100.0).is_err());
    }

    #[test]
    fn sect_defaults_to_day() {
        assert!(resolve_sect_is_diurnal(None));
        assert!(!resolve_sect_is_diurnal(Some(false)));
    }
}
