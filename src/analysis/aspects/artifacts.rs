//! Same-chart artifact configuration and current import-time construction.
//!
//! Geometric antipodes come from the existing subject configuration. Only the
//! additional mean/true-node declarations live here. Raw initialization retains
//! current mapping/constructor protocols; native queries borrow the same pairs.

use crate::configuration::settings::OPPOSITE_PAIRS_ORDERED;

/// Mean/true-node artifacts in original declaration order.
pub const NODE_PAIRS: [(&str, &str); 4] = [
    ("Mean_North_Lunar_Node", "True_North_Lunar_Node"),
    ("Mean_South_Lunar_Node", "True_South_Lunar_Node"),
    ("Mean_North_Lunar_Node", "True_South_Lunar_Node"),
    ("True_North_Lunar_Node", "Mean_South_Lunar_Node"),
];

/// Borrow default geometric and node pairs without a second opposite table.
/// The iterator allocates no sets and performs no model or ephemeris work.
pub fn default_pairs() -> impl Iterator<Item = (&'static str, &'static str)> {
    OPPOSITE_PAIRS_ORDERED
        .iter()
        .map(|(derived, configuration)| (derived.as_str(), configuration.primary.as_str()))
        .chain(NODE_PAIRS)
}

/// Query unordered same-chart membership in the shared default declarations.
/// Native names are compared verbatim; cross-chart admission stays with callers.
pub fn contains(first: &str, second: &str) -> bool {
    default_pairs().any(|(a, b)| (first == a && second == b) || (first == b && second == a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_owner_reuses_opposites_and_node_declarations() {
        let pairs = default_pairs().collect::<Vec<_>>();
        assert_eq!(pairs.len(), OPPOSITE_PAIRS_ORDERED.len() + NODE_PAIRS.len());
        for (first, second) in pairs {
            assert!(contains(first, second));
            assert!(contains(second, first));
        }
        assert!(!contains("Sun", "Moon"));
        assert!(!contains("Ascendant", "Ascendant"));
    }
}
