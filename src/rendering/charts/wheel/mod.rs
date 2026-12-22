//! Geometry and SVG sections for classic and modern chart wheels.

/// Point and aspect labels calculated from chart geometry.
pub mod annotations;
/// Aspect grid cells and row geometry.
pub mod aspect_grids;
/// Aspect line positions, angles and SVG output.
pub mod aspect_line;
/// Aspect list rows and labels.
pub mod aspect_list;
/// Aspect settings lookup by name.
pub mod aspect_lookup;
/// Checked arithmetic and degree formatting for wheel geometry.
pub mod aspect_primitives;
/// Background circles and wheel rings.
pub mod circles;
/// House cusps, sectors and Gauquelin marks.
pub mod houses;
/// Modern-wheel dimensions and SVG sections.
pub mod modern;
/// Classic planet placement and glyph drawing.
pub mod planets;
/// Wheel template substitution and coordinate calculations.
pub mod template;

pub(crate) mod layers;
