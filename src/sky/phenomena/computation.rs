//! Typed planetary selection, rounding and collection construction.
use super::{
    BodyId, INFERIOR_PLANETS, KerykeionError, PHENOMENA_PLANETS, PhenomenaService,
    PlanetaryPhenomenaCollection, PlanetaryPhenomenon, Result, SolarPhase, SolarPhaseThresholds,
    Subject, round_half_even,
};
use crate::backend::PhenomenaData;

/// A captured backend service; all operands and results have native types.
pub trait PhenomenaSource {
    /// Read phase angle/elongation/diameter in degrees, illumination and magnitude.
    /// Backend or supplied-provider failures retain their original diagnostic.
    fn phenomena(&self, day: f64, body: BodyId) -> Result<PhenomenaData>;
    /// Read geocentric ecliptic longitude in degrees at the UT Julian day.
    fn longitude(&self, day: f64, body: BodyId) -> Result<f64>;
    /// Ordinary backend/extension exceptions can omit one optional result.
    fn recoverable(&self, _error: &KerykeionError) -> bool {
        true
    }
}
/// A finite UT day and ordered, validated target selection.
pub struct PhenomenaPlan {
    /// Finite UT Julian day.
    pub julian_day: f64,
    /// Caller-supplied ISO label, empty for a bare-day request.
    pub iso_datetime: String,
    /// Supported bodies in canonical order, without duplicates.
    pub targets: Vec<(&'static str, BodyId)>,
    /// Captured angular cutoffs, in degrees.
    pub thresholds: SolarPhaseThresholds,
}
impl PhenomenaPlan {
    /// Admit the finite day and optional names without opening a backend.
    /// Unknown names return ValueError metadata; supplied cutoffs remain unchanged.
    pub fn new(
        day: f64,
        iso: String,
        planets: Option<&[&str]>,
        thresholds: SolarPhaseThresholds,
    ) -> Result<Self> {
        crate::techniques::predictive::admit_julian_day(Some(day), "julian_day")?;
        let mut invalid = planets
            .unwrap_or(&[])
            .iter()
            .filter(|name| !PHENOMENA_PLANETS.iter().any(|(known, _)| known == *name))
            .copied()
            .collect::<Vec<_>>();
        invalid.sort_unstable();
        invalid.dedup();
        if !invalid.is_empty() {
            return Err(KerykeionError::value_error(format!(
                "Unknown planets: {}. Valid: {}",
                invalid.join(", "),
                PHENOMENA_PLANETS
                    .iter()
                    .map(|(name, _)| *name)
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        Ok(Self {
            julian_day: day,
            iso_datetime: iso,
            targets: PHENOMENA_PLANETS
                .iter()
                .filter(|(name, _)| planets.is_none_or(|values| values.contains(name)))
                .map(|(name, id)| (*name, BodyId(*id)))
                .collect(),
            thresholds,
        })
    }
    /// Compute raw rows; the caller owns one configured backend scope.
    pub fn rows(
        &self,
        source: &impl PhenomenaSource,
        warning: &mut dyn FnMut(&str) -> Result<()>,
    ) -> Result<Vec<PlanetaryPhenomenon>> {
        let sun = match source.longitude(self.julian_day, BodyId(0)) {
            Ok(value) => Some(value),
            Err(error) if source.recoverable(&error) => None,
            Err(error) => return Err(error),
        };
        let mut rows = Vec::new();
        for &(name, body) in &self.targets {
            let data = match source.phenomena(self.julian_day, body) {
                Ok(data) => data,
                Err(error) if source.recoverable(&error) => {
                    warning(&format!(
                        "Could not calculate phenomena for {name}: {error}"
                    ))?;
                    continue;
                }
                Err(error) => return Err(error),
            };
            let elongation = round_half_even(data.elongation, 6);
            let mut morning = None;
            let mut evening = None;
            if INFERIOR_PLANETS.contains(&name)
                && let Some(sun) = sun
            {
                match source.longitude(self.julian_day, body) {
                    Ok(longitude) => {
                        let diff = crate::foundation::angles::modulo_degrees(longitude - sun);
                        morning = Some(diff > 180.0);
                        evening = Some(diff <= 180.0);
                    }
                    Err(error) if source.recoverable(&error) => {}
                    Err(error) => return Err(error),
                }
            }
            rows.push(PlanetaryPhenomenon {
                name: name.into(),
                phase_angle: round_half_even(data.phase_angle, 6),
                phase: round_half_even(data.phase, 6),
                elongation,
                apparent_diameter: round_half_even(data.apparent_diameter, 8),
                apparent_magnitude: round_half_even(data.apparent_magnitude, 4),
                is_morning_star: morning,
                is_evening_star: evening,
                solar_phase: Some(classify(elongation, &self.thresholds)),
            });
        }
        Ok(rows)
    }
    /// Finish after backend cleanup; canonical Python validation remains at its boundary.
    pub fn finish(self, rows: Vec<PlanetaryPhenomenon>) -> Result<PlanetaryPhenomenaCollection> {
        if !self.targets.is_empty() && rows.is_empty() {
            return Err(KerykeionError::ApplicationError(format!(
                "Failed to calculate phenomena for all requested planets ({}); the ephemeris backend may be unavailable or out of range. See logs for per-planet errors.",
                self.targets
                    .iter()
                    .map(|(name, _)| *name)
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        Ok(PlanetaryPhenomenaCollection {
            iso_datetime: self.iso_datetime,
            julian_day: self.julian_day,
            phenomena: rows,
            solar_phase_thresholds: self.thresholds,
        })
    }
}
pub(super) fn classify(value: f64, thresholds: &SolarPhaseThresholds) -> SolarPhase {
    if value < thresholds.cazimi_deg {
        SolarPhase::Cazimi
    } else if value < thresholds.combust_deg {
        SolarPhase::Combust
    } else if value < thresholds.under_beams_deg {
        SolarPhase::UnderTheBeams
    } else {
        SolarPhase::Free
    }
}
struct Backend<'a, B: PhenomenaService + ?Sized>(&'a B);
impl<B: PhenomenaService + ?Sized> PhenomenaSource for Backend<'_, B> {
    fn phenomena(&self, day: f64, body: BodyId) -> Result<PhenomenaData> {
        self.0.phenomena(day, body)
    }
    fn longitude(&self, day: f64, body: BodyId) -> Result<f64> {
        if body.0 == 0 {
            self.0.sun_longitude(day)
        } else {
            self.0.planet_longitude(day, body)
        }
    }
}
pub(super) fn from_subject<B: PhenomenaService + ?Sized>(
    backend: &B,
    subject: &Subject,
    planets: Option<&[&str]>,
    thresholds: Option<SolarPhaseThresholds>,
) -> Result<PlanetaryPhenomenaCollection> {
    calculate(
        backend,
        subject.julian_day,
        subject.iso_formatted_utc_datetime.clone(),
        planets,
        thresholds,
    )
}
pub(super) fn from_julian_day<B: PhenomenaService + ?Sized>(
    backend: &B,
    day: f64,
    planets: Option<&[&str]>,
    thresholds: Option<SolarPhaseThresholds>,
) -> Result<PlanetaryPhenomenaCollection> {
    calculate(backend, day, String::new(), planets, thresholds)
}
fn calculate<B: PhenomenaService + ?Sized>(
    backend: &B,
    day: f64,
    iso: String,
    planets: Option<&[&str]>,
    thresholds: Option<SolarPhaseThresholds>,
) -> Result<PlanetaryPhenomenaCollection> {
    let plan = PhenomenaPlan::new(day, iso, planets, thresholds.unwrap_or_default())?;
    let rows = plan.rows(&Backend(backend), &mut |message| {
        log::warn!(target:"kerykeion.planetary_phenomena.factory","{message}");
        Ok(())
    })?;
    let collection = plan.finish(rows)?;
    collection.solar_phase_thresholds.validate_widening()?;
    Ok(collection)
}

/// Apply the existing widening owner after field constraints or at collection time.
/// The factory does not rerun scalar positivity checks on supplied mutable values,
/// matching canonical instance admission. Native errors retain the checked API;
/// live Python uses its actual Pydantic constructor and unchanged validation shape.
pub(super) fn validate_thresholds(value: &SolarPhaseThresholds) -> Result<()> {
    use crate::foundation::model_validation::{ModelFields, validate_model};
    validate_model(ModelFields::SolarThresholds {
        cazimi_deg: value.cazimi_deg,
        combust_deg: value.combust_deg,
        under_beams_deg: value.under_beams_deg,
    })
    .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))
}
