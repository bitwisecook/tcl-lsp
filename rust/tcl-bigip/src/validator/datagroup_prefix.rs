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

//! Version-scoped advice for proven order-sensitive class prefix searches.

use std::collections::{HashMap, HashSet};

use tcl_irules::{IrulesExecutableCommand, irules_executable_commands};
use tcl_registry::{CommandRegistry, InvocationWords, SubcommandResolution};
use tcl_syntax::expr::ast::BinOp;

use super::response_commitment::measured_profile;
use super::{
    ConfigDiagnostic, ConfigDiagnosticSubject, DiagCode, DiagSeverity, ModelView,
    RuleDiagnosticSink, RuleDocuments, parse_keyed_block_entries, parse_properties_with_spans,
    resolve_name,
};
use crate::model::DataGroupType;

pub(super) fn check(
    view: &ModelView<'_>,
    documents: &RuleDocuments<'_>,
    emit: &mut RuleDiagnosticSink<'_>,
) {
    let groups = record_values(view);
    if groups.is_empty() {
        return;
    }
    let attached: HashSet<_> = view
        .virtual_servers
        .iter()
        .filter(|(_, server)| measured_profile(view, server) && server.rules.operator.is_none())
        .flat_map(|(_, server)| server.rules.paths())
        .filter_map(|attachment| resolve_name(&attachment, &view.rules, view.default_partition))
        .collect();

    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    for (path, rule) in view.rules.iter() {
        if !attached.contains(path) {
            continue;
        }
        let Some(ranges) = documents.ranges(rule) else {
            continue;
        };
        for command in irules_executable_commands(&rule.source, registry) {
            let Some((group, prefix)) = prefix_search(&command, registry) else {
                continue;
            };
            let Some(Some(records)) = groups.get(group) else {
                continue;
            };
            let Some((first, second)) = conflicting_keys(records, prefix) else {
                continue;
            };
            emit(
                path,
                ConfigDiagnostic {
                    code: DiagCode::Bigip6043.as_str().to_owned(),
                    message: format!(
                        "On BIG-IP 21.1.0.1, this class search uses '{prefix}' as a prefix of keys in '{group}'. The keys '{first}' and '{second}' have different values, so record order can change the result. If the intended policy is the longest key that prefixes the item, use 'class match -value {prefix} starts_with {group}'."
                    ),
                    severity: DiagSeverity::Hint,
                    subject: ConfigDiagnosticSubject::IRule,
                    range: ranges.range(command.span.start() as usize, command.span.end() as usize),
                },
            );
        }
    }
}

fn prefix_search<'a>(
    command: &'a IrulesExecutableCommand,
    registry: &CommandRegistry,
) -> Option<(&'a str, &'a str)> {
    if command.event.as_deref() != Some("HTTP_REQUEST") {
        return None;
    }
    let [_, flag, operands @ ..] = command.args.as_slice() else {
        return None;
    };
    // registry-axis-ok: options — restrict advice to the measured value-returning form; until option effects describe class results
    if flag != "-value" {
        return None;
    }
    let operands = if let [end, remaining @ ..] = operands
        // registry-axis-ok: irreducible — accept one terminator in the measured form; until never
        && end == "--"
    {
        remaining
    } else {
        operands
    };
    let [group, operator, prefix] = operands else {
        return None;
    };
    if operator != BinOp::StartsWith.as_str() || !literal_path(group) || !literal_path(prefix) {
        return None;
    }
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
    if !matches!(
        resolved.subcommand,
        // registry-axis-ok: irreducible — select the registry-resolved search direction for the measured behavior; until never
        SubcommandResolution::Exact(subcommand) if subcommand.canonical_name == "search"
    ) {
        return None;
    }
    Some((group, prefix))
}

type GroupRecords = Vec<(String, String)>;

fn record_values<'a>(view: &ModelView<'a>) -> HashMap<&'a str, Option<GroupRecords>> {
    let mut groups = HashMap::new();
    for (_, entry) in view.generic_object_keys {
        if entry.module != "ltm" || entry.object_type != "data-group internal" {
            continue;
        }
        let Some(group) = view.data_groups.get(&entry.identifier) else {
            continue;
        };
        // registry-axis-ok: irreducible — string is a BIG-IP data-group value type, not a Tcl command word; until never
        if group.kind != DataGroupType::Internal || group.value_type != "string" {
            continue;
        }
        groups
            .entry(entry.identifier.as_str())
            .and_modify(|records| *records = None)
            .or_insert_with(|| read_records(&entry.body, &group.records));
    }
    groups
}

fn read_records(body: &str, expected_keys: &[String]) -> Option<GroupRecords> {
    let (_, records) = parse_properties_with_spans(body)
        .into_iter()
        .find(|(name, _)| name == "records")?;
    let entries = parse_keyed_block_entries(&records.value);
    if entries.len() < 2 || entries.len() != expected_keys.len() {
        return None;
    }
    let mut seen = HashSet::new();
    let mut records = Vec::new();
    for ((key, record_body), expected_key) in entries.into_iter().zip(expected_keys) {
        if &key != expected_key || !literal_path(&key) || !seen.insert(key.clone()) {
            return None;
        }
        let mut property = record_body.split_ascii_whitespace();
        let (Some("data"), Some(value), None) = (property.next(), property.next(), property.next())
        else {
            return None;
        };
        if !simple_value(value) {
            return None;
        }
        records.push((key, value.to_owned()));
    }
    Some(records)
}

fn literal_path(text: &str) -> bool {
    text.starts_with('/') && simple_value(text)
}

fn simple_value(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte))
}

fn conflicting_keys<'a>(
    records: &'a [(String, String)],
    prefix: &str,
) -> Option<(&'a str, &'a str)> {
    let matching = records.iter().filter(|(key, _)| key.starts_with(prefix));
    let (first, value) = matching.clone().min_by(|(a, _), (b, _)| a.cmp(b))?;
    let (second, _) = matching
        .filter(|(_, other)| other != value)
        .min_by(|(a, _), (b, _)| a.cmp(b))?;
    Some((first, second))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validator::validate_bigip_source;
    use tcl_lexer::LineIndex;

    const SHORT: &str = "/probe/ { data short }";
    const LONG: &str = "/probe/detail/ { data long }";
    const SEARCH: &str = "class search -value /Common/routes starts_with /probe/";

    fn config(first: &str, second: &str, command: &str) -> String {
        format!(
            "#TMSH-VERSION: 21.1.0.1
ltm data-group internal /Common/routes {{
    type string
    records {{
        {first}
        {second}
    }}
}}
ltm rule /Common/read {{
    when HTTP_REQUEST {{
        set result [{command}]
    }}
}}
ltm virtual /Common/router {{
    ip-protocol tcp
    profiles {{ /Common/http {{ }} /Common/tcp {{ }} }}
    rules {{ /Common/read }}
}}
"
        )
    }

    fn advice(source: &str) -> Vec<ConfigDiagnostic> {
        validate_bigip_source(source, "Common")
            .into_iter()
            .filter(|finding| finding.code == DiagCode::Bigip6043.as_str())
            .collect()
    }

    #[test]
    fn datagroup_prefix_advice_reports_both_witness_keys_in_both_orders() {
        for (first, second) in [(SHORT, LONG), (LONG, SHORT)] {
            let source = config(first, second, SEARCH);
            let [finding] = advice(&source)
                .try_into()
                .expect("one order-sensitive search");
            assert_eq!(finding.severity, DiagSeverity::Hint);
            assert!(finding.message.contains("'/probe/' and '/probe/detail/'"));
            assert!(finding.message.contains("If the intended policy"));
            let lines = LineIndex::new(&source);
            let span = finding.range.to_span(&source, &lines);
            assert_eq!(&source[span.start() as usize..span.end() as usize], SEARCH);
            assert!(
                !validate_bigip_source(&source, "Common")
                    .iter()
                    .any(|item| item.code == "BIGIP6001"),
                "the operand /probe/ is not a data-group reference"
            );
        }
    }

    #[test]
    fn datagroup_prefix_advice_abstains_without_known_distinct_results() {
        for command in [
            "class match -value /probe/ starts_with /Common/routes",
            "class search -value /Common/routes starts_with /probe/detail/item",
            "class search -value /Common/routes starts_with /control",
            "class search -value /Common/routes starts_with [HTTP::path]",
            "class search -all -value /Common/routes starts_with /probe/",
            "class search /Common/routes starts_with /probe/",
        ] {
            assert!(
                advice(&config(SHORT, LONG, command)).is_empty(),
                "{command}"
            );
        }
        assert!(advice(&config(SHORT, "/probe/detail/ { data short }", SEARCH)).is_empty());
        assert!(advice(&config(SHORT, LONG, SEARCH).replace("21.1.0.1", "21.1.0.0")).is_empty());
        assert!(
            advice(&config(SHORT, LONG, SEARCH).replace("rules { /Common/read }", "rules { }"))
                .is_empty()
        );
        let different_type = config(SHORT, LONG, SEARCH).replace("type string", "type ip");
        assert!(advice(&different_type).is_empty());
        let ambiguous = config(SHORT, LONG, SEARCH)
            + "ltm data-group internal /Common/routes {\n type string\n}\n";
        assert!(advice(&ambiguous).is_empty());
    }

    #[test]
    fn datagroup_search_reference_is_the_first_operand() {
        let command = "class search -value /Common/missing starts_with /probe/";
        let source = config(SHORT, LONG, command);
        let findings = validate_bigip_source(&source, "Common");
        assert!(
            findings.iter().any(|finding| finding.code == "BIGIP6001"
                && finding.message.contains("/Common/missing")),
            "{findings:?}"
        );
        assert!(
            !findings
                .iter()
                .any(|finding| finding.code == "BIGIP6001" && finding.message.contains("/probe/")),
            "{findings:?}"
        );
    }
}
