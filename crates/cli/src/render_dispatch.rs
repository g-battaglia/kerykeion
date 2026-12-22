//! Select and invoke one renderer for an acquired CLI model.

#[derive(Clone, Copy)]
enum Format {
    Json,
    Text,
    Xml,
    Svg,
}

impl From<&str> for Format {
    fn from(value: &str) -> Self {
        match value {
            "json" => Self::Json,
            "text" => Self::Text,
            "xml" => Self::Xml,
            _ => Self::Svg,
        }
    }
}

/// The renderer borrows the model. Text and SVG can use presentation options.
pub(crate) trait RenderPayload {
    type Payload: ?Sized;
    type Options: ?Sized;
    type Error;

    fn json_service(&self, value: &Self::Payload) -> Result<String, Self::Error>;
    fn text_service(
        &self,
        value: &Self::Payload,
        options: &Self::Options,
    ) -> Result<String, Self::Error>;
    fn xml_service(&self, value: &Self::Payload) -> Result<String, Self::Error>;
    fn svg_service(
        &self,
        value: &Self::Payload,
        options: &Self::Options,
    ) -> Result<String, Self::Error>;
}

/// Render only the selected format. The existing final branch serves SVG.
pub(crate) fn render<R: RenderPayload>(
    renderer: &R,
    value: &R::Payload,
    format: &str,
    options: &R::Options,
) -> Result<String, R::Error> {
    match Format::from(format) {
        Format::Json => renderer.json_service(value),
        Format::Text => renderer.text_service(value, options),
        Format::Xml => renderer.xml_service(value),
        Format::Svg => renderer.svg_service(value, options),
    }
}
