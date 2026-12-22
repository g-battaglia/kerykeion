//! Borrowed projection of public grid rows and palette metadata.
//!
//! Both ordinary and supplied APIs enter the same typed grid painter. Configured
//! endpoint overrides retain their original row indices and exact i64 domain.

use super::{AspectGridLayout, GridPlanet, SuppliedGridAspect, SuppliedGridPlanet};
use crate::analysis::aspects::{Aspect, AspectSetting};
use crate::configuration::chart_settings::ChartAspectSetting;
use crate::rendering::charts::wheel::aspect_grids::{self as policy, Planet};
use std::collections::HashSet;

/// Borrow calculation or display settings without narrowing palette metadata.
#[derive(Clone, Copy)]
pub(crate) enum Settings<'a> {
    Calculation(&'a [AspectSetting]),
    Palette(&'a [ChartAspectSetting]),
    Names(&'a [String]),
    Supplied(&'a [super::SuppliedAspectSetting]),
}
impl<'a> Settings<'a> {
    /// Names admitted by the optional grid filter, without changing row order.
    pub(crate) fn names(self) -> HashSet<&'a str> {
        match self {
            Self::Calculation(rows) => rows.iter().map(|row| row.name.as_str()).collect(),
            Self::Palette(rows) => rows.iter().map(|row| row.name.as_str()).collect(),
            Self::Names(rows) => rows.iter().map(String::as_str).collect(),
            Self::Supplied(rows) => rows.iter().map(|row| row.name.as_str()).collect(),
        }
    }
    /// Text of the first matching symbol degree; null omits only that symbol.
    pub(crate) fn degree(self, name: &str) -> Option<String> {
        use crate::rendering::charts::ModernAspectValue;
        match self {
            Self::Calculation(rows) => rows
                .iter()
                .find(|row| row.name == name)
                .map(|row| row.degree.to_string()),
            Self::Palette(rows) => rows
                .iter()
                .find(|row| row.name == name)
                .map(|row| row.degree.to_string()),
            Self::Names(_) => None,
            Self::Supplied(rows) => {
                match rows.iter().find(|row| row.name == name)?.degree.as_ref()? {
                    ModernAspectValue::None => None,
                    ModernAspectValue::Integer(value) => Some(value.to_string()),
                    ModernAspectValue::Float(value) => {
                        Some(crate::rendering::charts::svg_num(*value))
                    }
                    ModernAspectValue::Text(value) => Some(value.clone()),
                    ModernAspectValue::Boolean(value) => {
                        Some(if *value { "True" } else { "False" }.into())
                    }
                }
            }
        }
    }
}

fn render_rows(
    stroke: &str,
    planets: &[Planet<'_>],
    aspects: &[policy::Aspect<'_>],
    layout: AspectGridLayout,
    settings: Option<Settings<'_>>,
) -> String {
    let names = settings.map(Settings::names);
    match layout {
        AspectGridLayout::Triangular { x, y } => {
            policy::triangular(stroke, planets, aspects, x, y, names.as_ref())
        }
        AspectGridLayout::Rectangular { x, y, cell_size } => {
            policy::rectangular(stroke, planets, aspects, x, y, cell_size, names.as_ref())
        }
    }
}

/// Project existing typed rows into the grid painter, with aligned ID overrides.
pub(super) fn render(
    stroke: &str,
    planets: &[GridPlanet],
    aspects: &[Aspect],
    layout: AspectGridLayout,
    settings: Option<Settings<'_>>,
    ids: Option<&[i64]>,
) -> String {
    let planets: Vec<_> = planets
        .iter()
        .enumerate()
        .map(|(index, row)| Planet {
            id: ids
                .and_then(|ids| ids.get(index))
                .copied()
                .unwrap_or(i64::from(row.id)),
            is_active: row.is_active,
            glyph: row.glyph(),
        })
        .collect();
    let aspects: Vec<_> = aspects
        .iter()
        .map(|row| policy::Aspect {
            p1: row.p1,
            p2: row.p2,
            degree: row.aspect_degrees,
            name: Some(&row.aspect),
        })
        .collect();
    render_rows(stroke, &planets, &aspects, layout, settings)
}

/// Project display-only rows without manufacturing calculation model fields.
pub(super) fn render_supplied(
    stroke: &str,
    planets: &[SuppliedGridPlanet],
    aspects: &[SuppliedGridAspect],
    layout: AspectGridLayout,
    settings: Option<&[String]>,
) -> String {
    let planets: Vec<_> = planets
        .iter()
        .map(|row| Planet {
            id: row.id,
            is_active: row.is_active,
            glyph: row.glyph(),
        })
        .collect();
    let aspects: Vec<_> = aspects
        .iter()
        .map(|row| policy::Aspect {
            p1: row.p1,
            p2: row.p2,
            degree: row.aspect_degrees,
            name: row.aspect.as_deref(),
        })
        .collect();
    render_rows(
        stroke,
        &planets,
        &aspects,
        layout,
        settings.map(Settings::Names),
    )
}
