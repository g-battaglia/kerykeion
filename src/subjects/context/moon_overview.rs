//! Render an existing Moon overview as semantic XML, not as an SVG chart.
//!
//! [`native`], [`supplied`] and [`stored`] converge on the same section writers.
//! A view is a read-only selection of existing model fields, comparable to passing
//! references from a Python model rather than constructing another model. Strings
//! and stored arbitrary-size integers stay borrowed; small numeric values are
//! copied. The returned XML string owns its text and does not retain those views.
//! No astronomical positions, events, durations or location defaults are computed.
//!
//! Stored input must already have passed document admission. Projection requires
//! the declared primitive types; it is not general JSON coercion. Missing and null
//! optional fields both become `None`. Present empty strings remain present, and
//! present empty nested records can still produce empty/self-closing containers.
//! Required root timestamp, datestamp and moon fields have no defaults.
//!
//! XML order is root metadata, moon, optional sun, optional location. The shared
//! context helpers escape text/attributes and strip illegal XML controls; callers
//! supply text, never pre-escaped markup. Float precision is a display convention,
//! not an accuracy claim. No unit conversion or scientific range validation occurs.
//!
//! # Model conventions
//!
//! The canonical [`crate::sky::moon_phase`] records supply these conventions:
//!
//! * **Timestamps:** Unix seconds relative to 1970-01-01 UTC; native factories
//!   truncate fractional seconds toward zero. Stored integers print exactly.
//! * **Sun instants:** local aware datetimes. [`ContextDateTime`] preserves civil
//!   fields and the supplied UTC offset without looking up a timezone.
//! * **Sun position:** degrees above the horizon, azimuth north through east,
//!   distance in kilometres. Native solar altitude is unrefracted; see
//!   [`equatorial_to_horizontal`].
//! * **Supplied Moon position:** model angles in degrees, distance in kilometres.
//!   This renderer neither chooses an observer/frame nor supplies missing geometry.
//! * **Moon summary phase:** dimensionless lunation fraction, conventionally
//!   Sun–Moon elongation divided by 360 degrees.
//! * **Illumination details:** percent in 0–100, visible fraction in 0–1. Here
//!   `phase_angle` is elongation in degrees, not the astronomical phase angle.
//! * **Location precision:** copied integer annotation, not a rounding instruction
//!   or accuracy guarantee. Coordinate labels remain unchanged.
//!
//! These describe canonical model meanings, not additional admission checks.
//! Caller-supplied values are not repaired to those ranges. Display precision,
//! optional-container presence and attribute order remain independent of units.

use super::{
    Attrs, ContextDateTime, MoonContext, close_tag, element, open_tag, self_closing, sign_full_name,
};
use crate::{foundation::json::Value as Raw, sky::moon_phase::*};
use std::fmt;

/// Decimal integer metadata without narrowing an admitted stored value to `i64`.
#[derive(Clone, Copy)]
enum Integer<'a> {
    /// Copied native timestamp/day-count/precision value.
    Native(i64),
    /// Borrowed arbitrary-size stored integer, printed with all digits intact.
    Stored(&'a bigdecimal::num_bigint::BigInt),
}
impl fmt::Display for Integer<'_> {
    /// Write ordinary decimal integer text; only the supplied formatter can fail.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Native(v) => v.fmt(f),
            Self::Stored(v) => v.fmt(f),
        }
    }
}

/// Borrow the first matching object member, or a null sentinel if absent.
///
/// An explicit null and a missing key intentionally share the same projection.
/// A non-object returns the internal admitted-field type error; unknown members
/// are not inspected by this lookup.
fn field<'a>(document: &'a Raw, name: &str) -> crate::Result<&'a Raw> {
    let Raw::Object(fields) = document else {
        return Err(invalid());
    };
    Ok(fields
        .iter()
        .find(|(key, _)| key == name)
        .map_or(&Raw::Null, |(_, value)| value))
}
/// Report an internal projection invariant failure, not a new admission error.
/// All primitive/type/temporal failures here use the same unchanged message.
fn invalid() -> crate::KerykeionError {
    crate::KerykeionError::InternalError("admitted lunar presentation field changed type".into())
}
/// Borrow a string, preserving empty text; reject every other primitive type.
fn text(value: &Raw) -> crate::Result<&str> {
    if let Raw::String(value) = value {
        Ok(value)
    } else {
        Err(invalid())
    }
}
/// Borrow an exact stored integer; numeric floats and numeric strings are not
/// accepted as integer metadata, even when their values would be integral.
fn integer(value: &Raw) -> crate::Result<Integer<'_>> {
    match value {
        Raw::Integer(value) => Ok(Integer::Stored(value)),
        _ => Err(invalid()),
    }
}
/// Project a stored number or an exact integer convertible to a float.
///
/// Units/range are not changed or revalidated here. A missing floating-point
/// representation, failed integer-to-float parse or another primitive kind returns
/// [`invalid`]. Integer conversion follows Rust's `f64` parser, not a finite-range
/// validator.
fn number(value: &Raw) -> crate::Result<f64> {
    match value {
        Raw::Number(value) => value.as_f64().ok_or_else(invalid),
        Raw::Integer(value) => value.to_string().parse().map_err(|_| invalid()),
        _ => Err(invalid()),
    }
}
/// Copy a boolean; strings and numeric truth values are not coerced.
fn boolean(value: &Raw) -> crate::Result<bool> {
    if let Raw::Bool(value) = value {
        Ok(*value)
    } else {
        Err(invalid())
    }
}
/// Borrow an ordered string array, retaining duplicates and empty strings.
/// An empty array is valid; a non-array or any non-string item returns [`invalid`].
fn texts(value: &Raw) -> crate::Result<Vec<&str>> {
    if let Raw::Array(values) = value {
        values.iter().map(text).collect()
    } else {
        Err(invalid())
    }
}
/// Admit the existing aware model datetime representation for context formatting.
/// Any JSON-conversion or datetime-admission failure maps to [`invalid`]; this
/// renderer does not calculate a new event time or substitute a timezone.
fn instant(value: &Raw) -> crate::Result<ContextDateTime> {
    let value = value.value().map_err(|_| invalid())?;
    crate::foundation::time::admit_aware_model_datetime_json(&value)
        .map(|moment| ContextDateTime::from_native(&moment))
        .map_err(|_| invalid())
}
/// Read the existing ISO-duration JSON representation through the shared utility.
/// JSON/conversion failures map to [`invalid`]; no day-length estimate is made.
fn duration(value: &Raw) -> crate::Result<chrono::Duration> {
    crate::foundation::utilities::iso_duration_opt::admit_json(
        &value.value().map_err(|_| invalid())?,
    )
    .map_err(|_| invalid())
}
/// Read an optional member once: missing/null yields `None` without invoking
/// `read`; a present value invokes `read` once and preserves its error.
/// Present empty text, arrays and records are not treated as absence.
fn optional<'a, T>(
    document: &'a Raw,
    name: &str,
    read: impl FnOnce(&'a Raw) -> crate::Result<T>,
) -> crate::Result<Option<T>> {
    let value = field(document, name)?;
    if matches!(value, Raw::Null) {
        Ok(None)
    } else {
        read(value).map(Some)
    }
}
/// Format the supplied value to `places` decimal places, without unit conversion.
/// Precision controls XML display only; it is not a numerical-accuracy guarantee.
fn fixed(value: f64, places: usize) -> String {
    format!("{value:.places$}")
}

/// Context boolean spelling: lowercase `"true"`/`"false"`, not Rust debug text
/// or Python's capitalized boolean representation.
fn python_bool(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

/// Optional solar position from [`MoonPhaseSunPosition`], rendered with two
/// decimals. Native altitude is unrefracted degrees, azimuth is north through
/// east, and distance is kilometres; no observer/frame conversion occurs here.
struct SunPositionView {
    /// Degrees above the horizon; omitted when absent, otherwise two decimals.
    altitude: Option<f64>,
    /// Degrees north through east, without rotating the supplied value.
    azimuth: Option<f64>,
    /// Earth–Sun distance in kilometres, without further conversion.
    distance: Option<f64>,
}

impl<'a> SunPositionView {
    /// Copy the three optional native position numbers without changing units.
    fn from_native(value: &'a MoonPhaseSunPosition) -> Self {
        Self {
            altitude: value.altitude.as_ref().map(|v| *v),
            azimuth: value.azimuth.as_ref().map(|v| *v),
            distance: value.distance.as_ref().map(|v| *v),
        }
    }
    /// Read optional numeric position members; missing/null stays absent and
    /// wrong primitive types return the internal projection error.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            altitude: optional(value, "altitude", number)?,
            azimuth: optional(value, "azimuth", number)?,
            distance: optional(value, "distance", number)?,
        })
    }
}

/// Optional solar-eclipse metadata, emitted as attributes without forecasting or
/// interpreting the supplied type/visibility labels. See [`MoonPhaseSolarEclipse`].
struct SolarEclipseView<'a> {
    /// Exact supplied timestamp metadata; not derived from the date label.
    timestamp: Option<Integer<'a>>,
    /// Supplied date label, including an explicitly empty label.
    datestamp: Option<&'a str>,
    /// Supplied classification, written under the XML attribute name `type`.
    eclipse_type: Option<&'a str>,
    /// Supplied visibility-region description, not a visibility calculation.
    visibility_regions: Option<&'a str>,
}

impl<'a> SolarEclipseView<'a> {
    /// Borrow native eclipse labels and copy its optional integer timestamp.
    fn from_native(value: &'a MoonPhaseSolarEclipse) -> Self {
        Self {
            timestamp: value.timestamp.as_ref().map(|v| Integer::Native(*v)),
            datestamp: value.datestamp.as_deref(),
            eclipse_type: value.eclipse_type.as_deref(),
            visibility_regions: value.visibility_regions.as_deref(),
        }
    }
    /// Read optional solar-eclipse members, mapping stored `type` to the view's
    /// `eclipse_type`; missing/null is absent, wrong primitive types fail.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            timestamp: optional(value, "timestamp", integer)?,
            datestamp: optional(value, "datestamp", text)?,
            eclipse_type: optional(value, "type", text)?,
            visibility_regions: optional(value, "visibility_regions", text)?,
        })
    }
}

/// Optional lunar-eclipse metadata with the same attribute policy as the solar
/// record, retaining its separate model identity. See [`MoonPhaseLunarEclipse`].
struct LunarEclipseView<'a> {
    /// Exact supplied timestamp metadata, retained independently of the label.
    timestamp: Option<Integer<'a>>,
    /// Supplied date label; no datetime reformatting is applied.
    datestamp: Option<&'a str>,
    /// Supplied classification, written under the XML attribute name `type`.
    eclipse_type: Option<&'a str>,
    /// Supplied visibility-region description, escaped as ordinary text.
    visibility_regions: Option<&'a str>,
}

impl<'a> LunarEclipseView<'a> {
    /// Borrow native lunar-eclipse labels without reinterpreting classification.
    fn from_native(value: &'a MoonPhaseLunarEclipse) -> Self {
        Self {
            timestamp: value.timestamp.as_ref().map(|v| Integer::Native(*v)),
            datestamp: value.datestamp.as_deref(),
            eclipse_type: value.eclipse_type.as_deref(),
            visibility_regions: value.visibility_regions.as_deref(),
        }
    }
    /// Read optional lunar-eclipse metadata, borrowing integer/string members;
    /// stored `type` is a label, not a parsed classification enum.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            timestamp: optional(value, "timestamp", integer)?,
            datestamp: optional(value, "datestamp", text)?,
            eclipse_type: optional(value, "type", text)?,
            visibility_regions: optional(value, "visibility_regions", text)?,
        })
    }
}

/// Solar times, day length and optional position/eclipse data.
///
/// Moments use [`ContextDateTime::isoformat`]; day length uses the shared `HH:MM`
/// label formatter. Missing values are omitted, not calculated from coordinates.
struct SunInfoView<'a> {
    /// Supplied sunrise moment; absence omits the element.
    sunrise: Option<ContextDateTime>,
    /// Supplied sunset moment, independently optional from sunrise.
    sunset: Option<ContextDateTime>,
    /// Supplied solar-noon moment; not inferred from rise/set times.
    solar_noon: Option<ContextDateTime>,
    /// Supplied elapsed duration, displayed through the shared `HH:MM` formatter.
    day_length: Option<chrono::Duration>,
    /// Present solar-position container, even when its attributes are absent.
    position: Option<SunPositionView>,
    /// Optional next-eclipse metadata, already selected upstream.
    next_solar_eclipse: Option<SolarEclipseView<'a>>,
}

impl<'a> SunInfoView<'a> {
    /// Adapt native moments/duration and borrow nested solar/eclipse metadata.
    fn from_native(value: &'a MoonPhaseSunInfo) -> Self {
        Self {
            sunrise: value.sunrise.as_ref().map(ContextDateTime::from_native),
            sunset: value.sunset.as_ref().map(ContextDateTime::from_native),
            solar_noon: value.solar_noon.as_ref().map(ContextDateTime::from_native),
            day_length: value.day_length.as_ref().map(|v| *v),
            position: value.position.as_ref().map(SunPositionView::from_native),
            next_solar_eclipse: value
                .next_solar_eclipse
                .as_ref()
                .map(SolarEclipseView::from_native),
        }
    }
    /// Project optional moments, duration and nested records through their shared
    /// readers; propagate any encountered type/temporal projection failure.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            sunrise: optional(value, "sunrise", instant)?,
            sunset: optional(value, "sunset", instant)?,
            solar_noon: optional(value, "solar_noon", instant)?,
            day_length: optional(value, "day_length", duration)?,
            position: optional(value, "position", SunPositionView::from_document)?,
            next_solar_eclipse: optional(
                value,
                "next_solar_eclipse",
                SolarEclipseView::from_document,
            )?,
        })
    }
}

/// Required Sun/Moon sign codes within a present zodiac record. Native enums
/// supply their codes; stored strings pass through the shared full-name lookup.
struct ZodiacView<'a> {
    /// Required Sun sign code for the full-name attribute lookup.
    sun_sign: &'a str,
    /// Required Moon sign code for the full-name attribute lookup.
    moon_sign: &'a str,
}

impl<'a> ZodiacView<'a> {
    /// Borrow the native sign enums' canonical codes for later full-name lookup.
    fn from_native(value: &'a MoonPhaseZodiac) -> Self {
        Self {
            sun_sign: value.sun_sign.code(),
            moon_sign: value.moon_sign.code(),
        }
    }
    /// Require both sign strings in a present zodiac object; missing/null is an
    /// error here rather than an optional sign or a generated default.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            sun_sign: text(field(value, "sun_sign")?)?,
            moon_sign: text(field(value, "moon_sign")?)?,
        })
    }
}

/// Optional event-window metadata retained verbatim, including integer day counts.
/// No last/next search, timestamp conversion or relative-day calculation occurs.
struct EventMomentView<'a> {
    /// Exact supplied event timestamp metadata.
    timestamp: Option<Integer<'a>>,
    /// Supplied date label, not recalculated from the timestamp.
    datestamp: Option<&'a str>,
    /// Supplied integer days since the event, without a new rounding calculation.
    days_ago: Option<Integer<'a>>,
    /// Supplied integer days until the event, independently optional.
    days_ahead: Option<Integer<'a>>,
    /// Optional event label, escaped as an attribute.
    name: Option<&'a str>,
    /// Optional description; it is text, not XML markup.
    description: Option<&'a str>,
}

impl<'a> EventMomentView<'a> {
    /// Borrow native event labels and copy exact timestamp/day-count metadata.
    fn from_native(value: &'a MoonPhaseEventMoment) -> Self {
        Self {
            timestamp: value.timestamp.as_ref().map(|v| Integer::Native(*v)),
            datestamp: value.datestamp.as_deref(),
            days_ago: value.days_ago.as_ref().map(|v| Integer::Native(*v)),
            days_ahead: value.days_ahead.as_ref().map(|v| Integer::Native(*v)),
            name: value.name.as_deref(),
            description: value.description.as_deref(),
        }
    }
    /// Borrow optional exact integer/string event members, without date parsing
    /// or deriving one metadata field from another.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            timestamp: optional(value, "timestamp", integer)?,
            datestamp: optional(value, "datestamp", text)?,
            days_ago: optional(value, "days_ago", integer)?,
            days_ahead: optional(value, "days_ahead", integer)?,
            name: optional(value, "name", text)?,
            description: optional(value, "description", text)?,
        })
    }
}

/// Present major-phase window, with independently optional last and next events.
/// An empty window remains present and produces paired container tags.
struct MajorPhaseWindowView<'a> {
    /// Optional prior-event metadata, rendered before `next`.
    last: Option<EventMomentView<'a>>,
    /// Optional following-event metadata; not searched for by the renderer.
    next: Option<EventMomentView<'a>>,
}

impl<'a> MajorPhaseWindowView<'a> {
    /// Adapt independently optional last/next events without finding new ones.
    fn from_native(value: &'a MoonPhaseMajorPhaseWindow) -> Self {
        Self {
            last: value.last.as_ref().map(EventMomentView::from_native),
            next: value.next.as_ref().map(EventMomentView::from_native),
        }
    }
    /// Project independently optional last/next objects; a present empty object
    /// remains a window, while a nested wrong type fails projection.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            last: optional(value, "last", EventMomentView::from_document)?,
            next: optional(value, "next", EventMomentView::from_document)?,
        })
    }
}

/// Optional windows emitted in new, first-quarter, full, last-quarter order,
/// independent of their timestamps; this is presentation order, not a time sort.
struct UpcomingPhasesView<'a> {
    /// New-moon window, first in presentation order when present.
    new_moon: Option<MajorPhaseWindowView<'a>>,
    /// First-quarter window, following new moon.
    first_quarter: Option<MajorPhaseWindowView<'a>>,
    /// Full-moon window, following first quarter.
    full_moon: Option<MajorPhaseWindowView<'a>>,
    /// Last-quarter window, last in presentation order.
    last_quarter: Option<MajorPhaseWindowView<'a>>,
}

impl<'a> UpcomingPhasesView<'a> {
    /// Adapt the four optional native windows without sorting them by time.
    fn from_native(value: &'a MoonPhaseUpcomingPhases) -> Self {
        Self {
            new_moon: value
                .new_moon
                .as_ref()
                .map(MajorPhaseWindowView::from_native),
            first_quarter: value
                .first_quarter
                .as_ref()
                .map(MajorPhaseWindowView::from_native),
            full_moon: value
                .full_moon
                .as_ref()
                .map(MajorPhaseWindowView::from_native),
            last_quarter: value
                .last_quarter
                .as_ref()
                .map(MajorPhaseWindowView::from_native),
        }
    }
    /// Read the four optional named windows, retaining their presence rather
    /// than selecting or sorting them by timestamp.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            new_moon: optional(value, "new_moon", MajorPhaseWindowView::from_document)?,
            first_quarter: optional(value, "first_quarter", MajorPhaseWindowView::from_document)?,
            full_moon: optional(value, "full_moon", MajorPhaseWindowView::from_document)?,
            last_quarter: optional(value, "last_quarter", MajorPhaseWindowView::from_document)?,
        })
    }
}

/// Supplied illumination measurements: percentage prints to one decimal, visible
/// fraction to four, and phase angle to two, without recomputation or conversion.
struct IlluminationDetailsView {
    /// Supplied percentage, printed to one decimal without a percent-sign suffix.
    percentage: Option<f64>,
    /// Supplied visible fraction, printed to four decimals without rescaling.
    visible_fraction: Option<f64>,
    /// Supplied phase angle in the model's angular unit, printed to two decimals.
    phase_angle: Option<f64>,
}

impl<'a> IlluminationDetailsView {
    /// Copy supplied optional illumination numbers without deriving any others.
    fn from_native(value: &'a MoonPhaseIlluminationDetails) -> Self {
        Self {
            percentage: value.percentage.as_ref().map(|v| *v),
            visible_fraction: value.visible_fraction.as_ref().map(|v| *v),
            phase_angle: value.phase_angle.as_ref().map(|v| *v),
        }
    }
    /// Read optional illumination numbers; no percentage/fraction conversion or
    /// new range check is performed by this post-admission projection.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            percentage: optional(value, "percentage", number)?,
            visible_fraction: optional(value, "visible_fraction", number)?,
            phase_angle: optional(value, "phase_angle", number)?,
        })
    }
}

/// Optional lunar geometry from [`MoonPhaseMoonPosition`]. Each present value
/// prints to two decimals in its model units; distance is not an angular value.
struct MoonPositionView {
    /// Supplied lunar altitude, printed to two decimals.
    altitude: Option<f64>,
    /// Supplied lunar azimuth, with no sign/origin convention change here.
    azimuth: Option<f64>,
    /// Supplied lunar distance, retained in the model's distance unit.
    distance: Option<f64>,
    /// Supplied parallactic angle, printed without angular conversion.
    parallactic_angle: Option<f64>,
    /// Supplied phase angle, printed without angular conversion.
    phase_angle: Option<f64>,
}

impl<'a> MoonPositionView {
    /// Copy supplied lunar geometry without observer/frame/unit conversion.
    fn from_native(value: &'a MoonPhaseMoonPosition) -> Self {
        Self {
            altitude: value.altitude.as_ref().map(|v| *v),
            azimuth: value.azimuth.as_ref().map(|v| *v),
            distance: value.distance.as_ref().map(|v| *v),
            parallactic_angle: value.parallactic_angle.as_ref().map(|v| *v),
            phase_angle: value.phase_angle.as_ref().map(|v| *v),
        }
    }
    /// Read optional lunar position numbers with the shared numeric reader;
    /// missing/null is absent, and model units are retained unchanged.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            altitude: optional(value, "altitude", number)?,
            azimuth: optional(value, "azimuth", number)?,
            distance: optional(value, "distance", number)?,
            parallactic_angle: optional(value, "parallactic_angle", number)?,
            phase_angle: optional(value, "phase_angle", number)?,
        })
    }
}

/// Caller-supplied equipment recommendations, rendered as escaped attributes.
/// Text is not interpreted as magnification numbers, HTML or XML fragments.
struct ViewingEquipmentView<'a> {
    /// Supplied filter recommendation; empty text remains a present attribute.
    filters: Option<&'a str>,
    /// Supplied telescope recommendation, not a generated equipment choice.
    telescope: Option<&'a str>,
    /// Supplied magnification label; no numeric/unit parsing occurs here.
    best_magnification: Option<&'a str>,
}

impl<'a> ViewingEquipmentView<'a> {
    /// Borrow native recommendation strings, preserving explicit empty labels.
    fn from_native(value: &'a MoonPhaseViewingEquipment) -> Self {
        Self {
            filters: value.filters.as_deref(),
            telescope: value.telescope.as_deref(),
            best_magnification: value.best_magnification.as_deref(),
        }
    }
    /// Borrow optional equipment strings; empty labels are valid, numeric
    /// magnification values are not coerced into text here.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            filters: optional(value, "filters", text)?,
            telescope: optional(value, "telescope", text)?,
            best_magnification: optional(value, "best_magnification", text)?,
        })
    }
}

/// Optional qualitative labels/equipment already present on the input model.
/// The renderer neither assesses conditions nor generates recommendations.
struct ViewingConditionsView<'a> {
    /// Supplied quality label, not an interpretation calculated by this view.
    phase_quality: Option<&'a str>,
    /// Presence creates nested equipment XML, even if all equipment labels are absent.
    recommended_equipment: Option<ViewingEquipmentView<'a>>,
}

impl<'a> ViewingConditionsView<'a> {
    /// Preserve optional native conditions/equipment container presence.
    fn from_native(value: &'a MoonPhaseViewingConditions) -> Self {
        Self {
            phase_quality: value.phase_quality.as_deref(),
            recommended_equipment: value
                .recommended_equipment
                .as_ref()
                .map(ViewingEquipmentView::from_native),
        }
    }
    /// Read the optional quality label/equipment object and propagate encountered
    /// type errors, retaining a present empty equipment record.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            phase_quality: optional(value, "phase_quality", text)?,
            recommended_equipment: optional(
                value,
                "recommended_equipment",
                ViewingEquipmentView::from_document,
            )?,
        })
    }
}

/// Supplied visibility data; visible hours print to one decimal. Presence of
/// conditions, not the truthiness of their labels, controls nested XML shape.
struct VisibilityView<'a> {
    /// Supplied hours visible, printed to one decimal.
    visible_hours: Option<f64>,
    /// Supplied viewing-time label, not converted to a datetime.
    best_viewing_time: Option<&'a str>,
    /// Supplied rating label, including an explicitly empty string.
    visibility_rating: Option<&'a str>,
    /// Supplied illumination label; not a fraction to rescale here.
    illumination: Option<&'a str>,
    /// Presence switches visibility from a self-closing tag to a nested block.
    viewing_conditions: Option<ViewingConditionsView<'a>>,
}

impl<'a> VisibilityView<'a> {
    /// Borrow native visibility labels and adapt optional supplied conditions.
    fn from_native(value: &'a MoonPhaseVisibility) -> Self {
        Self {
            visible_hours: value.visible_hours.as_ref().map(|v| *v),
            best_viewing_time: value.best_viewing_time.as_deref(),
            visibility_rating: value.visibility_rating.as_deref(),
            illumination: value.illumination.as_deref(),
            viewing_conditions: value
                .viewing_conditions
                .as_ref()
                .map(ViewingConditionsView::from_native),
        }
    }
    /// Read optional visibility numbers/text and nested conditions without
    /// generating advice or using label truthiness as a presence test.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            visible_hours: optional(value, "visible_hours", number)?,
            best_viewing_time: optional(value, "best_viewing_time", text)?,
            visibility_rating: optional(value, "visibility_rating", text)?,
            illumination: optional(value, "illumination", text)?,
            viewing_conditions: optional(
                value,
                "viewing_conditions",
                ViewingConditionsView::from_document,
            )?,
        })
    }
}

/// Optional lunar detail sections, rendered as position, visibility, upcoming
/// phases, then illumination. A present empty detail record keeps its container.
struct MoonDetailedView<'a> {
    /// Optional position attributes, first in detail order.
    position: Option<MoonPositionView>,
    /// Optional visibility attributes and nested conditions/equipment.
    visibility: Option<VisibilityView<'a>>,
    /// Optional major-phase windows, retaining their declared order.
    upcoming_phases: Option<UpcomingPhasesView<'a>>,
    /// Optional illumination measurements, last in detail order.
    illumination_details: Option<IlluminationDetailsView>,
}

impl<'a> MoonDetailedView<'a> {
    /// Adapt only the optional detail sections already present on the model.
    fn from_native(value: &'a MoonPhaseMoonDetailed) -> Self {
        Self {
            position: value.position.as_ref().map(MoonPositionView::from_native),
            visibility: value.visibility.as_ref().map(VisibilityView::from_native),
            upcoming_phases: value
                .upcoming_phases
                .as_ref()
                .map(UpcomingPhasesView::from_native),
            illumination_details: value
                .illumination_details
                .as_ref()
                .map(IlluminationDetailsView::from_native),
        }
    }
    /// Project the optional detail groups through their dedicated readers;
    /// preserve an empty group and propagate errors from a present wrong type.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            position: optional(value, "position", MoonPositionView::from_document)?,
            visibility: optional(value, "visibility", VisibilityView::from_document)?,
            upcoming_phases: optional(value, "upcoming_phases", UpcomingPhasesView::from_document)?,
            illumination_details: optional(
                value,
                "illumination_details",
                IlluminationDetailsView::from_document,
            )?,
        })
    }
}

/// Supplied viewing period and ordered recommendation text. Start/end stay as
/// strings; duration prints in hours to one decimal. Missing and empty
/// recommendation lists both yield a self-closing period element.
struct OptimalViewingPeriodView<'a> {
    /// Supplied start label; no timezone conversion or clock lookup occurs.
    start_time: Option<&'a str>,
    /// Supplied end label, independently optional from start.
    end_time: Option<&'a str>,
    /// Supplied elapsed hours, printed to one decimal rather than inferred from labels.
    duration_hours: Option<f64>,
    /// Supplied viewing-quality text.
    viewing_quality: Option<&'a str>,
    /// Ordered recommendation text; absent and empty lists render the same shape.
    recommendations: Option<Vec<&'a str>>,
}

impl<'a> OptimalViewingPeriodView<'a> {
    /// Borrow period labels and recommendation strings, allocating only the
    /// vector of references and preserving recommendation order/duplicates.
    fn from_native(value: &'a MoonPhaseOptimalViewingPeriod) -> Self {
        Self {
            start_time: value.start_time.as_deref(),
            end_time: value.end_time.as_deref(),
            duration_hours: value.duration_hours.as_ref().map(|v| *v),
            viewing_quality: value.viewing_quality.as_deref(),
            recommendations: value
                .recommendations
                .as_ref()
                .map(|v| v.iter().map(String::as_str).collect()),
        }
    }
    /// Borrow optional period labels and an ordered string recommendation array.
    /// Missing/null and empty arrays remain distinct in the view, though both
    /// render a self-closing period when no recommendation items exist.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            start_time: optional(value, "start_time", text)?,
            end_time: optional(value, "end_time", text)?,
            duration_hours: optional(value, "duration_hours", number)?,
            viewing_quality: optional(value, "viewing_quality", text)?,
            recommendations: optional(value, "recommendations", texts)?,
        })
    }
}

/// Optional visibility flags and viewing period. Explicit `false` flags remain
/// attributes; a present record without a period emits a self-closing events tag.
struct EventsView<'a> {
    /// Supplied rise visibility; `Some(false)` is not omitted.
    moonrise_visible: Option<bool>,
    /// Supplied set visibility; absence is distinct from false.
    moonset_visible: Option<bool>,
    /// Presence creates paired events tags with a nested period.
    optimal_viewing_period: Option<OptimalViewingPeriodView<'a>>,
}

impl<'a> EventsView<'a> {
    /// Copy visibility flags and retain optional native viewing-period presence.
    fn from_native(value: &'a MoonPhaseEvents) -> Self {
        Self {
            moonrise_visible: value.moonrise_visible.as_ref().map(|v| *v),
            moonset_visible: value.moonset_visible.as_ref().map(|v| *v),
            optimal_viewing_period: value
                .optimal_viewing_period
                .as_ref()
                .map(OptimalViewingPeriodView::from_native),
        }
    }
    /// Read optional booleans and period; explicit false is present, not absent.
    /// Wrong flag types fail rather than using numeric/string truthiness.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            moonrise_visible: optional(value, "moonrise_visible", boolean)?,
            moonset_visible: optional(value, "moonset_visible", boolean)?,
            optimal_viewing_period: optional(
                value,
                "optimal_viewing_period",
                OptimalViewingPeriodView::from_document,
            )?,
        })
    }
}

/// Lunar summary fields in the context format's declared order.
///
/// Native phase names/stage/emoji use their canonical labels; stored labels remain
/// text. Optional numeric zero and empty strings stay present. The supplied phase
/// prints to three decimals; age/timestamps retain exact integer text. Nested
/// zodiac, eclipse, detailed and event blocks are controlled by their own presence.
struct MoonSummaryView<'a> {
    /// Supplied phase value, printed to three decimals without rescaling.
    phase: Option<f64>,
    /// Canonical native phase name or supplied stored text.
    phase_name: Option<&'a str>,
    /// Canonical native major-phase name or supplied stored text.
    major_phase: Option<&'a str>,
    /// Canonical native stage label or supplied stored text.
    stage: Option<&'a str>,
    /// Supplied illumination text, not parsed as a numeric percentage.
    illumination: Option<&'a str>,
    /// Supplied integer lunar age in days, without a new rounding step.
    age_days: Option<Integer<'a>>,
    /// Supplied lunar-cycle label.
    lunar_cycle: Option<&'a str>,
    /// Canonical native emoji or supplied stored text, escaped as text content.
    emoji: Option<&'a str>,
    /// Optional Sun/Moon sign record with required sign strings when present.
    zodiac: Option<ZodiacView<'a>>,
    /// Supplied rise label, independent of the optional integer timestamp.
    moonrise: Option<&'a str>,
    /// Exact supplied rise timestamp metadata.
    moonrise_timestamp: Option<Integer<'a>>,
    /// Supplied set label, independent of the optional integer timestamp.
    moonset: Option<&'a str>,
    /// Exact supplied set timestamp metadata.
    moonset_timestamp: Option<Integer<'a>>,
    /// Optional next-lunar-eclipse attributes, selected upstream.
    next_lunar_eclipse: Option<LunarEclipseView<'a>>,
    /// Optional detail container, including an explicitly empty one.
    detailed: Option<MoonDetailedView<'a>>,
    /// Optional event container, rendered after details.
    events: Option<EventsView<'a>>,
}

impl<'a> MoonSummaryView<'a> {
    /// Borrow native labels/nested records and map phase/stage/emoji enums to
    /// canonical strings; no missing lunar summary field is calculated.
    fn from_native(value: &'a MoonPhaseMoonSummary) -> Self {
        Self {
            phase: value.phase.as_ref().map(|v| *v),
            phase_name: value
                .phase_name
                .map(crate::foundation::points::LunarPhaseName::as_str),
            major_phase: value
                .major_phase
                .map(crate::foundation::points::LunarPhaseName::as_str),
            stage: value.stage.as_ref().map(|v| super::stage_name(*v)),
            illumination: value.illumination.as_deref(),
            age_days: value.age_days.as_ref().map(|v| Integer::Native(*v)),
            lunar_cycle: value.lunar_cycle.as_deref(),
            emoji: value
                .emoji
                .map(crate::foundation::points::LunarPhaseEmoji::as_str),
            zodiac: value.zodiac.as_ref().map(ZodiacView::from_native),
            moonrise: value.moonrise.as_deref(),
            moonrise_timestamp: value
                .moonrise_timestamp
                .as_ref()
                .map(|v| Integer::Native(*v)),
            moonset: value.moonset.as_deref(),
            moonset_timestamp: value
                .moonset_timestamp
                .as_ref()
                .map(|v| Integer::Native(*v)),
            next_lunar_eclipse: value
                .next_lunar_eclipse
                .as_ref()
                .map(LunarEclipseView::from_native),
            detailed: value.detailed.as_ref().map(MoonDetailedView::from_native),
            events: value.events.as_ref().map(EventsView::from_native),
        }
    }
    /// Project optional summary members and nested sections from a required moon
    /// object. Numeric metadata stays typed; stored labels remain strings rather
    /// than being reparsed into native phase/stage/emoji enums.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            phase: optional(value, "phase", number)?,
            phase_name: optional(value, "phase_name", text)?,
            major_phase: optional(value, "major_phase", text)?,
            stage: optional(value, "stage", text)?,
            illumination: optional(value, "illumination", text)?,
            age_days: optional(value, "age_days", integer)?,
            lunar_cycle: optional(value, "lunar_cycle", text)?,
            emoji: optional(value, "emoji", text)?,
            zodiac: optional(value, "zodiac", ZodiacView::from_document)?,
            moonrise: optional(value, "moonrise", text)?,
            moonrise_timestamp: optional(value, "moonrise_timestamp", integer)?,
            moonset: optional(value, "moonset", text)?,
            moonset_timestamp: optional(value, "moonset_timestamp", integer)?,
            next_lunar_eclipse: optional(
                value,
                "next_lunar_eclipse",
                LunarEclipseView::from_document,
            )?,
            detailed: optional(value, "detailed", MoonDetailedView::from_document)?,
            events: optional(value, "events", EventsView::from_document)?,
        })
    }
}

/// Location labels already prepared by [`MoonPhaseLocation`]. Latitude/longitude
/// are strings, not numbers to round here; precision and default-location flags
/// are metadata only. No coordinate or location default is introduced.
struct LocationView<'a> {
    /// Supplied latitude display string, not a value to round here.
    latitude: Option<&'a str>,
    /// Supplied longitude display string, not a value to normalize here.
    longitude: Option<&'a str>,
    /// Exact supplied precision metadata, displayed without applying it to labels.
    precision: Option<Integer<'a>>,
    /// Supplied default-location flag; false remains present.
    using_default_location: Option<bool>,
    /// Optional location note, including empty text.
    note: Option<&'a str>,
}

impl<'a> LocationView<'a> {
    /// Borrow native location labels without parsing or rounding coordinates.
    fn from_native(value: &'a MoonPhaseLocation) -> Self {
        Self {
            latitude: value.latitude.as_deref(),
            longitude: value.longitude.as_deref(),
            precision: value.precision.as_ref().map(|v| Integer::Native(*v)),
            using_default_location: value.using_default_location.as_ref().map(|v| *v),
            note: value.note.as_deref(),
        }
    }
    /// Borrow optional coordinate/note strings and read integer/boolean metadata.
    /// Numeric coordinates are not converted to display strings by this layer.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            latitude: optional(value, "latitude", text)?,
            longitude: optional(value, "longitude", text)?,
            precision: optional(value, "precision", integer)?,
            using_default_location: optional(value, "using_default_location", boolean)?,
            note: optional(value, "note", text)?,
        })
    }
}

/// Required root timestamp/datestamp/moon plus optional Sun/location records.
/// All three input routes converge on this view before allocating XML output.
struct OverviewView<'a> {
    /// Required exact root timestamp, first in root attribute order.
    timestamp: Integer<'a>,
    /// Required root date label, independent of timestamp formatting.
    datestamp: &'a str,
    /// Optional Sun section, rendered after the required Moon section.
    sun: Option<SunInfoView<'a>>,
    /// Required Moon record; an empty record still renders paired Moon tags.
    moon: MoonSummaryView<'a>,
    /// Optional final location element.
    location: Option<LocationView<'a>>,
}

impl<'a> OverviewView<'a> {
    /// Adapt required native root fields and borrow their nested records.
    fn from_native(value: &'a MoonPhaseOverview) -> Self {
        Self {
            timestamp: Integer::Native(value.timestamp),
            datestamp: value.datestamp.as_str(),
            sun: value.sun.as_ref().map(SunInfoView::from_native),
            moon: MoonSummaryView::from_native(&value.moon),
            location: value.location.as_ref().map(LocationView::from_native),
        }
    }
    /// Require timestamp, datestamp and moon; project optional Sun/location only
    /// when present. Complete projection succeeds before XML rendering starts.
    fn from_document(value: &'a Raw) -> crate::Result<Self> {
        Ok(Self {
            timestamp: integer(field(value, "timestamp")?)?,
            datestamp: text(field(value, "datestamp")?)?,
            sun: optional(value, "sun", SunInfoView::from_document)?,
            moon: MoonSummaryView::from_document(field(value, "moon")?)?,
            location: optional(value, "location", LocationView::from_document)?,
        })
    }
}

impl<'a> OverviewView<'a> {
    /// Adapt supplied context temporal values while retaining the borrowed native
    /// moon/location records. Day length uses the provided duration's native value.
    fn from_fields(value: MoonContext<'a>) -> Self {
        Self {
            timestamp: Integer::Native(value.timestamp),
            datestamp: value.datestamp,
            moon: MoonSummaryView::from_native(value.moon),
            location: value.location.map(LocationView::from_native),
            sun: value.sun.map(|sun| SunInfoView {
                sunrise: sun.sunrise,
                sunset: sun.sunset,
                solar_noon: sun.solar_noon,
                day_length: sun.day_length.map(|duration| duration.native()),
                position: sun.position.map(SunPositionView::from_native),
                next_solar_eclipse: sun.next_solar_eclipse.map(SolarEclipseView::from_native),
            }),
        }
    }
}
/// Render a borrowed native overview as owned semantic XML.
///
/// `value` is already calculated; optional fields retain their presence and no
/// data/backend service is acquired. Output has no XML declaration or trailing
/// newline and is not written to a file. See [`render`] for section order/escaping.
pub(super) fn native(value: &MoonPhaseOverview) -> String {
    render(OverviewView::from_native(value))
}
/// Render supplied context fields using the same native section writers.
/// The read-only view is consumed, not its referenced models; the resulting XML
/// owns its text. Supplied datetime/duration values are formatted, not recomputed.
pub(super) fn supplied(value: MoonContext<'_>) -> String {
    render(OverviewView::from_fields(value))
}
/// Project an already-admitted stored overview and render owned semantic XML.
///
/// Required root `timestamp` must be an integer, `datestamp` a string and `moon`
/// an object. Unknown fields are not rendered. Optional missing/null members are
/// omitted; empty text and present nested objects retain their shapes.
///
/// # Errors
///
/// Returns [`crate::KerykeionError::InternalError`] with
/// `"admitted lunar presentation field changed type"` if a required field is
/// missing/null, an encountered primitive/container has the wrong type, or a
/// numeric/temporal projection fails. This is an invariant check after document
/// admission, not a replacement public JSON validator. Formatting starts only
/// after the complete overview view has been projected successfully.
pub(super) fn stored(value: &Raw) -> crate::Result<String> {
    OverviewView::from_document(value).map(render)
}

/// Assemble root metadata, moon, optional sun and optional location in that order.
/// Shared XML helpers escape labels/attributes; joined lines have no trailing
/// newline or XML declaration. Consumes only the view, not its source models.
fn render(overview: OverviewView<'_>) -> String {
    let mut root_attrs = Attrs::new();
    root_attrs
        .set("timestamp", overview.timestamp.to_string())
        .set("datestamp", overview.datestamp);
    let mut lines = vec![open_tag("moon_phase_overview", &root_attrs)];

    append_moon(&mut lines, &overview.moon);
    if let Some(sun) = overview.sun.as_ref() {
        append_sun(&mut lines, sun);
    }
    if let Some(location) = overview.location.as_ref() {
        append_location(&mut lines, location);
    }
    lines.push(close_tag("moon_phase_overview"));
    lines.join("\n")
}

/// Append the moon's declared fields before its optional detailed/event sections.
/// Presence, text precision and tag order follow the supplied typed view.
///
/// `lines` is the existing line buffer, appended to in place. Phase uses three
/// decimals, age/timestamps exact integer text, and zodiac codes full sign names.
/// All text/attributes go through shared XML escaping; empty present strings are
/// emitted, while absent members introduce no tags.
fn append_moon(lines: &mut Vec<String>, moon: &MoonSummaryView<'_>) {
    lines.push(format!("  {}", open_tag("moon", &Attrs::new())));

    if let Some(phase) = moon.phase {
        lines.push(format!(
            "    {}",
            element("phase", Some(&fixed(phase, 3)), &Attrs::new())
        ));
    }
    if let Some(phase_name) = moon.phase_name {
        lines.push(format!(
            "    {}",
            element("phase_name", Some(phase_name), &Attrs::new())
        ));
    }
    if let Some(major_phase) = moon.major_phase {
        lines.push(format!(
            "    {}",
            element("major_phase", Some(major_phase), &Attrs::new())
        ));
    }
    if let Some(stage) = moon.stage {
        lines.push(format!(
            "    {}",
            element("stage", Some(stage), &Attrs::new())
        ));
    }
    if let Some(illumination) = moon.illumination.as_ref() {
        lines.push(format!(
            "    {}",
            element("illumination", Some(illumination), &Attrs::new())
        ));
    }
    if let Some(age_days) = moon.age_days {
        lines.push(format!(
            "    {}",
            element("age_days", Some(&age_days.to_string()), &Attrs::new())
        ));
    }
    if let Some(lunar_cycle) = moon.lunar_cycle.as_ref() {
        lines.push(format!(
            "    {}",
            element("lunar_cycle", Some(lunar_cycle), &Attrs::new())
        ));
    }
    if let Some(emoji) = moon.emoji {
        lines.push(format!(
            "    {}",
            element("emoji", Some(emoji), &Attrs::new())
        ));
    }

    if let Some(zodiac) = moon.zodiac.as_ref() {
        let mut zodiac_attrs = Attrs::new();
        zodiac_attrs
            .set("sun_sign", sign_full_name(zodiac.sun_sign))
            .set("moon_sign", sign_full_name(zodiac.moon_sign));
        lines.push(format!("    {}", self_closing("zodiac", &zodiac_attrs)));
    }

    if let Some(moonrise) = moon.moonrise.as_ref() {
        lines.push(format!(
            "    {}",
            element("moonrise", Some(moonrise), &Attrs::new())
        ));
    }
    if let Some(timestamp) = moon.moonrise_timestamp {
        lines.push(format!(
            "    {}",
            element(
                "moonrise_timestamp",
                Some(&timestamp.to_string()),
                &Attrs::new()
            )
        ));
    }
    if let Some(moonset) = moon.moonset.as_ref() {
        lines.push(format!(
            "    {}",
            element("moonset", Some(moonset), &Attrs::new())
        ));
    }
    if let Some(timestamp) = moon.moonset_timestamp {
        lines.push(format!(
            "    {}",
            element(
                "moonset_timestamp",
                Some(&timestamp.to_string()),
                &Attrs::new()
            )
        ));
    }

    if let Some(eclipse) = moon.next_lunar_eclipse.as_ref() {
        let mut eclipse_attrs = Attrs::new();
        eclipse_attrs
            .set_opt(
                "timestamp",
                eclipse.timestamp.map(|timestamp| timestamp.to_string()),
            )
            .set_opt("datestamp", eclipse.datestamp)
            .set_opt("type", eclipse.eclipse_type)
            .set_opt("visibility_regions", eclipse.visibility_regions);
        lines.push(format!(
            "    {}",
            self_closing("next_lunar_eclipse", &eclipse_attrs)
        ));
    }

    if let Some(detailed) = moon.detailed.as_ref() {
        append_moon_details(lines, detailed);
    }
    if let Some(events) = moon.events.as_ref() {
        append_moon_events(lines, events);
    }
    lines.push(format!("  {}", close_tag("moon")));
}

/// Append only present detail groups; absent groups never acquire empty tags.
/// Attribute and phase-window order remain the context format's declared order.
///
/// A present empty `detailed` record still emits its opening/closing tags.
/// Position/phase-angle/distance fields use two decimals; visible hours and
/// illumination percentage use one, visible fraction four. Phase windows retain
/// new/first/full/last-quarter order and last-before-next within each window, not
/// chronological sorting. No values are recalculated or converted between units.
fn append_moon_details(lines: &mut Vec<String>, detailed: &MoonDetailedView<'_>) {
    lines.push(format!("    {}", open_tag("detailed", &Attrs::new())));

    if let Some(position) = detailed.position.as_ref() {
        let mut position_attrs = Attrs::new();
        position_attrs
            .set_opt("altitude", position.altitude.map(|value| fixed(value, 2)))
            .set_opt("azimuth", position.azimuth.map(|value| fixed(value, 2)))
            .set_opt("distance", position.distance.map(|value| fixed(value, 2)))
            .set_opt(
                "parallactic_angle",
                position.parallactic_angle.map(|value| fixed(value, 2)),
            )
            .set_opt(
                "phase_angle",
                position.phase_angle.map(|value| fixed(value, 2)),
            );
        lines.push(format!(
            "      {}",
            self_closing("position", &position_attrs)
        ));
    }

    if let Some(visibility) = detailed.visibility.as_ref() {
        let mut visibility_attrs = Attrs::new();
        visibility_attrs
            .set_opt(
                "visible_hours",
                visibility.visible_hours.map(|value| fixed(value, 1)),
            )
            .set_opt("best_viewing_time", visibility.best_viewing_time)
            .set_opt("visibility_rating", visibility.visibility_rating)
            .set_opt("illumination", visibility.illumination);
        if let Some(conditions) = visibility.viewing_conditions.as_ref() {
            lines.push(format!(
                "      {}",
                open_tag("visibility", &visibility_attrs)
            ));
            let mut conditions_attrs = Attrs::new();
            conditions_attrs.set_opt("phase_quality", conditions.phase_quality);
            if let Some(equipment) = conditions.recommended_equipment.as_ref() {
                lines.push(format!(
                    "        {}",
                    open_tag("viewing_conditions", &conditions_attrs)
                ));
                let mut equipment_attrs = Attrs::new();
                equipment_attrs
                    .set_opt("filters", equipment.filters)
                    .set_opt("telescope", equipment.telescope)
                    .set_opt("best_magnification", equipment.best_magnification);
                lines.push(format!(
                    "          {}",
                    self_closing("recommended_equipment", &equipment_attrs)
                ));
                lines.push(format!("        {}", close_tag("viewing_conditions")));
            } else {
                lines.push(format!(
                    "        {}",
                    self_closing("viewing_conditions", &conditions_attrs)
                ));
            }
            lines.push(format!("      {}", close_tag("visibility")));
        } else {
            lines.push(format!(
                "      {}",
                self_closing("visibility", &visibility_attrs)
            ));
        }
    }

    if let Some(upcoming) = detailed.upcoming_phases.as_ref() {
        lines.push(format!(
            "      {}",
            open_tag("upcoming_phases", &Attrs::new())
        ));
        for (phase_tag, window) in [
            ("new_moon", upcoming.new_moon.as_ref()),
            ("first_quarter", upcoming.first_quarter.as_ref()),
            ("full_moon", upcoming.full_moon.as_ref()),
            ("last_quarter", upcoming.last_quarter.as_ref()),
        ] {
            if let Some(window) = window {
                lines.push(format!("        {}", open_tag(phase_tag, &Attrs::new())));
                for (moment_tag, moment) in [
                    ("last", window.last.as_ref()),
                    ("next", window.next.as_ref()),
                ] {
                    if let Some(moment) = moment {
                        let mut moment_attrs = Attrs::new();
                        moment_attrs
                            .set_opt("timestamp", moment.timestamp.map(|value| value.to_string()))
                            .set_opt("datestamp", moment.datestamp)
                            .set_opt("days_ago", moment.days_ago.map(|value| value.to_string()))
                            .set_opt(
                                "days_ahead",
                                moment.days_ahead.map(|value| value.to_string()),
                            )
                            .set_opt("name", moment.name)
                            .set_opt("description", moment.description);
                        lines.push(format!(
                            "          {}",
                            self_closing(moment_tag, &moment_attrs)
                        ));
                    }
                }
                lines.push(format!("        {}", close_tag(phase_tag)));
            }
        }
        lines.push(format!("      {}", close_tag("upcoming_phases")));
    }

    if let Some(illumination) = detailed.illumination_details.as_ref() {
        let mut illumination_attrs = Attrs::new();
        illumination_attrs
            .set_opt(
                "percentage",
                illumination.percentage.map(|value| fixed(value, 1)),
            )
            .set_opt(
                "visible_fraction",
                illumination.visible_fraction.map(|value| fixed(value, 4)),
            )
            .set_opt(
                "phase_angle",
                illumination.phase_angle.map(|value| fixed(value, 2)),
            );
        lines.push(format!(
            "      {}",
            self_closing("illumination_details", &illumination_attrs)
        ));
    }

    lines.push(format!("    {}", close_tag("detailed")));
}

/// Append event flags and a supplied viewing period without generating advice.
///
/// False flags print as `"false"`, rather than being omitted. Without a period the
/// events element self-closes. A period with no recommendations or an empty list
/// self-closes inside paired events tags; a nonempty list emits escaped
/// recommendation elements in input order, including any empty string items.
/// Duration is formatted in hours to one decimal.
fn append_moon_events(lines: &mut Vec<String>, events: &EventsView<'_>) {
    let mut events_attrs = Attrs::new();
    events_attrs
        .set_opt("moonrise_visible", events.moonrise_visible.map(python_bool))
        .set_opt("moonset_visible", events.moonset_visible.map(python_bool));
    if let Some(period) = events.optimal_viewing_period.as_ref() {
        lines.push(format!("    {}", open_tag("events", &events_attrs)));
        let mut period_attrs = Attrs::new();
        period_attrs
            .set_opt("start_time", period.start_time)
            .set_opt("end_time", period.end_time)
            .set_opt(
                "duration_hours",
                period.duration_hours.map(|value| fixed(value, 1)),
            )
            .set_opt("viewing_quality", period.viewing_quality);
        let has_recommendations = period
            .recommendations
            .as_ref()
            .is_some_and(|items| !items.is_empty());
        if has_recommendations {
            lines.push(format!(
                "      {}",
                open_tag("optimal_viewing_period", &period_attrs)
            ));
            for recommendation in period.recommendations.as_ref().expect("checked") {
                lines.push(format!(
                    "        {}",
                    element("recommendation", Some(recommendation), &Attrs::new())
                ));
            }
            lines.push(format!("      {}", close_tag("optimal_viewing_period")));
        } else {
            lines.push(format!(
                "      {}",
                self_closing("optimal_viewing_period", &period_attrs)
            ));
        }
        lines.push(format!("    {}", close_tag("events")));
    } else {
        lines.push(format!("    {}", self_closing("events", &events_attrs)));
    }
}

/// Append optional solar moments, geometry and eclipse metadata in their order.
/// Existing datetime and duration formatting remain with their original owners.
///
/// A present Sun record always retains paired tags. Sunrise, sunset and noon use
/// datetime ISO formatting, day length uses the shared `HH:MM` label, and position
/// values use two decimals in their model units. Eclipse metadata is escaped
/// attribute text; this pass does not determine visibility or search for eclipses.
fn append_sun(lines: &mut Vec<String>, sun: &SunInfoView<'_>) {
    lines.push(format!("  {}", open_tag("sun", &Attrs::new())));

    if let Some(sunrise) = sun.sunrise {
        lines.push(format!(
            "    {}",
            element("sunrise", Some(&sunrise.isoformat()), &Attrs::new())
        ));
    }
    if let Some(sunset) = sun.sunset {
        lines.push(format!(
            "    {}",
            element("sunset", Some(&sunset.isoformat()), &Attrs::new())
        ));
    }
    if let Some(solar_noon) = sun.solar_noon {
        lines.push(format!(
            "    {}",
            element("solar_noon", Some(&solar_noon.isoformat()), &Attrs::new())
        ));
    }
    if let Some(day_length) = sun.day_length {
        lines.push(format!(
            "    {}",
            element(
                "day_length",
                Some(crate::foundation::calendar_utilities::native_duration_hhmm(
                    day_length
                )),
                &Attrs::new()
            )
        ));
    }

    if let Some(position) = sun.position.as_ref() {
        let mut position_attrs = Attrs::new();
        position_attrs
            .set_opt("altitude", position.altitude.map(|value| fixed(value, 2)))
            .set_opt("azimuth", position.azimuth.map(|value| fixed(value, 2)))
            .set_opt("distance", position.distance.map(|value| fixed(value, 2)));
        lines.push(format!("    {}", self_closing("position", &position_attrs)));
    }

    if let Some(eclipse) = sun.next_solar_eclipse.as_ref() {
        let mut eclipse_attrs = Attrs::new();
        eclipse_attrs
            .set_opt(
                "timestamp",
                eclipse.timestamp.map(|timestamp| timestamp.to_string()),
            )
            .set_opt("datestamp", eclipse.datestamp)
            .set_opt("type", eclipse.eclipse_type)
            .set_opt("visibility_regions", eclipse.visibility_regions);
        lines.push(format!(
            "    {}",
            self_closing("next_solar_eclipse", &eclipse_attrs)
        ));
    }

    lines.push(format!("  {}", close_tag("sun")));
}

/// Append one self-closing location element with only supplied attributes.
/// Latitude/longitude labels remain text; integer precision is not used to round
/// them. `using_default_location = false` remains an explicit lowercase attribute,
/// and an empty present note is not omitted. No location service is consulted.
fn append_location(lines: &mut Vec<String>, location: &LocationView<'_>) {
    let mut location_attrs = Attrs::new();
    location_attrs
        .set_opt("latitude", location.latitude)
        .set_opt("longitude", location.longitude)
        .set_opt(
            "precision",
            location.precision.map(|value| value.to_string()),
        )
        .set_opt(
            "using_default_location",
            location.using_default_location.map(python_bool),
        )
        .set_opt("note", location.note);
    lines.push(format!("  {}", self_closing("location", &location_attrs)));
}
