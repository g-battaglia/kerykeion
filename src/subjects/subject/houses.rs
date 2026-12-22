//! House rings and angular points, including explicit polar fallback.
use super::points::star_source_label;
use super::workspace::Calculation;
use crate::backend::{EphemerisBackend, HouseRequest, PolarStrategy};
use crate::foundation::angles::point_from_degree;
use crate::foundation::enums::HouseName;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::points::PointType;
use crate::foundation::systems::Perspective;

// ---------------------------------------------------------------------------
// Houses
// ---------------------------------------------------------------------------

/// Cast the house ring and build cusps plus Ascendant/Medium Coeli.
///
/// The requested identifier is kept on the subject (relocation and returns
/// feed it back in); what the cusps came from is answered by
/// [`crate::foundation::models::Subject::effective_house_system`]. Ascendant and MC are always stored
/// (opposite points and Arabic Parts need them) but reported active only
/// when requested.
///
/// Port of `AstrologicalSubjectFactory._calculate_houses` (the `houses_ex2`
/// speeds arm): cusp and angle `speed` values are the diurnal-rotation rates
/// from the ring. Only the four angular cusps (1st/ASC, 4th/IC, 7th/DSC,
/// 10th/MC) carry a physically meaningful diurnal speed; intermediate-cusp
/// speeds are a house-system construction artefact the two ephemeris
/// backends disagree on by several deg/day, and are still exposed like the
/// source exposes them. The angle-house identities and the coincident-cusp
/// groups are read off the same ring (Descendant/Imum Coeli collect theirs
/// at the opposite-points stage; the group list is recomputed by
/// [`crate::foundation::angles::coincident_cusp_groups`] at assembly over the stored cusps).
pub(super) fn calculate_houses<B: EphemerisBackend + ?Sized>(
    backend: &B,
    calc: &mut Calculation,
    projector: &mut Option<&mut super::preparation::LuminaryProjector<'_>>,
    mut mapping: Option<&mut super::preparation::SubjectMappingProjector<'_>>,
    producers: &mut Option<&mut dyn super::preparation::SubjectProducer>,
) -> Result<()> {
    let topo = (calc.lng, calc.lat, calc.altitude.unwrap_or(0.0));
    let request = HouseRequest {
        julian_day: calc.julian_day,
        latitude: calc.lat,
        longitude: calc.lng,
        system: calc.houses_system,
        zodiac: calc.zodiac,
        sidereal: calc.config.sidereal_mode,
        custom_ayanamsa_t0: calc.config.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: calc.config.custom_ayanamsa_ayan_t0,
        perspective: calc.perspective,
        observer: (calc.perspective == Perspective::Topocentric).then_some(topo),
        context: calc.name.clone(),
        polar_strategy: PolarStrategy::SubstituteSystem,
    };
    let supplied = match producers.as_deref_mut() {
        Some(producer) => producer.houses(&request)?,
        None => None,
    };
    let ring = match supplied {
        Some(ring) => ring,
        None => backend.houses(&request).map_err(|error| match error {
            KerykeionError::InvalidValue(_)
            | KerykeionError::MissingIndex(_)
            | KerykeionError::Callback(_) => {
                super::preparation::planet_reader::required_typed_error(
                    "houses",
                    calc.julian_day,
                    error,
                )
            }
            _ => KerykeionError::RequiredCalculationFailed {
                point: "houses".to_owned(),
                julian_day: calc.julian_day,
                detail: error.to_string(),
            },
        })?,
    };
    calc.set_cusps(ring.cusps);
    calc.vertex_longitude = ring.vertex;
    if let Some(fallback) = ring.polar_fallback {
        calc.fallbacks.push(fallback.clone());
        super::preparation::notify_producer(
            producers,
            super::preparation::SubjectProducerEvent::Polar(fallback),
        )?;
    }
    // When native source metadata is known, a
    // file-backed request served analytically is a real substitution. The
    // ring is still kept (houses are always computable); the fallback is
    // recorded structurally under the `houses` pseudo-point (body id `-2`:
    // positions use real ids, fixed stars use `-1`).
    if !ring.source_is_requested && ring.source != crate::backend::EphemerisSource::Other {
        let identity = backend.data_identity();
        let warning = calc.warn_source_fallback(
            "houses",
            -2,
            &star_source_label(identity.engine, identity.requested_source),
            &star_source_label(identity.engine, ring.source),
        );
        if let Some(warning) = warning {
            super::preparation::notify_producer(
                producers,
                super::preparation::SubjectProducerEvent::Warning(warning),
            )?;
        }
    }

    if let Some(project) = mapping.as_deref_mut() {
        project(&super::preparation::SubjectMappingEvent::HouseRing(
            ring.coincident_cusps.clone(),
        ))?;
    }
    for (i, house) in HouseName::ORDERED.iter().enumerate() {
        let mut cusp = point_from_degree(ring.cusps[i], house.as_str(), PointType::House)?;
        cusp.speed = Some(ring.cusp_speeds[i]);
        super::points::store_model(calc, cusp, projector)?;
    }

    if let Some(project) = mapping {
        project(&super::preparation::SubjectMappingEvent::HouseNames)?;
    }

    let identities: std::collections::HashMap<String, HouseName> = ring
        .angle_houses
        .iter()
        .map(|(k, h)| (k.clone(), *h))
        .collect();
    calc.angle_houses = ring.angle_houses.clone();

    let mut asc = point_from_degree(ring.ascendant, "Ascendant", PointType::AstrologicalPoint)?;
    asc.speed = Some(ring.ascendant_speed);
    asc.retrograde = Some(false);
    asc.house = identities
        .get("ascendant")
        .copied()
        .or_else(|| calc.house_for(asc.abs_pos).ok());
    super::points::store_model(calc, asc, projector)?;

    let mut mc = point_from_degree(
        ring.medium_coeli,
        "Medium_Coeli",
        PointType::AstrologicalPoint,
    )?;
    mc.speed = Some(ring.medium_coeli_speed);
    mc.retrograde = Some(false);
    mc.house = identities
        .get("medium_coeli")
        .copied()
        .or_else(|| calc.house_for(mc.abs_pos).ok());
    super::points::store_model(calc, mc, projector)?;

    Ok(())
}
