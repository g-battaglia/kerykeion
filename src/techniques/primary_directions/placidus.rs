//! Direct Placidus geometry, ordered speculum acquisition and directions.
use super::{
    AstrologicalPoint, EquatorialService, HorizonBoundary, KerykeionError, NAIBOD_RATE,
    ON_MERIDIAN_TOLERANCE, Perspective, PrimaryDirection, PrimaryDirectionDiagnostic,
    PrimaryDirectionOptions, PrimaryDirectionReport, PrimaryDirectionSettings, Result,
    SpeculumEntry, Subject, TimeAngleService, planetocentric_center_id,
};
use crate::backend::EquatorialRequest;
use crate::foundation::models::SubjectRef;
use crate::foundation::numbers::round_half_even;

/// Borrowed sink accepting a diagnostic with its own request-local label lifetime.
type DiagnosticSink<'a> =
    Option<&'a dyn for<'event> Fn(PrimaryDirectionDiagnostic<'event>) -> Result<()>>;

#[derive(Clone, Copy)]
struct SpeculumRules<'a> {
    tables: &'a PrimaryDirectionSettings,
    horizon: HorizonBoundary,
}

impl HorizonBoundary {
    fn is_above(self, meridian_distance: f64, diurnal_semi_arc: f64) -> bool {
        match self {
            Self::Strict => meridian_distance <= diurnal_semi_arc,
            Self::IncludeContact => {
                diurnal_semi_arc > 0.0
                    && (meridian_distance <= diurnal_semi_arc
                        || (diurnal_semi_arc < 180.0
                            && (meridian_distance - diurnal_semi_arc).abs() <= 1e-10))
            }
        }
    }
}

/// Prepared frame/rate values and borrowed services for one direction calculation.
struct DirectionRun<'a> {
    /// Zodiac rotation and obliquity, in decimal degrees.
    ayanamsa: f64,
    obliquity: f64,
    /// Maximum symbolic age in years and angular rate in degrees per year.
    maximum: f64,
    rate: f64,
    /// Validated rate label retained for the public result.
    key: &'a str,
    /// Captured point/aspect tables and the original fallible diagnostic sink.
    settings: &'a PrimaryDirectionSettings,
    diagnostic: DiagnosticSink<'a>,
}

fn invalid(message: impl Into<String>) -> KerykeionError {
    KerykeionError::InvalidConfiguration(message.into())
}
fn modulo(value: f64) -> f64 {
    let value = value.rem_euclid(360.0);
    if value == 0.0 { 0.0 } else { value }
}
fn finite_trig(values: &[f64]) -> Result<()> {
    if values.iter().any(|value| value.is_infinite()) {
        Err(invalid("math domain error"))
    } else {
        Ok(())
    }
}
fn clamp(value: f64) -> f64 {
    // The original max(-1, min(1, value)) chooses its first operand on NaN.
    if value < 1.0 {
        if value > -1.0 { value } else { -1.0 }
    } else {
        1.0
    }
}
pub(super) fn difference(dec: f64, pole: f64) -> f64 {
    if finite_trig(&[dec, pole]).is_err() {
        return 0.0;
    }
    clamp(dec.to_radians().tan() * pole.to_radians().tan())
        .asin()
        .to_degrees()
}
pub(super) fn oblique(ra: f64, dec: f64, pole: f64, descending: bool) -> f64 {
    let ad = difference(dec, pole);
    modulo(if descending { ra + ad } else { ra - ad })
}
pub(super) fn equatorial(longitude: f64, obliquity: f64, latitude: f64) -> Result<(f64, f64)> {
    finite_trig(&[modulo(longitude), obliquity, latitude])?;
    let lon = modulo(longitude).to_radians();
    let lat = latitude.to_radians();
    let eps = obliquity.to_radians();
    let x = lat.cos() * lon.cos();
    let y = lat.cos() * lon.sin() * eps.cos() - lat.sin() * eps.sin();
    let z = lat.cos() * lon.sin() * eps.sin() + lat.sin() * eps.cos();
    Ok((
        modulo(y.atan2(x).to_degrees()),
        z.atan2(x.hypot(y)).to_degrees(),
    ))
}
pub(super) fn pole(md: f64, semi_arc: f64, dec: f64, latitude: f64) -> Result<f64> {
    if md.abs() < ON_MERIDIAN_TOLERANCE || semi_arc <= ON_MERIDIAN_TOLERANCE {
        return Ok(0.0);
    }
    let ratio = (md.abs() / semi_arc).min(1.0);
    finite_trig(&[dec, latitude])?;
    let dec = dec.to_radians();
    let lat = latitude.to_radians();
    let ad_phi = clamp(dec.tan() * lat.tan()).asin();
    let ad_p = ratio * ad_phi;
    let tan_dec = dec.tan();
    Ok(if tan_dec.abs() < 1e-12 {
        (ratio * lat.tan()).atan().to_degrees()
    } else {
        (ad_p.sin() / tan_dec).atan().to_degrees()
    })
}
pub(super) fn entry(
    name: &str,
    longitude: f64,
    ra: f64,
    dec: f64,
    ramc: f64,
    latitude: f64,
    horizon: HorizonBoundary,
) -> Result<SpeculumEntry> {
    let mut md = ra - ramc;
    if md > 180.0 {
        md -= 360.0;
    } else if md < -180.0 {
        md += 360.0;
    }
    finite_trig(&[dec, latitude])?;
    let ad = clamp(dec.to_radians().tan() * latitude.to_radians().tan())
        .asin()
        .to_degrees();
    let dsa = 90.0 + ad;
    let nsa = 90.0 - ad;
    let above = horizon.is_above(md.abs(), dsa);
    let (semi_arc, md_pole) = if above {
        (dsa, md.abs())
    } else {
        (nsa, 180.0 - md.abs())
    };
    let pole = pole(md_pole, semi_arc, dec, latitude).unwrap_or(0.0);
    let oa = oblique(ra, dec, pole, md < 0.0);
    Ok(SpeculumEntry {
        name: name.into(),
        ecliptic_longitude: round_half_even(longitude, 4),
        right_ascension: round_half_even(ra, 4),
        declination: round_half_even(dec, 4),
        meridian_distance: round_half_even(md, 4),
        semi_arc: round_half_even(semi_arc, 4),
        is_above_horizon: above,
        pole: round_half_even(pole, 4),
        oblique_ascension: round_half_even(oa, 4),
    })
}
pub(super) fn validate_key(value: &str) -> Result<()> {
    if matches!(value, "ptolemy" | "naibod") {
        Ok(())
    } else {
        Err(invalid(format!(
            "Unknown rate_key {}: expected 'ptolemy' or 'naibod'.",
            crate::foundation::utilities::python_repr_str(value)
        )))
    }
}
pub(super) fn validate_maximum(value: f64) -> Result<f64> {
    if value.is_finite() && value >= 0.0 {
        Ok(value)
    } else {
        Err(invalid("max_years must be a finite non-negative number."))
    }
}
pub(super) fn resolve_aspects(values: Option<&[String]>) -> Result<Vec<String>> {
    PrimaryDirectionSettings::default().resolve_aspects(values)
}
/// Check the UT Julian Day and observer coordinates for primary directions.
///
/// Returns the original day, latitude north and longitude east in that order.
/// No backend is opened and no angle is normalized.
///
/// # Errors
/// Missing inputs take precedence over non-finite values. Latitude must be in
/// `[-90, 90]` degrees and longitude in `[-180, 180]` degrees, inclusive.
pub fn checked_geometry(
    julian_day: Option<f64>,
    latitude: Option<f64>,
    longitude: Option<f64>,
) -> Result<(f64, f64, f64)> {
    let jd = julian_day.ok_or_else(|| {
        invalid("Subject is missing Julian Day — cannot compute primary directions.")
    })?;
    let (lat, lng) = latitude.zip(longitude).ok_or_else(|| {
        invalid("Subject is missing longitude/latitude — cannot compute primary directions.")
    })?;
    if !jd.is_finite() {
        return Err(KerykeionError::InvalidDateTime(
            "Subject Julian Day must be finite to compute primary directions.".into(),
        ));
    }
    for (value, bound, name) in [(lat, 90.0, "latitude"), (lng, 180.0, "longitude")] {
        if !value.is_finite() || !(-bound..=bound).contains(&value) {
            return Err(KerykeionError::InvalidCoordinates(format!(
                "Subject {name} must be finite and between -{bound:.0} and {bound:.0} degrees."
            )));
        }
    }
    Ok((jd, lat, lng))
}
fn acquire<B: EquatorialService + TimeAngleService + ?Sized>(
    backend: &B,
    subject: SubjectRef<'_>,
    rules: SpeculumRules<'_>,
) -> Result<(f64, Vec<SpeculumEntry>)> {
    let (jd, lat, lng) = checked_geometry(subject.julian_day(), subject.lat(), subject.lng())?;
    let obliquity = backend.true_obliquity(jd)?;
    let sidereal_hours = backend.apparent_sidereal_time_hours(jd, 0.0, None, None)?;
    let ramc = modulo(sidereal_hours * 15.0 + lng);
    let ayanamsa = subject.ayanamsa_value().unwrap_or(0.0);
    let center = planetocentric_center_id(subject.perspective_type());
    let mut rows = Vec::with_capacity(rules.tables.direction_points.len());
    for name in &rules.tables.direction_points {
        let Ok(point_name) = AstrologicalPoint::parse(name) else {
            continue;
        };
        let Some(point) = subject.point(point_name) else {
            continue;
        };
        let longitude = point.abs_pos;
        let mut ra = None;
        let mut dec = point.declination;
        if let Some(body) = rules.tables.planets.get(name) {
            if center == Some(*body) {
                continue;
            }
            if let Ok(position) = backend.equatorial(&EquatorialRequest {
                julian_day: jd,
                body: *body,
                point: point_name,
                perspective: subject.perspective_type(),
                observer: (subject.perspective_type() == Perspective::Topocentric).then_some((
                    lng,
                    lat,
                    match subject {
                        SubjectRef::Dated(v) => v.altitude.unwrap_or(0.0),
                        SubjectRef::Base(v) => v.altitude.unwrap_or(0.0),
                    },
                )),
                planetocentric_center: center,
            }) {
                ra = Some(position.right_ascension);
                dec = Some(position.declination);
            }
        }
        if ra.is_none() || dec.is_none() {
            let (fallback_ra, fallback_dec) = equatorial(
                modulo(longitude + ayanamsa),
                obliquity,
                point.ecliptic_latitude.unwrap_or(0.0),
            )?;
            ra = ra.or(Some(fallback_ra));
            dec = dec.or(Some(fallback_dec));
        }
        if let Some((ra, dec)) = ra.zip(dec) {
            rows.push(entry(name, longitude, ra, dec, ramc, lat, rules.horizon)?);
        }
    }
    Ok((obliquity, rows))
}
pub(super) fn speculum<B: EquatorialService + TimeAngleService + ?Sized>(
    backend: &B,
    subject: &Subject,
) -> Result<Vec<SpeculumEntry>> {
    speculum_with_settings(
        backend,
        subject.into(),
        &PrimaryDirectionSettings::default(),
    )
}
pub(super) fn speculum_with_settings<B: EquatorialService + TimeAngleService + ?Sized>(
    backend: &B,
    subject: SubjectRef<'_>,
    settings: &PrimaryDirectionSettings,
) -> Result<Vec<SpeculumEntry>> {
    acquire(
        backend,
        subject,
        SpeculumRules {
            tables: settings,
            horizon: HorizonBoundary::IncludeContact,
        },
    )
    .map(|(_, rows)| rows)
}
pub(super) fn compute<B: EquatorialService + TimeAngleService + ?Sized>(
    backend: &B,
    subject: &Subject,
    options: &PrimaryDirectionOptions,
) -> Result<Vec<PrimaryDirection>> {
    compute_with_settings(
        backend,
        subject.into(),
        options.max_years,
        options.rate_key.as_str(),
        options.aspects.as_deref(),
        &PrimaryDirectionSettings::default(),
        None,
    )
}
pub(super) fn compute_with_settings<B: EquatorialService + TimeAngleService + ?Sized>(
    backend: &B,
    subject: SubjectRef<'_>,
    maximum: f64,
    key: &str,
    selected: Option<&[String]>,
    settings: &PrimaryDirectionSettings,
    diagnostic: DiagnosticSink<'_>,
) -> Result<Vec<PrimaryDirection>> {
    compute_with_rules(
        backend,
        subject,
        maximum,
        key,
        selected,
        SpeculumRules {
            tables: settings,
            horizon: HorizonBoundary::IncludeContact,
        },
        diagnostic,
    )
}

pub(super) fn compute_report<B: EquatorialService + TimeAngleService + ?Sized>(
    backend: &B,
    subject: &Subject,
    options: &PrimaryDirectionOptions,
    horizon: HorizonBoundary,
) -> Result<PrimaryDirectionReport> {
    let tables = PrimaryDirectionSettings::default();
    let rules = SpeculumRules {
        tables: &tables,
        horizon,
    };
    let directions = compute_with_rules(
        backend,
        subject.into(),
        options.max_years,
        options.rate_key.as_str(),
        options.aspects.as_deref(),
        rules,
        None,
    )?;
    let (_, speculum) = acquire(backend, subject.into(), rules)?;
    Ok(PrimaryDirectionReport {
        directions,
        speculum,
    })
}

fn compute_with_rules<B: EquatorialService + TimeAngleService + ?Sized>(
    backend: &B,
    subject: SubjectRef<'_>,
    maximum: f64,
    key: &str,
    selected: Option<&[String]>,
    rules: SpeculumRules<'_>,
    diagnostic: DiagnosticSink<'_>,
) -> Result<Vec<PrimaryDirection>> {
    validate_key(key)?;
    let maximum = validate_maximum(maximum)?;
    let aspects = rules.tables.resolve_aspects(selected)?;
    let (obliquity, rows) = acquire(backend, subject, rules)?;
    directions_with_settings(
        &rows,
        &aspects,
        DirectionRun {
            ayanamsa: subject.ayanamsa_value().unwrap_or(0.0),
            obliquity,
            maximum,
            rate: if key == "ptolemy" { 1.0 } else { NAIBOD_RATE },
            key,
            settings: rules.tables,
            diagnostic,
        },
    )
}
pub(super) fn directions(
    rows: &[SpeculumEntry],
    ayanamsa: f64,
    obliquity: f64,
    aspects: &[String],
    maximum: f64,
    rate: f64,
) -> Result<Vec<PrimaryDirection>> {
    directions_with_settings(
        rows,
        aspects,
        DirectionRun {
            ayanamsa,
            obliquity,
            maximum,
            rate,
            key: if rate == NAIBOD_RATE {
                "naibod"
            } else {
                "ptolemy"
            },
            settings: &PrimaryDirectionSettings::default(),
            diagnostic: None,
        },
    )
}
fn directions_with_settings(
    rows: &[SpeculumEntry],
    aspects: &[String],
    run: DirectionRun<'_>,
) -> Result<Vec<PrimaryDirection>> {
    let DirectionRun {
        ayanamsa,
        obliquity,
        maximum,
        rate,
        key,
        settings,
        diagnostic,
    } = run;
    let mut unique: Vec<&SpeculumEntry> = Vec::with_capacity(rows.len());
    for row in rows {
        if let Some(previous) = unique.iter_mut().find(|previous| previous.name == row.name) {
            *previous = row;
        } else {
            unique.push(row);
        }
    }
    let mut result = Vec::new();
    for sig in &unique {
        let eastern = sig.meridian_distance >= 0.0;
        for prom in &unique {
            if sig.name == prom.name {
                continue;
            }
            let tropical = modulo(prom.ecliptic_longitude + ayanamsa);
            for aspect in aspects {
                let Some((_, angle)) = settings
                    .aspect_angles
                    .iter()
                    .find(|(name, _)| name == aspect)
                else {
                    continue;
                };
                let offsets = if *angle == 0.0 || *angle == 180.0 {
                    vec![*angle]
                } else {
                    vec![*angle, -*angle]
                };
                for offset in offsets {
                    let longitude = modulo(tropical + offset);
                    let (ra, dec) = match equatorial(longitude, obliquity, 0.0) {
                        Ok(pair) => pair,
                        Err(error) => {
                            if let Some(diagnostic) = diagnostic {
                                diagnostic(PrimaryDirectionDiagnostic {
                                    longitude,
                                    significator: &sig.name,
                                    error: &error,
                                })?;
                            }
                            continue;
                        }
                    };
                    let oa = oblique(ra, dec, sig.pole, !eastern);
                    let direct = modulo(oa - sig.oblique_ascension);
                    let converse = modulo(360.0 - direct);
                    if rate == 0.0 {
                        return Err(invalid("float division by zero"));
                    }
                    for (arc, is_converse) in [(direct, false), (converse, true)] {
                        let years = arc / rate;
                        if 0.1 < years && years <= maximum {
                            result.push(PrimaryDirection {
                                promissor: prom.name.clone(),
                                significator: sig.name.clone(),
                                aspect: aspect.clone(),
                                arc: round_half_even(arc, 4),
                                direction_years: round_half_even(years, 2),
                                rate_key: key.into(),
                                is_converse,
                            });
                        }
                    }
                }
            }
        }
    }
    result.sort_by(|a, b| a.direction_years.total_cmp(&b.direction_years));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::HorizonBoundary::{IncludeContact, Strict};

    #[test]
    fn horizon_contact_uses_the_explicit_rule_and_non_degenerate_arc() {
        let arc = 86.2218;
        assert!(Strict.is_above(arc, arc));
        assert!(!Strict.is_above(arc + 5e-11, arc));
        assert!(IncludeContact.is_above(arc + 5e-11, arc));
        assert!(!IncludeContact.is_above(arc + 2e-10, arc));
        assert!(!IncludeContact.is_above(0.0, 0.0));
        assert!(IncludeContact.is_above(180.0, 180.0));
        assert!(!IncludeContact.is_above(180.0 + 5e-11, 180.0));
    }
}
