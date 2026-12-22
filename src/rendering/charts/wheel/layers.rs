//! Borrowed inputs shared by classic wheels and comparison layers.

use super::{houses as house, planets as planet};
use crate::foundation::models::ChartPoint;
use crate::rendering::aspect_grids::AspectListError as Error;
use crate::rendering::charts::{ClassicPointSetting, DualPointSetting, StateNumber};

fn settings(values: &[DualPointSetting]) -> Vec<planet::Setting<'_>> {
    values
        .iter()
        .map(|v| planet::Setting {
            name: &v.name,
            label: &v.name,
            color: &v.color,
            glyph: v.glyph_id.as_deref(),
        })
        .collect()
}
fn supplied_settings(values: &[ClassicPointSetting]) -> Vec<planet::Setting<'_>> {
    values
        .iter()
        .map(|v| planet::Setting {
            name: &v.name,
            label: &v.label,
            color: &v.color,
            glyph: v.glyph_id.as_deref(),
        })
        .collect()
}
/// Native collision results retain the supplied point ordering.
pub(crate) fn collision_adjustments(
    longitudes: &[f64],
    secondary: Option<bool>,
) -> Result<Vec<f64>, Error> {
    planet::collision_adjustments(longitudes, secondary)
}
/// Borrowed point and setting channels for a classic wheel.
pub(crate) struct PlanetLayer<'a, Setting> {
    pub points: &'a [&'a ChartPoint],
    pub settings: &'a [Setting],
    pub secondary: Option<(&'a [&'a ChartPoint], &'a [Setting])>,
    pub layout: planet::Layout,
}

/// Render canonical settings through the classic wheel.
pub(crate) fn draw_planets(input: PlanetLayer<'_, DualPointSetting>) -> Result<String, Error> {
    draw_with_settings(input, settings, None)
}

/// Render supplied settings and forward any requested layout diagnostics.
pub(crate) fn supplied_planets(
    input: PlanetLayer<'_, ClassicPointSetting>,
    diagnostics: Option<&planet::DiagnosticSink<'_>>,
) -> Result<String, Error> {
    draw_with_settings(input, supplied_settings, diagnostics)
}

fn draw_with_settings<'a, Setting>(
    input: PlanetLayer<'a, Setting>,
    project: fn(&'a [Setting]) -> Vec<planet::Setting<'a>>,
    diagnostics: Option<&planet::DiagnosticSink<'_>>,
) -> Result<String, Error> {
    let settings = project(input.settings);
    let secondary = input
        .secondary
        .map(|(points, rows)| (points, project(rows)));
    planet::draw_with_diagnostics(
        planet::Input {
            points: input.points,
            settings: &settings,
            secondary: secondary
                .as_ref()
                .map(|(points, rows)| (*points, rows.as_slice())),
            layout: input.layout,
        },
        diagnostics,
    )
}

/// Required-secondary admission shares the full renderer's checked branch.
pub(crate) fn validate_secondary(
    kind: crate::subjects::chart_data::ChartType,
    present: bool,
) -> Result<(), Error> {
    planet::validate(kind, present)
}
/// Borrow the outer wheel points and their independently selected settings.
pub(crate) fn secondary_points(
    points: &[&ChartPoint],
    rows: &[DualPointSetting],
    radius: f64,
    seventh: f64,
    kind: crate::subjects::chart_data::ChartType,
    show: bool,
    motion: bool,
) -> Result<String, Error> {
    planet::secondary_points(points, &settings(rows), radius, seventh, kind, show, motion)
}
/// Inner indicators use the same points and preexisting native radius.
pub(crate) fn inner_indicators(
    points: &[&ChartPoint],
    rows: &[DualPointSetting],
    radius: f64,
    seventh: f64,
) -> Result<String, Error> {
    planet::indicators(points, &settings(rows), radius, seventh, None)
}
/// Checked winding separation over already typed angles and directions.
pub(crate) fn house_separate(
    boundaries: &[f64],
    spans: &[f64],
    directions: &[bool],
    minimum: f64,
) -> Result<(Vec<f64>, Vec<f64>), Error> {
    house::separate(boundaries, spans, directions, minimum)
}
/// Draw sectors using the wheel's supplied integer or floating pixel kinds.
pub(crate) fn house_sectors(
    cusps: &[f64],
    [radius, c1, c3]: [StateNumber; 3],
    seventh: f64,
    owner: Option<&str>,
    quantize: bool,
) -> Result<String, Error> {
    house::sectors(house::SectorInput {
        radius,
        cusps,
        c1,
        c3,
        kind: crate::subjects::chart_data::ChartType::Natal,
        owner,
        seventh: Some(seventh),
        outer_offset: None,
        inner_offset: None,
        quantize,
    })
}
/// Descending midpoint delegates to the shared typed sector kernel.
pub(crate) fn gauquelin_mid(offsets: &[f64], index: usize) -> Result<f64, Error> {
    house::midpoint(offsets, index)
}
/// Required label spacing in angular degrees over the shared typed scalar owner.
pub(crate) fn label_separation(width: f64, radius: f64, gutter: f64) -> Result<f64, Error> {
    Ok(planet::label_separation(width, radius, gutter))
}
