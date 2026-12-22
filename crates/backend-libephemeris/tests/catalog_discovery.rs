//! Live catalog discovery over the bound LEB image.
//!
//! Runs [`kerykeion_core::sky::fixed_stars::find_prominent_stars`] over the live
//! engine catalog ([`kerykeion_backend_libephemeris::leb_star_catalog`])
//! with star longitudes from the bound backend: catalog entries from the
//! static engine table, positions from the bound `.leb` image. Structural
//! checks only (ordering, finiteness, LEB source labels), not numerical
//! conformance and not default-product acceptance. Requires the configured
//! `base_core.leb2` image; missing/drifted data fails loudly and joins the
//! blocked bind battery — it is never skipped or substituted.

use kerykeion_backend_libephemeris::{
    LibEphemerisBackend, leb_star_catalog, leb_star_catalog_count,
};
use kerykeion_core::sky::fixed_stars::find_prominent_stars;
use kerykeion_core::subjects::subject::{BirthData, create_subject};

/// Resolve real configured data; missing/corrupt images fail loudly.
fn backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_default_leb_file().expect(
        "catalog discovery tests require KERYKEION_LEB_FILE or ~/.libephemeris/leb/base_core.leb2",
    )
}

/// Fixed offline London birth; no clock-dependent defaults or geocoding.
fn birth_data() -> BirthData {
    BirthData {
        name: "LebCatalog".to_owned(),
        year: Some(1990),
        month: Some(6),
        day: Some(15),
        hour: Some(12),
        minute: Some(0),
        city: Some("London".to_owned()),
        nation: Some("GB".to_owned()),
        lng: Some(-0.12),
        lat: Some(51.5),
        tz_str: Some("Europe/London".to_owned()),
        ..BirthData::default()
    }
}

/// The live catalog feeds discovery over bound-image star longitudes:
/// every hit is finite, carries its conjunction metadata with the LEB
/// source label, and the list stays sorted brightest-first (`None`
/// magnitudes sort last, like the source).
#[test]
fn live_catalog_discovery_over_bound_image() {
    let backend = backend();
    let data = birth_data();
    let subject = create_subject(&backend, &data).expect("real natal subject");
    let catalog = leb_star_catalog();
    assert_eq!(catalog.len(), leb_star_catalog_count());
    let found = find_prominent_stars(&subject, &catalog, &backend, 1.0).expect("discovery runs");
    assert!(!found.is_empty(), "orb 1.0 over 1447 stars finds hits");
    let mut previous = f64::NEG_INFINITY;
    for star in &found {
        assert!(star.abs_pos.is_finite(), "finite longitude");
        assert!(
            star.near_point
                .as_deref()
                .is_some_and(|anchor| !anchor.is_empty()),
            "conjunction anchor set"
        );
        assert_eq!(star.aspect.as_deref(), Some("conjunction"));
        assert_eq!(star.source.as_deref(), Some("LEB"));
        let rank = star.magnitude.unwrap_or(99.0);
        assert!(rank >= previous, "brightest-first order");
        previous = rank;
    }
}
