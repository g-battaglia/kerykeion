//! Typed cartography admission, shared latitude grid and geometric angular lines.
use super::{
    ACG_PLANETS, AcgLine, AcgLinePoint, AcgLineType, AcgOptions, EquatorialRequest,
    EquatorialService, KerykeionError, MAX_PROJECTED_POINTS, Perspective, Result, Subject,
    TimeAngleService, acg_point, python_float, round_half_even, subject_has_planet, wrap_180,
};
use crate::backend::EquatorialPosition;
use crate::configuration::settings::{BodyId, standard_body_id};

/// One numeric argument, converted at entry with its public diagnostic spelling.
#[derive(Clone, Debug)]
pub struct AcgNumber {
    /// Declared real-number domain, excluding booleans.
    pub real: bool,
    /// Converted scalar, or None when conversion was not possible.
    pub value: Option<f64>,
    /// Original argument representation used only in refusal messages.
    pub representation: String,
}
impl AcgNumber {
    /// Native real input, with the same float spelling as public errors.
    pub fn number(value: f64) -> Self {
        Self {
            real: true,
            value: Some(value),
            representation: python_float(value),
        }
    }
    /// Return a finite real scalar, excluding booleans and failed conversions.
    fn finite(&self) -> Option<f64> {
        self.value.filter(|v| self.real && v.is_finite())
    }
}
/// Latitude shape and values before public validation.
#[derive(Clone, Debug)]
pub struct AcgLatitudes {
    /// Actual list/tuple members, or None for another input shape.
    pub values: Option<Vec<AcgNumber>>,
    /// Original collection representation for diagnostics.
    pub representation: String,
}
/// Requested planet entry without retaining a host object.
#[derive(Clone, Debug)]
pub struct AcgPlanet {
    /// String input, or None for a non-string entry.
    pub name: Option<String>,
    /// Original scalar representation used only in an invalid-name message.
    pub representation: String,
}
/// Optional planet selection with the declared sequence shape retained.
#[derive(Clone, Debug)]
pub enum AcgPlanets {
    /// Use the public factory's current list.
    Default,
    /// A bare string or another unsupported container.
    WrongShape,
    /// Explicit ordered entries; valid duplicates are removed once.
    Values(Vec<AcgPlanet>),
}
/// Public factory settings captured once per call.
#[derive(Clone, Debug)]
pub struct AcgSettings {
    /// Default order and valid-values diagnostic list.
    pub planets: Vec<String>,
    /// Maximum projected grid size; never an approximation of its requested resolution.
    pub max_projected_points: i64,
}
/// Select all ten supported bodies with the standard grid limit.
impl Default for AcgSettings {
    /// Use the canonical planet order and projected point cap.
    fn default() -> Self {
        Self {
            planets: ACG_PLANETS.iter().map(|n| (*n).into()).collect(),
            max_projected_points: MAX_PROJECTED_POINTS as i64,
        }
    }
}
/// Validated options before the public subject fields are converted.
#[derive(Clone, Debug)]
pub struct AcgPreparedOptions {
    /// Positive latitude increment in degrees.
    step: f64,
    /// Inclusive south and north latitude limits in degrees.
    latitudes: (f64, f64),
    /// Supported names without duplicates, in request order.
    requested: Vec<String>,
    /// Maximum estimated point count before opening a session.
    cap: i64,
}
impl AcgPreparedOptions {
    /// Unique supported public point fields needed from the subject, in order.
    pub fn requested(&self) -> &[String] {
        &self.requested
    }
}
/// Complete typed input to the single geometric implementation.
#[derive(Clone, Debug)]
pub struct AcgPrepared {
    /// Finite UT Julian day shared by all selected bodies.
    jd: f64,
    /// Validated grid and selection policy.
    options: AcgPreparedOptions,
    /// Active planet names paired with their standard ephemeris identifiers.
    selected: Vec<(String, BodyId)>,
}

impl AcgPrepared {
    /// An empty active-point selection never acquires a backend or session.
    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    /// UT Julian day for the sidereal clock and every equatorial read.
    pub fn julian_day(&self) -> f64 {
        self.jd
    }

    /// Active planet names and identifiers in the order required by [`Self::project`].
    pub fn targets(&self) -> impl ExactSizeIterator<Item = (&str, BodyId)> {
        self.selected
            .iter()
            .map(|(name, body)| (name.as_str(), *body))
    }

    /// Project apparent equatorial coordinates in degrees onto the shared latitude grid.
    ///
    /// Supply Greenwich sidereal time in hours and one position per [`Self::targets`]
    /// entry. Positions may come from a completed session or a live provider; each
    /// body is projected before the next item is consumed.
    ///
    /// # Errors
    ///
    /// Rejects a mismatched position count, an oversized grid or an infinite
    /// declination. Propagates the first position error in selection order.
    pub fn project(
        &self,
        sidereal_hours: f64,
        positions: impl ExactSizeIterator<Item = Result<EquatorialPosition>>,
    ) -> Result<Vec<AcgLine>> {
        if positions.len() != self.selected.len() {
            return Err(invalid(format!(
                "Expected {} equatorial positions, got {}.",
                self.selected.len(),
                positions.len()
            )));
        }
        if self.is_empty() {
            return Ok(Vec::new());
        }
        let gst = sidereal_hours * 15.0;
        let latitudes = latitude_grid(&self.options)?;
        let mut result = Vec::with_capacity(self.selected.len() * 4);
        for ((name, _), position) in self.selected.iter().zip(positions) {
            append_lines(&mut result, name, position?, gst, &latitudes)?;
        }
        Ok(result)
    }
}
/// Typed position and clock services for the cartography geometry.
pub trait AcgEphemeris {
    /// Apparent Greenwich sidereal time, in hours, at the given UT Julian day.
    ///
    /// # Errors
    /// Returns the provider's clock failure for this instant.
    fn sidereal_time(&self, jd: f64) -> Result<f64>;
    /// Apparent geocentric equatorial coordinates, in degrees, at the same UT day.
    ///
    /// # Errors
    /// Returns the provider's position failure for the requested body.
    fn equatorial(&self, jd: f64, name: &str, body: BodyId) -> Result<EquatorialPosition>;
}
/// Keep configuration refusals distinct from provider errors.
fn invalid(message: impl Into<String>) -> KerykeionError {
    KerykeionError::InvalidConfiguration(message.into())
}
/// Check the fixed set of planets with angular lines.
fn supported(name: &str) -> bool {
    ACG_PLANETS.contains(&name)
}
/// Group thousands in the public point-limit diagnostic.
fn grouped(value: i64) -> String {
    let text = value.to_string();
    let (sign, digits) = text
        .strip_prefix('-')
        .map_or(("", text.as_str()), |v| ("-", v));
    let mut output = String::from(sign);
    for (index, ch) in digits.chars().enumerate() {
        if index != 0 && (digits.len() - index).is_multiple_of(3) {
            output.push(',');
        }
        output.push(ch);
    }
    output
}
/// Validate public options in the original planet, step and latitude order.
/// Host shapes are converted once; no numeric-subclass protocol enters Core.
///
/// # Errors
/// Rejects unsupported planet selections, nonpositive or nonfinite steps and
/// unordered or nonfinite latitude bounds outside `[-90, 90]` degrees.
pub fn prepare_options(
    step: &AcgNumber,
    latitudes: &AcgLatitudes,
    planets: &AcgPlanets,
    settings: &AcgSettings,
) -> Result<AcgPreparedOptions> {
    let requested = match planets {
        AcgPlanets::Default => settings.planets.clone(),
        AcgPlanets::WrongShape => {
            return Err(invalid(
                "planets must be a sequence of supported planet names, not a string.",
            ));
        }
        AcgPlanets::Values(values) => {
            let invalid_names = values
                .iter()
                .filter(|p| p.name.as_deref().is_none_or(|n| !supported(n)))
                .collect::<Vec<_>>();
            if !invalid_names.is_empty() {
                return Err(invalid(format!(
                    "Unknown astro-cartography planets: [{}]. Valid values: {}.",
                    invalid_names
                        .iter()
                        .map(|p| p.representation.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    settings.planets.join(", ")
                )));
            }
            values.iter().filter_map(|p| p.name.clone()).collect()
        }
    };
    let step_value = step.finite().filter(|v| *v > 0.0).ok_or_else(|| {
        invalid(format!(
            "step must be a finite positive number of degrees, got {}.",
            step.representation
        ))
    })?;
    let Some(values) = latitudes.values.as_deref().filter(|v| v.len() == 2) else {
        return Err(invalid(format!(
            "lat_range must contain exactly two numeric latitudes, got {}.",
            latitudes.representation
        )));
    };
    if values.iter().any(|v| !v.real) {
        return Err(invalid(format!(
            "lat_range must contain two finite numeric latitudes, got {}.",
            latitudes.representation
        )));
    }
    let (Some(min), Some(max)) = (values[0].finite(), values[1].finite()) else {
        return Err(invalid(format!(
            "lat_range bounds must be finite, got {}.",
            latitudes.representation
        )));
    };
    if min < -90.0 || max > 90.0 {
        return Err(invalid(format!(
            "lat_range must stay within -90..90 degrees, got {}.",
            latitudes.representation
        )));
    }
    if min > max {
        return Err(invalid(format!(
            "lat_range must be (min, max) with min <= max, got {}.",
            latitudes.representation
        )));
    }
    let mut names = Vec::new();
    for name in requested {
        if supported(&name) && !names.contains(&name) {
            names.push(name);
        }
    }
    Ok(AcgPreparedOptions {
        step: step_value,
        latitudes: (min, max),
        requested: names,
        cap: settings.max_projected_points,
    })
}
/// Validate the single birth instant and active-point grid before backend acquisition.
/// `None` is the midpoint-composite refusal; a non-real/nonfinite scalar is
/// the separate invalid-instant refusal. Only point presence is consumed.
///
/// # Errors
/// Rejects a missing or invalid UT Julian day, a missing standard body identifier
/// or a grid above the configured projected point limit.
pub fn prepare_subject(
    options: AcgPreparedOptions,
    jd: Option<&AcgNumber>,
    present: &[String],
) -> Result<AcgPrepared> {
    let Some(jd) = jd else {
        return Err(invalid(
            "Subject is missing Julian Day - astro-cartography needs a single birth instant and cannot be computed for a midpoint composite subject.",
        ));
    };
    let jd = jd.finite().ok_or_else(|| {
        invalid("Subject Julian Day must be finite to compute astro-cartography lines.")
    })?;
    let mut selected = Vec::new();
    for name in &options.requested {
        if present.contains(name) {
            let body = standard_body_id(acg_point(name))
                .ok_or_else(|| invalid(format!("No standard body identifier for {name}.")))?;
            selected.push((name.clone(), body));
        }
    }
    if !selected.is_empty() {
        let projected = (((options.latitudes.1 - options.latitudes.0) / options.step) + 2.0)
            * selected.len() as f64
            * 4.0;
        if !projected.is_finite() || projected > options.cap as f64 {
            return Err(invalid(format!(
                "Requested ACG grid exceeds the {}-point safety limit. Increase step, narrow lat_range, or request fewer planets.",
                grouped(options.cap)
            )));
        }
    }
    Ok(AcgPrepared {
        jd,
        options,
        selected,
    })
}
/// Calculate MC/IC meridians and exact geometric horizon lines from typed inputs.
/// Coordinates keep the original indexed grid, rounding, order and polar exclusions.
/// No refraction, sidereal zodiac rotation, approximation or alternate solver is used.
///
/// # Errors
/// Propagates clock, position and projection failures. A failed line calculation
/// stops the live provider before the next body is read.
pub fn compute_prepared<E: AcgEphemeris + ?Sized>(
    provider: &E,
    request: &AcgPrepared,
) -> Result<Vec<AcgLine>> {
    if request.is_empty() {
        return Ok(Vec::new());
    }
    let hours = provider.sidereal_time(request.jd)?;
    let positions = request
        .targets()
        .map(|(name, body)| provider.equatorial(request.jd, name, body));
    request.project(hours, positions)
}

/// Pair each sampled latitude in degrees with its negative tangent for horizon scans.
fn latitude_grid(options: &AcgPreparedOptions) -> Result<Vec<(f64, f64)>> {
    let (min, max) = options.latitudes;
    let step = options.step;
    let count = round_half_even((max - min) / step, 0);
    if !count.is_finite() || count < 0.0 || count > usize::MAX as f64 {
        return Err(invalid("ACG grid exceeds native capacity"));
    }
    let mut latitudes = Vec::with_capacity(count as usize + 1);
    for index in 0..=count as usize {
        let value = min + index as f64 * step;
        if value <= max + 1e-9 {
            let latitude = round_half_even(value, 4);
            latitudes.push((latitude, -latitude.to_radians().tan()));
        }
    }
    Ok(latitudes)
}

/// Append a body's meridians and any rising and setting lines, with GST in degrees.
fn append_lines(
    result: &mut Vec<AcgLine>,
    name: &str,
    position: EquatorialPosition,
    gst: f64,
    latitudes: &[(f64, f64)],
) -> Result<()> {
    let ra = position.right_ascension;
    let dec = position.declination.to_radians();
    let mc = wrap_180(ra - gst);
    let ic = wrap_180(mc + 180.0);
    let meridian = |longitude| {
        let longitude = round_half_even(longitude, 4);
        latitudes
            .iter()
            .map(|&(latitude, _)| AcgLinePoint {
                longitude,
                latitude,
            })
            .collect()
    };
    let mc = AcgLine {
        planet: name.to_owned(),
        line_type: AcgLineType::Mc,
        points: meridian(mc),
    };
    let ic = AcgLine {
        planet: name.to_owned(),
        line_type: AcgLineType::Ic,
        points: meridian(ic),
    };
    let mut asc = Vec::new();
    let mut dsc = Vec::new();
    if dec.is_infinite() && !latitudes.is_empty() {
        return Err(KerykeionError::value_error("math domain error"));
    }
    let tan_declination = dec.tan();
    for &(latitude, negative_tan_latitude) in latitudes {
        let cos = negative_tan_latitude * tan_declination;
        if cos.abs() <= 1.0 {
            let hour = cos.acos().to_degrees();
            asc.push(AcgLinePoint {
                longitude: round_half_even(wrap_180(ra - hour - gst), 4),
                latitude,
            });
            dsc.push(AcgLinePoint {
                longitude: round_half_even(wrap_180(ra + hour - gst), 4),
                latitude,
            });
        }
    }
    result.extend([mc, ic]);
    if !asc.is_empty() {
        result.push(AcgLine {
            planet: name.to_owned(),
            line_type: AcgLineType::Asc,
            points: asc,
        });
    }
    if !dsc.is_empty() {
        result.push(AcgLine {
            planet: name.to_owned(),
            line_type: AcgLineType::Dsc,
            points: dsc,
        });
    }
    Ok(())
}

/// Borrow a typed backend without changing its selected engine.
struct Native<'a, B: ?Sized>(&'a B);

/// Use the backend's apparent geocentric frame for all angular lines.
impl<B: EquatorialService + TimeAngleService + ?Sized> AcgEphemeris for Native<'_, B> {
    /// Read Greenwich sidereal time in hours.
    fn sidereal_time(&self, jd: f64) -> Result<f64> {
        self.0.apparent_sidereal_time_hours(jd, 0.0, None, None)
    }
    /// Read the selected planet's equatorial coordinates in degrees.
    fn equatorial(&self, jd: f64, name: &str, body: BodyId) -> Result<EquatorialPosition> {
        self.0.equatorial(&EquatorialRequest {
            julian_day: jd,
            body,
            point: acg_point(name),
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        })
    }
}
/// Admit a typed subject and stream the active planets through the common projection.
pub(super) fn compute<B: EquatorialService + TimeAngleService + ?Sized>(
    backend: &B,
    subject: &Subject,
    options: &AcgOptions,
) -> Result<Vec<AcgLine>> {
    let selection = options
        .planets
        .as_ref()
        .map_or(AcgPlanets::Default, |names| {
            AcgPlanets::Values(
                names
                    .iter()
                    .map(|n| AcgPlanet {
                        name: Some(n.clone()),
                        representation: crate::foundation::utilities::python_repr_str(n),
                    })
                    .collect(),
            )
        });
    let latitudes = AcgLatitudes {
        values: Some(vec![
            AcgNumber::number(options.lat_range.0),
            AcgNumber::number(options.lat_range.1),
        ]),
        representation: format!(
            "({}, {})",
            python_float(options.lat_range.0),
            python_float(options.lat_range.1)
        ),
    };
    let prepared = prepare_options(
        &AcgNumber::number(options.step),
        &latitudes,
        &selection,
        &AcgSettings::default(),
    )?;
    let present = prepared
        .requested()
        .iter()
        .filter(|name| subject_has_planet(subject, name))
        .cloned()
        .collect::<Vec<_>>();
    let prepared = prepare_subject(
        prepared,
        Some(&AcgNumber::number(subject.julian_day)),
        &present,
    )?;
    compute_prepared(&Native(backend), &prepared)
}
