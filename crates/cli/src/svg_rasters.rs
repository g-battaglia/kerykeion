//! Standalone access to the Core SVG image-resource provider.

// The implementation is shared with native library rendering; this module
// retains the existing CLI path without a second provider or optimizer.
pub use kerykeion_core::rendering::charts::NativeSvgResources;
