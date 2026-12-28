//! Native SVG optimization with decimal-coordinate compatibility.
//!
//! The ordered passes follow the default decimal pipeline of `svg_polish`:
//! repair presentation styles, simplify colors and definitions, manage groups,
//! shorten paths and lengths, remove inherited defaults, and optimize transforms.
//! Coordinates are decimal quantities; the five significant digit policy is a
//! rendering compatibility rule and is never applied to astronomical data.
//! Constructs outside the chart-produced grammar fail explicitly instead of
//! optimizing approximately (see [`SvgMinifyError`]).
//!
//! Algorithms adapted from svg_polish/Scour, Copyright 2025–present Giacomo
//! Battaglia, Copyright 2010 Jeff Schiller,
//! Copyright 2010 Louis Simard, Copyright 2013–2014 Tavendo GmbH.
//! Licensed under the Apache License, Version 2.0 (the "License"); you may not
//! use this file except in compliance with the License. You may obtain a copy
//! at <https://www.apache.org/licenses/LICENSE-2.0>. Unless required by law or
//! agreed to in writing, software distributed under the License is distributed
//! on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either
//! express or implied. See the License for the specific language governing
//! permissions and limitations under the License.

use bigdecimal::{BigDecimal, RoundingMode};
use quick_xml::{Reader, events::Event};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    fmt,
    str::FromStr,
};

/// An invalid document or optimizer operation outside the supported SVG grammar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgMinifyError(
    /// Concrete parse failure or unsupported optimization family.
    String,
);
impl fmt::Display for SvgMinifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for SvgMinifyError {}

mod options;
pub use options::{SvgOptimizeOptions, SvgOptionValue};
mod resources;
pub use resources::{SvgResourceError, SvgResources};
mod native_resources;
pub use native_resources::{NativeSvgResources, SvgRasterError, SvgRasterFile, SvgRasterUrl};
mod rasters;
pub use rasters::{RasterIo, embed as embed_svg_raster};
mod attributes;
mod entities;
mod number;
use attributes::Attributes;
use number::{Coordinate, SmallDecimal};
mod document;
mod dom;
mod gradients;

/// Decimal arithmetic working precision, matching the reference's local context.
const WORK_PRECISION: u64 = 28;

/// Literal values in the configuration implemented by the default native
/// pipeline. These describe rendering options, never astronomical tolerances.
#[derive(Clone, Copy)]
pub(crate) enum DefaultOption {
    /// Literal boolean; current object comparisons remain in the frontend.
    Boolean(bool),
    /// Exact integer default, measured in digits, bytes or indentation units.
    Integer(i64),
    /// Literal string spelling used by the optimizer configuration.
    Text(&'static str),
    /// An unset optional string/list value.
    None,
}

/// Complete default preset accepted by the existing native pipeline.
///
/// Explicit `OptimizeOptions()` and legacy partial namespaces may select this
/// preset just as an omitted argument does. A changed value is not silently
/// discarded: configured optimization remains a separately required service.
/// `cdigits` is the resolved default; legacy negative sentinels are normalized
/// by the live admission policy. Names follow svg_polish's Apache-2.0 options
/// declarations (attribution above). This table performs no object calls.
pub(crate) const DEFAULT_OPTIONS: &[(&str, DefaultOption)] = &[
    ("digits", DefaultOption::Integer(5)),
    ("cdigits", DefaultOption::Integer(5)),
    ("decimal_engine", DefaultOption::Text("decimal")),
    ("xml_backend", DefaultOption::Text("minidom")),
    ("allow_xml_entities", DefaultOption::Boolean(false)),
    ("max_input_bytes", DefaultOption::Integer(100 * 1024 * 1024)),
    ("simple_colors", DefaultOption::Boolean(true)),
    ("style_to_xml", DefaultOption::Boolean(true)),
    ("group_collapse", DefaultOption::Boolean(true)),
    ("group_create", DefaultOption::Boolean(false)),
    ("keep_editor_data", DefaultOption::Boolean(false)),
    ("keep_defs", DefaultOption::Boolean(false)),
    ("renderer_workaround", DefaultOption::Boolean(true)),
    ("strip_xml_prolog", DefaultOption::Boolean(false)),
    ("remove_titles", DefaultOption::Boolean(false)),
    ("remove_descriptions", DefaultOption::Boolean(false)),
    ("remove_metadata", DefaultOption::Boolean(false)),
    ("remove_descriptive_elements", DefaultOption::Boolean(false)),
    ("strip_comments", DefaultOption::Boolean(false)),
    ("embed_rasters", DefaultOption::Boolean(true)),
    ("enable_viewboxing", DefaultOption::Boolean(false)),
    ("indent_type", DefaultOption::Text("space")),
    ("indent_depth", DefaultOption::Integer(1)),
    ("newlines", DefaultOption::Boolean(true)),
    ("strip_xml_space_attribute", DefaultOption::Boolean(false)),
    ("attr_quote", DefaultOption::Text("double")),
    ("strip_ids", DefaultOption::Boolean(false)),
    ("shorten_ids", DefaultOption::Boolean(false)),
    ("shorten_ids_prefix", DefaultOption::Text("")),
    ("protect_ids_noninkscape", DefaultOption::Boolean(false)),
    ("protect_ids_list", DefaultOption::None),
    ("protect_ids_prefix", DefaultOption::None),
    ("error_on_flowtext", DefaultOption::Boolean(false)),
    ("quiet", DefaultOption::Boolean(false)),
    ("verbose", DefaultOption::Boolean(false)),
];

/// An XML element retaining qualified names, attributes and mixed-content order.
#[derive(Debug, Clone)]
struct Element {
    /// Qualified element name retained from the input document.
    name: String,
    /// Original expanded namespace, before document repair adds declarations.
    namespace: Cow<'static, str>,
    /// Decoded attributes with deterministic keyed lookup.
    attrs: Attributes,
    /// Ordered mixed content, including significant text and notices.
    children: Vec<Node>,
}
/// XML content kinds needed to preserve chart notices, CSS and visible text.
#[derive(Debug, Clone)]
enum Node {
    /// Child element with its own attributes and ordered content.
    Element(Element),
    /// Decoded text, coalesced across predefined entity references.
    Text(String),
    /// Raw CDATA payload, preserved without whitespace normalization.
    CData(String),
    /// Comment payload retaining asset/licensing notices.
    Comment(String),
}

impl Element {
    /// Qualified names are preserved; only the local name selects an SVG pass.
    fn local(&self) -> &str {
        let bytes = self.name.as_bytes();
        match bytes.iter().rposition(|byte| *byte == b':') {
            Some(colon) => &self.name[colon + 1..],
            None => &self.name,
        }
    }
    /// Missing attributes use the source DOM's empty-string accessor behavior.
    fn get(&self, key: &str) -> &str {
        self.attrs.get(key).map(String::as_str).unwrap_or("")
    }
    /// Mutably visit direct element children, retaining the XML node order.
    fn elements_mut(&mut self) -> impl Iterator<Item = &mut Element> {
        self.children.iter_mut().filter_map(|n| {
            if let Node::Element(e) = n {
                Some(e)
            } else {
                None
            }
        })
    }
    /// Direct element children used by inheritance and accessible-name checks.
    fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| {
            if let Node::Element(e) = n {
                Some(e)
            } else {
                None
            }
        })
    }
}

/// Ordered document children outside the root's mixed content. The root marker
/// retains comments on either side of the existing normalized DTD declaration.
enum DocumentNode {
    /// The single SVG element, optimized separately by the existing passes.
    Root,
    /// Document-level notice, kept unless comment removal is selected.
    Comment(String),
    /// DTD declaration already normalized by the existing entity owner.
    DocType(String),
}

/// Reader state for the single root and ordered document-level nodes.
#[derive(Default)]
struct Document {
    root: Option<Element>,
    nodes: Vec<DocumentNode>,
}

/// Parse UTF-8 SVG, selected DTD/entities and ordered document comments through
/// the same XML reader. The root keeps its existing mixed-content representation;
/// document nodes retain their relative order without changing parsing failures.
fn parse_xml_document(
    input: &str,
    allow_entities: bool,
    allow_dtd: bool,
) -> Result<(Element, Vec<DocumentNode>), SvgMinifyError> {
    let mut stack = Vec::new();
    let mut document = Document::default();
    let mut entities = entities::Entities::default();
    read_xml_segment(
        input,
        &mut stack,
        &mut document,
        &mut entities,
        allow_entities,
        allow_dtd,
        &mut Vec::new(),
    )?;
    if !stack.is_empty() {
        return Err(SvgMinifyError("unclosed XML element".into()));
    }
    let Document { root, nodes } = document;
    root.map(|root| (root, nodes))
        .ok_or_else(|| SvgMinifyError("missing SVG root".into()))
}

/// Read document or replacement-entity tokens into the current stack. A nested
/// replacement retains inherited namespace scope and must balance its markup.
fn read_xml_segment(
    input: &str,
    stack: &mut Vec<Element>,
    document: &mut Document,
    entities: &mut entities::Entities,
    allow_entities: bool,
    allow_dtd: bool,
    active: &mut Vec<String>,
) -> Result<(), SvgMinifyError> {
    let mut reader = Reader::from_str(input);
    let depth = stack.len();
    loop {
        let event = reader
            .read_event()
            .map_err(|e| SvgMinifyError(e.to_string()))?;
        let empty = matches!(&event, Event::Empty(_));
        match event {
            Event::Start(start) | Event::Empty(start) => {
                let name = start.name().as_ref().to_owned();
                let mut attrs = Attributes::with_capacity(
                    // One assignment sign per attribute, unless a value holds more.
                    memchr::memchr_iter(b'=', start.attributes_raw().as_bytes())
                        .count()
                        .min(16),
                );
                for attr in start.attributes() {
                    let attr = attr.map_err(|e| SvgMinifyError(e.to_string()))?;
                    let key = attributes::intern(attr.key.as_ref());
                    let val = if allow_entities {
                        let replacements = entities.attribute_values(&attr.value)?;
                        attr.normalized_value_with(quick_xml::XmlVersion::Implicit1_0, 3, |name| {
                            quick_xml::escape::resolve_predefined_entity(name)
                                .or_else(|| replacements.get(name).map(String::as_str))
                        })
                    } else {
                        attr.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                    }
                    .map_err(|e| SvgMinifyError(e.to_string()))?
                    .into_owned();
                    let value = entities.normalize_attribute(&name, &key, val);
                    attrs.insert(key, value);
                }
                let namespace_key: Cow<'_, str> = name
                    .split_once(':')
                    .map(|(prefix, _)| format!("xmlns:{prefix}").into())
                    .unwrap_or_else(|| "xmlns".into());
                let namespace = attrs
                    .get(namespace_key.as_ref())
                    .or_else(|| {
                        stack
                            .iter()
                            .rev()
                            .find_map(|e| e.attrs.get(namespace_key.as_ref()))
                    })
                    .map_or(Cow::Borrowed(""), |uri| match uri.as_str() {
                        dom::SVG => Cow::Borrowed(dom::SVG),
                        other => Cow::Owned(other.to_owned()),
                    });
                let node = Element {
                    name,
                    namespace,
                    attrs,
                    children: Vec::new(),
                };
                if empty {
                    append_node(stack, document, Node::Element(node))?;
                } else {
                    stack.push(node);
                }
            }
            Event::End(_) => {
                let node = stack
                    .pop()
                    .ok_or_else(|| SvgMinifyError("unmatched XML close".into()))?;
                append_node(stack, document, Node::Element(node))?;
            }
            Event::Text(text) => {
                let decoded = text.xml10_content();
                let decoded = quick_xml::escape::unescape(&decoded)
                    .map_err(|e| SvgMinifyError(e.to_string()))?
                    .into_owned();
                if let Some(parent) = stack.last_mut() {
                    append_text(parent, decoded);
                }
            }
            Event::CData(text) => {
                let text = text.xml10_content().into_owned();
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(Node::CData(text));
                }
            }
            Event::Comment(text) => {
                let text = text.xml10_content().into_owned();
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(Node::Comment(text));
                } else {
                    document.nodes.push(DocumentNode::Comment(text));
                }
            }
            Event::DocType(doctype) => {
                if !allow_dtd || !active.is_empty() {
                    return Err(SvgMinifyError(
                        "SVG DTD/entity declarations are unsupported".into(),
                    ));
                }
                entities.declare(&doctype.xml10_content(), allow_entities)?;
                if let Some(doctype) = entities.doctype.take() {
                    document.nodes.push(DocumentNode::DocType(doctype));
                }
            }
            Event::GeneralRef(reference) => {
                let name = reference.xml10_content();
                if allow_entities
                    && let Some(replacement) = entities.value(&name)?.map(str::to_owned)
                {
                    if active.iter().any(|item| item == name.as_ref()) {
                        return Err(SvgMinifyError("recursive XML entity reference".into()));
                    }
                    active.push(name.into_owned());
                    read_xml_segment(
                        &replacement,
                        stack,
                        document,
                        entities,
                        true,
                        allow_dtd,
                        active,
                    )?;
                    active.pop();
                } else {
                    let text = quick_xml::escape::unescape(&format!("&{name};"))
                        .map_err(|e| SvgMinifyError(e.to_string()))?
                        .into_owned();
                    if let Some(parent) = stack.last_mut() {
                        append_text(parent, text);
                    }
                }
            }
            Event::Decl(_) | Event::PI(_) => {}
            Event::Eof => break,
        }
    }
    if stack.len() != depth {
        return Err(SvgMinifyError("unbalanced XML entity replacement".into()));
    }
    Ok(())
}
/// Coalesce adjacent parsed text/entity events to match the DOM text-node model.
fn append_text(parent: &mut Element, text: String) {
    if let Some(Node::Text(previous)) = parent.children.last_mut() {
        previous.push_str(&text);
    } else {
        parent.children.push(Node::Text(text));
    }
}

/// Attach a parsed node to its parent or take the single document root.
fn append_node(
    stack: &mut [Element],
    document: &mut Document,
    node: Node,
) -> Result<(), SvgMinifyError> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else if let Node::Element(e) = node {
        if document.root.is_some() {
            return Err(SvgMinifyError("multiple XML roots".into()));
        }
        document.root = Some(e);
        document.nodes.push(DocumentNode::Root);
    }
    Ok(())
}

/// Source-profile serialization controls, read once for the whole document.
struct SerializeOptions {
    strip_xml_space: bool,
    single_quotes: bool,
    newlines: bool,
    /// Text added per nesting level.
    indent: String,
}

impl SerializeOptions {
    fn new(options: &SvgOptimizeOptions) -> Self {
        let unit = match options.text("indent_type") {
            "space" => " ",
            "tab" => "\t",
            _ => "",
        };
        let newlines = options.flag("newlines");
        // Without line breaks no indentation is written, whatever its depth.
        let depth = if newlines {
            options.integer("indent_depth")
        } else {
            0
        };
        Self {
            strip_xml_space: options.flag("strip_xml_space_attribute"),
            single_quotes: options.text("attr_quote") == "single",
            newlines,
            indent: (0..depth).map(|_| unit).collect(),
        }
    }
}

/// Serialize qualified names and visible content without changing text spacing.
fn serialize(
    e: &Element,
    out: &mut String,
    inherited_preserve: bool,
    options: Option<&SerializeOptions>,
    depth: usize,
) {
    let preserve = match e.get("xml:space") {
        "preserve" => true,
        "default" => false,
        _ => inherited_preserve,
    };
    out.push('<');
    out.push_str(&e.name);
    // The stable sort keeps lexical order for names outside the table.
    let mut attrs = Vec::with_capacity(e.attrs.len());
    attrs.extend(e.attrs.iter().map(|(k, v)| (attributes::rank(k), k, v)));
    attrs.sort_by_key(|&(rank, _, _)| rank);
    for (_, k, v) in attrs {
        if depth == 0 && k == "xml:space" && options.is_some_and(|o| o.strip_xml_space) {
            continue;
        }
        out.push(' ');
        out.push_str(k);
        out.push('=');
        if let Some(options) = options {
            if !v.contains(['&', '<', '>', '\'', '"']) {
                let quote = if options.single_quotes { '\'' } else { '"' };
                out.push(quote);
                out.push_str(v);
                out.push(quote);
                continue;
            }
            let double = v.chars().filter(|c| *c == '"').count();
            let single = v.chars().filter(|c| *c == '\'').count();
            let quote = if options.single_quotes {
                if single <= double { '\'' } else { '"' }
            } else if double <= single {
                '"'
            } else {
                '\''
            };
            out.push(quote);
            let escaped =
                escape_content(v).replace(quote, if quote == '"' { "&quot;" } else { "&apos;" });
            out.push_str(&escaped);
            out.push(quote);
        } else {
            out.push('"');
            out.push_str(&quick_xml::escape::escape(v));
            out.push('"');
        }
    }
    if e.children.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    let layout = options.filter(|o| {
        o.newlines
            && !preserve
            && !TEXT_CONTENT.contains(&e.local())
            && !e
                .children
                .iter()
                .any(|n| matches!(n, Node::Text(t) if !t.trim().is_empty()))
    });
    let mut had_layout_child = false;
    for (index, node) in e.children.iter().enumerate() {
        if let Some(layout_options) = layout
            && !matches!(node, Node::Text(t) if t.trim().is_empty())
        {
            newline_indent(out, layout_options, depth + 1);
            had_layout_child = true;
        }
        match node {
            Node::Element(c) => serialize(c, out, preserve, options, depth + 1),
            Node::Text(t) => {
                let text = if preserve {
                    t.clone()
                } else if TEXT_CONTENT.contains(&e.local()) {
                    let mut value = t.replace('\n', "").replace('\t', " ");
                    if index == 0 {
                        value = value.trim_start().to_owned();
                    } else if index == e.children.len() - 1 {
                        value = value.trim_end().to_owned();
                    }
                    let mut compact = String::new();
                    let mut previous_space = false;
                    for c in value.chars() {
                        if c == ' ' && previous_space {
                            continue;
                        }
                        previous_space = c == ' ';
                        compact.push(c);
                    }
                    compact
                } else {
                    t.trim().to_owned()
                };
                if options.is_some() {
                    out.push_str(&escape_content(&text));
                } else {
                    out.push_str(&quick_xml::escape::escape(&text));
                }
            }
            Node::CData(t) => {
                out.push_str("<![CDATA[");
                out.push_str(t);
                out.push_str("]]> ");
                out.pop();
            }
            Node::Comment(t) => serialize_comment(t, out),
        }
    }
    if let Some(layout_options) = layout
        && had_layout_child
    {
        newline_indent(out, layout_options, depth);
    }
    out.push_str("</");
    out.push_str(&e.name);
    out.push('>');
}

/// Emit the unchanged XML comment payload for element and document notices.
fn serialize_comment(text: &str, out: &mut String) {
    out.push_str("<!--");
    out.push_str(text);
    out.push_str("-->");
}

/// Escape mixed text or attribute content before selecting the quote entity.
fn escape_content(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Emit requested source-profile indentation without modifying mixed text.
fn newline_indent(out: &mut String, options: &SerializeOptions, depth: usize) {
    out.push('\n');
    for _ in 0..depth {
        out.push_str(&options.indent);
    }
}

/// Parse a coordinate as an exact decimal, rejecting non-finite/invalid values.
fn decimal(value: &str) -> Result<BigDecimal, SvgMinifyError> {
    BigDecimal::from_str(value).map_err(|_| SvgMinifyError(format!("invalid decimal {value:?}")))
}
/// Decimal zero without introducing binary floating-point intermediates.
fn zero() -> BigDecimal {
    BigDecimal::from(0)
}
/// Whether a decimal token has value zero; malformed tokens do not.
fn is_decimal_zero(value: &str) -> bool {
    match SmallDecimal::parse(value) {
        Some(number) => number.is_zero(),
        None => decimal(value).ok() == Some(zero()),
    }
}
/// Decimal exponent of the most significant digit (`123.4` has exponent 2).
fn adjusted(value: &BigDecimal) -> i64 {
    if value == &zero() {
        return 0;
    }
    let (int, scale) = value.as_bigint_and_exponent();
    int.to_string().trim_start_matches('-').len() as i64 - scale - 1
}
/// Shortest decimal spelling under the reference five-digit/requantization rule.
///
/// For nonzero v, let a=floor(log10(abs(v))), computed from integer coefficient
/// digits rather than binary logarithms. HALF_EVEN rounds to scale 4-a; trailing
/// zeros are removed, then the original v is requantized to that normalized
/// scale (at least zero). This preserves large integers exactly, as the source
/// does. The strictly shorter of fixed and scientific forms wins. Path output
/// retains a leading zero for the renderer workaround; length attributes drop
/// it. Values are SVG user units or dimensionless presentation quantities.
fn scour_number(initial: &BigDecimal, workaround: bool, digits: i64) -> String {
    let rounded = initial
        .with_precision_round(
            std::num::NonZeroU64::new(digits as u64).expect("checked positive precision"),
            RoundingMode::HalfEven,
        )
        .normalized();
    let (_, scale) = rounded.as_bigint_and_exponent();
    let requantized = initial.with_scale_round(scale.max(0), RoundingMode::HalfEven);
    let mut plain = requantized.to_plain_string();
    if !workaround {
        if plain.starts_with("0.") && plain.len() > 2 {
            plain.remove(0);
        } else if plain.starts_with("-0.") && plain.len() > 3 {
            plain.remove(1);
        }
    }
    if plain.len() > 3 && rounded != zero() {
        let exp = adjusted(&rounded);

        // with_scale changes numeric value only through coefficient; scale the
        // decimal point exactly by constructing the mantissa from its digits.
        let (coeff, scale) = rounded.as_bigint_and_exponent();
        let mantissa = BigDecimal::new(coeff, scale + exp)
            .normalized()
            .to_plain_string();
        let sci = format!("{mantissa}e{exp}");
        if sci.len() < plain.len() {
            return sci;
        }
    }
    plain
}
/// Scour recognized lengths, leaving CSS variables and keywords unchanged.
fn scour_length(value: &str, options: &SvgOptimizeOptions) -> String {
    let split = number_end(value.as_bytes(), 0);
    let Some(end) = split else {
        return value.into();
    };
    let unit = &value[end..];
    if !["", "%", "px", "pt", "pc", "mm", "cm", "in", "em", "ex"].contains(&unit) {
        return value.into();
    }
    let digits = options.integer("digits");
    if let Some(number) = SmallDecimal::parse(&value[..end])
        && let Some(mut short) = number.scour(false, digits)
    {
        short.push_str(unit);
        return short;
    }
    match decimal(&value[..end]) {
        Ok(v) => format!("{}{unit}", scour_number(&v, false, digits)),
        Err(_) => value.into(),
    }
}
/// End of a signed SVG decimal token, including its optional exponent.
fn number_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    if matches!(bytes.get(i), Some(b'+') | Some(b'-')) {
        i += 1;
    }
    let mut digits = 0;
    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
        digits += 1;
    }
    if bytes.get(i) == Some(&b'.') {
        i += 1;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    if matches!(bytes.get(i), Some(b'e') | Some(b'E')) {
        let before = i;
        i += 1;
        if matches!(bytes.get(i), Some(b'+') | Some(b'-')) {
            i += 1;
        }
        let first = i;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if first == i {
            i = before;
        }
    }
    Some(i)
}

/// Complete one selected path/transform operation before its next stage.
fn coordinate_context(
    value: Result<Coordinate, SvgMinifyError>,
) -> Result<Coordinate, SvgMinifyError> {
    value.map(Coordinate::context)
}

/// A command plus its ordered decimal coordinates, grouped as in SVG grammar.
#[derive(Clone, Debug)]
struct Command(char, Vec<Coordinate>);
/// Number of coordinates per explicit SVG path segment.
fn arity(cmd: char) -> usize {
    match cmd.to_ascii_lowercase() {
        'm' | 'l' | 't' => 2,
        'h' | 'v' => 1,
        'c' => 6,
        's' | 'q' => 4,
        'a' => 7,
        _ => 0,
    }
}
/// Parse path tokens and validate segment arities; malformed data stays unchanged.
fn parse_path(input: &str, options: &SvgOptimizeOptions) -> Option<Vec<Command>> {
    let bytes = input.as_bytes();
    let float = options.text("decimal_engine") == "float";
    let mut i = 0;
    let mut commands: Vec<Command> = Vec::new();
    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() || bytes[i] == b',' {
            i += 1;
            continue;
        }
        let c = bytes[i] as char;
        if "MmLlHhVvCcSsQqTtAaZz".contains(c) {
            commands.push(Command(c, Vec::new()));
            i += 1;
            continue;
        }
        let end = number_end(bytes, i)?;
        let value = Coordinate::parse(&input[i..end], float).ok()?;
        commands.last_mut()?.1.push(value);
        i = end;
    }
    if commands.is_empty() {
        return Some(commands);
    }
    if !matches!(commands[0].0, 'M' | 'm') {
        return None;
    }
    for Command(c, v) in &commands {
        let n = arity(*c);
        if (n == 0 && !v.is_empty()) || (n > 0 && (v.is_empty() || v.len() % n != 0)) {
            return None;
        }
    }
    Some(commands)
}

/// Convert absolute paths to relative data, maintaining subpath anchors exactly.
///
/// The pen (x,y) and subpath anchor (sx,sy) are SVG user coordinates. Absolute
/// control/endpoints subtract the preceding pen in a 28-digit HALF_EVEN
/// context; arcs adjust endpoints only, preserving radii, rotation and flags.
/// The first moveto stays absolute; later movetos are relative. Closing z resets
/// the pen to the anchor before the next command. Parsing has already checked
/// command arities, so this pass cannot encounter an incomplete coordinate pair.
fn relative_path(path: &mut [Command]) -> Result<(), SvgMinifyError> {
    let (mut x, mut y, mut sx, mut sy) = (
        Coordinate::from(0),
        Coordinate::from(0),
        Coordinate::from(0),
        Coordinate::from(0),
    );
    for (index, Command(cmd, data)) in path.iter_mut().enumerate() {
        let n = arity(*cmd);
        let absolute = cmd.is_ascii_uppercase();
        let c = cmd.to_ascii_lowercase();
        if c == 'z' {
            x = sx.clone();
            y = sy.clone();
            *cmd = 'z';
            continue;
        }
        for (segment, d) in data.chunks_mut(n).enumerate() {
            let endpoint = match c {
                'a' => 5,
                'c' => 4,
                's' | 'q' => 2,
                _ => 0,
            };
            if c == 'm' && segment == 0 {
                if absolute {
                    sx = d[0].clone();
                    sy = d[1].clone();
                    if index != 0 {
                        d[0] = coordinate_context(&d[0] - &x)?;
                        d[1] = coordinate_context(&d[1] - &y)?;
                    }
                    x = sx.clone();
                    y = sy.clone();
                } else {
                    if index == 0 {
                        x = d[0].clone();
                        y = d[1].clone();
                    } else {
                        x = coordinate_context(x + &d[0])?;
                        y = coordinate_context(y + &d[1])?;
                    }
                    sx = x.clone();
                    sy = y.clone();
                }
                continue;
            }
            if c == 'h' {
                if absolute {
                    d[0] = coordinate_context(&d[0] - &x)?;
                }
                x = coordinate_context(x + &d[0])?;
                continue;
            }
            if c == 'v' {
                if absolute {
                    d[0] = coordinate_context(&d[0] - &y)?;
                }
                y = coordinate_context(y + &d[0])?;
                continue;
            }
            if absolute {
                for i in (if c == 'a' { 5 } else { 0 }..d.len()).step_by(2) {
                    d[i] = coordinate_context(&d[i] - &x)?;
                    d[i + 1] = coordinate_context(&d[i + 1] - &y)?;
                }
            }
            x = coordinate_context(x + &d[endpoint])?;
            y = coordinate_context(y + &d[endpoint + 1])?;
        }
        *cmd = c;
    }
    Ok(())
}

/// Remove zero-length segments and redundant moves unless visible caps require them.
fn remove_empty_segments(path: &mut Vec<Command>, visible_caps: bool) {
    if visible_caps {
        return;
    }
    for Command(c, data) in path.iter_mut() {
        let n = arity(*c);
        if n == 0 {
            continue;
        }
        let start = if *c == 'm' { 2 } else { 0 };
        let mut filtered = data[..start].to_vec();
        for part in data[start..].chunks(n) {
            let empty = if *c == 'a' {
                part[5].is_zero() && part[6].is_zero()
            } else {
                part.iter().all(Coordinate::is_zero)
            };
            if !empty {
                filtered.extend_from_slice(part);
            }
        }
        *data = filtered;
    }
    let mut anchored = false;
    let mut i = path.len();
    while i > 1 {
        i -= 1;
        if path[i].0 == 'z' {
            if path[i - 1].0 == 'm' && path[i - 1].1.len() == 2 {
                path.remove(i);
            } else {
                anchored = true;
            }
        } else if path[i].0 == 'm' {
            if i == path.len() - 1 && path[i].1.len() == 2 {
                path.remove(i);
                continue;
            }
            if anchored {
                anchored = false;
            } else if path[i].1[0].is_zero() && path[i].1[1].is_zero() {
                path[i].0 = 'l';
                path[i].1.drain(..2);
            }
        }
    }
    path.retain(|Command(c, d)| *c == 'z' || !d.is_empty());
}

/// Detect cubic control points on their endpoint line using decimal context arithmetic.
fn straight_curves(path: Vec<Command>) -> Result<Vec<Command>, SvgMinifyError> {
    let mut out = Vec::new();
    for Command(c, data) in path {
        if c != 'c' {
            out.push(Command(c, data));
            continue;
        }
        let mut pending = Vec::new();
        for d in data.chunks(6) {
            let straight = if d[4].is_zero() {
                d[0].is_zero() && d[2].is_zero()
            } else if number::surely_off_line(&d[4], &d[5], &d[0], &d[1])
                || number::surely_off_line(&d[4], &d[5], &d[2], &d[3])
            {
                false
            } else {
                let slope = coordinate_context(&d[5] / &d[4])?;
                d[1] == coordinate_context(&slope * &d[0])?
                    && d[3] == coordinate_context(&slope * &d[2])?
            };
            if straight {
                if !pending.is_empty() {
                    out.push(Command('c', std::mem::take(&mut pending)));
                }
                out.push(Command('l', d[4..6].to_vec()));
            } else {
                pending.extend_from_slice(d);
            }
        }
        if !pending.is_empty() {
            out.push(Command('c', pending));
        }
    }
    Ok(out)
}

/// Combine command runs; the second pass deliberately retains the initial moveto.
fn merge_commands(path: Vec<Command>, implied_lines: bool, retain_first: bool) -> Vec<Command> {
    let mut out: Vec<Command> = Vec::new();
    for (i, Command(c, data)) in path.into_iter().enumerate() {
        let can_merge = !(retain_first && i == 1)
            && c != 'm'
            && out
                .last()
                .is_some_and(|p| p.0 == c || (implied_lines && p.0 == 'm' && c == 'l'));
        if can_merge {
            out.last_mut()
                .expect("checked preceding command")
                .1
                .extend(data);
        } else {
            out.push(Command(c, data));
        }
    }
    out
}

/// Replace eligible line/curve portions with h/v and reflected-control s/t forms.
fn shorthand_commands(path: Vec<Command>) -> Result<Vec<Command>, SvgMinifyError> {
    let mut out: Vec<Command> = Vec::new();
    for Command(c, data) in path {
        if c == 'l' || c == 'm' {
            let mut current = c;
            let start = if c == 'm' { 2 } else { 0 };
            let mut pending = data[..start].to_vec();
            for d in data[start..].chunks(2) {
                let next = if d[0].is_zero() {
                    Some(('v', d[1].clone()))
                } else if d[1].is_zero() {
                    Some(('h', d[0].clone()))
                } else {
                    None
                };
                if let Some((kind, value)) = next {
                    if !pending.is_empty() {
                        out.push(Command(current, std::mem::take(&mut pending)));
                        current = 'l';
                    }
                    out.push(Command(kind, vec![value]));
                } else {
                    pending.extend_from_slice(d);
                }
            }
            if !pending.is_empty() {
                out.push(Command(current, pending));
            }
        } else if c == 'c' || c == 'q' {
            let n = if c == 'c' { 6 } else { 4 };
            let mut reflected = (Coordinate::from(0), Coordinate::from(0));
            if c == 'c' && out.last().is_some_and(|p| p.0 == 's') {
                let prev = &out.last().expect("checked prior shorthand").1;
                let l = prev.len();
                reflected = (
                    coordinate_context(&prev[l - 2] - &prev[l - 4])?,
                    coordinate_context(&prev[l - 1] - &prev[l - 3])?,
                );
            }
            let mut pending = Vec::new();
            for d in data.chunks(n) {
                if reflected.0 == d[0] && reflected.1 == d[1] {
                    if !pending.is_empty() {
                        out.push(Command(c, std::mem::take(&mut pending)));
                    }
                    out.push(Command(if c == 'c' { 's' } else { 't' }, d[2..].to_vec()));
                } else {
                    pending.extend_from_slice(d);
                }
                let end = n - 2;
                let control = if c == 'c' { 2 } else { 0 };
                reflected = (
                    coordinate_context(&d[end] - &d[control])?,
                    coordinate_context(&d[end + 1] - &d[control + 1])?,
                );
            }
            if !pending.is_empty() {
                out.push(Command(c, pending));
            }
        } else {
            out.push(Command(c, data));
        }
    }
    Ok(out)
}

/// Source collinearity/sign predicate preserves reverse-direction segments.
///
/// Components must have compatible signs. For nonzero x-components the source
/// tests round_5(1+y1/x1-y2/x2)==1, with 28-digit intermediate arithmetic and
/// five-digit HALF_EVEN final rounding. This is the optimizer's source rule,
/// not an astronomical tolerance. Axis-aligned segments were converted to h/v
/// earlier; remaining zero-x pairs do not merge here.
fn same_direction(
    a: &Coordinate,
    b: &Coordinate,
    c: &Coordinate,
    d: &Coordinate,
    digits: i64,
) -> Result<bool, SvgMinifyError> {
    if !same_sign(a, c) || !same_sign(b, d) || a.is_zero() || c.is_zero() {
        return Ok(false);
    }
    if digits == 5
        && let Some(same) = number::clearly_same_slope(a, b, c, d)
    {
        return Ok(same);
    }
    let sum = if a.is_float() || b.is_float() || c.is_float() || d.is_float() {
        let first = coordinate_context(Coordinate::from(1) + coordinate_context(b / a)?)?;
        coordinate_context(first - coordinate_context(d / c)?)?
    } else {
        let diff = coordinate_context(coordinate_context(b / a)? - coordinate_context(d / c)?)?;
        coordinate_context(Coordinate::from(1) + diff)?
    };
    Ok(sum.output_decimal()?.with_precision_round(
        std::num::NonZeroU64::new(digits as u64).expect("checked positive precision"),
        RoundingMode::HalfEven,
    ) == 1)
}
/// Zero joins either signed half-axis; only opposite nonzero signs prohibit merging.
fn same_sign(a: &Coordinate, b: &Coordinate) -> bool {
    (a >= &Coordinate::from(0) && b >= &Coordinate::from(0))
        || (a <= &Coordinate::from(0) && b <= &Coordinate::from(0))
}

/// Collapse collinear coordinate runs unless markers expose intermediate vertices.
fn collapse_runs(
    path: &mut [Command],
    markers: bool,
    options: &SvgOptimizeOptions,
) -> Result<(), SvgMinifyError> {
    if markers {
        return Ok(());
    }
    for Command(c, data) in path {
        if matches!(*c, 'h' | 'v') && data.len() >= 2 {
            let mut out = vec![data[0].clone()];
            for d in &data[1..] {
                let last = out.last_mut().expect("initial coordinate");
                if same_sign(last, d) {
                    *last = coordinate_context(last.clone() + d)?;
                } else {
                    out.push(d.clone());
                }
            }
            *data = out;
        } else if matches!(*c, 'l' | 'm') {
            let initial = if *c == 'm' { 4 } else { 2 };
            if data.len() <= initial {
                continue;
            }
            let mut out = data[..initial].to_vec();
            for d in data[initial..].chunks(2) {
                let n = out.len();
                if same_direction(
                    &out[n - 2],
                    &out[n - 1],
                    &d[0],
                    &d[1],
                    options.integer("digits"),
                )? {
                    out[n - 2] = coordinate_context(&out[n - 2] + &d[0])?;
                    out[n - 1] = coordinate_context(&out[n - 1] + &d[1])?;
                } else {
                    out.extend_from_slice(d);
                }
            }
            *data = out;
        }
    }
    Ok(())
}

/// Serialize path coordinates using the source renderer workaround separators.
fn serialize_path(
    path: &[Command],
    options: &SvgOptimizeOptions,
) -> Result<String, SvgMinifyError> {
    let mut result = String::new();
    let workaround = options.flag("renderer_workaround");
    let digits = options.integer("digits");
    let control_digits = options.integer("cdigits");
    for Command(c, data) in path {
        result.push(*c);
        let mut previous = String::new();
        for (i, value) in data.iter().enumerate() {
            let control = match c.to_ascii_lowercase() {
                'c' => i % 6 < 4,
                's' | 'q' => i % 4 < 2,
                _ => false,
            };
            let current = value.scour(workaround, if control { control_digits } else { digits })?;
            if i > 0
                && (current.as_bytes()[0].is_ascii_digit()
                    || (current.starts_with('.') && !previous.contains(['.', 'e']))
                    || (workaround && current.starts_with('-') && previous.contains('e')))
                && (workaround || !c.eq_ignore_ascii_case(&'a') || ![3, 4].contains(&((i - 1) % 7)))
            {
                result.push(' ');
            }
            result.push_str(&current);
            previous = current;
        }
    }
    Ok(result)
}

/// Apply ordered path passes, committing the result when it is no longer than
/// the original spelling.
fn optimize_path(e: &mut Element, options: &SvgOptimizeOptions) -> Result<(), SvgMinifyError> {
    let old = e.get("d").to_owned();
    let Some(mut path) = parse_path(&old, options) else {
        return Ok(());
    };
    if path.is_empty() {
        return Ok(());
    }
    let caps = matches!(e.get("stroke-linecap"), "round" | "square");
    let markers = e.attrs.contains_key("marker") || e.attrs.contains_key("marker-mid");
    relative_path(&mut path)?;
    remove_empty_segments(&mut path, caps);
    if path.is_empty() {
        return Ok(());
    }
    path = merge_commands(straight_curves(path)?, true, false);
    path = shorthand_commands(path)?;
    collapse_runs(&mut path, markers, options)?;
    path = merge_commands(path, false, true);
    let optimized = serialize_path(&path, options)?;
    if optimized.len() <= old.len() {
        e.attrs.insert("d".into(), optimized);
    }
    Ok(())
}

/// Parse the source's simple ordered declaration syntax, with last-value wins.
fn styles(e: &Element) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for part in e.get("style").split(';') {
        if let Some((name, value)) = part.split_once(':')
            && !name.trim().is_empty()
        {
            out.insert(name.trim().into(), value.trim().into());
        }
    }
    out
}
/// Persist only the remaining non-presentation declarations, without changing values.
fn put_styles(e: &mut Element, map: BTreeMap<String, String>) {
    if map.is_empty() {
        e.attrs.remove("style");
    } else {
        e.attrs.insert(
            "style".into(),
            map.into_iter()
                .map(|(k, v)| format!("{k}:{v}"))
                .collect::<Vec<_>>()
                .join(";"),
        );
    }
}
/// Whether any element can consume a property inherited from this subtree root.
fn inherited_by_child(e: &Element, key: &str, is_child: bool) -> bool {
    if is_child {
        let st = styles(e);
        let value = st.get(key).map(String::as_str).unwrap_or(e.get(key));
        if !value.is_empty() && value != "inherit" {
            return false;
        }
    } else if e.children.is_empty() {
        return false;
    }
    if e.elements().any(|c| inherited_by_child(c, key, true)) {
        return true;
    }
    ![
        "a",
        "defs",
        "glyph",
        "g",
        "marker",
        "mask",
        "missing-glyph",
        "pattern",
        "svg",
        "switch",
        "symbol",
    ]
    .contains(&e.local())
}
/// Conservative text-bearing classifier used solely to remove inert font declarations.
fn may_render_text(e: &Element, source_profile: bool) -> bool {
    if source_profile && e.namespace != "http://www.w3.org/2000/svg" {
        return true;
    }
    let name = if source_profile {
        e.name.as_str()
    } else {
        e.local()
    };
    if [
        "rect", "circle", "ellipse", "line", "polygon", "polyline", "path", "image", "stop",
    ]
    .contains(&name)
    {
        return false;
    }
    if [
        "g",
        "clipPath",
        "marker",
        "mask",
        "pattern",
        "linearGradient",
        "radialGradient",
        "symbol",
    ]
    .contains(&name)
    {
        return e
            .elements()
            .any(|child| may_render_text(child, source_profile));
    }
    true
}
/// Repair redundant styles and promote presentation declarations in source pass order.
/// A stroke that differs from the default `none` is the only inherited state used here.
fn repair_style(
    e: &mut Element,
    inherited_stroke_is_non_default: bool,
    root: bool,
    options: &SvgOptimizeOptions,
    source_profile: bool,
) {
    let map = styles(e);
    if map.is_empty() {
        // Without declarations only an empty style attribute can change.
        e.attrs.remove("style");
    } else {
        repair_declarations(
            e,
            map,
            inherited_stroke_is_non_default,
            root,
            options,
            source_profile,
        );
    }
    let child_stroke_is_non_default = match e.attrs.get("stroke").map(String::as_str) {
        None | Some("inherit") => inherited_stroke_is_non_default,
        Some(stroke) => stroke != "none",
    };
    for child in e.elements_mut() {
        repair_style(
            child,
            child_stroke_is_non_default,
            false,
            options,
            source_profile,
        );
    }
}

/// Repair and promote the parsed declarations of one element, not its children.
fn repair_declarations(
    e: &mut Element,
    mut map: BTreeMap<String, String>,
    inherited_stroke_is_non_default: bool,
    root: bool,
    options: &SvgOptimizeOptions,
    source_profile: bool,
) {
    for prop in ["fill", "stroke"] {
        if let Some(value) = map.get(prop).cloned()
            && value.starts_with("url(")
            && value.ends_with(") rgb(0, 0, 0)")
        {
            map.insert(prop.into(), value.trim_end_matches(" rgb(0, 0, 0)").into());
        }
    }
    let mut remove = Vec::new();
    if map.get("opacity").is_some_and(|v| is_decimal_zero(v)) {
        remove.extend([
            "fill",
            "fill-opacity",
            "fill-rule",
            "stroke",
            "stroke-linejoin",
            "stroke-opacity",
            "stroke-miterlimit",
            "stroke-linecap",
            "stroke-dasharray",
            "stroke-dashoffset",
        ]);
    }
    if map.get("stroke").is_some_and(|v| v == "none") {
        remove.extend([
            "stroke-width",
            "stroke-linejoin",
            "stroke-miterlimit",
            "stroke-linecap",
            "stroke-dasharray",
            "stroke-dashoffset",
            "stroke-opacity",
        ]);
        if !inherited_by_child(e, "stroke", false) && !inherited_stroke_is_non_default {
            remove.push("stroke");
        }
    }
    if map.get("fill").is_some_and(|v| v == "none") {
        remove.extend(["fill-rule", "fill-opacity"]);
    }
    if map.get("fill-opacity").is_some_and(|v| is_decimal_zero(v)) {
        remove.extend(["fill", "fill-rule"]);
    }
    if map
        .get("stroke-opacity")
        .is_some_and(|v| is_decimal_zero(v))
    {
        remove.extend([
            "stroke",
            "stroke-width",
            "stroke-linejoin",
            "stroke-linecap",
            "stroke-dasharray",
            "stroke-dashoffset",
        ]);
    }
    if map
        .get("stroke-width")
        .is_some_and(|v| is_decimal_zero(v.trim_end_matches("px")))
    {
        remove.extend([
            "stroke",
            "stroke-linejoin",
            "stroke-linecap",
            "stroke-dasharray",
            "stroke-dashoffset",
            "stroke-opacity",
        ]);
    }
    for prop in remove {
        if !inherited_by_child(e, prop, false) {
            map.remove(prop);
        }
    }
    if !may_render_text(e, source_profile) {
        for prop in FONT_PROPERTIES {
            map.remove(*prop);
        }
    }
    map.remove("-inkscape-font-specification");
    if let Some(overflow) = map.get("overflow")
        && (![
            "svg",
            "symbol",
            "image",
            "foreignObject",
            "marker",
            "pattern",
        ]
        .contains(&e.local())
            || (root && overflow == "visible")
            || (!root && overflow == "hidden"))
    {
        map.remove("overflow");
    }
    if options.flag("style_to_xml") {
        for (key, value) in std::mem::take(&mut map) {
            if PRESENTATION.contains(&key.as_str()) {
                e.attrs.insert(attributes::intern(&key), value);
            } else {
                map.insert(key, value);
            }
        }
    }
    put_styles(e, map);
}

/// Shorten SVG color attributes only when the result is strictly shorter.
fn colors(e: &mut Element) {
    let properties = match e.local() {
        "rect" | "circle" | "ellipse" | "polygon" | "line" | "polyline" | "path" | "g" | "a" => {
            &["fill", "stroke"][..]
        }
        "stop" => &["stop-color"],
        "solidColor" => &["solid-color"],
        _ => &[],
    };
    for key in properties {
        if let Some(value) = e.attrs.get_mut(key) {
            let short = short_color(value);
            if short.len() < value.len() {
                *value = short;
            }
        }
    }
    for child in e.elements_mut() {
        colors(child);
    }
}
/// Source named colors, RGB integer/percentage conversion, and repeated-pair hex.
///
/// Named values use the source's CSS table. Percentage RGB follows the source's
/// binary64 truncation int(percent*255/100); integer RGB is parsed directly.
/// Repeated hexadecimal pairs shorten to three digits. CSS variables, paint
/// server references and unrecognized strings remain unchanged; callers commit
/// a replacement only if it shortens the original spelling.
fn short_color(value: &str) -> String {
    // Every color name is made of lowercase ASCII letters only.
    if value.bytes().all(|byte| byte.is_ascii_lowercase())
        && let Some((_, hex)) = NAMED_COLORS.iter().find(|(name, _)| *name == value)
    {
        return (*hex).into();
    }
    let mut color = value.to_string();
    if let Some(rgb) = value.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
        let components: Vec<_> = rgb.split(',').map(str::trim).collect();
        if components.len() == 3 {
            let parsed: Option<Vec<i32>> = components
                .iter()
                .map(|v| {
                    if let Some(number) = v.strip_suffix('%') {
                        number
                            .parse::<f64>()
                            .ok()
                            .map(|n| (n * 255.0 / 100.0) as i32)
                    } else {
                        v.parse().ok()
                    }
                })
                .collect();
            if let Some(p) = parsed {
                color = format!("#{:02x}{:02x}{:02x}", p[0], p[1], p[2]);
            }
        }
    }
    if color.starts_with('#') {
        color.make_ascii_lowercase();
        let b = color.as_bytes();
        if b.len() == 7 && b[1] == b[2] && b[3] == b[4] && b[5] == b[6] {
            return format!("#{}{}{}", b[1] as char, b[3] as char, b[5] as char);
        }
    }
    color
}

/// Find explicit fragment and url references throughout the document.
fn references(e: &Element, out: &mut BTreeSet<String>) {
    dom::visit_references(e, dom::ReferenceMode::Legacy, |id, _| {
        out.insert(id.into());
    });
}
/// First `url(` in the text. Most values have no parenthesis at all.
fn find_url(text: &str) -> Option<usize> {
    memchr::memchr_iter(b'(', text.as_bytes())
        .find(|open| text.as_bytes()[..*open].ends_with(b"url"))
        .map(|open| open - 3)
}
/// Collect CSS url(#fragment) forms, including quoted fragments.
fn collect_url_references(value: &str, found: &mut impl FnMut(&str)) {
    let mut rest = value;
    while let Some(start) = find_url(rest) {
        rest = &rest[start + 4..];
        let Some(end) = rest.find(')') else {
            break;
        };
        let id = rest[..end].trim().trim_matches(['\'', '"']);
        if let Some(id) = id.strip_prefix('#') {
            found(id);
        }
        rest = &rest[end + 1..];
    }
}
/// Drop unreachable definitions and unreferenced paint servers to a fixed point.
///
/// A global set records fragment/url references, including references from
/// definitions themselves. Unreferenced symbols/shapes in defs are removed;
/// unreferenced groups are descended into, and semantic font/style/metadata/
/// script/title/desc nodes survive. The caller recomputes references until no
/// node is removed, so references from dead definitions do not retain others.
fn remove_definitions(
    e: &mut Element,
    refs: &BTreeSet<String>,
    in_defs: bool,
    options: &SvgOptimizeOptions,
) -> bool {
    let mut changed = false;
    let current_defs = in_defs || e.local() == "defs";
    let mut children = Vec::new();
    for node in std::mem::take(&mut e.children) {
        if let Node::Element(mut child) = node {
            let referenced = refs.contains(child.get("id"));
            let keep =
                ["font", "style", "metadata", "script", "title", "desc"].contains(&child.local());
            let remove = (current_defs
                && !options.flag("keep_defs")
                && !referenced
                && !keep
                && child.local() != "g")
                || (!current_defs
                    && !referenced
                    && ["linearGradient", "radialGradient", "pattern"].contains(&child.local()));
            if remove {
                changed = true;
                continue;
            }
            changed |= remove_definitions(&mut child, refs, current_defs && !referenced, options);
            children.push(Node::Element(child));
        } else {
            children.push(node);
        }
    }
    e.children = children;
    changed
}
/// Remove semantically empty containers, preserving comments and CDATA content.
fn remove_empty_containers(e: &mut Element) {
    for child in e.elements_mut() {
        remove_empty_containers(child);
    }
    e.children.retain(|node| {
        if let Node::Element(child) = node {
            !["defs", "title", "desc", "metadata", "g"].contains(&child.local())
                || child.children.iter().any(|n| match n {
                    Node::Text(t) => !t.trim().is_empty(),
                    _ => true,
                })
        } else {
            true
        }
    });
}
/// Accessible descriptions prevent group merging or wrapper removal.
fn mergeable(e: &Element) -> bool {
    !e.elements().any(|c| matches!(c.local(), "title" | "desc"))
}
/// Merge consecutive equal-attribute groups in source document order.
fn merge_groups(e: &mut Element) {
    let mut i = e.children.len();
    while i > 0 {
        i -= 1;
        let Some(Node::Element(current)) = e.children.get(i) else {
            continue;
        };
        if current.local() != "g" || current.attrs.is_empty() {
            continue;
        }
        let attrs = &current.attrs;
        let mut start = i;
        let mut count = 1;
        while start > 0 {
            match &e.children[start - 1] {
                Node::Element(c) => {
                    if c.local() != "g" || &c.attrs != attrs || !mergeable(c) {
                        break;
                    }
                    count += 1;
                    start -= 1;
                }
                _ => start -= 1,
            }
        }
        let end = i;
        i = start;
        if count < 2 {
            continue;
        }
        while !matches!(&e.children[start],Node::Element(c) if c.local()=="g") {
            start += 1;
        }
        // Move the first group's children out temporarily so the remaining
        // nodes can drain directly into them without a second node buffer.
        let Node::Element(primary) = &mut e.children[start] else {
            unreachable!()
        };
        let mut children = std::mem::take(&mut primary.children);
        for node in e.children.drain(start + 1..=end) {
            match node {
                Node::Element(group) => children.extend(group.children),
                other => children.push(other),
            }
        }
        let Node::Element(primary) = &mut e.children[start] else {
            unreachable!()
        };
        primary.children = children;
    }
    for c in e.elements_mut() {
        merge_groups(c);
    }
}
/// Hoist shared inheritable attributes unless referenced children or text forbid it.
fn hoist_attributes(
    e: &mut Element,
    refs: &BTreeSet<String>,
    source_profile: bool,
) -> Result<(), SvgMinifyError> {
    if e.children
        .iter()
        .any(|c| matches!(c,Node::Text(t) if !t.trim().is_empty()))
    {
        return Ok(());
    }
    for c in e.elements_mut() {
        if !refs.contains(c.get("id")) {
            hoist_attributes(c, refs, source_profile)?;
        }
    }
    let children: Vec<_> = e
        .elements()
        .filter(|c| !refs.contains(c.get("id")))
        .collect();
    if children.len() < 2 {
        return Ok(());
    }
    let common: BTreeMap<_, _> = children[0]
        .attrs
        .iter()
        .filter(|(k, v)| {
            INHERITABLE.contains(k)
                && children.iter().skip(1).all(|c| {
                    matches!(
                        c.local(),
                        "set" | "animate" | "animateColor" | "animateTransform" | "animateMotion"
                    ) || c.get(k) == v.as_str()
                })
        })
        .map(|(k, v)| (k.to_owned(), v.clone()))
        .collect();
    for (key, value) in common {
        for c in e.elements_mut() {
            if !refs.contains(c.get("id")) {
                let removed = c.attrs.remove(&key);
                if source_profile && removed.is_none() {
                    // The source intersection treats an absent attribute as
                    // an empty value. Its subsequent removal raises NotFoundErr
                    // with an empty message, so the drawer uses string minification.
                    return Err(SvgMinifyError(String::new()));
                }
            }
        }
        e.attrs.insert(attributes::intern(&key), value);
    }
    Ok(())
}
/// Delete parent attributes every direct child overrides, traversing descendants first.
fn remove_unused_parent_attributes(e: &mut Element) {
    for c in e.elements_mut() {
        remove_unused_parent_attributes(c);
    }
    let children: Vec<_> = e.elements().collect();
    if children.len() < 2 {
        return;
    }
    let unused: Vec<_> = e
        .attrs
        .keys()
        .filter(|k| {
            INHERITABLE.contains(k)
                && children
                    .iter()
                    .all(|c| !c.get(k).is_empty() && c.get(k) != "inherit")
        })
        .map(str::to_owned)
        .collect();
    for key in unused {
        e.attrs.remove(&key);
    }
}
/// Promote attribute-less groups while retaining switch alternatives and accessibility.
fn collapse_groups(e: &mut Element) -> bool {
    let mut changed = false;
    let switch = e.local() == "switch";
    let mut children = Vec::new();
    for node in std::mem::take(&mut e.children) {
        if let Node::Element(mut c) = node {
            changed |= collapse_groups(&mut c);
            if !switch && c.local() == "g" && c.attrs.is_empty() && mergeable(&c) {
                children.extend(c.children);
                changed = true;
            } else {
                children.push(Node::Element(c));
            }
        } else {
            children.push(node);
        }
    }
    e.children = children;
    changed
}

/// Position and size attributes holding one SVG length.
fn is_length_attribute(name: &str) -> bool {
    matches!(
        name,
        "x" | "y"
            | "width"
            | "height"
            | "cx"
            | "cy"
            | "r"
            | "rx"
            | "ry"
            | "x1"
            | "y1"
            | "x2"
            | "y2"
            | "fx"
            | "fy"
            | "offset"
    )
}

/// Scour shape lengths, polygons, paths and numeric presentation values.
fn geometry(
    e: &mut Element,
    root: bool,
    options: &SvgOptimizeOptions,
) -> Result<(), SvgMinifyError> {
    if matches!(e.local(), "polygon" | "polyline") {
        let old = e.get("points");
        let mut values = Vec::new();
        let mut i = 0;
        let bytes = old.as_bytes();
        while i < bytes.len() {
            if bytes[i].is_ascii_whitespace() || bytes[i] == b',' {
                i += 1;
                continue;
            }
            let Some(end) = number_end(bytes, i) else {
                values.clear();
                break;
            };
            let Ok(value) = decimal(&old[i..end]) else {
                values.clear();
                break;
            };
            values.push(value);
            i = end;
        }
        if values.len() % 2 != 0 {
            values.clear();
        }
        if e.local() == "polygon" && values.len() >= 4 && values[..2] == values[values.len() - 2..]
        {
            values.truncate(values.len() - 2);
        }
        e.attrs.insert(
            "points".into(),
            values
                .iter()
                .map(|v| {
                    scour_number(
                        v,
                        options.flag("renderer_workaround"),
                        options.integer("digits"),
                    )
                })
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    if e.local() == "path" {
        optimize_path(e, options)?;
    }
    let has_lengths = matches!(
        e.local(),
        "svg"
            | "image"
            | "rect"
            | "circle"
            | "ellipse"
            | "line"
            | "linearGradient"
            | "radialGradient"
            | "stop"
            | "filter"
    );
    // Each attribute is shortened on its own, so one pass covers both groups.
    for (key, value) in e.attrs.iter_mut() {
        if has_lengths && is_length_attribute(key) {
            *value = scour_length(value, options);
        } else if NUMERIC_PROPERTIES.contains(&key) {
            let short = scour_length(value, options);
            if short.len() < value.len() {
                *value = short;
            }
        }
    }
    if root && !e.get("viewBox").is_empty() {
        let values = e
            .get("viewBox")
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter(|v| !v.is_empty());
        let parsed: Result<Vec<_>, _> = values.map(decimal).collect();
        if let Ok(values) = parsed {
            e.attrs.insert(
                "viewBox".into(),
                values
                    .iter()
                    .map(|v| scour_number(v, false, options.integer("digits")))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
    }
    for c in e.elements_mut() {
        geometry(c, false, options)?;
    }
    e.children
        .retain(|n| !matches!(n,Node::Element(c) if c.local()=="path"&&c.get("d").is_empty()));
    Ok(())
}

/// Remove element-specific and untainted inherited defaults in document order.
///
/// Zero coordinates require a recognized SVG length unit. Width/height=100%
/// and element-specific textual defaults can be removed independently. For
/// inherited presentation values, a non-default ancestor taints the property:
/// descendants then retain even an explicit default, preserving their override.
/// Marker shorthand/longhand taint is coupled. Each child receives the same
/// parent snapshot, preventing one sibling's overrides from tainting another.
fn defaults(e: &mut Element, inherited: u128, source_profile: bool) -> Result<(), SvgMinifyError> {
    if source_profile {
        gradients::defaults(e)?;
        document::defaults(e)?;
    }
    let local = e.local().to_string();
    if e.get("externalResourcesRequired") == "false" {
        e.attrs.remove("externalResourcesRequired");
    }
    let coordinates: &[&str] = match local.as_str() {
        "svg" | "rect" | "use" | "text" => &["x", "y"],
        "circle" | "ellipse" => &["cx", "cy"],
        "line" => &["x1", "y1", "x2", "y2"],
        _ => &[],
    };
    for key in coordinates {
        if let Some(value) = e.attrs.get(key) {
            let end = number_end(value.as_bytes(), 0);
            if end.is_some_and(|end| {
                ["", "%", "px", "pt", "pc", "mm", "cm", "in", "em", "ex"].contains(&&value[end..])
                    && is_decimal_zero(&value[..end])
            }) {
                e.attrs.remove(key);
            }
        }
    }
    if local == "svg" {
        for key in ["width", "height"] {
            if e.get(key) == "100%" {
                e.attrs.remove(key);
            }
        }
        if e.get("baseProfile") == "none" {
            e.attrs.remove("baseProfile");
        }
    }
    if matches!(
        local.as_str(),
        "svg" | "symbol" | "image" | "view" | "marker" | "pattern"
    ) && e.get("preserveAspectRatio") == "xMidYMid meet"
    {
        e.attrs.remove("preserveAspectRatio");
    }
    if local == "text" && e.get("lengthAdjust") == "spacing" {
        e.attrs.remove("lengthAdjust");
    }
    // Only names from the default table can taint a property, so one bit per
    // table entry represents the inherited set.
    const { assert!(DEFAULT_PROPERTIES.len() <= u128::BITS as usize) };
    let position = |name: &str| {
        DEFAULT_PROPERTIES
            .iter()
            .position(|(property, _)| *property == name)
    };
    let bit = |name: &str| position(name).map_or(0, |index| 1u128 << index);
    let mut tainted = inherited;
    e.attrs.retain(|key, value| {
        let Some(index) = position(key) else {
            return true;
        };
        if tainted & (1 << index) != 0 {
            return true;
        }
        if value == DEFAULT_PROPERTIES[index].1 {
            return false;
        }
        tainted |= 1 << index;
        if key == "marker" {
            tainted |= bit("marker-start") | bit("marker-mid") | bit("marker-end");
        }
        if matches!(key, "marker-start" | "marker-mid" | "marker-end") {
            tainted |= bit("marker");
        }
        true
    });
    for c in e.elements_mut() {
        defaults(c, tainted, source_profile)?;
    }
    Ok(())
}

/// Parse SVG transform lists with exact decimal arguments.
fn parse_transforms(
    value: &str,
    options: &SvgOptimizeOptions,
) -> Option<Vec<(&'static str, Vec<Coordinate>)>> {
    let mut remaining = value.trim();
    let float = options.text("decimal_engine") == "float";
    let mut out = Vec::new();
    while !remaining.is_empty() {
        let open = remaining.find('(')?;
        let name = match remaining[..open].trim() {
            "translate" => "translate",
            "scale" => "scale",
            "rotate" => "rotate",
            "skewX" => "skewX",
            "skewY" => "skewY",
            "matrix" => "matrix",
            _ => "",
        };
        let close = remaining.find(')')?;
        let mut data = Vec::new();
        let mut i = open + 1;
        let bytes = remaining.as_bytes();
        while i < close {
            if bytes[i].is_ascii_whitespace() || bytes[i] == b',' {
                i += 1;
                continue;
            }
            let end = number_end(bytes, i)?;
            if end > close {
                return None;
            }
            data.push(Coordinate::parse(&remaining[i..end], float).ok()?);
            i = end;
        }
        let valid = match name {
            "translate" | "scale" => matches!(data.len(), 1 | 2),
            "rotate" => matches!(data.len(), 1 | 3),
            "skewX" | "skewY" => data.len() == 1,
            "matrix" => data.len() == 6,
            _ => false,
        };
        if !valid {
            return None;
        }
        out.push((name, data));
        remaining = remaining[close + 1..]
            .trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
    }
    Some(out)
}
/// Reference rotation window [-90,270), with sign-preserving decimal remainder.
fn angle(value: &Coordinate) -> Result<Coordinate, SvgMinifyError> {
    if value.is_negative_zero() {
        return Ok(value.clone());
    }
    // BigDecimal discards the sign of a zero remainder. A negative whole
    // rotation must keep it just like an explicit `-0` transform.
    let negative = value < &Coordinate::from(0);
    let mut value = (value % Coordinate::from(360))?;
    if negative && value == Coordinate::from(0) {
        return Ok(Coordinate::NegativeZero);
    }
    if value >= Coordinate::from(270) {
        value = (value - Coordinate::from(360))?;
    } else if value < Coordinate::from(-90) {
        value = (value + Coordinate::from(360))?;
    }
    Ok(value)
}
/// Recover elementary matrix forms, reduce defaults, combine same-type transforms.
fn simplify_transforms(
    data: &mut Vec<(&'static str, Vec<Coordinate>)>,
    source_profile: bool,
) -> Result<(), SvgMinifyError> {
    let one = Coordinate::from(1);
    if data.len() == 1 && data[0].0 == "matrix" {
        let m = data[0].1.clone();
        if m == vec![
            one.clone(),
            Coordinate::from(0),
            Coordinate::from(0),
            one.clone(),
            Coordinate::from(0),
            Coordinate::from(0),
        ] {
            data.clear();
        } else if m[0] == one
            && m[1] == Coordinate::from(0)
            && m[2] == Coordinate::from(0)
            && m[3] == one
        {
            data[0] = ("translate", m[4..].to_vec());
        } else if m[1] == Coordinate::from(0)
            && m[2] == Coordinate::from(0)
            && m[4] == Coordinate::from(0)
            && m[5] == Coordinate::from(0)
        {
            data[0] = ("scale", vec![m[0].clone(), m[3].clone()]);
        } else if source_profile
            && m[0] == m[3]
            && m[0] >= Coordinate::from(-1)
            && m[0] <= one
            && m[4] == Coordinate::from(0)
            && -&m[1] == m[2]
            && m[1] >= Coordinate::from(-1)
            && m[1] <= one
            && m[5] == Coordinate::from(0)
            && {
                let squared = coordinate_context(m[1].square()? + m[0].square()?)?;
                let residual = coordinate_context(squared - Coordinate::from(1))?;
                residual.to_float()?.abs() < 1e-15
            }
        {
            // Preserve the Source's explicit binary64 asin/degrees boundary,
            // then rebuild its Decimal(str(...)) in the selected engine. The
            // coefficient signs choose the outer quadrants before angle().
            let degrees = m[1].to_float()?.asin() * (180.0 / std::f64::consts::PI);
            let mut rotation = Coordinate::parse(&format!("{degrees:?}"), m[1].is_float())?;
            if m[0] < Coordinate::from(0) {
                rotation = if m[1] < Coordinate::from(0) {
                    coordinate_context(Coordinate::from(-180) - rotation)?
                } else {
                    coordinate_context(Coordinate::from(180) - rotation)?
                };
            }
            data[0] = ("rotate", vec![rotation]);
        } else if !source_profile
            && m[0] == m[3]
            && m[2] == -&m[1]
            && m[4] == Coordinate::from(0)
            && m[5] == Coordinate::from(0)
        {
            // The compact compatibility API retains its established checked
            // refusal; actual Source-profile consumers use recovery above.
            return Err(SvgMinifyError(
                "rotational matrix recovery requires validated libm parity".into(),
            ));
        }
    }
    for (name, args) in data.iter_mut() {
        match *name {
            "translate" => {
                if args.len() == 2 && args[1] == Coordinate::from(0) {
                    args.pop();
                }
            }
            "rotate" => {
                args[0] = angle(&args[0])?;
                if args.len() == 3
                    && args[1] == Coordinate::from(0)
                    && args[2] == Coordinate::from(0)
                {
                    args.truncate(1);
                }
            }
            "scale" if args.len() == 2 && args[0] == args[1] => {
                args.pop();
            }
            _ => {}
        }
    }
    let mut i = 1;
    while i < data.len() {
        let (current_name, current) = data[i].clone();
        let (previous_name, previous) = &mut data[i - 1];
        if current_name == *previous_name && current_name == "translate" {
            previous[0] = coordinate_context(&previous[0] + &current[0])?;
            if current.len() == 2 {
                if previous.len() == 2 {
                    previous[1] = coordinate_context(&previous[1] + &current[1])?;
                } else {
                    previous.push(current[1].clone());
                }
            }
            if previous.len() == 1 {
                return Err(SvgMinifyError(
                    "source single-argument translate coalescing raises IndexError".into(),
                ));
            }
            let identity = previous[0] == Coordinate::from(0) && previous[1] == Coordinate::from(0);
            data.remove(i);
            if identity {
                data.remove(i - 1);
                i = i.saturating_sub(1).max(1);
            }
        } else if current_name == *previous_name
            && current_name == "rotate"
            && current.len() == 1
            && previous.len() == 1
        {
            previous[0] = angle(&coordinate_context(&previous[0] + &current[0])?)?;
            data.remove(i);
        } else if current_name == *previous_name && current_name == "scale" {
            previous[0] = coordinate_context(&previous[0] * &current[0])?;
            if previous.len() == 2 && current.len() == 2 {
                previous[1] = coordinate_context(&previous[1] * &current[1])?;
            } else if previous.len() == 1 && current.len() == 2 {
                previous.push(coordinate_context(&previous[0] * &current[1])?);
            } else if previous.len() == 2 && current.len() == 1 {
                previous[1] = coordinate_context(&previous[1] * &current[0])?;
            }
            let identity = previous[0] == one && (previous.len() == 1 || previous[1] == one);
            data.remove(i);
            if identity {
                data.remove(i - 1);
                i = i.saturating_sub(1).max(1);
            }
        } else {
            i += 1;
        }
    }
    data.retain(|(name, args)| {
        !(matches!(*name, "rotate" | "skewX" | "skewY")
            && args.len() == 1
            && args[0] == Coordinate::from(0))
    });
    Ok(())
}
/// Optimize transform attributes only when the resulting spelling is shorter.
/// Unparseable lists stay unchanged; the producer's single-argument translate
/// coalescing failure remains checked; Source-profile matrices use the same
/// selected arithmetic before the existing final decimal formatting stage.
fn transforms(
    e: &mut Element,
    options: &SvgOptimizeOptions,
    source_profile: bool,
) -> Result<(), SvgMinifyError> {
    for key in ["transform", "patternTransform", "gradientTransform"] {
        if let Some(old) = e.attrs.get(key)
            && let Some(mut data) = parse_transforms(old, options)
        {
            simplify_transforms(&mut data, source_profile)?;
            let digits = options.integer("digits");
            let mut optimized = String::with_capacity(old.len());
            for (index, (name, args)) in data.iter().enumerate() {
                if index > 0 {
                    optimized.push(' ');
                }
                optimized.push_str(name);
                optimized.push('(');
                for (position, value) in args.iter().enumerate() {
                    if position > 0 {
                        optimized.push(' ');
                    }
                    if value.is_negative_zero() {
                        optimized.push_str("-0");
                    } else {
                        optimized.push_str(&value.scour(false, digits)?);
                    }
                }
                optimized.push(')');
            }
            if optimized.len() < old.len() {
                if optimized.is_empty() {
                    e.attrs.remove(key);
                } else {
                    e.attrs.insert(key.into(), optimized);
                }
            }
        }
    }
    for c in e.elements_mut() {
        transforms(c, options, source_profile)?;
    }
    Ok(())
}

/// Reject unimplemented transformations explicitly instead of claiming compatibility.
fn supported_document(e: &Element, source_profile: bool) -> Result<(), SvgMinifyError> {
    if e.local() == "path" && e.get("d").starts_with("var(") {
        return Err(SvgMinifyError(
            "source CSS path variable optimization fails".into(),
        ));
    }
    if !source_profile
        && [
            "pattern",
            "image",
            "foreignObject",
            "linearGradient",
            "radialGradient",
        ]
        .contains(&e.local())
    {
        return Err(SvgMinifyError(format!(
            "{} optimization is not yet implemented",
            e.local()
        )));
    }
    for c in e.elements() {
        supported_document(c, source_profile)?;
    }
    Ok(())
}

/// Optimize a UTF-8 chart SVG with the reference's default decimal passes.
///
/// Geometry is rounded using decimal HALF_EVEN, five significant digits and
/// the source's integer requantization rule. Paths use relative coordinates;
/// attribute inheritance, SVG references and visible mixed text are preserved.
/// No astronomical engine, Python process, binary32 conversion or tolerance is
/// used. Malformed path/transform/length attributes retain source behavior by
/// remaining unchanged; malformed XML, DTDs, gradient/pattern/image/
/// foreignObject elements, CSS-variable path data and rotational matrix
/// recovery return an explicit error. A missing document `xmlns` is defaulted
/// to the SVG namespace so the output stays a standalone SVG document.
///
/// This function implements the chart-produced grammar. An unsupported input
/// is an error rather than a successful approximation; callers can separately
/// expose the source's documented string fallback, without treating fallback
/// output as optimizer parity.
///
/// # Example
///
/// ```
/// use kerykeion_core::rendering::charts::apply_svg_post_processing;
/// let svg = "<svg xmlns='http://www.w3.org/2000/svg'><circle r='12.34567'/></svg>";
/// let optimized = apply_svg_post_processing(svg, true, false);
/// assert!(optimized.contains("12.346"));
/// ```
pub fn optimize_svg(input: &str) -> Result<String, SvgMinifyError> {
    optimize_pipeline(
        input,
        &SvgOptimizeOptions::default().checked()?,
        false,
        &mut resources::NoResources,
    )
    .map_err(SvgResourceError::document)
}

/// Optimize with checked source-format options over the existing native passes.
/// Unlike the compatibility [`optimize_svg`] wrapper, this service honors XML
/// prolog/newline/indent/quote defaults and requested configured values. Numbers
/// are decimal rendering quantities; no astronomical input is changed.
///
/// # Errors
/// Invalid options, unsupported selected passes and the existing unsupported
/// document grammar return explicit errors, with no external optimizer call.
/// Patterns, mixed foreign content and image references needing no raster read
/// use the existing DOM passes. With embedding selected, a bound image href
/// whose raw POSIX basename selects png/jpg/gif remains an explicit IO error;
/// no external resource is opened. Float path/transform arithmetic is selected
/// by the options; internal entities need the warning capability provided by
/// [`optimize_svg_with_resources`]. The compact wrapper's grammar is unchanged.
pub fn optimize_svg_with_options(
    input: &str,
    options: &SvgOptimizeOptions,
) -> Result<String, SvgMinifyError> {
    optimize_pipeline(
        input,
        &options.clone().checked()?,
        true,
        &mut resources::NoResources,
    )
    .map_err(SvgResourceError::document)
}

/// Optimize through the same Source-profile passes with selected warning/raster
/// resources. The caller supplies real IO; no global provider/client is created.
///
/// # Errors
/// Invalid options, XML/geometry failures and original provider failures remain
/// separate. Warning errors occur before parse; raster failures retain their
/// provider identity and the shared Source catch/finally order.
pub fn optimize_svg_with_resources<R: SvgResources>(
    input: &str,
    options: &SvgOptimizeOptions,
    resources: &mut R,
) -> Result<String, SvgResourceError<R::Error>> {
    optimize_pipeline(input, &options.clone().checked()?, true, resources)
}

/// Apply the shared stage graph, choosing only its explicit serialization profile.
fn optimize_pipeline<R: SvgResources>(
    input: &str,
    options: &SvgOptimizeOptions,
    source_format: bool,
    resources: &mut R,
) -> Result<String, SvgResourceError<R::Error>> {
    if let Some(bound) = options.input_bound()
        && (input.len() as u128) > bound as u128
    {
        return Err(SvgMinifyError(format!(
            "input is {} bytes, exceeds max_input_bytes={bound}",
            input.len()
        ))
        .into());
    }
    let allow_entities = source_format && options.flag("allow_xml_entities");
    if allow_entities {
        resources
            .entity_warning()
            .map_err(SvgResourceError::Resource)?;
    }
    let (mut root, document_nodes) = parse_xml_document(input, allow_entities, source_format)?;
    if root.local() != "svg" {
        return Err(SvgMinifyError("document root must be svg".into()).into());
    }
    document_controls(&mut root, options)?;
    if source_format && !options.flag("keep_editor_data") {
        dom::editor_data(&mut root);
    }
    if !root.attrs.contains_key("xmlns") {
        root.attrs
            .insert("xmlns".into(), "http://www.w3.org/2000/svg".into());
    }
    repair_style(&mut root, false, true, options, source_format);
    if options.flag("simple_colors") {
        colors(&mut root);
    }
    loop {
        let mut refs = BTreeSet::new();
        references(&root, &mut refs);
        if !remove_definitions(&mut root, &refs, false, options) {
            break;
        }
    }
    remove_empty_containers(&mut root);
    supported_document(&root, source_format)?;
    if source_format && options.flag("strip_ids") {
        dom::strip_ids(&mut root, options);
    }
    if source_format {
        gradients::optimize(&mut root)?;
    }
    if options.flag("group_collapse") {
        merge_groups(&mut root);
    }
    if source_format && options.flag("group_create") {
        dom::create_groups(&mut root);
    }
    let mut refs = BTreeSet::new();
    references(&root, &mut refs);
    for c in root.elements_mut() {
        hoist_attributes(c, &refs, source_format)?;
    }
    remove_unused_parent_attributes(&mut root);
    if options.flag("group_collapse") {
        while collapse_groups(&mut root) {}
    }
    if source_format && options.flag("shorten_ids") {
        dom::shorten_ids(&mut root, options);
    }
    geometry(&mut root, true, options)?;
    defaults(&mut root, 0, source_format)?;
    transforms(&mut root, options, source_format)?;
    if source_format && options.flag("embed_rasters") {
        for path in dom::named_descendants(&root, "image") {
            let href = dom::xlink_href(&root, &path);
            if let Some(embedded) = resources.image(&href).map_err(SvgResourceError::Resource)? {
                dom::set_xlink_href(&mut root, &path, &embedded);
            }
        }
    }
    if source_format && options.flag("enable_viewboxing") {
        dom::viewboxing(&mut root, options)?;
    }
    let serialize_options = source_format.then(|| SerializeOptions::new(options));
    let mut output = String::with_capacity(input.len());
    if source_format && !options.flag("strip_xml_prolog") {
        output.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    }
    for node in document_nodes {
        match node {
            DocumentNode::Root => {
                serialize(&root, &mut output, false, serialize_options.as_ref(), 0)
            }
            DocumentNode::Comment(text) => {
                if options.flag("strip_comments") {
                    continue;
                }
                serialize_comment(&text, &mut output);
            }
            DocumentNode::DocType(doctype) => output.push_str(&doctype),
        }
        if source_format {
            output.push('\n');
        }
    }
    // The result is normally much shorter than the input it was sized for.
    // Release the document first, so that the copy never adds to the peak.
    drop(root);
    output.shrink_to_fit();
    Ok(output)
}

/// Remove explicitly selected descriptive/comment nodes before other passes.
/// Unsupported flow text failures use their original count-based message.
fn document_controls(e: &mut Element, options: &SvgOptimizeOptions) -> Result<(), SvgMinifyError> {
    const CONTROLS: [&str; 6] = [
        "error_on_flowtext",
        "strip_comments",
        "remove_titles",
        "remove_descriptions",
        "remove_metadata",
        "remove_descriptive_elements",
    ];
    if !CONTROLS.iter().any(|name| options.flag(name)) {
        return Ok(());
    }
    if options.flag("error_on_flowtext") {
        fn count(e: &Element) -> usize {
            usize::from(e.local() == "flowRoot") + e.elements().map(count).sum::<usize>()
        }
        let count = count(e);
        if count > 0 {
            return Err(SvgMinifyError(format!(
                "SVG input document uses {count} flow text elements, which won't render on browsers!"
            )));
        }
    }
    e.children.retain(|n| match n {
        Node::Comment(_) => !options.flag("strip_comments"),
        Node::Element(c) => !match c.local() {
            "title" => options.flag("remove_titles") || options.flag("remove_descriptive_elements"),
            "desc" => {
                options.flag("remove_descriptions") || options.flag("remove_descriptive_elements")
            }
            "metadata" => {
                options.flag("remove_metadata") || options.flag("remove_descriptive_elements")
            }
            _ => false,
        },
        _ => true,
    });
    for child in e.elements_mut() {
        document_controls(child, options)?;
    }
    Ok(())
}

/// Presentation properties recognized by the source SVG/CSS pass.
const PRESENTATION: &[&str] = &[
    "alignment-baseline",
    "audio-level",
    "baseline-shift",
    "buffered-rendering",
    "clip",
    "clip-path",
    "clip-rule",
    "color",
    "color-interpolation",
    "color-interpolation-filters",
    "color-profile",
    "color-rendering",
    "cursor",
    "direction",
    "display",
    "display-align",
    "dominant-baseline",
    "enable-background",
    "fill",
    "fill-opacity",
    "fill-rule",
    "filter",
    "flood-color",
    "flood-opacity",
    "font",
    "font-family",
    "font-size",
    "font-size-adjust",
    "font-stretch",
    "font-style",
    "font-variant",
    "font-weight",
    "glyph-orientation-horizontal",
    "glyph-orientation-vertical",
    "image-rendering",
    "kerning",
    "letter-spacing",
    "lighting-color",
    "line-increment",
    "marker",
    "marker-end",
    "marker-mid",
    "marker-start",
    "mask",
    "opacity",
    "overflow",
    "pointer-events",
    "shape-rendering",
    "solid-color",
    "solid-opacity",
    "stop-color",
    "stop-opacity",
    "stroke",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-opacity",
    "stroke-width",
    "text-align",
    "text-anchor",
    "text-decoration",
    "text-rendering",
    "unicode-bidi",
    "vector-effect",
    "viewport-fill",
    "viewport-fill-opacity",
    "visibility",
    "word-spacing",
    "writing-mode",
];

/// Properties eligible for common-child attribute hoisting.
const INHERITABLE: &[&str] = &[
    "clip-rule",
    "display-align",
    "fill",
    "fill-opacity",
    "fill-rule",
    "font",
    "font-family",
    "font-size",
    "font-size-adjust",
    "font-stretch",
    "font-style",
    "font-variant",
    "font-weight",
    "letter-spacing",
    "pointer-events",
    "shape-rendering",
    "stroke",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-opacity",
    "stroke-width",
    "text-anchor",
    "text-decoration",
    "text-rendering",
    "visibility",
    "word-spacing",
    "writing-mode",
];

/// Exact SVG initial values, subject to ancestor taint before removal.
const DEFAULT_PROPERTIES: &[(&str, &str)] = &[
    ("baseline-shift", "baseline"),
    ("clip-path", "none"),
    ("clip-rule", "nonzero"),
    ("color", "#000"),
    ("color-interpolation-filters", "linearRGB"),
    ("color-interpolation", "sRGB"),
    ("direction", "ltr"),
    ("display", "inline"),
    ("enable-background", "accumulate"),
    ("fill", "#000"),
    ("fill-opacity", "1"),
    ("fill-rule", "nonzero"),
    ("filter", "none"),
    ("flood-color", "#000"),
    ("flood-opacity", "1"),
    ("font-size-adjust", "none"),
    ("font-size", "medium"),
    ("font-stretch", "normal"),
    ("font-style", "normal"),
    ("font-variant", "normal"),
    ("font-weight", "normal"),
    ("glyph-orientation-horizontal", "0deg"),
    ("letter-spacing", "normal"),
    ("lighting-color", "#fff"),
    ("marker", "none"),
    ("marker-start", "none"),
    ("marker-mid", "none"),
    ("marker-end", "none"),
    ("mask", "none"),
    ("opacity", "1"),
    ("pointer-events", "visiblePainted"),
    ("stop-color", "#000"),
    ("stop-opacity", "1"),
    ("stroke", "none"),
    ("stroke-dasharray", "none"),
    ("stroke-dashoffset", "0"),
    ("stroke-linecap", "butt"),
    ("stroke-linejoin", "miter"),
    ("stroke-miterlimit", "4"),
    ("stroke-opacity", "1"),
    ("stroke-width", "1"),
    ("text-anchor", "start"),
    ("text-decoration", "none"),
    ("unicode-bidi", "normal"),
    ("visibility", "visible"),
    ("word-spacing", "normal"),
    ("writing-mode", "lr-tb"),
    ("audio-level", "1"),
    ("solid-color", "#000"),
    ("solid-opacity", "1"),
    ("text-align", "start"),
    ("vector-effect", "none"),
    ("viewport-fill", "none"),
    ("viewport-fill-opacity", "1"),
];

/// CSS named-color table shortened by the source constant initialization.
const NAMED_COLORS: &[(&str, &str)] = &[
    ("aliceblue", "#f0f8ff"),
    ("antiquewhite", "#faebd7"),
    ("aqua", "#0ff"),
    ("aquamarine", "#7fffd4"),
    ("azure", "#f0ffff"),
    ("beige", "#f5f5dc"),
    ("bisque", "#ffe4c4"),
    ("black", "#000"),
    ("blanchedalmond", "#ffebcd"),
    ("blue", "#00f"),
    ("blueviolet", "#8a2be2"),
    ("brown", "#a52a2a"),
    ("burlywood", "#deb887"),
    ("cadetblue", "#5f9ea0"),
    ("chartreuse", "#7fff00"),
    ("chocolate", "#d2691e"),
    ("coral", "#ff7f50"),
    ("cornflowerblue", "#6495ed"),
    ("cornsilk", "#fff8dc"),
    ("crimson", "#dc143c"),
    ("cyan", "#0ff"),
    ("darkblue", "#00008b"),
    ("darkcyan", "#008b8b"),
    ("darkgoldenrod", "#b8860b"),
    ("darkgray", "#a9a9a9"),
    ("darkgreen", "#006400"),
    ("darkgrey", "#a9a9a9"),
    ("darkkhaki", "#bdb76b"),
    ("darkmagenta", "#8b008b"),
    ("darkolivegreen", "#556b2f"),
    ("darkorange", "#ff8c00"),
    ("darkorchid", "#9932cc"),
    ("darkred", "#8b0000"),
    ("darksalmon", "#e9967a"),
    ("darkseagreen", "#8fbc8f"),
    ("darkslateblue", "#483d8b"),
    ("darkslategray", "#2f4f4f"),
    ("darkslategrey", "#2f4f4f"),
    ("darkturquoise", "#00ced1"),
    ("darkviolet", "#9400d3"),
    ("deeppink", "#ff1493"),
    ("deepskyblue", "#00bfff"),
    ("dimgray", "#696969"),
    ("dimgrey", "#696969"),
    ("dodgerblue", "#1e90ff"),
    ("firebrick", "#b22222"),
    ("floralwhite", "#fffaf0"),
    ("forestgreen", "#228b22"),
    ("fuchsia", "#f0f"),
    ("gainsboro", "#dcdcdc"),
    ("ghostwhite", "#f8f8ff"),
    ("gold", "#ffd700"),
    ("goldenrod", "#daa520"),
    ("gray", "#808080"),
    ("grey", "#808080"),
    ("green", "#008000"),
    ("greenyellow", "#adff2f"),
    ("honeydew", "#f0fff0"),
    ("hotpink", "#ff69b4"),
    ("indianred", "#cd5c5c"),
    ("indigo", "#4b0082"),
    ("ivory", "#fffff0"),
    ("khaki", "#f0e68c"),
    ("lavender", "#e6e6fa"),
    ("lavenderblush", "#fff0f5"),
    ("lawngreen", "#7cfc00"),
    ("lemonchiffon", "#fffacd"),
    ("lightblue", "#add8e6"),
    ("lightcoral", "#f08080"),
    ("lightcyan", "#e0ffff"),
    ("lightgoldenrodyellow", "#fafad2"),
    ("lightgray", "#d3d3d3"),
    ("lightgreen", "#90ee90"),
    ("lightgrey", "#d3d3d3"),
    ("lightpink", "#ffb6c1"),
    ("lightsalmon", "#ffa07a"),
    ("lightseagreen", "#20b2aa"),
    ("lightskyblue", "#87cefa"),
    ("lightslategray", "#789"),
    ("lightslategrey", "#789"),
    ("lightsteelblue", "#b0c4de"),
    ("lightyellow", "#ffffe0"),
    ("lime", "#0f0"),
    ("limegreen", "#32cd32"),
    ("linen", "#faf0e6"),
    ("magenta", "#f0f"),
    ("maroon", "#800000"),
    ("mediumaquamarine", "#66cdaa"),
    ("mediumblue", "#0000cd"),
    ("mediumorchid", "#ba55d3"),
    ("mediumpurple", "#9370db"),
    ("mediumseagreen", "#3cb371"),
    ("mediumslateblue", "#7b68ee"),
    ("mediumspringgreen", "#00fa9a"),
    ("mediumturquoise", "#48d1cc"),
    ("mediumvioletred", "#c71585"),
    ("midnightblue", "#191970"),
    ("mintcream", "#f5fffa"),
    ("mistyrose", "#ffe4e1"),
    ("moccasin", "#ffe4b5"),
    ("navajowhite", "#ffdead"),
    ("navy", "#000080"),
    ("oldlace", "#fdf5e6"),
    ("olive", "#808000"),
    ("olivedrab", "#6b8e23"),
    ("orange", "#ffa500"),
    ("orangered", "#ff4500"),
    ("orchid", "#da70d6"),
    ("palegoldenrod", "#eee8aa"),
    ("palegreen", "#98fb98"),
    ("paleturquoise", "#afeeee"),
    ("palevioletred", "#db7093"),
    ("papayawhip", "#ffefd5"),
    ("peachpuff", "#ffdab9"),
    ("peru", "#cd853f"),
    ("pink", "#ffc0cb"),
    ("plum", "#dda0dd"),
    ("powderblue", "#b0e0e6"),
    ("purple", "#800080"),
    ("red", "#f00"),
    ("rosybrown", "#bc8f8f"),
    ("royalblue", "#4169e1"),
    ("saddlebrown", "#8b4513"),
    ("salmon", "#fa8072"),
    ("sandybrown", "#f4a460"),
    ("seagreen", "#2e8b57"),
    ("seashell", "#fff5ee"),
    ("sienna", "#a0522d"),
    ("silver", "#c0c0c0"),
    ("skyblue", "#87ceeb"),
    ("slateblue", "#6a5acd"),
    ("slategray", "#708090"),
    ("slategrey", "#708090"),
    ("snow", "#fffafa"),
    ("springgreen", "#00ff7f"),
    ("steelblue", "#4682b4"),
    ("tan", "#d2b48c"),
    ("teal", "#008080"),
    ("thistle", "#d8bfd8"),
    ("tomato", "#ff6347"),
    ("turquoise", "#40e0d0"),
    ("violet", "#ee82ee"),
    ("wheat", "#f5deb3"),
    ("white", "#fff"),
    ("whitesmoke", "#f5f5f5"),
    ("yellow", "#ff0"),
    ("yellowgreen", "#9acd32"),
];

/// Numeric presentation values scoured only if their text becomes shorter.
const NUMERIC_PROPERTIES: &[&str] = &[
    "opacity",
    "flood-opacity",
    "fill-opacity",
    "stroke-opacity",
    "stop-opacity",
    "stroke-miterlimit",
    "stroke-dashoffset",
    "letter-spacing",
    "word-spacing",
    "kerning",
    "font-size-adjust",
    "font-size",
    "stroke-width",
];

/// Font-related declarations removable from shapes that cannot render text.
const FONT_PROPERTIES: &[&str] = &[
    "font-family",
    "font-size",
    "font-stretch",
    "font-size-adjust",
    "font-style",
    "font-variant",
    "font-weight",
    "letter-spacing",
    "line-height",
    "kerning",
    "text-align",
    "text-anchor",
    "text-decoration",
    "text-rendering",
    "unicode-bidi",
    "word-spacing",
    "writing-mode",
];

/// Canonical attribute priority used by the source serializer before alphabetical unknowns.
const ATTRIBUTE_ORDER: &[&str] = &[
    "id",
    "xml:id",
    "class",
    "transform",
    "x",
    "y",
    "z",
    "width",
    "height",
    "x1",
    "x2",
    "y1",
    "y2",
    "dx",
    "dy",
    "rotate",
    "startOffset",
    "method",
    "spacing",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "fx",
    "fy",
    "d",
    "points",
    "alignment-baseline",
    "audio-level",
    "baseline-shift",
    "buffered-rendering",
    "clip",
    "clip-path",
    "clip-rule",
    "color",
    "color-interpolation",
    "color-interpolation-filters",
    "color-profile",
    "color-rendering",
    "cursor",
    "direction",
    "display",
    "display-align",
    "dominant-baseline",
    "enable-background",
    "fill",
    "fill-opacity",
    "fill-rule",
    "filter",
    "flood-color",
    "flood-opacity",
    "font",
    "font-family",
    "font-size",
    "font-size-adjust",
    "font-stretch",
    "font-style",
    "font-variant",
    "font-weight",
    "glyph-orientation-horizontal",
    "glyph-orientation-vertical",
    "image-rendering",
    "kerning",
    "letter-spacing",
    "lighting-color",
    "line-increment",
    "marker",
    "marker-end",
    "marker-mid",
    "marker-start",
    "mask",
    "opacity",
    "overflow",
    "pointer-events",
    "shape-rendering",
    "solid-color",
    "solid-opacity",
    "stop-color",
    "stop-opacity",
    "stroke",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-opacity",
    "stroke-width",
    "text-align",
    "text-anchor",
    "text-decoration",
    "text-rendering",
    "unicode-bidi",
    "vector-effect",
    "viewport-fill",
    "viewport-fill-opacity",
    "visibility",
    "word-spacing",
    "writing-mode",
    "style",
];

/// Text-bearing SVG elements whose serializer follows the source whitespace rules.
const TEXT_CONTENT: &[&str] = &[
    "altGlyph", "flowDiv", "flowLine", "flowPara", "flowSpan", "flowTref", "text", "textPath",
    "tref", "tspan",
];

#[cfg(test)]
mod configured_tests {
    use super::*;

    /// Reducing a clockwise whole turn must preserve the sign in a centered transform.
    #[test]
    fn whole_turn_remainders_preserve_the_source_sign() {
        for float in [false, true] {
            for token in ["-720", "-360.000000", "-0", "0", "360", "720.000000"] {
                let reduced = angle(&Coordinate::parse(token, float).unwrap()).unwrap();
                assert_eq!(reduced.to_float().unwrap(), 0.0, "{token}");
                assert_eq!(
                    reduced.is_negative_zero(),
                    token.starts_with('-'),
                    "{token}"
                );
            }
        }
    }

    #[test]
    fn style_repair_preserves_explicit_stroke_resets() {
        for style_to_xml in [false, true] {
            let mut options = SvgOptimizeOptions::default();
            options
                .set("style_to_xml", SvgOptionValue::Boolean(style_to_xml))
                .unwrap();
            for (root, group, keeps_reset) in [
                ("", "", false),
                (" stroke='none'", "", false),
                (" stroke='red'", "", true),
                (" stroke='red'", " stroke='inherit'", true),
                (" stroke='red'", " stroke='none'", false),
                (" stroke='none'", " stroke='red'", true),
                (" style='stroke:red'", "", style_to_xml),
                (" stroke='red'", " style='stroke:none'", !style_to_xml),
            ] {
                let input = format!("<svg{root}><g{group}><path style='stroke:none'/></g></svg>");
                let (mut document, _) = parse_xml_document(&input, false, true).unwrap();
                repair_style(&mut document, false, true, &options, true);

                let path = document
                    .elements()
                    .next()
                    .unwrap()
                    .elements()
                    .next()
                    .unwrap();
                let (attribute, expected) = if style_to_xml {
                    ("stroke", "none")
                } else {
                    ("style", "stroke:none")
                };
                assert_eq!(
                    path.attrs.get(attribute).map(String::as_str),
                    keeps_reset.then_some(expected),
                    "{input}, style_to_xml={style_to_xml}"
                );
            }
        }
    }

    #[test]
    fn configured_passes_and_explicit_serialization_profiles() {
        let svg = "<svg xmlns='http://www.w3.org/2000/svg'><circle r='12.34567'/></svg>";
        assert_eq!(
            optimize_svg(svg).unwrap(),
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><circle r=\"12.346\"/></svg>"
        );
        assert_eq!(
            optimize_svg_with_options(svg, &SvgOptimizeOptions::default()).unwrap(),
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\">\n <circle r=\"12.346\"/>\n</svg>\n"
        );
        let mut options = SvgOptimizeOptions::default();
        for (name, value) in [
            ("digits", SvgOptionValue::Integer(3)),
            ("cdigits", SvgOptionValue::Integer(2)),
            ("attr_quote", SvgOptionValue::Text("single".into())),
            ("newlines", SvgOptionValue::Boolean(false)),
            ("strip_xml_prolog", SvgOptionValue::Boolean(true)),
            ("remove_titles", SvgOptionValue::Boolean(true)),
            ("simple_colors", SvgOptionValue::Boolean(false)),
            ("style_to_xml", SvgOptionValue::Boolean(false)),
            ("group_collapse", SvgOptionValue::Boolean(false)),
            ("keep_defs", SvgOptionValue::Boolean(true)),
        ] {
            options.set(name, value).unwrap();
        }
        let result = optimize_svg_with_options("<svg xmlns='http://www.w3.org/2000/svg'><title>remove</title><defs><circle id='unused' r='1'/></defs><g id='group'><circle r='12.34567' fill='#ff0000'/></g></svg>", &options).unwrap();
        assert!(result.contains("r='12.3'"));
        assert!(result.contains("id='unused'"));
        assert!(result.contains("id='group'"));
        assert!(result.contains("#ff0000"));
        assert!(!result.contains("<title"));
        assert!(!result.contains("<?xml"));
        options
            .set("xml_backend", SvgOptionValue::Text("unimplemented".into()))
            .unwrap();
        assert!(
            optimize_svg_with_options(svg, &options)
                .unwrap_err()
                .to_string()
                .contains("xml_backend")
        );
    }
}
