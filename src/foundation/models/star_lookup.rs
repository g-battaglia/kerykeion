//! First-match fixed-star lookup over typed canonical names.
//!
//! Names retain their source order. Normalization uses the shared whitespace
//! boundary, Unicode lowercase and literal ASCII separator replacement; it
//! neither loads a catalog nor calculates or copies a star record.

fn normalized(name: &str) -> String {
    name.trim_matches(char::is_whitespace)
        .to_lowercase()
        .replace([' ', '-'], "_")
}

/// Return the first matching index without copying the original record.
///
/// ASCII spaces, dashes and underscores are interchangeable. Empty names can
/// match empty queries. Compiled Unicode tables govern lowercase conversion;
/// this does not implement interpreter-specific Unicode database versions.
pub fn find_index<'a>(name: &str, names: impl IntoIterator<Item = &'a str>) -> Option<usize> {
    let target = normalized(name);
    names
        .into_iter()
        .position(|name| normalized(name) == target)
}

#[cfg(test)]
mod tests {
    use super::find_index;

    #[test]
    fn normalization_preserves_order_and_literal_separators() {
        let names = ["Regulus", " Alpha-Centauri ", "alpha centauri", "", "A--B"];
        assert_eq!(find_index("\u{2003}ALPHA_CENTAURI\t", names), Some(1));
        assert_eq!(find_index("", names), Some(3));
        assert_eq!(find_index("A__B", names), Some(4));
        assert_eq!(find_index("A_B", names), None);
        assert_eq!(find_index("Spica", names), None);
    }
}
