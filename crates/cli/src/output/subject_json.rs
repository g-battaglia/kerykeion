//! Complete public subject JSON views for CLI presentation.
//!
//! Core storage serialization deliberately omits absent optional values. The CLI
//! exposes the public model dump instead: every declared field, including nulls,
//! in declaration order. These views borrow the original typed values, so units,
//! numeric bits, enum spellings and collection order are unchanged. They do not
//! validate, calculate or alter Core/Python serialization. Ordinary models stay
//! borrowed; shared node points retain Core's snapshot-before-serialization rule.

use kerykeion_core::foundation::models::{
    BaseSubject, ChartPoint, EphemerisWarning, PolarHouseFallback, Subject,
};
use kerykeion_core::subjects::chart_data::{AnySubject, DualChartData, SingleChartData};
use kerykeion_core::subjects::composite::{
    CompositeChartType, CompositeHouseAnchor, CompositeHouseFrame,
};
use kerykeion_core::techniques::progressions::SecondaryProgressionsResult;
use kerykeion_core::techniques::returns::ReturnType;
use serde::ser::{SerializeSeq, SerializeStruct};
use serde::{Serialize, Serializer};

// One ordered field-expression declaration owns each presentation shape. The
// serializer receives every public entry; Option::None remains JSON null.
// Native sidecars are declared separately and emitted only when present. Keeping
// both policies beside the ordered fields also derives the exact field count.
macro_rules! record_view {
    (
        $(#[$attribute:meta])*
        $visibility:vis struct $view:ident($model:ty), $schema:literal,
        |$value:ident| { $($field:ident: $expression:expr),* $(,)? }
        $(, optional { $($optional:ident),* $(,)? })?
    ) => {
        $(#[$attribute])*
        $visibility struct $view<'a>($visibility &'a $model);

        impl Serialize for $view<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let $value = self.0;
                let fields = [$(stringify!($field)),*].len()
                    $($(+ usize::from($value.$optional.is_some()))*)?;
                let mut record = serializer.serialize_struct($schema, fields)?;
                $(record.serialize_field(stringify!($field), &$expression)?;)*
                $($(if let Some(present) = &$value.$optional {
                    record.serialize_field(stringify!($optional), present)?;
                })*)?
                record.end()
            }
        }
    };
}

// A borrowed sequence applies the same record view to each existing item,
// without building an intermediate Vec or JSON object.
macro_rules! sequence_view {
    ($(#[$attribute:meta])* $visibility:vis $view:ident, $model:ty, $item:ident) => {
        $(#[$attribute])*
        $visibility struct $view<'a>($visibility &'a [$model]);

        impl Serialize for $view<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut sequence = serializer.serialize_seq(Some(self.0.len()))?;
                for value in self.0 {
                    sequence.serialize_element(&$item(value))?;
                }
                sequence.end()
            }
        }
    };
}

mod moon;
mod results;
mod sky;
mod transits;
pub(crate) use moon::MoonOverviewJson;
pub(crate) use results::{
    DualAspectsJson, EphemerisSampleJson, EphemerisSamplesJson, LunationsJson, PlanetaryNodesJson,
    RelationshipScoreJson, SingleAspectsJson,
};
pub(crate) use sky::{EclipsesJson, SunTimesJson};
pub(crate) use transits::{TransitEventsJson, TransitsRangeJson};

/// Borrow an optional duration using Core's existing ISO-8601 encoding.
/// Absent events serialize as null without creating a zero-length duration.
struct OptionalDurationJson<'a>(&'a Option<chrono::Duration>);
impl Serialize for OptionalDurationJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        kerykeion_core::foundation::utilities::iso_duration_opt::serialize(self.0, serializer)
    }
}

// Dated, composite and return classes share this literal public base schema.
// Expand it against each actual typed metadata owner; never synthesize a dated
// subject from optional metadata or copy the common field declaration.
macro_rules! subject_views {
    (|$value:ident| { $($field:ident: $expression:expr),* $(,)? }) => {
        record_view! {
            /// Borrow a dated subject as its complete, ordered public CLI dump.
            pub(crate) struct SubjectJson(Subject), "AstrologicalSubjectModel", |$value| {
                $($field: $expression,)*
                year: &$value.metadata.year,
                month: &$value.metadata.month,
                day: &$value.metadata.day,
                hour: &$value.metadata.hour,
                minute: &$value.metadata.minute,
                is_diurnal: &$value.is_diurnal,
            }
        }
        record_view! {
            struct BaseSubjectJson(BaseSubject), "AstrologicalBaseModel", |$value| {
                $($field: $expression,)*
            }
        }
    };
}

subject_views! {
    |value| {
        name: &value.name,
        city: &value.metadata.city,
        nation: &value.metadata.nation,
        lng: &value.metadata.lng,
        lat: &value.metadata.lat,
        altitude: &value.altitude,
        tz_str: &value.metadata.tz_str,
        iso_formatted_local_datetime: &value.metadata.iso_formatted_local_datetime,
        iso_formatted_utc_datetime: &value.metadata.iso_formatted_utc_datetime,
        julian_day: &value.metadata.julian_day,
        day_of_week: &value.metadata.day_of_week,
        zodiac_type: &value.zodiac_type,
        sidereal_mode: &value.sidereal_mode,
        houses_system_identifier: &value.houses_system_identifier,
        houses_system_name: &value.houses_system_name,
        perspective_type: &value.perspective_type,
        ayanamsa_value: &value.ayanamsa_value,
        custom_ayanamsa_t0: &value.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: &value.custom_ayanamsa_ayan_t0,
        nakshatra_ayanamsa: &value.nakshatra_ayanamsa,
        nakshatra_ayanamsa_value: &value.nakshatra_ayanamsa_value,
        sun: value.sun.as_ref().map(PointJson),
        moon: value.moon.as_ref().map(PointJson),
        mercury: value.mercury.as_ref().map(PointJson),
        venus: value.venus.as_ref().map(PointJson),
        mars: value.mars.as_ref().map(PointJson),
        jupiter: value.jupiter.as_ref().map(PointJson),
        saturn: value.saturn.as_ref().map(PointJson),
        uranus: value.uranus.as_ref().map(PointJson),
        neptune: value.neptune.as_ref().map(PointJson),
        pluto: value.pluto.as_ref().map(PointJson),
        ascendant: value.ascendant.as_ref().map(PointJson),
        descendant: value.descendant.as_ref().map(PointJson),
        medium_coeli: value.medium_coeli.as_ref().map(PointJson),
        imum_coeli: value.imum_coeli.as_ref().map(PointJson),
        chiron: value.chiron.as_ref().map(PointJson),
        earth: value.earth.as_ref().map(PointJson),
        pholus: value.pholus.as_ref().map(PointJson),
        mean_lilith: value.mean_lilith.as_ref().map(PointJson),
        true_lilith: value.true_lilith.as_ref().map(PointJson),
        interpolated_lilith: value.interpolated_lilith.as_ref().map(PointJson),
        mean_priapus: value.mean_priapus.as_ref().map(PointJson),
        true_priapus: value.true_priapus.as_ref().map(PointJson),
        interpolated_perigee: value.interpolated_perigee.as_ref().map(PointJson),
        white_moon: value.white_moon.as_ref().map(PointJson),
        ceres: value.ceres.as_ref().map(PointJson),
        pallas: value.pallas.as_ref().map(PointJson),
        juno: value.juno.as_ref().map(PointJson),
        vesta: value.vesta.as_ref().map(PointJson),
        eris: value.eris.as_ref().map(PointJson),
        sedna: value.sedna.as_ref().map(PointJson),
        haumea: value.haumea.as_ref().map(PointJson),
        makemake: value.makemake.as_ref().map(PointJson),
        ixion: value.ixion.as_ref().map(PointJson),
        orcus: value.orcus.as_ref().map(PointJson),
        quaoar: value.quaoar.as_ref().map(PointJson),
        cupido: value.cupido.as_ref().map(PointJson),
        hades: value.hades.as_ref().map(PointJson),
        zeus: value.zeus.as_ref().map(PointJson),
        kronos: value.kronos.as_ref().map(PointJson),
        apollon: value.apollon.as_ref().map(PointJson),
        admetos: value.admetos.as_ref().map(PointJson),
        vulkanus: value.vulkanus.as_ref().map(PointJson),
        poseidon: value.poseidon.as_ref().map(PointJson),
        fixed_stars: PointList(&value.fixed_stars),
        active_midpoints: PointList(&value.active_midpoints),
        pars_fortunae: value.pars_fortunae.as_ref().map(PointJson),
        pars_spiritus: value.pars_spiritus.as_ref().map(PointJson),
        pars_amoris: value.pars_amoris.as_ref().map(PointJson),
        pars_fidei: value.pars_fidei.as_ref().map(PointJson),
        vertex: value.vertex.as_ref().map(PointJson),
        anti_vertex: value.anti_vertex.as_ref().map(PointJson),
        first_house: PointJson(&value.first_house),
        second_house: PointJson(&value.second_house),
        third_house: PointJson(&value.third_house),
        fourth_house: PointJson(&value.fourth_house),
        fifth_house: PointJson(&value.fifth_house),
        sixth_house: PointJson(&value.sixth_house),
        seventh_house: PointJson(&value.seventh_house),
        eighth_house: PointJson(&value.eighth_house),
        ninth_house: PointJson(&value.ninth_house),
        tenth_house: PointJson(&value.tenth_house),
        eleventh_house: PointJson(&value.eleventh_house),
        twelfth_house: PointJson(&value.twelfth_house),
        mean_north_lunar_node: value.mean_north_lunar_node.as_ref().map(PointJson),
        true_north_lunar_node: value.true_north_lunar_node.as_ref().map(PointJson),
        mean_south_lunar_node: value.mean_south_lunar_node.as_ref().map(PointJson),
        true_south_lunar_node: value.true_south_lunar_node.as_ref().map(PointJson),
        houses_names_list: &value.houses_names_list,
        active_points: &value.active_points,
        ephemeris_warnings: WarningList(&value.ephemeris_warnings),
        polar_house_fallbacks: FallbackList(&value.polar_house_fallbacks),
        coincident_house_cusps: &value.coincident_house_cusps,
        lunar_phase: &value.lunar_phase,
        gauquelin_sector_cusps: &value.gauquelin_sector_cusps,
        nutation: &value.nutation,
    }
}

record_view! {
    /// Borrow a full progression result, applying the public subject view only
    /// to its nested chart; comparison records retain their existing serializers.
    pub(crate) struct SecondaryProgressionsJson(SecondaryProgressionsResult),
    "SecondaryProgressionsResultModel", |value| {
        natal_name: &value.natal_name,
        target_iso_utc_datetime: &value.target_iso_utc_datetime,
        ephemeris_iso_utc_datetime: &value.ephemeris_iso_utc_datetime,
        progressed_subject: SubjectJson(&value.progressed_subject),
        progressed_points: &value.progressed_points,
        progressed_to_natal_aspects: &value.progressed_to_natal_aspects,
    }
}

sequence_view! {
    /// Borrow subjects in their original list order, with complete public fields.
    pub(crate) SubjectsJson, Subject, SubjectJson
}

record_view! {
    /// Borrow a dated single chart, retaining all public fields and their nulls.
    /// Native return/composite sidecars are appended only when present.
    pub(crate) struct SingleChartDataJson(SingleChartData), "SingleChartDataModel", |value| {
        chart_type: &value.chart_type,
        subject: SubjectJson(&value.subject),
        aspects: &value.aspects,
        element_distribution: &value.element_distribution,
        quality_distribution: &value.quality_distribution,
        angularities: &value.angularities,
        stelliums: &value.stelliums,
        active_points: &value.active_points,
        active_aspects: &value.active_aspects,
    }, optional { single_return_type, composite_info }
}

record_view! {
    /// Borrow a dated dual chart in public declaration order, including nulls.
    /// Native return sidecars retain their original trailing order and omission.
    pub(crate) struct DualChartDataJson(DualChartData), "DualChartDataModel", |value| {
        chart_type: &value.chart_type,
        first_subject: SubjectJson(&value.first_subject),
        second_subject: SubjectJson(&value.second_subject),
        aspects: &value.aspects,
        house_comparison: &value.house_comparison,
        relationship_score: value.relationship_score.as_ref().map(RelationshipScoreJson),
        element_distribution: &value.element_distribution,
        quality_distribution: &value.quality_distribution,
        first_subject_angularities: &value.first_subject_angularities,
        first_subject_stelliums: &value.first_subject_stelliums,
        second_subject_angularities: &value.second_subject_angularities,
        second_subject_stelliums: &value.second_subject_stelliums,
        active_points: &value.active_points,
        active_aspects: &value.active_aspects,
    }, optional { second_return_type, first_return_type }
}

// Flatten only these known typed public class views. The common base owns no
// natal civil fields; each class appends its own fields in declaration order.
/// Borrow the actual composite class, including complete dated parent models.
#[derive(Serialize)]
pub(crate) struct CompositeSubjectJson<'a> {
    #[serde(flatten)]
    base: BaseSubjectJson<'a>,
    first_subject: SubjectJson<'a>,
    second_subject: SubjectJson<'a>,
    composite_chart_type: &'a CompositeChartType,
    house_anchor: &'a Option<CompositeHouseAnchor>,
    house_frame: &'a Option<CompositeHouseFrame>,
    is_diurnal: &'a Option<bool>,
}

impl<'a> CompositeSubjectJson<'a> {
    /// Project the existing composite without inventing dated base metadata.
    pub(crate) fn new(value: &'a kerykeion_core::subjects::composite::CompositeSubject) -> Self {
        Self {
            base: BaseSubjectJson(&value.subject),
            first_subject: SubjectJson(&value.first_subject),
            second_subject: SubjectJson(&value.second_subject),
            composite_chart_type: &value.composite_chart_type,
            house_anchor: &value.house_anchor,
            house_frame: &value.house_frame,
            is_diurnal: &value.subject.is_diurnal,
        }
    }
}

/// Borrow the return class's base, return type and optional sect classification.
#[derive(Serialize)]
pub(crate) struct ReturnSubjectJson<'a> {
    #[serde(flatten)]
    base: BaseSubjectJson<'a>,
    return_type: &'a ReturnType,
    is_diurnal: &'a Option<bool>,
}

impl<'a> ReturnSubjectJson<'a> {
    /// Project an existing return without calculating or adding natal civil fields.
    pub(crate) fn new(value: &'a kerykeion_core::techniques::returns::ReturnSubject) -> Self {
        Self {
            base: BaseSubjectJson(&value.subject),
            return_type: &value.return_type,
            is_diurnal: &value.subject.is_diurnal,
        }
    }
}

/// Borrow the actual canonical subject class, preserving its public field set.
/// Composite parents stay dated; optional base metadata never acquires dates.
struct AnySubjectJson<'a>(&'a AnySubject);

impl Serialize for AnySubjectJson<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            AnySubject::Dated(value) => SubjectJson(value).serialize(serializer),
            AnySubject::Composite(value) => CompositeSubjectJson::new(value).serialize(serializer),
            AnySubject::Return(value) => ReturnSubjectJson::new(value).serialize(serializer),
        }
    }
}

record_view! {
    /// Borrow canonical single-chart public fields, omitting native root sidecars.
    pub(crate) struct CanonicalSingleChartDataJson(SingleChartData<AnySubject>),
    "SingleChartDataModel", |value| {
        chart_type: &value.chart_type,
        subject: AnySubjectJson(&value.subject),
        aspects: &value.aspects,
        element_distribution: &value.element_distribution,
        quality_distribution: &value.quality_distribution,
        angularities: &value.angularities,
        stelliums: &value.stelliums,
        active_points: &value.active_points,
        active_aspects: &value.active_aspects,
    }
}

record_view! {
    /// Borrow canonical dual-chart public fields, omitting native root sidecars.
    pub(crate) struct CanonicalDualChartDataJson(DualChartData<AnySubject, AnySubject>),
    "DualChartDataModel", |value| {
        chart_type: &value.chart_type,
        first_subject: AnySubjectJson(&value.first_subject),
        second_subject: AnySubjectJson(&value.second_subject),
        aspects: &value.aspects,
        house_comparison: &value.house_comparison,
        relationship_score: value.relationship_score.as_ref().map(RelationshipScoreJson),
        element_distribution: &value.element_distribution,
        quality_distribution: &value.quality_distribution,
        first_subject_angularities: &value.first_subject_angularities,
        first_subject_stelliums: &value.first_subject_stelliums,
        second_subject_angularities: &value.second_subject_angularities,
        second_subject_stelliums: &value.second_subject_stelliums,
        active_points: &value.active_points,
        active_aspects: &value.active_aspects,
    }
}

record_view! {
    pub(crate) struct PointJson(ChartPoint), "KerykeionPointModel", |value| {
        name: &value.name,
        quality: &value.quality,
        element: &value.element,
        sign: &value.sign,
        sign_num: &value.sign_num,
        position: &value.position,
        abs_pos: &value.abs_pos,
        emoji: &value.emoji,
        point_type: &value.point_type,
        house: &value.house,
        retrograde: &value.retrograde,
        speed: &value.speed,
        motion_state: &value.motion_state,
        declination: &value.declination,
        ecliptic_latitude: &value.ecliptic_latitude,
        magnitude: &value.magnitude,
        source: &value.source,
        precision_class: &value.precision_class,
        ephemeris_coverage_start_jd: &value.ephemeris_coverage_start_jd,
        ephemeris_coverage_end_jd: &value.ephemeris_coverage_end_jd,
        source_reviewed: &value.source_reviewed,
        near_point: &value.near_point,
        orb: &value.orb,
        aspect: &value.aspect,
        longitude: &value.longitude,
        latitude: &value.latitude,
        degree: &value.degree,
        decan_number: &value.decan_number,
        decan_ruler: &value.decan_ruler,
        term_ruler: &value.term_ruler,
        essential_dignity: &value.essential_dignity,
        dignity_score: &value.dignity_score,
        nakshatra: &value.nakshatra,
        nakshatra_number: &value.nakshatra_number,
        nakshatra_pada: &value.nakshatra_pada,
        nakshatra_lord: &value.nakshatra_lord,
        gauquelin_sector: &value.gauquelin_sector,
        azimuth: &value.azimuth,
        altitude_above_horizon: &value.altitude_above_horizon,
        is_out_of_bounds: &value.is_out_of_bounds,
    }
}

record_view! {
    struct WarningJson(EphemerisWarning), "EphemerisWarningModel", |value| {
        code: &value.code,
        point_name: &value.point_name,
        body_id: &value.body_id,
        requested_jd: &value.requested_jd,
        message: &value.message,
        coverage_start_jd: &value.coverage_start_jd,
        coverage_end_jd: &value.coverage_end_jd,
    }
}

record_view! {
    struct FallbackJson(PolarHouseFallback), "PolarHouseFallbackModel", |value| {
        strategy: &value.strategy,
        requested_house_system_identifier: &value.requested_house_system_identifier,
        requested_house_system_name: &value.requested_house_system_name,
        used_house_system_identifier: &value.used_house_system_identifier,
        used_house_system_name: &value.used_house_system_name,
        latitude: &value.latitude,
        used_latitude: &value.used_latitude,
        threshold: &value.threshold,
        obliquity: &value.obliquity,
        affects: &value.affects,
        message: &value.message,
    }
}

sequence_view! {
    /// Borrow a point list with all public optional fields, preserving item order.
    pub(crate) PointList, ChartPoint, PointJson
}
sequence_view!(WarningList, EphemerisWarning, WarningJson);
sequence_view!(FallbackList, PolarHouseFallback, FallbackJson);

#[cfg(test)]
mod tests {
    use super::*;
    use kerykeion_core::foundation::{enums::HouseName, models::DatedMetadata};
    use serde_json::{Value, json};

    fn point(name: &str) -> ChartPoint {
        serde_json::from_value(json!({
            "name": name, "quality": "Cardinal", "element": "Fire", "sign": "Ari",
            "sign_num": 0, "position": 0.0, "abs_pos": 0.0, "emoji": "♈",
            "point_type": "AstrologicalPoint"
        }))
        .expect("minimal stored point")
    }

    fn subject() -> Subject {
        // Stored metadata is nominal input; this creates no instant or chart.
        let metadata = DatedMetadata {
            city: "Synthetic".into(),
            nation: "XX".into(),
            lng: 0.0,
            lat: 0.0,
            tz_str: "UTC".into(),
            iso_formatted_local_datetime: "2000-01-01T00:00:00+00:00".into(),
            iso_formatted_utc_datetime: "2000-01-01T00:00:00+00:00".into(),
            julian_day: 0.0,
            day_of_week: "Saturday".into(),
            year: 2000,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
        };
        let mut document = serde_json::to_value(metadata).expect("typed metadata");
        let fields = document.as_object_mut().expect("metadata object");
        fields.extend(
            json!({
                "name": "Synthetic", "zodiac_type": "Tropical",
                "houses_system_identifier": "P", "houses_system_name": "Synthetic houses",
                "perspective_type": "Apparent Geocentric",
                "houses_names_list": HouseName::ORDERED, "active_points": []
            })
            .as_object()
            .expect("minimal subject fields")
            .clone(),
        );
        for house in HouseName::ORDERED {
            let mut cusp = point(house.as_str());
            cusp.point_type = kerykeion_core::foundation::points::PointType::House;
            fields.insert(
                house.as_str().to_ascii_lowercase(),
                serde_json::to_value(cusp).expect("stored cusp"),
            );
        }
        serde_json::from_value(document).expect("minimal typed subject document")
    }

    #[test]
    fn aspect_views_reuse_complete_subject_fields_without_mutating_storage() {
        let mut first = subject();
        first.sun = Some(point("Sun"));
        let second = subject();
        let single = kerykeion_core::analysis::aspects::SingleChartAspects {
            subject: first.clone(),
            aspects: vec![],
            active_points: vec!["Sun".into()],
            active_aspects: vec![],
        };
        let dual = kerykeion_core::analysis::aspects::DualChartAspects {
            first_subject: first,
            second_subject: second,
            aspects: vec![],
            active_points: vec!["Sun".into()],
            active_aspects: vec![],
        };
        let stored = serde_json::to_value(&dual).unwrap();
        let single_json = serde_json::to_value(SingleAspectsJson(&single)).unwrap();
        let dual_json = serde_json::to_value(DualAspectsJson(&dual)).unwrap();
        assert_eq!(single_json["subject"], dual_json["first_subject"]);
        for name in ["first_subject", "second_subject"] {
            assert!(dual_json[name].get("moon").is_some_and(Value::is_null));
            assert!(
                dual_json[name]["first_house"]
                    .get("speed")
                    .is_some_and(Value::is_null)
            );
        }
        assert_eq!(dual_json["active_points"], json!(["Sun"]));
        assert_eq!(serde_json::to_value(&dual).unwrap(), stored);
    }

    #[test]
    fn relationship_view_retains_v1_null_details_and_v2_metadata() {
        use kerykeion_core::analysis::relationship::{
            RelationshipScore, RelationshipScoreDescription, ScoreBreakdownItem,
        };
        let score = RelationshipScore {
            score_value: 0,
            score_description: RelationshipScoreDescription::Minimal,
            is_destiny_sign: false,
            aspects: vec![],
            score_breakdown: vec![ScoreBreakdownItem {
                rule: "synthetic".into(),
                description: "Synthetic explanation".into(),
                points: 0,
                details: None,
            }],
            subjects: vec![subject(), subject()],
            v2: None,
        };
        let stored = serde_json::to_value(&score).unwrap();
        let presented = serde_json::to_value(RelationshipScoreJson(&score)).unwrap();
        assert_eq!(presented.as_object().unwrap().len(), 6);
        assert!(
            presented["score_breakdown"][0]
                .get("details")
                .is_some_and(Value::is_null)
        );
        assert!(
            presented["subjects"][0]
                .get("altitude")
                .is_some_and(Value::is_null)
        );
        assert_eq!(serde_json::to_value(&score).unwrap(), stored);
        let encoded = serde_json::to_string(&RelationshipScoreJson(&score)).unwrap();
        let positions: Vec<_> = [
            "score_value",
            "score_description",
            "is_destiny_sign",
            "aspects",
            "score_breakdown",
            "subjects",
        ]
        .map(|name| encoded.find(&format!("\"{name}\":")).unwrap())
        .into();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));

        // These are deliberately synthetic points; the pure scorer makes no
        // ephemeris call and supplies its own authoritative V2 metadata shape.
        let mut first = subject();
        first.sun = Some(point("Sun"));
        first.moon = Some(point("Moon"));
        first.ascendant = Some(point("Ascendant"));
        first.venus = Some(point("Venus"));
        first.mars = Some(point("Mars"));
        use kerykeion_core::foundation::points::AstrologicalPoint;
        first.active_points = vec![
            AstrologicalPoint::Sun,
            AstrologicalPoint::Moon,
            AstrologicalPoint::Ascendant,
            AstrologicalPoint::Venus,
            AstrologicalPoint::Mars,
        ];
        let v2 =
            kerykeion_core::analysis::relationship::RelationshipScoreFactoryV2::new(&first, &first)
                .unwrap()
                .get_relationship_score()
                .unwrap();
        let stored = serde_json::to_value(&v2).unwrap();
        let presented = serde_json::to_value(RelationshipScoreJson(&v2)).unwrap();
        for field in [
            "contacts",
            "destiny_bonus_awarded",
            "destiny_bonus_suppressed",
            "metadata",
            "positions",
            "subject_names",
        ] {
            assert_eq!(
                presented.get(field),
                stored.get(field),
                "unchanged V2 field {field}"
            );
        }
        assert_eq!(presented["metadata"]["algorithm"], "discepolo-score-v2");
    }

    #[test]
    fn sample_views_preserve_raw_star_omission_and_complete_model_points() {
        let mut negative_zero = point("second");
        negative_zero.abs_pos = -0.0;
        let mut samples = vec![kerykeion_core::techniques::ephemeris::EphemerisSample {
            date: "synthetic date".into(),
            planets: vec![negative_zero, point("first")],
            houses: vec![],
            fixed_stars: None,
            ephemeris_warnings: vec![],
            polar_house_fallbacks: vec![],
        }];
        let raw = serde_json::to_value(&samples).unwrap();
        let view = serde_json::to_value(EphemerisSamplesJson(&samples)).unwrap();
        assert!(view[0].get("fixed_stars").is_none());
        assert_eq!(view[0]["planets"][0]["name"], "second");
        assert_eq!(view[0]["planets"][1]["name"], "first");
        assert!(
            view[0]["planets"][0]
                .get("speed")
                .is_some_and(Value::is_null)
        );
        assert_eq!(
            view[0]["planets"][0]["abs_pos"].as_f64().unwrap().to_bits(),
            (-0.0_f64).to_bits()
        );
        assert_eq!(serde_json::to_value(&samples).unwrap(), raw);
        samples[0].apply_model_defaults();
        let view = serde_json::to_value(EphemerisSamplesJson(&samples)).unwrap();
        assert_eq!(view[0]["fixed_stars"], json!([]));
    }

    #[test]
    fn cli_view_emits_nulls_without_changing_core_storage() {
        let mut subject = subject();
        subject.sun = Some(point("Sun"));
        let raw = serde_json::to_value(&subject).expect("Core storage JSON");
        let view = serde_json::to_value(SubjectJson(&subject)).expect("CLI model JSON");
        for field in ["altitude", "ayanamsa_value", "moon", "lunar_phase"] {
            assert!(raw.get(field).is_none(), "Core must omit {field}");
            assert!(
                view.get(field).is_some_and(Value::is_null),
                "CLI must retain {field}"
            );
        }
        for field in ["house", "speed", "source_reviewed"] {
            assert!(
                raw["sun"].get(field).is_none(),
                "Core point must omit {field}"
            );
            assert!(
                view["sun"].get(field).is_some_and(Value::is_null),
                "CLI point must retain {field}"
            );
        }
        for field in [
            "fixed_stars",
            "active_midpoints",
            "ephemeris_warnings",
            "polar_house_fallbacks",
        ] {
            assert!(
                view[field].as_array().is_some_and(Vec::is_empty),
                "empty list {field}"
            );
        }
        assert!(serde_json::to_value(&subject).expect("Core storage again") == raw);
    }

    #[test]
    fn cli_point_keeps_signed_zero_unicode_and_python_float_spelling() {
        let mut point = point("Étoile🪐");
        point.abs_pos = -0.0;
        point.speed = Some(1e-7);
        let encoded = crate::chart_output::typed_ascii_json(&PointJson(&point))
            .expect("existing CLI formatter");
        assert!(encoded.is_ascii());
        assert!(encoded.contains("\\u00c9"));
        assert!(encoded.contains("\"abs_pos\": -0.0"));
        assert!(encoded.contains("\"speed\": 1e-07"));
        let decoded: Value = serde_json::from_str(&encoded).expect("formatted JSON");
        assert!(decoded["name"] == point.name && decoded["emoji"] == point.emoji);
        assert!(
            decoded["abs_pos"].as_f64().expect("longitude").to_bits() == point.abs_pos.to_bits()
        );
        assert!(
            decoded["speed"].as_f64().expect("speed").to_bits()
                == point.speed.expect("set speed").to_bits()
        );

        let compact = crate::chart_output::compact_model_json(&PointJson(&point))
            .expect("compact public model");
        let compact = std::str::from_utf8(&compact).expect("UTF-8 JSON");
        assert!(compact.contains("Étoile🪐"));
        assert!(compact.contains("\"abs_pos\":-0.0"));
        assert!(compact.contains("\"speed\":1e-07"));
        let compact_fields: Value = serde_json::from_str(compact).expect("formatted JSON");
        assert_eq!(compact_fields, decoded);
        assert!(
            compact_fields
                .as_object()
                .expect("compact point object")
                .keys()
                .eq(decoded.as_object().expect("pretty point object").keys())
        );
    }

    #[test]
    fn borrowed_lists_keep_item_order_and_existing_fields() {
        let mut subject = subject();
        subject.fixed_stars = vec![point("second"), point("first")];
        subject.active_midpoints = vec![point("later"), point("earlier")];
        let warning = EphemerisWarning {
            code: "second".into(),
            point_name: "Sun".into(),
            body_id: 0,
            requested_jd: 0.0,
            message: "Synthetic warning".into(),
            coverage_start_jd: None,
            coverage_end_jd: None,
        };
        subject.ephemeris_warnings = vec![
            warning.clone(),
            EphemerisWarning {
                code: "first".into(),
                ..warning
            },
        ];
        let fallback: PolarHouseFallback = serde_json::from_value(json!({
            "strategy": "substitute_system", "requested_house_system_identifier": "P",
            "used_house_system_identifier": "O", "latitude": 0.0, "used_latitude": 0.0,
            "affects": ["house_cusps", "angles"], "message": "second"
        }))
        .expect("minimal fallback record");
        subject.polar_house_fallbacks = vec![
            fallback.clone(),
            PolarHouseFallback {
                message: "first".into(),
                ..fallback
            },
        ];
        let raw = serde_json::to_value(&subject).expect("Core storage lists");
        let view = serde_json::to_value(SubjectJson(&subject)).expect("borrowed CLI lists");
        for (field, identity) in [
            ("fixed_stars", "name"),
            ("active_midpoints", "name"),
            ("ephemeris_warnings", "code"),
            ("polar_house_fallbacks", "message"),
        ] {
            let expected = raw[field].as_array().expect("Core sequence");
            let actual = view[field].as_array().expect("CLI sequence");
            assert!(
                expected.len() == 2 && actual.len() == expected.len(),
                "list length {field}"
            );
            assert!(
                actual
                    .iter()
                    .map(|item| &item[identity])
                    .eq(expected.iter().map(|item| &item[identity])),
                "item order {field}"
            );
            for (original, presented) in expected.iter().zip(actual) {
                assert!(
                    original
                        .as_object()
                        .expect("record")
                        .iter()
                        .all(|(key, value)| presented.get(key) == Some(value)),
                    "existing fields {field}"
                );
            }
        }
        assert!(view["ephemeris_warnings"][0]["coverage_start_jd"].is_null());
        assert!(view["polar_house_fallbacks"][0]["requested_house_system_name"].is_null());
    }
}
