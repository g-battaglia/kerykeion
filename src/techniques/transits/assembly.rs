//! Typed construction and diagnostics over one captured transit input batch.
use super::{TransitsFactory, TransitsRequest};
use crate::{KerykeionError, Result, foundation::models::Subject};
use chrono::Timelike;
#[cfg(test)]
use std::cell::RefCell;
use std::collections::HashSet;

pub(super) fn display_date(value: crate::foundation::time::IsoDisplayMoment) -> String {
    let mut text = value.civil.format("%Y-%m-%dT%H:%M:%S").to_string();
    let micros = value.civil.nanosecond() / 1000;
    if micros != 0 {
        text.push_str(&format!(".{micros:06}"));
    }
    if let Some(offset) = value.offset_microseconds {
        let magnitude = offset.unsigned_abs();
        text.push_str(&format!(
            "{}{:02}:{:02}",
            if offset < 0 { "-" } else { "+" },
            magnitude / 3_600_000_000,
            magnitude / 60_000_000 % 60
        ));
        if magnitude % 60_000_000 != 0 {
            text.push_str(&format!(":{:02}", magnitude / 1_000_000 % 60));
            if magnitude % 1_000_000 != 0 {
                text.push_str(&format!(".{:06}", magnitude % 1_000_000));
            }
        }
    }
    text
}
pub(super) fn defaults(
    natal: Subject,
    ephemeris: Vec<Subject>,
    request: TransitsRequest,
) -> TransitsFactory {
    TransitsFactory {
        natal,
        ephemeris,
        active_points: request
            .active_points
            .unwrap_or_else(|| crate::configuration::settings::DEFAULT_ACTIVE_POINTS.to_vec())
            .into_iter()
            .map(|p| p.as_str().into())
            .collect(),
        active_aspects: request.active_aspects.unwrap_or_else(|| {
            crate::configuration::settings::PREDICTIVE_ACTIVE_ASPECTS
                .iter()
                .map(|a| crate::analysis::aspects::ActiveAspectConfig {
                    name: a.name.into(),
                    orb: a.orb,
                })
                .collect()
        }),
        axis_orb_limit: request.axis_orb_limit,
    }
}
pub(super) fn initialize(
    natal: Subject,
    ephemeris: Vec<Subject>,
    request: TransitsRequest,
) -> Result<TransitsFactory> {
    initialize_with_warnings(natal, ephemeris, request, &mut native_warning)
}

/// Default delivery for both precomputed and incrementally calculated charts.
pub(super) fn native_warning(message: &str) -> Result<()> {
    log::warn!("{message}");
    #[cfg(test)]
    record_warning(message);
    Ok(())
}

/// Share constructor ordering/defaults without repeating diagnostics in adapters.
pub(super) fn initialize_with_warnings(
    natal: Subject,
    ephemeris: Vec<Subject>,
    request: TransitsRequest,
    warning: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<TransitsFactory> {
    validate_axis(request.axis_orb_limit)?;
    let factory = defaults(natal, ephemeris, request);
    warnings(&factory, warning)?;
    Ok(factory)
}
pub(super) fn validate_axis(value: Option<f64>) -> Result<()> {
    validate_scalar(value.map(crate::foundation::utilities::DegreeInput::Float))
}
pub(super) fn validate_scalar(
    value: Option<crate::foundation::utilities::DegreeInput>,
) -> Result<()> {
    if let Some(value) = value.filter(|value| !value.real().is_finite() || value.real() <= 0.0) {
        return Err(KerykeionError::ApplicationError(format!(
            "axis_orb_limit must be a positive number of degrees or None (got {}).",
            value.display()
        )));
    }
    Ok(())
}

fn frame(subject: &Subject) -> (String, Option<String>, String, Option<f64>, Option<f64>) {
    (
        subject.zodiac_type.as_str().into(),
        subject.sidereal_mode.map(|mode| mode.as_str().into()),
        subject.perspective_type.as_str().into(),
        subject.custom_ayanamsa_t0,
        subject.custom_ayanamsa_ayan_t0,
    )
}
fn frame_text(subject: &Subject) -> String {
    let (zodiac, sidereal, perspective, t0, ayan) = frame(subject);
    let number = |v: Option<f64>| {
        v.map(crate::reports::report::python_float)
            .unwrap_or_else(|| "None".into())
    };
    format!(
        "zodiac_type={zodiac}, sidereal_mode={}, perspective_type={perspective}, custom_ayanamsa_t0={}, custom_ayanamsa_ayan_t0={}",
        sidereal.unwrap_or_else(|| "None".into()),
        number(t0),
        number(ayan)
    )
}
fn names(values: &[String]) -> String {
    format!(
        "[{}]",
        values
            .iter()
            .map(|name| crate::foundation::utilities::python_repr_str(name))
            .collect::<Vec<_>>()
            .join(", ")
    )
}
/// Inspect each supplied frame and label, then check the first point selection.
pub(super) fn warnings(
    factory: &TransitsFactory,
    log: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<()> {
    series_warnings(factory, &factory.ephemeris, factory.sample_labels(), log)
}

/// Check the distinct input frames and the complete sequence of UTC labels.
/// A computed grid has one shared frame, even when its UTC gaps vary.
pub(super) fn series_warnings<'a>(
    factory: &TransitsFactory,
    frames: &[Subject],
    labels: impl Iterator<Item = &'a str>,
    log: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<()> {
    if let Some(sample) = frames
        .iter()
        .find(|sample| frame(sample) != frame(&factory.natal))
    {
        log(&format!(
            "Natal chart and ephemeris data points use different calculation frames (natal: {}; ephemeris: {}). Cross-frame aspects are offset by the frame difference (a sidereal/tropical mismatch shifts every aspect by the ayanamsha, ~24°) — rebuild the ephemeris series with the natal chart's settings.",
            frame_text(&factory.natal),
            frame_text(sample)
        ))?;
    }
    let mut previous: Option<crate::foundation::time::IsoDisplayMoment> = None;
    for label in labels {
        let current = match crate::foundation::time::parse_iso_display_moment(
            label,
            crate::foundation::time::IsoDisplayProfile::Python314,
        ) {
            Ok(date) => date,
            Err(_) => {
                previous = None;
                continue;
            }
        };
        if let Some(before) = previous {
            if current.offset_microseconds.is_some() != before.offset_microseconds.is_some() {
                return Err(KerykeionError::InvalidType(
                    "can't compare offset-naive and offset-aware datetimes".into(),
                ));
            }
            if current.naive_utc()? < before.naive_utc()? {
                log(&format!(
                    "ephemeris_data_points are not in chronological order (found {} after {}). Transit edge detection and exact-moment refinement assume a non-decreasing time series; reorder the points or rebuild the series with a forward time range.",
                    display_date(current),
                    display_date(before)
                ))?;
                break;
            }
        }
        previous = Some(current);
    }
    let Some(sample) = frames.first() else {
        return Ok(());
    };
    let ephemeris = sample
        .active_points
        .iter()
        .map(|p| p.as_str())
        .collect::<HashSet<_>>();
    if ephemeris.is_empty() {
        return Ok(());
    }
    let natal = factory
        .natal
        .active_points
        .iter()
        .map(|p| p.as_str())
        .collect::<HashSet<_>>();
    let stars = factory
        .natal
        .fixed_stars
        .iter()
        .map(|p| p.name.as_str())
        .collect::<HashSet<_>>();
    let absent = factory
        .active_points
        .iter()
        .filter(|p| {
            natal.contains(p.as_str())
                && !ephemeris.contains(p.as_str())
                && !stars.contains(p.as_str())
        })
        .cloned()
        .collect::<Vec<_>>();
    if !absent.is_empty() {
        log(&format!(
            "TransitsTimeRangeFactory: {} requested in active_points but absent from the ephemeris subjects (they carry {} points). Transits to these natal points cannot be detected — pass the same active_points to EphemerisDataFactory.",
            names(&absent),
            ephemeris.len()
        ))?;
    }
    let absent = factory
        .active_points
        .iter()
        .filter(|p| {
            ephemeris.contains(p.as_str())
                && !natal.contains(p.as_str())
                && !stars.contains(p.as_str())
        })
        .cloned()
        .collect::<Vec<_>>();
    if !absent.is_empty() {
        log(&format!(
            "TransitsTimeRangeFactory: {} requested in active_points but absent from the natal chart (it carries {} points). Aspects involving these points cannot be detected — build the natal subject with the same active_points.",
            names(&absent),
            natal.len()
        ))?;
    }
    let perspective = factory.natal.perspective_type.as_str();
    let center = crate::foundation::systems::Perspective::parse(perspective)
        .ok()
        .and_then(crate::foundation::systems::Perspective::center_point)
        .map(|point| point.as_str())
        .into_iter()
        .collect::<Vec<_>>();
    let geocentric = matches!(
        perspective,
        "Apparent Geocentric" | "True Geocentric" | "Topocentric"
    );
    let absent = factory
        .active_points
        .iter()
        .filter(|p| {
            !natal.contains(p.as_str())
                && !ephemeris.contains(p.as_str())
                && !stars.contains(p.as_str())
                && !center.contains(&p.as_str())
                && (geocentric
                    || !crate::configuration::settings::GEOCENTRIC_ONLY_POINTS
                        .iter()
                        .any(|name| name.as_str() == p.as_str()))
        })
        .cloned()
        .collect::<Vec<_>>();
    if !absent.is_empty() {
        log(&format!(
            "TransitsTimeRangeFactory: {} requested in active_points but absent from BOTH the natal chart and the ephemeris subjects. No transits can be detected for them — pass the same active_points to the natal subject factory and to EphemerisDataFactory.",
            names(&absent)
        ))?;
    }
    Ok(())
}

#[cfg(test)]
thread_local! { static WARNINGS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) }; }
/// Test-only observation of the actual native logging primitive on this thread.
#[cfg(test)]
pub(super) fn record_warning(message: &str) {
    WARNINGS.with(|v| v.borrow_mut().push(message.into()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::points::AstrologicalPoint;
    #[test]
    fn explicit_constructor_sink_stops_without_duplicate_global_logging() {
        let mut natal: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-ephemeris-series-transits/natal.json"
        )))
        .unwrap();
        let mut sample = natal.clone();
        natal.active_points = vec![AstrologicalPoint::Sun];
        sample.active_points = vec![AstrologicalPoint::Moon];
        let request = TransitsRequest {
            active_points: Some(vec![
                AstrologicalPoint::Sun,
                AstrologicalPoint::Moon,
                AstrologicalPoint::Mars,
            ]),
            ..Default::default()
        };
        WARNINGS.with(|values| values.borrow_mut().clear());
        let mut messages = Vec::new();
        let error = TransitsFactory::new_with_warnings(
            natal.clone(),
            vec![sample.clone()],
            request.clone(),
            &mut |message| {
                messages.push(message.to_owned());
                if messages.len() == 2 {
                    Err(KerykeionError::ApplicationError(
                        "owned warning failure".into(),
                    ))
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
        assert_eq!(
            error,
            KerykeionError::ApplicationError("owned warning failure".into())
        );
        assert_eq!(messages.len(), 2);
        assert!(messages[0].contains("['Sun'] requested"));
        assert!(messages[1].contains("['Moon'] requested"));
        assert!(WARNINGS.with(|values| values.borrow().is_empty()));
        let mut called = false;
        let invalid = TransitsRequest {
            axis_orb_limit: Some(-1.0),
            ..request
        };
        assert!(
            TransitsFactory::new_with_warnings(natal, vec![sample], invalid, &mut |_| {
                called = true;
                Ok(())
            })
            .is_err()
        );
        assert!(!called, "axis validation precedes diagnostics");
    }

    #[test]
    fn native_event_log_sink_preserves_results_and_propagates_failure() {
        let natal: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-ephemeris-series-transits/natal.json"
        )))
        .unwrap();
        let mut first = natal.clone();
        let mut second = natal.clone();
        first.iso_formatted_utc_datetime = "2000-01-01T00:00:00+00:00".into();
        second.iso_formatted_utc_datetime = "2000-01-02T00:00:00+00:00".into();
        let factory = TransitsFactory::new_with_warnings(
            natal,
            vec![first, second],
            TransitsRequest::default(),
            &mut |_| Ok(()),
        )
        .unwrap();
        let expected = factory.transit_events().unwrap();
        let count = std::cell::Cell::new(0);
        let actual = factory
            .transit_events_with_log(None, 21, &|level, message| {
                assert!(matches!(level, super::super::TransitLogLevel::Warning));
                assert!(message.starts_with("Transit sampling step"));
                count.set(count.get() + 1);
                Ok(())
            })
            .unwrap();
        assert_eq!(actual, expected);
        assert_eq!(count.get(), 1);
        let failure = KerykeionError::ApplicationError("owned runtime failure".into());
        assert_eq!(
            factory
                .transit_events_with_log(None, 21, &|_, _| Err(failure.clone()))
                .unwrap_err(),
            failure
        );
    }

    #[test]
    fn typed_both_absent_warning_excludes_each_one_sided_point() {
        let mut natal: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-ephemeris-series-transits/natal.json"
        )))
        .unwrap();
        let mut sample = natal.clone();
        natal.active_points = vec![AstrologicalPoint::Sun];
        sample.active_points = vec![AstrologicalPoint::Moon];
        WARNINGS.with(|v| v.borrow_mut().clear());
        let _factory = TransitsFactory::new(
            natal,
            vec![sample],
            TransitsRequest {
                active_points: Some(vec![
                    AstrologicalPoint::Sun,
                    AstrologicalPoint::Moon,
                    AstrologicalPoint::Mars,
                ]),
                ..Default::default()
            },
        )
        .unwrap();
        let warnings = WARNINGS.with(|v| v.borrow().clone());
        assert_eq!(warnings.len(), 3);
        assert!(warnings[0].contains("['Sun'] requested"));
        assert!(warnings[1].contains("['Moon'] requested"));
        assert!(
            warnings[2].contains("['Mars'] requested") && warnings[2].contains("BOTH"),
            "{}",
            warnings[2]
        );
    }
}
