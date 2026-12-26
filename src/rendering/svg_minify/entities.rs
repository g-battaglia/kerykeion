//! DTD declarations and entity metadata for the existing quick-xml reader.
//!
//! The reader still owns XML tokens, attributes, element nesting and character
//! references. This state records document identifiers, explicit attribute type
//! metadata and general entity values. Entity markup is fed back
//! through that same reader at the current element depth, not parsed separately.

use super::SvgMinifyError;
use std::collections::BTreeMap;

/// Per-document raw declarations. The first declaration wins, and unused
/// recursive/undefined entities are not eagerly expanded during collection.
#[derive(Default)]
pub(super) struct Entities {
    values: BTreeMap<String, EntityValue>,
    /// DTD attribute type metadata affects explicit values, never insertion of
    /// defaults: the Source DOM requests specified_attributes=True.
    attributes: BTreeMap<(String, String), bool>,
    /// Expat's default NEVER parameter policy skips declarations after the
    /// first skipped parameter reference and permits undeclared general refs.
    skipped_parameter: bool,
    /// The original internal subset is retained by minidom's document node.
    /// Only its outer declaration spacing is normalized on serialization.
    pub(super) doctype: Option<String>,
}

impl Entities {
    /// Read the existing reader's DTD token without external IO. Public/system
    /// identifiers are retained with minidom's declaration formatting. The raw
    /// internal subset survives unchanged; its supported declarations only
    /// affect entity replacement and explicit attribute normalization.
    pub(super) fn declare(
        &mut self,
        doctype: &str,
        allow_entities: bool,
    ) -> Result<(), SvgMinifyError> {
        let split = unquoted(doctype, '[');
        let header = split.map_or(doctype, |start| &doctype[..start]);
        let mut header = Tokens::new(header);
        let name = header.word()?;
        let mut declaration = format!("<!DOCTYPE {name}");
        if !header.empty() {
            let kind = header.word()?;
            let first = header.quoted()?;
            match kind {
                "SYSTEM" => {
                    if !first.is_empty() {
                        declaration.push_str(&format!("  SYSTEM '{first}'"));
                    }
                }
                "PUBLIC" => {
                    let system = header.quoted()?;
                    let public = first.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
                    if !public.is_empty() {
                        declaration.push_str(&format!("  PUBLIC '{public}'  '{system}'"));
                    } else if !system.is_empty() {
                        declaration.push_str(&format!("  SYSTEM '{system}'"));
                    }
                }
                _ => return Err(SvgMinifyError("invalid XML document type header".into())),
            }
        }
        header.finish()?;
        if let Some(start) = split {
            let end = doctype
                .rfind(']')
                .ok_or_else(|| SvgMinifyError("unclosed XML internal subset".into()))?;
            if !doctype[end + 1..].trim().is_empty() {
                return Err(SvgMinifyError("invalid XML document type tail".into()));
            }
            let subset = &doctype[start + 1..end];
            self.subset(subset, allow_entities)?;
            declaration.push_str(" [");
            declaration.push_str(subset);
            declaration.push(']');
        }
        declaration.push('>');
        self.doctype = Some(declaration);
        Ok(())
    }

    /// Consume declarations in their Source order. Parameter replacement text
    /// is not executed: ExpatBuilder never enables parameter entity parsing.
    /// After a skipped reference later declarations have no application effect.
    fn subset(&mut self, mut rest: &str, allow_entities: bool) -> Result<(), SvgMinifyError> {
        while !rest.trim_start().is_empty() {
            rest = rest.trim_start();
            if let Some(comment) = rest.strip_prefix("<!--") {
                let end = comment
                    .find("-->")
                    .ok_or_else(|| SvgMinifyError("unclosed DTD comment".into()))?;
                rest = &comment[end + 3..];
                continue;
            }
            if let Some(pi) = rest.strip_prefix("<?") {
                let end = pi
                    .find("?>")
                    .ok_or_else(|| SvgMinifyError("unclosed DTD processing instruction".into()))?;
                rest = &pi[end + 2..];
                continue;
            }
            if let Some(parameter) = rest.strip_prefix('%') {
                let end = parameter
                    .find(';')
                    .ok_or_else(|| SvgMinifyError("unclosed XML parameter reference".into()))?;
                self.skipped_parameter = true;
                rest = &parameter[end + 1..];
                continue;
            }
            let body = rest
                .strip_prefix("<!")
                .ok_or_else(|| SvgMinifyError("invalid XML internal declaration".into()))?;
            let end = unquoted(body, '>')
                .ok_or_else(|| SvgMinifyError("unclosed XML internal declaration".into()))?;
            let mut tokens = Tokens::new(&body[..end]);
            let kind = tokens.word()?;
            if !self.skipped_parameter {
                match kind {
                    "ENTITY" => self.entity(&mut tokens, allow_entities)?,
                    "ATTLIST" => self.attlist(&mut tokens)?,
                    // Default DOM options retain whitespace-in-element-content;
                    // these declarations contribute only to the retained DTD.
                    "ELEMENT" | "NOTATION" => {}
                    _ => return Err(SvgMinifyError("unsupported XML declaration".into())),
                }
            }
            rest = &body[end + 1..];
        }
        Ok(())
    }

    /// Record the first general entity declaration. Secure Source parsing rejects
    /// entity declarations, including parameter declarations, before reference
    /// use. Permissive external parsed entities are empty: its handler returns
    /// success without opening a resource. Unparsed entities cannot be text.
    fn entity(&mut self, tokens: &mut Tokens<'_>, allow: bool) -> Result<(), SvgMinifyError> {
        if !allow {
            return Err(SvgMinifyError(
                "XML entity declarations are forbidden".into(),
            ));
        }
        let parameter = tokens.consume("%");
        let name = tokens.word()?;
        let value = if tokens.is_quoted() {
            let text = tokens.quoted()?;
            if text.split('%').skip(1).any(|tail| {
                tail.find(';').is_some_and(|end| {
                    end > 0
                        && tail[..end]
                            .chars()
                            .all(|c| c.is_alphanumeric() || "_:-.".contains(c))
                })
            }) {
                return Err(SvgMinifyError(
                    "parameter reference inside XML entity declaration".into(),
                ));
            }
            EntityValue::Internal(text.replace("\r\n", "\n").replace('\r', "\n"))
        } else {
            match tokens.word()? {
                "SYSTEM" => {
                    tokens.quoted()?;
                }
                "PUBLIC" => {
                    tokens.quoted()?;
                    tokens.quoted()?;
                }
                _ => {
                    return Err(SvgMinifyError(
                        "invalid external XML entity declaration".into(),
                    ));
                }
            }
            if tokens.consume("NDATA") {
                tokens.word()?;
                EntityValue::Unparsed
            } else {
                EntityValue::External
            }
        };
        tokens.finish()?;
        if !parameter {
            self.values.entry(name.into()).or_insert(value);
        }
        Ok(())
    }

    /// Keep the first declared type for each attribute. Defaults/#FIXED are
    /// parsed but not inserted, matching specified-only DOM construction.
    fn attlist(&mut self, tokens: &mut Tokens<'_>) -> Result<(), SvgMinifyError> {
        let element = tokens.word()?;
        while !tokens.empty() {
            let attribute = tokens.word()?;
            let cdata = if tokens.starts("(") {
                tokens.group()?;
                false
            } else {
                let kind = tokens.word()?;
                if kind == "NOTATION" {
                    tokens.group()?;
                }
                kind == "CDATA"
            };
            if tokens.consume("#FIXED")
                || (!tokens.consume("#IMPLIED") && !tokens.consume("#REQUIRED"))
            {
                tokens.quoted()?;
            }
            self.attributes
                .entry((element.into(), attribute.into()))
                .or_insert(cdata);
        }
        Ok(())
    }

    /// Expat's second normalization step for declared non-CDATA attributes
    /// collapses only U+0020; character-referenced tabs and Unicode spaces stay.
    pub(super) fn normalize_attribute(&self, element: &str, name: &str, text: String) -> String {
        if !self.attributes.is_empty()
            && self.attributes.get(&(element.into(), name.into())) == Some(&false)
        {
            text.split(' ')
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            text
        }
    }

    /// Borrow an unexpanded content replacement. The caller's existing reader
    /// expands nested references and markup while maintaining the active-name
    /// stack, so cycles fail without adding a synthetic nesting limit.
    pub(super) fn value(&self, name: &str) -> Result<Option<&str>, SvgMinifyError> {
        match self.values.get(name) {
            Some(EntityValue::Internal(value)) => Ok(Some(value)),
            Some(EntityValue::External) => Ok(Some("")),
            Some(EntityValue::Unparsed) => {
                Err(SvgMinifyError("unparsed XML entity used in content".into()))
            }
            None if self.skipped_parameter
                && quick_xml::escape::resolve_predefined_entity(name).is_none()
                && !name.starts_with('#') =>
            {
                Ok(Some(""))
            }
            None => Ok(None),
        }
    }

    /// Resolve only custom references actually used by this attribute. Numeric
    /// and predefined references remain encoded for quick-xml's XML1 attribute
    /// normalizer, retaining character-reference whitespace semantics. Lazy
    /// traversal preserves first-definition and unused-cycle behavior.
    pub(super) fn attribute_values(
        &self,
        text: &str,
    ) -> Result<BTreeMap<String, String>, SvgMinifyError> {
        let mut out = BTreeMap::new();
        for name in references(text) {
            if self.values.contains_key(name) {
                let value = self.attribute_value(name, &mut Vec::new())?;
                out.insert(name.into(), value);
            }
        }
        Ok(out)
    }

    /// Expand custom attribute references while leaving XML's primitive entity
    /// forms to the existing normalizer. Recursive names are real XML errors.
    fn attribute_value(
        &self,
        name: &str,
        active: &mut Vec<String>,
    ) -> Result<String, SvgMinifyError> {
        if active.iter().any(|item| item == name) {
            return Err(SvgMinifyError("recursive XML entity reference".into()));
        }
        active.push(name.into());
        let Some(EntityValue::Internal(value)) = self.values.get(name) else {
            return Err(SvgMinifyError(
                "external XML entity used in attribute".into(),
            ));
        };
        let mut result = String::new();
        let mut rest = value.as_str();
        while let Some(start) = rest.find('&') {
            result.push_str(&rest[..start]);
            let Some(end) = rest[start..].find(';').map(|i| i + start) else {
                return Err(SvgMinifyError("unterminated XML entity reference".into()));
            };
            let nested = &rest[start + 1..end];
            if self.values.contains_key(nested) {
                result.push_str(&self.attribute_value(nested, active)?);
            } else {
                result.push_str(&rest[start..=end]);
            }
            rest = &rest[end + 1..];
        }
        result.push_str(rest);
        active.pop();
        Ok(result)
    }
}

/// Read only reference names; token validation/normalization stays in quick-xml.
fn references(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        let start = text.find('&')?;
        text = &text[start + 1..];
        let end = text.find(';')?;
        let name = &text[..end];
        text = &text[end + 1..];
        Some(name)
    })
}

/// General entity replacement mode; external reads are never implicitly added.
enum EntityValue {
    Internal(String),
    External,
    Unparsed,
}

/// Locate a DTD delimiter outside its quoted literals, retaining byte offsets.
fn unquoted(text: &str, needle: char) -> Option<usize> {
    let mut quote = None;
    for (index, ch) in text.char_indices() {
        match (quote, ch) {
            (Some(current), ch) if current == ch => quote = None,
            (None, '\'' | '"') => quote = Some(ch),
            (None, ch) if ch == needle => return Some(index),
            _ => {}
        }
    }
    None
}

/// Operands within one already-lexed declaration; this is not a document/XML
/// reader. Quoted literals retain their original contents and default spacing.
struct Tokens<'a> {
    rest: &'a str,
}
impl<'a> Tokens<'a> {
    fn new(rest: &'a str) -> Self {
        Self { rest }
    }
    fn empty(&mut self) -> bool {
        self.rest = self.rest.trim_start();
        self.rest.is_empty()
    }
    fn starts(&mut self, token: &str) -> bool {
        self.empty();
        self.rest.starts_with(token)
    }
    fn consume(&mut self, token: &str) -> bool {
        if self.starts(token) {
            self.rest = &self.rest[token.len()..];
            true
        } else {
            false
        }
    }
    fn word(&mut self) -> Result<&'a str, SvgMinifyError> {
        self.empty();
        let end = self
            .rest
            .find(|c: char| c.is_whitespace() || "()\"'".contains(c))
            .unwrap_or(self.rest.len());
        if end == 0 {
            return Err(SvgMinifyError("missing XML declaration operand".into()));
        }
        let word = &self.rest[..end];
        self.rest = &self.rest[end..];
        Ok(word)
    }
    fn is_quoted(&mut self) -> bool {
        self.starts("'") || self.starts("\"")
    }
    fn quoted(&mut self) -> Result<&'a str, SvgMinifyError> {
        self.empty();
        let Some(quote @ ('\'' | '"')) = self.rest.chars().next() else {
            return Err(SvgMinifyError(
                "missing quoted XML declaration value".into(),
            ));
        };
        let end = self.rest[1..]
            .find(quote)
            .map(|i| i + 1)
            .ok_or_else(|| SvgMinifyError("unclosed XML declaration value".into()))?;
        let value = &self.rest[1..end];
        self.rest = &self.rest[end + 1..];
        Ok(value)
    }
    fn group(&mut self) -> Result<(), SvgMinifyError> {
        if !self.consume("(") {
            return Err(SvgMinifyError("missing XML declaration group".into()));
        }
        let end = self
            .rest
            .find(')')
            .ok_or_else(|| SvgMinifyError("unclosed XML declaration group".into()))?;
        self.rest = &self.rest[end + 1..];
        Ok(())
    }
    fn finish(&mut self) -> Result<(), SvgMinifyError> {
        if self.empty() {
            Ok(())
        } else {
            Err(SvgMinifyError("invalid XML declaration tail".into()))
        }
    }
}
