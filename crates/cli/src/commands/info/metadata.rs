//! Ordered metadata for the five information commands.

use crate::InfoJson;
use crate::call::cli_info::{
    houses_info, methods_info, points_info, resolve_literal_name, stars_info,
};
use crate::call::cli_literals::LITERAL_TABLES;
use kerykeion_core::Result;

pub(super) enum InfoArgs<'a> {
    Literals(Option<&'a str>),
    Points,
    Stars,
    Houses,
    Methods,
}

fn strings(values: impl IntoIterator<Item = String>) -> InfoJson {
    InfoJson::Array(values.into_iter().map(InfoJson::Str).collect())
}

pub(super) fn run(args: InfoArgs<'_>) -> Result<InfoJson> {
    let entries = match args {
        InfoArgs::Literals(name) => {
            let selected = match name {
                Some(name) => {
                    let names: Vec<_> = LITERAL_TABLES.iter().map(|(key, _)| *key).collect();
                    Some(resolve_literal_name(name, &names)?)
                }
                None => None,
            };
            LITERAL_TABLES
                .iter()
                .filter(|(key, _)| selected.is_none_or(|name| name == *key))
                .map(|(key, values)| ((*key).into(), strings(values.iter().map(|s| (*s).into()))))
                .collect()
        }
        InfoArgs::Points => points_info()
            .into_iter()
            .map(|preset| (preset.name.into(), strings(preset.members)))
            .collect(),
        InfoArgs::Stars => stars_info()
            .into_iter()
            .map(|preset| (preset.name.into(), strings(preset.members)))
            .collect(),
        InfoArgs::Houses => {
            let (letters, names) = houses_info();
            vec![
                ("letters".into(), strings(letters)),
                (
                    "names".into(),
                    InfoJson::Object(
                        names
                            .into_iter()
                            .map(|(name, letter)| (name, InfoJson::Str(letter)))
                            .collect(),
                    ),
                ),
            ]
        }
        InfoArgs::Methods => methods_info()
            .into_iter()
            .map(|(name, values)| (name.into(), strings(values)))
            .collect(),
    };
    Ok(InfoJson::Object(entries))
}
