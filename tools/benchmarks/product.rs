// Shared fixed-input product workload for backend-isolated diagnostic binaries.
// Not a replacement CLI. Both subjects are computed in dual workloads; no
// precomputed second chart, wall clock, geocoding or implicit data fallback.
// Samples retain only scalar timings, not result vectors or SVG documents.
use kerykeion_core::backend::EphemerisBackend;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::rendering::charts::{ChartDrawer, SvgRenderOptions};
use kerykeion_core::subjects::chart_data::{self, ChartDataOptions, ChartType};
use kerykeion_core::subjects::composite::{CompositeHouseAnchor, CompositeSubjectFactory};
use kerykeion_core::subjects::subject::{BirthData, create_subject};
use kerykeion_core::techniques::progressions::compute_progressed_subject;
use kerykeion_core::techniques::returns::{ReturnFactory, ReturnLocation, ReturnOptions};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Instant;

type Error = Box<dyn std::error::Error>;

/// Offline fixture: fixed civil dates, IANA time zones, east/north-positive
/// degrees. The common point set is ten planets and four chart angles; an
/// explicit full-points switch uses product defaults and reports omissions.
fn birth(second: bool, current: bool, full_points: bool) -> BirthData {
    BirthData {
        name: if current {
            "Fixed now"
        } else if second {
            "Bob"
        } else {
            "Ada"
        }
        .into(),
        year: Some(if current {
            2025
        } else if second {
            1988
        } else {
            1990
        }),
        month: Some(if current || second { 3 } else { 7 }),
        day: Some(if current {
            20
        } else if second {
            22
        } else {
            15
        }),
        hour: Some(if current {
            12
        } else if second {
            8
        } else {
            10
        }),
        minute: Some(if second {
            15
        } else if current {
            0
        } else {
            30
        }),
        lng: Some(if second { 9.19 } else { 12.5 }),
        lat: Some(if second { 45.46 } else { 41.9 }),
        city: Some(if second { "Milan" } else { "Rome" }.into()),
        nation: Some("IT".into()),
        tz_str: Some("Europe/Rome".into()),
        active_points: if full_points {
            None
        } else {
            Some(vec![
                AstrologicalPoint::Sun,
                AstrologicalPoint::Moon,
                AstrologicalPoint::Mercury,
                AstrologicalPoint::Venus,
                AstrologicalPoint::Mars,
                AstrologicalPoint::Jupiter,
                AstrologicalPoint::Saturn,
                AstrologicalPoint::Uranus,
                AstrologicalPoint::Neptune,
                AstrologicalPoint::Pluto,
                AstrologicalPoint::Ascendant,
                AstrologicalPoint::MediumCoeli,
                AstrologicalPoint::Descendant,
                AstrologicalPoint::ImumCoeli,
            ])
        },
        ..BirthData::default()
    }
}

/// Drive full subject/chart-data/render paths and print the last requested
/// document. stderr contains phase timings and actual backend/data identity.
/// `--quiet` still serializes/renders. Iterations reuse one backend and drop
/// each output promptly, allowing a bounded-memory long-lived process check.
#[allow(dead_code)] // Backend binaries may instead consume custom flags via run_with_args.
pub fn run<B: EphemerisBackend>(
    backend_id: &str,
    make: impl FnOnce(Option<PathBuf>, bool, Option<usize>) -> Result<B, Error>,
    memory: impl Fn(&B) -> Value,
) -> Result<(), Error> {
    run_with_args(backend_id, std::env::args().skip(1), make, memory)
}

/// Run with explicit arguments so a backend-specific binary can consume its own
/// admission options without mutating the process environment or other backends.
pub fn run_with_args<B: EphemerisBackend>(
    backend_id: &str,
    args: impl IntoIterator<Item = String>,
    make: impl FnOnce(Option<PathBuf>, bool, Option<usize>) -> Result<B, Error>,
    memory: impl Fn(&B) -> Value,
) -> Result<(), Error> {
    let mut args = args.into_iter();
    let command = args.next().unwrap_or_else(|| "natal".into());
    if ![
        "natal",
        "now",
        "synastry",
        "transit",
        "composite",
        "return",
        "progression",
    ]
    .contains(&command.as_str())
    {
        return Err("expected natal|now|synastry|transit|composite|return|progression".into());
    }
    let (mut data, mut grouped, mut as_json, mut quiet, mut full_points, mut iterations) =
        (None, false, false, false, false, 1usize);
    let mut cache_bytes = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data" => data = Some(PathBuf::from(args.next().ok_or("--data needs a path")?)),
            "--grouped" => grouped = true,
            "--cache-bytes" => {
                cache_bytes = Some(args.next().ok_or("--cache-bytes needs a count")?.parse()?)
            }
            "--json" => as_json = true,
            "--quiet" => quiet = true,
            "--full-points" => full_points = true,
            "--iterations" => {
                iterations = args.next().ok_or("--iterations needs a count")?.parse()?;
                if iterations == 0 {
                    return Err("iterations must be positive".into());
                }
            }
            _ => return Err(format!("unknown option {arg}").into()),
        }
    }
    if as_json && command != "natal" {
        return Err("--json supports full natal subject only".into());
    }
    let start = Instant::now();
    let backend = make(data, grouped, cache_bytes)?;
    let bind_ms = start.elapsed().as_secs_f64() * 1000.0;
    let identity = backend.data_identity();
    if !identity.source_is_requested {
        return Err(
            "actual backend source differs from requested data (refuse benchmark fallback)".into(),
        );
    }
    let mut total_calc = 0.0;
    let mut total_chart = 0.0;
    let mut total_render = 0.0;
    let mut output_bytes = 0;
    let mut warnings = 0;
    let mut point_count = 0;
    for iteration in 0..iterations {
        let start = Instant::now();
        let natal = create_subject(&backend, &birth(false, command == "now", full_points))?;
        let secondary = match command.as_str() {
            "synastry" | "composite" => {
                Some(create_subject(&backend, &birth(true, false, full_points))?)
            }
            "transit" => Some(create_subject(&backend, &birth(false, true, full_points))?),
            "progression" => Some(compute_progressed_subject(
                &backend,
                &natal,
                Some("2025-03-20T12:00:00+00:00"),
                None,
                Some("Progressed Ada"),
            )?),
            _ => None,
        };
        let returned = if command == "return" {
            let location = ReturnLocation::offline(
                Some(12.5),
                Some(41.9),
                Some("Europe/Rome"),
                Some("Rome".into()),
                Some("IT".into()),
                Some(0.0),
            )?;
            let factory =
                ReturnFactory::new(natal.clone(), location, false, ReturnOptions::default())?;
            Some(factory.next_return_from_year(&backend, 2025, "Solar")?)
        } else {
            None
        };
        total_calc += start.elapsed().as_secs_f64() * 1000.0;
        warnings = natal.ephemeris_warnings.len()
            + secondary.as_ref().map_or(0, |s| s.ephemeris_warnings.len())
            + returned
                .as_ref()
                .map_or(0, |r| r.subject.ephemeris_warnings.len());
        point_count = natal.active_points.len();
        let start = Instant::now();
        let options = ChartDataOptions::with_defaults();
        let chart = if as_json {
            None
        } else {
            Some(match command.as_str() {
                "composite" => {
                    let composite = CompositeSubjectFactory::new(
                        &natal,
                        secondary.as_ref().unwrap(),
                        None,
                        CompositeHouseAnchor::Auto,
                    )?
                    .midpoint()?;
                    chart_data::create_composite_chart_data(&composite, &options)?
                }
                "return" => chart_data::create_return_chart_data(
                    &natal,
                    returned.as_ref().unwrap(),
                    &options,
                )?,
                _ => chart_data::create_chart_data(
                    match command.as_str() {
                        "synastry" => ChartType::Synastry,
                        "transit" => ChartType::Transit,
                        "progression" => ChartType::Progression,
                        _ => ChartType::Natal,
                    },
                    &natal,
                    secondary.as_ref(),
                    &options,
                )?,
            })
        };
        total_chart += start.elapsed().as_secs_f64() * 1000.0;
        let start = Instant::now();
        let output = if let Some(chart) = &chart {
            ChartDrawer::new(chart)?
                .render_with_options(&SvgRenderOptions {
                    remove_css_variables: true,
                    ..Default::default()
                })?
                .svg
        } else {
            serde_json::to_string(&natal)?
        };
        total_render += start.elapsed().as_secs_f64() * 1000.0;
        output_bytes = output.len();
        if !backend.data_identity().source_is_requested {
            return Err("calculation used a different actual data source; refuse timing".into());
        }
        if !quiet && iteration + 1 == iterations {
            println!("{output}");
        }
        std::hint::black_box(output_bytes);
    }
    eprintln!(
        "{}",
        json!({"backend_id":backend_id,"identity":{"engine":format!("{:?}",identity.engine),"source":format!("{:?}",identity.source),"data_path":identity.data_path,"requested_source":format!("{:?}",identity.requested_source),"source_is_requested":identity.source_is_requested},"command":command,"iterations":iterations,
        "point_set":if full_points {"product-defaults"} else {"ten-planets-four-angles"},"active_points":point_count,"warnings":warnings,"output_bytes":output_bytes,
        "bind_ms":bind_ms,"calculation_ms_per_iteration":total_calc/iterations as f64,
        "chart_data_ms_per_iteration":total_chart/iterations as f64,"render_or_json_ms_per_iteration":total_render/iterations as f64,"memory":memory(&backend)})
    );
    Ok(())
}
