//! Serialize diagnostic fields in public display order without re-running probes.

use super::KNOWN_ENV;
use super::checks::Check;
use serde::ser::{Serialize, SerializeMap, Serializer};
use serde_json::{Map, Value as Json};

/// A status snapshot and the optional checks requested for that same snapshot.
pub(crate) struct Report<'a> {
    /// Collected values, including null interpreter metadata and failed probes.
    pub(super) state: &'a Map<String, Json>,
    /// `None` omits both `ok` and `checks` rather than reporting an untested success.
    pub(super) checks: Option<&'a [Check]>,
    /// Whether all requested checks passed or warned.
    pub(super) ok: bool,
}

/// Visit known fields in display order, then any additional diagnostics.
///
/// `serde_json::Map` sorts keys for lookup. Keep explicit nulls, skip missing
/// fields and retain probe failures such as `_error` even on a partial report.
fn ordered<'a>(
    fields: &'a Map<String, Json>,
    order: &'a [&str],
) -> impl Iterator<Item = (&'a str, &'a Json)> {
    let known = order
        .iter()
        .filter_map(|&key| fields.get(key).map(|value| (key, value)));
    let other = fields
        .iter()
        .filter(|(key, _)| !order.contains(&key.as_str()));
    known.chain(other.map(|(key, value)| (key.as_str(), value)))
}

/// A nested diagnostic section with its own field order.
struct Section<'a>(&'a Json, &'a [&'static str]);

impl Serialize for Section<'_> {
    /// Preserve any scalar probe result rather than converting it to an empty object.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0.as_object() {
            Some(fields) => serializer.collect_map(ordered(fields, self.1)),
            None => self.0.serialize(serializer),
        }
    }
}

impl Serialize for Report<'_> {
    /// Stream check rows directly to keep `check`, `status`, `detail` in declaration order.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let fields = [
            "kerykeion_version",
            "python_version",
            "implementation",
            "platform",
            "executable",
            "backend",
            "backend_version",
            "calc_mode",
            "precision_tier",
            "network_policy",
            "ephemeris",
            "env",
        ];
        let inventory = [
            "data_dir",
            "ready",
            "error",
            "file_count",
            "body_count",
            "data_path",
            "se1_count",
            "engine",
            "source",
            "source_is_requested",
            "requested_source",
            "requested_data_path",
        ];
        let mut map = serializer.serialize_map(None)?;
        for (key, value) in ordered(self.state, &fields) {
            match key {
                "ephemeris" => map.serialize_entry(key, &Section(value, &inventory))?,
                // The cwd marker follows all seven environment variables.
                "env" => map.serialize_entry(key, &Section(value, &KNOWN_ENV))?,
                _ => map.serialize_entry(key, value)?,
            }
        }
        if let Some(checks) = self.checks {
            map.serialize_entry("ok", &self.ok)?;
            map.serialize_entry("checks", checks)?;
        }
        map.end()
    }
}
