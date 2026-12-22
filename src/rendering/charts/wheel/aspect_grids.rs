//! Aspect-grid selection, endpoint indexing and cell painting over typed rows.
//!
//! Coordinates are signed SVG pixels. Endpoint keys remain exact i64 values;
//! every recorded match retains its input order within its cell.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// Borrowed display fields of one grid planet, before active filtering.
pub(crate) struct Planet<'a> {
    pub id: i64,
    pub is_active: bool,
    pub glyph: &'a str,
}
/// Borrowed fields consumed by one aspect cell.
pub(crate) struct Aspect<'a> {
    pub p1: i64,
    pub p2: i64,
    pub degree: i64,
    pub name: Option<&'a str>,
}

fn key(a: i64, b: i64, ordered: bool) -> (i64, i64) {
    if ordered || a <= b { (a, b) } else { (b, a) }
}
fn index(
    aspects: &[Aspect<'_>],
    names: Option<&HashSet<&str>>,
    ordered: bool,
) -> HashMap<(i64, i64), Vec<i64>> {
    let mut result: HashMap<_, Vec<_>> = HashMap::new();
    for aspect in aspects {
        if let Some(names) = names
            && !aspect.name.is_some_and(|name| names.contains(name))
        {
            continue;
        }
        result
            .entry(key(aspect.p1, aspect.p2, ordered))
            .or_default()
            .push(aspect.degree);
    }
    result
}
fn rectangle(out: &mut String, x: i128, y: i128, size: i128, style: &str, triangular: bool) {
    let node = if triangular {
        " kr:node=\"AspectsGridRect\""
    } else {
        ""
    };
    write!(
        out,
        "<rect{node} x=\"{x}\" y=\"{y}\" width=\"{size}\" height=\"{size}\" style=\"{style}\"/>"
    )
    .expect("formatting SVG into a String is infallible");
}
fn symbol(out: &mut String, x: i128, y: i128, glyph: &str) {
    let x = crate::rendering::charts::svg_num((x + 2) as f64 * 2.5);
    let y = crate::rendering::charts::svg_num((y + 1) as f64 * 2.5);
    write!(
        out,
        "<use transform=\"scale(0.4)\" x=\"{x}\" y=\"{y}\" xlink:href=\"#{glyph}\" />"
    )
    .expect("formatting SVG into a String is infallible");
}
fn aspect_symbol(out: &mut String, x: i128, y: i128, size: i128, degree: i64) {
    write!(
        out,
        "<use  x=\"{}\" y=\"{}\" xlink:href=\"#orb{degree}\" />",
        x - size + 1,
        y + 1
    )
    .expect("formatting SVG into a String is infallible");
}

/// Paint a triangular grid, including every active diagonal and duplicate match.
/// Positions are SVG pixels; supplied rows are borrowed without model creation.
pub(crate) fn triangular(
    stroke: &str,
    planets: &[Planet<'_>],
    aspects: &[Aspect<'_>],
    x: i64,
    y: i64,
    names: Option<&HashSet<&str>>,
) -> String {
    let style = format!("stroke:{stroke}; stroke-width: 0.5px; fill:none");
    let rows: Vec<_> = planets.iter().filter(|row| row.is_active).rev().collect();
    let lookup = index(aspects, names, false);
    let mut out = String::new();
    let (mut x, mut y) = (i128::from(x), i128::from(y));
    let size = 14;
    for (position, row) in rows.iter().enumerate() {
        rectangle(&mut out, x, y, size, &style, true);
        symbol(&mut out, x, y, row.glyph);
        x += size;
        y -= size;
        let (mut ax, ay) = (x, y + size);
        for other in &rows[position + 1..] {
            rectangle(&mut out, ax, ay, size, &style, true);
            ax += size;
            if let Some(matches) = lookup.get(&key(row.id, other.id, false)) {
                for degree in matches {
                    aspect_symbol(&mut out, ax, ay, size, *degree);
                }
            }
        }
    }
    out
}

/// Paint an ordered rectangular grid, preserving repeated row-header cells.
/// Positions and cell size are signed SVG pixels; reversed endpoints never mirror.
pub(crate) fn rectangular(
    stroke: &str,
    planets: &[Planet<'_>],
    aspects: &[Aspect<'_>],
    x: i64,
    y: i64,
    size: i64,
    names: Option<&HashSet<&str>>,
) -> String {
    let style = format!("stroke:{stroke}; stroke-width: 0.5px; fill:none");
    let rows: Vec<_> = planets.iter().filter(|row| row.is_active).rev().collect();
    let lookup = index(aspects, names, true);
    let (x0, y0, size) = (i128::from(x), i128::from(y), i128::from(size));
    let mut out = String::new();
    let (mut x, mut y) = (x0, y0);
    for row in &rows {
        rectangle(&mut out, x, y, size, &style, false);
        symbol(&mut out, x, y, row.glyph);
        x += size;
    }
    x = x0 - size;
    y = y0 - size;
    for row in &rows {
        rectangle(&mut out, x, y, size, &style, false);
        symbol(&mut out, x, y, row.glyph);
        y -= size;
    }
    x = x0;
    y = y0 - size;
    for row in &rows {
        rectangle(&mut out, x, y, size, &style, false);
        y -= size;
        let (mut ax, ay) = (x, y + size);
        for other in &rows {
            rectangle(&mut out, ax, ay, size, &style, false);
            ax += size;
            if let Some(matches) = lookup.get(&(row.id, other.id)) {
                for degree in matches {
                    aspect_symbol(&mut out, ax, ay, size, *degree);
                }
            }
        }
    }
    out
}
