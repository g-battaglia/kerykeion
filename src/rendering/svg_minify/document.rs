//! Pattern, foreign-content and no-IO image stages on the optimizer's XML tree.
//!
//! These passes follow svg_polish/Scour's Apache-2.0 document/default/raster
//! policies; the parent module retains attribution. Namespace, length, defs,
//! reference and serialization operations share the existing optimizer owners.
//! Eligible raster reads use the shared IO policy only through an explicit
//! resource provider supplied to the parent optimizer.

use super::{Element, SvgMinifyError, dom};

/// Remove defaults for admitted document elements using the existing SVGLength
/// numeric/unit boundary. Invalid units preserve the original attribute. The
/// original qualified name selects the Source declaration; unrelated elements
/// and their attributes remain untouched. Length parse failures propagate.
pub(super) fn defaults(e: &mut Element) -> Result<(), SvgMinifyError> {
    if !["pattern", "image", "foreignObject"].contains(&e.name.as_str()) {
        return Ok(());
    }
    for key in ["x", "y"] {
        if let Some(text) = e.attrs.get(key) {
            let length = dom::size_length(text)?;
            if length.value == 0.0 && length.units != dom::LengthUnit::Invalid {
                e.attrs.remove(key);
            }
        }
    }
    if e.name == "pattern" {
        for (key, value) in [
            ("patternUnits", "objectBoundingBox"),
            ("patternContentUnits", "userSpaceOnUse"),
        ] {
            if e.get(key) == value {
                e.attrs.remove(key);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{
        SvgOptimizeOptions, SvgOptionValue, optimize_svg, optimize_svg_with_options,
        parse_xml_document,
    };
    use super::*;

    #[test]
    fn document_grammar_preserves_foreign_namespaces_and_raster_eligibility() {
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink'><defs><pattern id='p' x='0px' y='0' width='4' height='4' patternUnits='objectBoundingBox' patternContentUnits='userSpaceOnUse'><circle r='1'/></pattern></defs><rect fill='url(#p)'/><foreignObject x='0' y='0' width='12' height='8'><div xmlns='http://www.w3.org/1999/xhtml'><rect style='font-size: 12px'>text</rect></div></foreignObject><image x='0' y='0' xlink:href='data:image/png;base64,AA=='/></svg>";
        let options = SvgOptimizeOptions::default();
        let output = optimize_svg_with_options(svg, &options).unwrap();
        assert!(output.contains("<pattern id=\"p\" width=\"4\" height=\"4\">"));
        assert!(output.contains("<rect font-size=\"12px\">text</rect>"));
        assert!(!output.contains("patternUnits="));
        assert!(!output.contains(" x="));
        assert!(!output.contains(" y="));
        assert!(
            optimize_svg(svg)
                .unwrap_err()
                .to_string()
                .contains("pattern")
        );

        let (parsed, _) = parse_xml_document(
            "<svg><foreignObject><rect xmlns='urn:foreign'/></foreignObject></svg>",
            false,
            false,
        )
        .unwrap();
        assert_eq!(parsed.namespace, "");
        assert_eq!(dom::read_path(&parsed, &[0, 0]).namespace, "urn:foreign");
        for href in [
            "a.png",
            "dir/a.JPG",
            ".a.gif",
            "a\\b.PNG",
            "data:image/png;base64,x.png",
        ] {
            assert!(super::super::rasters::extension(href).is_some(), "{href}");
        }
        for href in [
            ".png",
            "...png",
            "a.png?query",
            "a.png/",
            "data:image/png;base64,AA==",
            "a.svg",
        ] {
            assert!(super::super::rasters::extension(href).is_none(), "{href}");
        }
        let external =
            "<svg xmlns:xlink='http://www.w3.org/1999/xlink'><image xlink:href='a.png'/></svg>";
        assert!(
            optimize_svg_with_options(external, &options)
                .unwrap_err()
                .to_string()
                .contains("raster IO")
        );
        let mut no_embed = options.clone();
        no_embed
            .set("embed_rasters", SvgOptionValue::Boolean(false))
            .unwrap();
        assert!(
            optimize_svg_with_options(external, &no_embed)
                .unwrap()
                .contains("a.png")
        );
        for no_read in [
            "<svg><image href='a.png'/></svg>",
            "<svg xmlns:xlink='urn:other'><image xlink:href='a.png'/></svg>",
            "<svg xmlns:xlink='http://www.w3.org/1999/xlink' xmlns:s='http://www.w3.org/2000/svg'><s:image xlink:href='a.png'/></svg>",
        ] {
            assert!(optimize_svg_with_options(no_read, &options).is_ok());
        }
    }
}
