//! Public provenance policy at CLI native-subject acquisition boundaries.
//!
//! The Python facade exposes point provenance for LibEphemeris.
//! Apply the same policy only to freshly calculated CLI results, before JSON,
//! context, XML or derived-chart presentation. Stored user models must not pass
//! through this projection. Core/SDK models, source selection, fallback warnings
//! and numerical fields keep their native contracts; no calculation is repeated.

use kerykeion_core::{
    backend::{EngineId, EphemerisBackend, PositionService},
    foundation::{
        models::{ChartPoint, PolarHouseFallback, Subject},
        points::AstrologicalPoint,
    },
    techniques::{
        ephemeris::{EphemerisRequest, EphemerisSample},
        progressions::{ProgressionOptions, SecondaryProgressionsResult},
    },
};

/// Remove just the five fields when the subject has no provenance channel.
/// In particular, neither requested/served-source warnings nor positions change.
fn clear_point_provenance(point: &mut ChartPoint) {
    point.source = None;
    point.precision_class = None;
    point.ephemeris_coverage_start_jd = None;
    point.ephemeris_coverage_end_jd = None;
    point.source_reviewed = None;
}

/// Project one freshly calculated dated/base subject without copying its body.
/// House cusps and other subject metadata are not producer point provenance.
fn project_subject<M>(engine: EngineId, subject: &mut Subject<M>) {
    for fallback in &mut subject.polar_house_fallbacks {
        fallback.message = polar_message(fallback, &subject.name);
    }
    if engine != EngineId::Swiss {
        return;
    }
    // Visit populated slots, not just active_points: mandatory luminaries can
    // exist independently of the caller's selected presentation list.
    for name in AstrologicalPoint::ALL_NAMES {
        let point = AstrologicalPoint::parse(name)
            .expect("ALL_NAMES and the parser share one generated declaration");
        if let Some(point) = subject.point_mut(point) {
            clear_point_provenance(point);
        }
    }
    for point in &mut subject.fixed_stars {
        clear_point_provenance(point);
    }
}

/// Use Core's public message formatter for an actual, already resolved fallback.
/// Only text is projected: requested/served systems, angles and real latitude
/// remain the backend's records. No fallback is inferred from diagnostic text.
pub(crate) fn polar_message(fallback: &PolarHouseFallback, name: &str) -> String {
    kerykeion_core::backend::houses::polar::fallback_message(
        &fallback.requested_house_system_identifier,
        fallback.latitude,
        name,
        &fallback.strategy,
        &fallback.used_house_system_identifier,
        fallback.used_latitude,
        fallback.used_house_system_name.as_deref(),
    )
}

/// Apply the facade to an owned successful native result, preserving all errors
/// at the caller's existing `Result::map` boundary. No backend request is issued.
pub(crate) fn subject<B: PositionService + ?Sized, M>(
    backend: &B,
    mut value: Subject<M>,
) -> Subject<M> {
    project_subject(PositionService::engine(backend), &mut value);
    value
}

/// Project a freshly recast base within a return or Davison result in place.
/// Do not call this on a loaded user model or on the unchanged natal parents.
pub(crate) fn recast<B: PositionService + ?Sized, M>(backend: &B, value: &mut Subject<M>) {
    project_subject(PositionService::engine(backend), value);
}

/// Calculate the original grid once, then project each successful subject.
/// Grid order, UTC dates, errors and diagnostics remain owned by Core.
pub(crate) fn create_series_subjects<B: EphemerisBackend + ?Sized>(
    backend: &B,
    request: &EphemerisRequest,
) -> kerykeion_core::Result<Vec<Subject>> {
    let mut subjects =
        kerykeion_core::techniques::ephemeris::create_series_subjects(backend, request)?;
    let engine = PositionService::engine(backend);
    for subject in &mut subjects {
        project_subject(engine, subject);
    }
    Ok(subjects)
}

/// Preserve raw/model sample semantics while projecting calculated planet/star
/// provenance. House records, omitted star rings and warning collections stay put.
pub(crate) fn get_ephemeris_data<B: EphemerisBackend + ?Sized>(
    backend: &B,
    request: &EphemerisRequest,
) -> kerykeion_core::Result<Vec<EphemerisSample>> {
    let mut samples = kerykeion_core::techniques::ephemeris::get_ephemeris_data(backend, request)?;
    if PositionService::engine(backend) == EngineId::Swiss {
        for sample in &mut samples {
            for point in sample
                .planets
                .iter_mut()
                .chain(sample.fixed_stars.iter_mut().flatten())
            {
                clear_point_provenance(point);
            }
        }
    }
    Ok(samples)
}

/// Recast a progressed subject through Core's unchanged target/date policy.
/// Only the successful result's public provenance is projected, never the natal
/// input or its calculated coordinates (degrees and degrees/day as in Core).
pub(crate) fn compute_progressed_subject<B: EphemerisBackend + ?Sized>(
    backend: &B,
    natal: &Subject,
    target_iso_utc_datetime: Option<&str>,
    target_year: Option<i32>,
    progressed_subject_name: Option<&str>,
) -> kerykeion_core::Result<Subject> {
    kerykeion_core::techniques::progressions::compute_progressed_subject(
        backend,
        natal,
        target_iso_utc_datetime,
        target_year,
        progressed_subject_name,
    )
    .map(|value| subject(backend, value))
}

/// Preserve full progression comparisons/aspects and project only its new chart.
/// Target selection, orb validation and backend failures propagate unchanged.
pub(crate) fn compute_secondary_full<B: EphemerisBackend + ?Sized>(
    backend: &B,
    natal: &Subject,
    target_iso_utc_datetime: Option<&str>,
    target_year: Option<i32>,
    progressed_subject_name: Option<&str>,
    options: &ProgressionOptions,
) -> kerykeion_core::Result<SecondaryProgressionsResult> {
    let mut result = kerykeion_core::techniques::progressions::compute_secondary_full(
        backend,
        natal,
        target_iso_utc_datetime,
        target_year,
        progressed_subject_name,
        options,
    )?;
    recast(backend, &mut result.progressed_subject);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn native_subject() -> Subject {
        let mut value: Subject = serde_json::from_str(include_str!(
            "../../../validation/references/reference-chartdata/first_subject.json"
        ))
        .unwrap();
        let point = value.sun.as_mut().unwrap();
        point.source = Some("native source".into());
        point.precision_class = Some("native precision".into());
        point.ephemeris_coverage_start_jd = Some(0.0);
        point.ephemeris_coverage_end_jd = Some(1.0);
        point.source_reviewed = Some(false);
        point.speed = Some(-0.0);
        value.fixed_stars = vec![point.clone()];
        value
    }

    #[test]
    fn lib_provenance_is_not_projected() {
        let mut value = native_subject();
        let before = value.clone();
        project_subject(EngineId::LibEphemeris, &mut value);
        assert_eq!(value, before);
        assert_eq!(
            value.sun.unwrap().speed.unwrap().to_bits(),
            (-0.0_f64).to_bits()
        );
    }

    #[test]
    fn swiss_projection_changes_only_producer_point_provenance() {
        let mut value = native_subject();
        let mut expected = serde_json::to_value(&value).unwrap();
        // Independent public-field oracle: no production projection helper is
        // used to construct the expected model. Stored null omission is retained.
        for name in AstrologicalPoint::ALL_NAMES
            .iter()
            .map(|name| name.to_ascii_lowercase())
        {
            if let Some(point) = expected
                .get_mut(&name)
                .and_then(serde_json::Value::as_object_mut)
            {
                for field in [
                    "source",
                    "precision_class",
                    "ephemeris_coverage_start_jd",
                    "ephemeris_coverage_end_jd",
                    "source_reviewed",
                ] {
                    point.remove(field);
                }
            }
        }
        for point in expected["fixed_stars"].as_array_mut().unwrap() {
            for field in [
                "source",
                "precision_class",
                "ephemeris_coverage_start_jd",
                "ephemeris_coverage_end_jd",
                "source_reviewed",
            ] {
                point.as_object_mut().unwrap().remove(field);
            }
        }
        project_subject(EngineId::Swiss, &mut value);
        assert_eq!(serde_json::to_value(&value).unwrap(), expected);
        assert_eq!(
            value.sun.unwrap().speed.unwrap().to_bits(),
            (-0.0_f64).to_bits()
        );
        assert_eq!(
            value.fixed_stars[0].speed.unwrap().to_bits(),
            (-0.0_f64).to_bits()
        );
    }
}
