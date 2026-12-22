//! Public list-option projection into the typed aspect-list painter.

use super::native::Settings;
use super::{AspectListError as Error, SuppliedAspectListLayout, TransitAspectListOptions};
use crate::analysis::aspects::Aspect;
use crate::rendering::charts::wheel::aspect_list as policy;

/// Retain the existing public unsigned count boundaries.
pub(super) fn render(
    title: &str,
    aspects: &[Aspect],
    settings: Settings<'_>,
    options: &TransitAspectListOptions,
) -> Result<String, Error> {
    let layout = SuppliedAspectListLayout {
        aspects_per_column: i64::try_from(options.aspects_per_column)
            .map_err(|_| Error::Overflow("row capacity exceeds native signed capacity"))?,
        column_width: options.column_width,
        line_height: options.line_height,
        max_columns: i64::try_from(options.max_columns)
            .map_err(|_| Error::Overflow("column capacity exceeds native signed capacity"))?,
        chart_height: options.chart_height,
        x_offset: options.x_offset,
        y_offset: options.y_offset,
    };
    policy::render(title, aspects, settings, layout)
}
