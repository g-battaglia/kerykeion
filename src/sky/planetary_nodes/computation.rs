//! Typed node/apsis selection, rotation and canonical point construction.
use super::{
    ApsisKind, BodyId, KerykeionError, NODE_PLANETS, NodesMethod, NodesService, PlanetaryNode,
    PlanetaryNodesCollection, PointType, Result, SharedChartPoint, SiderealModeWithParams,
    SiderealService, Subject, point_from_degree,
};

/// Captured raw longitudes from one already configured backend scope.
pub trait NodesSource {
    /// Return tropical node/apsis longitudes in degrees at a UT Julian day.
    /// Errors remain backend or supplied-provider failures.
    fn nodes(
        &self,
        day: f64,
        body: BodyId,
        method: NodesMethod,
    ) -> Result<crate::backend::NodesApsidesData>;
    /// Whether this failure is an ordinary per-body omission rather than cancellation.
    fn recoverable(&self, _error: &KerykeionError) -> bool {
        true
    }
}
/// Validated UT day, method and canonical target ordering.
pub struct NodesPlan {
    /// Finite UT Julian day.
    pub julian_day: f64,
    /// Caller-supplied ISO label, empty for a bare-day request.
    pub iso_datetime: String,
    /// Mean or instantaneous orbital elements.
    pub method: NodesMethod,
    /// Supported bodies in canonical order, without duplicates.
    pub targets: Vec<(&'static str, BodyId)>,
}
impl NodesPlan {
    /// Admit the day, method and names before any backend setup.
    /// Invalid methods and Sun requests are application errors; unknown names
    /// retain ValueError metadata.
    pub fn new(day: f64, iso: String, method: &str, planets: Option<&[&str]>) -> Result<Self> {
        crate::techniques::predictive::admit_julian_day(Some(day), "julian_day")?;
        let method = match method {
            "mean" => NodesMethod::Mean,
            "osculating" => NodesMethod::Osculating,
            _ => {
                return Err(KerykeionError::ApplicationError(format!(
                    "Invalid nodes method {}: expected 'mean' or 'osculating'.",
                    crate::foundation::utilities::python_repr_str(method)
                )));
            }
        };
        if planets.is_some_and(|planets| planets.contains(&"Sun")) {
            return Err(KerykeionError::ApplicationError("The Sun has no geocentric orbital nodes or apsides (the ephemeris returns all-zero placeholders for it). Remove 'Sun' from the requested planets.".into()));
        }
        let mut invalid = planets
            .unwrap_or(&[])
            .iter()
            .filter(|name| !NODE_PLANETS.iter().any(|(known, _)| known == *name))
            .copied()
            .collect::<Vec<_>>();
        invalid.sort_unstable();
        invalid.dedup();
        if !invalid.is_empty() {
            return Err(KerykeionError::value_error(format!(
                "Unknown planets: {}. Valid: {}",
                invalid.join(", "),
                NODE_PLANETS
                    .iter()
                    .map(|(name, _)| *name)
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        Ok(Self {
            julian_day: day,
            iso_datetime: iso,
            method,
            targets: NODE_PLANETS
                .iter()
                .filter(|(name, _)| planets.is_none_or(|planets| planets.contains(name)))
                .map(|(name, id)| (*name, BodyId(*id)))
                .collect(),
        })
    }
    /// Project tropical raw longitude with the one captured ayanamsa offset.
    /// A per-planet failure may warn and skip; cancellation propagates.
    pub fn rows(
        &self,
        source: &impl NodesSource,
        offset: f64,
        warning: &mut dyn FnMut(&str) -> Result<()>,
    ) -> Result<Vec<PlanetaryNode>> {
        let mut rows = Vec::new();
        for &(name, body) in &self.targets {
            let row = (|| -> Result<PlanetaryNode> {
                let raw = source.nodes(self.julian_day, body, self.method)?;
                let degree = |value| crate::foundation::angles::modulo_degrees(value - offset);
                let point =
                    |value| point_from_degree(degree(value), name, PointType::AstrologicalPoint);
                let peri = SharedChartPoint::new(point(raw.perihelion_longitude)?);
                let apo = SharedChartPoint::new(point(raw.aphelion_longitude)?);
                Ok(PlanetaryNode {
                    planet_name: name.into(),
                    ascending_node: point(raw.ascending_longitude)?,
                    descending_node: point(raw.descending_longitude)?,
                    perihelion: peri.clone(),
                    aphelion: apo.clone(),
                    periapsis: peri,
                    apoapsis: apo,
                    apsis_kind: ApsisKind::of_planet(name),
                })
            })();
            match row {
                Ok(row) => rows.push(row),
                Err(error) if source.recoverable(&error) => {
                    warning(&format!("Could not calculate nodes for {name}: {error}"))?
                }
                Err(error) => return Err(error),
            }
        }
        Ok(rows)
    }
    /// Apply the all-failed refusal after backend cleanup, retaining empty requests.
    pub fn finish(self, rows: Vec<PlanetaryNode>) -> Result<PlanetaryNodesCollection> {
        if !self.targets.is_empty() && rows.is_empty() {
            return Err(KerykeionError::ApplicationError(format!(
                "Failed to calculate planetary nodes for all requested planets ({}); the ephemeris backend may have changed or be unavailable. See logs for per-planet errors.",
                self.targets
                    .iter()
                    .map(|(name, _)| *name)
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        Ok(PlanetaryNodesCollection {
            iso_datetime: self.iso_datetime,
            julian_day: self.julian_day,
            method: self.method.as_str().into(),
            nodes: rows,
        })
    }
}
struct Backend<'a, B: NodesService + ?Sized>(&'a B);
impl<B: NodesService + ?Sized> NodesSource for Backend<'_, B> {
    fn nodes(
        &self,
        day: f64,
        body: BodyId,
        method: NodesMethod,
    ) -> Result<crate::backend::NodesApsidesData> {
        self.0.nodes_apsides(day, body, method)
    }
}
pub(super) fn from_subject<B: NodesService + SiderealService + ?Sized>(
    backend: &B,
    subject: &Subject,
    method: &str,
    planets: Option<&[&str]>,
) -> Result<PlanetaryNodesCollection> {
    let sidereal = (subject.zodiac_type == crate::foundation::enums::ZodiacType::Sidereal)
        .then_some(SiderealModeWithParams {
            mode: subject
                .sidereal_mode
                .unwrap_or(crate::configuration::settings::DEFAULT_SIDEREAL_MODE),
            custom_t0: subject.custom_ayanamsa_t0,
            custom_ayan_t0: subject.custom_ayanamsa_ayan_t0,
        });
    calculate(
        backend,
        subject.julian_day,
        subject.iso_formatted_utc_datetime.clone(),
        method,
        planets,
        sidereal,
    )
}
pub(super) fn from_julian_day<B: NodesService + SiderealService + ?Sized>(
    backend: &B,
    day: f64,
    method: &str,
    planets: Option<&[&str]>,
) -> Result<PlanetaryNodesCollection> {
    calculate(backend, day, String::new(), method, planets, None)
}
pub(super) fn calculate<B: NodesService + SiderealService + ?Sized>(
    backend: &B,
    day: f64,
    iso: String,
    method: &str,
    planets: Option<&[&str]>,
    sidereal: Option<SiderealModeWithParams>,
) -> Result<PlanetaryNodesCollection> {
    let plan = NodesPlan::new(day, iso, method, planets)?;
    let offset = sidereal
        .map(|mode| backend.ayanamsa(day, mode))
        .transpose()?
        .unwrap_or(0.0);
    let rows = plan.rows(&Backend(backend), offset, &mut |message| {
        log::warn!(target:"kerykeion.planetary_nodes.factory","{message}");
        Ok(())
    })?;
    plan.finish(rows)
}
