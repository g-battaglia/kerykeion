//! Consumer imports from the Core theme modules and root entry points.

use kerykeion_core::analysis::{aspects, relationship};
use kerykeion_core::backend::{EngineId, EphemerisBackend, calendar};
use kerykeion_core::configuration::{settings, translations};
use kerykeion_core::foundation::{angles, enums, models, systems};
use kerykeion_core::rendering::{aspect_grids, charts};
use kerykeion_core::reports::report;
use kerykeion_core::sky::{eclipses, sun_times};
use kerykeion_core::subjects::chart_data;
use kerykeion_core::techniques::{primary_directions, returns};
use kerykeion_core::{
    AstrologicalSubjectFactory, ChartData, ChartDataFactory, ChartDataOptions, ChartDrawer,
    ChartDrawerOptions, CompositeSubjectFactory, KerykeionError, Result, Subject, SubjectBuilder,
    SvgRenderOptions,
};

#[test]
fn representative_entry_points_are_public() {
    let _: fn(f64) -> String = charts::svg_num;
    let _: fn(&str) -> String = charts::escape_svg_text;
    let _: fn(f64, f64) -> std::result::Result<f64, aspect_grids::AspectListError> =
        charts::degree_difference;
    let _: fn(f64, f64) -> f64 = angles::angular_separation;
    let _: Result<(i32, u8, u8, f64)> = calendar::revjul(2_451_545.0, "gregorian");
    let _: ChartDrawerOptions = Default::default();
    let _: Option<Result<Subject>> = None;
    let _: (
        Option<ChartData>,
        Option<ChartDataOptions>,
        Option<SvgRenderOptions>,
    ) = (None, None, None);
    let _ = ChartDataFactory::new();
    assert_eq!(
        std::any::TypeId::of::<Subject>(),
        std::any::TypeId::of::<models::Subject>()
    );
}

// Compile imports from modules with data-backed entry points without a live backend.
#[allow(unused_imports)]
use {
    AstrologicalSubjectFactory as _, ChartDrawer as _, CompositeSubjectFactory as _, EngineId as _,
    EphemerisBackend as _, KerykeionError as _, SubjectBuilder as _, aspects as _, chart_data as _,
    eclipses as _, enums as _, primary_directions as _, relationship as _, report as _,
    returns as _, settings as _, sun_times as _, systems as _, translations as _,
};

#[cfg(feature = "libephemeris")]
#[allow(unused_imports)]
use kerykeion_core::{LibEphemerisBackend, backend::LibEphemerisBackend as LibBackend};
