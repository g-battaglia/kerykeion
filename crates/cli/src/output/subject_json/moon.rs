//! Complete public Moon-context views, including currently unpopulated blocks.
//!
//! Each optional record remains null when absent. Present records recursively
//! retain their own nullable fields, including visibility and event metadata.
//! All units, timestamps and strings come unchanged from the typed Core models;
//! these serializers never search for events or fill missing observations.

use super::OptionalDurationJson;
use kerykeion_core::sky::moon_phase::{
    MoonPhaseEventMoment, MoonPhaseEvents, MoonPhaseIlluminationDetails, MoonPhaseLocation,
    MoonPhaseLunarEclipse, MoonPhaseMajorPhaseWindow, MoonPhaseMoonDetailed, MoonPhaseMoonPosition,
    MoonPhaseMoonSummary, MoonPhaseOptimalViewingPeriod, MoonPhaseOverview, MoonPhaseSolarEclipse,
    MoonPhaseSunInfo, MoonPhaseSunPosition, MoonPhaseUpcomingPhases, MoonPhaseViewingConditions,
    MoonPhaseViewingEquipment, MoonPhaseVisibility,
};
use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};

record_view! {
    /// Borrow the complete Moon overview with its original top-level field order.
    pub(crate) struct MoonOverviewJson(MoonPhaseOverview), "MoonPhaseOverviewModel", |value| {
        timestamp: &value.timestamp,
        datestamp: &value.datestamp,
        sun: value.sun.as_ref().map(SunInfoJson),
        moon: MoonSummaryJson(&value.moon),
        location: value.location.as_ref().map(LocationJson),
    }
}
record_view! {
    /// Borrow Sun events; the existing duration serializer retains its wire format.
    struct SunInfoJson(MoonPhaseSunInfo), "MoonPhaseSunInfoModel", |value| {
        sunrise: &value.sunrise,
        sunset: &value.sunset,
        solar_noon: &value.solar_noon,
        day_length: OptionalDurationJson(&value.day_length),
        position: value.position.as_ref().map(SunPositionJson),
        next_solar_eclipse: value.next_solar_eclipse.as_ref().map(SolarEclipseJson),
    }
}
record_view! {
    /// Borrow solar altitude, azimuth and distance without synthesizing observations.
    struct SunPositionJson(MoonPhaseSunPosition), "MoonPhaseSunPositionModel", |value| {
        altitude: &value.altitude,
        azimuth: &value.azimuth,
        distance: &value.distance,
    }
}
record_view! {
    /// Borrow the next solar eclipse with an explicit absent visibility description.
    struct SolarEclipseJson(MoonPhaseSolarEclipse), "MoonPhaseSolarEclipseModel", |value| {
        timestamp: &value.timestamp,
        datestamp: &value.datestamp,
        type: &value.eclipse_type,
        visibility_regions: &value.visibility_regions,
    }
}
record_view! {
    /// Borrow the next lunar eclipse with the same public `type` alias.
    struct LunarEclipseJson(MoonPhaseLunarEclipse), "MoonPhaseEclipseModel", |value| {
        timestamp: &value.timestamp,
        datestamp: &value.datestamp,
        type: &value.eclipse_type,
        visibility_regions: &value.visibility_regions,
    }
}
record_view! {
    /// Borrow the Moon summary, retaining local rise/set strings and optional blocks.
    struct MoonSummaryJson(MoonPhaseMoonSummary), "MoonPhaseMoonSummaryModel", |value| {
        phase: &value.phase,
        phase_name: &value.phase_name,
        major_phase: &value.major_phase,
        stage: &value.stage,
        illumination: &value.illumination,
        age_days: &value.age_days,
        age_days_precise: &value.age_days_precise,
        lunar_cycle: &value.lunar_cycle,
        emoji: &value.emoji,
        zodiac: &value.zodiac,
        moonrise: &value.moonrise,
        moonrise_timestamp: &value.moonrise_timestamp,
        moonset: &value.moonset,
        moonset_timestamp: &value.moonset_timestamp,
        next_lunar_eclipse: value.next_lunar_eclipse.as_ref().map(LunarEclipseJson),
        detailed: value.detailed.as_ref().map(DetailedJson),
        events: value.events.as_ref().map(EventsJson),
    }
}
record_view! {
    /// Borrow the detailed blocks even when a caller supplied rarely populated fields.
    struct DetailedJson(MoonPhaseMoonDetailed), "MoonPhaseMoonDetailedModel", |value| {
        position: value.position.as_ref().map(MoonPositionJson),
        visibility: value.visibility.as_ref().map(VisibilityJson),
        upcoming_phases: value.upcoming_phases.as_ref().map(UpcomingJson),
        illumination_details: value.illumination_details.as_ref().map(IlluminationJson),
    }
}
record_view! {
    /// Borrow supplied lunar position fields with their original degrees/km units.
    struct MoonPositionJson(MoonPhaseMoonPosition), "MoonPhaseMoonPositionModel", |value| {
        altitude: &value.altitude,
        azimuth: &value.azimuth,
        distance: &value.distance,
        parallactic_angle: &value.parallactic_angle,
        phase_angle: &value.phase_angle,
    }
}
record_view! {
    /// Borrow visibility labels and recursively retain optional equipment fields.
    struct VisibilityJson(MoonPhaseVisibility), "MoonPhaseVisibilityModel", |value| {
        visible_hours: &value.visible_hours,
        best_viewing_time: &value.best_viewing_time,
        visibility_rating: &value.visibility_rating,
        illumination: &value.illumination,
        viewing_conditions: value.viewing_conditions.as_ref().map(ViewingJson),
    }
}
record_view! {
    /// Borrow viewing quality and the caller's optional equipment record.
    struct ViewingJson(MoonPhaseViewingConditions), "MoonPhaseViewingConditionsModel", |value| {
        phase_quality: &value.phase_quality,
        recommended_equipment: value.recommended_equipment.as_ref().map(EquipmentJson),
    }
}
record_view! {
    /// Borrow equipment recommendations without choosing or calculating new ones.
    struct EquipmentJson(MoonPhaseViewingEquipment), "MoonPhaseViewingEquipmentModel", |value| {
        filters: &value.filters,
        telescope: &value.telescope,
        best_magnification: &value.best_magnification,
    }
}
record_view! {
    /// Borrow the four surrounding-phase windows in public declaration order.
    struct UpcomingJson(MoonPhaseUpcomingPhases), "MoonPhaseUpcomingPhasesModel", |value| {
        new_moon: value.new_moon.as_ref().map(WindowJson),
        first_quarter: value.first_quarter.as_ref().map(WindowJson),
        full_moon: value.full_moon.as_ref().map(WindowJson),
        last_quarter: value.last_quarter.as_ref().map(WindowJson),
    }
}
record_view! {
    /// Borrow last/next events; absence does not trigger a replacement search.
    struct WindowJson(MoonPhaseMajorPhaseWindow), "MoonPhaseMajorPhaseWindowModel", |value| {
        last: value.last.as_ref().map(EventMomentJson),
        next: value.next.as_ref().map(EventMomentJson),
    }
}
record_view! {
    /// Borrow an event's time, day offsets and optional descriptive metadata.
    struct EventMomentJson(MoonPhaseEventMoment), "MoonPhaseEventMomentModel", |value| {
        timestamp: &value.timestamp,
        datestamp: &value.datestamp,
        days_ago: &value.days_ago,
        days_ahead: &value.days_ahead,
        name: &value.name,
        description: &value.description,
    }
}
record_view! {
    /// Borrow illumination scalars with their original floating-point types.
    struct IlluminationJson(MoonPhaseIlluminationDetails), "MoonPhaseIlluminationDetailsModel", |value| {
        percentage: &value.percentage,
        visible_fraction: &value.visible_fraction,
        phase_angle: &value.phase_angle,
    }
}
record_view! {
    /// Borrow visibility flags and an optional viewing window without inferring them.
    struct EventsJson(MoonPhaseEvents), "MoonPhaseEventsModel", |value| {
        moonrise_visible: &value.moonrise_visible,
        moonset_visible: &value.moonset_visible,
        optimal_viewing_period: value.optimal_viewing_period.as_ref().map(OptimalViewingJson),
    }
}
record_view! {
    /// Borrow a supplied viewing window, retaining missing labels and recommendations.
    struct OptimalViewingJson(MoonPhaseOptimalViewingPeriod), "MoonPhaseOptimalViewingPeriodModel", |value| {
        start_time: &value.start_time,
        end_time: &value.end_time,
        duration_hours: &value.duration_hours,
        viewing_quality: &value.viewing_quality,
        recommendations: &value.recommendations,
    }
}
record_view! {
    /// Borrow location metadata; absent precision or notes remain explicit nulls.
    struct LocationJson(MoonPhaseLocation), "MoonPhaseLocationModel", |value| {
        latitude: &value.latitude,
        longitude: &value.longitude,
        precision: &value.precision,
        using_default_location: &value.using_default_location,
        note: &value.note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn overview_preserves_null_records_and_fields_of_present_records() {
        let overview: MoonPhaseOverview = serde_json::from_value(json!({
            "timestamp": 0, "datestamp": "synthetic",
            "sun": {"next_solar_eclipse": {"type": "synthetic"}},
            "moon": {
                "detailed": {"upcoming_phases": {"new_moon": {"next": {"timestamp": 0}}}},
                "events": {"optimal_viewing_period": {"recommendations": []}}
            },
            "location": {}
        }))
        .unwrap();
        let stored = serde_json::to_value(&overview).unwrap();
        let view = serde_json::to_value(MoonOverviewJson(&overview)).unwrap();
        assert!(view["sun"].get("sunrise").is_some_and(Value::is_null));
        assert_eq!(view["sun"]["next_solar_eclipse"]["type"], "synthetic");
        assert!(
            view["sun"]["next_solar_eclipse"]
                .get("visibility_regions")
                .is_some_and(Value::is_null)
        );
        assert!(
            view["moon"]
                .get("next_lunar_eclipse")
                .is_some_and(Value::is_null)
        );
        let phases = &view["moon"]["detailed"]["upcoming_phases"];
        assert!(phases.get("full_moon").is_some_and(Value::is_null));
        assert!(
            phases["new_moon"]["next"]
                .get("days_ago")
                .is_some_and(Value::is_null)
        );
        assert_eq!(
            view["moon"]["events"]["optimal_viewing_period"]["recommendations"],
            json!([])
        );
        assert!(view["location"].get("note").is_some_and(Value::is_null));
        assert_eq!(serde_json::to_value(&overview).unwrap(), stored);
    }
}
