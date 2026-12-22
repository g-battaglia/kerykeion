//! Public views for results containing subjects and chart points.
//!
//! These projections reuse the subject/point field declarations rather than
//! exposing Core's compact storage representation. Ordinary data stays borrowed;
//! shared node points retain their existing one-point snapshot-before-callback
//! rule. No view calculates, validates or normalizes astronomical values.

use super::{FallbackList, PointJson, PointList, SubjectJson, SubjectsJson, WarningList};
use kerykeion_core::analysis::aspects::{DualChartAspects, SingleChartAspects};
use kerykeion_core::analysis::relationship::{RelationshipScore, ScoreBreakdownItem};
use kerykeion_core::sky::lunations::{Lunation, LunationsCollection};
use kerykeion_core::sky::planetary_nodes::{
    PlanetaryNode, PlanetaryNodesCollection, SharedChartPoint,
};
use kerykeion_core::techniques::ephemeris::EphemerisSample;
use serde::ser::{SerializeSeq, SerializeStruct};
use serde::{Serialize, Serializer};

record_view! {
    /// Borrow one aspect result with a complete nested public subject.
    pub(crate) struct SingleAspectsJson(SingleChartAspects), "SingleChartAspectsModel", |value| {
        subject: SubjectJson(&value.subject),
        aspects: &value.aspects,
        active_points: &value.active_points,
        active_aspects: &value.active_aspects,
    }
}

record_view! {
    /// Borrow a dual aspect result without dropping either subject's null fields.
    pub(crate) struct DualAspectsJson(DualChartAspects), "DualChartAspectsModel", |value| {
        first_subject: SubjectJson(&value.first_subject),
        second_subject: SubjectJson(&value.second_subject),
        aspects: &value.aspects,
        active_points: &value.active_points,
        active_aspects: &value.active_aspects,
    }
}

record_view! {
    /// Preserve an absent explanation as an explicit public null.
    struct BreakdownJson(ScoreBreakdownItem), "ScoreBreakdownItemModel", |value| {
        rule: &value.rule,
        description: &value.description,
        points: &value.points,
        details: &value.details,
    }
}
sequence_view!(BreakdownsJson, ScoreBreakdownItem, BreakdownJson);

/// Borrow a score with complete public subjects and unchanged V2 extension fields.
///
/// Legacy V1 emits only the six common fields. V2 flattens its existing details
/// after them in their original order; no score, contact or metadata is derived.
pub(crate) struct RelationshipScoreJson<'a>(pub(crate) &'a RelationshipScore);

impl Serialize for RelationshipScoreJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Derive owns only the flattening protocol. The original V2 model remains
        // authoritative for its fields; there is no parallel scoring schema here.
        #[derive(Serialize)]
        struct View<'a> {
            score_value: i64,
            score_description:
                &'a kerykeion_core::analysis::relationship::RelationshipScoreDescription,
            is_destiny_sign: bool,
            aspects: &'a [kerykeion_core::analysis::relationship::RelationshipScoreAspect],
            score_breakdown: BreakdownsJson<'a>,
            subjects: SubjectsJson<'a>,
            #[serde(flatten)]
            v2: &'a Option<kerykeion_core::analysis::relationship::v2::ScoreV2Details>,
        }
        let value = self.0;
        View {
            score_value: value.score_value,
            score_description: &value.score_description,
            is_destiny_sign: value.is_destiny_sign,
            aspects: &value.aspects,
            score_breakdown: BreakdownsJson(&value.score_breakdown),
            subjects: SubjectsJson(&value.subjects),
            v2: &value.v2,
        }
        .serialize(serializer)
    }
}

/// Borrow an ephemeris sample without changing the raw/model distinction.
///
/// Model-producing callers already apply the canonical empty-star-list default.
/// A raw sample with no star ring still omits that key. Every present point,
/// warning and polar fallback uses its complete public record view.
pub(crate) struct EphemerisSampleJson<'a>(pub(crate) &'a EphemerisSample);

impl Serialize for EphemerisSampleJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct View<'a> {
            date: &'a str,
            planets: PointList<'a>,
            houses: PointList<'a>,
            #[serde(skip_serializing_if = "Option::is_none")]
            fixed_stars: Option<PointList<'a>>,
            ephemeris_warnings: WarningList<'a>,
            polar_house_fallbacks: FallbackList<'a>,
        }
        let value = self.0;
        View {
            date: &value.date,
            planets: PointList(&value.planets),
            houses: PointList(&value.houses),
            fixed_stars: value.fixed_stars.as_deref().map(PointList),
            ephemeris_warnings: WarningList(&value.ephemeris_warnings),
            polar_house_fallbacks: FallbackList(&value.polar_house_fallbacks),
        }
        .serialize(serializer)
    }
}
sequence_view! {
    /// Borrow ephemeris samples in their original date/point order.
    pub(crate) EphemerisSamplesJson, EphemerisSample, EphemerisSampleJson
}

/// Snapshot one shared point before invoking the serializer, like its Core owner.
///
/// The guard must not span arbitrary serializer callbacks. Active writes remain
/// checked serialization errors, not null points or omitted node records.
struct SharedPointJson<'a>(&'a SharedChartPoint);
impl Serialize for SharedPointJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let snapshot = self
            .0
            .try_read()
            .map_err(serde::ser::Error::custom)?
            .clone();
        PointJson(&snapshot).serialize(serializer)
    }
}

record_view! {
    /// Visit node fields in their declared order, snapshotting one shared apsis at a time.
    struct NodeJson(PlanetaryNode), "PlanetaryNodeModel", |value| {
        planet_name: &value.planet_name,
        ascending_node: PointJson(&value.ascending_node),
        descending_node: PointJson(&value.descending_node),
        perihelion: SharedPointJson(&value.perihelion),
        aphelion: SharedPointJson(&value.aphelion),
        periapsis: SharedPointJson(&value.periapsis),
        apoapsis: SharedPointJson(&value.apoapsis),
        apsis_kind: &value.apsis_kind,
    }
}
sequence_view!(NodesJson, PlanetaryNode, NodeJson);
record_view! {
    /// Borrow node/apsis results with complete nested point models.
    pub(crate) struct PlanetaryNodesJson(PlanetaryNodesCollection), "PlanetaryNodesCollectionModel", |value| {
        iso_datetime: &value.iso_datetime,
        julian_day: &value.julian_day,
        method: &value.method,
        nodes: NodesJson(&value.nodes),
    }
}

record_view! {
    /// Borrow a lunation's already computed moment and luminary points.
    struct LunationJson(Lunation), "LunationModel", |value| {
        phase: &value.phase,
        julian_day: &value.julian_day,
        iso_utc: &value.iso_utc,
        sun: PointJson(&value.sun),
        moon: PointJson(&value.moon),
    }
}
sequence_view!(LunationList, Lunation, LunationJson);
record_view! {
    /// Borrow the original range and lunations without sorting or recomputing.
    pub(crate) struct LunationsJson(LunationsCollection), "LunationsCollectionModel", |value| {
        start_jd: &value.start_jd,
        end_jd: &value.end_jd,
        lunations: LunationList(&value.lunations),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A synthetic node point with no ephemeris or stored reference dependency.
    fn shared_point() -> SharedChartPoint {
        SharedChartPoint::new(
            serde_json::from_value(serde_json::json!({
                "name": "Moon", "quality": "Cardinal", "element": "Fire",
                "sign": "Ari", "sign_num": 0, "position": 0.0, "abs_pos": 0.0,
                "emoji": "", "point_type": "AstrologicalPoint"
            }))
            .unwrap(),
        )
    }

    #[test]
    fn shared_point_view_propagates_active_write_conflicts() {
        let point = shared_point();
        let guard = point.try_write().unwrap();
        let error = serde_json::to_string(&SharedPointJson(&point)).unwrap_err();
        assert!(error.to_string().contains("active write guard"));
        drop(guard);
        let value = serde_json::to_value(SharedPointJson(&point)).unwrap();
        assert!(
            value
                .get("declination")
                .is_some_and(serde_json::Value::is_null)
        );
    }

    #[test]
    fn shared_point_guard_ends_before_serializer_output_callbacks() {
        struct MutatingWriter<'a> {
            point: &'a SharedChartPoint,
            output: Vec<u8>,
            visited: bool,
        }
        impl Write for MutatingWriter<'_> {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                if !self.visited {
                    // The view has already copied the one point. Reentrant
                    // mutation must succeed without affecting that snapshot.
                    self.point
                        .try_write()
                        .expect("no guard across serializer IO")
                        .name = "changed".into();
                    self.visited = true;
                }
                self.output.extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let point = shared_point();
        let mut writer = MutatingWriter {
            point: &point,
            output: vec![],
            visited: false,
        };
        serde_json::to_writer(&mut writer, &SharedPointJson(&point)).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&writer.output).unwrap();
        assert!(writer.visited);
        assert_eq!(value["name"], "Moon");
        assert_eq!(point.try_read().unwrap().name, "changed");
        assert_eq!(
            serde_json::to_value(SharedPointJson(&point)).unwrap()["name"],
            "changed"
        );
    }
}
