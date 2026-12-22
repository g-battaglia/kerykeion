//! Vedic lunar mansions (nakshatras) and their quarters and lords.
//!
//! Sources at the pinned source: `kerykeion.vedic.nakshatra_data`
//! (`NAKSHATRAS`, `NAKSHATRA_SPAN`, `PADA_SPAN`, `get_dasha_lord`) and
//! `kerykeion.vedic.nakshatra_utils` (`calculate_nakshatra`).
//!
//! The 27 nakshatras divide the sidereal zodiac into equal segments of
//! 13°20′ (360/27°); each is further divided into four padas (quarters)
//! of 3°20′. The Vimsottari Dasha lords repeat every nine nakshatras:
//! Ketu, Venus, Sun, Moon, Mars, Rahu, Jupiter, Saturn, Mercury.
//!
//! The input longitude must already be sidereal. This module applies no
//! ayanamsa of its own: the subject factory hands it a sidereal chart's
//! own longitudes, or a non-sidereal chart's longitudes rotated by its
//! `nakshatra_ayanamsa`, and a caller working from raw tropical positions
//! must subtract the ayanamsa itself — otherwise every result lands about
//! two nakshatras away. Units are decimal degrees; any finite longitude
//! wraps into `[0, 360)` with Euclidean modulo (the source `%` is Python
//! floor-modulo, identical on this non-negative domain after wrapping).
//!
//! Reference table provenance (per the source module): B.V. Raman, *Hindu
//! Predictive Astrology*; K.S. Charak, *Elements of Vedic Astrology*.

/// Subject nakshatra stage and source-shaped selected mode policy.
pub mod enrichment;

/// Span of one nakshatra in degrees (360/27 = 13°20′).
///
/// Source: `NAKSHATRA_SPAN` in `kerykeion.vedic.nakshatra_data`.
pub const NAKSHATRA_SPAN: f64 = 360.0 / 27.0;

/// Span of one pada (quarter nakshatra) in degrees (3°20′).
///
/// Source: `PADA_SPAN` in `kerykeion.vedic.nakshatra_data`.
pub const PADA_SPAN: f64 = NAKSHATRA_SPAN / 4.0;

/// The 27 nakshatras in zodiacal order: (name, presiding deity).
///
/// Spans derive from the index: nakshatra `i` (0-based) covers
/// `[i * NAKSHATRA_SPAN, (i + 1) * NAKSHATRA_SPAN)`.
/// Source: `NAKSHATRAS` in `kerykeion.vedic.nakshatra_data`.
pub const NAKSHATRAS: [(&str, &str); 27] = [
    ("Ashwini", "Ashwini Kumaras"),
    ("Bharani", "Yama"),
    ("Krittika", "Agni"),
    ("Rohini", "Brahma"),
    ("Mrigashira", "Soma"),
    ("Ardra", "Rudra"),
    ("Punarvasu", "Aditi"),
    ("Pushya", "Brihaspati"),
    ("Ashlesha", "Nagas"),
    ("Magha", "Pitris"),
    ("Purva Phalguni", "Bhaga"),
    ("Uttara Phalguni", "Aryaman"),
    ("Hasta", "Savitar"),
    ("Chitra", "Vishvakarma"),
    ("Swati", "Vayu"),
    ("Vishakha", "Indra-Agni"),
    ("Anuradha", "Mitra"),
    ("Jyeshtha", "Indra"),
    ("Mula", "Nirriti"),
    ("Purva Ashadha", "Apas"),
    ("Uttara Ashadha", "Vishvedevas"),
    ("Shravana", "Vishnu"),
    ("Dhanishtha", "Vasus"),
    ("Shatabhisha", "Varuna"),
    ("Purva Bhadrapada", "Aja Ekapada"),
    ("Uttara Bhadrapada", "Ahir Budhnya"),
    ("Revati", "Pushan"),
];

/// Vimsottari Dasha lord sequence (repeats three times over the 27
/// nakshatras). Source: `_DASHA_LORDS` in
/// `kerykeion.vedic.nakshatra_data`.
pub const DASHA_LORDS: [&str; 9] = [
    "Ketu", "Venus", "Sun", "Moon", "Mars", "Rahu", "Jupiter", "Saturn", "Mercury",
];

/// Python-style modulo retains the tiny-negative rounding edge at 360 degrees.
/// Scaling is deliberately multiply-then-divide, as the public 108-quarter rule.
fn quarter(longitude: f64) -> usize {
    let remainder = longitude % 360.0;
    let position = if remainder == 0.0 {
        0.0
    } else if remainder < 0.0 {
        remainder + 360.0
    } else {
        remainder
    };
    let quarter = (position * 108.0 / 360.0) as u32;
    quarter.min(107) as usize
}

/// Vimsottari Dasha lord of the nakshatra at 0-based `nakshatra_index`.
///
/// Source: `get_dasha_lord` in `kerykeion.vedic.nakshatra_data`. The index
/// reduces with Euclidean modulo (`rem_euclid`), which matches the source
/// `% 9` (Python floor-modulo) on every integer, including negatives
/// (`-1` wraps to Mercury, `-9` to Ketu). The calculator only passes 0–26.
pub fn dasha_lord(nakshatra_index: i64) -> &'static str {
    DASHA_LORDS[nakshatra_index.rem_euclid(9) as usize]
}

/// Nakshatra placement of one absolute sidereal longitude.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nakshatra {
    /// Nakshatra name (e.g. `"Rohini"`).
    pub name: &'static str,
    /// Nakshatra number, 1–27.
    pub number: u8,
    /// Pada (quarter) within the nakshatra, 1–4.
    pub pada: u8,
    /// Vimsottari Dasha lord of the nakshatra.
    pub lord: &'static str,
}

/// A placement borrowing the selected name from an admitted public table.
/// The numeric fields and Dasha cycle use the same Core kernel as native
/// subjects; the table cannot alter angular boundaries or lord calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NakshatraPlacement<'a> {
    /// Mansion name borrowed from the selected row of the supplied table.
    pub name: &'a str,
    /// Mansion number in the sidereal zodiac, from 1 through 27.
    pub number: u8,
    /// Quarter within the mansion, from 1 through 4, each spanning 3°20′.
    pub pada: u8,
    /// Vimsottari Dasha lord from the fixed nine-lord cycle.
    pub lord: &'static str,
}

/// Place a finite sidereal longitude using a supplied public mansion table.
/// Longitude is in degrees and wraps by Python-style modulo; no ayanamsa is
/// applied. The table is already converted once by the caller and is borrowed
/// only during this calculation. Names/deities retain their declared string
/// types, and only the selected row is accessed by the placement kernel.
///
/// # Errors
/// Nonfinite longitudes receive an explicit ValueError. A table missing the
/// selected row receives IndexError, with no fallback to the built-in catalog.
pub fn calculate_nakshatra_with_table<'a>(
    longitude: f64,
    table: &'a [(String, String)],
) -> crate::Result<NakshatraPlacement<'a>> {
    validate_longitude(longitude)?;
    let quarter = quarter(longitude);
    let index = quarter / 4;
    let (name, _) = table.get(index).ok_or_else(|| {
        crate::KerykeionError::MissingIndex(format!(
            "nakshatra table has no entry at index {index}"
        ))
    })?;
    Ok(NakshatraPlacement {
        name,
        number: (index + 1) as u8,
        pada: (quarter % 4 + 1) as u8,
        lord: dasha_lord(index as i64),
    })
}

/// Place a finite sidereal longitude in the built-in mansion table.
///
/// Longitude is in degrees and wraps into `[0, 360)`. An invalid-input error
/// is returned for infinite and NaN longitudes.
pub fn try_calculate_nakshatra(longitude: f64) -> crate::Result<Nakshatra> {
    validate_longitude(longitude)?;
    Ok(calculate_nakshatra(longitude))
}

fn validate_longitude(longitude: f64) -> crate::Result<()> {
    if !longitude.is_finite() {
        return Err(crate::KerykeionError::value_error(
            "sidereal longitude must be finite",
        ));
    }
    Ok(())
}

/// Nakshatra, pada and Dasha lord of an absolute sidereal longitude.
///
/// Both the nakshatra and the pada derive from a single global quarter
/// index over the 108 padas of 3°20′ each (`int(pos * 108 / 360)`), which
/// keeps the two values exact and mutually consistent at every boundary —
/// including 360° itself, which wraps to Ashwini pada 1. Source:
/// `calculate_nakshatra` in `kerykeion.vedic.nakshatra_utils`.
///
/// Non-finite longitudes are outside the source domain: the source `int()`
/// raises on them, while the saturating float-to-int cast here maps them to
/// quarter 0 (Ashwini pada 1). Factory longitudes are always finite, so this
/// arm is unreachable from a cast subject; direct callers must only pass
/// finite longitudes.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::analysis::vedic::calculate_nakshatra;
///
/// let rohini = calculate_nakshatra(46.0);
/// assert_eq!(rohini.name, "Rohini");
/// assert_eq!((rohini.number, rohini.lord), (4, "Moon"));
/// assert_eq!(calculate_nakshatra(360.0).name, "Ashwini");
/// ```
pub fn calculate_nakshatra(abs_pos: f64) -> Nakshatra {
    let quarter = quarter(abs_pos);
    let index = quarter / 4;
    Nakshatra {
        name: NAKSHATRAS[index].0,
        number: (index + 1) as u8,
        pada: (quarter % 4 + 1) as u8,
        lord: dasha_lord(index as i64),
    }
}

#[cfg(test)]
mod tests {
    use super::{NAKSHATRA_SPAN, NAKSHATRAS, PADA_SPAN, calculate_nakshatra};

    #[test]
    fn table_shape_matches_source() {
        assert_eq!(NAKSHATRAS.len(), 27);
        assert!((NAKSHATRA_SPAN - 13.333_333_333).abs() < 0.001);
        assert!((PADA_SPAN - 3.333_333_333).abs() < 0.001);
        assert!((27.0 * NAKSHATRA_SPAN - 360.0).abs() < 1e-10);
    }

    #[test]
    fn reference_positions() {
        let first = calculate_nakshatra(0.0);
        assert_eq!(
            (first.name, first.number, first.pada, first.lord),
            ("Ashwini", 1, 1, "Ketu")
        );
        assert_eq!(calculate_nakshatra(3.34).pada, 2);
        let bharani = calculate_nakshatra(14.0);
        assert_eq!(
            (bharani.name, bharani.number, bharani.lord),
            ("Bharani", 2, "Venus")
        );
        let rohini = calculate_nakshatra(46.0);
        assert_eq!(
            (rohini.name, rohini.number, rohini.lord),
            ("Rohini", 4, "Moon")
        );
        let revati = calculate_nakshatra(355.0);
        assert_eq!(
            (revati.name, revati.number, revati.lord),
            ("Revati", 27, "Mercury")
        );
        assert_eq!(calculate_nakshatra(13.34).number, 2);
    }

    #[test]
    fn padas_within_one_nakshatra() {
        assert_eq!(calculate_nakshatra(1.0).pada, 1);
        assert_eq!(calculate_nakshatra(4.0).pada, 2);
        assert_eq!(calculate_nakshatra(7.5).pada, 3);
        assert_eq!(calculate_nakshatra(11.0).pada, 4);
    }

    #[test]
    fn dasha_lords_repeat_every_nine() {
        let expected = [
            "Ketu", "Venus", "Sun", "Moon", "Mars", "Rahu", "Jupiter", "Saturn", "Mercury",
        ];
        for i in 0..27usize {
            let reading = calculate_nakshatra(f64::from(i as u32) * NAKSHATRA_SPAN + 1.0);
            assert_eq!(reading.lord, expected[i % 9], "nakshatra {}", i + 1);
        }
    }

    #[test]
    fn circle_edges() {
        let wrapped = calculate_nakshatra(360.0);
        assert_eq!((wrapped.name, wrapped.number), ("Ashwini", 1));
        let last = calculate_nakshatra(359.999);
        assert_eq!((last.name, last.number), ("Revati", 27));
        assert!((1..=4).contains(&last.pada));
        // Tiny negative input wraps to the modulus itself and hits the
        // >= 108 clamp, landing on the last quarter of Revati.
        let clamped = calculate_nakshatra(-1e-16);
        assert_eq!(
            (clamped.name, clamped.number, clamped.pada),
            ("Revati", 27, 4)
        );
    }

    #[test]
    fn exact_boundary_degrees_keep_quarter_consistency() {
        // 20.0° is exactly global quarter 6 (20 * 108 / 360), i.e. pada 3
        // of Bharani. The direct 108-quarter mapping never splits the
        // nakshatra from the pada at a representable boundary.
        let reading = calculate_nakshatra(20.0);
        assert_eq!(
            (reading.name, reading.number, reading.pada),
            ("Bharani", 2, 3)
        );
    }

    #[test]
    fn non_finite_longitudes_take_the_documented_adaptation() {
        // The pin raises ValueError on every non-finite input
        // (probed read-only at the pin `f7608a1`: NaN fails `int()`
        // directly, while ±inf first become NaN through `pos % 360.0`, so all
        // three report "cannot convert float NaN to integer"), whereas the
        // saturating float-to-int cast here maps them to quarter 0 (Ashwini
        // pada 1). Factory longitudes are always finite, so this arm is
        // unreachable from a cast subject; the finite-only domain is stated
        // on `calculate_nakshatra`.
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let reading = calculate_nakshatra(bad);
            assert_eq!(
                (reading.name, reading.number, reading.pada, reading.lord),
                ("Ashwini", 1, 1, "Ketu"),
                "input {bad:?}"
            );
        }
    }
}
