//! Typed chart canvas choices and shared geometry kernels.

/// Shared lazy column selection over three current threshold comparisons.
///
/// Return the first matching one-based column count, or four after all tests.
/// A failed comparison stops subsequent reads; no point-count domain is imposed.
pub fn column_count_by<E>(mut within: impl FnMut(usize) -> Result<bool, E>) -> Result<i64, E> {
    for index in 0..3 {
        if within(index)? {
            return Ok(index as i64 + 1);
        }
    }
    Ok(4)
}

/// Preset width selection for a typed single or dual chart.
#[derive(Clone, Copy)]
pub enum WidthKind {
    /// Single-wheel inherited width.
    Single,
    /// Transit/progression list-or-table width.
    Transit,
    /// Full synastry width.
    Synastry,
    /// Full dual-return width.
    Return,
    /// Synastry without comparison grids.
    SynastryWithoutComparison,
    /// Dual return without comparison grids.
    ReturnWithoutComparison,
}

/// Shared width-field choice with lazy list/table truth and a current reader.
///
/// Width values are pixels supplied by the existing native preset reader.
/// Only transit and return-without-comparison kinds read the table option.
/// Option/field-reader errors propagate without selecting a substitute width.
pub fn width_by<V, E>(
    kind: WidthKind,
    table: impl FnOnce() -> Result<bool, E>,
    read: impl FnOnce(&str) -> Result<V, E>,
) -> Result<V, E> {
    let field = match kind {
        WidthKind::Single => "_DEFAULT_NATAL_WIDTH",
        WidthKind::Synastry => "_DEFAULT_SYNASTRY_WIDTH",
        WidthKind::Return => "_DEFAULT_ULTRA_WIDE_WIDTH",
        WidthKind::SynastryWithoutComparison => "_DEFAULT_FULL_WIDTH",
        WidthKind::Transit | WidthKind::ReturnWithoutComparison => {
            if table()? {
                "_DEFAULT_FULL_WIDTH_WITH_TABLE"
            } else {
                "_DEFAULT_FULL_WIDTH"
            }
        }
    };
    read(field)
}

/// Initial width in pixels selected from the existing chart presets.
pub fn typed_initial_width(
    kind: crate::subjects::chart_data::ChartType,
    table: bool,
    comparisons: bool,
) -> i64 {
    use crate::subjects::chart_data::ChartType;
    let kind = match (kind, comparisons) {
        (ChartType::Synastry, false) => WidthKind::SynastryWithoutComparison,
        (ChartType::DualReturnChart, false) => WidthKind::ReturnWithoutComparison,
        (ChartType::Synastry, true) => WidthKind::Synastry,
        (ChartType::DualReturnChart, true) => WidthKind::Return,
        (ChartType::Transit | ChartType::Progression, _) => WidthKind::Transit,
        _ => WidthKind::Single,
    };
    let result = width_by(
        kind,
        || Ok::<_, std::convert::Infallible>(table),
        |field| {
            Ok(match field {
                "_DEFAULT_NATAL_WIDTH" => i64::from(super::NATAL_CHART_WIDTH),
                "_DEFAULT_SYNASTRY_WIDTH" => i64::from(super::SYNASTRY_CHART_WIDTH),
                "_DEFAULT_ULTRA_WIDE_WIDTH" => i64::from(super::ULTRA_WIDE_CHART_WIDTH),
                "_DEFAULT_FULL_WIDTH_WITH_TABLE" => i64::from(super::FULL_CHART_WIDTH_WITH_TABLE),
                _ => i64::from(super::FULL_CHART_WIDTH),
            })
        },
    );
    match result {
        Ok(value) => value,
        Err(never) => match never {},
    }
}

/// Shared theme None/load decision; readers supply existing asset/IO primitives.
///
/// This selects the empty sheet before any path or reader lookup. Errors from
/// the selected current reader propagate; no stylesheet bytes are transformed.
pub fn theme_by<V, E>(
    none: bool,
    empty: impl FnOnce() -> V,
    load: impl FnOnce() -> Result<V, E>,
) -> Result<V, E> {
    if none { Ok(empty()) } else { load() }
}
