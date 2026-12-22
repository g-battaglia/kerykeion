//! Stream degree pairs to the selected SDK and Core without retaining results.

use std::error::Error;
use std::io::{self, BufRead, Write};

/// Emit two binary64 words and their equality flag for each pair of degree inputs.
///
/// # Errors
/// Rejects malformed pairs and propagates failures reading stdin or writing stdout.
pub(super) fn compare(
    sdk: fn(f64, f64) -> f64,
    core: fn(f64, f64) -> f64,
) -> Result<(), Box<dyn Error>> {
    let mut output = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        let mut fields = line.split_whitespace();
        let (Some(first), Some(second), None) = (fields.next(), fields.next(), fields.next())
        else {
            return Err("expected exactly two angles in degrees".into());
        };
        let (first, second) = (first.parse()?, second.parse()?);
        let direct = sdk(first, second).to_bits();
        let typed = core(first, second).to_bits();
        writeln!(output, "{direct:016x} {typed:016x} {}", direct == typed)?;
    }
    Ok(())
}
