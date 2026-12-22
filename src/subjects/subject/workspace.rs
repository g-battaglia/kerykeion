//! Request-local calculation workspace; never a mutable public model.
use super::ChartConfiguration;
use crate::foundation::enums::{HouseName, ZodiacType};
use crate::foundation::models::{ChartPoint, EphemerisWarning, PolarHouseFallback};
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::{HouseSystem, Perspective, SiderealMode};

// ---------------------------------------------------------------------------
// Subject creation
// ---------------------------------------------------------------------------

/// Calculation workspace: resolved inputs plus everything computed so far.
pub(super) struct Calculation {
    pub(super) name: String,
    pub(super) city: String,
    pub(super) nation: String,
    pub(super) lng: f64,
    pub(super) lat: f64,
    pub(super) altitude: Option<f64>,
    pub(super) tz_str: String,
    pub(super) year: i32,
    pub(super) month: u8,
    pub(super) day: u8,
    pub(super) hour: u8,
    pub(super) minute: u8,
    pub(super) local_iso: String,
    pub(super) utc_iso: String,
    pub(super) julian_day: f64,
    pub(super) day_of_week: String,
    pub(super) config: ChartConfiguration,
    pub(super) perspective: Perspective,
    pub(super) zodiac: ZodiacType,
    pub(super) houses_system: HouseSystem,
    pub(super) active_points: Vec<AstrologicalPoint>,
    pub(super) fixed_stars: Vec<String>,
    pub(super) cusps: [f64; 12],
    /// Cusp-only inputs prepared after the first non-nearest placement.
    /// Replace the ring through `set_cusps` so this request-local view resets.
    pub(super) house_inputs: crate::foundation::angles::HouseRingPreparation,
    pub(super) angle_houses: Vec<(String, HouseName)>,
    /// Vertex longitude from the house ring.
    pub(super) vertex_longitude: f64,
    pub(super) points: std::collections::HashMap<String, ChartPoint>,
    pub(super) calculated: Vec<AstrologicalPoint>,
    /// Fixed-star results (separate channel from `points`).
    pub(super) fixed_star_results: Vec<ChartPoint>,
    pub(super) warnings: Vec<EphemerisWarning>,
    pub(super) fallbacks: Vec<PolarHouseFallback>,
    pub(super) is_diurnal: bool,
    pub(super) ayanamsa_value: Option<f64>,
    /// Rounded 36 Gauquelin sector-boundary longitudes, when the
    /// `calculate_gauquelin` enrichment ran (source
    /// `gauquelin_sector_cusps`).
    pub(super) gauquelin_sector_cusps: Option<Vec<f64>>,
    pub(super) lunar_phase: Option<crate::foundation::models::LunarPhase>,
    /// Ordered computed update deltas; raw canonical geometry is never copied.
    /// Additive live ordinary-point producer notifications.
    pub(super) ordinary_models: bool,
    pub(super) luminary_updates: super::preparation::LuminaryUpdates,
    /// Nutation/obliquity words for the chart moment, when the
    /// `calculate_nutation` enrichment ran (source `nutation`).
    pub(super) nutation: Option<crate::foundation::models::NutationObliquity>,
    pub(super) nakshatra_ayanamsa: Option<SiderealMode>,
    pub(super) nakshatra_ayanamsa_value: Option<f64>,
}

impl Calculation {
    /// Replace the twelve owned cusp longitudes in degrees and reset preparation.
    pub(super) fn set_cusps(&mut self, cusps: [f64; 12]) {
        self.house_inputs.clear();
        self.cusps = cusps;
    }

    /// Locate one longitude in degrees using this request's unchanged ring.
    /// Errors match [`crate::foundation::angles::planet_house`]; no point result is retained.
    pub(super) fn house_for(&self, longitude: f64) -> crate::foundation::error::Result<HouseName> {
        self.house_inputs.locate(longitude, &self.cusps)
    }

    /// Whether `point` is in the resolved selection (port of
    /// `AstrologicalSubjectFactory._should_calculate`).
    ///
    /// The pin reads an empty/falsy list as "no filter"; an explicit empty
    /// list can never reach here (it is refused up front in
    /// [`super::selection::resolve_active_points`]), so the membership test is exact.
    pub(super) fn wants(&self, point: AstrologicalPoint) -> bool {
        self.active_points.contains(&point)
    }

    pub(super) fn store(&mut self, point: ChartPoint) {
        super::preparation::register_model(
            &mut self.luminary_updates,
            &point.name,
            self.ordinary_models,
        );
        self.points.insert(point.name.to_ascii_lowercase(), point);
    }

    pub(super) fn get(&self, key: &str) -> Option<&ChartPoint> {
        self.points.get(key)
    }

    /// Record a source-defined optional omission with its advisory window.
    ///
    /// Port of `AstrologicalSubjectFactory._append_ephemeris_warning`: the
    /// `coverage` window is attached verbatim (`coverage_start/end_jd`) when
    /// the backend reports one and stays `None` otherwise — stars and
    /// channel-less engines never fabricate one. Deduplication is on
    /// (`code`, `point_name`, `body_id`, `requested_jd`), like the source's
    /// `warning_identity` guard.
    pub(super) fn warn_omitted(
        &mut self,
        point: AstrologicalPoint,
        body_id: i32,
        code: &str,
        message: &str,
        coverage: Option<&crate::backend::diagnostics::BodyCoverage>,
    ) -> Option<EphemerisWarning> {
        let warning = EphemerisWarning {
            code: code.to_owned(),
            point_name: point.as_str().to_owned(),
            body_id: i64::from(body_id),
            requested_jd: self.julian_day,
            message: message.to_owned(),
            coverage_start_jd: coverage.map(|window| window.jd_start),
            coverage_end_jd: coverage.map(|window| window.jd_end),
        };
        let fresh = !self
            .warnings
            .iter()
            .any(|existing| super::preparation::same_native_warning_identity(existing, &warning));
        if fresh {
            self.warnings.push(warning.clone());
        }
        self.active_points.retain(|p| *p != point);
        fresh.then_some(warning)
    }

    /// Record a source fallback while keeping the point.
    ///
    /// The position came from a different source than requested. It stays in `active_points` and
    /// the warning (code `ephemeris_source_fallback`) names the requested
    /// and actual sources so the substitution is never silent, per
    /// `docs/backend-contract.md` ("Data and reproducibility").
    pub(super) fn warn_source_fallback(
        &mut self,
        point_name: &str,
        body_id: i32,
        requested_label: &str,
        served_label: &str,
    ) -> Option<EphemerisWarning> {
        let warning = EphemerisWarning {
            code: "ephemeris_source_fallback".to_owned(),
            point_name: point_name.to_owned(),
            body_id: i64::from(body_id),
            requested_jd: self.julian_day,
            message: format!(
                "requested {requested_label} data but the backend served {served_label}; the position uses the served source"
            ),
            coverage_start_jd: None,
            coverage_end_jd: None,
        };
        let fresh = !self
            .warnings
            .iter()
            .any(|existing| super::preparation::same_native_warning_identity(existing, &warning));
        if fresh {
            self.warnings.push(warning.clone());
        }
        fresh.then_some(warning)
    }
}
