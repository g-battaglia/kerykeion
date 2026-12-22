//! Release-only, in-process Core workloads from the shared performance manifest.
//!
//! Input admission and reusable operands are prepared before measurement. Every
//! measured iteration executes the real typed operation and drops its result;
//! no astronomical values are serialized or retained by this tool.

use std::hint::black_box;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use kerykeion_core::analysis::relationship::ScoreVersion;
use kerykeion_core::backend::libephemeris::{
    HouseSpeedRing, LebValidationPolicy, LibEphemerisBackend, discovered_leb_directory,
};
use kerykeion_core::backend::session::configuration::PositionConfiguration;
use kerykeion_core::backend::{
    EclipseSearchService, EphemerisBackend, HeliacalService, LocalEclipseService, NodesService,
    OccultationService, PhenomenaService, RiseSetService, TwilightService,
};
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::sky::moon_phase::MoonPhaseOverview;
use kerykeion_core::sky::planetary_nodes::PlanetaryNodesCollection;
use kerykeion_core::subjects::chart_data::{ChartData, ChartDataOptions, ChartSubjectRef};
use kerykeion_core::subjects::composite::{CompositeHouseAnchor, CompositeSubject};
use kerykeion_core::subjects::subject::{BirthData, create_subject};
use kerykeion_core::techniques::ephemeris::{EphemerisRequest, SeriesBound};
use kerykeion_core::techniques::returns::{
    ReturnFactory, ReturnLocation, ReturnOptions, ReturnSubject,
};
use kerykeion_core::{ChartDataFactory, ChartDrawer, ChartDrawerOptions, Subject};
use serde_json::{Value, json};

type BenchResult<T = ()> = Result<T, Failure>;
type Workload<'a> = Box<dyn FnMut() -> BenchResult + 'a>;

#[derive(Debug)]
enum Failure {
    Missing(String),
    Error(String),
}

impl Failure {
    fn status(&self) -> &'static str {
        match self {
            Self::Missing(_) => "missing",
            Self::Error(_) => "error",
        }
    }

    fn label(&self) -> &str {
        match self {
            Self::Missing(label) | Self::Error(label) => label,
        }
    }
}

fn error(label: &str) -> Failure {
    Failure::Error(label.to_owned())
}

/// Preserve an actual failed call as failure without dumping result/error data.
fn checked<T, E>(value: Result<T, E>) -> BenchResult<T> {
    value.map_err(|_| error("typed_core_operation_failed"))
}

fn consume<T, E>(value: Result<T, E>) -> BenchResult {
    drop(black_box(checked(value)?));
    Ok(())
}

/// Share the actual operation between timing and untimed output comparison.
/// The timing closure never projects or serializes its result.
fn projected_workload<'a, T>(
    mut operation: impl FnMut() -> BenchResult<T> + 'a,
    output: Option<&'a mut Option<Value>>,
    project: impl Fn(T) -> BenchResult<Value> + 'a,
) -> Workload<'a> {
    match output {
        Some(output) => Box::new(move || {
            *output = Some(project(operation()?)?);
            Ok(())
        }),
        None => Box::new(move || consume(operation())),
    }
}

fn serialized_workload<'a, T: serde::Serialize>(
    operation: impl FnMut() -> BenchResult<T> + 'a,
    output: Option<&'a mut Option<Value>>,
) -> Workload<'a> {
    projected_workload(operation, output, |value| {
        checked(serde_json::to_value(value))
    })
}

/// Expose absent typed values where the Python factory supplies explicit nulls.
/// Leave the public Rust serializer and the timed call untouched.
fn write_missing_options(output: &mut Value, fields: &[(&str, bool)]) -> BenchResult {
    let object = output
        .as_object_mut()
        .ok_or_else(|| error("unexpected_typed_projection"))?;
    for &(name, absent) in fields {
        if absent {
            object.entry(name).or_insert(Value::Null);
        }
    }
    Ok(())
}

fn point_output(output: &mut Value, point: &ChartPoint) -> BenchResult {
    write_missing_options(
        output,
        &[
            ("speed", point.speed.is_none()),
            ("declination", point.declination.is_none()),
            ("magnitude", point.magnitude.is_none()),
            ("ecliptic_latitude", point.ecliptic_latitude.is_none()),
        ],
    )
}

fn subject_point_output(output: &mut Value, point: &ChartPoint) -> BenchResult {
    point_output(output, point)?;
    write_missing_options(
        output,
        &[
            ("house", point.house.is_none()),
            ("retrograde", point.retrograde.is_none()),
            ("motion_state", point.motion_state.is_none()),
            ("is_out_of_bounds", point.is_out_of_bounds.is_none()),
            ("source", point.source.is_none()),
            ("precision_class", point.precision_class.is_none()),
            (
                "ephemeris_coverage_start_jd",
                point.ephemeris_coverage_start_jd.is_none(),
            ),
            (
                "ephemeris_coverage_end_jd",
                point.ephemeris_coverage_end_jd.is_none(),
            ),
            ("source_reviewed", point.source_reviewed.is_none()),
            ("near_point", point.near_point.is_none()),
            ("orb", point.orb.is_none()),
            ("aspect", point.aspect.is_none()),
            ("longitude", point.longitude.is_none()),
            ("latitude", point.latitude.is_none()),
            ("degree", point.degree.is_none()),
            ("gauquelin_sector", point.gauquelin_sector.is_none()),
            ("azimuth", point.azimuth.is_none()),
            (
                "altitude_above_horizon",
                point.altitude_above_horizon.is_none(),
            ),
            ("decan_number", point.decan_number.is_none()),
            ("decan_ruler", point.decan_ruler.is_none()),
            ("term_ruler", point.term_ruler.is_none()),
            ("essential_dignity", point.essential_dignity.is_none()),
            ("dignity_score", point.dignity_score.is_none()),
            ("nakshatra", point.nakshatra.is_none()),
            ("nakshatra_number", point.nakshatra_number.is_none()),
            ("nakshatra_pada", point.nakshatra_pada.is_none()),
            ("nakshatra_lord", point.nakshatra_lord.is_none()),
        ],
    )
}

fn subject_fields<M>(output: &mut Value, subject: &Subject<M>) -> BenchResult {
    write_missing_options(
        output,
        &[
            ("altitude", subject.altitude.is_none()),
            ("sidereal_mode", subject.sidereal_mode.is_none()),
            ("ayanamsa_value", subject.ayanamsa_value.is_none()),
            ("custom_ayanamsa_t0", subject.custom_ayanamsa_t0.is_none()),
            (
                "custom_ayanamsa_ayan_t0",
                subject.custom_ayanamsa_ayan_t0.is_none(),
            ),
            (
                "gauquelin_sector_cusps",
                subject.gauquelin_sector_cusps.is_none(),
            ),
            ("nutation", subject.nutation.is_none()),
            ("lunar_phase", subject.lunar_phase.is_none()),
            ("nakshatra_ayanamsa", subject.nakshatra_ayanamsa.is_none()),
            (
                "nakshatra_ayanamsa_value",
                subject.nakshatra_ayanamsa_value.is_none(),
            ),
        ],
    )?;
    for name in AstrologicalPoint::ALL_NAMES {
        let key = checked(name.parse::<AstrologicalPoint>())?;
        if key.is_legacy_star_alias() {
            continue;
        }
        let field = key.key();
        if let Some(point) = subject.point(key) {
            subject_point_output(&mut output[field.as_str()], point)?;
        } else {
            write_missing_options(output, &[(&field, true)])?;
        }
    }
    for (name, point) in [
        ("first_house", &subject.first_house),
        ("second_house", &subject.second_house),
        ("third_house", &subject.third_house),
        ("fourth_house", &subject.fourth_house),
        ("fifth_house", &subject.fifth_house),
        ("sixth_house", &subject.sixth_house),
        ("seventh_house", &subject.seventh_house),
        ("eighth_house", &subject.eighth_house),
        ("ninth_house", &subject.ninth_house),
        ("tenth_house", &subject.tenth_house),
        ("eleventh_house", &subject.eleventh_house),
        ("twelfth_house", &subject.twelfth_house),
    ] {
        subject_point_output(&mut output[name], point)?;
    }
    for (index, point) in subject.fixed_stars.iter().enumerate() {
        subject_point_output(&mut output["fixed_stars"][index], point)?;
    }
    for (index, point) in subject.active_midpoints.iter().enumerate() {
        subject_point_output(&mut output["active_midpoints"][index], point)?;
    }
    for (index, warning) in subject.ephemeris_warnings.iter().enumerate() {
        write_missing_options(
            &mut output["ephemeris_warnings"][index],
            &[
                ("coverage_start_jd", warning.coverage_start_jd.is_none()),
                ("coverage_end_jd", warning.coverage_end_jd.is_none()),
            ],
        )?;
    }
    Ok(())
}

fn subject_output(subject: Subject) -> BenchResult<Value> {
    let mut output = checked(serde_json::to_value(&subject))?;
    subject_fields(&mut output, &subject)?;
    Ok(output)
}

fn composite_fields(output: &mut Value, composite: &CompositeSubject) -> BenchResult {
    subject_fields(output, &composite.subject)?;
    subject_fields(&mut output["first_subject"], &composite.first_subject)?;
    subject_fields(&mut output["second_subject"], &composite.second_subject)
}

fn chart_subject_fields(output: &mut Value, subject: ChartSubjectRef<'_>) -> BenchResult {
    match subject {
        ChartSubjectRef::Dated(subject) => subject_fields(output, subject),
        ChartSubjectRef::Composite(composite) => composite_fields(output, composite),
        ChartSubjectRef::Return(returned) => subject_fields(output, &returned.subject),
    }
}

fn score_fields(
    output: &mut Value,
    score: &kerykeion_core::analysis::relationship::RelationshipScore,
) -> BenchResult {
    for (index, subject) in score.subjects.iter().enumerate() {
        subject_fields(&mut output["subjects"][index], subject)?;
    }
    Ok(())
}

fn chart_data_output(chart: ChartData) -> BenchResult<Value> {
    use kerykeion_core::subjects::chart_data::DualChartData;

    fn dual_fields<'a, F, S>(output: &mut Value, chart: &'a DualChartData<F, S>) -> BenchResult
    where
        &'a F: Into<ChartSubjectRef<'a>>,
        &'a S: Into<ChartSubjectRef<'a>>,
    {
        chart_subject_fields(&mut output["first_subject"], (&chart.first_subject).into())?;
        chart_subject_fields(
            &mut output["second_subject"],
            (&chart.second_subject).into(),
        )?;
        write_missing_options(
            output,
            &[
                ("house_comparison", chart.house_comparison.is_none()),
                ("relationship_score", chart.relationship_score.is_none()),
            ],
        )?;
        if let Some(score) = &chart.relationship_score {
            score_fields(&mut output["relationship_score"], score)?;
        }
        Ok(())
    }

    Ok(match chart {
        ChartData::Single(chart) => {
            let mut output = checked(serde_json::to_value(&chart))?;
            subject_fields(&mut output["subject"], &chart.subject)?;
            output
        }
        ChartData::Dual(chart) => {
            let mut output = checked(serde_json::to_value(&chart))?;
            dual_fields(&mut output, &chart)?;
            output
        }
        ChartData::CanonicalSingle(chart) => {
            let mut output = checked(serde_json::to_value(chart.source_fields()))?;
            chart_subject_fields(&mut output["subject"], chart.subject.as_ref())?;
            output
        }
        ChartData::CanonicalDual(chart) => {
            let mut output = checked(serde_json::to_value(chart.source_fields()))?;
            dual_fields(&mut output, &chart)?;
            output
        }
    })
}

fn nodes_output(collection: PlanetaryNodesCollection) -> BenchResult<Value> {
    let mut output = checked(serde_json::to_value(&collection))?;
    let nodes = output["nodes"]
        .as_array_mut()
        .filter(|nodes| nodes.len() == collection.nodes.len())
        .ok_or_else(|| error("unexpected_typed_projection"))?;
    for (projected, node) in nodes.iter_mut().zip(&collection.nodes) {
        point_output(&mut projected["ascending_node"], &node.ascending_node)?;
        point_output(&mut projected["descending_node"], &node.descending_node)?;
        for (name, point) in [
            ("perihelion", &node.perihelion),
            ("aphelion", &node.aphelion),
            ("periapsis", &node.periapsis),
            ("apoapsis", &node.apoapsis),
        ] {
            let point = checked(point.try_read())?;
            point_output(&mut projected[name], &point)?;
        }
    }
    Ok(output)
}

fn moon_phase_output(overview: MoonPhaseOverview) -> BenchResult<Value> {
    let mut output = checked(serde_json::to_value(&overview))?;
    if let Some(detailed) = &overview.moon.detailed {
        write_missing_options(
            &mut output["moon"]["detailed"],
            &[
                ("position", detailed.position.is_none()),
                ("visibility", detailed.visibility.is_none()),
            ],
        )?;
    }
    if let Some(eclipse) = &overview.moon.next_lunar_eclipse {
        write_missing_options(
            &mut output["moon"]["next_lunar_eclipse"],
            &[("visibility_regions", eclipse.visibility_regions.is_none())],
        )?;
    }
    if let Some(eclipse) = overview
        .sun
        .as_ref()
        .and_then(|sun| sun.next_solar_eclipse.as_ref())
    {
        write_missing_options(
            &mut output["sun"]["next_solar_eclipse"],
            &[("visibility_regions", eclipse.visibility_regions.is_none())],
        )?;
    }
    Ok(output)
}

/// Capability bundle for this manifest, with raw calls kept in their adapters.
/// The shared workload stays monomorphized over the selected native engine.
trait BenchBackend:
    EphemerisBackend
    + PhenomenaService
    + NodesService
    + RiseSetService
    + EclipseSearchService
    + LocalEclipseService
    + TwilightService
    + OccultationService
    + HeliacalService
{
    fn calc_raw(&mut self, day: f64, body: i32, flags: i32) -> BenchResult<([f64; 6], i32)>;
    fn houses_raw(
        &mut self,
        day: f64,
        lat: f64,
        lng: f64,
        system: u8,
        flags: i32,
    ) -> BenchResult<HouseSpeedRing>;
}

impl BenchBackend for LibEphemerisBackend {
    fn calc_raw(&mut self, day: f64, body: i32, flags: i32) -> BenchResult<([f64; 6], i32)> {
        checked(self.calc_ut_raw(day, body, flags))
    }
    fn houses_raw(
        &mut self,
        day: f64,
        lat: f64,
        lng: f64,
        system: u8,
        flags: i32,
    ) -> BenchResult<HouseSpeedRing> {
        checked(self.facade_houses_ex2(
            day,
            lat,
            lng,
            system,
            flags,
            &PositionConfiguration {
                flags: None,
                zodiac: None,
                perspective: None,
                sidereal: None,
                observer: None,
            },
        ))
    }
}

fn text(value: &Value, key: &str) -> BenchResult<String> {
    value[key]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| error(&format!("manifest_string:{key}")))
}

fn number(value: &Value, key: &str) -> BenchResult<f64> {
    value[key]
        .as_f64()
        .filter(|value| value.is_finite())
        .ok_or_else(|| error(&format!("manifest_number:{key}")))
}

fn integer(value: &Value, key: &str) -> BenchResult<i32> {
    value[key]
        .as_i64()
        .and_then(|value| i32::try_from(value).ok())
        .ok_or_else(|| error(&format!("manifest_integer:{key}")))
}

fn strings(value: &Value, key: &str) -> BenchResult<Vec<String>> {
    value[key]
        .as_array()
        .ok_or_else(|| error(&format!("manifest_array:{key}")))?
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_owned)
                .ok_or_else(|| error(&format!("manifest_array_string:{key}")))
        })
        .collect()
}

fn points(value: &Value, key: &str) -> BenchResult<Vec<AstrologicalPoint>> {
    strings(value, key)?
        .iter()
        .map(|name| checked(name.parse()))
        .collect()
}

fn references(values: &[String]) -> Vec<&str> {
    values.iter().map(String::as_str).collect()
}

fn birth_data(defaults: &Value, overrides: Option<&Value>) -> BenchResult<BirthData> {
    let mut value = defaults.clone();
    let object = value
        .as_object_mut()
        .ok_or_else(|| error("manifest_subject_object"))?;
    if let Some(overrides) = overrides {
        for (key, value) in overrides
            .as_object()
            .ok_or_else(|| error("manifest_subject_overrides"))?
        {
            object.insert(key.clone(), value.clone());
        }
    }
    if value["online"] != false {
        return Err(error("benchmark_requires_offline_subject"));
    }
    let mut data = BirthData {
        name: text(&value, "name")?,
        year: Some(integer(&value, "year")?),
        month: Some(integer(&value, "month")?),
        day: Some(integer(&value, "day")?),
        hour: Some(integer(&value, "hour")?),
        minute: Some(integer(&value, "minute")?),
        lat: Some(number(&value, "lat")?),
        lng: Some(number(&value, "lng")?),
        tz_str: Some(text(&value, "tz_str")?),
        active_points: Some(points(&value, "active_points")?),
        online: false,
        ..BirthData::default()
    };
    if let Some(zodiac) = value["zodiac_type"].as_str() {
        data.zodiac_type = checked(zodiac.parse())?;
    }
    if let Some(mode) = value["sidereal_mode"].as_str() {
        data.sidereal_mode = Some(checked(mode.parse())?);
    }
    Ok(data)
}

fn return_factory(first: Subject, location: &BirthData) -> BenchResult<ReturnFactory> {
    checked(ReturnFactory::new(
        first,
        checked(ReturnLocation::offline(
            location.lng,
            location.lat,
            location.tz_str.as_deref(),
            None,
            None,
            None,
        ))?,
        false,
        ReturnOptions::default(),
    ))
}

/// Already-computed operands corresponding to workloads.py's chart_call setup.
enum ChartOperands {
    Natal(Subject),
    Synastry(Subject, Subject),
    Transit(Subject, Subject),
    Composite(CompositeSubject),
    Return(Subject, ReturnSubject),
    SingleReturn(ReturnSubject),
    Progression(Subject, Subject),
}

impl ChartOperands {
    fn prepare(
        backend: &impl EphemerisBackend,
        first: Subject,
        defaults: &Value,
        args: &Value,
    ) -> BenchResult<Self> {
        let factory = || -> BenchResult<ReturnFactory> {
            return_factory(first.clone(), &birth_data(&defaults["subject"], None)?)
        };
        Ok(match text(args, "chart_type")?.as_str() {
            "Natal" => Self::Natal(first),
            "Composite" => {
                let second = checked(create_subject(
                    backend,
                    &birth_data(&defaults["second_subject"], None)?,
                ))?;
                Self::Composite(checked(
                    checked(kerykeion_core::CompositeSubjectFactory::new(
                        &first,
                        &second,
                        None,
                        CompositeHouseAnchor::Auto,
                    ))?
                    .midpoint(),
                )?)
            }
            "DualReturnChart" => Self::Return(
                first.clone(),
                checked(factory()?.next_return_from_year(
                    backend,
                    integer(defaults, "return_year")?,
                    "Solar",
                ))?,
            ),
            "SingleReturnChart" => Self::SingleReturn(checked(factory()?.next_return_from_year(
                backend,
                integer(defaults, "return_year")?,
                "Solar",
            ))?),
            "Progression" => Self::Progression(
                first.clone(),
                checked(
                    kerykeion_core::techniques::progressions::compute_progressed_subject(
                        backend,
                        &first,
                        None,
                        Some(integer(defaults, "return_year")?),
                        None,
                    ),
                )?,
            ),
            kind @ ("Synastry" | "Transit") => {
                let second = checked(create_subject(
                    backend,
                    &birth_data(&defaults["second_subject"], None)?,
                ))?;
                if kind == "Synastry" {
                    Self::Synastry(first, second)
                } else {
                    Self::Transit(first, second)
                }
            }
            _ => return Err(Failure::Missing("chart_type".to_owned())),
        })
    }

    fn compute(&self) -> kerykeion_core::Result<ChartData> {
        let factory = ChartDataFactory::new();
        match self {
            Self::Natal(first) => factory.natal(first),
            // The shared historical workload measures the 6.x V1 score. The
            // application's default remains V2, which is a different operation.
            Self::Synastry(first, second) => factory.synastry_with_options(
                first,
                second,
                &ChartDataOptions {
                    score_version: ScoreVersion::V1,
                    ..ChartDataOptions::synastry_defaults()
                },
            ),
            Self::Transit(first, second) => factory.transit(first, second),
            Self::Composite(subject) => factory.composite(subject),
            Self::Return(first, returned) => factory.planetary_return(first, returned),
            Self::SingleReturn(returned) => factory.single_wheel_return(returned),
            Self::Progression(first, progressed) => factory.progression(first, progressed),
        }
    }
}

fn series_request(defaults: &Value, args: &Value) -> BenchResult<EphemerisRequest> {
    let base = birth_data(&defaults["subject"], None)?;
    let instant = |key| -> BenchResult<SeriesBound> {
        let parsed = checked(DateTime::parse_from_rfc3339(&text(args, key)?))?;
        Ok(SeriesBound::Instant(parsed.with_timezone(&Utc)))
    };
    Ok(EphemerisRequest {
        start: instant("start")?,
        end: instant("end")?,
        lat: base.lat.ok_or_else(|| error("manifest_lat"))?,
        lng: base.lng.ok_or_else(|| error("manifest_lng"))?,
        tz_str: base.tz_str.ok_or_else(|| error("manifest_tz"))?,
        active_points: base.active_points,
        ..EphemerisRequest::default()
    })
}

fn prepare<'a, B: BenchBackend>(
    backend: &'a mut B,
    case: &Value,
    defaults: &Value,
    output: Option<&'a mut Option<Value>>,
) -> BenchResult<Workload<'a>> {
    let args = &case["inputs"];
    let operation = text(case, "operation")?;
    if operation == "subject" {
        let data = birth_data(&defaults["subject"], args.get("subject"))?;
        return Ok(projected_workload(
            move || checked(create_subject(backend, &data)),
            output,
            subject_output,
        ));
    }
    match operation.as_str() {
        "motion" => {
            let name = text(args, "point_name")?;
            let speed = number(args, "speed")?;
            return Ok(serialized_workload(
                move || {
                    checked(Ok::<_, std::convert::Infallible>(
                        kerykeion_core::techniques::motion::classify_motion_state(
                            black_box(&name),
                            Some(black_box(speed)),
                            None,
                        ),
                    ))
                },
                output,
            ));
        }
        "ephe_calc_ut" => {
            let (jd, body, flags) = (
                number(args, "jd")?,
                integer(args, "body")?,
                integer(args, "flags")?,
            );
            return Ok(serialized_workload(
                move || backend.calc_raw(jd, body, flags),
                output,
            ));
        }
        "ephe_houses_ex2" => {
            let (jd, lat, lng, flags) = (
                number(args, "jd")?,
                number(args, "latitude")?,
                number(args, "longitude")?,
                integer(args, "flags")?,
            );
            let system = text(args, "house_system")?;
            let bytes = system.as_bytes();
            if bytes.len() != 1 || !bytes[0].is_ascii() {
                return Err(error("manifest_house_system"));
            }
            let system = bytes[0];
            return Ok(serialized_workload(
                move || backend.houses_raw(jd, lat, lng, system, flags),
                output,
            ));
        }
        "ephe_julday" => {
            let (year, month, day, hour, calendar) = (
                integer(args, "year")?,
                u8::try_from(integer(args, "month")?).map_err(|_| error("manifest_month"))?,
                u8::try_from(integer(args, "day")?).map_err(|_| error("manifest_day"))?,
                number(args, "hour")?,
                integer(args, "calendar")?,
            );
            return Ok(serialized_workload(
                move || {
                    checked(kerykeion_core::foundation::time::julian_day_calendar_real(
                        black_box(f64::from(year)),
                        black_box(f64::from(month)),
                        black_box(f64::from(day)),
                        black_box(hour),
                        calendar != 0,
                    ))
                },
                output,
            ));
        }
        _ => {}
    }

    // Search-only cases do not acquire unrelated natal data or backend state.
    match operation.as_str() {
        "lunations" | "ingresses" | "stations" | "void_of_course" | "mundane_aspects" => {
            let (start, end) = (text(args, "start")?, text(args, "end")?);
            let selectors = if operation == "lunations" {
                strings(args, "phases")?
            } else if operation == "void_of_course" {
                Vec::new()
            } else if operation == "mundane_aspects" {
                strings(args, "points")?
            } else {
                strings(args, "planets")?
            };
            let aspects = if operation == "mundane_aspects" {
                strings(args, "aspects")?
            } else {
                Vec::new()
            };
            return Ok(match operation.as_str() {
                "lunations" => projected_workload(
                    move || {
                        checked(
                            kerykeion_core::sky::lunations::LunationFinderFactory::from_iso_range(
                                backend,
                                &start,
                                &end,
                                Some(&references(&selectors)),
                                ZodiacType::Tropical,
                                None,
                            ),
                        )
                    },
                    output,
                    |collection| {
                        let mut output = checked(serde_json::to_value(&collection))?;
                        for (index, event) in collection.lunations.iter().enumerate() {
                            let projected = &mut output["lunations"][index];
                            point_output(&mut projected["sun"], &event.sun)?;
                            point_output(&mut projected["moon"], &event.moon)?;
                        }
                        Ok(output)
                    },
                ),
                "ingresses" => serialized_workload(
                    move || {
                        checked(
                            kerykeion_core::sky::ingresses::SignIngressFactory::from_iso_range(
                                backend,
                                &start,
                                &end,
                                Some(&references(&selectors)),
                                ZodiacType::Tropical,
                                None,
                            ),
                        )
                    },
                    output,
                ),
                "stations" => serialized_workload(
                    move || {
                        checked(
                            kerykeion_core::sky::stations::RetrogradeStationFactory::from_iso_range(
                                backend,
                                &start,
                                &end,
                                Some(&references(&selectors)),
                                ZodiacType::Tropical,
                                None,
                            ),
                        )
                    },
                    output,
                ),
                "void_of_course" => serialized_workload(
                    move || {
                        checked(
                            kerykeion_core::sky::void_of_course::VoidOfCourseMoonFactory::from_iso_range(
                                backend, &start, &end, ZodiacType::Tropical, None,
                            ),
                        )
                    },
                    output,
                ),
                _ => serialized_workload(
                    move || {
                        checked(
                        kerykeion_core::sky::mundane_aspects::MundaneAspectFactory::from_iso_range_backend(
                            backend,
                            &start,
                            &end,
                            kerykeion_core::sky::mundane_aspects::MundaneSearchOptions {
                                points: Some(&references(&selectors)),
                                aspects: Some(&references(&aspects)),
                                ..Default::default()
                            },
                        ),
                    )
                    },
                    output,
                ),
            });
        }
        "eclipses" => {
            let (year, count) = (integer(args, "start_year")?, integer(args, "count")?);
            return Ok(projected_workload(
                move || {
                    checked(kerykeion_core::sky::eclipses::search_global(
                        &kerykeion_core::sky::eclipses::BackendEclipses::new(
                            backend,
                            ZodiacType::Tropical,
                            None,
                        ),
                        Some(year),
                        i64::from(count),
                        ZodiacType::Tropical,
                        None,
                    ))
                },
                output,
                |collection| {
                    let mut output = checked(serde_json::to_value(&collection))?;
                    for (index, event) in collection.solar_eclipses.iter().enumerate() {
                        write_missing_options(
                            &mut output["solar_eclipses"][index],
                            &[
                                ("magnitude", event.magnitude.is_none()),
                                ("obscuration", event.obscuration.is_none()),
                            ],
                        )?;
                    }
                    Ok(output)
                },
            ));
        }
        "occultations" => {
            let (jd, count) = (number(args, "jd")?, integer(args, "count")?);
            let target =
                kerykeion_core::sky::occultations::OccultedBody::Id(integer(args, "planet_id")?);
            return Ok(serialized_workload(
                move || {
                    checked(kerykeion_core::sky::occultations::search_global(
                        &kerykeion_core::sky::occultations::BackendOccultations::new(backend),
                        jd,
                        &target,
                        i64::from(count),
                    ))
                },
                output,
            ));
        }
        "heliacal" => {
            let (jd, planet, lat, lng) = (
                number(args, "jd")?,
                text(args, "planet")?,
                number(args, "lat")?,
                number(args, "lng")?,
            );
            return Ok(serialized_workload(
                move || {
                    checked(kerykeion_core::sky::heliacal::next_heliacal_rising(
                        &kerykeion_core::sky::heliacal::BackendHeliacal::new(backend),
                        jd,
                        &planet,
                        kerykeion_core::sky::heliacal::HeliacalObservation {
                            latitude: Some(lat),
                            longitude: Some(lng),
                            ..Default::default()
                        },
                    ))
                },
                output,
            ));
        }
        "sun_times" | "planetary_hours" => {
            let (year, month, day, lat, lng, zone) = (
                integer(args, "year")?,
                integer(args, "month")?,
                integer(args, "day")?,
                number(args, "latitude")?,
                number(args, "longitude")?,
                text(args, "tz_str")?,
            );
            if operation == "sun_times" {
                return Ok(projected_workload(
                    move || {
                        checked(kerykeion_core::sky::sun_times::SunTimesFactory::from_date(
                            year, month, day, lat, lng, &zone, backend,
                        ))
                    },
                    output,
                    |times| {
                        let mut output = checked(serde_json::to_value(&times))?;
                        write_missing_options(
                            &mut output,
                            &[
                                ("astronomical_dawn", times.astronomical_dawn.is_none()),
                                ("astronomical_dusk", times.astronomical_dusk.is_none()),
                            ],
                        )?;
                        Ok(output)
                    },
                ));
            }
            let (hour, minute) = (integer(args, "hour")?, integer(args, "minute")?);
            return Ok(serialized_workload(
                move || {
                    checked(
                        kerykeion_core::sky::planetary_hours::PlanetaryHoursFactory::from_datetime(
                            kerykeion_core::sky::planetary_hours::PlanetaryHoursInput {
                                site: kerykeion_core::sky::sun_times::SunTimesInput {
                                    date: [year, month, day],
                                    latitude: lat,
                                    longitude: lng,
                                    timezone: &zone,
                                },
                                hour,
                                minute,
                            },
                            backend,
                        ),
                    )
                },
                output,
            ));
        }
        "ephemeris" => {
            let request = series_request(defaults, args)?;
            return Ok(projected_workload(
                move || {
                    checked(
                        kerykeion_core::techniques::ephemeris::create_series_subjects(
                            backend, &request,
                        ),
                    )
                },
                output,
                |subjects| {
                    let mut output = checked(serde_json::to_value(&subjects))?;
                    for (index, subject) in subjects.iter().enumerate() {
                        subject_fields(&mut output[index], subject)?;
                    }
                    Ok(output)
                },
            ));
        }
        _ => {}
    }

    let first_data = birth_data(&defaults["subject"], None)?;
    let first = checked(create_subject(backend, &first_data))?;
    Ok(match operation.as_str() {
        "composite" => {
            let second = checked(create_subject(
                backend,
                &birth_data(&defaults["second_subject"], None)?,
            ))?;
            projected_workload(
                move || {
                    checked(
                        checked(kerykeion_core::CompositeSubjectFactory::new(
                            &first,
                            &second,
                            None,
                            CompositeHouseAnchor::Auto,
                        ))?
                        .midpoint(),
                    )
                },
                output,
                |composite| {
                    let mut output = checked(serde_json::to_value(&composite))?;
                    composite_fields(&mut output, &composite)?;
                    Ok(output)
                },
            )
        }
        "relocated" => {
            let (lat, lng, city, nation, zone) = (
                number(args, "lat")?,
                number(args, "lng")?,
                text(args, "city")?,
                text(args, "nation")?,
                text(args, "tz_str")?,
            );
            projected_workload(
                move || {
                    checked(kerykeion_core::subjects::composite::relocate_subject(
                        backend,
                        &first,
                        lat,
                        lng,
                        &city,
                        Some(&nation),
                        Some(&zone),
                    ))
                },
                output,
                subject_output,
            )
        }
        "chart_data" | "svg" => {
            let operands = ChartOperands::prepare(backend, first, defaults, args)?;
            if operation == "chart_data" {
                projected_workload(
                    move || checked(operands.compute()),
                    output,
                    chart_data_output,
                )
            } else {
                let data = checked(operands.compute())?;
                let options = ChartDrawerOptions {
                    style: checked(kerykeion_core::rendering::charts::ChartStyle::parse(&text(
                        args, "style",
                    )?))?,
                    ..ChartDrawerOptions::default()
                };
                projected_workload(
                    move || {
                        checked(
                            checked(ChartDrawer::with_options(&data, options.clone()))?.render(),
                        )
                    },
                    output,
                    |chart| Ok(Value::String(chart.svg)),
                )
            }
        }
        "report" | "context" => {
            let data = checked(ChartDataFactory::new().natal(&first))?;
            serialized_workload(
                move || match (&data, operation.as_str()) {
                    (ChartData::Single(data), "report") => checked(
                        kerykeion_core::reports::report::ReportGenerator::with_defaults(
                            kerykeion_core::reports::report::ReportModel::SingleChart(data),
                        )
                        .generate_report(None, None),
                    ),
                    (ChartData::Single(data), _) => {
                        Ok(kerykeion_core::subjects::context::to_context(
                            kerykeion_core::subjects::context::ContextValue::SingleChartData(data),
                        ))
                    }
                    _ => Err(error("unexpected_natal_chart_shape")),
                },
                output,
            )
        }
        "aspects" => {
            let options = kerykeion_core::analysis::aspects::AspectOptions::default();
            projected_workload(
                move || {
                    checked(kerykeion_core::analysis::aspects::single_chart_aspects(
                        &first, &options,
                    ))
                },
                output,
                |aspects| {
                    let mut output = checked(serde_json::to_value(&aspects))?;
                    subject_fields(&mut output["subject"], &aspects.subject)?;
                    Ok(output)
                },
            )
        }
        "dominants" => {
            let options = kerykeion_core::analysis::dominants::DominantsConfig::default();
            serialized_workload(
                move || {
                    checked(
                        kerykeion_core::analysis::dominants::DominantsFactory::from_subject(
                            &first,
                            kerykeion_core::analysis::dominants::DominantSelection::Method(
                                kerykeion_core::analysis::dominants::DominantMethod::Modern,
                            ),
                            &options,
                            None,
                        ),
                    )
                },
                output,
            )
        }
        "horary" => serialized_workload(
            move || {
                checked(
                    kerykeion_core::analysis::horary::HoraryIndicatorsFactory::from_subject(
                        &first, None,
                    ),
                )
            },
            output,
        ),
        "receptions" => serialized_workload(
            move || {
                checked(
                    kerykeion_core::analysis::receptions::MutualReceptionsFactory::from_subject(
                        &first,
                    ),
                )
            },
            output,
        ),
        "relationship_score" => {
            let second = checked(create_subject(
                backend,
                &birth_data(&defaults["second_subject"], None)?,
            ))?;
            projected_workload(
                move || {
                    checked(
                        checked(
                            kerykeion_core::analysis::relationship::RelationshipScoreFactoryV1::new(
                                &first, &second, true, None,
                            ),
                        )?
                        .get_relationship_score(),
                    )
                },
                output,
                |score| {
                    let mut output = checked(serde_json::to_value(&score))?;
                    score_fields(&mut output, &score)?;
                    Ok(output)
                },
            )
        }
        "house_comparison" => {
            let second = checked(create_subject(
                backend,
                &birth_data(&defaults["second_subject"], None)?,
            ))?;
            serialized_workload(
                move || {
                    checked(
                        checked(
                            kerykeion_core::analysis::house_comparison::HouseComparisonFactory::new(
                                &first, &second, None,
                            ),
                        )?
                        .get_house_comparison(),
                    )
                },
                output,
            )
        }
        "fixed_stars" => {
            let catalog: Vec<_> = LibEphemerisBackend::fixed_star_catalog_metadata()
                .into_iter()
                .map(|(name, nomenclature, hip, magnitude)| {
                    kerykeion_core::sky::fixed_stars::FixedStarMetadata::new(
                        &name,
                        Some(hip),
                        Some(&nomenclature),
                        Some(magnitude),
                    )
                })
                .collect();
            projected_workload(
                move || {
                    checked(kerykeion_core::sky::fixed_stars::find_prominent_stars(
                        &first, &catalog, backend, 1.0,
                    ))
                },
                output,
                |stars| {
                    let mut output = checked(serde_json::to_value(&stars))?;
                    for (index, star) in stars.iter().enumerate() {
                        write_missing_options(
                            &mut output[index],
                            &[("ecliptic_latitude", star.ecliptic_latitude.is_none())],
                        )?;
                    }
                    Ok(output)
                },
            )
        }
        "phenomena" | "nodes" => {
            let planets = strings(args, "planets")?;
            let method = if operation == "nodes" {
                text(args, "method")?
            } else {
                String::new()
            };
            if operation == "nodes" {
                projected_workload(
                    move || {
                        checked(
                            kerykeion_core::sky::planetary_nodes::PlanetaryNodesFactory::from_subject(
                                backend,
                                &first,
                                &method,
                                Some(&references(&planets)),
                            ),
                        )
                    },
                    output,
                    nodes_output,
                )
            } else {
                serialized_workload(
                    move || {
                        checked(
                            kerykeion_core::sky::phenomena::PlanetaryPhenomenaFactory::from_subject(
                                backend,
                                &first,
                                Some(&references(&planets)),
                                None,
                            ),
                        )
                    },
                    output,
                )
            }
        }
        "moon_phase" => projected_workload(
            move || {
                checked(
                    kerykeion_core::sky::moon_phase::MoonPhaseDetailsFactory::from_subject(
                        backend, &first, false, 0,
                    ),
                )
            },
            output,
            moon_phase_output,
        ),
        "transits" => {
            let samples = checked(
                kerykeion_core::techniques::ephemeris::create_series_subjects(
                    backend,
                    &series_request(defaults, args)?,
                ),
            )?;
            // Factory construction is part of each Python workload iteration.
            projected_workload(
                move || {
                    checked(
                        checked(kerykeion_core::techniques::transits::TransitsFactory::new(
                            first.clone(),
                            samples.clone(),
                            kerykeion_core::techniques::transits::TransitsRequest::default(),
                        ))?
                        .transit_events(),
                    )
                },
                output,
                |collection| {
                    let mut output = checked(serde_json::to_value(&collection))?;
                    if let Some(subject) = &collection.subject {
                        subject_fields(&mut output["subject"], subject)?;
                    }
                    for (index, event) in collection.events.iter().enumerate() {
                        write_missing_options(
                            &mut output["events"][index],
                            &[
                                ("applying_start", event.applying_start.is_none()),
                                ("separating_end", event.separating_end.is_none()),
                                ("orb_rate", event.orb_rate.is_none()),
                            ],
                        )?;
                    }
                    Ok(output)
                },
            )
        }
        "astrocartography" => {
            let options = kerykeion_core::sky::astro_cartography::AcgOptions {
                step: number(args, "step")?,
                planets: Some(strings(args, "planets")?),
                ..Default::default()
            };
            serialized_workload(
                move || {
                    checked(
                        kerykeion_core::sky::astro_cartography::AstroCartographyFactory::compute(
                            backend, &first, &options,
                        ),
                    )
                },
                output,
            )
        }
        "returns" => {
            let factory = return_factory(first, &first_data)?;
            let (year, kind) = (integer(args, "year")?, text(args, "return_type")?);
            projected_workload(
                move || checked(factory.next_return_from_year(backend, year, &kind)),
                output,
                |returned| {
                    let mut output = checked(serde_json::to_value(&returned))?;
                    subject_fields(&mut output, &returned.subject)?;
                    Ok(output)
                },
            )
        }
        "progressions" => {
            let year = integer(args, "target_year")?;
            projected_workload(
                move || {
                    checked(
                        kerykeion_core::techniques::progressions::compute_progressed_subject(
                            backend,
                            &first,
                            None,
                            Some(year),
                            None,
                        ),
                    )
                },
                output,
                subject_output,
            )
        }
        "profections" => {
            let target = text(args, "target_date")?;
            let before = i64::from(integer(args, "years_before")?);
            let after = i64::from(integer(args, "years_after")?);
            serialized_workload(
                move || {
                    checked(
                        kerykeion_core::techniques::profections::ProfectionsFactory::from_subject(
                            &first,
                            Some(&target),
                            before,
                            after,
                        ),
                    )
                },
                output,
            )
        }
        "firdaria" => {
            let target = text(args, "target_date")?;
            let cap = i64::from(integer(args, "life_cap_years")?);
            serialized_workload(
                move || {
                    checked(
                        kerykeion_core::techniques::firdaria::FirdariaFactory::from_subject(
                            &first,
                            Some(&target),
                            cap,
                        ),
                    )
                },
                output,
            )
        }
        "directions" => {
            let options = kerykeion_core::techniques::primary_directions::PrimaryDirectionOptions {
                max_years: number(args, "max_years")?,
                aspects: Some(strings(args, "aspects")?),
                ..Default::default()
            };
            serialized_workload(
                move || {
                    checked(kerykeion_core::techniques::primary_directions::compute(
                        backend, &first, &options,
                    ))
                },
                output,
            )
        }
        _ => return Err(Failure::Missing(format!("operation:{operation}"))),
    })
}

struct Arguments {
    case: String,
    manifest: PathBuf,
    smoke: bool,
    compare_output: bool,
    repetitions: usize,
    seconds: f64,
}

fn arguments() -> BenchResult<Arguments> {
    let mut case = None;
    let mut manifest = PathBuf::from("tools/perf/manifest.json");
    let mut smoke = false;
    let mut compare_output = false;
    let mut repetitions = 30;
    let mut seconds: f64 = 2.0;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        if flag == "--smoke" {
            smoke = true;
            continue;
        }
        if flag == "--compare-output" {
            compare_output = true;
            continue;
        }
        let value = args.next().ok_or_else(|| error("missing_argument_value"))?;
        match flag.as_str() {
            "--case" => case = Some(value),
            "--manifest" => manifest = PathBuf::from(value),
            "--min-repetitions" => {
                repetitions = value.parse().map_err(|_| error("invalid_repetitions"))?;
                if repetitions < 30 {
                    return Err(error("minimum_repetitions_is_30"));
                }
            }
            "--min-seconds" => {
                seconds = value.parse().map_err(|_| error("invalid_seconds"))?;
                if !seconds.is_finite() || seconds < 2.0 {
                    return Err(error("minimum_seconds_is_2"));
                }
            }
            _ => return Err(error("unknown_argument")),
        }
    }
    if smoke && compare_output {
        return Err(error("smoke_and_output_modes_are_exclusive"));
    }
    Ok(Arguments {
        case: case.ok_or_else(|| error("missing_case"))?,
        manifest,
        smoke,
        compare_output,
        repetitions,
        seconds,
    })
}

fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    let index = (sorted.len() - 1) as f64 * fraction;
    let lo = index.floor() as usize;
    let hi = index.ceil() as usize;
    sorted[lo] + (sorted[hi] - sorted[lo]) * index.fract()
}

// Some pure operations finish within one macOS clock tick. Time a calibrated
// 100-millisecond batch, then normalize each sample per real call; never serialize
// a zero-time median or allocate one sample per nanosecond-scale operation.
// This matches the Python worker; the duration/sample minima and spread gate
// remain unchanged.
fn sample_batch(workload: &mut Workload<'_>) -> BenchResult<usize> {
    let mut batch = 1;
    loop {
        let start = Instant::now();
        for _ in 0..batch {
            workload()?;
        }
        if start.elapsed() >= Duration::from_millis(100) || batch >= 1_048_576 {
            return Ok(batch);
        }
        batch *= 2;
    }
}

fn measure(args: &Arguments) -> BenchResult<Value> {
    if cfg!(debug_assertions) {
        return Err(error("release_build_required"));
    }
    let manifest: Value = checked(serde_json::from_slice(&checked(std::fs::read(
        &args.manifest,
    ))?))?;
    let case = manifest["cases"]
        .as_array()
        .ok_or_else(|| error("manifest_cases"))?
        .iter()
        .find(|case| case["id"].as_str() == Some(&args.case))
        .ok_or_else(|| Failure::Missing("case_not_in_manifest".to_owned()))?;
    if !case["surfaces"]
        .as_array()
        .is_some_and(|surfaces| surfaces.iter().any(|surface| surface == "core"))
    {
        return Err(Failure::Missing("case_has_no_core_surface".to_owned()));
    }
    if manifest["method"]["sample_target_ns"].as_u64() != Some(100_000_000) {
        return Err(error("unsupported_sampling_window"));
    }
    let request = std::env::var("KERYKEION_BACKEND").ok();
    use kerykeion_core::backend::engine_selection::{EngineKind, resolve_engine};
    if checked(resolve_engine(request.as_deref()))? != EngineKind::LibEphemeris {
        return Err(error("unsupported_backend"));
    }
    if case["source_backend"].as_str() != Some("libephemeris") {
        return Err(error("manifest_backend_mismatch"));
    }
    // Match the Python SDK's reviewed-image provenance. Hash the
    // loaded bytes against the SDK release manifest before timing;
    // never infer review from a filename or the benchmark inputs.
    let directory = checked(discovered_leb_directory(None))?;
    let expected = libephemeris_core::download::DATA_FILES
        .iter()
        .map(|asset| (directory.join(asset.name()), asset.sha256().to_owned()))
        .collect();
    let mut backend = LibEphemerisBackend::with_discovered_cumulative_setup_with_validation(
        Default::default(),
        LebValidationPolicy::StrictManifest(expected),
    )
    .map_err(|_| error("verified_leb_setup_failed"))?;
    execute(args, &manifest, case, &mut backend)
}

fn execute(
    args: &Arguments,
    manifest: &Value,
    case: &Value,
    backend: &mut impl BenchBackend,
) -> BenchResult<Value> {
    if args.compare_output {
        let mut output = None;
        prepare(backend, case, &manifest["defaults"], Some(&mut output))?()?;
        return Ok(json!({
            "case": args.case,
            "status": "ok",
            "value": output.ok_or_else(|| error("missing_projected_output"))?,
            "build_debug_assertions": cfg!(debug_assertions),
        }));
    }
    let workload = prepare(backend, case, &manifest["defaults"], None)?;
    measure_workload(args, manifest, workload)
}

/// Time the same prepared typed operation independently of its native engine.
fn measure_workload(
    args: &Arguments,
    manifest: &Value,
    mut workload: Workload<'_>,
) -> BenchResult<Value> {
    if args.smoke {
        workload()?;
        return Ok(json!({
            "case": args.case,
            "status": "ok",
            "smoke": true,
            "build_debug_assertions": cfg!(debug_assertions),
        }));
    }
    let warmup_calls = manifest["method"]["warmup"]
        .as_u64()
        .filter(|calls| *calls > 0)
        .ok_or_else(|| error("invalid_warmup_calls"))?;
    let warmup_seconds = number(&manifest["method"], "min_warmup_seconds")?;
    if warmup_seconds < 2.0 {
        return Err(error("minimum_warmup_seconds_is_2"));
    }
    let warmup_minimum = Duration::from_secs_f64(warmup_seconds);
    let warmup_start = Instant::now();
    let mut warmed_calls = 0_u64;
    while warmed_calls < warmup_calls || warmup_start.elapsed() < warmup_minimum {
        workload()?;
        warmed_calls += 1;
    }
    let warmup_elapsed = warmup_start.elapsed();
    let batch = sample_batch(&mut workload)?;
    let minimum = Duration::from_secs_f64(args.seconds);
    let mut elapsed = Duration::ZERO;
    let mut samples = Vec::new();
    while samples.len() < args.repetitions || elapsed < minimum {
        let start = Instant::now();
        for _ in 0..batch {
            workload()?;
        }
        let window = start.elapsed();
        samples.push(window.as_nanos() as f64 / batch as f64);
        // Match the Python worker: only measured real-call windows satisfy
        // the duration minimum; sample storage and loop bookkeeping do not.
        elapsed += window;
    }
    let elapsed_ns = elapsed.as_nanos();
    samples.sort_unstable_by(f64::total_cmp);
    let median_ns = percentile(&samples, 0.5);
    let spread_pct = 100.0 * (percentile(&samples, 0.9) - percentile(&samples, 0.1)) / median_ns;
    Ok(json!({
        "case": args.case,
        "status": "ok",
        "build_debug_assertions": cfg!(debug_assertions),
        "repetitions": samples.len() * batch,
        "warmup_calls": warmed_calls,
        "warmup_elapsed_ns": warmup_elapsed.as_nanos(),
        "sample_count": samples.len(),
        "sample_batch_size": batch,
        "sample_target_ns": 100_000_000,
        "sampling": "median of normalized real-call batches",
        "elapsed_ns": elapsed_ns,
        "median_ns": median_ns,
        "spread_pct": spread_pct,
    }))
}

fn failure_output(case: &str, failure: &Failure) -> Value {
    json!({
        "case": case,
        "status": failure.status(),
        "error": failure.label(),
        "build_debug_assertions": cfg!(debug_assertions),
        "repetitions": 0,
        "elapsed_ns": 0,
        "median_ns": null,
        "spread_pct": null,
    })
}

fn main() {
    let args = match arguments() {
        Ok(args) => args,
        Err(failure) => {
            println!("{}", failure_output("", &failure));
            std::process::exit(1);
        }
    };
    match measure(&args) {
        Ok(result) => println!("{result}"),
        Err(failure) => {
            println!("{}", failure_output(&args.case, &failure));
            std::process::exit(1);
        }
    }
}
