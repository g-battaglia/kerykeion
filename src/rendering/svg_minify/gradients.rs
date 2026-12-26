//! Gradient stages over the existing optimizer DOM/reference/length owners.
//!
//! Adapted from svg_polish/Scour's Apache-2.0 gradient passes; the parent module
//! retains the copyright and licence notice. Stop offsets use the dependency's
//! SVGLength binary64/int boundary, then the existing decimal coordinate pass.
//! This is rendering policy, not an astronomical calculation or a new parser.

use super::{Element, Node, SvgMinifyError, dom};
use dom::{LengthUnit, NodePath, named_descendants};
use std::collections::{BTreeMap, BTreeSet};

const TYPES: &[&str] = &["linearGradient", "radialGradient"];
const STOP_ATTRIBUTES: &[&str] = &["offset", "stop-color", "stop-opacity", "style"];
const GEOMETRY_ATTRIBUTES: &[&str] = &[
    "gradientUnits",
    "spreadMethod",
    "gradientTransform",
    "x1",
    "y1",
    "x2",
    "y2",
    "cx",
    "cy",
    "fx",
    "fy",
    "r",
];

/// Canonicalize stop offsets and remove a repeated color/opacity/style at the
/// same numeric offset. The last encountered tuple for an offset is the source
/// dictionary's state; it is not a neighboring-node-only comparison.
fn duplicate_stops(root: &mut Element) -> Result<(), SvgMinifyError> {
    let mut remove = BTreeSet::new();
    for kind in TYPES {
        for gradient in named_descendants(root, kind) {
            let stops = named_descendants(dom::read_path(root, &gradient), "stop");
            let mut previous: BTreeMap<u64, [String; 3]> = BTreeMap::new();
            for stop in stops {
                let mut path = gradient.clone();
                path.extend(stop);
                let stop = dom::at_path(root, &path);
                let length = dom::size_length(stop.get("offset"))?;
                let offset = match length.units {
                    LengthUnit::Percent => length.value / 100.0,
                    LengthUnit::Unitless => length.value,
                    _ => 0.0,
                };
                stop.attrs
                    .insert("offset".into(), dom::float_spelling(offset)?);
                let attributes = [
                    stop.get("stop-color").into(),
                    stop.get("stop-opacity").into(),
                    stop.get("style").into(),
                ];
                // Python numeric dictionary keys identify -0 and +0.
                let key = if offset == 0.0 { 0 } else { offset.to_bits() };
                if previous.get(&key) == Some(&attributes) {
                    remove.insert(path);
                }
                previous.insert(key, attributes);
            }
        }
    }
    dom::remove_paths(root, &remove);
    Ok(())
}

/// Move all descendant stop nodes into their new owner in source order. Other
/// child nodes, including comments and metadata, remain with the old gradient.
/// When a captured reference follows a removed stop in a retained subtree,
/// update its sibling indices before the caller resumes using that reference.
/// A supplied path is relative to this element; `None` means the reference
/// lies outside the subtree. Return the moved stops and whether they contain
/// the captured reference, which then no longer has a live document path.
fn take_stops(e: &mut Element, mut reference: Option<&mut [usize]>) -> (Vec<Node>, bool) {
    let mut stops = Vec::new();
    let mut reference_detached = false;
    let mut children = Vec::new();
    let selected = reference.as_ref().and_then(|path| path.first()).copied();
    for (index, node) in std::mem::take(&mut e.children).into_iter().enumerate() {
        match node {
            Node::Element(child) if child.name == "stop" => {
                reference_detached |= selected == Some(index);
                stops.push(Node::Element(child));
            }
            Node::Element(mut child) => {
                let child_reference = if selected == Some(index) {
                    reference.as_deref_mut().map(|path| {
                        path[0] = children.len();
                        &mut path[1..]
                    })
                } else {
                    None
                };
                let (nested_stops, nested_reference_detached) =
                    take_stops(&mut child, child_reference);
                stops.extend(nested_stops);
                reference_detached |= nested_reference_detached;
                children.push(Node::Element(child));
            }
            node => children.push(node),
        }
    }
    e.children = children;
    (stops, reference_detached)
}

/// Fold one gradient whose only referring node is another SVG gradient. Stop
/// and inherited attributes are copied only when the reference has no own
/// value. Update a retained descendant reference during stop extraction. A
/// reference inside a moved stop leaves the document together with the target;
/// discard its detached tree rather than using a stale path or making a cycle.
/// External references remain unchanged. The next collapse pass re-captures
/// document paths after unlinking the target.
fn collapse_one(root: &mut Element) -> bool {
    let identified = dom::identified(root);
    for (id, nodes) in dom::referenced(root) {
        if nodes.len() != 1 {
            continue;
        }
        let Some((_, target_path)) = identified.iter().find(|(key, _)| key == &id) else {
            continue;
        };
        let mut reference_path = nodes
            .into_iter()
            .next()
            .expect("a collapsible gradient has one referring node");
        let target = dom::read_path(root, target_path);
        let reference = dom::read_path(root, &reference_path);
        if !TYPES.contains(&target.name.as_str())
            || !TYPES.contains(&reference.name.as_str())
            || !dom::is_svg(root, target_path)
            || !dom::is_svg(root, &reference_path)
        {
            continue;
        }
        let target_kind = target.name.clone();
        let reference_kind = reference.name.clone();
        let attributes = target.attrs.clone();
        let href = dom::xlink_href(root, target_path);
        let has_stops = !named_descendants(reference, "stop").is_empty();
        if !has_stops {
            let mut relative_reference = reference_path
                .strip_prefix(target_path.as_slice())
                .map(<[usize]>::to_vec);
            let (stops, reference_detached) = take_stops(
                dom::at_path(root, target_path),
                relative_reference.as_deref_mut(),
            );
            if reference_detached {
                dom::remove_paths(root, &BTreeSet::from([target_path.clone()]));
                return true;
            }
            if let Some(relative) = relative_reference {
                reference_path.truncate(target_path.len());
                reference_path.extend(relative);
            }
            dom::at_path(root, &reference_path).children.extend(stops);
        }
        let reference = dom::at_path(root, &reference_path);
        let geometry: &[&str] = match (target_kind.as_str(), reference_kind.as_str()) {
            ("linearGradient", "linearGradient") => &["x1", "y1", "x2", "y2"],
            ("radialGradient", "radialGradient") => &["fx", "fy", "cx", "cy", "r"],
            _ => &[],
        };
        for key in ["gradientUnits", "spreadMethod", "gradientTransform"]
            .iter()
            .chain(geometry)
        {
            if reference.get(key).is_empty()
                && let Some(value) = attributes.get(*key).filter(|v| !v.is_empty())
            {
                reference.attrs.insert((*key).into(), value.clone());
            }
        }
        dom::set_xlink_href(root, &reference_path, &href);
        dom::remove_paths(root, &BTreeSet::from([target_path.clone()]));
        return true;
    }
    false
}

/// A structural bucket retains each ordered component, avoiding string-key
/// collisions while matching the dependency's invalid-in-XML separator scheme.
fn bucket_key(root: &Element, path: &[usize]) -> Vec<String> {
    let gradient = dom::read_path(root, path);
    let mut values: Vec<_> = GEOMETRY_ATTRIBUTES
        .iter()
        .map(|key| gradient.get(key).into())
        .collect();
    values.push(dom::xlink_href(root, path));
    for stop in named_descendants(gradient, "stop") {
        let stop = dom::read_path(gradient, &stop);
        values.extend(STOP_ATTRIBUTES.iter().map(|key| stop.get(key).into()));
    }
    values
}

/// Remove one complete batch of duplicate buckets, preserving the first member
/// unless it lacks an ID and a later member can keep references alive. Rewrites
/// use the existing namespace/reference transport with the source's combined
/// pattern. Unsupported regular-expression grammar remains a checked failure.
fn duplicate_gradients(root: &mut Element) -> Result<bool, SvgMinifyError> {
    let refs = dom::referenced(root);
    let mut remove = BTreeSet::new();
    for kind in TYPES {
        let mut buckets: Vec<(Vec<String>, Vec<NodePath>)> = Vec::new();
        for path in named_descendants(root, kind) {
            let key = bucket_key(root, &path);
            if let Some((_, nodes)) = buckets.iter_mut().find(|(bucket, _)| bucket == &key) {
                nodes.push(path);
            } else {
                buckets.push((key, vec![path]));
            }
        }
        for (_, nodes) in buckets {
            if nodes.len() < 2 {
                continue;
            }
            let mut master_id = dom::read_path(root, &nodes[0]).get("id").to_owned();
            let mut duplicates = nodes[1..].to_vec();
            let mut ids: Vec<_> = duplicates
                .iter()
                .map(|path| dom::read_path(root, path).get("id").to_owned())
                .collect();
            if master_id.is_empty()
                && let Some(index) = ids.iter().position(|id| !id.is_empty())
            {
                master_id = std::mem::take(&mut ids[index]);
                duplicates[index] = nodes[0].clone();
            }
            let mut pattern: Option<regex::Regex> = None;
            for (id, path) in ids.iter().zip(&duplicates) {
                if let Some(nodes) = refs.get(id) {
                    if pattern.is_none() {
                        pattern = Some(
                            regex::Regex::new(&format!(
                                r#"url\(['"]?#(?:{})['"]?\)"#,
                                ids.join("|")
                            ))
                            .map_err(|error| {
                                SvgMinifyError(format!("gradient reference pattern: {error}"))
                            })?,
                        );
                    }
                    for node in nodes {
                        dom::rewrite_gradient_reference(
                            root,
                            node,
                            id,
                            &master_id,
                            pattern
                                .as_ref()
                                .expect("the reference pattern is initialized before rewriting"),
                        );
                    }
                }
                remove.insert(path.clone());
            }
        }
    }
    let changed = !remove.is_empty();
    dom::remove_paths(root, &remove);
    Ok(changed)
}

/// Whether any descendant is a gradient by the qualified name the stages use.
fn contains_gradient(e: &Element) -> bool {
    e.elements()
        .any(|child| TYPES.contains(&child.name.as_str()) || contains_gradient(child))
}

/// Run the three gradient stages after styles/colors/unused definitions and ID
/// stripping, before groups/paths/ID shortening/lengths. Each fixed-point loop
/// removes elements; the existing tree and reference owners supply all state.
pub(super) fn optimize(root: &mut Element) -> Result<(), SvgMinifyError> {
    // Every stage starts from a gradient element; most charts have none.
    if !contains_gradient(root) {
        return Ok(());
    }
    duplicate_stops(root)?;
    while collapse_one(root) {}
    while duplicate_gradients(root)? {}
    Ok(())
}

/// Remove gradient-specific defaults at the existing default-attribute stage.
/// Focus coordinates are tested before centre coordinates, and user-space
/// gradients retain unitless geometry whose default depends on the viewport.
pub(super) fn defaults(e: &mut Element) -> Result<(), SvgMinifyError> {
    if !TYPES.contains(&e.name.as_str()) {
        return Ok(());
    }
    if e.get("gradientUnits") == "objectBoundingBox" {
        e.attrs.remove("gradientUnits");
    }
    let user_space = e.get("gradientUnits") == "userSpaceOnUse";
    if e.name == "linearGradient" {
        for key in ["x1", "y1", "y2"] {
            if e.attrs.contains_key(key) {
                let value = dom::size_length(e.get(key))?;
                if value.units != LengthUnit::Invalid && value.value == 0.0 {
                    e.attrs.remove(key);
                }
            }
        }
        if e.attrs.contains_key("x2") {
            let value = dom::size_length(e.get("x2"))?;
            if (value.units == LengthUnit::Percent && value.value == 100.0)
                || (!user_space && value.units == LengthUnit::Unitless && value.value == 1.0)
            {
                e.attrs.remove("x2");
            }
        }
    } else {
        for (focus, centre) in [("fx", "cx"), ("fy", "cy")] {
            if e.attrs.contains_key(focus) && e.get(focus) == e.get(centre) {
                e.attrs.remove(focus);
            }
        }
        for key in ["r", "cx", "cy"] {
            if e.attrs.contains_key(key) {
                let value = dom::size_length(e.get(key))?;
                if (value.units == LengthUnit::Percent && value.value == 50.0)
                    || (!user_space && value.units == LengthUnit::Unitless && value.value == 0.5)
                {
                    e.attrs.remove(key);
                }
            }
        }
    }
    if e.get("spreadMethod") == "pad" {
        e.attrs.remove("spreadMethod");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{
        SvgOptimizeOptions, SvgOptionValue, optimize_svg, optimize_svg_with_options,
    };

    #[test]
    fn gradient_chain_deduplicates_and_rewrites_actual_paint_references() {
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink'><defs><linearGradient id='base' x1='0' x2='1'><stop offset='0%' stop-color='#ff0000'/><stop offset='0' stop-color='#ff0000'/><stop offset='100%' stop-color='#0000ff'/></linearGradient><linearGradient id='paint' xlink:href='#base'/><linearGradient id='duplicate' x1='0' x2='1'><stop offset='0' stop-color='#ff0000'/><stop offset='1' stop-color='#0000ff'/></linearGradient><radialGradient id='radial' cx='.5' cy='.5' fx='.5' fy='.5' r='.5'><stop offset='0' stop-color='white'/><stop offset='1' stop-color='black'/></radialGradient></defs><rect width='10' height='10' fill='url(#paint)'/><circle r='5' fill='url(#duplicate)'/><ellipse rx='3' ry='4' fill='url(#radial)'/></svg>";
        assert!(
            optimize_svg(svg)
                .unwrap_err()
                .to_string()
                .contains("linearGradient"),
            "legacy compact contract is unchanged"
        );
        let output = optimize_svg_with_options(svg, &SvgOptimizeOptions::default()).unwrap();
        assert_eq!(output.matches("<linearGradient").count(), 1);
        assert_eq!(output.matches("<radialGradient").count(), 1);
        assert_eq!(output.matches("<stop").count(), 4);
        assert_eq!(output.matches("fill=\"url(#paint)\"").count(), 2);
        assert!(!output.contains("id=\"base\""));
        assert!(!output.contains("id=\"duplicate\""));
        assert!(!output.contains("xlink:href="));
        for default in ["x1=", "x2=", "cx=", "cy=", "fx=", "fy="] {
            assert!(!output.contains(default));
        }
        let mut options = SvgOptimizeOptions::default();
        options
            .set("shorten_ids", SvgOptionValue::Boolean(true))
            .unwrap();
        let shorter = optimize_svg_with_options(svg, &options).unwrap();
        assert!(!shorter.contains("#paint"));
        assert!(shorter.contains("fill=\"url(#a)\""));
        assert!(shorter.contains("id=\"a\""));
        assert!(
            optimize_svg_with_options(
                "<svg xmlns:xlink='http://www.w3.org/1999/xlink'><image xlink:href='raster.png'/></svg>",
                &options
            )
            .unwrap_err()
            .to_string()
            .contains("raster IO")
        );
    }
}
