//! Byte-exact conformance for the modern zodiac background ring.
//!
//! Replays the pinned-Python `_draw_zodiac_background_ring` reference
//! (`validation/references/reference-modern-zodiac-ring/cases.json`, dumped from the
//! read-only Kerykeion 6.0.3 checkout by
//! `tools/reference/dump_modern_zodiac_ring_reference.py` on fixed seventh-house
//! longitudes — no backend, no network) through
//! [`kerykeion_core::rendering::charts::draw_modern_zodiac_background_ring`]: zero
//! allowances.
//!
//! Wedge arcs take the minor 30-degree
//! path (outer sweep `0`, inner sweep `1`), each wedge carries its centred
//! sign glyph (native 32-unit symbol at scale `0.09`, counter-rotated
//! upright), the transparent focus overlay and the inner/outer border
//! circles ship, and node names/fill variables match the pin
//! (`ZodiacBackgrounds` / `ZodiacSign`, `modern-zodiac-bg-N`).

use kerykeion_core::rendering::charts::draw_modern_zodiac_background_ring;
use serde_json::Value;

fn render(name: &str) -> String {
    let text =
        std::fs::read_to_string("validation/references/reference-modern-zodiac-ring/cases.json")
            .expect("zodiac-ring reference fixture must exist");
    let fixture: Value = serde_json::from_str(&text).expect("fixture must deserialize");
    let seventh = fixture["cases"][name]["inputs"]["seventh"]
        .as_f64()
        .expect("seventh");
    draw_modern_zodiac_background_ring(seventh).unwrap()
}

#[test]
fn modern_zodiac_ring_matches_pin_byte_exact() {
    for name in ["typical", "zero", "wrap", "half"] {
        let text = std::fs::read_to_string(
            "validation/references/reference-modern-zodiac-ring/cases.json",
        )
        .expect("zodiac-ring reference fixture must exist");
        let fixture: Value = serde_json::from_str(&text).expect("fixture must deserialize");
        let expected = fixture["cases"][name]["svg"].as_str().expect("svg");
        assert_eq!(render(name), expected, "byte-exact {name}");
    }
}
