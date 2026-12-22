//! Dignities, nakshatras, diurnal sectors, local sky and nutation.
use super::preparation::record_luminary_update;
use super::request::EnrichmentOptions;
use super::workspace::Calculation;
use crate::analysis::dignities::calculate_for_point;
use crate::analysis::vedic::try_calculate_nakshatra;
use crate::backend::{
    EphemerisBackend, GauquelinRingRequest, GauquelinSectorRequest, HorizontalRequest,
    SiderealModeWithParams, TimeAngleService,
};
use crate::configuration::settings::standard_body_id;
use crate::foundation::angles::normalize_degree;
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::Result;
use crate::foundation::models::PolarHouseFallback;
use crate::foundation::numbers::round_half_even;
use crate::foundation::systems::Perspective;
use log::warn;

// ---------------------------------------------------------------------------
// Optional point enrichment: dignities and nakshatras
// ---------------------------------------------------------------------------

/// Compute Ptolemaic essential dignities for the classical planets.
///
/// Mirrors the source `if config.calculate_dignities` block: every stored
/// point is read through the dignity tables, and only classical planets
/// (whose reading is `Some`) receive the five dignity fields. Fixed stars
/// are excluded — rulership is undefined for them. The pin batches the same
/// values through one `model_copy` per point (a performance shape); the
/// in-place writes here produce identical fields.
///
/// Errors from a classical nonfinite degree propagate from the shared checked
/// dignity factory; ordinary calculated positions remain finite.
pub(super) fn enrich_dignities(calc: &mut Calculation, requested: bool) -> Result<()> {
    if !requested {
        return Ok(());
    }
    for point in calc.points.values_mut() {
        let reading = calculate_for_point(
            &point.name,
            point.sign,
            point.element,
            point.position,
            calc.is_diurnal,
        )?;
        if reading.dignity.is_none() {
            continue;
        }
        point.decan_number = reading.decan_number.map(i64::from);
        point.decan_ruler = reading.decan_ruler.map(str::to_owned);
        point.term_ruler = reading.term_ruler.map(str::to_owned);
        point.essential_dignity = reading.dignity.map(str::to_owned);
        point.dignity_score = reading.score.map(i64::from);
        for (field, value) in [
            ("decan_number", serde_json::json!(reading.decan_number)),
            ("decan_ruler", serde_json::json!(reading.decan_ruler)),
            ("term_ruler", serde_json::json!(reading.term_ruler)),
            ("essential_dignity", serde_json::json!(reading.dignity)),
            ("dignity_score", serde_json::json!(reading.score)),
        ] {
            record_luminary_update(&mut calc.luminary_updates, &point.name, field, value);
        }
    }
    Ok(())
}

/// Apply the requested mansion division to ordinary points and fixed stars.
/// The backend supplies only the selected ayanamsa, in degrees. Metadata is
/// reset before the option gate, and rotation never changes chart positions.
/// A supplied public table is borrowed from the request-local producer; absent
/// configuration retains the canonical Core table. Backend, table and diagnostic
/// delivery failures propagate before subsequent point writes.
pub(super) fn enrich_nakshatras<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    data: &EnrichmentOptions,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
) -> Result<()> {
    use crate::analysis::vedic::enrichment::Diagnostic;
    calc.nakshatra_ayanamsa = None;
    calc.nakshatra_ayanamsa_value = None;
    if !data.calculate_nakshatra {
        return Ok(());
    }
    let (offset, diagnostic) = if calc.zodiac == ZodiacType::Sidereal {
        (
            0.0,
            Diagnostic::Sidereal {
                mode: calc.config.sidereal_mode,
            },
        )
    } else if let Some(mode) = data.nakshatra_ayanamsa {
        let offset = backend.ayanamsa(
            calc.julian_day,
            SiderealModeWithParams {
                mode,
                custom_t0: calc.config.custom_ayanamsa_t0,
                custom_ayan_t0: calc.config.custom_ayanamsa_ayan_t0,
            },
        )?;
        calc.nakshatra_ayanamsa = Some(mode);
        calc.nakshatra_ayanamsa_value = Some(offset);
        (
            offset,
            Diagnostic::Selected {
                mode,
                zodiac: calc.zodiac,
                offset,
            },
        )
    } else {
        (
            0.0,
            Diagnostic::Legacy {
                zodiac: calc.zodiac,
            },
        )
    };
    if let Some(producer) = producers.as_deref_mut() {
        producer.nakshatra_diagnostic(&diagnostic)?;
    } else {
        diagnostic.emit();
    }
    let table = producers
        .as_deref()
        .and_then(|producer| producer.nakshatra_table());
    for point in calc
        .points
        .values_mut()
        .chain(calc.fixed_star_results.iter_mut())
    {
        let rotated = (point.abs_pos - offset) % 360.0;
        let longitude = if rotated == 0.0 {
            0.0
        } else if rotated < 0.0 {
            rotated + 360.0
        } else {
            rotated
        };
        let (name, number, pada, lord) = if let Some(table) = table {
            let reading = crate::analysis::vedic::calculate_nakshatra_with_table(longitude, table)?;
            (reading.name, reading.number, reading.pada, reading.lord)
        } else {
            let reading = try_calculate_nakshatra(longitude)?;
            (reading.name, reading.number, reading.pada, reading.lord)
        };
        point.nakshatra = Some(name.to_owned());
        point.nakshatra_number = Some(i64::from(number));
        point.nakshatra_pada = Some(i64::from(pada));
        point.nakshatra_lord = Some(lord.to_owned());
        for (field, value) in [
            ("nakshatra", serde_json::json!(name)),
            ("nakshatra_number", serde_json::json!(number)),
            ("nakshatra_pada", serde_json::json!(pada)),
            ("nakshatra_lord", serde_json::json!(lord)),
        ] {
            record_luminary_update(&mut calc.luminary_updates, &point.name, field, value);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Gauquelin and local-space enrichment
// ---------------------------------------------------------------------------

/// True Gauquelin sector (1–36, fractional) of an on-ecliptic longitude.
///
/// Port of `_gauquelin_sector_from_cusps` in
/// `kerykeion.astrological_subject.factory`: `cusps` are the 36
/// sector-boundary longitudes from the `"G"` houses call, numbered
/// diurnally from the Ascendant, running clockwise (decreasing
/// longitude), so cusp `i` opens sector `i + 1`. A point sitting on a cusp
/// (within 1e-4°) snaps to that cusp's sector opening — the axes ARE
/// cusps up to rounding, so the Ascendant reads exactly 1.0 — otherwise a
/// point at fractional position within sector `i`'s clockwise arc reads
/// `i + 1 + fraction`. All modular arithmetic is Euclidean (`rem_euclid`),
/// matching Python's floor `%` on the positive divisor 360.
pub(super) fn gauquelin_sector_from_cusps(longitude: f64, cusps: &[f64; 36]) -> Option<f64> {
    for (i, cusp) in cusps.iter().enumerate() {
        if ((longitude - cusp + 180.0).rem_euclid(360.0) - 180.0).abs() < 1e-4 {
            return Some(f64::from(i as u32 + 1));
        }
    }
    for (i, start) in cusps.iter().enumerate() {
        let end = cusps[(i + 1) % 36];
        // The cusps decrease, so the arc is measured clockwise.
        let span = (start - end).rem_euclid(360.0);
        if span == 0.0 {
            continue;
        }
        let offset = (start - longitude).rem_euclid(360.0);
        if offset < span {
            return Some(f64::from(i as u32 + 1) + offset / span);
        }
    }
    None
}

/// Compute Gauquelin sectors for every point and fixed star, plus the
/// 36-sector cusp ring (source `calculate_gauquelin` block).
///
/// Gauquelin sectors describe a body's GEOCENTRIC diurnal-rotation
/// position, so non-Earth-centred charts skip silently — a sector computed
/// off a heliocentric `abs_pos` would be a wrong-frame phantom. The ring
/// is fetched first (same sidereal/topocentric handling as the main houses
/// call, so sidereal charts get sidereal cusps); bodies with a native
/// engine id go through [`crate::backend::ObserverService::gauquelin_sector`],
/// everything else (axes, nodes, lots, TNOs, stars) interpolates within
/// the real cusps, degrading to the uniform 10°-from-Ascendant ecliptic
/// approximation only when the cusps are unavailable (correct at the
/// equator). Inside the polar circle the sector call runs at the fallback
/// latitude recorded on the ring so the numbers fit the public ring, and
/// the fallback record is rescoped onto the Gauquelin products (the
/// chart's own cusps/angles come from the main houses call and are
/// identical with Gauquelin switched off).
///
/// Backend failures degrade along the same ladder as the source (sector
/// call → cusp interpolation → uniform approximation) with a log line;
/// an explicitly requested typed enrichment never aborts the subject. The
/// additive producer transports raw callback errors under its separate narrow
/// handler; handler/declaration failures still propagate without normalization.
/// Coordinate-presence gates (`lng`/`lat is not None`) have no counterpart:
/// latitude/longitude are non-optional at parse time here.
pub(super) fn enrich_gauquelin<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    data: &EnrichmentOptions,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
) -> Result<()> {
    calc.gauquelin_sector_cusps = None;
    if !data.calculate_gauquelin || !calc.perspective.is_earth_centred() {
        return Ok(());
    }
    let altitude_m = calc.altitude.unwrap_or(0.0);
    let mut geopos = (calc.lng, calc.lat, altitude_m);
    let observer = (calc.perspective == Perspective::Topocentric).then_some(geopos);
    let mut cusps: Option<[f64; 36]> = None;
    let mut polar = None;
    match backend.gauquelin_ring(&GauquelinRingRequest {
        julian_day: calc.julian_day,
        latitude: calc.lat,
        longitude: calc.lng,
        zodiac: calc.zodiac,
        sidereal: calc.config.sidereal_mode,
        custom_ayanamsa_t0: calc.config.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: calc.config.custom_ayanamsa_ayan_t0,
        perspective: calc.perspective,
        observer,
        context: calc.name.clone(),
    }) {
        Ok(ring) => {
            if let Some(record) = ring.polar_fallback {
                // Rescoped before it is filed: the backend describes what
                // ITS call produced, but only the 36-sector ring is kept
                // from this one.
                calc.fallbacks.push(PolarHouseFallback {
                    affects: vec![
                        "gauquelin_sector_cusps".to_owned(),
                        "gauquelin_sectors".to_owned(),
                    ],
                    message: format!(
                        "The Gauquelin 36-sector ring has no equivalent at every latitude, so it was computed at {:.4}°, just inside the polar limit, instead of {:.4}°. The sector ring and the per-body sector numbers are approximate; this chart's house cusps, its angles, the planetary positions and the persisted latitude all keep the real value.",
                        record.used_latitude, record.latitude,
                    ),
                    ..record
                });
                polar = calc.fallbacks.last().cloned();
                geopos.1 = calc
                    .fallbacks
                    .last()
                    .expect("record just pushed")
                    .used_latitude;
            }
            // The public ring is also the interpolation grid in 6.1.1. Rounding
            // only after interpolation can change the last sector digit. Keep
            // the unrounded engine values for the producer event below.
            let published = ring.cusps.map(|cusp| round_half_even(cusp, 4));
            calc.gauquelin_sector_cusps = Some(published.to_vec());
            super::preparation::notify_producer(
                producers,
                super::preparation::SubjectProducerEvent::Gauquelin {
                    cusps: ring.cusps.to_vec(),
                    polar,
                },
            )?;
            cusps = Some(published);
        }
        Err(e) => {
            warn!(target: "kerykeion_core::subjects::subject", "Could not compute Gauquelin sector cusps: {e}")
        }
    }

    // The uniform approximation measures from the Ascendant.
    let asc_abs = calc
        .get("ascendant")
        .map(|point| point.abs_pos)
        .unwrap_or(0.0);
    let updates = &mut calc.luminary_updates;
    for (record_key, point) in calc
        .points
        .iter_mut()
        .map(|(key, point)| (key.clone(), point))
        .chain(
            calc.fixed_star_results
                .iter_mut()
                .enumerate()
                .map(|(index, point)| (format!("fixed_stars::{index}"), point)),
        )
    {
        let mut sector: Option<f64> = None;
        if let Some(name) = point.point_name()
            && let Some(id) = standard_body_id(name)
        {
            match backend.gauquelin_sector(&GauquelinSectorRequest {
                julian_day: calc.julian_day,
                body: id,
                point: name,
                observer: geopos,
            }) {
                Ok(value) => sector = Some(value),
                Err(e) => warn!(target: "kerykeion_core::subjects::subject",
                    "Could not compute Gauquelin sector for {}: {e}; falling back to the cusp ring",
                    point.name,
                ),
            }
        }
        if sector.is_none() {
            sector = cusps
                .as_ref()
                .and_then(|ring| gauquelin_sector_from_cusps(point.abs_pos, ring));
        }
        if sector.is_none() {
            warn!(target: "kerykeion_core::subjects::subject",
                "Gauquelin sector for {:?} via uniform ecliptic approximation (no body id and no cusps); not the true diurnal sector.",
                point.name,
            );
            let diff = (asc_abs - point.abs_pos).rem_euclid(360.0);
            let mut uniform = diff / 10.0 + 1.0;
            if uniform >= 37.0 {
                uniform -= 36.0;
            }
            sector = Some(uniform);
        }
        point.gauquelin_sector = sector.map(|value| round_half_even(value, 4));
        record_luminary_update(
            updates,
            &record_key,
            "gauquelin_sector",
            serde_json::json!(point.gauquelin_sector),
        );
    }
    Ok(())
}

/// Compute local-space azimuth/altitude for every point and fixed star
/// (source `calculate_local_space` block).
///
/// `azalt(ECL2HOR)` is a geocentric-observer horizon transform, so
/// non-Earth-centred charts skip silently. It expects TROPICAL
/// ecliptic-of-date longitudes, so sidereal longitudes shift back by the
/// chart ayanamsa first (a sidereal longitude describes a point ~24° away
/// from the physical body); latitude is used unchanged. A sidereal chart
/// without a computed ayanamsa value skips with a log line. Per-point
/// backend failures skip that point with a log line, like the source
/// (warn here, debug there — the skip shape is the same).
/// Supplied requests may read the offset already published by their normal
/// ayanamsa stage; metadata admission errors propagate without recalculation.
pub(super) fn enrich_local_space<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    data: &EnrichmentOptions,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
) -> Result<()> {
    let updates = &mut calc.luminary_updates;
    if !data.calculate_local_space || !calc.perspective.is_earth_centred() {
        return Ok(());
    }
    let ayanamsa = if calc.zodiac == ZodiacType::Sidereal {
        let value = match calc.ayanamsa_value {
            Some(value) => Some(value),
            None => match producers.as_deref_mut() {
                Some(producer) => producer.local_space_ayanamsa()?,
                None => None,
            },
        };
        match value {
            Some(value) => value,
            None => {
                warn!(target: "kerykeion_core::subjects::subject", "Skipping local space: sidereal chart without a computed ayanamsa value");
                return Ok(());
            }
        }
    } else {
        0.0
    };
    let observer = (calc.lng, calc.lat, calc.altitude.unwrap_or(0.0));
    for (record_key, point) in calc
        .points
        .iter_mut()
        .map(|(key, point)| (key.clone(), point))
        .chain(
            calc.fixed_star_results
                .iter_mut()
                .enumerate()
                .map(|(index, point)| (format!("fixed_stars::{index}"), point)),
        )
    {
        let request = HorizontalRequest {
            julian_day: calc.julian_day,
            tropical_longitude: normalize_degree(point.abs_pos + ayanamsa),
            ecliptic_latitude: point.ecliptic_latitude.unwrap_or(0.0),
            observer,
        };
        let position = match producers.as_deref_mut() {
            Some(producer) => producer.horizontal(&request),
            None => Ok(None),
        }
        .and_then(|supplied| match supplied {
            Some(position) => Ok(position),
            None => backend.horizontal(&request),
        });
        match position {
            Ok(position) => {
                point.azimuth = Some(round_half_even(position.azimuth, 4));
                record_luminary_update(
                    updates,
                    &record_key,
                    "azimuth",
                    serde_json::json!(point.azimuth),
                );
                point.altitude_above_horizon = Some(round_half_even(position.altitude, 4));
                record_luminary_update(
                    updates,
                    &record_key,
                    "altitude_above_horizon",
                    serde_json::json!(point.altitude_above_horizon),
                );
            }
            Err(e) => {
                warn!(target: "kerykeion_core::subjects::subject", "Could not compute local space for {}: {e}", point.name)
            }
        }
    }
    Ok(())
}

/// Flag out-of-bounds points against the true obliquity of the date.
///
/// Port of the source out-of-bounds block (`factory.py`, v6.0): a point is
/// out of bounds when `|declination|` exceeds the true (apparent) obliquity
/// of the ecliptic at the chart's Julian day — the obliquity varies over
/// millennia (22.1–24.5°), so the engine value is used, never a constant.
/// OOB is a geocentric/topocentric concept (a declination beyond the Sun's
/// maximum in Earth's equatorial frame), so only the Earth-centred triple
/// (the pin's `_GEOCENTRIC_OOB_PERSPECTIVES`, here
/// [`Perspective::is_earth_centred`](crate::foundation::systems::Perspective::is_earth_centred))
/// qualifies; other frames skip silently. Every stored point and fixed star
/// with a known declination is flagged — houses and axes carry no
/// declination and keep `None`, like the pin's `declination is not None`
/// guard. A failed obliquity call warns and leaves every flag unset, like
/// the pin's try/except. Non-finite declinations compare false (`NaN >
/// x` is false on both sides), so they read `Some(false)` exactly like the
/// pin's `abs(nan) > obliquity`.
pub(super) fn enrich_out_of_bounds<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
) {
    if !calc.perspective.is_earth_centred() {
        return;
    }
    let obliquity = match backend.true_obliquity(calc.julian_day) {
        Ok(value) => value,
        Err(e) => {
            warn!(target: "kerykeion_core::subjects::subject", "Could not compute obliquity for OOB detection: {e}");
            return;
        }
    };
    apply_out_of_bounds(calc, obliquity);
}

/// Apply existing declination comparisons and update ordering to admitted words.
fn apply_out_of_bounds(calc: &mut Calculation, obliquity: f64) {
    let updates = &mut calc.luminary_updates;
    for (record_key, point) in calc
        .points
        .iter_mut()
        .map(|(key, point)| (key.clone(), point))
        .chain(
            calc.fixed_star_results
                .iter_mut()
                .enumerate()
                .map(|(index, point)| (format!("fixed_stars::{index}"), point)),
        )
    {
        if let Some(declination) = point.declination {
            point.is_out_of_bounds = Some(declination.abs() > obliquity);
            record_luminary_update(
                updates,
                &record_key,
                "is_out_of_bounds",
                serde_json::json!(point.is_out_of_bounds),
            );
        }
    }
}

/// Read the nutation/obliquity words for the chart moment.
///
/// Port of the source `calculate_nutation` block (`factory.py`, v6.0): with
/// the toggle on, the subject carries the four ECL_NUT words (true
/// obliquity, mean obliquity, nutation in longitude Δψ, nutation in
/// obliquity Δε) through [`TimeAngleService::ecliptic_nutation`]. There is
/// no perspective gate — the pin recomputes the words when the
/// out-of-bounds block did not fetch them (non-geocentric charts), and a
/// fresh call here returns the same pure function of the Julian day, so no
/// reuse plumbing is observable. A backend failure warns with the pin's
/// text and leaves `nutation` unset, like the pin's try/except.
///
/// Generic over [`TimeAngleService`] rather than the full backend so the
/// word mapping stays hermetically pinnable without a whole ephemeris.
pub(super) fn enrich_nutation<T: TimeAngleService + ?Sized>(
    time_angles: &T,
    calc: &mut Calculation,
    data: &EnrichmentOptions,
) {
    if !data.calculate_nutation {
        return;
    }
    match time_angles.ecliptic_nutation(calc.julian_day) {
        Ok(nutation) => calc.nutation = Some(nutation),
        Err(e) => {
            warn!(target: "kerykeion_core::subjects::subject", "Could not compute nutation parameters: {e}")
        }
    }
}

/// Acquire native obliquity and an optional cache for the additive producer flow.
/// Scalar-only engines retain their existing reader and explicit absent cache.
/// A native four-word owner can reuse its acquisition at the later model stage;
/// errors log and omit OOB annotation, as in the existing scalar path.
pub(super) fn out_of_bounds_nutation_cache<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
) -> Option<crate::foundation::models::NutationObliquity> {
    if !calc.perspective.is_earth_centred() {
        return None;
    }
    match backend.obliquity_with_nutation_cache(calc.julian_day) {
        Ok((obliquity, cache)) => {
            apply_out_of_bounds(calc, obliquity);
            cache
        }
        Err(error) => {
            warn!(target: "kerykeion_core::subjects::subject", "Could not compute obliquity for OOB detection: {error}");
            None
        }
    }
}

/// Finish actual native nutation after copies through the raw model handler.
/// Import capture precedes acquisition; an available OOB cache avoids rereading.
/// Native error projection remains distinct from raw provider/coverage protocols.
pub(super) fn enrich_nutation_producing<T: TimeAngleService + ?Sized>(
    backend: &T,
    calc: &mut Calculation,
    cache: Option<crate::foundation::models::NutationObliquity>,
    producer: &mut dyn super::preparation::SubjectProducer,
) -> Result<()> {
    if !producer.nutation_requested()? {
        return Ok(());
    }
    producer.event(&super::preparation::SubjectProducerEvent::NutationBegin)?;
    let result = match cache {
        Some(words) => Ok(words),
        None => backend.ecliptic_nutation(calc.julian_day),
    };
    match result {
        Ok(words) => {
            calc.nutation = Some(words.clone());
            producer.event(&super::preparation::SubjectProducerEvent::Nutation(words))
        }
        Err(error) => producer.event(&super::preparation::SubjectProducerEvent::NutationFailed(
            error.to_string(),
        )),
    }
}
