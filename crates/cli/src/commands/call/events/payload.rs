//! Owned event models and their existing selected presentation services.
//! Acquisition never serializes a model. This finite transport borrows the
//! canonical serde declarations and the existing list/XML/JSON output helpers.
use crate::{RenderRefusal, render_dispatch::RenderPayload};

/// Actual returned models from the complete event-call family.
pub(crate) enum EventModel {
    Heliacal(kerykeion_core::sky::heliacal::HeliacalEvent),
    HeliacalMany(Vec<kerykeion_core::sky::heliacal::HeliacalEvent>),
    Occultations(Vec<kerykeion_core::sky::occultations::Occultation>),
    Eclipses(kerykeion_core::sky::eclipses::EclipseSearchResult),
    Lunations(kerykeion_core::sky::lunations::LunationsCollection),
    Stations(kerykeion_core::sky::stations::StationsCollection),
    RetrogradePeriods(kerykeion_core::sky::stations::RetrogradePeriodsCollection),
    Ingresses(kerykeion_core::sky::ingresses::SignIngressesCollection),
    SignPeriods(kerykeion_core::sky::ingresses::SignPeriodsCollection),
    Mundane(kerykeion_core::sky::mundane_aspects::MundaneAspectsCollection),
    Phenomena(kerykeion_core::sky::phenomena::PlanetaryPhenomenaCollection),
}
/// Keep actual serializer errors in the existing refusal/output boundary.
/// Bootstrap failures retain their cause; only JSON errors use this projection.
fn serialization(error: impl Into<crate::profiles::EnvelopeError>) -> RenderRefusal {
    error.into().into_refusal(|error| RenderRefusal {
        cause: None,
        message: error.to_string(),
        code: crate::EXIT_UNEXPECTED,
    })
}
impl EventModel {
    /// Existing canonical class used by the unsupported XML context boundary.
    fn class(&self) -> &'static str {
        match self {
            Self::Heliacal(_) => "HeliacalEventModel",
            Self::HeliacalMany(_) | Self::Occultations(_) => "list",
            Self::Eclipses(_) => "EclipseSearchResultModel",
            Self::Lunations(_) => "LunationsCollectionModel",
            Self::Stations(_) => "RetrogradeStationsCollectionModel",
            Self::RetrogradePeriods(_) => "RetrogradePeriodsCollectionModel",
            Self::Ingresses(_) => "SignIngressesCollectionModel",
            Self::SignPeriods(_) => "SignPeriodsCollectionModel",
            Self::Mundane(_) => "MundaneAspectsCollectionModel",
            Self::Phenomena(_) => "PlanetaryPhenomenaCollectionModel",
        }
    }
}
#[cfg(test)]
mod stored_heliacal_output_admission {
    use super::{EventModel, Renderer};
    use crate::render_dispatch::RenderPayload;
    use kerykeion_core::sky::heliacal::HeliacalEvent;
    use serde_json::{Value, json};

    #[test]
    fn admitted_heliacal_events_reach_existing_single_and_list_renderers() {
        let event: HeliacalEvent = serde_json::from_value(json!({
            "event_type":"owned event", "julian_day":" 1.25 ",
            "planet_name":"owned body", "datestamp":"owned stamp"
        }))
        .expect("directly admitted stored event");
        let canonical = json!({
            "event_type":"owned event", "julian_day":1.25,
            "planet_name":"owned body", "datestamp":"owned stamp"
        });
        let renderer = Renderer {
            envelope: false,
            warning_strings: &[],
        };
        let single = EventModel::Heliacal(event.clone());
        let many = EventModel::HeliacalMany(vec![event.clone(), event]);
        let single_json: Value = serde_json::from_str(
            &renderer
                .json_service(&single)
                .unwrap_or_else(|error| panic!("{}", error.message)),
        )
        .unwrap();
        assert_eq!(single_json, canonical);
        let single_text: Value = serde_json::from_str(
            &renderer
                .text_service(&single, &())
                .unwrap_or_else(|error| panic!("{}", error.message)),
        )
        .unwrap();
        assert_eq!(single_text, canonical);
        let many_json: Value = serde_json::from_str(
            &renderer
                .json_service(&many)
                .unwrap_or_else(|error| panic!("{}", error.message)),
        )
        .unwrap();
        assert_eq!(many_json, json!([canonical.clone(), canonical]));
        let many_text = renderer
            .text_service(&many, &())
            .unwrap_or_else(|error| panic!("{}", error.message));
        assert_eq!(many_text.matches("# HeliacalEventModel").count(), 2);
        assert_eq!(many_text.matches("owned body").count(), 2);
        let refusal = renderer.xml_service(&single).unwrap_err();
        assert_eq!(refusal.code, crate::EXIT_INVALID_INPUT);
        assert!(
            refusal
                .message
                .contains("Unsupported model type: HeliacalEventModel")
        );
    }
}

/// Selected event output with the existing envelope and warning operands.
pub(crate) struct Renderer<'a> {
    pub(crate) envelope: bool,
    pub(crate) warning_strings: &'a [String],
}
impl RenderPayload for Renderer<'_> {
    type Error = RenderRefusal;
    type Payload = EventModel;
    type Options = ();
    fn json_service(&self, value: &EventModel) -> Result<String, RenderRefusal> {
        match value {
            EventModel::Heliacal(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            EventModel::HeliacalMany(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            EventModel::Occultations(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            EventModel::Eclipses(value) => crate::chart_output::typed_json_output(
                &crate::output::subject_json::EclipsesJson(value),
                self.envelope,
                self.warning_strings,
            ),
            EventModel::Lunations(value) => crate::chart_output::typed_json_output(
                &crate::output::subject_json::LunationsJson(value),
                self.envelope,
                self.warning_strings,
            ),
            EventModel::Stations(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            EventModel::RetrogradePeriods(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            EventModel::Ingresses(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            EventModel::SignPeriods(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            EventModel::Mundane(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
            EventModel::Phenomena(value) => {
                crate::chart_output::typed_json_output(value, self.envelope, self.warning_strings)
            }
        }
        .map_err(serialization)
    }
    fn text_service(&self, value: &EventModel, _: &()) -> Result<String, RenderRefusal> {
        match value {
            EventModel::HeliacalMany(items) => crate::list_text(items, "HeliacalEventModel"),
            EventModel::Occultations(items) => crate::list_text(items, "OccultationModel"),
            _ => Self {
                envelope: false,
                warning_strings: &[],
            }
            .json_service(value),
        }
    }
    fn xml_service(&self, value: &EventModel) -> Result<String, RenderRefusal> {
        Err(RenderRefusal {
            cause: None,
            message: crate::xml_refusal(value.class()),
            code: crate::EXIT_INVALID_INPUT,
        })
    }
    fn svg_service(&self, _: &EventModel, _: &()) -> Result<String, RenderRefusal> {
        Err(crate::svg_refusal())
    }
}

#[cfg(test)]
mod stored_occultation_output_admission {
    use super::{EventModel, Renderer};
    use crate::render_dispatch::RenderPayload;
    use kerykeion_core::sky::occultations::Occultation;
    use serde_json::{Value, json};

    #[test]
    fn admitted_occultation_list_reaches_existing_event_renderers() {
        let raw = json!([
            {"planet_name":"owned body", "type":"owned event", "maximum_jd":"1.25", "datestamp":"owned stamp"},
            {"planet_name":"other body", "type":"free event", "maximum_jd":false, "datestamp":""}
        ]);
        let events: Vec<Occultation> = serde_json::from_value(raw).expect("stored event list");
        let expected = serde_json::to_value(&events).unwrap();
        assert_eq!(expected[0]["maximum_jd"], json!(1.25));
        assert_eq!(expected[1]["maximum_jd"], json!(0.0));
        let model = EventModel::Occultations(events);
        let renderer = Renderer {
            envelope: false,
            warning_strings: &[],
        };
        let json: Value = serde_json::from_str(
            &renderer
                .json_service(&model)
                .unwrap_or_else(|error| panic!("{}", error.message)),
        )
        .unwrap();
        assert_eq!(json, expected);
        let text = renderer
            .text_service(&model, &())
            .unwrap_or_else(|error| panic!("{}", error.message));
        assert_eq!(text.matches("# OccultationModel").count(), 2);
        assert!(text.contains("owned body") && text.contains("other body"));
        assert!(text.contains("owned stamp") && text.contains("free event"));
        let refusal = renderer.xml_service(&model).unwrap_err();
        assert_eq!(refusal.code, crate::EXIT_INVALID_INPUT);
        assert!(refusal.message.contains("Unsupported model type: list"));
    }
}

#[cfg(test)]
mod stored_mundane_output_admission {
    use super::{EventModel, Renderer};
    use crate::render_dispatch::RenderPayload;
    use kerykeion_core::sky::mundane_aspects::MundaneAspectsCollection;
    use serde_json::{Value, json};

    #[test]
    fn admitted_mundane_collection_reaches_existing_event_renderers() {
        let raw = json!({"start_jd":"2_0","end_jd":false,"aspects":[{
            "point_a":"owned first body","point_b":"owned second body","aspect":"free aspect label",
            "aspect_degrees":"45.5","julian_day":true,"iso_utc":"owned timestamp",
            "point_a_longitude":"-1.25","point_b_longitude":"361.5",
            "point_a_sign":"Ari","point_b_sign":"Pis",
            "point_a_retrograde":"off","point_b_retrograde":1
        }]});
        let collection: MundaneAspectsCollection =
            serde_json::from_value(raw).expect("stored collection admission");
        let canonical = serde_json::to_value(&collection).unwrap();
        assert_eq!(canonical["start_jd"], json!(20.0));
        assert_eq!(canonical["end_jd"], json!(0.0));
        assert_eq!(canonical["aspects"][0]["point_a_retrograde"], json!(false));
        let model = EventModel::Mundane(collection);
        let renderer = Renderer {
            envelope: false,
            warning_strings: &[],
        };
        for output in [
            renderer.json_service(&model),
            renderer.text_service(&model, &()),
        ] {
            let output = output.unwrap_or_else(|error| panic!("{}", error.message));
            assert_eq!(serde_json::from_str::<Value>(&output).unwrap(), canonical);
        }
        let refusal = renderer.xml_service(&model).unwrap_err();
        assert_eq!(refusal.code, crate::EXIT_INVALID_INPUT);
        assert!(
            refusal
                .message
                .contains("Unsupported model type: MundaneAspectsCollectionModel")
        );
    }
}
