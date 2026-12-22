//! Typed occultation admission, search orchestration and model projection.
use super::{
    BodyId, KerykeionError, MAX_COUNT, OCCULTABLE_BODIES, Occultation, OccultationEphemeris,
    OccultationType, OccultedBody, Result, occultable_names_list, validate_julian_day,
};
use crate::foundation::angles::{validate_latitude, validate_longitude_strict};

pub(super) fn resolve(target: &OccultedBody) -> Result<(i32, String)> {
    resolve_using(target, &|name| {
        crate::configuration::settings::STANDARD_PLANETS_ORDERED
            .iter()
            .find(|(point, _)| point.as_str() == name)
            .map(|(_, id)| *id)
    })
}
pub(super) fn resolve_using(
    target: &OccultedBody,
    lookup: &dyn Fn(&str) -> Option<i32>,
) -> Result<(i32, String)> {
    let invalid = |message| KerykeionError::InvalidConfiguration(message);
    match target {
        OccultedBody::Name(name) => {
            let id = lookup(name).ok_or_else(|| invalid(format!(
                "Unknown planet name for occultation search: {}. Valid names: {}.",
                crate::foundation::utilities::python_repr_str(name), occultable_names_list())))?;
            if !OCCULTABLE_BODIES.iter().any(|(candidate, _)| candidate == name) {
                return Err(invalid(format!(
                    "{} is not a physically occultable body (it is a calculated point). Occultation search accepts: {}.",
                    crate::foundation::utilities::python_repr_str(name), occultable_names_list())));
            }
            Ok((id, name.clone()))
        }
        OccultedBody::Id(id) => OCCULTABLE_BODIES.iter().find(|(_, candidate)| candidate == id)
            .map(|(name, _)| (*id, (*name).into()))
            .ok_or_else(|| invalid(format!("Swiss Ephemeris body ID {id} is not a physically occultable body. Occultation search accepts IDs for: {}.", occultable_names_list()))),
        OccultedBody::InvalidId(id) => Err(invalid(format!("Swiss Ephemeris body ID {id} is not a physically occultable body. Occultation search accepts IDs for: {}.", occultable_names_list()))),
        OccultedBody::InvalidType(name) => Err(KerykeionError::InvalidType(format!(
            "planet_id must be a Swiss Ephemeris body number (int) or a planet name (str), got {name}."))),
    }
}

pub(super) fn ensure(count: i64) -> Result<usize> {
    if count < 0 {
        return Err(KerykeionError::value_error("count must be non-negative"));
    }
    if count > i64::from(MAX_COUNT) {
        return Err(KerykeionError::value_error(format!(
            "count too large (> {MAX_COUNT} events per search). Request fewer events per search."
        )));
    }
    Ok(count as usize)
}

pub(super) fn failure(kind: &str, jd: f64, cause: KerykeionError) -> KerykeionError {
    KerykeionError::ApplicationWithCause {
        message: format!(
            "{kind} occultation search failed at JD {jd:.5}: {cause}. This usually means the search reached a date outside the available ephemeris range; use a julian_day/count combination covered by the installed ephemeris data."
        ),
        cause: Box::new(cause),
    }
}

pub(super) fn search<E: OccultationEphemeris + ?Sized>(
    provider: &E,
    jd: f64,
    target: &OccultedBody,
    count: i64,
    site: Option<(f64, f64)>,
) -> Result<Vec<Occultation>> {
    search_with_context(provider, jd, target, count, site, &|| Ok(()))
}

pub(super) fn search_with_context<E: OccultationEphemeris + ?Sized>(
    provider: &E,
    jd: f64,
    target: &OccultedBody,
    count: i64,
    site: Option<(f64, f64)>,
    configure: &dyn Fn() -> Result<()>,
) -> Result<Vec<Occultation>> {
    validate_julian_day(jd).map_err(|error| match error {
        KerykeionError::InvalidConfiguration(message) => KerykeionError::value_error(message),
        other => other,
    })?;
    let count = ensure(count)?;
    if let Some((latitude, longitude)) = site {
        validate_latitude(latitude)?;
        validate_longitude_strict(longitude)?;
    }
    let (body, canonical_name) = provider.resolve_body(target)?;
    let body = BodyId(body);
    let name = provider.body_name(body, &canonical_name)?;
    configure()?;
    let mut result = Vec::with_capacity(count);
    let mut cursor = jd;
    for _ in 0..count {
        let next = match site {
            Some((latitude, longitude)) => provider.next_local(cursor, body, latitude, longitude),
            None => provider.next_global(cursor, body),
        };
        let next = next.map_err(|error| {
            if provider.wrap_search_error() {
                failure(
                    if site.is_some() { "Local" } else { "Global" },
                    cursor,
                    error,
                )
            } else {
                error
            }
        })?;
        let Some(next) = next else { break };
        if next.time_maximum_jd == 0.0 {
            break;
        }
        let maximum = next.time_maximum_jd;
        let datestamp = provider.iso_utc(maximum)?;
        result.push(Occultation {
            planet_name: name.clone(),
            occultation_type: OccultationType::classify(next.kind).as_str().into(),
            maximum_jd: maximum,
            datestamp,
        });
        cursor = maximum + 1.0;
    }
    Ok(result)
}
