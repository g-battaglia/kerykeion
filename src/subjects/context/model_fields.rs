//! Context percentage metadata and the remaining chart-section field interface.

/// Canonical attribute/field order shared by live, typed and stored distributions.
/// Percentages are supplied metadata; no normalization or range policy occurs.
pub(crate) fn distribution_fields(elements: bool) -> &'static [(&'static str, &'static str)] {
    if elements {
        &[
            ("fire", "fire_percentage"),
            ("earth", "earth_percentage"),
            ("air", "air_percentage"),
            ("water", "water_percentage"),
        ]
    } else {
        &[
            ("cardinal", "cardinal_percentage"),
            ("fixed", "fixed_percentage"),
            ("mutable", "mutable_percentage"),
        ]
    }
}

/// Render supplied percentages in canonical attribute order.
/// Each value already has its admitted integer representation; no total,
/// normalization, scalar coercion or interpreter service is invoked.
pub(super) fn distribution(elements: bool, values: impl IntoIterator<Item = String>) -> String {
    let mut attrs = super::Attrs::new();
    for ((name, _), value) in distribution_fields(elements).iter().zip(values) {
        attrs.set(name, format!("{value}%"));
    }
    super::self_closing(
        if elements {
            "element_distribution"
        } else {
            "quality_distribution"
        },
        &attrs,
    )
}
