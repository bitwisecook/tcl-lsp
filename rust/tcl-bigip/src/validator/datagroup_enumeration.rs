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

//! Advice for materializing a known data group's names to perform a search.

use std::collections::{HashMap, HashSet};

use tcl_irules::{IrulesExecutableCommand, irules_executable_commands};
use tcl_registry::{CommandRegistry, InvocationWords, SubcommandResolution};

use super::{
    ConfigDiagnostic, ConfigDiagnosticSubject, DiagCode, DiagSeverity, ModelView,
    RuleDiagnosticSink, RuleDocuments,
};
use crate::model::DataGroupType;
use crate::parser::helpers::parse_property_occurrences;

pub(super) fn check(
    view: &ModelView<'_>,
    documents: &RuleDocuments<'_>,
    emit: &mut RuleDiagnosticSink<'_>,
) {
    let groups = known_string_groups(view);
    if !groups.values().any(|valid| *valid) {
        return;
    }
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    for (path, rule) in view.rules.iter() {
        let Some(ranges) = documents.ranges(rule) else {
            continue;
        };
        let commands = irules_executable_commands(&rule.source, registry);
        let by_span: HashMap<_, _> = commands
            .iter()
            .map(|command| ((command.span.start(), command.span.end()), command))
            .collect();
        for outer in &commands {
            let Some(list) = exact_search_list(outer, registry) else {
                continue;
            };
            if !list.starts_with('[') || !list.ends_with(']') {
                continue;
            }
            let Some(source_text) = rule
                .source
                .get(outer.span.start() as usize..outer.span.end() as usize)
            else {
                continue;
            };
            let mut occurrences = source_text.match_indices(list);
            let Some((offset, _)) = occurrences.next() else {
                continue;
            };
            if occurrences.next().is_some() {
                continue;
            }
            let start = outer.span.start() as usize + offset + 1;
            let end = start + list.len() - 2;
            let (Ok(start), Ok(end)) = (u32::try_from(start), u32::try_from(end)) else {
                continue;
            };
            let Some(inner) = by_span.get(&(start, end)) else {
                continue;
            };
            let Some(group) = class_names_group(inner, registry) else {
                continue;
            };
            if groups.get(group) != Some(&true) {
                continue;
            }
            emit(
                path,
                ConfigDiagnostic {
                    code: DiagCode::Bigip6045.as_str().to_owned(),
                    message: format!(
                        "This search first materializes the names of every record in '{group}'. Consider whether a direct data-group lookup can answer the question without constructing that list; preserve the index and matching semantics if they matter."
                    ),
                    severity: DiagSeverity::Hint,
                    subject: ConfigDiagnosticSubject::IRule,
                    range: ranges.range(start as usize, end as usize),
                },
            );
        }
    }
}

fn exact_search_list<'a>(
    command: &'a IrulesExecutableCommand,
    registry: &CommandRegistry,
) -> Option<&'a str> {
    let actual = registry.get(&command.command)?;
    let expected = registry.get("lsearch")?;
    if !std::ptr::eq(actual, expected) {
        return None;
    }
    // registry-axis-ok: irreducible — restrict this hint to the exact-search source form; until never
    let [flag, list, _pattern] = command.args.as_slice() else {
        return None;
    };
    // registry-axis-ok: irreducible — only this exact option form has been reviewed; until never
    if flag != "-exact" {
        return None;
    }
    Some(list)
}

fn class_names_group<'a>(
    command: &'a IrulesExecutableCommand,
    registry: &CommandRegistry,
) -> Option<&'a str> {
    let actual = registry.get(&command.command)?;
    if !std::ptr::eq(actual, registry.get("class")?) {
        return None;
    }
    let [_subcommand, group] = command.args.as_slice() else {
        return None;
    };
    if !group.starts_with('/')
        || !group
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-._~".contains(&b))
    {
        return None;
    }
    let words: Vec<_> = command.args.iter().map(String::as_str).collect();
    let resolved = registry
        .resolve_structured_invocation(
            InvocationWords::literals(&command.command, &words),
            registry.own_surface_query(),
        )
        .resolved()?;
    // registry-axis-ok: irreducible — select the registry-resolved names operation that constructs the list; until never
    if !matches!(resolved.subcommand, SubcommandResolution::Exact(sub) if sub.canonical_name == "names")
    {
        return None;
    }
    Some(group)
}

fn known_string_groups<'a>(view: &ModelView<'a>) -> HashMap<&'a str, bool> {
    let mut groups = HashMap::new();
    for (_, object) in view.generic_object_keys {
        if object.module != "ltm"
            || !matches!(
                object.object_type.as_str(),
                "data-group internal" | "data-group external"
            )
        {
            continue;
        }
        let valid = view
            .data_groups
            .get(&object.identifier)
            .is_some_and(|group| {
                if group.kind != DataGroupType::Internal
                    // registry-axis-ok: irreducible — string is a BIG-IP data-group value type, not a Tcl command; until never
                    || group.value_type != "string"
                    || group.records.is_empty()
                {
                    return false;
                }
                let mut keys = HashSet::new();
                if !group.records.iter().all(|key| keys.insert(key)) {
                    return false;
                }
                let properties = parse_property_occurrences(&object.body);
                properties
                    .iter()
                    // registry-axis-ok: irreducible — type is a BIG-IP config property; duplicates make the model ambiguous; until never
                    .filter(|property| property.key == "type")
                    .count()
                    == 1
                    && properties
                        .iter()
                        .filter(|property| property.key == "records")
                        .count()
                        == 1
                    && object.object_type == "data-group internal"
            });
        groups
            .entry(object.identifier.as_str())
            .and_modify(|existing| *existing = false)
            .or_insert(valid);
    }
    groups
}

#[cfg(test)]
mod tests {
    use crate::validator::validate_bigip_source;
    use tcl_lexer::LineIndex;

    fn config(group: &str, expr: &str) -> String {
        format!(
            "ltm data-group internal /Common/routes {{\n type string\n records {{\n  /foo {{ data one }}\n  /bar {{ data two }}\n }}\n}}\n{group}\nltm rule /Common/check {{\n when HTTP_REQUEST {{\n  if {{[{expr}] >= 0}} {{ return }}\n }}\n}}\n"
        )
    }
    fn findings(source: &str) -> Vec<crate::validator::ConfigDiagnostic> {
        validate_bigip_source(source, "Common")
            .into_iter()
            .filter(|finding| finding.code == "BIGIP6045")
            .collect()
    }
    #[test]
    fn reports_materialized_names_at_nested_command() {
        let source = config("", "lsearch -exact [class names /Common/routes] $item");
        let found = findings(&source);
        assert_eq!(found.len(), 1, "{found:?}");
        let span = found[0].range.to_span(&source, &LineIndex::new(&source));
        assert_eq!(
            &source[span.start() as usize..span.end() as usize],
            "class names /Common/routes"
        );
        assert!(found[0].message.contains("materializes"));
    }
    #[test]
    fn abstains_on_ambiguous_or_different_operations() {
        for expr in [
            "lsearch -glob [class names /Common/routes] $item",
            "lsearch -exact -all [class names /Common/routes] $item",
            "lsearch -exact [class get /Common/routes] $item",
            "lsearch -exact {[class names /Common/routes]} $item",
            "lsearch -exact [class names /Common/routes /foo*] $item",
            "lsearch -exact [class names $group] $item",
            "lsearch -exact [class names routes] $item",
            "lsearch -exact [class names /Common/missing] $item",
            "lsearch -exact prefix[class names /Common/routes] $item",
            "lsearch -exact [class names /Common/routes] {[class names /Common/routes]}",
        ] {
            assert!(findings(&config("", expr)).is_empty(), "{expr}");
        }
        let expr = "lsearch -exact [class names /Common/routes] $item";
        let source = config("", expr);
        assert!(findings(&source.replace("type string", "type ip")).is_empty());
        assert!(findings(&source.replace("data-group internal", "data-group external")).is_empty());
        assert!(findings(&source.replace("type string", "type ip\n type string")).is_empty());
        assert!(findings(&source.replace("/bar { data two }", "/foo { data two }")).is_empty());
        assert!(findings(&config("ltm data-group external /Common/routes { }", expr)).is_empty());
    }
}
