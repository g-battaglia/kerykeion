//! Catalog-owned leaf syntax admission before the existing command collectors.

use crate::call::cli_options::{CliOption, CliOptionKind};
use crate::{CliCommand, Outcome, PresentationProfile};

/// One declared option face, with its original diagnostic label and value kind.
struct OptionFace {
    name: String,
    label: String,
    kind: CliOptionKind,
}

/// Expand the existing paired-boolean declaration without duplicating metadata.
fn faces(option: CliOption) -> Vec<OptionFace> {
    let names = if option.is_paired_bool() {
        let positive = option.names()[0].split('/').next().unwrap();
        vec![
            positive.to_owned(),
            format!("--no-{}", positive.trim_start_matches("--")),
        ]
    } else {
        option
            .names()
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    };
    let label = names.join("/");
    names
        .into_iter()
        .map(|name| OptionFace {
            name,
            label: label.clone(),
            kind: option.kind(),
        })
        .collect()
}

/// Admit a scalar through the existing Python-compatible grammar and capacity.
/// String operands remain byte-for-byte unchanged; numeric values normalize for
/// the existing typed command collectors. No command or backend executes here.
fn scalar(
    command: CliCommand,
    face: &OptionFace,
    value: &str,
    profile: PresentationProfile,
) -> Result<String, Outcome> {
    let invalid = |kind| {
        crate::help::leaf_argument_error(
            command,
            &format!(
                "argument {}: invalid {kind} value: {}",
                face.label,
                crate::help::py_repr(value)
            ),
            profile,
        )
    };
    if face.name == "--max-aspects" {
        return crate::invocation_services::admit_integer(value).map_err(|error| {
            if crate::invocation_services::invalid_integer(&error) {
                invalid("int")
            } else {
                crate::help::fail_with(&error, false)
            }
        });
    }
    match face.kind {
        CliOptionKind::Integer => match crate::call::cli_introspect::parse_integer_checked(value) {
            Ok(value) => Ok(value.to_string()),
            Err(crate::call::cli_introspect::IntegerParseError::Capacity) => {
                Err(crate::help::leaf_argument_error(
                    command,
                    &format!(
                        "argument {}: integer outside native i64 capacity",
                        face.label
                    ),
                    profile,
                ))
            }
            Err(_) => Err(invalid("int")),
        },
        CliOptionKind::Float => crate::call::cli_introspect::parse_py_float(value)
            .map(|value| value.to_string())
            .ok_or_else(|| invalid("float")),
        _ => Ok(value.to_owned()),
    }
}

/// Normalize one declared leaf's argv before its existing execution collector.
///
/// Options use current signature order, unique long abbreviations, attached
/// values and original help/error precedence. Required positionals precede the
/// final root-extra error. Parent extras retain their order. Input values are
/// strings; integer capacity is explicit, and float grammar reuses the neutral
/// parser. This function performs no filesystem, model or astronomical work.
pub(super) fn collect(
    command: CliCommand,
    args: &[String],
    inherited: &[&str],
    profile: PresentationProfile,
) -> Result<Vec<String>, Outcome> {
    let signature = crate::call::cli_signatures::command_signature(command);
    let mut options = vec![
        OptionFace {
            name: "-h".into(),
            label: "-h/--help".into(),
            kind: CliOptionKind::Boolean,
        },
        OptionFace {
            name: "--help".into(),
            label: "-h/--help".into(),
            kind: CliOptionKind::Boolean,
        },
    ];
    for param in signature.params {
        options.extend(faces(param.option));
    }
    if signature.takes_render_flags {
        for flag in crate::call::cli_signatures::RENDER_FLAGS {
            options.extend(faces(flag.option));
        }
    }
    if signature.takes_envelope {
        options.extend(faces(CliOption::EnvelopeFlag));
    }
    for flag in signature.local_flags {
        for name in flag.names {
            options.push(OptionFace {
                name: (*name).into(),
                label: flag.names.join("/"),
                kind: CliOptionKind::Boolean,
            });
        }
    }
    let mut normalized = Vec::new();
    let mut extras = inherited
        .iter()
        .map(|v| (*v).to_owned())
        .collect::<Vec<_>>();
    let mut positional = 0;
    let mut positional_values = Vec::new();
    let mut literal = false;
    let mut index = 0;
    while index < args.len() {
        let token = &args[index];
        if !literal && token == "--" {
            if signature.positionals.is_empty() {
                extras.extend(args[index..].iter().cloned());
                break;
            }
            literal = true;
            index += 1;
            continue;
        }
        let option_token = token
            .split_once('=')
            .map_or(token.as_str(), |(name, _)| name);
        if literal || !crate::dispatch::root_optional(option_token, profile) {
            if positional < signature.positionals.len() {
                positional_values.push(token.clone());
                positional += 1;
            } else {
                extras.push(token.clone());
            }
            index += 1;
            continue;
        }
        let (name, inline) = token
            .split_once('=')
            .map_or((token.as_str(), None), |(name, value)| (name, Some(value)));
        let mut matches = options
            .iter()
            .filter(|face| face.name == name)
            .collect::<Vec<_>>();
        if matches.is_empty() && name.starts_with("--") && name.len() > 2 {
            matches = options
                .iter()
                .filter(|face| face.name.starts_with(name))
                .collect();
        }
        let attached = if matches.is_empty() && !name.starts_with("--") && name.len() > 2 {
            options
                .iter()
                .find(|face| face.name.len() == 2 && name.starts_with(&face.name))
                .map(|face| (face, &token[2..]))
        } else {
            None
        };
        if let Some((first, tail)) = attached
            && first.kind == CliOptionKind::Boolean
            && !tail.starts_with('=')
        {
            let mut cluster = vec![(first, None)];
            let mut rest = tail;
            loop {
                let letter = rest.chars().next().unwrap();
                let next_name = format!("-{letter}");
                let Some(next) = options.iter().find(|face| face.name == next_name) else {
                    // Argparse only continues a short boolean cluster while the
                    // next face is declared; otherwise that face ignores its tail.
                    break;
                };
                rest = &rest[letter.len_utf8()..];
                if next.kind != CliOptionKind::Boolean {
                    let value = if rest.is_empty() {
                        if index + 1 == args.len()
                            || args[index + 1] == "--"
                            || crate::dispatch::root_optional(&args[index + 1], profile)
                        {
                            return Err(crate::help::leaf_argument_error(
                                command,
                                &format!("argument {}: expected one argument", next.label),
                                profile,
                            ));
                        }
                        index += 1;
                        args[index].as_str()
                    } else {
                        rest.strip_prefix('=').unwrap_or(rest)
                    };
                    cluster.push((next, Some(value)));
                    rest = "";
                    break;
                }
                cluster.push((next, None));
                if rest.is_empty() {
                    break;
                }
            }
            if rest.is_empty() {
                for (face, value) in cluster {
                    if face.name == "-h" {
                        return Err(Outcome::ok(
                            crate::help::leaf_help(command, profile),
                            String::new(),
                        ));
                    }
                    if let Some(value) = value {
                        normalized.push(format!(
                            "{}={}",
                            face.label
                                .split('/')
                                .find(|v| v.starts_with("--"))
                                .unwrap_or(&face.name),
                            scalar(command, face, value, profile)?
                        ));
                    } else {
                        normalized.push(face.name.clone());
                    }
                }
                index += 1;
                continue;
            }
            // A help action precedes an unknown trailing short face, just as
            // the original argparse action sequence. Other booleans retain the
            // explicit-tail diagnostic below.
            if first.name == "-h" {
                return Err(Outcome::ok(
                    crate::help::leaf_help(command, profile),
                    String::new(),
                ));
            }
        }
        if matches.len() > 1 {
            return Err(crate::help::leaf_argument_error(
                command,
                &format!(
                    "ambiguous option: {name} could match {}",
                    matches
                        .iter()
                        .map(|face| face.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                profile,
            ));
        }
        let Some((face, inline)) = matches
            .first()
            .map(|face| (*face, inline))
            .or_else(|| attached.map(|(face, value)| (face, Some(value))))
        else {
            extras.push(token.clone());
            index += 1;
            continue;
        };
        if face.kind == CliOptionKind::Boolean {
            if let Some(value) = inline {
                return Err(crate::help::leaf_argument_error(
                    command,
                    &format!(
                        "argument {}: ignored explicit argument {}",
                        face.label,
                        crate::help::py_repr(value)
                    ),
                    profile,
                ));
            }
            if face.name == "-h" || face.name == "--help" {
                return Err(Outcome::ok(
                    crate::help::leaf_help(command, profile),
                    String::new(),
                ));
            }
            normalized.push(face.name.clone());
        } else {
            let value = match inline {
                Some(value) => value,
                None => {
                    if index + 1 == args.len()
                        || args[index + 1] == "--"
                        || crate::dispatch::root_optional(&args[index + 1], profile)
                    {
                        return Err(crate::help::leaf_argument_error(
                            command,
                            &format!("argument {}: expected one argument", face.label),
                            profile,
                        ));
                    }
                    index += 1;
                    &args[index]
                }
            };
            let value = scalar(command, face, value, profile)?;
            // Existing collectors accept attached long values without reclassifying
            // a leading hyphen or an empty string as another option.
            normalized.push(format!(
                "{}={value}",
                face.label
                    .split('/')
                    .find(|name| name.starts_with("--"))
                    .unwrap_or(&face.name)
            ));
        }
        index += 1;
    }
    let missing = signature
        .positionals
        .iter()
        .skip(positional)
        .filter(|p| p.required)
        .map(|p| p.dest)
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return Err(crate::help::leaf_argument_error(
            command,
            &format!(
                "the following arguments are required: {}",
                missing.join(", ")
            ),
            profile,
        ));
    }
    if !extras.is_empty() {
        return Err(crate::help::root_extra_error(
            &extras.iter().map(String::as_str).collect::<Vec<_>>(),
            profile,
        ));
    }
    if !positional_values.is_empty() {
        normalized.push("--".into());
        normalized.extend(positional_values);
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalized_values_retain_string_bytes_and_share_numeric_grammar() {
        let args = ["--name=-Ada", "--lat= +١_٢.٥ ", "--seconds=١_٢", "-fjson"].map(str::to_owned);
        assert_eq!(
            collect(
                CliCommand::Natal,
                &args,
                &[],
                PresentationProfile::Python312
            )
            .unwrap(),
            ["--name=-Ada", "--lat=12.5", "--seconds=12", "--format=json"]
        );
        let args = ["--tz-str=Europe/Rome", "--no-online"].map(str::to_owned);
        assert_eq!(
            collect(
                CliCommand::Natal,
                &args,
                &[],
                PresentationProfile::Python312
            )
            .unwrap(),
            ["--tz=Europe/Rome", "--no-online"]
        );
    }

    #[test]
    fn short_cluster_requires_its_final_operand_before_help_runs() {
        let error = collect(
            CliCommand::Natal,
            &["-hf".into()],
            &[],
            PresentationProfile::Python312,
        )
        .unwrap_err();
        assert_eq!(error.code, crate::EXIT_USAGE);
        assert!(
            error
                .stderr
                .ends_with("argument -f/--format: expected one argument\n")
        );
        let help = collect(
            CliCommand::Natal,
            &["-hfjson".into()],
            &[],
            PresentationProfile::Python312,
        )
        .unwrap_err();
        assert_eq!(help.code, 0);
    }

    #[test]
    fn admitted_positionals_remain_literal_after_option_normalization() {
        let args = ["--", "--help"].map(str::to_owned);
        assert_eq!(
            collect(
                CliCommand::SubjectShow,
                &args,
                &[],
                PresentationProfile::Python312
            )
            .unwrap(),
            args
        );
        let args = ["profile", "-f", "json"].map(str::to_owned);
        assert_eq!(
            collect(
                CliCommand::SubjectShow,
                &args,
                &[],
                PresentationProfile::Python312
            )
            .unwrap(),
            ["--format=json", "--", "profile"]
        );
        let args = ["profile", "--", "--help"].map(str::to_owned);
        let error = collect(
            CliCommand::SubjectShow,
            &args,
            &[],
            PresentationProfile::Python312,
        )
        .unwrap_err();
        assert!(error.stderr.ends_with("unrecognized arguments: --help\n"));
    }
}
