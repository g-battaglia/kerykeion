//! Complete public transit records over the original computed series/events.
//!
//! Optional subjects, edge phases and rates remain explicit nulls. Nested dated
//! subjects reuse the same view as natal output; aspects and timestamps retain
//! their stored order and values. No grouping or numerical refinement runs here.

use super::SubjectJson;
use kerykeion_core::techniques::transits::{
    TransitEvent, TransitEventsRange, TransitMoment, TransitsRange,
};
use serde::ser::{SerializeSeq, SerializeStruct};
use serde::{Serialize, Serializer};

record_view! {
    /// Borrow one transit snapshot with an explicit null for an unrequested subject.
    struct MomentJson(TransitMoment), "TransitMomentModel", |value| {
        date: &value.date,
        aspects: &value.aspects,
        subject: value.subject.as_deref().map(SubjectJson),
    }
}
sequence_view!(MomentsJson, TransitMoment, MomentJson);
record_view! {
    /// Borrow the sampled range and its complete natal/transit subject models.
    pub(crate) struct TransitsRangeJson(TransitsRange), "TransitsTimeRangeModel", |value| {
        transits: MomentsJson(&value.transits),
        subject: value.subject.as_deref().map(SubjectJson),
        dates: &value.dates,
    }
}
record_view! {
    /// Preserve unsampled phases and an unavailable rate as null, not fabricated dates.
    struct EventJson(TransitEvent), "TransitEventModel", |value| {
        p1_name: &value.p1_name,
        p2_name: &value.p2_name,
        aspect: &value.aspect,
        applying_start: &value.applying_start,
        exact_moment: &value.exact_moment,
        separating_end: &value.separating_end,
        min_orb: &value.min_orb,
        orb_rate: &value.orb_rate,
    }
}
sequence_view!(EventsJson, TransitEvent, EventJson);
record_view! {
    /// Borrow events in their existing order, including an absent natal reference.
    pub(crate) struct TransitEventsJson(TransitEventsRange), "TransitEventsTimeRangeModel", |value| {
        events: EventsJson(&value.events),
        subject: value.subject.as_ref().map(SubjectJson),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn moment_views_keep_unrequested_subjects_as_null_without_mutating_storage() {
        let range = TransitsRange {
            transits: vec![TransitMoment {
                date: "synthetic".into(),
                aspects: vec![],
                subject: None,
            }],
            subject: None,
            dates: None,
        };
        let storage = serde_json::to_value(&range).unwrap();
        let value = serde_json::to_value(TransitsRangeJson(&range)).unwrap();
        assert_eq!(
            value,
            json!({"transits":[{"date":"synthetic","aspects":[],"subject":null}],
                                "subject":null,"dates":null})
        );
        assert!(storage["transits"][0].get("subject").is_none());
        assert_eq!(serde_json::to_value(&range).unwrap(), storage);
        let encoded = serde_json::to_string(&TransitsRangeJson(&range)).unwrap();
        assert!(encoded.starts_with(
            "{\"transits\":[{\"date\":\"synthetic\",\"aspects\":[],\"subject\":null}]"
        ));
    }

    #[test]
    fn event_views_keep_edge_absence_and_signed_zero() {
        let range = TransitEventsRange {
            events: vec![TransitEvent {
                p1_name: "Moon".into(),
                p2_name: "Sun".into(),
                aspect: "conjunction".into(),
                applying_start: None,
                exact_moment: "synthetic".into(),
                separating_end: None,
                min_orb: -0.0,
                orb_rate: None,
            }],
            subject: None,
        };
        let value = serde_json::to_value(TransitEventsJson(&range)).unwrap();
        for field in ["applying_start", "separating_end", "orb_rate"] {
            assert!(value["events"][0].get(field).is_some_and(Value::is_null));
        }
        assert!(value.get("subject").is_some_and(Value::is_null));
        assert_eq!(
            value["events"][0]["min_orb"].as_f64().unwrap().to_bits(),
            (-0.0_f64).to_bits()
        );
        assert_eq!(
            serde_json::to_value(&range).unwrap()["events"][0].get("orb_rate"),
            None
        );
    }
}
