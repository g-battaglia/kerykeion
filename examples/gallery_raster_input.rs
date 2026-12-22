//! Prepare a CSS-inlined copy of an SVG for rasterizers without custom properties.
//!
//! Uses the library's existing CSS-variable resolver; no chart geometry or
//! astronomical values are recalculated. The input is left untouched and an
//! existing output is refused. This is a rendering compatibility conversion,
//! not a numerical or visual reference baseline.
//!
//! ```text
//! cargo build -p kerykeion --example gallery_raster_input --locked
//! target/debug/examples/gallery_raster_input input.svg output.raster.svg
//! ```

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;

/// Read UTF-8 SVG, resolve CSS variables and write a new, explicitly named copy.
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: gallery_raster_input INPUT.svg OUTPUT.raster.svg (output must not exist)",
        )
        .into());
    }
    let input = PathBuf::from(&args[0]);
    let output = PathBuf::from(&args[1]);
    let source = fs::read_to_string(input)?;
    let inlined = kerykeion_core::foundation::utilities::inline_css_variables_in_svg(&source);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?;
    file.write_all(inlined.as_bytes())?;
    Ok(())
}
