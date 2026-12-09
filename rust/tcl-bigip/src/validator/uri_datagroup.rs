// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Path-only data-group evidence for URI component advice.

use std::collections::{HashMap, HashSet};

use tcl_irules::irules_executable_commands;
use tcl_registry::{CommandRegistry, InvocationWords, SubcommandResolution};

use super::{
    ConfigDiagnostic, ConfigDiagnosticSubject, DiagCode, DiagSeverity, ModelView,
    RuleDiagnosticSink, RuleDocuments, parse_keyed_block_entries,
};
use crate::model::DataGroupType;
use crate::parser::helpers::parse_property_occurrences;

pub(super) fn check(
    view: &ModelView<'_>,
    documents: &RuleDocuments<'_>,
    emit: &mut RuleDiagnosticSink<'_>,
) {
    let groups = path_groups(view);
    if !groups.values().any(|good| *good) {
        return;
    }
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    for (path, rule) in view.rules.iter() {
        let Some(ranges) = documents.ranges(rule) else {
            continue;
        };
        let commands = irules_executable_commands(&rule.source, registry);
        for command in &commands {
            let Some((getter, group, normalized)) =
                class_match(command, registry, documents.version)
            else {
                continue;
            };
            if groups.get(group) != Some(&true) {
                continue;
            }
            let Some(text) = rule
                .source
                .get(command.span.start() as usize..command.span.end() as usize)
            else {
                continue;
            };
            let mut positions = text.match_indices(getter);
            let Some((relative, _)) = positions.next() else {
                continue;
            };
            if positions.next().is_some() {
                continue;
            }
            let start = command.span.start() as usize + relative;
            let end = start + getter.len();
            // The nested getter must resolve as an executable command; an
            // inert substitution or shadowed command does not prove a URI.
            if !commands.iter().any(|nested| {
                registry
                    .get(&nested.command)
                    .zip(registry.get("HTTP::uri"))
                    .is_some_and(|(actual, expected)| std::ptr::eq(actual, expected))
                    && nested.span.start() as usize > start
                    && (nested.span.end() as usize) < end
                    && if normalized {
                        nested.args.as_slice() == ["-normalized"]
                    } else {
                        nested.args.is_empty()
                    }
            }) {
                continue;
            }
            let replacement = if normalized {
                "HTTP::path -normalized"
            } else {
                "HTTP::path"
            };
            emit(
                path,
                ConfigDiagnostic {
                    code: DiagCode::Irule3103.as_str().to_owned(),
                    message: format!(
                        "Every known key in '{group}' is a literal path prefix. For origin-form request targets, consider [{replacement}] instead of {getter} when only the path should be matched."
                    ),
                    severity: DiagSeverity::Hint,
                    subject: ConfigDiagnosticSubject::IRule,
                    range: ranges.range(start, start + getter.len()),
                },
            );
        }
    }
}

fn class_match<'a>(
    command: &'a tcl_irules::IrulesExecutableCommand,
    registry: &CommandRegistry,
    version: Option<&str>,
) -> Option<(&'a str, &'a str, bool)> {
    let [_, rest @ ..] = command.args.as_slice() else {
        return None;
    };
    let rest = match rest {
        // registry-axis-ok: irreducible — only the value-returning source form is in scope; until never
        [flag, rest @ ..] if flag == "-value" => rest,
        _ => rest,
    };
    let rest = match rest {
        // registry-axis-ok: irreducible — consume exactly one literal option terminator; until never
        [flag, rest @ ..] if flag == "--" => rest,
        _ => rest,
    };
    let [item, operator, group] = rest else {
        return None;
    };
    if operator != "starts_with" || !group.starts_with('/') || !simple(group) {
        return None;
    }
    let normalized = match item.as_str() {
        "[HTTP::uri]" => false,
        "[HTTP::uri -normalized]" => {
            let version = version?;
            if !["HTTP::uri", "HTTP::path"].iter().all(|name| {
                registry.get(name).is_some_and(|spec| {
                    spec.options.iter().any(|option| {
                        // registry-axis-ok: irreducible — look up this requested registry-declared flag's version; until never
                        option.name == "-normalized" && option.lifecycle.available_at(Some(version))
                    })
                })
            }) {
                return None;
            }
            true
        }
        _ => return None,
    };
    let arguments: Vec<_> = command.args.iter().map(String::as_str).collect();
    let resolved = registry
        .resolve_structured_invocation(
            InvocationWords::literals(&command.command, &arguments),
            registry.own_surface_query(),
        )
        .resolved()?;
    if resolved.canonical_command != registry.get("class")?.name {
        return None;
    }
    // registry-axis-ok: irreducible — select the registry-resolved match direction this check requires; until never
    if !matches!(resolved.subcommand, SubcommandResolution::Exact(subcommand) if subcommand.canonical_name == "match")
    {
        return None;
    }
    Some((item, group, normalized))
}

fn simple(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-._~".contains(&b))
}

fn path_groups<'a>(view: &ModelView<'a>) -> HashMap<&'a str, bool> {
    let mut groups = HashMap::new();
    for (_, entry) in view.generic_object_keys {
        if entry.module != "ltm"
            || !matches!(
                entry.object_type.as_str(),
                "data-group internal" | "data-group external"
            )
        {
            continue;
        }
        let good = view
            .data_groups
            .get(&entry.identifier)
            .is_some_and(|group| {
                if entry.object_type != "data-group internal"
                    || group.kind != DataGroupType::Internal
                    // registry-axis-ok: irreducible — a BIG-IP data-group type, not a Tcl command word; until never
                    || group.value_type != "string"
                    || group.records.is_empty()
                {
                    return false;
                }
                let mut seen = HashSet::new();
                if !group
                    .records
                    .iter()
                    .all(|key| key.starts_with('/') && simple(key) && seen.insert(key))
                {
                    return false;
                }
                let properties = parse_property_occurrences(&entry.body);
                if properties
                    .iter()
                    // registry-axis-ok: irreducible — count duplicate BIG-IP config type properties; until never
                    .filter(|property| property.key == "type")
                    .count()
                    != 1
                    || properties
                        .iter()
                        .filter(|property| property.key == "records")
                        .count()
                        != 1
                {
                    return false;
                }
                let Some(records) = properties
                    .into_iter()
                    .find(|property| property.key == "records")
                else {
                    return false;
                };
                let keys = parse_keyed_block_entries(&records.value);
                keys.len() == group.records.len()
                    && keys
                        .iter()
                        .zip(&group.records)
                        .all(|((key, _), expected)| key == expected)
            });
        groups
            .entry(entry.identifier.as_str())
            .and_modify(|value| *value = false)
            .or_insert(good);
    }
    groups
}

#[cfg(test)]
mod tests {
    use crate::validator::validate_bigip_source;
    use tcl_lexer::LineIndex;

    fn config(records: &str, command: &str) -> String {
        format!(
            "#TMSH-VERSION: 21.1.0.1\nltm data-group internal /Common/routes {{\n type string\n records {{\n{records}\n }}\n}}\nltm rule /Common/router {{\n when HTTP_REQUEST {{\n  if {{[{command}]}} {{ return }}\n }}\n}}\n"
        )
    }
    fn matches(source: &str) -> Vec<crate::validator::ConfigDiagnostic> {
        validate_bigip_source(source, "Common")
            .into_iter()
            .filter(|d| d.code == "IRULE3103")
            .collect()
    }
    #[test]
    fn proves_path_prefixes_and_points_at_the_getter() {
        for (getter, replacement) in [
            ("[HTTP::uri]", "HTTP::path"),
            ("[HTTP::uri -normalized]", "HTTP::path -normalized"),
        ] {
            let source = config(
                "  /api/ { data x }\n  /health { data y }",
                &format!("class match {getter} starts_with /Common/routes"),
            );
            let found = matches(&source);
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].message.contains(replacement));
            let span = found[0].range.to_span(&source, &LineIndex::new(&source));
            assert_eq!(&source[span.start() as usize..span.end() as usize], getter);
        }
    }
    #[test]
    fn abstains_on_unproven_or_ambiguous_sources() {
        let records = "  /api/ { data x }\n  /health { data y }";
        for command in [
            "class search /Common/routes starts_with [HTTP::uri]",
            "string match [HTTP::uri] starts_with /Common/routes",
            "class match [HTTP::uri] equals /Common/routes",
            "class match [HTTP::uri /new] starts_with /Common/routes",
            "class match [HTTP::uri] starts_with $group",
            "class match [HTTP::uri] starts_with routes",
            "class match [HTTP::uri] starts_with /Common/missing",
            "class match -- -- [HTTP::uri] starts_with /Common/routes",
            "class match [string tolower [HTTP::uri]] starts_with /Common/routes",
        ] {
            assert!(matches(&config(records, command)).is_empty(), "{command}");
        }
        let command = "class match [HTTP::uri] starts_with /Common/routes";
        for records in [
            "",
            "  /api/ { data x }\n  ?key= { data y }",
            "  /api?x { data x }",
            "  /api%2f { data x }",
            "  /api/ { data x }\n  /api/ { data y }",
        ] {
            assert!(matches(&config(records, command)).is_empty(), "{records}");
        }
        let source = config(records, command);
        assert!(matches(&source.replace("type string", "type ip")).is_empty());
        assert!(matches(&source.replace("type string", "type ip\n type string")).is_empty());
        assert!(
            matches(&source.replace("records {", "records { /other { } }\n records {")).is_empty()
        );
        assert!(matches(&source.replace("data-group internal", "data-group external")).is_empty());
        assert!(
            matches(&(source.clone() + "ltm data-group external /Common/routes { }\n")).is_empty()
        );
        let normalized = config(
            records,
            "class match [HTTP::uri -normalized] starts_with /Common/routes",
        );
        assert!(matches(&normalized.replace("21.1.0.1", "12.0.0")).is_empty());
        let late_header = &normalized;
        assert!(matches(&("\n".repeat(16) + late_header)).is_empty());
        assert!(matches(&normalized.replace("#TMSH-VERSION: 21.1.0.1\n", "")).is_empty());
    }
}
