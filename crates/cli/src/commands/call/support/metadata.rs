//! Ordered projections of the two actual call-introspection payloads.
//!
//! Registry selection and parameter descriptions remain their existing owners.
//! The existing InfoJson representation retains Source dictionary order until
//! the selected common Serde encoder; no second JSON representation or encoder
//! is introduced here.

use crate::shared::InfoJson;
use serde::{Serialize, Serializer, ser::SerializeMap};

impl Serialize for InfoJson {
    /// Forward existing ordered records to Serde's string/list/map primitives.
    /// Map entries are emitted in their stored order; no sorting, parsing,
    /// presentation policy or interpretation of string contents occurs here.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Str(value) => serializer.serialize_str(value),
            Self::Array(values) => values.serialize(serializer),
            Self::Object(entries) => {
                let mut object = serializer.serialize_map(Some(entries.len()))?;
                for (name, value) in entries {
                    object.serialize_entry(name, value)?;
                }
                object.end()
            }
        }
    }
}

/// Project the existing registry in Source owner/kind/members dictionary order.
/// The registry retains owner/member iteration and classification; nested rows
/// keep name/kind order. Every payload field is an existing string or list.
pub(super) fn list() -> InfoJson {
    InfoJson::Array(
        super::list_targets()
            .iter()
            .map(|target| {
                let members = target
                    .members
                    .iter()
                    .map(|member| {
                        InfoJson::Object(vec![
                            ("name".into(), InfoJson::Str(member.name.into())),
                            (
                                "kind".into(),
                                InfoJson::Str(super::call_member_kind(member.kind).into()),
                            ),
                        ])
                    })
                    .collect();
                InfoJson::Object(vec![
                    ("owner".into(), InfoJson::Str(target.owner.into())),
                    (
                        "kind".into(),
                        InfoJson::Str(if target.is_class { "class" } else { "function" }.into()),
                    ),
                    ("members".into(), InfoJson::Array(members)),
                ])
            })
            .collect(),
    )
}

/// Borrow the existing parameter owner's canonical four-field order.
/// Name, annotation, CLI classification and default strings are copied without
/// reclassification or conversion; parameter iteration remains unchanged.
pub(super) fn explain(rows: &[crate::call::cli_introspect::ParamInfo]) -> InfoJson {
    InfoJson::Array(
        rows.iter()
            .map(|row| {
                InfoJson::Object(
                    row.ordered_fields()
                        .into_iter()
                        .map(|(name, value)| (name.into(), InfoJson::Str(value.into())))
                        .collect(),
                )
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    /// Both formats preserve the registry's declared metadata order.
    #[test]
    fn call_metadata_text_matches_ordered_json() {
        let command = |args: &[&str]| {
            crate::run_command(
                &args
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect::<Vec<_>>(),
                false,
            )
        };
        let listed = command(&["call", "--list", "-f", "json"]);
        assert_eq!(listed.code, 0, "{}", listed.stderr);
        assert!(listed.stdout.starts_with("[\n  {\n    \"owner\":"));
        assert!(
            listed
                .stdout
                .contains("\"members\": [\n      {\n        \"name\":")
        );

        let explained = command(&[
            "call",
            "AspectsFactory.natal_aspects",
            "--explain",
            "-f",
            "json",
        ]);
        assert_eq!(explained.code, 0, "{}", explained.stderr);
        assert!(explained.stdout.starts_with("[\n  {\n    \"name\":"));
        let positions = ["name", "annotation", "cli", "default"].map(|name| {
            explained
                .stdout
                .find(&format!("\"{name}\":"))
                .expect("metadata key")
        });
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));

        let text = command(&[
            "call",
            "AspectsFactory.natal_aspects",
            "--explain",
            "-f",
            "text",
        ]);
        assert_eq!(text.code, 0, "{}", text.stderr);
        assert_eq!(text.stdout, explained.stdout);
        let list_text = command(&["call", "--list", "-f", "text"]);
        assert_eq!(list_text.code, 0, "{}", list_text.stderr);
        assert_eq!(list_text.stdout, listed.stdout);
    }
}
