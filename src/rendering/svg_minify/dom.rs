//! Configured DOM passes for the existing SVG optimizer.
//!
//! Pass order and identifier allocation follow svg_polish/Scour; see the parent
//! module's Apache-2.0 attribution. This module uses that optimizer's XML tree,
//! coordinate lexer, inheritance table and reference traversal, not another
//! parser or optimizer. All sizes here are SVG user units, never astronomy.

use super::{
    Attributes, Element, INHERITABLE, Node, SvgMinifyError, SvgOptimizeOptions, number_end,
};
use bigdecimal::{BigDecimal, num_traits::FromPrimitive};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const SVG: &str = "http://www.w3.org/2000/svg";
const XLINK: &str = "http://www.w3.org/1999/xlink";
/// URI admission follows the dependency's unwanted_ns declaration, independent
/// of the prefixes selected by an editor or by a nested namespace binding.
const EDITOR_NAMESPACES: &[&str] = &[
    "http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd",
    "http://www.inkscape.org/namespaces/inkscape",
    "http://ns.adobe.com/AdobeIllustrator/10.0/",
    "http://ns.adobe.com/Graphs/1.0/",
    "http://ns.adobe.com/AdobeSVGViewerExtensions/3.0/",
    "http://ns.adobe.com/Variables/1.0/",
    "http://ns.adobe.com/SaveForWeb/1.0/",
    "http://ns.adobe.com/Extensibility/1.0/",
    "http://ns.adobe.com/Flows/1.0/",
    "http://ns.adobe.com/ImageReplacement/1.0/",
    "http://ns.adobe.com/GenericCustomNamespace/1.0/",
    "http://ns.adobe.com/XPath/1.0/",
    "http://www.bohemiancoding.com/sketch/ns",
];
type Namespaces = BTreeMap<String, String>;
pub(super) type NodePath = Vec<usize>;
pub(super) type ReferenceNodes = BTreeMap<String, BTreeSet<NodePath>>;

/// Extend an inherited namespace scope before changing any declarations.
/// Elements without declarations, nearly all of them, borrow the parent scope.
fn namespace_scope<'a>(e: &Element, inherited: &'a Namespaces) -> Cow<'a, Namespaces> {
    if !e.attrs.keys().any(|key| key.starts_with("xmlns")) {
        return Cow::Borrowed(inherited);
    }
    let mut scope = inherited.clone();
    for (key, value) in e.attrs.iter() {
        if key == "xmlns" {
            scope.insert(String::new(), value.clone());
        } else if let Some(prefix) = key.strip_prefix("xmlns:") {
            scope.insert(prefix.into(), value.clone());
        }
    }
    Cow::Owned(scope)
}

/// Resolve a qualified name; default namespaces apply to elements, not attrs.
fn namespace<'a>(name: &str, scope: &'a Namespaces, attribute: bool) -> &'a str {
    if let Some((prefix, _)) = name.split_once(':') {
        scope.get(prefix).map(String::as_str).unwrap_or("")
    } else if !attribute {
        scope.get("").map(String::as_str).unwrap_or("")
    } else {
        ""
    }
}

/// Strip editor elements/attributes by URI, then only root declarations whose
/// values identify those editors. Nested scope changes remain visible while
/// walking. Keeping editor data bypasses this entire pass.
pub(super) fn editor_data(root: &mut Element) {
    fn remove(e: &mut Element, inherited: &Namespaces) {
        let scope = namespace_scope(e, inherited);
        e.attrs
            .retain(|key, _| !EDITOR_NAMESPACES.contains(&namespace(key, &scope, true)));
        e.children.retain_mut(|node| {
            if let Node::Element(child) = node {
                let child_scope = namespace_scope(child, &scope);
                if EDITOR_NAMESPACES.contains(&namespace(&child.name, &child_scope, false)) {
                    return false;
                }
                remove(child, &scope);
            }
            true
        });
    }
    /// Every removal needs an editor URI: as a declaration for scoped names, or
    /// as a root attribute value.
    fn mentions_editor(e: &Element) -> bool {
        e.attrs.iter().any(|(_, value)| {
            value.starts_with("http://") && EDITOR_NAMESPACES.contains(&value.as_str())
        }) || e.elements().any(mentions_editor)
    }
    if !mentions_editor(root) {
        return;
    }
    remove(root, &Namespaces::new());
    root.attrs
        .retain(|_, value| !EDITOR_NAMESPACES.contains(&value.as_str()));
}

/// Elements permitted as the rightmost member of a newly created group. Left
/// extension follows the original value comparison, including intervening text.
const GROUPABLE: &[&str] = &[
    "animate",
    "animateColor",
    "animateMotion",
    "animateTransform",
    "set",
    "desc",
    "metadata",
    "title",
    "circle",
    "ellipse",
    "line",
    "path",
    "polygon",
    "polyline",
    "rect",
    "defs",
    "g",
    "svg",
    "symbol",
    "use",
    "linearGradient",
    "radialGradient",
    "a",
    "altGlyphDef",
    "clipPath",
    "color-profile",
    "cursor",
    "filter",
    "font",
    "font-face",
    "foreignObject",
    "image",
    "marker",
    "mask",
    "pattern",
    "script",
    "style",
    "switch",
    "text",
    "view",
    "animation",
    "audio",
    "discard",
    "handler",
    "listener",
    "prefetch",
    "solidColor",
    "textArea",
    "video",
];

/// Create wrappers for runs of three or more siblings, in inheritance-table
/// order and right-to-left. Attribute hoisting remains the existing next pass.
/// A whole-child run in an SVG g is left in place to avoid redundant wrappers.
pub(super) fn create_groups(root: &mut Element) {
    fn create(e: &mut Element, inherited: &Namespaces) {
        let scope = namespace_scope(e, inherited);
        for property in INHERITABLE {
            let mut current = e.children.len().checked_sub(1);
            while let Some(index) = current {
                let value = match &e.children[index] {
                    Node::Element(child)
                        if !child.get(property).is_empty()
                            && GROUPABLE.contains(&child.name.as_str()) =>
                    {
                        child.get(property).to_owned()
                    }
                    _ => {
                        current = index.checked_sub(1);
                        continue;
                    }
                };
                let (mut start, mut end, mut count) = (index, index, 1);
                while start > 0 {
                    if let Node::Element(child) = &e.children[start - 1] {
                        if child.get(property) != value {
                            break;
                        }
                        count += 1;
                    }
                    start -= 1;
                }
                if count < 3 {
                    current = index.checked_sub(1);
                    continue;
                }
                while end + 1 < e.children.len() && !matches!(e.children[end + 1], Node::Element(_))
                {
                    end += 1;
                }
                if end - start + 1 == e.children.len()
                    && e.name == "g"
                    && namespace(&e.name, &scope, false) == SVG
                {
                    current = None;
                    continue;
                }
                let children = e.children.drain(start..=end).collect();
                e.children.insert(
                    start,
                    Node::Element(Element {
                        name: "g".into(),
                        namespace: SVG.into(),
                        attrs: Attributes::default(),
                        children,
                    }),
                );
                current = start.checked_sub(1);
            }
        }
        for child in e.elements_mut() {
            create(child, &scope);
        }
    }
    create(root, &Namespaces::new());
}

/// Reference conventions are explicit: the compact compatibility profile keeps
/// its established broad scan, while the checked profile follows the dependency
/// xlink/presentation-property rules. Both use this one ordered tree traversal.
#[derive(Clone, Copy)]
pub(super) enum ReferenceMode {
    Legacy,
    Source,
}
const REFERENCING_PROPERTIES: &[&str] = &[
    "fill",
    "stroke",
    "filter",
    "clip-path",
    "mask",
    "marker-start",
    "marker-end",
    "marker-mid",
];

/// Visit each fragment with its referring node path. A consumer can collect a
/// membership set or count distinct nodes without duplicating a DOM traversal.
pub(super) fn visit_references(
    root: &Element,
    mode: ReferenceMode,
    mut found: impl FnMut(&str, &[usize]),
) {
    fn visit(
        e: &Element,
        scope: &Namespaces,
        path: &mut NodePath,
        mode: ReferenceMode,
        found: &mut impl FnMut(&str, &[usize]),
    ) {
        let scope = namespace_scope(e, scope);
        let mut emit = |id: &str| found(id, path);
        match mode {
            ReferenceMode::Legacy => {
                for (key, value) in e.attrs.iter() {
                    if key.ends_with("href")
                        && let Some(id) = value.strip_prefix('#')
                    {
                        emit(id);
                    }
                    super::collect_url_references(value, &mut emit);
                    if key == "aria-labelledby" {
                        for id in value.split_whitespace() {
                            emit(id);
                        }
                    }
                }
                if e.local() == "style" {
                    for node in &e.children {
                        if let Node::Text(text) | Node::CData(text) = node {
                            super::collect_url_references(text, &mut emit);
                        }
                    }
                }
            }
            ReferenceMode::Source => {
                if e.name == "style" && namespace(&e.name, &scope, false) == SVG {
                    let text = child_values(e);
                    for chunk in text.split('}') {
                        let mut bits = chunk.split('{');
                        let (_, Some(declarations), None) = (bits.next(), bits.next(), bits.next())
                        else {
                            continue;
                        };
                        source_declarations(declarations.trim(), true, &mut emit);
                    }
                    return;
                }
                for (key, value) in e.attrs.iter() {
                    if key.rsplit(':').next() == Some("href")
                        && namespace(key, &scope, true) == XLINK
                        && let Some(id) = value.strip_prefix('#').filter(|id| !id.is_empty())
                    {
                        emit(id);
                    }
                }
                source_declarations(e.get("style"), false, &mut emit);
                for property in REFERENCING_PROPERTIES {
                    source_property(property, e.get(property).trim(), &mut emit);
                }
            }
        }
        for (index, node) in e.children.iter().enumerate() {
            if let Node::Element(child) = node {
                path.push(index);
                visit(child, &scope, path, mode, found);
                path.pop();
            }
        }
    }
    visit(root, &Namespaces::new(), &mut Vec::new(), mode, &mut found);
}

/// Read the original flat CSS declaration convention; extra colons are not a
/// property/value pair. Later duplicate properties win, as in the source dict.
fn source_declarations(text: &str, last_wins: bool, found: &mut impl FnMut(&str)) {
    let mut properties = BTreeMap::new();
    for declaration in text.split(';') {
        let mut pair = declaration.split(':');
        if let (Some(name), Some(value), None) = (pair.next(), pair.next(), pair.next()) {
            if last_wins {
                properties.insert(name.trim(), value.trim());
            } else {
                source_property(name.trim(), value.trim(), found);
            }
        }
    }
    for (name, value) in properties {
        source_property(name, value, found);
    }
}

/// Match the anchored url reference form for the eight presentation properties.
fn source_property(name: &str, value: &str, found: &mut impl FnMut(&str)) {
    if !REFERENCING_PROPERTIES.contains(&name) {
        return;
    }
    let Some(mut rest) = value.strip_prefix("url(") else {
        return;
    };
    if rest.starts_with(['\'', '"']) {
        rest = &rest[1..];
    }
    let Some(rest) = rest.strip_prefix('#') else {
        return;
    };
    let end = rest.find(['\'', '"', ')']).unwrap_or(rest.len());
    if end == 0 {
        return;
    }
    let mut tail = &rest[end..];
    if tail.starts_with(['\'', '"']) {
        tail = &tail[1..];
    }
    if tail.starts_with(')') {
        found(&rest[..end]);
    }
}

/// Node values used by the source's style concatenation; elements contribute
/// no nodeValue, whereas text, CDATA and comments retain their payloads.
fn child_values(e: &Element) -> String {
    e.children
        .iter()
        .filter_map(|node| match node {
            Node::Text(text) | Node::CData(text) | Node::Comment(text) => Some(text.as_str()),
            Node::Element(_) => None,
        })
        .collect()
}

/// Capture IDs in first-insertion order, with the last duplicate definition
/// winning. Paths remain stable while identifier attributes are rewritten.
pub(super) fn identified(root: &Element) -> Vec<(String, NodePath)> {
    fn visit(e: &Element, path: &mut NodePath, out: &mut Vec<(String, NodePath)>) {
        let id = e.get("id");
        if !id.is_empty() {
            if let Some((_, old)) = out.iter_mut().find(|(key, _)| key == id) {
                *old = path.clone();
            } else {
                out.push((id.into(), path.clone()));
            }
        }
        for (index, node) in e.children.iter().enumerate() {
            if let Node::Element(child) = node {
                path.push(index);
                visit(child, path, out);
                path.pop();
            }
        }
    }
    let mut out = Vec::new();
    visit(root, &mut Vec::new(), &mut out);
    out
}

/// The shared reference visitor records a set per ID, not one count per URL.
pub(super) fn referenced(root: &Element) -> ReferenceNodes {
    let mut out = ReferenceNodes::new();
    visit_references(root, ReferenceMode::Source, |id, path| {
        out.entry(id.into()).or_default().insert(path.to_vec());
    });
    out
}

/// Borrow a captured element that is still attached at this path.
/// Attribute-only passes keep paths stable. A caller that changes children must
/// remap retained paths or exclude detached descendants before reusing them.
pub(super) fn at_path<'a>(root: &'a mut Element, path: &[usize]) -> &'a mut Element {
    let mut current = root;
    for index in path {
        let Node::Element(child) = &mut current.children[*index] else {
            unreachable!("captured element path");
        };
        current = child;
    }
    current
}

/// Immutable counterpart for the same captured element paths.
pub(super) fn read_path<'a>(root: &'a Element, path: &[usize]) -> &'a Element {
    let mut current = root;
    for index in path {
        let Node::Element(child) = &current.children[*index] else {
            unreachable!("captured element path");
        };
        current = child;
    }
    current
}

/// Capture matching descendants in document order, as getElementsByTagName
/// does. Qualified names remain distinct from their unqualified aliases.
pub(super) fn named_descendants(root: &Element, name: &str) -> Vec<NodePath> {
    fn visit(e: &Element, name: &str, path: &mut NodePath, out: &mut Vec<NodePath>) {
        for (index, node) in e.children.iter().enumerate() {
            if let Node::Element(child) = node {
                path.push(index);
                if child.name == name {
                    out.push(path.clone());
                }
                visit(child, name, path, out);
                path.pop();
            }
        }
    }
    let mut out = Vec::new();
    visit(root, name, &mut Vec::new(), &mut out);
    out
}

/// Resolve a captured node's scope before changing its attributes.
fn scope_at(root: &Element, path: &[usize]) -> Namespaces {
    let mut scope = namespace_scope(root, &Namespaces::new()).into_owned();
    let mut current = root;
    for index in path {
        let Node::Element(child) = &current.children[*index] else {
            unreachable!("captured element path");
        };
        if let Cow::Owned(extended) = namespace_scope(child, &scope) {
            scope = extended;
        }
        current = child;
    }
    scope
}

/// Read the namespace-bound href rather than guessing from an attribute prefix.
pub(super) fn xlink_href(root: &Element, path: &[usize]) -> String {
    let scope = scope_at(root, path);
    read_path(root, path)
        .attrs
        .iter()
        .find(|(key, _)| {
            key.rsplit(':').next() == Some("href") && namespace(key, &scope, true) == XLINK
        })
        .map(|(_, value)| value.clone())
        .unwrap_or_default()
}

/// Test the captured element's original namespace, before root declaration repair.
pub(super) fn is_svg(root: &Element, path: &[usize]) -> bool {
    read_path(root, path).namespace == SVG
}

/// Set/remove the bound href using the source DOM's canonical xlink spelling.
pub(super) fn set_xlink_href(root: &mut Element, path: &[usize], value: &str) {
    let scope = scope_at(root, path);
    let e = at_path(root, path);
    e.attrs.retain(|key, _| {
        !(key.rsplit(':').next() == Some("href") && namespace(key, &scope, true) == XLINK)
    });
    if !value.is_empty() {
        e.attrs.insert("xlink:href".into(), value.into());
    }
}

/// Gradient deduplication has a narrower rewrite contract than ID renaming:
/// fill/stroke and inline style values plus the matching xlink href. It does
/// not rewrite style-element text or other presentation attributes. The native
/// gradient policy supplies its dependency-compatible combined URL pattern.
pub(super) fn rewrite_gradient_reference(
    root: &mut Element,
    path: &[usize],
    from: &str,
    to: &str,
    urls: &regex::Regex,
) {
    if xlink_href(root, path) == format!("#{from}") {
        set_xlink_href(root, path, &format!("#{to}"));
    }
    let e = at_path(root, path);
    let replacement = format!("url(#{to})");
    for property in ["fill", "stroke"] {
        let value = e.get(property);
        if urls.is_match(value) {
            let value = urls
                .replace_all(value, |_: &regex::Captures<'_>| replacement.clone())
                .into_owned();
            e.attrs.insert(property.into(), value);
        }
    }
    let mut styles = super::styles(e);
    for value in styles.values_mut() {
        *value = urls
            .replace_all(value, |_: &regex::Captures<'_>| replacement.clone())
            .into_owned();
    }
    super::put_styles(e, styles);
}

/// Remove a batch of original descendant paths from right to left and deepest
/// first. All path captures are consumed before a later optimizer pass resumes.
pub(super) fn remove_paths(root: &mut Element, paths: &BTreeSet<NodePath>) {
    for path in paths.iter().rev() {
        let (index, parent) = path
            .split_last()
            .expect("captured descendant, not document root");
        at_path(root, parent).children.remove(*index);
    }
}

/// Optional comma-separated protection controls retain whitespace and empty
/// prefix entries, just as str.split does; no normalization changes their scope.
fn protected(id: &str, options: &SvgOptimizeOptions) -> bool {
    (options.flag("protect_ids_noninkscape") && !id.chars().last().is_some_and(is_digit))
        || options
            .optional_text("protect_ids_list")
            .is_some_and(|text| !text.is_empty() && text.split(',').any(|part| part == id))
        || options
            .optional_text("protect_ids_prefix")
            .is_some_and(|text| {
                !text.is_empty() && text.split(',').any(|part| id.starts_with(part))
            })
}

/// Python isdigit includes decimal digits and the Unicode Digit supplement;
/// fractions and numeral letters are not digits. The decimal category is
/// supplied by the existing regex Unicode tables, not char::is_numeric.
fn is_digit(value: char) -> bool {
    static DIGITS: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    DIGITS
        .get_or_init(|| {
            regex::Regex::new(concat!(
                r"^[\p{Nd}\u{00B2}-\u{00B3}\u{00B9}\u{1369}-\u{1371}\u{19DA}",
                r"\u{2070}\u{2074}-\u{2079}\u{2080}-\u{2089}\u{2460}-\u{2468}",
                r"\u{2474}-\u{247C}\u{2488}-\u{2490}\u{24EA}\u{24F5}-\u{24FD}\u{24FF}",
                r"\u{2776}-\u{277E}\u{2780}-\u{2788}\u{278A}-\u{2792}\u{10A40}-\u{10A43}",
                r"\u{10E60}-\u{10E68}\u{11052}-\u{1105A}\u{1F100}-\u{1F10A}]$"
            ))
            .expect("literal Unicode digit class")
        })
        .is_match(value.encode_utf8(&mut [0; 4]))
}

/// Strip only unreferenced, unprotected definitions; font anchors always keep
/// their IDs. Duplicate IDs use the same captured last-definition behavior.
pub(super) fn strip_ids(root: &mut Element, options: &SvgOptimizeOptions) {
    let refs = referenced(root);
    for (id, path) in identified(root) {
        if !refs.contains_key(&id) && !protected(&id, options) {
            let element = at_path(root, &path);
            if element.name != "font" {
                element.attrs.remove("id");
            }
        }
    }
}

/// Spreadsheet-style a..z, aa..zz allocation with a caller-selected prefix.
fn short_id(mut number: usize, prefix: &str) -> String {
    let mut letters = Vec::new();
    while number > 0 {
        number -= 1;
        letters.push((b'a' + (number % 26) as u8) as char);
        number /= 26;
    }
    let mut output = prefix.to_owned();
    output.extend(letters.into_iter().rev());
    output
}

/// Replace only complete dependency URL forms, preserving all unrelated text
/// and supporting literal IDs with regex punctuation without compiling them.
fn replace_urls(text: &str, from: &str, to: &str) -> String {
    let mut output = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("url(") {
        output.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        let body = after.strip_prefix(['\'', '"']).unwrap_or(after);
        let matched = body
            .strip_prefix('#')
            .and_then(|body| body.strip_prefix(from))
            .map(|tail| tail.strip_prefix(['\'', '"']).unwrap_or(tail))
            .is_some_and(|tail| tail.starts_with(')'));
        if matched {
            let quote = usize::from(after.starts_with(['\'', '"']));
            let tail = &after[quote + 1 + from.len()..];
            let closing_quote = usize::from(tail.starts_with(['\'', '"']));
            output.push_str("url(#");
            output.push_str(to);
            output.push(')');
            rest = &tail[closing_quote + 1..];
        } else {
            output.push_str("url(");
            rest = after;
        }
    }
    output.push_str(rest);
    output
}

/// Rewrite one original referring node once. Style node replacement intentionally
/// coalesces all node values; xlink and presentation/style URLs retain source order.
/// Return whether descendants were detached so captured paths cannot later be
/// mistaken for live nodes. The referring node itself remains attached.
fn rename_references(root: &mut Element, path: &[usize], from: &str, to: &str) -> bool {
    let scope = scope_at(root, path);
    let e = at_path(root, path);
    let detached =
        e.name == "style" && namespace(&e.name, &scope, false) == SVG && !e.children.is_empty();
    if detached {
        e.children = vec![Node::Text(replace_urls(&child_values(e), from, to))];
    }
    let hrefs: Vec<_> = e
        .attrs
        .iter()
        .filter(|(key, value)| {
            key.rsplit(':').next() == Some("href")
                && namespace(key, &scope, true) == XLINK
                && *value == &format!("#{from}")
        })
        .map(|(key, _)| key.to_owned())
        .collect();
    for key in hrefs {
        e.attrs.remove(&key);
        e.attrs.insert("xlink:href".into(), format!("#{to}"));
    }
    if !e.get("style").is_empty() {
        e.attrs
            .insert("style".into(), replace_urls(e.get("style"), from, to));
    }
    for property in REFERENCING_PROPERTIES {
        if !e.get(property).is_empty() {
            e.attrs
                .insert((*property).into(), replace_urls(e.get(property), from, to));
        }
    }
    detached
}

/// Allocate by descending distinct-node reference counts, then descending ID
/// spelling; unreferenced definitions retain insertion order. Protected names
/// reserve allocations, while the original algorithm still schedules their
/// definitions by length. Original captured nodes avoid rename-collision aliasing.
/// Replacing style children can detach a captured definition. Such nodes keep
/// their allocation and live reference rewrites, but cannot be addressed through
/// their old document path. Detached mutations do not affect serialized output.
pub(super) fn shorten_ids(root: &mut Element, options: &SvgOptimizeOptions) {
    let ids = identified(root);
    let refs = referenced(root);
    let mut ranked: Vec<_> = refs
        .iter()
        .filter(|(id, _)| ids.iter().any(|(key, _)| key == *id))
        .map(|(id, nodes)| (nodes.len(), id.clone()))
        .collect();
    ranked.sort_by(|a, b| b.cmp(a));
    let mut ordered: Vec<_> = ranked.into_iter().map(|(_, id)| id).collect();
    for (id, _) in &ids {
        if !ordered.contains(id) {
            ordered.push(id.clone());
        }
    }
    let protected: BTreeSet<_> = ids
        .iter()
        .filter(|(id, _)| protected(id, options))
        .map(|(id, _)| id.as_str())
        .collect();
    let mut consumed = BTreeSet::new();
    let mut pending = Vec::new();
    for (index, id) in ordered.into_iter().enumerate() {
        // The allocation schedule is precisely the unprefixed spreadsheet
        // sequence's length; no bounded 26**length multiplication is needed.
        let length = short_id(index + 1, "").len();
        if id.chars().count() == length {
            consumed.insert(id);
        } else {
            pending.push(id);
        }
    }
    let mut next = 1;
    let mut detached: Vec<NodePath> = Vec::new();
    for from in pending {
        let mut to = short_id(next, options.text("shorten_ids_prefix"));
        while protected.contains(to.as_str()) || consumed.contains(&to) {
            next += 1;
            to = short_id(next, options.text("shorten_ids_prefix"));
        }
        let path = &ids
            .iter()
            .find(|(id, _)| id == &from)
            .expect("pending renames contain only collected IDs")
            .1;
        if !detached
            .iter()
            .any(|parent| path.len() > parent.len() && path.starts_with(parent))
        {
            at_path(root, path).attrs.insert("id".into(), to.clone());
        }
        if let Some(nodes) = refs.get(&from) {
            for node in nodes {
                if !detached
                    .iter()
                    .any(|parent| node.len() > parent.len() && node.starts_with(parent))
                    && rename_references(root, node, &from, &to)
                {
                    detached.push(node.clone());
                }
            }
        }
        next += 1;
    }
}

/// Parsed length needed by sizing: the dependency exposes a float or an exact
/// integer converted from that float, independently of the decimal path engine.
pub(super) struct SizeLength {
    pub(super) value: f64,
    pub(super) text: String,
    pub(super) units: LengthUnit,
}

/// Unit families consumed by viewport and gradient/default passes. Invalid
/// tokens are distinct from valid non-pixel lengths, as in SVGLength.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LengthUnit {
    Unitless,
    Pixels,
    Percent,
    Other,
    Invalid,
}

/// Reuse the existing coordinate lexer and f64/int primitives for sizing. Invalid
/// tokens retain the original zero/invalid-unit convention; nonfinite overflow
/// cannot be silently converted to an integer or a guessed viewport.
pub(super) fn size_length(text: &str) -> Result<SizeLength, SvgMinifyError> {
    let parse = |token: &str| {
        token
            .parse::<f64>()
            .map_err(|_| SvgMinifyError(format!("invalid SVG sizing number {token:?}")))
    };
    let (mut value, mut units) = if let Ok(value) = text.trim().parse::<f64>() {
        (value, LengthUnit::Unitless)
    } else if let Some(end) = number_end(text.as_bytes(), 0) {
        let token = &text[..end];
        let value = if let Some((mantissa, exponent)) = token.split_once(['e', 'E']) {
            parse(mantissa)? * 10f64.powf(parse(exponent)?)
        } else {
            parse(token)?
        };
        let unit = &text[end..];
        // The dependency searches its anchored unit suffix after the number;
        // intervening characters do not become a separate parser rejection.
        let units = if unit.ends_with("px") {
            LengthUnit::Pixels
        } else if unit.ends_with('%') {
            LengthUnit::Percent
        } else if ["em", "ex", "pt", "pc", "cm", "mm", "in"]
            .iter()
            .any(|suffix| unit.ends_with(suffix))
        {
            LengthUnit::Other
        } else {
            LengthUnit::Invalid
        };
        (value, units)
    } else {
        (0.0, LengthUnit::Invalid)
    };
    if value.is_nan() {
        value = 0.0;
        units = LengthUnit::Invalid;
    }
    if value.is_infinite() {
        return Err(SvgMinifyError(
            "cannot convert float infinity to integer".into(),
        ));
    }
    Ok(SizeLength {
        value,
        text: float_spelling(value)?,
        units,
    })
}

/// Source SVGLength/stop interpolation uses an exact integer converted from an
/// integral binary64, otherwise its shortest float spelling. No rounding policy
/// for coordinates is introduced here; the existing decimal pass runs later.
pub(super) fn float_spelling(value: f64) -> Result<String, SvgMinifyError> {
    if !value.is_finite() {
        return Err(SvgMinifyError(
            "cannot convert nonfinite SVG length to integer".into(),
        ));
    }
    let spelling = if value.fract() == 0.0 {
        BigDecimal::from_f64(value)
            .ok_or_else(|| SvgMinifyError("invalid SVG sizing value".into()))?
            .with_scale(0)
            .to_plain_string()
    } else {
        crate::foundation::numbers::python_float_repr(value)
    };
    Ok(spelling)
}

/// Replace explicit dimensions only when the optional renderer-workaround and
/// existing viewport allow it. Runs after lengths/defaults/transforms, matching
/// the original dependency stage, with checked float-to-integer conversion.
pub(super) fn viewboxing(
    root: &mut Element,
    options: &SvgOptimizeOptions,
) -> Result<(), SvgMinifyError> {
    let width = size_length(root.get("width"))?;
    let height = size_length(root.get("height"))?;
    if options.flag("renderer_workaround")
        && (![LengthUnit::Unitless, LengthUnit::Pixels].contains(&width.units)
            || ![LengthUnit::Unitless, LengthUnit::Pixels].contains(&height.units))
    {
        return Ok(());
    }
    static SEPARATOR: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let normalized: Vec<_> = SEPARATOR
        .get_or_init(|| regex::Regex::new(r"\s*[\s,]\s*").expect("literal viewport separator"))
        .split(root.get("viewBox"))
        .collect();
    if normalized.len() == 4
        && let (Ok(x), Ok(y), Ok(w), Ok(h)) = (
            normalized[0].parse::<f64>(),
            normalized[1].parse::<f64>(),
            normalized[2].parse::<f64>(),
            normalized[3].parse::<f64>(),
        )
        && (x != 0.0 || y != 0.0 || w != width.value || h != height.value)
    {
        return Ok(());
    }
    root.attrs.insert(
        "viewBox".into(),
        format!("0 0 {} {}", width.text, height.text),
    );
    root.attrs.remove("width");
    root.attrs.remove("height");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{SvgOptionValue, optimize_svg, optimize_svg_with_options};
    use super::*;

    #[test]
    fn configured_dom_passes_keep_references_and_sizing() {
        let mut options = SvgOptimizeOptions::default();
        for name in ["group_create", "enable_viewboxing", "strip_ids"] {
            options.set(name, SvgOptionValue::Boolean(true)).unwrap();
        }
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' xmlns:e='http://www.inkscape.org/namespaces/inkscape' width='120px' height='80px' e:version='1'><e:namedview/><circle id='unused' r='1' fill='blue'/><circle r='2' fill='blue'/><circle r='3' fill='blue'/></svg>";
        let compact = optimize_svg(svg).unwrap();
        assert!(
            compact.contains("e:version"),
            "legacy compact profile stays unchanged"
        );
        let output = optimize_svg_with_options(svg, &options).unwrap();
        assert!(output.contains("viewBox=\"0 0 120 80\""));
        assert!(output.contains("<g fill=\"blue\">"));
        assert!(!output.contains("e:"));
        assert!(!output.contains("id="));
        options
            .set("keep_editor_data", SvgOptionValue::Boolean(true))
            .unwrap();
        assert!(
            optimize_svg_with_options(svg, &options)
                .unwrap()
                .contains("e:version")
        );

        // A nested rebind is resolved by URI, rather than the spelling e:.
        let (mut root, _) = super::super::parse_xml_document("<svg xmlns='http://www.w3.org/2000/svg' xmlns:e='http://www.inkscape.org/namespaces/inkscape'><g xmlns:e='urn:caller'><e:mark/></g><e:mark/></svg>", false, false).unwrap();
        editor_data(&mut root);
        assert_eq!(root.elements().count(), 1);
        assert_eq!(
            root.elements()
                .next()
                .unwrap()
                .elements()
                .next()
                .unwrap()
                .name,
            "e:mark"
        );

        let mut options = SvgOptimizeOptions::default();
        for name in ["strip_ids", "protect_ids_noninkscape"] {
            options.set(name, SvgOptionValue::Boolean(true)).unwrap();
        }
        options
            .set("protect_ids_list", SvgOptionValue::Text("locked7".into()))
            .unwrap();
        options
            .set("protect_ids_prefix", SvgOptionValue::Text("keep".into()))
            .unwrap();
        let output = optimize_svg_with_options("<svg xmlns='http://www.w3.org/2000/svg'><circle id='name7' r='1'/><circle id='locked7' r='2'/><circle id='keep7' r='3'/><circle id='name²' r='4'/><circle id='name¼' r='5'/></svg>", &options).unwrap();
        for kept in ["locked7", "keep7", "name¼"] {
            assert!(output.contains(&format!("id=\"{kept}\"")));
        }
        for removed in ["name7", "name²"] {
            assert!(!output.contains(&format!("id=\"{removed}\"")));
        }

        let mut options = SvgOptimizeOptions::default();
        options
            .set("shorten_ids", SvgOptionValue::Boolean(true))
            .unwrap();
        options
            .set("style_to_xml", SvgOptionValue::Boolean(false))
            .unwrap();
        let output = optimize_svg_with_options("<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink'><circle id='longA' r='1'/><circle id='longB' r='2'/><use xlink:href='#longA' fill='url(#longA)'/><use xlink:href='#longB'/><style>.a{fill:url('#longB')}</style></svg>", &options).unwrap();
        assert!(
            output.contains("id=\"a\" r=\"2\""),
            "distinct nodes, not URLs, set shortening priority"
        );
        assert!(output.contains("xlink:href=\"#a\""));
        assert!(output.contains(".a{fill:url(#a)}"));
        assert!(output.contains("url(#b)"));
        assert_eq!(
            replace_urls("url('#a.b') url(#aXb) url(#a.b2)", "a.b", "c"),
            "url(#c) url(#aXb) url(#a.b2)"
        );

        let mut options = SvgOptimizeOptions::default();
        options
            .set("enable_viewboxing", SvgOptionValue::Boolean(true))
            .unwrap();
        for preserved in [
            "<svg width='12cm' height='8cm'/>",
            "<svg width='12' height='8' viewBox='1 0 12 8'/>",
            "<svg width='12' height='8' viewBox='0 0 24 16'/>",
        ] {
            assert!(
                optimize_svg_with_options(preserved, &options)
                    .unwrap()
                    .contains("width=")
            );
        }
        options
            .set("renderer_workaround", SvgOptionValue::Boolean(false))
            .unwrap();
        assert!(
            optimize_svg_with_options("<svg width='12cm' height='8cm'/>", &options)
                .unwrap()
                .contains("viewBox=\"0 0 12 8\"")
        );
        assert!(optimize_svg_with_options("<svg width='inf' height='8'/>", &options).is_err());
    }
}
