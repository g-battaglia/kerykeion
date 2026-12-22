//! Typed descriptive-name lookup over native catalogue metadata.

/// Immutable descriptive metadata borrowed by typed numeric-name consumers.
/// It contains no epoch, astronomical state or inferred calculation support.
pub struct PlanetNames<'a> {
    /// Direct native names in published dispatch order.
    pub base: &'a [(i32, &'a str)],
    /// Built-in asteroid numbers relative to the asteroid offset.
    pub builtin_asteroids: &'a [(i32, &'a str)],
    /// Legacy moon identifier to canonical NAIF identifier.
    pub moon_naif: &'a [(i32, i32)],
    /// Legacy moon identifier and actual descriptive label.
    pub moon_names: &'a [(i32, &'a str)],
    /// Native numbered-asteroid base.
    pub asteroid_offset: i32,
    /// Native canonical planetary-moon base.
    pub moon_offset: i32,
}

/// Apply the same metadata-only integer lookup as the public name operation.
/// The native exotic-name callback reads immutable descriptive data only.
/// Empty text retains the existing unknown-name verdict; no position, alternate
/// catalog, guessed label or astronomical capability is introduced.
pub fn planet_name_typed(
    body: i32,
    tables: &PlanetNames<'_>,
    exotic: fn(i32) -> &'static str,
) -> String {
    if let Some((_, name)) = tables.base.iter().rev().find(|(id, _)| *id == body) {
        return (*name).to_owned();
    }
    if body > tables.asteroid_offset {
        let relative = body - tables.asteroid_offset;
        if let Some((_, name)) = tables
            .builtin_asteroids
            .iter()
            .find(|(id, _)| *id == relative)
            && !name.is_empty()
        {
            return (*name).to_owned();
        }
        return exotic(body).to_owned();
    }
    let naif = tables
        .moon_naif
        .iter()
        .rev()
        .find(|(id, _)| *id == body)
        .map(|(_, id)| *id)
        .or_else(|| {
            let body = i64::from(body);
            let offset = i64::from(tables.moon_offset);
            (offset + 400 < body && body < offset + 1000).then(|| (body - offset) as i32)
        });
    let Some(naif) = naif else {
        return String::new();
    };
    let name = tables
        .moon_names
        .iter()
        .rev()
        .find(|(id, _)| *id == body)
        .map(|(_, name)| *name)
        .or_else(|| {
            tables
                .moon_naif
                .iter()
                .find(|(_, id)| *id == naif)
                .and_then(|(legacy, _)| {
                    tables
                        .moon_names
                        .iter()
                        .find(|(id, _)| id == legacy)
                        .map(|(_, name)| *name)
                })
        });
    name.filter(|name| !name.starts_with("Unknown"))
        .unwrap_or("")
        .to_owned()
}

/// Preserve the public empty-name verdict for an unknown body number.
/// `body` is the native identifier; `name` is the actual selected catalogue text.
/// Known names are returned unchanged. No file, position or alternate catalogue
/// is consulted by this metadata-only projection.
pub fn swiss_planet_name_typed(body: i32, name: String) -> String {
    if name == body.to_string()
        || name == "name not found"
        || name == format!("{}: not found (asteroid)", i64::from(body) - 10000)
        || name == format!("{body}: not found (planetary moon)")
    {
        String::new()
    } else {
        name
    }
}

/// Select the low byte of a public sidereal mode for its descriptive label.
/// The remaining bits configure calculations and never select another label.
pub fn ayanamsa_name_mode(mode: i32) -> i32 {
    mode & 255
}

#[cfg(test)]
mod typed_name_tests {
    use super::*;
    fn exotic(body: i32) -> &'static str {
        if body == 10042 {
            "Synthetic Exotic"
        } else {
            ""
        }
    }
    #[test]
    fn typed_planet_names_keep_metadata_branch_precedence_without_inferred_labels() {
        let tables = PlanetNames {
            base: &[(3, "Venus")],
            builtin_asteroids: &[(1, "Ceres")],
            moon_naif: &[(9001, 501)],
            moon_names: &[(9001, "Io")],
            asteroid_offset: 10000,
            moon_offset: 9000,
        };
        assert_eq!(planet_name_typed(3, &tables, exotic), "Venus");
        assert_eq!(planet_name_typed(10001, &tables, exotic), "Ceres");
        assert_eq!(
            planet_name_typed(10042, &tables, exotic),
            "Synthetic Exotic"
        );
        assert_eq!(planet_name_typed(9001, &tables, exotic), "Io");
        assert_eq!(planet_name_typed(9501, &tables, exotic), "Io");
        assert_eq!(planet_name_typed(999, &tables, exotic), "");
        assert_eq!(planet_name_typed(10043, &tables, exotic), "");
    }
}

#[cfg(test)]
mod public_metadata_tests {
    use super::*;

    #[test]
    fn swiss_names_only_remove_the_native_unknown_verdicts() {
        for (body, name) in [
            (999, "999"),
            (999, "name not found"),
            (10042, "42: not found (asteroid)"),
            (9501, "9501: not found (planetary moon)"),
        ] {
            assert_eq!(swiss_planet_name_typed(body, name.into()), "");
        }
        for name in [
            "Sun",
            "Ceres",
            "Unknown named object",
            "999 suffix",
            "name not found elsewhere",
            "42: not found (planetary moon)",
        ] {
            assert_eq!(swiss_planet_name_typed(999, name.into()), name);
        }
    }

    #[test]
    fn sidereal_label_uses_only_the_low_mode_byte() {
        for (mode, base) in [(0, 0), (257, 1), (65537, 1), (-1, 255), (-256, 0)] {
            assert_eq!(ayanamsa_name_mode(mode), base);
        }
    }
}
