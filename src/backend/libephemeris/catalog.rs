//! Fixed-star catalog metadata from the selected native SDK.
//!
//! The SDK owns the compiled catalog; Core owns name/slug normalization and
//! constellation derivation. Queries here need no backend instance, coefficient
//! image, epoch, filesystem or network. Position support and bound-image
//! provenance are separate contracts: catalog membership does not prove that a
//! selected provider can calculate a star at a particular date.
//!
//! Entries retain SDK table order. Lookups ignore case and normalize hyphens,
//! underscores and spaces through Core's shared rules. Returned metadata and
//! membership sets are owned by the caller; this module keeps no result cache.
//!
//! Native position lookup uses the SDK's v2 grammar. Recognized names, including
//! digit-leading Flamsteed names, resolve before bare sequential numbers. Comma
//! and wildcard forms retain their native meaning. Unknown names remain errors;
//! subject factories own the warning/omission policy for optional points.
//!
//! The neutral schema represents missing catalog fields as None. Non-positive
//! Hipparcos identifiers, empty nomenclature and non-finite visual magnitude
//! therefore become None. Magnitude is dimensionless on the astronomical scale
//! (lower is brighter); this catalog value is not instantaneous photometry.

use std::collections::HashSet;

use crate::sky::fixed_stars::{
    FixedStarMetadata, catalog_lookup_sets, find_star, is_known_star_name, known_star_slugs,
};
use libephemeris_core::stars::{StarCatalogEntry, list_fixed_stars};

/// Map one producer catalog row to the owned neutral metadata shape.
///
/// Slug and constellation derivation reuse the core source rules, so the
/// adapter uses the same grammar as [`crate::sky::fixed_stars`]. Missing
/// catalog fields follow the normalization documented at module level.
fn metadata_from_entry(entry: &StarCatalogEntry) -> FixedStarMetadata {
    let hip_number = (entry.hip_number() > 0).then(|| entry.hip_number());
    let nomenclature = (!entry.nomenclature().is_empty()).then(|| entry.nomenclature());
    let magnitude = (entry.magnitude().is_finite()).then(|| entry.magnitude());
    FixedStarMetadata::new(entry.name(), hip_number, nomenclature, magnitude)
}

/// Return the full live catalog as owned metadata, in release table order.
///
/// Each call returns a fresh copy of the static catalog. No image or I/O is
/// needed, and no position or date-dependent photometry is calculated.
pub fn leb_star_catalog() -> Vec<FixedStarMetadata> {
    list_fixed_stars().iter().map(metadata_from_entry).collect()
}

/// Return the number of stars in the live catalog.
///
/// Reads the compiled table length without acquiring a data image.
pub fn leb_star_catalog_count() -> usize {
    list_fixed_stars().len()
}

/// Look up one catalog entry by IAU name or slug.
///
/// Matching ignores case and hyphens/underscores/spaces through Core's shared
/// grammar. Unknown names return None; a hit is an owned metadata copy.
/// No bound image or astronomical calculation is needed.
pub fn leb_find_star(name: &str) -> Option<FixedStarMetadata> {
    find_star(&leb_star_catalog(), name).cloned()
}

/// Return `true` when [`leb_find_star`] would resolve `name`.
///
/// Uses the same normalized catalog lookup without acquiring an image.
pub fn leb_is_known_star_name(name: &str) -> bool {
    is_known_star_name(&leb_star_catalog(), name)
}

/// Return every slug identifier available in the live catalog.
///
/// Returns owned slug strings without acquiring an image.
pub fn leb_known_star_slugs() -> HashSet<String> {
    known_star_slugs(&leb_star_catalog())
}

/// Build lowercased `(slug, name)` membership sets using Core's shared grammar.
///
/// Callers own both sets and may retain them for repeated metadata lookup.
/// This function acquires no image and maintains no process-wide cache.
pub fn leb_star_catalog_lookup_sets() -> (HashSet<String>, HashSet<String>) {
    catalog_lookup_sets(&leb_star_catalog())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pinned engine revision serves the documented v6 catalog size.
    /// The dependency is rev-pinned, so a count change means a deliberate
    /// re-pin and must fail loudly here, never pass silently.
    #[test]
    fn catalog_count_matches_documented_v6_size() {
        assert_eq!(leb_star_catalog_count(), 1447);
        assert_eq!(leb_star_catalog().len(), 1447);
    }

    /// Regulus spot-check against the pinned producer row: name, source
    /// slug/nomenclature rules, Hipparcos number, magnitude and the
    /// constellation derived from the nomenclature suffix.
    #[test]
    fn catalog_find_regulus_parity() {
        let entry = leb_find_star("Regulus").expect("Regulus resolves");
        assert_eq!(entry.name, "Regulus");
        assert_eq!(entry.slug, "Regulus");
        assert_eq!(entry.nomenclature.as_deref(), Some("alLeo"));
        assert_eq!(entry.hip_number, Some(49669));
        assert_eq!(entry.magnitude, Some(1.4));
        assert_eq!(entry.constellation.as_deref(), Some("Leo"));
    }

    /// Lookup grammar mirrors the source: ASCII case-insensitive with
    /// `-`/`_`/`space`-insensitivity on the slug arm.
    #[test]
    fn catalog_find_lookup_grammar() {
        assert!(leb_find_star("regulus").is_some());
        assert!(leb_find_star("REGULUS").is_some());
        assert!(leb_find_star("Deneb_Algedi").is_some());
        assert!(leb_find_star("deneb-algedi").is_some());
        assert!(leb_find_star("Deneb Algedi").is_some());
        assert!(leb_find_star("not a star").is_none());
        assert!(!leb_is_known_star_name("not a star"));
        assert!(leb_is_known_star_name("Vindemiatrix"));
    }

    /// At the pinned revision every row is fully populated, so the
    /// optional-field normalization alters no row in practice; slugs
    /// follow the core rule and are unique across the catalog.
    #[test]
    fn catalog_rows_fully_populated_and_slug_unique() {
        let catalog = leb_star_catalog();
        for entry in &catalog {
            assert!(!entry.name.is_empty(), "empty name");
            assert_eq!(entry.slug, crate::sky::fixed_stars::star_slug(&entry.name));
            assert!(entry.hip_number.is_some(), "missing hip: {}", entry.name);
            assert!(
                entry.nomenclature.is_some(),
                "missing nomenclature: {}",
                entry.name
            );
            assert!(
                entry.magnitude.is_some(),
                "missing magnitude: {}",
                entry.name
            );
        }
        assert_eq!(leb_known_star_slugs().len(), catalog.len());
    }

    /// The lookup sets agree with the single-shot predicates over the
    /// same live table.
    #[test]
    fn catalog_lookup_sets_agree_with_predicates() {
        let (slugs, names) = leb_star_catalog_lookup_sets();
        assert_eq!(slugs.len(), 1447);
        assert_eq!(names.len(), 1447);
        assert!(slugs.contains("regulus"));
        assert!(names.contains("regulus"));
        assert!(!slugs.contains("not a star"));
        assert!(!names.contains("not a star"));
    }

    /// Adapter query shape for the serving path: underscores read as
    /// spaces, exactly like `StarService::star` normalizes before
    /// resolving.
    fn serving_query(name: &str) -> String {
        name.replace('_', " ")
    }

    /// Every live catalog name resolves through the serving-path
    /// resolver (no miss), and every resolved id is a valid catalog
    /// member (never dangling). Serving coverage over catalog names is
    /// therefore complete; names that do not round-trip are classified
    /// in the tests below, never dropped.
    #[test]
    fn catalog_names_all_resolve_through_the_serving_path() {
        use libephemeris_core::stars::{resolve_star2, star_entry_by_id};

        let catalog = leb_star_catalog();
        assert_eq!(catalog.len(), 1447);
        for entry in &catalog {
            let hit = resolve_star2(&serving_query(&entry.name))
                .unwrap_or_else(|_| panic!("catalog name must resolve: {}", entry.name));
            assert!(
                star_entry_by_id(hit.star_id).is_some(),
                "resolved id {} must be a catalog member",
                hit.star_id
            );
        }
    }

    /// Names not starting with an ASCII digit round-trip exactly: the
    /// resolved id maps back to the same catalog row, and the served
    /// magnitude/canonical agree with the row (`"Name,nomenclature"`).
    /// The exact class size pins the producer table shape at this
    /// revision; a re-pin that renames rows fails loudly here.
    #[test]
    fn non_digit_names_round_trip_to_their_catalog_row() {
        use libephemeris_core::stars::{fixstar2_mag, resolve_star2, star_entry_by_id};

        let catalog = leb_star_catalog();
        let mut exact = 0usize;
        for entry in catalog.iter().filter(|entry| {
            !entry
                .name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
        }) {
            let hit = resolve_star2(&serving_query(&entry.name))
                .unwrap_or_else(|_| panic!("catalog name must resolve: {}", entry.name));
            let back = star_entry_by_id(hit.star_id).expect("valid member");
            assert_eq!(back.name(), entry.name, "must round-trip");
            let (magnitude, canonical) = fixstar2_mag(&serving_query(&entry.name))
                .unwrap_or_else(|_| panic!("magnitude must serve: {}", entry.name));
            assert_eq!(magnitude, entry.magnitude.expect("populated row"));
            assert_eq!(
                canonical,
                format!(
                    "{},{}",
                    entry.name,
                    entry.nomenclature.as_deref().expect("populated row")
                )
            );
            exact += 1;
        }
        assert_eq!(exact, 1157);
    }

    /// Digit-leading catalog names remain names; bare integer queries retain
    /// their independent ordinal meaning. Validate canonical rows and public
    /// catalog magnitudes without storing numerical fixtures.
    #[test]
    fn digit_leading_names_resolve_before_sequential_queries() {
        use libephemeris_core::stars::{fixstar2_mag, resolve_star2, star_entry_by_id};

        let catalog = leb_star_catalog();
        let digit_names: Vec<_> = catalog
            .iter()
            .filter(|entry| {
                entry
                    .name
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_digit())
            })
            .collect();
        assert_eq!(digit_names.len(), 290);
        for entry in digit_names {
            let query = serving_query(&entry.name);
            let hit = resolve_star2(&query).expect("digit-leading catalog name");
            let resolved = star_entry_by_id(hit.star_id).expect("catalog member");
            assert_eq!(resolved.name(), entry.name);
            let (magnitude, canonical) = fixstar2_mag(&query).expect("catalog magnitude");
            assert_eq!(magnitude, entry.magnitude.expect("populated catalog row"));
            assert_eq!(canonical, hit.canonical);
        }
        for (query, expected) in [
            ("1", "101Her,101Her"),
            ("2", "102Her,102Her"),
            ("12", "10UMa,10UMa"),
            ("29Psc", "29Psc,29Psc"),
            ("12Per", "12Per,12Per"),
            ("12Per%", "12Per,12Per"),
            (",12Per", "12Per,12Per"),
            ("10Mon", "10Mon,10Mon"),
        ] {
            assert_eq!(
                resolve_star2(query).expect("native query").canonical,
                expected
            );
        }
    }

    /// Extra serving-grammar arms the adapter inherits: a trailing-`%`
    /// prefix wildcard (case-insensitive), comma nomenclature forms and
    /// the full `"Name,nomenclature"` canonical, plus the sequential
    /// miss arms. A bare nomenclature without the comma resolves
    /// nowhere, pinning the grammar boundary.
    #[test]
    fn serving_grammar_extra_arms() {
        use libephemeris_core::stars::resolve_star2;

        for probe in ["Reg%", "reg%", ",alLeo", "Regulus,alLeo"] {
            let hit = resolve_star2(probe).unwrap_or_else(|_| panic!("{probe} must resolve"));
            assert_eq!(hit.canonical, "Regulus,alLeo", "probe {probe}");
        }
        assert!(resolve_star2("alLeo").is_err(), "bare nomenclature misses");
        assert!(
            resolve_star2("0").is_err(),
            "zero is not a sequential entry"
        );
        assert!(
            resolve_star2("99999").is_err(),
            "past-end sequential numbers miss"
        );
    }

    /// Unknown names miss in both layers and map through the shared
    /// error taxonomy to `BackendFailure` — the same posture as the
    /// native adapter's unknown-star arm. The subject factory still
    /// degrades them with a warning and omits the point, never
    /// substituting another star.
    #[test]
    fn unknown_names_miss_in_both_layers_as_backend_failure() {
        use crate::foundation::error::KerykeionError;
        use libephemeris_core::stars::{StarResolveError, resolve_star2};

        use crate::backend::libephemeris::map_leb_error;

        assert!(leb_find_star("not a star").is_none());
        assert!(leb_find_star("alLeo").is_none());
        for probe in ["not a star", "alLeo", ""] {
            let query = serving_query(probe);
            let failure = resolve_star2(&query).expect_err("must miss");
            let StarResolveError::Miss(miss) = failure else {
                panic!("unknown names miss, not refuse: {probe}");
            };
            let mapped = map_leb_error(
                &format!("fixed star '{probe}'"),
                2451545.0,
                miss.to_error(&query),
            );
            assert!(
                matches!(mapped, KerykeionError::BackendFailure(_)),
                "unknown star must be a backend failure: {mapped:?}"
            );
        }
    }
}
