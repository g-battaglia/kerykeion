//! Typed measured-name allocation for the dual INFO sect row.
//! The existing builder supplies selected names and values. This painter uses
//! their original order and the shared glyph, chord and truncation kernels.

use crate::rendering::aspect_grids::AspectListError as Error;
use std::borrow::Cow;

fn measure(text: &str) -> f64 {
    crate::rendering::glyph_metrics::estimate_text_width(
        text,
        crate::rendering::info_rows::INFO_TEXT_FONT_SIZE,
    )
}
fn truncate(text: &str, width: f64) -> String {
    crate::rendering::info_rows::truncate_to_width(
        text,
        width,
        crate::rendering::info_rows::INFO_ELLIPSIS,
        crate::rendering::info_rows::INFO_TEXT_FONT_SIZE,
    )
}

/// Allocate name widths and paint one dual sect row within its chord budget.
/// Values, separators and one-character name floors consume the budget first.
/// Shorter names release spare equal shares to longer names; the final complete
/// row is measured again. Chord errors and zero-length division are explicit.
pub(crate) fn native_render(
    labelled: &[(Cow<'_, str>, String)],
    index: u8,
) -> Result<String, Error> {
    let separator = " · ";
    let length = labelled.len() as f64;
    let mut fixed = measure(separator) * (length - 1.0);
    let fixed_values = labelled.iter().fold(0.0, |total, (_, value)| {
        total + measure(&format!(" {value}"))
    });
    fixed += fixed_values;
    let floor = labelled.iter().fold(0.0, |total, (name, _)| {
        total + measure(&truncate(name, 0.0))
    });
    let ceiling = crate::rendering::info_rows::DIURNALITY_ROW_CLEAR_WIDTH;
    let chord = crate::rendering::charts::info_row_clear_width(index, 0.0)?;
    let budget = if chord < ceiling { chord } else { ceiling };
    if fixed + floor > budget {
        return Ok(String::new());
    }
    let names = budget - fixed;
    let natural: Vec<_> = labelled.iter().map(|(name, _)| measure(name)).collect();
    if length == 0.0 {
        return Err(Error::ZeroDivision("float division by zero"));
    }
    let share = names / length;
    let spare = natural
        .iter()
        .filter(|width| **width < share)
        .fold(0.0, |total, width| total + (share - width));
    let over = natural.iter().filter(|width| **width > share).count();
    let extra = if over != 0 { spare / over as f64 } else { 0.0 };
    let long = share + extra;
    let parts: Vec<_> = labelled
        .iter()
        .zip(natural)
        .map(|((name, value), width)| {
            let selected = if width <= share { share } else { long };
            format!("{} {value}", truncate(name, selected))
        })
        .collect();
    let row = parts.join(separator);
    if measure(&row) > budget {
        Ok(String::new())
    } else {
        Ok(row)
    }
}
