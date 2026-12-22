//! Effects at the existing selected XML/raster pipeline stages.
//!
//! Geometry/formatting and raster selection remain native policies. A caller
//! supplies only the warning and raster IO capabilities its route actually has;
//! a missing capability is a checked error, never an ignored requested option.

use super::{SvgMinifyError, rasters};
use std::fmt;

/// Selected parse/raster effects. The raster method must consume the shared
/// [`super::rasters::embed`] policy over its actual primitive provider.
pub trait SvgResources {
    /// Original provider failure, retained independently from XML/geometry errors.
    type Error;
    /// Emit the canonical allow-entities warning after input admission and before
    /// parsing, including when parsing then fails. A raw route retains category.
    fn entity_warning(&mut self) -> Result<(), Self::Error>;
    /// Process one current image href at the late raster stage. Return None to
    /// retain the reference; failure/warning/cwd/encoding policy is shared.
    fn image(&mut self, href: &str) -> Result<Option<String>, Self::Error>;
}

/// A checked optimizer or original selected-resource failure.
#[derive(Debug)]
pub enum SvgResourceError<E> {
    /// Existing XML/options/geometry error, with no resource exception invented.
    Document(SvgMinifyError),
    /// Actual supplied resource failure; raw bindings can return it unchanged.
    Resource(E),
}

impl<E> From<SvgMinifyError> for SvgResourceError<E> {
    fn from(value: SvgMinifyError) -> Self {
        Self::Document(value)
    }
}
impl<E: fmt::Display> fmt::Display for SvgResourceError<E> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Document(e) => e.fmt(out),
            Self::Resource(e) => e.fmt(out),
        }
    }
}
impl<E: std::error::Error + 'static> std::error::Error for SvgResourceError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Document(e) => Some(e),
            Self::Resource(e) => Some(e),
        }
    }
}
impl SvgResourceError<SvgMinifyError> {
    /// Preserve the established API's error type when its route has no provider.
    pub(super) fn document(self) -> SvgMinifyError {
        match self {
            Self::Document(e) | Self::Resource(e) => e,
        }
    }
}

/// No implicit filesystem/network/warning provider is installed by core-only
/// compatibility APIs. Already supported no-read images remain admitted.
pub(super) struct NoResources;
impl SvgResources for NoResources {
    type Error = SvgMinifyError;
    fn entity_warning(&mut self) -> Result<(), Self::Error> {
        Err(SvgMinifyError(
            "allow_xml_entities requires an XML warning resource provider".into(),
        ))
    }
    fn image(&mut self, href: &str) -> Result<Option<String>, Self::Error> {
        if rasters::extension(href).is_some() {
            Err(SvgMinifyError(
                "image raster IO and its warnings require a resource provider".into(),
            ))
        } else {
            Ok(None)
        }
    }
}
