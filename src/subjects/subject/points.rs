//! Required/optional positions, derived points, stars and their provenance.
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use super::preparation::{LuminaryEvent, LuminaryProjector, LuminarySample};
use super::workspace::Calculation;
use crate::backend::diagnostics::precision_class_for_source_label;
use crate::backend::{EphemerisBackend, PositionRequest, PrecisionClass};
use crate::configuration::settings::{
    ARABIC_PARTS_ORDERED, ArabicPartFormula, BodyId, OPPOSITE_PAIRS_ORDERED,
    STANDARD_PLANETS_ORDERED, TNO_PLANETS_ORDERED, arabic_part_day_formula,
    arabic_part_night_formula, arabic_parts, opposite_pairs, standard_body_id,
};
use crate::foundation::angles::{normalize_degree, point_from_degree};
use crate::foundation::enums::HouseName;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::ChartPoint;
use crate::foundation::points::{AstrologicalPoint, PointType};
use crate::foundation::systems::Perspective;
use log::warn;

// ---------------------------------------------------------------------------
// Planets
// ---------------------------------------------------------------------------

/// Shared redress for a failed optional body: log, warn, drop from actives.
///
/// Port of `AstrologicalSubjectFactory._append_ephemeris_warning`'s code
/// selection with the Rust error taxonomy standing in for the source's
/// optional explicit `code` argument:
///
/// * [`KerykeionError::UnsupportedCapability`] is the explicit
///   `"unsupported_by_backend"` arm (the source's only explicit-code caller,
///   White Moon/Selena) — the code holds even when a coverage window exists,
///   but the window is still attached;
/// * any other failure earns `"date_outside_ephemeris_coverage"` only when
///   the backend reports a window that does *not* contain the requested date
///   (the advisory-only rule: coverage never preempts the engine, it only
///   grades the warning);
/// * without a channel or inside the window, the
///   generic `"ephemeris_calculation_failed"` applies.
///
/// Sun/Moon failures abort the whole subject instead: a chart without
/// luminaries is unusable. The adapter classifies the failure; this maps
/// the classification to the source's warning codes.
pub(super) fn drop_optional<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    point: AstrologicalPoint,
    body_id: i32,
    error: &KerykeionError,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
) -> Result<()> {
    if let Some(producer) = producers.as_deref_mut() {
        producer.omission_diagnostic(point.as_str(), error)?;
    } else {
        warn!(target: "kerykeion_core::subjects::subject", "Error calculating {point}: {error}");
    }
    // A supplied metadata operation can fail, unlike the infallible native
    // advisory channel. Preserve that error and deliberate absence instead of
    // bypassing the public callback or silently reading native metadata.
    let supplied = producers
        .as_deref_mut()
        .and_then(|producer| producer.omission_coverage(body_id, calc.julian_day));
    let coverage = match supplied {
        Some(coverage) => coverage?,
        None => backend.body_coverage(body_id, calc.julian_day),
    };
    let code = match error {
        KerykeionError::UnsupportedCapability { .. } => "unsupported_by_backend",
        _ if coverage
            .as_ref()
            .is_some_and(|window| !window.contains(calc.julian_day)) =>
        {
            "date_outside_ephemeris_coverage"
        }
        _ => "ephemeris_calculation_failed",
    };
    let message = super::preparation::enrichment_warnings::message(code);
    let warning = calc.warn_omitted(point, body_id, code, message, coverage.as_ref());
    if let Some(warning) = warning {
        super::preparation::notify_producer(
            producers,
            super::preparation::SubjectProducerEvent::Warning(warning),
        )?;
    }
    Ok(())
}

/// Build a [`PositionRequest`] for the chart's configuration.
pub(super) fn position_request(
    calc: &Calculation,
    point: AstrologicalPoint,
    body: BodyId,
    planetocentric_center: Option<BodyId>,
) -> PositionRequest {
    let topo = (calc.lng, calc.lat, calc.altitude.unwrap_or(0.0));
    PositionRequest {
        julian_day: calc.julian_day,
        body,
        point,
        zodiac: calc.zodiac,
        sidereal: calc.config.sidereal_mode,
        custom_ayanamsa_t0: calc.config.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: calc.config.custom_ayanamsa_ayan_t0,
        perspective: calc.perspective,
        observer: (calc.perspective == Perspective::Topocentric).then_some(topo),
        planetocentric_center,
    }
}

/// The two center exclusions determined once for a selected observation frame.
#[derive(Clone, Copy)]
pub(super) struct PointCenters {
    pub(super) planetocentric: Option<BodyId>,
    pub(super) degenerate: Option<BodyId>,
}

/// Calculate one body and store it, applying the center-body guards.
///
/// The degenerate center (a body's position as seen from itself is the
/// origin, not a point) and the planetocentric routing center are both
/// skipped here, the single chokepoint through which every planetary
/// position is written — any current or future path inherits the exclusion.
/// Geocentric-only filtering does NOT live here: nodes/apogees were already
/// dropped from the selection at filter time ([`super::selection::resolve_active_points`]),
/// mirroring the pin's `exclude_geocentric_only` arm of
/// `AstrologicalSubjectFactory._calculate_single_planet`.
pub(super) fn calculate_single<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    point: AstrologicalPoint,
    body: BodyId,
    centers: PointCenters,
    projector: &mut Option<&mut LuminaryProjector<'_>>,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
) -> Result<()> {
    let PointCenters {
        planetocentric: planetocentric_center,
        degenerate: degenerate_center,
    } = centers;
    if degenerate_center == Some(body) || planetocentric_center == Some(body) {
        return Ok(());
    }
    let request = position_request(calc, point, body, planetocentric_center);
    if acquire_live_position(backend, producers, &request, calc)? {
        return Ok(());
    }
    match backend.subject_position(&request) {
        Ok(pos) => {
            let mut chart = match point_from_degree(
                pos.longitude,
                point.as_str(),
                PointType::AstrologicalPoint,
            ) {
                Ok(p) => p,
                Err(e) => {
                    drop_optional(backend, calc, point, body.raw(), &e, producers)?;
                    return Ok(());
                }
            };
            chart.speed = Some(pos.longitude_speed);
            chart.declination = Some(pos.declination);
            chart.ecliptic_latitude = Some(pos.latitude);
            chart.house = calc.house_for(chart.abs_pos).ok();
            chart.retrograde = Some(pos.longitude_speed < 0.0);
            // Planetocentric provenance comes only from an actual target trace.
            if planetocentric_center.is_none() {
                chart.source = Some(source_label(backend, &pos));
                chart.precision_class = Some(pos.precision_class.as_str().to_owned());
            }
            project_luminary(projector, calc, point, &pos)?;
            record_position_fallback(backend, calc, point.as_str(), body.raw(), &pos, producers)?;
            store_model(calc, chart, projector)?;
            if !calc.calculated.contains(&point) {
                calc.calculated.push(point);
            }
        }
        Err(e) => {
            if e.is_interruption() {
                return Err(e);
            }
            if point == AstrologicalPoint::Sun || point == AstrologicalPoint::Moon {
                // Luminaries abort: handled by the caller via the stored
                // sentinel below.
                let _ =
                    calc.warn_omitted(point, body.raw(), "required_failed", &e.to_string(), None);
                return Ok(());
            }
            drop_optional(backend, calc, point, body.raw(), &e, producers)?;
        }
    }
    Ok(())
}

/// Consume only an additive live acquisition, whose raw model has already
/// succeeded. Native readers retain the original branch and real metadata.
/// Supplied scalars enter the existing checked point/house owners; omitted
/// bodies are removed without repeating their live optional warning handler.
fn acquire_live_position<B: EphemerisBackend + ?Sized>(
    backend: &B,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
    request: &PositionRequest,
    calc: &mut Calculation,
) -> Result<bool> {
    use super::preparation::planet_reader::Acquisition;
    let Some(producer) = producers.as_deref_mut() else {
        return Ok(false);
    };
    if let Some(sample) = producer.typed_position(request) {
        return match sample {
            Ok(sample) => {
                adopt_live_sample(calc, request.point, request.body, sample, producers, true)?;
                Ok(true)
            }
            // Use the same cancellation taxonomy as the native acquisition
            // branch. A supplied BaseException is not optional missing data.
            Err(error) if error.is_interruption() => Err(error),
            Err(error)
                if matches!(
                    request.point,
                    AstrologicalPoint::Sun | AstrologicalPoint::Moon
                ) =>
            {
                Err(super::preparation::planet_reader::required_typed_error(
                    request.point.as_str(),
                    request.julian_day,
                    error,
                ))
            }
            Err(error) => {
                producer.optional_position_error(request.point.as_str(), &error)?;
                drop_optional(
                    backend,
                    calc,
                    request.point,
                    request.body.raw(),
                    &error,
                    producers,
                )?;
                Ok(true)
            }
        };
    }
    match producer.position(request)? {
        Acquisition::Native => Ok(false),
        Acquisition::Omitted => {
            calc.active_points.retain(|point| *point != request.point);
            Ok(true)
        }
        Acquisition::Sample(sample) => {
            adopt_live_sample(calc, request.point, request.body, sample, producers, true)?;
            Ok(true)
        }
    }
}

/// Adopt already-stored raw geometry through the existing checked workspace.
/// This never re-constructs the canonical host model or repeats acquisition.
fn adopt_live_sample(
    calc: &mut Calculation,
    name: AstrologicalPoint,
    body: BodyId,
    sample: super::preparation::SubjectPositionSample,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
    track: bool,
) -> Result<()> {
    let mut point = point_from_degree(
        sample.longitude,
        name.as_str(),
        PointType::AstrologicalPoint,
    )?;
    point.speed = Some(sample.speed);
    point.declination = Some(sample.declination);
    point.ecliptic_latitude = Some(sample.latitude);
    point.house = calc.house_for(point.abs_pos).ok();
    point.retrograde = Some(sample.speed < 0.0);
    point.source = sample.source.clone();
    point.precision_class = sample.precision_class;
    if let (Some(requested), Some(served)) = (sample.requested_source, sample.source)
        && served != "unknown"
    {
        let warning = calc.warn_source_fallback(name.as_str(), body.raw(), &requested, &served);
        if let Some(warning) = warning {
            super::preparation::notify_producer(
                producers,
                super::preparation::SubjectProducerEvent::Warning(warning),
            )?;
        }
    }
    calc.store(point);
    if track && !calc.calculated.contains(&name) {
        calc.calculated.push(name);
    }
    Ok(())
}

/// Notify only actual luminary success before store/tracking. Numerical fields
/// remain admitted native values; callbacks never own a workspace/backend borrow.
fn project_luminary(
    projector: &mut Option<&mut LuminaryProjector<'_>>,
    calc: &Calculation,
    point: AstrologicalPoint,
    position: &crate::backend::EclipticPosition,
) -> Result<()> {
    if matches!(point, AstrologicalPoint::Sun | AstrologicalPoint::Moon)
        && let Some(project) = projector.as_deref_mut()
    {
        project(&LuminaryEvent::Point(LuminarySample {
            name: point.as_str().to_owned(),
            julian_day: calc.julian_day,
            longitude: position.longitude,
            speed: position.longitude_speed,
            declination: position.declination,
            latitude: position.latitude,
        }))?;
    }
    Ok(())
}

/// Notify a current ordinary model at its actual store, preserving old routes.
/// Luminaries retain their existing raw producer policy; other canonical models
/// use the identified checked-geometry projection before later callbacks.
pub(super) fn store_model(
    calc: &mut Calculation,
    point: ChartPoint,
    projector: &mut Option<&mut LuminaryProjector<'_>>,
) -> Result<()> {
    if calc.ordinary_models
        && !matches!(point.name.as_str(), "Sun" | "Moon")
        && let Some(project) = projector.as_deref_mut()
    {
        project(&LuminaryEvent::Model(Box::new(point.clone())))?;
    }
    calc.store(point);
    Ok(())
}

/// Public source label for a served position.
pub(super) fn source_label<B: EphemerisBackend + ?Sized>(
    backend: &B,
    pos: &crate::backend::EclipticPosition,
) -> String {
    star_source_label(backend.data_identity().engine, pos.source)
}

/// Record a requested-vs-actual source fallback for a served position.
///
/// The point keeps its served position; the substitution is recorded as a
/// structured `ephemeris_source_fallback` warning instead of passing
/// silently. Both direct calculations ([`calculate_single`]) and
/// on-demand prerequisite calculations ([`ensure_point`]) route through
/// here, so every consumed position indicator lands in the diagnostics.
pub(super) fn record_position_fallback<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    point_name: &str,
    body_id: i32,
    pos: &crate::backend::EclipticPosition,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
) -> Result<()> {
    if pos.source_is_requested || pos.source == crate::backend::EphemerisSource::Other {
        return Ok(());
    }
    let identity = backend.data_identity();
    let warning = calc.warn_source_fallback(
        point_name,
        body_id,
        &star_source_label(identity.engine, identity.requested_source),
        &star_source_label(identity.engine, pos.source),
    );
    if let Some(warning) = warning {
        super::preparation::notify_producer(
            producers,
            super::preparation::SubjectProducerEvent::Warning(warning),
        )?;
    }
    Ok(())
}

/// Source label for a served fixed star, from the answering engine and the
/// source the backend reports.
///
/// Mirrors [`source_label`]: the star id space carries no coverage
/// inventory, so only the label and class are recorded — the coverage
/// window and review flag stay unset, exactly like the source.
pub(super) fn star_source_label(
    engine: crate::backend::EngineId,
    source: crate::backend::EphemerisSource,
) -> String {
    use crate::backend::{EngineId, EphemerisSource};
    match (engine, source) {
        (EngineId::Swiss, EphemerisSource::Analytical) => "Moshier".to_owned(),
        (EngineId::Swiss, EphemerisSource::SwissFiles) => "Swiss".to_owned(),
        (EngineId::Swiss, EphemerisSource::Jpl) => "JPL".to_owned(),
        (EngineId::Swiss, _) => "unknown".to_owned(),
        (EngineId::LibEphemeris, EphemerisSource::Leb) => "LEB".to_owned(),
        (EngineId::LibEphemeris, EphemerisSource::Spk) => "SPK".to_owned(),
        (EngineId::LibEphemeris, _) => "LibEphemeris".to_owned(),
        (EngineId::External(label), _) => label.to_owned(),
    }
}

/// Planetocentric center body id for the chart perspective, if any.
///
/// Port of the pin's `_PLANETOCENTRIC_CENTERS` table: exactly the six
/// planet-centered frames the source routes through `calc_pctr`
/// (Selenocentric → Moon, Mercury/Venus/Mars/Jupiter/Saturncentric → the
/// planet itself). Every other perspective — geocentric, heliocentric,
/// barycentric — calculates straight through `calc_ut` and reads `None`
/// here. The id additionally drives the center-body skip in
/// [`calculate_single`]: the center planet has no position as seen from
/// itself.
pub(crate) fn planetocentric_center_id(perspective: Perspective) -> Option<BodyId> {
    match perspective {
        Perspective::Selenocentric => standard_body_id(AstrologicalPoint::Moon),
        Perspective::Mercurycentric => standard_body_id(AstrologicalPoint::Mercury),
        Perspective::Venuscentric => standard_body_id(AstrologicalPoint::Venus),
        Perspective::Marscentric => standard_body_id(AstrologicalPoint::Mars),
        Perspective::Jupitercentric => standard_body_id(AstrologicalPoint::Jupiter),
        Perspective::Saturncentric => standard_body_id(AstrologicalPoint::Saturn),
        _ => None,
    }
}

/// Degenerate center body id: the origin of the perspective.
///
/// Port of the pin's `_degenerate_center_body_id`: a body's position as seen
/// from itself is the degenerate origin (0°/0 speed), never a real point —
/// Earth in geocentric/topocentric charts, the Sun in heliocentric ones, the
/// center planet in planetocentric ones. `None` for barycentric perspectives
/// (no single center body). Covered by the center-body skip in
/// [`calculate_single`] alongside the planetocentric routing center above.
pub(super) fn degenerate_center_id(perspective: Perspective) -> Option<BodyId> {
    perspective.center_point().and_then(standard_body_id)
}

/// Calculate all standard bodies, TNOs and ensure the luminaries.
///
/// Port of `AstrologicalSubjectFactory._calculate_planets`: the filter is a
/// frozen snapshot of the resolved selection, so removals of failed points
/// cannot empty an explicit filter into a silent full chart (the pin's
/// `active_points_filter` guard against the same inversion). Successes
/// append to `calculated` in canonical table order — never map order — and
/// feed the reported `active_points` at finalization. TNOs ride the same
/// single-point chokepoint with asteroid-offset ids and degrade like any
/// optional body. The luminaries are required: a requested Sun/Moon that
/// degraded to a warning aborts the subject loudly instead of yielding a
/// gutted chart.
pub(super) fn calculate_planets<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    projector: &mut Option<&mut LuminaryProjector<'_>>,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
) -> Result<()> {
    let center = planetocentric_center_id(calc.perspective);
    let degenerate = degenerate_center_id(calc.perspective);
    let snapshot = calc.active_points.clone();

    // Canonical order (never map order): successes append to `calculated`
    // in this order, which feeds the subject's `active_points`.
    for (point, id) in STANDARD_PLANETS_ORDERED {
        if snapshot.contains(&point) {
            calculate_single(
                backend,
                calc,
                point,
                BodyId(id),
                PointCenters {
                    planetocentric: center,
                    degenerate,
                },
                projector,
                producers,
            )?;
        }
    }
    // TNOs: asteroid-offset ids; failures degrade like any optional body.
    for (point, number) in TNO_PLANETS_ORDERED {
        if snapshot.contains(&point) {
            calculate_single(
                backend,
                calc,
                point,
                BodyId(10_000 + number),
                PointCenters {
                    planetocentric: center,
                    degenerate,
                },
                projector,
                producers,
            )?;
        }
    }

    // Luminaries are required: surface their failure loudly.
    for luminary in [AstrologicalPoint::Sun, AstrologicalPoint::Moon] {
        if snapshot.contains(&luminary) && calc.get(&luminary.key()).is_none() {
            let detail = calc
                .warnings
                .iter()
                .find(|w| w.point_name == luminary.as_str())
                .map(|w| w.message.clone())
                .unwrap_or_else(|| "unknown backend error".to_owned());
            return Err(KerykeionError::RequiredCalculationFailed {
                point: luminary.as_str().to_owned(),
                julian_day: calc.julian_day,
                detail,
            });
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Derived antipodes
// ---------------------------------------------------------------------------

/// Ensure a prerequisite point exists, calculating it on demand.
///
/// Used by Arabic Parts and derived-point primaries omitted from the filter.
/// The Ascendant is always stored by the houses call; asking for it here is
/// a bug and raises (the pin's "unreachable by construction" arm).
///
/// The pin's geocentric-only skip for auto-activated nodes/apogees under a
/// non-Earth-centred perspective lives at filter time here instead
/// ([`super::selection::resolve_active_points`] drops them up front with a warning): a late
/// auto-activation cannot reintroduce one, because every derived point whose
/// primary is geocentric-only is itself geocentric-only (south nodes,
/// Priapus) and was dropped too, and Lots are skipped entirely off-earth.
pub(super) fn ensure_point<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    point: AstrologicalPoint,
    projector: &mut Option<&mut LuminaryProjector<'_>>,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
) -> Result<()> {
    if calc.get(&point.key()).is_some() {
        return Ok(());
    }
    if point == AstrologicalPoint::Ascendant {
        return Err(KerykeionError::BackendFailure(
            "The Ascendant is calculated with the houses, before any point can ask for it"
                .to_owned(),
        ));
    }
    let Some(body) = standard_body_id(point) else {
        return Ok(());
    };
    if Some(point) == calc.perspective.center_point() {
        warn!(target: "kerykeion_core::subjects::subject",
            "Cannot auto-activate {point} as a prerequisite: it is the center body of the {:?} perspective.",
            calc.perspective
        );
        return Ok(());
    }
    let center = planetocentric_center_id(calc.perspective);
    let degenerate = degenerate_center_id(calc.perspective);
    let request = position_request(calc, point, body, center);
    if acquire_live_position(backend, producers, &request, calc)? {
        return Ok(());
    }
    match backend.subject_position(&request) {
        Ok(pos) => {
            let mut chart =
                point_from_degree(pos.longitude, point.as_str(), PointType::AstrologicalPoint)
                    .map_err(|e| {
                        KerykeionError::BackendFailure(format!("Error calculating {point}: {e}"))
                    })?;
            chart.speed = Some(pos.longitude_speed);
            chart.declination = Some(pos.declination);
            chart.ecliptic_latitude = Some(pos.latitude);
            chart.house = calc.house_for(chart.abs_pos).ok();
            chart.retrograde = Some(pos.longitude_speed < 0.0);
            // A prerequisite follows the same native trace rule as a requested body.
            if center.is_none() {
                chart.source = Some(source_label(backend, &pos));
                chart.precision_class = Some(pos.precision_class.as_str().to_owned());
            }
            project_luminary(projector, calc, point, &pos)?;
            record_position_fallback(backend, calc, point.as_str(), body.raw(), &pos, producers)?;
            store_model(calc, chart, projector)?;
            let _ = degenerate;
            Ok(())
        }
        Err(e) => {
            if point == AstrologicalPoint::Sun || point == AstrologicalPoint::Moon {
                return Err(KerykeionError::RequiredCalculationFailed {
                    point: point.as_str().to_owned(),
                    julian_day: calc.julian_day,
                    detail: e.to_string(),
                });
            }
            drop_optional(backend, calc, point, body.raw(), &e, producers)?;
            Ok(())
        }
    }
}

/// Copy a primary's precision contract onto its geometric antipode.
///
/// The antipode declares `source = "Derived"` while inheriting class,
/// coverage window and review flag from its single primary (house-geometry
/// primaries carry none, which is itself the honest record).
pub(super) fn inherit_antipode_provenance(derived: &mut ChartPoint, primary: &ChartPoint) {
    derived.source = Some(PrecisionClass::Derived.as_str().to_owned());
    derived.precision_class = primary.precision_class.clone();
    derived.ephemeris_coverage_start_jd = primary.ephemeris_coverage_start_jd;
    derived.ephemeris_coverage_end_jd = primary.ephemeris_coverage_end_jd;
    derived.source_reviewed = primary.source_reviewed;
}

/// Inherit the precision contract of an Arabic Part's reporting primaries.
///
/// Lots are pure arithmetic on their primaries (Ascendant plus planetary
/// longitudes), so they are Derived as well. The Ascendant carries no
/// per-body coverage metadata (house geometry) and therefore never dilutes
/// the inherited contract: only reported values participate. When the
/// reporting primaries disagree on precision the part is honestly labelled
/// `"mixed"`; the coverage window is the intersection of the reported
/// windows and the review flag is true only when every reporting primary is.
pub(super) fn inherit_lot_provenance(part: &mut ChartPoint, primaries: &[&ChartPoint]) {
    part.source = Some(PrecisionClass::Derived.as_str().to_owned());
    let mut classes: Vec<&str> = Vec::new();
    for primary in primaries {
        if let Some(class) = primary.precision_class.as_deref()
            && !classes.contains(&class)
        {
            classes.push(class);
        }
    }
    if classes.len() == 1 {
        part.precision_class = Some(classes[0].to_owned());
    } else if !classes.is_empty() {
        part.precision_class = Some("mixed".to_owned());
    }
    let starts: Vec<f64> = primaries
        .iter()
        .filter_map(|p| p.ephemeris_coverage_start_jd)
        .collect();
    let ends: Vec<f64> = primaries
        .iter()
        .filter_map(|p| p.ephemeris_coverage_end_jd)
        .collect();
    let reviewed: Vec<bool> = primaries.iter().filter_map(|p| p.source_reviewed).collect();
    if !starts.is_empty() {
        part.ephemeris_coverage_start_jd = starts.iter().copied().reduce(f64::max);
    }
    if !ends.is_empty() {
        part.ephemeris_coverage_end_jd = ends.iter().copied().reduce(f64::min);
    }
    if !reviewed.is_empty() {
        part.source_reviewed = Some(reviewed.iter().all(|flag| *flag));
    }
}

/// Calculate geometrically opposite points (+180°) via [`opposite_pairs`].
///
/// A derived point requested without its primary auto-activates the primary
/// first. Speed/declination/latitude mirroring follows the pair table.
/// Descendant and Imum Coeli collect the house identity recorded at the
/// houses call; every other derived point is placed by the shared reader.
pub(super) fn calculate_opposite_points<B: EphemerisBackend + ?Sized>(
    calc: &mut Calculation,
    backend: &B,
    projector: &mut Option<&mut LuminaryProjector<'_>>,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
) -> Result<()> {
    let pairs = opposite_pairs();
    // Canonical declaration order (Descendant first, Priapus last).
    let derived: Vec<AstrologicalPoint> = OPPOSITE_PAIRS_ORDERED
        .iter()
        .map(|(name, _)| *name)
        .collect();

    let identity_of: std::collections::HashMap<String, HouseName> = calc
        .angle_houses
        .iter()
        .map(|(k, h)| (k.clone(), *h))
        .collect();

    for name in derived {
        let pair = pairs[&name];
        let primary_key = pair.primary.key();
        if calc.get(&primary_key).is_none() {
            if calc.wants(name) {
                let result = ensure_point(backend, calc, pair.primary, projector, producers);
                if producers.is_some() {
                    // Raw warning/object failures leave their original handler;
                    // no later producer/gate may execute after the callback abort.
                    result?;
                } else if result.is_err() {
                    continue;
                }
                if calc.get(&primary_key).is_none() {
                    continue;
                }
            } else {
                continue;
            }
        }
        let primary = calc.get(&primary_key).expect("checked").clone();
        let longitude = normalize_degree(primary.abs_pos + 180.0);
        let mut point =
            match point_from_degree(longitude, name.as_str(), PointType::AstrologicalPoint) {
                Ok(p) => p,
                Err(_) => continue,
            };
        point.speed = primary
            .speed
            .map(|s| if pair.negate_speed { -s } else { s });
        point.declination = primary
            .declination
            .map(|d| if pair.negate_declination { -d } else { d });
        point.ecliptic_latitude = primary
            .ecliptic_latitude
            .map(|l| if pair.negate_latitude { -l } else { l });
        let key = name.key();
        point.house = if key == "descendant" || key == "imum_coeli" {
            identity_of
                .get(&key)
                .copied()
                .or_else(|| calc.house_for(longitude).ok())
        } else {
            calc.house_for(longitude).ok()
        };
        point.retrograde = Some(primary.retrograde.unwrap_or(false));
        inherit_antipode_provenance(&mut point, &primary);
        store_model(calc, point, projector)?;
        if calc.wants(name) && !calc.calculated.contains(&name) {
            calc.calculated.push(name);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Arabic Parts
// ---------------------------------------------------------------------------

fn lot_definitions(
    producer: Option<&dyn super::preparation::SubjectProducer>,
) -> Vec<super::preparation::planet_reader::ArabicPartDefinition> {
    use super::preparation::planet_reader::ArabicPartDefinition;
    producer
        .and_then(|producer| producer.arabic_part_formulas())
        .map(|formulas| formulas.parts().to_vec())
        .unwrap_or_else(|| {
            ARABIC_PARTS_ORDERED
                .iter()
                .map(|(name, (first, second, third, _))| ArabicPartDefinition {
                    name: *name,
                    required: vec![*first, *second, *third],
                })
                .collect()
        })
}

/// Calculate the Arabic Parts (Lots) via [`arabic_parts`].
///
/// Lots are a geocentric technique and are skipped entirely outside
/// Earth-centered perspectives. Missing prerequisites are calculated in
/// formula order. Required Sun/Moon acquisition errors propagate, while a Part
/// with unavailable optional dependencies is skipped with the existing warning.
/// Parts never retrograde. Longitudes are ecliptic degrees; day/night variants
/// select on the pre-computed sect. No substitute positions are synthesized.
///
/// Only the original Lot filter selects a configured entry. Its prerequisites
/// remain available on the subject without changing the requested points.
/// Supplied formulas receive the captured required positions in their order;
/// the same typed executor owns normalization, stores and provenance.
pub(super) fn calculate_arabic_parts<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    projector: &mut Option<&mut LuminaryProjector<'_>>,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
    filter: &[AstrologicalPoint],
) -> Result<()> {
    if let Some(producer) = producers.as_deref_mut()
        && let Some(products) = producer.arabic_parts(filter, calc.julian_day)?
    {
        for (name, sample) in products.prerequisites {
            let body = standard_body_id(name).ok_or_else(|| {
                KerykeionError::InternalError(
                    "Live Lot prerequisite has no native body identity".into(),
                )
            })?;
            adopt_live_sample(calc, name, body, sample, producers, false)?;
        }
        for (name, degree, required) in products.lots {
            let mut part = point_from_degree(degree, name.as_str(), PointType::AstrologicalPoint)?;
            part.house = calc.house_for(degree).ok();
            part.retrograde = Some(false);
            let keys = required.iter().map(|point| point.key()).collect::<Vec<_>>();
            let primaries = keys
                .iter()
                .filter_map(|key| calc.get(key))
                .collect::<Vec<_>>();
            inherit_lot_provenance(&mut part, &primaries);
            calc.store(part);
            if !calc.calculated.contains(&name) {
                calc.calculated.push(name);
            }
        }
        return Ok(());
    }
    if !calc.perspective.is_earth_centred() {
        return Ok(());
    }
    let parts = arabic_parts();
    let definitions = lot_definitions(producers.as_deref());
    for (index, definition) in definitions.iter().enumerate() {
        let name = definition.name;
        if !filter.contains(&name) {
            continue;
        }
        // The Ascendant is already stored by the house calculation. Adding it
        // to the selection here would report an axis the caller never requested.
        for &prerequisite in &definition.required {
            ensure_point(backend, calc, prerequisite, projector, producers)?;
        }
        let keys: Vec<_> = definition
            .required
            .iter()
            .map(|point| point.key())
            .collect();
        if keys.iter().any(|k| calc.get(k).is_none()) {
            continue;
        }
        let positions: Vec<f64> = keys
            .iter()
            .map(|k| calc.get(k).expect("checked").abs_pos)
            .collect();
        let raw = if let Some(formulas) = producers
            .as_deref()
            .and_then(|producer| producer.arabic_part_formulas())
        {
            formulas.formula(index, calc.is_diurnal, &positions)?
        } else {
            match parts[&name].3 {
                ArabicPartFormula::DayNight if calc.is_diurnal => {
                    arabic_part_day_formula(positions[0], positions[1], positions[2])
                }
                ArabicPartFormula::DayNight => {
                    arabic_part_night_formula(positions[0], positions[1], positions[2])
                }
                ArabicPartFormula::Single => {
                    arabic_part_day_formula(positions[0], positions[1], positions[2])
                }
            }
        };
        // Fold the float edge where a remainder lands on exactly 360.0.
        let mut degree = raw % 360.0;
        if degree < 0.0 {
            degree += 360.0;
        }
        degree %= 360.0;
        let mut part = match point_from_degree(degree, name.as_str(), PointType::AstrologicalPoint)
        {
            Ok(p) => p,
            Err(_) => continue,
        };
        part.house = calc.house_for(degree).ok();
        part.retrograde = Some(false);
        let primaries: Vec<&ChartPoint> = keys.iter().filter_map(|k| calc.get(k)).collect();
        inherit_lot_provenance(&mut part, &primaries);
        store_model(calc, part, projector)?;
        if !calc.calculated.contains(&name) {
            calc.calculated.push(name);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Vertex, White Moon, fixed stars
// ---------------------------------------------------------------------------

/// Store the Vertex from the house ring.
///
/// The source evaluates a second houses call under Vehlow (`"V"`) and reads
/// `ascmc[3]`; the Vertex is the prime-vertical/ecliptic intersection and
/// does not depend on the house system, so the main ring's vertex is the
/// same point without a second backend call. Always stored when requested
/// (Anti-Vertex derives from it); reported active only when requested. A
/// failed evaluation drops both Vertex and Anti-Vertex from the selection,
/// like the source's paired removal.
pub(super) fn calculate_vertex<B: EphemerisBackend + ?Sized>(
    calc: &mut Calculation,
    backend: &B,
    projector: &mut Option<&mut LuminaryProjector<'_>>,
) -> Result<()> {
    let _ = backend;
    if !calc.wants(AstrologicalPoint::Vertex) && !calc.wants(AstrologicalPoint::AntiVertex) {
        return Ok(());
    }
    let longitude = normalize_degree(calc.vertex_longitude);
    let mut vertex = match point_from_degree(longitude, "Vertex", PointType::AstrologicalPoint) {
        Ok(p) => p,
        Err(e) => {
            warn!(target: "kerykeion_core::subjects::subject", "Could not calculate Vertex position, error: {e}");
            calc.active_points
                .retain(|p| *p != AstrologicalPoint::Vertex && *p != AstrologicalPoint::AntiVertex);
            return Ok(());
        }
    };
    vertex.house = calc.house_for(longitude).ok();
    vertex.retrograde = Some(false);
    store_model(calc, vertex, projector)?;
    if calc.wants(AstrologicalPoint::Vertex)
        && !calc.calculated.contains(&AstrologicalPoint::Vertex)
    {
        calc.calculated.push(AstrologicalPoint::Vertex);
    }
    Ok(())
}

/// Native White Moon / Selena calculation (body id 56).
///
/// Backends without native support skip the point with an
/// `unsupported_by_backend` warning rather than fabricating Priapus
/// (Mean Lilith + 180°) as Selena.
pub(super) fn calculate_white_moon<B: EphemerisBackend + ?Sized>(
    calc: &mut Calculation,
    backend: &B,
    projector: &mut Option<&mut LuminaryProjector<'_>>,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
) -> Result<()> {
    if !calc.wants(AstrologicalPoint::WhiteMoon) {
        return Ok(());
    }
    let center = planetocentric_center_id(calc.perspective);
    let degenerate = degenerate_center_id(calc.perspective);
    calculate_single(
        backend,
        calc,
        AstrologicalPoint::WhiteMoon,
        BodyId(56),
        PointCenters {
            planetocentric: center,
            degenerate,
        },
        projector,
        producers,
    )?;
    if calc.get("white_moon").is_none() {
        warn!(target: "kerykeion_core::subjects::subject",
            "White_Moon/Selena (body ID 56) is not supported by this ephemeris backend; skipping it instead of substituting an incorrect value (Mean Lilith + 180° is Priapus, not Selena)."
        );
        // The source's explicit-`code` arm still attaches the advisory
        // window when the backend reports one.
        let coverage = backend.body_coverage(56, calc.julian_day);
        let warning = calc.warn_omitted(
            AstrologicalPoint::WhiteMoon,
            56,
            "unsupported_by_backend",
            "Optional point omitted because the active backend does not support it.",
            coverage.as_ref(),
        );
        if let Some(warning) = warning {
            super::preparation::notify_producer(
                producers,
                super::preparation::SubjectProducerEvent::Warning(warning),
            )?;
        }
    }
    Ok(())
}

/// Request-local magnitude callback: catalog query/native optional magnitude in,
/// dimensionless visual magnitude out. A callback error stops the pipeline.
pub(super) type StarMagnitudeReader<'a> =
    dyn FnMut(&str, Option<f64>) -> crate::Result<Option<f64>> + 'a;

/// A native star sample for construction in the subject's existing executor.
///
/// A request-local reader acquires the ecliptic/equatorial native places and
/// optional metadata in order. Missing fields and provenance remain absent;
/// this neutral transport infers no source from flags and runs no astronomy.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct SubjectStarSample {
    /// Ecliptic longitude in the chart zodiac, degrees [0, 360).
    pub longitude: f64,
    /// Ecliptic latitude in degrees, absent for a short source tuple.
    pub latitude: Option<f64>,
    /// Ecliptic drift in degrees/day; the source uses zero for a short tuple.
    pub speed: f64,
    /// Tropical equatorial declination in degrees, when supplied.
    pub declination: Option<f64>,
    /// Dimensionless visual magnitude; absence has no backend fallback.
    pub magnitude: Option<f64>,
    /// Actual unique source trace label, absent for no or mixed labels.
    pub source: Option<String>,
    /// Descriptive class of that actual label, absent without provenance.
    pub precision_class: Option<String>,
}

/// Request-local native reads: display/query names and UT request in, optional
/// sample out. None omits a star. An application diagnostic producer applies
/// optional-star omission to ordinary failures; otherwise errors abort unchanged.
pub type SubjectStarReader<'a> =
    dyn FnMut(&str, &str, &PositionRequest) -> crate::Result<Option<SubjectStarSample>> + 'a;

/// Apply the optional-star omission rule before delivering its diagnostic.
fn fixed_star_failure(
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
    name: &str,
    catalog_name: &str,
    error: crate::KerykeionError,
) -> crate::Result<()> {
    if error.is_interruption() {
        return Err(error);
    }
    if let Some(producer) = producers.as_deref_mut() {
        producer.fixed_star_warning(&format!(
            "Could not calculate {name} ({catalog_name}) position: {error}"
        ))?;
    }
    Ok(())
}

/// Calculate catalog fixed stars into `fixed_stars`.
///
/// Stars are addressed by catalog name (underscores and spaces
/// interchangeable), deduplicated by slug; blanks and repeats are skipped.
/// A partial result on a file-backed backend warns that the catalog file
/// may be missing.
///
/// A provider with a file-backed catalog warns when that catalog is missing.
/// LibEphemeris ships its own catalog.
/// After each successful native place, invoke the metadata reader with its
/// normalized query before point construction/the next star. Its optional visual
/// magnitude (dimensionless, lower brighter) is kept without fallback. Callback
/// errors propagate; ordinary star failures retain their omission/warning policy.
/// Longitudes/latitudes/declination are degrees and speed degrees/day, unchanged
/// from the backend. No additional calculation or scientific claim is made.
/// A topocentric cast supplies its resolved longitude, latitude and altitude
/// to the stellar position request just as it does for planetary positions.
/// An optional sample reader replaces native place acquisition at the same
/// stage; its optional magnitude passes through the separate metadata reader.
/// None omits an entry and absent fields/source remain absent. The
/// returned attempted/calculated counts exclude blank/duplicate names and let
/// a facade deliver its own catalog warning before later pipeline stages.
pub(super) fn calculate_fixed_stars<B: EphemerisBackend + ?Sized>(
    calc: &mut Calculation,
    backend: &B,
    magnitude_reader: &mut StarMagnitudeReader<'_>,
    mut star_reader: Option<&mut SubjectStarReader<'_>>,
    projector: &mut Option<&mut super::preparation::LuminaryProjector<'_>>,
    raw_stars: bool,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
) -> crate::Result<(usize, usize)> {
    use std::collections::HashSet;
    let presents_warnings = producers
        .as_deref()
        .is_some_and(|producer| producer.presents_fixed_star_warnings());
    let native_catalog_warning = star_reader.is_none() && !presents_warnings;
    let mut seen: HashSet<String> = HashSet::new();
    let mut stars = Vec::new();
    let mut attempted = 0;
    for raw in calc.fixed_stars.clone() {
        let name = raw.trim().to_owned();
        let slug = name.to_ascii_lowercase().replace([' ', '-'], "_");
        if slug.is_empty() || !seen.insert(slug) {
            continue;
        }
        attempted += 1;
        let catalog_name = name.replace('_', " ");
        let request = position_request(calc, AstrologicalPoint::Regulus, BodyId(-1), None);
        let sample = if let Some(reader) = star_reader.as_deref_mut() {
            match reader(&name, &catalog_name, &request) {
                Ok(Some(mut star)) => {
                    if presents_warnings {
                        star.magnitude = magnitude_reader(&catalog_name, star.magnitude)?;
                    }
                    Some(star)
                }
                Ok(None) => None,
                Err(error) if presents_warnings => {
                    fixed_star_failure(producers, &name, &catalog_name, error)?;
                    None
                }
                Err(error) => return Err(error),
            }
        } else {
            match backend.star(&catalog_name, &request) {
                Ok(star) => {
                    // Metadata is acquired at this star's stage, after its native
                    // place and before point construction or the next star read.
                    let magnitude = magnitude_reader(&catalog_name, star.magnitude)?;
                    let star_identity = backend.data_identity();
                    if !star.source_is_requested
                        && star.source != crate::backend::EphemerisSource::Other
                    {
                        let warning = calc.warn_source_fallback(
                            &name,
                            -1,
                            &star_source_label(
                                star_identity.engine,
                                star_identity.requested_source,
                            ),
                            &star_source_label(star_identity.engine, star.source),
                        );
                        if let Some(warning) = warning {
                            super::preparation::notify_producer(
                                producers,
                                super::preparation::SubjectProducerEvent::Warning(warning),
                            )?;
                        }
                    }
                    Some(SubjectStarSample {
                        longitude: star.longitude,
                        latitude: Some(star.latitude),
                        speed: star.speed,
                        declination: Some(star.declination),
                        magnitude,
                        source: Some(star_source_label(star_identity.engine, star.source)),
                        precision_class: Some(star.precision_class.as_str().to_owned()),
                    })
                }
                Err(error) => {
                    if presents_warnings {
                        fixed_star_failure(producers, &name, &catalog_name, error)?;
                    } else {
                        warn!(target: "kerykeion_core::subjects::subject", "Could not calculate {name} ({catalog_name}) position: {error}");
                    }
                    None
                }
            }
        };
        if let Some(star) = sample {
            // The point carries the requested name; the catalog's
            // canonical name (`"Regulus,alLeo"`) is a lookup detail.
            let mut point =
                match point_from_degree(star.longitude, &name, PointType::AstrologicalPoint) {
                    Ok(p) => p,
                    Err(_) => continue,
                };
            point.speed = Some(star.speed);
            point.declination = star.declination;
            point.ecliptic_latitude = star.latitude;
            point.magnitude = star.magnitude;
            point.house = calc.house_for(point.abs_pos).ok();
            point.retrograde = Some(false);
            point.source = star.source;
            point.precision_class = star.precision_class;
            if raw_stars && let Some(project) = projector.as_deref_mut() {
                project(&super::preparation::LuminaryEvent::Star(Box::new(
                    point.clone(),
                )))?;
                super::preparation::register_model(
                    &mut calc.luminary_updates,
                    &format!("fixed_stars::{}", stars.len()),
                    true,
                );
            }
            stars.push(point);
        }
    }
    if native_catalog_warning && attempted > 0 && stars.len() < attempted {
        warn!(target: "kerykeion_core::subjects::subject",
            "Only {} of {attempted} requested fixed stars could be calculated; the rest are missing from the result. The fixed-star catalog file may be absent from the backend data path.",
            stars.len()
        );
    }
    let calculated = stars.len();
    calc.fixed_star_results = stars;
    Ok((attempted, calculated))
}

// ---------------------------------------------------------------------------
// Traced served-point provenance
// ---------------------------------------------------------------------------

/// Apply the backend trace harvest to served points.
///
/// Port of the traced-body block at the end of the pinned
/// `AstrologicalSubjectFactory` calculation (`if BACKEND_NAME ==
/// "libephemeris" and _trace_token is not None: trace_map =
/// ephe.get_trace_results()`): when the backend reports a trace map
/// ([`crate::backend::diagnostics::TraceService::trace_results`], the `get_trace_results` read end),
/// every traced native body id is resolved to its stored point through the
/// same id space the calculation used (standard ids, the `10000 + number`
/// TNO ids, `56` for White Moon/Selena). A stored point takes the trace
/// label verbatim as its `source` and the shared
/// [`precision_class_for_source_label`] grade as its `precision_class`;
/// only an exact `"LEB"` label additionally copies the advisory coverage
/// window (`precision_class`, window, review flag) onto the point, exactly
/// like the source's `if backend == "LEB"` arm.
///
/// Points absent from the map keep the per-position source labels recorded
/// at calculation time; unknown trace ids (the source's `body_{id}` names,
/// which resolve to no point) are skipped. A missing channel or empty trace map
/// leaves the points unchanged. Tracing labels results without selecting sources.
/// Fixed stars are untouched here — their single-label nested-trace scope
/// lives with the future adapter's scope-guard mechanics.
pub(super) fn apply_trace_provenance<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
) -> Result<Option<BTreeMap<i32, String>>> {
    let supplied = producers
        .as_deref_mut()
        .and_then(|producer| producer.trace_sources())
        .transpose()?;
    if let Some(rows) = supplied {
        if rows.is_empty() {
            return Ok(None);
        }
        apply_traced_points(
            backend,
            calc,
            rows.iter().map(|(id, label)| (id, label)),
            producers,
        )?;
        return Ok(Some(rows.into_iter().collect()));
    }
    let Some(trace) = backend.trace_results().filter(|trace| !trace.is_empty()) else {
        return Ok(None);
    };
    apply_traced_points(backend, calc, &trace, producers)?;
    Ok(Some(trace))
}

fn apply_traced_points<'a, B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    rows: impl IntoIterator<Item = (&'a i32, &'a String)>,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
) -> Result<()> {
    static ID_TO_KEY: OnceLock<HashMap<i32, String>> = OnceLock::new();
    let id_to_key = ID_TO_KEY.get_or_init(|| {
        STANDARD_PLANETS_ORDERED
            .into_iter()
            .chain(TNO_PLANETS_ORDERED.map(|(point, number)| (point, 10_000 + number)))
            .chain(std::iter::once((AstrologicalPoint::WhiteMoon, 56)))
            .map(|(point, id)| (id, point.key()))
            .collect()
    });
    for (body_id, label) in rows {
        let Some(key) = id_to_key.get(body_id) else {
            continue;
        };
        let Some(point) = calc.points.get_mut(key) else {
            continue;
        };
        point.source = Some(label.clone());
        point.precision_class = Some(precision_class_for_source_label(label).to_owned());
        if label == "LEB" {
            let supplied = producers
                .as_deref_mut()
                .and_then(|producer| producer.trace_coverage(*body_id, calc.julian_day));
            let coverage = match supplied {
                Some(result) => result?,
                None => backend.body_coverage(*body_id, calc.julian_day),
            };
            if let Some(window) = coverage {
                point.precision_class = Some(window.precision_class);
                point.ephemeris_coverage_start_jd = Some(window.jd_start);
                point.ephemeris_coverage_end_jd = Some(window.jd_end);
                point.source_reviewed = Some(window.reviewed);
            }
        }
    }
    Ok(())
}

/// Borrow the same harvested trace in the reference logger's row order.
pub(super) fn trace_rows<'a>(
    calc: &'a Calculation,
    trace: &'a std::collections::BTreeMap<i32, String>,
) -> impl Iterator<Item = (&'a str, f64, &'a str)> + 'a {
    STANDARD_PLANETS_ORDERED
        .into_iter()
        .chain(std::iter::once((AstrologicalPoint::WhiteMoon, 56)))
        .chain(TNO_PLANETS_ORDERED.map(|(point, number)| (point, 10_000 + number)))
        .filter_map(move |(point, body)| {
            let label = trace.get(&body)?;
            let longitude = calc.points.get(&point.key())?.abs_pos;
            Some((point.as_str(), longitude, label.as_str()))
        })
}

/// Detach metadata only, in the actual ordinary producer's store order.
/// No coordinates, enrichment, stars or caller objects are reconstructed.
/// Old non-model routes fall back to their existing calculated-point order;
/// their default producer hook remains a no-op. Unlabelled geometry is absent.
pub(super) fn completed_point_metadata(
    calc: &Calculation,
) -> Vec<super::preparation::PointMetadata> {
    let keys = if calc.ordinary_models {
        calc.luminary_updates
            .iter()
            .map(|(key, _)| key.clone())
            .collect::<Vec<_>>()
    } else {
        calc.calculated.iter().map(|point| point.key()).collect()
    };
    keys.into_iter()
        .filter_map(|key| {
            let point = calc.points.get(&key)?;
            Some(super::preparation::PointMetadata {
                key,
                source: point.source.clone()?,
                precision_class: point.precision_class.clone(),
                ephemeris_coverage_start_jd: point.ephemeris_coverage_start_jd,
                ephemeris_coverage_end_jd: point.ephemeris_coverage_end_jd,
                source_reviewed: point.source_reviewed,
            })
        })
        .collect()
}

/// Re-inherit derived-point provenance from the traced primaries.
///
/// The source harvests the trace map before its antipode/Lot provenance
/// loops, so derived points inherit traced classes and windows. This port
/// computes Lots and opposite points with provisional provenance first and
/// re-runs the inheritance here, after [`apply_trace_provenance`]: on a
/// channel-less backend the harvest is a no-op and the refresh recomputes
/// identical values.
pub(super) fn refresh_derived_provenance(
    calc: &mut Calculation,
    producer: Option<&dyn super::preparation::SubjectProducer>,
) {
    let pairs = opposite_pairs();
    for (name, _) in OPPOSITE_PAIRS_ORDERED {
        let key = name.key();
        if calc.get(&key).is_none() {
            continue;
        }
        let primary_key = pairs[&name].primary.key();
        let Some(primary) = calc.get(&primary_key).cloned() else {
            continue;
        };
        if let Some(derived) = calc.points.get_mut(&key) {
            inherit_antipode_provenance(derived, &primary);
        }
    }
    for definition in lot_definitions(producer) {
        let key = definition.name.key();
        if calc.get(&key).is_none() {
            continue;
        }
        let keys: Vec<_> = definition
            .required
            .iter()
            .map(|point| point.key())
            .collect();
        let primaries: Vec<ChartPoint> = keys.iter().filter_map(|k| calc.get(k).cloned()).collect();
        let refs: Vec<&ChartPoint> = primaries.iter().collect();
        if let Some(part) = calc.points.get_mut(&key) {
            inherit_lot_provenance(part, &refs);
        }
    }
}
