//! Concrete ASCII report tables over owned string cells and typed column widths.

/// A checked failure while rendering an admitted report model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableError {
    /// A first cell exposes a line absent from another cell in the same row.
    InconsistentLines,
    /// A flattened composite wheel lacks its original composite model.
    MissingCompositeSubject,
    /// Canonical fields cannot be represented by the consumed report data.
    InvalidModel,
}
impl TableError {
    /// Existing row-layout diagnostic retained for native error consumers.
    pub fn context_message(self) -> &'static str {
        match self {
            Self::InconsistentLines => "object of type 'generator' has no len()",
            Self::MissingCompositeSubject | Self::InvalidModel => "",
        }
    }
}
impl std::fmt::Display for TableError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::InconsistentLines => "list index out of range",
            Self::MissingCompositeSubject => "a composite chart report needs its original composite subject; attach it with with_composite_subject",
            Self::InvalidModel => "report model fields could not be converted",
        })
    }
}
impl std::error::Error for TableError {}

pub(super) struct Strings<W>(pub W);
impl<W: Fn(&str) -> usize> Strings<W> {
    fn width(&self, value: &str) -> usize {
        // Color sequences start with an escape; other text measures as it is.
        if value.contains('\u{1b}') {
            (self.0)(&super::without_color(value))
        } else {
            (self.0)(value)
        }
    }
    fn ljust(&self, value: &str, width: isize) -> String {
        format!(
            "{value}{}",
            " ".repeat((width.max(0) as usize).saturating_sub(value.chars().count()))
        )
    }
    #[cfg(test)]
    fn rjust(&self, value: &String, width: isize) -> Result<String, TableError> {
        Ok(format!(
            "{}{value}",
            " ".repeat((width.max(0) as usize).saturating_sub(value.chars().count()))
        ))
    }
    #[cfg(test)]
    fn center(&self, value: &String, width: isize) -> Result<String, TableError> {
        let width = width.max(0) as usize;
        let margin = width.saturating_sub(value.chars().count());
        let left = margin / 2 + (margin & width & 1);
        Ok(format!(
            "{}{value}{}",
            " ".repeat(left),
            " ".repeat(margin - left)
        ))
    }
}

struct DefaultPadding<'a, W> {
    objects: &'a Strings<W>,
    left: i128,
    right: i128,
}

pub(super) fn render<W: Fn(&str) -> usize>(
    objects: &Strings<W>,
    rows: &[Vec<String>],
    title: &str,
) -> Result<String, TableError> {
    render_with_padding(
        objects,
        || Ok(rows),
        || Ok(title.to_owned()),
        &DefaultPadding {
            objects,
            left: 1,
            right: 1,
        },
    )
}

/// Split a report cell at its supported Unicode line boundaries.
///
/// CRLF represents one break. A trailing boundary adds no cell content;
/// rendering handles extra rows for explicit newline padding separately.
fn cell_lines(mut remaining: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if remaining.is_empty() {
            return None;
        }
        let Some((index, boundary)) = remaining.char_indices().find(|&(_, character)| {
            matches!(
                character,
                '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}'
                    ..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}'
            )
        }) else {
            return Some(std::mem::take(&mut remaining));
        };
        let line = &remaining[..index];
        remaining = &remaining[index + boundary.len_utf8()..];
        if boundary == '\r' {
            remaining = remaining.strip_prefix('\n').unwrap_or(remaining);
        }
        Some(line)
    })
}

/// Prepare dimensions and render the same default table layout without a host protocol.
fn render_with_padding<W, B>(
    objects: &Strings<W>,
    rows: impl FnOnce() -> Result<B, TableError>,
    title: impl FnOnce() -> Result<String, TableError>,
    padding: &DefaultPadding<'_, W>,
) -> Result<String, TableError>
where
    W: Fn(&str) -> usize,
    B: AsRef<[Vec<String>]>,
{
    let rows = rows()?;
    let rows = rows.as_ref();
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut widths = vec![0; columns];
    let mut heights = vec![0; rows.len()];
    // Bytes beyond one per column: multibyte characters and color sequences.
    let mut extra_bytes = 0;
    for (row_index, row) in rows.iter().enumerate() {
        for (column, value) in row.iter().enumerate() {
            if value.is_empty() {
                continue;
            }
            heights[row_index] = heights[row_index].max(value.matches('\n').count() + 1);
            for line in cell_lines(value) {
                let width = objects.width(line);
                widths[column] = widths[column].max(width);
                extra_bytes += line.len().saturating_sub(width);
            }
        }
    }
    let outer = widths
        .iter()
        .map(|width| padding.left + *width as i128 + padding.right)
        .collect::<Vec<_>>();
    let border = outer
        .iter()
        .map(|width| "-".repeat((*width).max(0) as usize))
        .collect::<Vec<_>>()
        .join("+");
    let title = title()?;
    let title_width = padding.objects.width(&title);
    let span = outer.iter().sum::<i128>() + columns.saturating_sub(1) as i128;
    let top = if columns > 0 && title_width as i128 <= span {
        format!("+{title}{}+", &border[title_width..])
    } else {
        format!("+{border}+")
    };
    let plain_border = format!("+{border}+");
    let row_lines = heights.iter().map(|height| height.max(&1)).sum::<usize>();
    let line_count = row_lines + 1 + usize::from(rows.len() > 1);
    let mut output =
        String::with_capacity(top.len() + (plain_border.len() + 1) * line_count + extra_bytes);
    output.push_str(&top);
    let mut single_lines = Vec::with_capacity(columns);
    for (row_index, row) in rows.iter().enumerate() {
        // Nearly every row holds one line per cell and is written in place.
        single_lines.clear();
        single_lines.extend((0..columns).map_while(|column| {
            let value = row.get(column).map(String::as_str).unwrap_or("");
            let mut lines = cell_lines(value);
            let line = lines.next().unwrap_or("");
            (line.len() == value.len()).then_some(line)
        }));
        if columns > 0 && single_lines.len() == columns {
            output.push_str("\n|");
            for (column, (line, width)) in single_lines.iter().zip(&widths).enumerate() {
                if column > 0 {
                    output.push('|');
                }
                let characters = line.chars().count();
                let target = *width as i128 + characters as i128 - objects.width(line) as i128
                    + padding.right;
                push_spaces(&mut output, padding.left.max(0) as usize);
                output.push_str(line);
                let target = (target as isize).max(0) as usize;
                push_spaces(&mut output, target.saturating_sub(characters));
            }
            output.push('|');
            if row_index == 0 && rows.len() > 1 {
                output.push('\n');
                output.push_str(&plain_border);
            }
            continue;
        }
        let mut cells = Vec::with_capacity(columns);
        for (column, width) in widths.iter().enumerate() {
            let value = row.get(column).map(String::as_str).unwrap_or("");
            let mut lines = cell_lines(value).collect::<Vec<_>>();
            if lines.is_empty() {
                lines.push("");
            }
            if value.ends_with('\n') {
                lines.push("");
            }
            lines.resize(lines.len().max(heights[row_index]), "");
            cells.push(
                lines
                    .into_iter()
                    .map(|line| {
                        let target = *width as i128 + line.chars().count() as i128
                            - objects.width(line) as i128
                            + padding.right;
                        format!(
                            "{}{}",
                            " ".repeat(padding.left.max(0) as usize),
                            objects.ljust(line, target as isize)
                        )
                    })
                    .collect::<Vec<_>>(),
            );
        }
        for line in 0..cells.first().map_or(1, Vec::len) {
            let cells = cells
                .iter()
                .map(|cell| {
                    cell.get(line)
                        .map(String::as_str)
                        .ok_or(TableError::InconsistentLines)
                })
                .collect::<Result<Vec<_>, _>>()?;
            output.push_str(&format!("\n|{}|", cells.join("|")));
        }
        if row_index == 0 && rows.len() > 1 {
            output.push('\n');
            output.push_str(&plain_border);
        }
    }
    output.push('\n');
    output.push_str(&plain_border);
    Ok(output)
}

fn push_spaces(output: &mut String, count: usize) {
    output.extend(std::iter::repeat_n(' ', count));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn standard_justification_uses_character_targets_and_center_bias() {
        let objects = Strings(|text: &str| text.chars().count());
        assert_eq!(objects.rjust(&"界".to_owned(), 3).unwrap(), "  界");
        assert_eq!(objects.center(&"XX".to_owned(), 3).unwrap(), " XX");
        assert_eq!(objects.center(&"X".to_owned(), 4).unwrap(), " X  ");
        assert_eq!(
            objects.center(&"e\u{301}".to_owned(), 3).unwrap(),
            " e\u{301}"
        );
        assert_eq!(objects.rjust(&"X".to_owned(), -2).unwrap(), "X");
        assert_eq!(objects.center(&"X".to_owned(), -2).unwrap(), "X");
    }

    #[test]
    fn shared_native_layout_uses_padding_for_borders_and_cells() {
        let o = Strings(|text: &str| text.chars().count());
        let rows = vec![vec!["H".to_owned()], vec!["V".to_owned()]];
        assert_eq!(
            render_with_padding(
                &o,
                || Ok(rows.clone()),
                || Ok("T".to_owned()),
                &DefaultPadding {
                    objects: &o,
                    left: 2,
                    right: 3
                }
            )
            .unwrap(),
            "+T-----+\n|  H   |\n+------+\n|  V   |\n+------+"
        );
        assert_eq!(
            render_with_padding(
                &o,
                || Ok(rows.clone()),
                || Ok("".to_owned()),
                &DefaultPadding {
                    objects: &o,
                    left: -3,
                    right: -2
                }
            )
            .unwrap(),
            "++\n|H|\n++\n|V|\n++"
        );
        assert_eq!(
            render(&o, &rows, "T"),
            render_with_padding(
                &o,
                || Ok(rows.clone()),
                || Ok("T".to_owned()),
                &DefaultPadding {
                    objects: &o,
                    left: 1,
                    right: 1
                }
            )
        );
    }
    #[test]
    fn single_line_rows_share_the_multiline_cell_layout() {
        let row = |cells: &[&str]| cells.iter().map(|cell| (*cell).to_owned()).collect();
        let plain: Vec<Vec<String>> = vec![
            row(&["Name", "界", "\u{1b}[31mred\u{1b}[0m"]),
            row(&["é", "", "x"]),
            row(&["short"]),
        ];
        // An extra newline sends the last row through the multiline branch.
        let mut multiline = plain.clone();
        multiline[2][0].push('\n');
        let plain = crate::reports::report::ascii_table(&plain, Some("T")).unwrap();
        let multiline = crate::reports::report::ascii_table(&multiline, Some("T")).unwrap();
        assert_eq!(
            plain,
            "+T------+----+-----+\n| Name  | 界 | \u{1b}[31mred\u{1b}[0m |\n+-------+----+-----+\n| é     |    | x   |\n| short |    |     |\n+-------+----+-----+"
        );
        assert_eq!(
            multiline,
            plain.replace(
                "| short |    |     |\n",
                "| short |    |     |\n|       |    |     |\n"
            )
        );
    }
    #[test]
    fn public_table_does_not_panic_on_source_row_failure() {
        let rows = vec![vec!["a\rb".to_owned(), "c".to_owned()]];
        let rendered =
            std::panic::catch_unwind(|| crate::reports::report::ascii_table(&rows, None));
        assert_eq!(rendered.unwrap(), Err(TableError::InconsistentLines));
    }
    #[test]
    fn checked_typed_report_preserves_the_classifiable_source_row_error() {
        let model = crate::analysis::receptions::MutualReceptions {
            receptions: vec![crate::analysis::receptions::MutualReception {
                first_planet: "first\rsecond".to_owned(),
                second_planet: "Moon".to_owned(),
                reception_type: crate::analysis::receptions::ReceptionType::Domicile,
            }],
        };
        let report = crate::reports::report::ReportGenerator::with_defaults(
            crate::reports::report::ReportModel::Receptions(&model),
        );
        assert_eq!(
            report.generate_report(None, None),
            Err(TableError::InconsistentLines)
        );
        assert_eq!(
            TableError::InconsistentLines.context_message(),
            "object of type 'generator' has no len()"
        );
    }
    #[test]
    fn source_inconsistent_multiline_rows_have_explicit_checked_error() {
        let rows = vec![vec!["a\rb".to_owned(), "c".to_owned()]];
        assert_eq!(
            render(&Strings(|text: &str| text.chars().count()), &rows, ""),
            Err(TableError::InconsistentLines)
        );
    }
}
