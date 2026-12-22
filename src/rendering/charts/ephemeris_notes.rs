//! Optional SVG notes for omitted points and approximate positions.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::sync::LazyLock;

use regex::Regex;

use crate::configuration::translations::ChartLanguage;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::SubjectRef;
use crate::foundation::numbers::python_float_repr;
use crate::rendering::glyph_metrics::estimate_text_width;
use crate::subjects::chart_data::{ChartData, ChartSubjectRef};

use super::data_view::ChartSource;
use super::{ChartDrawer, escape_svg_text};

/// Language-pack keys for the omitted and approximate point labels.
pub const NOTE_KEYS: [&str; 2] = [
    "ephemeris_omitted_points",
    "ephemeris_approximate_positions",
];

/// Default omitted-point and approximate-position labels, in that order.
pub fn note_labels(language: ChartLanguage) -> [&'static str; 2] {
    match language {
        ChartLanguage::En => ["Unavailable points", "Approximate positions"],
        ChartLanguage::Fr => ["Points indisponibles", "Positions approximatives"],
        ChartLanguage::Pt => ["Pontos indisponíveis", "Posições aproximadas"],
        ChartLanguage::It => ["Punti non disponibili", "Posizioni approssimate"],
        ChartLanguage::Cn => ["不可用的星体", "近似位置"],
        ChartLanguage::Es => ["Puntos no disponibles", "Posiciones aproximadas"],
        ChartLanguage::Ru => ["Недоступные точки", "Приблизительные положения"],
        ChartLanguage::Tr => ["Kullanılamayan noktalar", "Yaklaşık konumlar"],
        ChartLanguage::De => ["Nicht verfügbare Punkte", "Ungefähre Positionen"],
        ChartLanguage::Hi => ["अनुपलब्ध बिंदु", "अनुमानित स्थितियाँ"],
    }
}

/// One chart subject's original point order and provenance.
pub struct SubjectNotes<'a> {
    /// Subject label printed before the note.
    pub name: &'a str,
    /// Names reported by the selected ephemeris as omitted.
    pub omitted: Vec<&'a str>,
    /// Observed points identified as approximate by their provenance.
    pub approximate: Vec<&'a str>,
}

/// Collect notes in subject order, then by omission and approximation.
/// Each note keeps the first appearance of each point name. The translator
/// receives a dotted point name and a fallback with underscores replaced.
///
/// # Errors
/// Propagates an error from the supplied point translator.
pub fn collect<'a>(
    language: ChartLanguage,
    overrides: &BTreeMap<String, String>,
    sources: impl IntoIterator<Item = SubjectNotes<'a>>,
    mut translate: impl FnMut(&str, &str) -> Result<String>,
) -> Result<Vec<String>> {
    let labels = note_labels(language);
    let mut notes = Vec::new();
    for source in sources {
        for (index, points) in [source.omitted, source.approximate].into_iter().enumerate() {
            if points.is_empty() {
                continue;
            }
            let mut seen = HashSet::new();
            let points = points
                .into_iter()
                .filter(|point| seen.insert(*point))
                .map(|point| {
                    translate(
                        &format!("celestial_points.{point}"),
                        &point.replace('_', " "),
                    )
                })
                .collect::<Result<Vec<_>>>()?;
            let label = overrides
                .get(NOTE_KEYS[index])
                .map_or(labels[index], String::as_str);
            notes.push(format!("{} — {label}: {}.", source.name, points.join(", ")));
        }
    }
    Ok(notes)
}

/// Read two optional footer overrides from a chart language pack.
pub(super) fn overrides(pack: Option<&serde_json::Value>) -> Result<BTreeMap<String, String>> {
    NOTE_KEYS
        .into_iter()
        .filter_map(|key| pack?.get(key).map(|value| (key, value)))
        .map(|(key, value)| {
            let label = value
                .as_str()
                .ok_or_else(|| KerykeionError::value_error(format!("{key} must be a string")))?;
            Ok((key.to_owned(), label.to_owned()))
        })
        .collect()
}

fn subject_notes(subject: SubjectRef<'_>) -> SubjectNotes<'_> {
    let omitted = subject
        .ephemeris_warnings()
        .iter()
        .map(|warning| warning.point_name.as_str())
        .collect();
    let approximate = subject
        .active_points()
        .iter()
        .filter_map(|point| subject.point(*point))
        .chain(subject.fixed_stars())
        .chain(subject.active_midpoints())
        .filter(|point| point.precision_class.as_deref() == Some("approximate"))
        .map(|point| point.name.as_str())
        .collect();
    SubjectNotes {
        name: subject.name(),
        omitted,
        approximate,
    }
}

fn note_subjects<'a>(drawer: &'a ChartDrawer<'_>) -> Vec<SubjectRef<'a>> {
    fn add<'a>(subjects: &mut Vec<SubjectRef<'a>>, subject: ChartSubjectRef<'a>) {
        subjects.push(subject.fields());
        if let ChartSubjectRef::Composite(composite) = subject {
            subjects.extend([
                SubjectRef::from(composite.first_subject.as_ref()),
                SubjectRef::from(composite.second_subject.as_ref()),
            ]);
        }
    }

    let mut subjects = Vec::new();
    match drawer.data {
        ChartSource::Typed(ChartData::CanonicalSingle(data)) => {
            add(&mut subjects, data.subject.as_ref())
        }
        ChartSource::Typed(ChartData::CanonicalDual(data)) => {
            add(&mut subjects, data.first_subject.as_ref());
            add(&mut subjects, data.second_subject.as_ref());
        }
        ChartSource::Stored(data) => {
            add(&mut subjects, data.first_subject().as_ref());
            if let Some(second) = data.second_subject() {
                add(&mut subjects, second.as_ref());
            }
        }
        ChartSource::Typed(ChartData::Single(_)) => {
            let data = drawer.single_data();
            subjects.push(data.subject);
            if let Some(composite) = data.composite_info {
                subjects.extend([
                    SubjectRef::from(composite.first_subject()),
                    SubjectRef::from(composite.second_subject()),
                ]);
            }
        }
        ChartSource::Typed(ChartData::Dual(_)) => {
            let data = drawer.dual_data();
            subjects.extend([data.first_subject, data.second_subject]);
        }
    }
    let mut seen = HashSet::new();
    subjects.retain(|subject| {
        seen.insert(match subject {
            SubjectRef::Dated(value) => std::ptr::from_ref(*value).cast::<()>(),
            SubjectRef::Base(value) => std::ptr::from_ref(*value).cast::<()>(),
        })
    });
    subjects
}

impl ChartDrawer<'_> {
    /// Append the requested notes before inline CSS or SVG minification runs.
    pub(super) fn append_ephemeris_notes(&self, svg: &mut String) -> Result<()> {
        if !self.options.show_ephemeris_notes {
            return Ok(());
        }
        let chart_subjects;
        let subjects = match self.ephemeris_note_subjects {
            Some(subjects) => subjects,
            None => {
                chart_subjects = note_subjects(self);
                &chart_subjects
            }
        };
        let notes = collect(
            self.translator.language(),
            &self.options.ephemeris_note_labels,
            subjects.iter().copied().map(subject_notes),
            |key, fallback| Ok(self.translator.translate(key, fallback)),
        )?;
        if !notes.is_empty() {
            *svg = append(std::mem::take(svg), &notes, &self.chart_color("paper_0"))?;
        }
        Ok(())
    }
}

fn wrap(text: &str, width: f64, font_size: f64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if estimate_text_width(&candidate, font_size) <= width {
            line = candidate;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        for ch in word.chars() {
            line.push(ch);
            if line.len() > ch.len_utf8() && estimate_text_width(&line, font_size) > width {
                line.pop();
                lines.push(std::mem::take(&mut line));
                line.push(ch);
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Six significant digits, using the footer's coordinate spelling.
fn coordinate(value: f64) -> String {
    let scientific = format!("{value:.5e}");
    let (digits, power) = scientific
        .split_once('e')
        .expect("finite scientific notation contains an exponent");
    let exponent: i32 = power.parse().expect("a binary64 exponent fits in i32");
    if !(-4..6).contains(&exponent) {
        return format!("{}e{exponent:+03}", decimal_digits(digits));
    }
    let places = (5 - exponent) as usize;
    decimal_digits(&format!("{value:.places$}")).to_owned()
}

fn decimal_digits(digits: &str) -> &str {
    if digits.contains('.') {
        digits.trim_end_matches('0').trim_end_matches('.')
    } else {
        digits
    }
}

/// Append an accessible footer and expand the viewBox only when notes exist.
/// The input is the complete, unminified document from the chart renderer.
/// Any CSS reference in `fill` remains available to the later CSS inliner.
///
/// # Errors
/// A document with notes must have a valid finite viewBox and SVG closing tag.
pub fn append(svg: String, notes: &[String], fill: &str) -> Result<String> {
    if notes.is_empty() {
        return Ok(svg);
    }
    static ROOT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"<svg\b[^>]*>").expect("valid SVG root pattern"));
    static VIEWBOX: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"\bviewBox=(?:\"([^\"]+)\"|'([^']+)')"#)
            .expect("valid viewBox attribute pattern")
    });
    static DESCRIPTION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"</desc\s*>").expect("valid SVG description end pattern"));
    let root = ROOT
        .find(&svg)
        .ok_or_else(|| KerykeionError::value_error("Chart SVG has no root element"))?;
    let viewbox = VIEWBOX
        .captures(root.as_str())
        .and_then(|attributes| attributes.get(1).or_else(|| attributes.get(2)))
        .ok_or_else(|| KerykeionError::value_error("Chart SVG has no viewBox"))?;
    let coordinates: Vec<_> = viewbox.as_str().split_whitespace().collect();
    let [x, y, w, h] = coordinates.as_slice() else {
        return Err(KerykeionError::value_error(
            "Chart SVG viewBox must contain four coordinates",
        ));
    };
    let values = [x, y, w, h].map(|text| text.parse::<f64>());
    let [Ok(left), Ok(top), Ok(width), Ok(height)] = values else {
        return Err(KerykeionError::value_error(
            "Chart SVG viewBox coordinates must be numbers",
        ));
    };
    if ![left, top, width, height].into_iter().all(f64::is_finite) || width <= 0.0 || height <= 0.0
    {
        return Err(KerykeionError::value_error(
            "Chart SVG viewBox dimensions must be finite and positive",
        ));
    }
    let font_size = 10.0_f64.min(width / 40.0);
    let margin = font_size * 2.0;
    let line_height = font_size * 1.5;
    let lines: Vec<_> = notes
        .iter()
        .flat_map(|note| wrap(note, width - 2.0 * margin, font_size))
        .collect();
    let new_height = height + 2.0 * margin + line_height * lines.len() as f64;
    let box_range = root.start() + viewbox.start()..root.start() + viewbox.end();
    let expanded = format!("{x} {y} {w} {}", python_float_repr(new_height));
    let mut svg = svg;
    svg.replace_range(box_range, &expanded);
    if let Some(end) = DESCRIPTION.find(&svg) {
        svg.insert_str(
            end.start(),
            &format!(" {}", escape_svg_text(&notes.join(" "))),
        );
    }
    let mut footer = format!(
        r#"<g kr:node="Ephemeris_Notes" font-size="{}" fill="{}">"#,
        coordinate(font_size),
        fill.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#x27;")
    );
    let x = coordinate(left + margin);
    for (index, line) in lines.into_iter().enumerate() {
        let y = coordinate(top + height + margin + line_height * (index + 1) as f64);
        write!(
            &mut footer,
            r#"<text x="{x}" y="{y}">{}</text>"#,
            escape_svg_text(&line)
        )
        .expect("a format write to String does not fail");
    }
    footer.push_str("</g>");
    let closing = svg
        .rfind("</svg>")
        .ok_or_else(|| KerykeionError::value_error("Chart SVG has no closing root element"))?;
    svg.insert_str(closing, &footer);
    Ok(svg)
}
