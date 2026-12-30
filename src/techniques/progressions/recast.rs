//! Typed progression preparation, recast and cross-aspect assembly.
use super::target_dates::{
    NativeCalendar, ProgressionCalendar, components_with_calendar, invalid, label_with_calendar,
    target_with_calendar,
};
use super::{
    AspectSetting, AstrologicalPoint, DAYS_PER_TROPICAL_YEAR, DEFAULT_PREDICTIVE_POINTS,
    EphemerisBackend, HashMap, PTOLEMAIC_ASPECTS, ProgressedPoint, ProgressedToNatalAspect,
    ProgressionOptions, Result, SecondaryProgressionsResult, Subject, create_subject,
    has_aspect_keyed_adjustments, progressed_jd, resolve_pair_orb_adjustment,
    resolve_pair_orb_adjustments_for_aspects, target_to_jd, validate_point_orb_adjustments,
};
use crate::foundation::systems::SiderealMode;
use crate::subjects::subject::{BirthData, IsoUtcData, create_subject_from_iso_utc};

/// Public settings captured once at a predictive entry point.
#[derive(Clone, Debug)]
pub struct ProgressionSettings {
    /// Days in the real-time year used by day-for-a-year mapping.
    pub days_per_year: f64,
    /// Ordered point names used when the caller supplies no restriction.
    pub predictive_points: Vec<String>,
    /// Ordered default aspect names used when the caller supplies no filter.
    pub ptolemaic_aspects: Vec<String>,
    /// Complete aspect table before its uniform orb override.
    pub aspect_settings: Vec<AspectSetting>,
}
impl Default for ProgressionSettings {
    fn default() -> Self {
        Self {
            days_per_year: DAYS_PER_TROPICAL_YEAR,
            predictive_points: DEFAULT_PREDICTIVE_POINTS.map(str::to_owned).to_vec(),
            ptolemaic_aspects: PTOLEMAIC_ASPECTS.map(str::to_owned).to_vec(),
            aspect_settings: crate::analysis::aspects::CHART_ASPECT_SETTINGS
                .iter()
                .map(|a| AspectSetting {
                    degree: a.degree,
                    name: a.name.into(),
                    orb: 0.0,
                })
                .collect(),
        }
    }
}
/// A checked native subject request and its two UT Julian Days.
#[derive(Clone, Debug)]
pub struct PreparedProgression {
    /// Complete birth settings; civil fields are populated for the BCE branch.
    pub birth: BirthData,
    /// UTC timestamp for the CE convenience constructor, absent for BCE LMT.
    pub iso_utc: Option<String>,
    /// Requested real-time target in UT Julian Days.
    pub target_jd: f64,
    /// Day-for-a-year ephemeris instant in UT Julian Days.
    pub progressed_jd: f64,
}
impl PreparedProgression {
    /// Drop every point but the Sun when the caller reads nothing else.
    ///
    /// Whether `backend` proves that no omitted calculation could be noticed.
    pub fn may_read_only_the_sun<B: crate::backend::PositionService + ?Sized>(
        &self,
        backend: &B,
    ) -> bool {
        /// Wider than the light time and the samples around the instant.
        const MARGIN_DAYS: f64 = 2.0;
        // Position and declination of every point.
        let complete_reads = 2 * self.birth.active_points.as_ref().map_or(0, Vec::len);
        let range = [-MARGIN_DAYS, MARGIN_DAYS].map(|margin| self.progressed_jd + margin);
        backend.continuous_motion(range, complete_reads).is_some()
    }

    /// A solar arc needs one progressed longitude. Place, instant, zodiac and
    /// houses stay in the request, so their admission and errors do not change.
    /// Omitted points could only add diagnostics, and only where the natal ones
    /// did not already fail: outside their recorded coverage, or for the angles
    /// near the poles. The complete request is kept in both cases, for a natal
    /// point that was requested but never calculated, for any fixed star and for
    /// a nakshatra definition that the complete request refuses. Callers also need
    /// [`Self::may_read_only_the_sun`] or an equivalent proof.
    #[must_use]
    pub fn reading_only_the_sun(mut self, natal: &Subject) -> Self {
        /// Wider than the light time and the samples around the instant.
        const COVERAGE_MARGIN_DAYS: f64 = 2.0;
        /// Below both polar circles in every epoch served.
        const ORDINARY_LATITUDE_DEG: f64 = 60.0;
        let well_covered = natal
            .active_points
            .iter()
            .filter_map(|name| natal.point(*name))
            .all(|point| {
                point
                    .ephemeris_coverage_start_jd
                    .is_none_or(|start| self.progressed_jd - COVERAGE_MARGIN_DAYS >= start)
                    && point
                        .ephemeris_coverage_end_jd
                        .is_none_or(|end| self.progressed_jd + COVERAGE_MARGIN_DAYS <= end)
            });
        let every_point_known = natal
            .active_points
            .iter()
            .all(|name| natal.point(*name).is_some());
        // The catalog may refuse a star that an imported natal chart contains.
        let has_stars = self
            .birth
            .active_fixed_stars
            .iter()
            .flatten()
            .next()
            .is_some();
        let undefined_nakshatra = self.birth.calculate_nakshatra
            && self.birth.nakshatra_ayanamsa == Some(SiderealMode::User)
            && (self.birth.custom_ayanamsa_t0.is_none()
                || self.birth.custom_ayanamsa_ayan_t0.is_none());
        if !well_covered
            || !every_point_known
            || has_stars
            || undefined_nakshatra
            || natal.lat.abs() > ORDINARY_LATITUDE_DEG
            || !natal.active_points.contains(&AstrologicalPoint::Sun)
        {
            return self;
        }
        self.birth.active_points = Some(vec![AstrologicalPoint::Sun]);
        self.birth.active_fixed_stars = None;
        self.birth.calculate_lunar_phase = false;
        self.birth.calculate_nutation = false;
        self.birth.calculate_gauquelin = false;
        self.birth.calculate_dignities = false;
        self.birth.calculate_nakshatra = false;
        self.birth.calculate_local_space = false;
        self
    }
}
/// Prepare the ordinary natal recast through captured calendar services.
/// The warning sink receives only the source BCE-gap Julian Day. Original
/// calendar/sink errors propagate; no backend or foreign model is acquired.
pub fn prepare_with_services(
    natal: &Subject,
    iso: Option<&str>,
    year: Option<i32>,
    name: Option<&str>,
    settings: &ProgressionSettings,
    calendar: &dyn ProgressionCalendar,
    warning: &dyn Fn(f64) -> Result<()>,
) -> Result<PreparedProgression> {
    let target = target_with_calendar(calendar, iso, year)?;
    let name = progression_name(&natal.name, target, name, calendar)?;
    prepare_at_target(natal, target, name, settings, calendar, warning)
}
/// Construct the public default name through the same selected calendar owner.
pub fn progression_name(
    natal_name: &str,
    target: f64,
    name: Option<&str>,
    calendar: &dyn ProgressionCalendar,
) -> Result<String> {
    match name {
        Some(name) => Ok(name.to_owned()),
        None => Ok(format!(
            "{natal_name} (Progressed {})",
            label_with_calendar(calendar, target, false)?
        )),
    }
}
/// Finish a recast whose target was admitted before optional natal location guards.
pub fn prepare_at_target(
    natal: &Subject,
    target: f64,
    name: String,
    settings: &ProgressionSettings,
    calendar: &dyn ProgressionCalendar,
    warning: &dyn Fn(f64) -> Result<()>,
) -> Result<PreparedProgression> {
    let progressed = natal.julian_day + (target - natal.julian_day) / settings.days_per_year;
    let mut birth = BirthData {
        name,
        city: Some(if natal.city.is_empty() {
            "Natal Location".into()
        } else {
            natal.city.clone()
        }),
        nation: Some(natal.nation.clone()),
        tz_str: Some(if natal.tz_str.is_empty() {
            "UTC".into()
        } else {
            natal.tz_str.clone()
        }),
        online: false,
        lng: Some(natal.lng),
        lat: Some(natal.lat),
        zodiac_type: natal.zodiac_type,
        sidereal_mode: natal.sidereal_mode,
        houses_system: natal.houses_system_identifier,
        perspective_type: natal.perspective_type,
        altitude: natal.altitude,
        active_points: Some(natal.active_points.clone()),
        calculate_lunar_phase: true,
        custom_ayanamsa_t0: natal.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: natal.custom_ayanamsa_ayan_t0,
        active_fixed_stars: if natal.fixed_stars.is_empty() {
            None
        } else {
            Some(natal.fixed_stars.iter().map(|p| p.name.clone()).collect())
        },
        calculate_nutation: natal.nutation.is_some(),
        calculate_gauquelin: natal.gauquelin_sector_cusps.is_some(),
        calculate_dignities: natal
            .active_points
            .iter()
            .filter_map(|p| natal.point(*p))
            .any(|p| p.essential_dignity.is_some()),
        calculate_nakshatra: natal
            .active_points
            .iter()
            .filter_map(|p| natal.point(*p))
            .any(|p| p.nakshatra.is_some()),
        nakshatra_ayanamsa: natal.nakshatra_ayanamsa,
        calculate_local_space: natal
            .active_points
            .iter()
            .filter_map(|p| natal.point(*p))
            .any(|p| p.azimuth.is_some()),
        ..BirthData::default()
    };
    let iso_utc = if calendar.revjul(progressed, true)?.0 >= 1 {
        Some(label_with_calendar(calendar, progressed, true)?)
    } else {
        let local = progressed + (natal.lng / 15.0) / 24.0;
        let (mut y, mut m, mut d, mut h, mut minute, mut second) =
            components_with_calendar(calendar, local, false)?;
        if y >= 1 {
            warning(local)?;
            (y, m, d, h, minute, second) = (0, 12, 31, 23, 59, 59);
        }
        birth.year = Some(y);
        birth.month = Some(i32::from(m));
        birth.day = Some(i32::from(d));
        birth.hour = Some(i32::from(h));
        birth.minute = Some(i32::from(minute));
        birth.seconds = second;
        None
    };
    Ok(PreparedProgression {
        birth,
        iso_utc,
        target_jd: target,
        progressed_jd: progressed,
    })
}
fn warning(day: f64) -> Result<()> {
    log::warn!(
        "Progressed JD {:.6} falls in the ~2-day gap before 1 CE Jan 1 (proleptic Gregorian) that birth-data components cannot represent; clamping to 1 BCE Dec 31 23:59:59 Julian (error < ~2.5 days).",
        day
    );
    Ok(())
}
fn recast<B: EphemerisBackend + ?Sized>(
    backend: &B,
    input: PreparedProgression,
) -> Result<Subject> {
    if let Some(iso) = input.iso_utc {
        create_subject_from_iso_utc(
            backend,
            &IsoUtcData {
                birth: input.birth,
                iso_utc_time: iso,
            },
        )
    } else {
        create_subject(backend, &input.birth)
    }
}
pub(super) fn compute<B: EphemerisBackend + ?Sized>(
    backend: &B,
    natal: &Subject,
    iso: Option<&str>,
    year: Option<i32>,
    name: Option<&str>,
) -> Result<Subject> {
    recast(
        backend,
        prepare_with_services(
            natal,
            iso,
            year,
            name,
            &ProgressionSettings::default(),
            &NativeCalendar,
            &warning,
        )?,
    )
}
/// Recast the natal subject for a caller that reads only the progressed Sun.
/// A custom backend keeps its complete call sequence.
pub(super) fn compute_sun<B: EphemerisBackend + ?Sized>(
    backend: &B,
    natal: &Subject,
    iso: Option<&str>,
    year: Option<i32>,
) -> Result<Subject> {
    let prepared = prepare_with_services(
        natal,
        iso,
        year,
        None,
        &ProgressionSettings::default(),
        &NativeCalendar,
        &warning,
    )?;
    let request = if prepared.may_read_only_the_sun(backend) {
        prepared.reading_only_the_sun(natal)
    } else {
        prepared
    };
    recast(backend, request)
}
pub(super) fn full<B: EphemerisBackend + ?Sized>(
    backend: &B,
    natal: &Subject,
    iso: Option<&str>,
    year: Option<i32>,
    name: Option<&str>,
    options: &ProgressionOptions,
) -> Result<SecondaryProgressionsResult> {
    validate_point_orb_adjustments(options.point_orb_adjustments.as_ref())?;
    let prepared = prepare_with_services(
        natal,
        iso,
        year,
        name,
        &ProgressionSettings::default(),
        &NativeCalendar,
        &warning,
    )?;
    let subject = recast(backend, prepared)?;
    let target = target_to_jd(iso, year)?;
    let ephemeris = progressed_jd(natal.julian_day, target);
    assemble(natal, subject, target, ephemeris, options)
}
pub(super) fn point_field<'a, M>(
    subject: &'a Subject<M>,
    field: &str,
) -> Option<&'a crate::foundation::models::ChartPoint> {
    crate::analysis::dominants::subject_point(subject, field).or_else(|| {
        AstrologicalPoint::ALL_NAMES
            .iter()
            .find(|name| name.eq_ignore_ascii_case(field))
            .and_then(|name| AstrologicalPoint::parse(name).ok())
            .and_then(|point| subject.point(point))
    })
}
pub(super) fn points(natal: &Subject, progressed: &Subject) -> Vec<ProgressedPoint> {
    natal
        .active_points
        .iter()
        .filter_map(|name| {
            let first = natal.point(*name)?;
            let second = progressed.point(*name)?;
            Some(ProgressedPoint {
                name: name.to_string(),
                natal_abs_pos: first.abs_pos,
                progressed_abs_pos: second.abs_pos,
                natal_sign: first.sign.to_string(),
                progressed_sign: second.sign.to_string(),
                sign_changed: first.sign != second.sign,
            })
        })
        .collect()
}
/// Gather the declared ordered names, skipping absent points and later duplicates.
pub fn gather_with_settings<M>(
    subject: &Subject<M>,
    names: Option<&[String]>,
    settings: &ProgressionSettings,
) -> Vec<(String, f64)> {
    let mut seen = std::collections::HashSet::new();
    names
        .unwrap_or(&settings.predictive_points)
        .iter()
        .filter_map(|name| {
            let key = name.to_lowercase();
            if !seen.insert(key.clone()) {
                return None;
            }
            let point = point_field(subject, &key)?;
            Some((point.name.clone(), point.abs_pos))
        })
        .collect()
}
/// Apply the existing predictive aspect filter and uniform orb validation.
pub fn aspect_settings_with_settings(
    orb: f64,
    names: Option<&[String]>,
    settings: &ProgressionSettings,
) -> Result<Vec<AspectSetting>> {
    if !orb.is_finite() || orb < 0.0 {
        return Err(invalid(
            "`aspect_orb` must be a finite non-negative number.",
        ));
    }
    let names = names.unwrap_or(&settings.ptolemaic_aspects);
    let wanted = names.iter().collect::<std::collections::HashSet<_>>();
    Ok(settings
        .aspect_settings
        .iter()
        .filter(|setting| wanted.contains(&setting.name))
        .map(|setting| {
            let mut setting = setting.clone();
            setting.orb = orb;
            setting
        })
        .collect())
}
/// Build the same cross-aspect rows with a captured public geometry callback.
pub fn aspects_with_services(
    natal: &Subject,
    progressed: &Subject,
    options: &ProgressionOptions,
    settings: &ProgressionSettings,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
) -> Result<Vec<ProgressedToNatalAspect>> {
    let moving = gather_with_settings(progressed, options.active_points.as_deref(), settings);
    let names = natal
        .active_points
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    let receiving = gather_with_settings(natal, Some(&names), settings);
    let aspects =
        aspect_settings_with_settings(options.aspect_orb, options.aspects.as_deref(), settings)?;
    let keyed = has_aspect_keyed_adjustments(options.point_orb_adjustments.as_ref());
    let names = aspects.iter().map(|a| a.name.clone()).collect::<Vec<_>>();
    let mut result = Vec::new();
    for (name, position) in moving {
        for (other, other_position) in &receiving {
            let strategy = options.point_orb_adjustment_strategy;
            let (extra, scalar) = if keyed {
                (
                    resolve_pair_orb_adjustments_for_aspects(
                        &name,
                        other,
                        options.point_orb_adjustments.as_ref(),
                        strategy,
                        &names,
                    )?,
                    None,
                )
            } else {
                (
                    HashMap::new(),
                    Some(resolve_pair_orb_adjustment(
                        &name,
                        other,
                        options.point_orb_adjustments.as_ref(),
                        strategy,
                        None,
                    )?),
                )
            };
            let hit = crate::analysis::aspects::get_aspect_with_geometry(
                &aspects,
                position,
                *other_position,
                &extra,
                scalar,
                geometry,
            )?;
            if hit.verdict {
                result.push(ProgressedToNatalAspect {
                    progressed_point: name.clone(),
                    natal_point: other.clone(),
                    progressed_abs_pos: position,
                    natal_abs_pos: *other_position,
                    aspect: hit.name.unwrap_or_default(),
                    aspect_degrees: i64::from(hit.aspect_degrees),
                    orb: hit.orbit,
                });
            }
        }
    }
    Ok(result)
}
pub(super) fn aspects(
    natal: &Subject,
    progressed: &Subject,
    options: &ProgressionOptions,
) -> Result<Vec<ProgressedToNatalAspect>> {
    validate_point_orb_adjustments(options.point_orb_adjustments.as_ref())?;
    aspects_with_services(
        natal,
        progressed,
        options,
        &ProgressionSettings::default(),
        &|a, b| Ok(crate::analysis::aspects::difdeg2n(a, b)),
    )
}
/// Julian days labeled in a completed secondary progression.
#[derive(Clone, Copy, Debug)]
pub struct ProgressionJulianDays {
    /// Target UT Julian day for the requested chart.
    pub target: f64,
    /// UT Julian day used for the native ephemeris calculation.
    pub ephemeris: f64,
}

/// Assemble canonical result fields from an already completed typed recast.
pub fn assemble_with_services(
    natal: &Subject,
    progressed: Subject,
    days: ProgressionJulianDays,
    options: &ProgressionOptions,
    settings: &ProgressionSettings,
    calendar: &dyn ProgressionCalendar,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
) -> Result<SecondaryProgressionsResult> {
    let target_iso = label_with_calendar(calendar, days.target, true)?;
    let ephemeris_iso = label_with_calendar(calendar, days.ephemeris, true)?;
    let contacts = if options.compute_aspects {
        aspects_with_services(natal, &progressed, options, settings, geometry)?
    } else {
        Vec::new()
    };
    let compared = points(natal, &progressed);
    Ok(SecondaryProgressionsResult {
        natal_name: natal.name.clone(),
        target_iso_utc_datetime: target_iso,
        ephemeris_iso_utc_datetime: ephemeris_iso,
        progressed_subject: progressed,
        progressed_points: compared,
        progressed_to_natal_aspects: contacts,
    })
}
pub(super) fn assemble(
    natal: &Subject,
    progressed: Subject,
    target: f64,
    ephemeris: f64,
    options: &ProgressionOptions,
) -> Result<SecondaryProgressionsResult> {
    validate_point_orb_adjustments(options.point_orb_adjustments.as_ref())?;
    assemble_with_services(
        natal,
        progressed,
        ProgressionJulianDays { target, ephemeris },
        options,
        &ProgressionSettings::default(),
        &NativeCalendar,
        &|a, b| Ok(crate::analysis::aspects::difdeg2n(a, b)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn natal() -> Subject {
        serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-chartdata/first_subject.json"
        )))
        .unwrap()
    }
    #[test]
    fn typed_recast_carries_settings_and_zone_without_backend() {
        let natal = natal();
        let input = prepare_with_services(
            &natal,
            None,
            Some(2026),
            Some("Progressed"),
            &ProgressionSettings::default(),
            &NativeCalendar,
            &|_| Ok(()),
        )
        .unwrap();
        assert_eq!(input.birth.name, "Progressed");
        assert_eq!(input.birth.tz_str.as_deref(), Some(natal.tz_str.as_str()));
        assert_eq!(
            input.birth.active_points.as_ref(),
            Some(&natal.active_points)
        );
        assert_eq!(input.birth.lng, Some(natal.lng));
        assert_eq!(input.birth.perspective_type, natal.perspective_type);
        assert!(input.iso_utc.is_some());
    }
    #[test]
    fn public_tables_keep_selection_and_aspect_order() {
        let mut settings = ProgressionSettings {
            predictive_points: vec!["Moon".into(), "Sun".into(), "Moon".into()],
            ..ProgressionSettings::default()
        };
        assert_eq!(
            gather_with_settings(&natal(), None, &settings)
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["Moon", "Sun"]
        );
        settings.aspect_settings.reverse();
        let rows = aspect_settings_with_settings(
            4.0,
            Some(&["square".into(), "conjunction".into()]),
            &settings,
        )
        .unwrap();
        assert_eq!(
            rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            ["square", "conjunction"]
        );
        assert!(rows.iter().all(|row| row.orb == 4.0));
    }
}
