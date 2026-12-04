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

//! Command and event metadata over the retained command registry.

use std::future::Future;
use std::sync::Arc;

use serde_json::{Value, json};
use tcl_registry::CommandRegistry;
use tcl_registry::model::ingress::{static_context_for, static_document_context_for};

/// Handle `tcl-lsp.describeIruleEvent`: deterministic registry metadata
/// for an iRules event.
/// `validCommandCount` counts every iRules command the registry permits in
/// the event. Registry loading is deferred until the event is recognised.
///
/// The answer describes the standalone iRules catalogue across releases.
pub async fn describe_irule_event(
    args: &[Value],
    registry: impl Future<Output = Arc<CommandRegistry>>,
) -> Value {
    let event = args
        .first()
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    let events = tcl_registry::events::EventRegistry::build();
    let known = !event.is_empty() && events.is_known(&event);
    let (count, sample) = if known {
        let registry = registry.await;
        let profiles = tcl_registry::profiles::ProfileRegistry::build();
        let names = registry.valid_irules_commands_for_event(&event, &events, &profiles, None);
        let count = names.len();
        let sample: Vec<String> = names.into_iter().take(80).map(str::to_owned).collect();
        (count, sample)
    } else {
        (0, Vec::new())
    };
    // Event completion detail yields a false deprecation flag. The release
    // lifecycle carries the BIG-IP deprecation fact separately.
    let deprecated = false;
    let lifecycle = if known {
        events.event_lifecycle(&event).map(|life| {
            json!({
                "axis": "BIG-IP",
                "introduced": life.introduced,
                "deprecated": life.deprecated,
                "retired": life.retired,
            })
        })
    } else {
        None
    };
    json!({
        "event": event,
        "known": known,
        "deprecated": deprecated,
        "deprecatedSource": "eventCompletionDetail",
        "lifecycle": lifecycle,
        "catalogue": "standaloneIrules",
        "validCommandCount": count,
        "sampleCommands": sample,
    })
}

/// Handle `tcl-lsp.describeIruleCommand`: registry metadata for an iRules
/// command (exact match, then case-insensitive).
#[must_use]
pub fn describe_irule_command(args: &[Value], registry: &CommandRegistry) -> Value {
    let name = args
        .first()
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let context = static_context_for("f5-irules");
    let resolved = context.context().resolve_spec_case_advice(registry, &name);
    match resolved {
        Some(spec) => json!({
            "found": true,
            "command": spec.name,
            "summary": spec.hover.as_ref().map(|hover| hover.summary.to_owned()),
        }),
        None => json!({ "found": false, "command": name }),
    }
}

/// Handle `tcl-lsp.listIruleEvents`: the sorted list of all registry
/// event names.
#[must_use]
pub fn list_irule_events() -> Value {
    let events = tcl_registry::events::EventRegistry::build();
    let mut names: Vec<&str> = events.all_event_names();
    names.sort_unstable();
    json!({ "events": names })
}

/// Handle `tcl-lsp.listSubcommands`: subcommand metadata for `command`
/// from the registry.
/// An unknown command (or one with no subcommands) yields an empty list.
#[must_use]
pub fn list_subcommands(args: &[Value], dialect: &str, registry: &CommandRegistry) -> Value {
    let name = args
        .first()
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned();
    // Resolve through the same dialect ingress as the retained registry.
    let mut subs: Vec<Value> = static_document_context_for(dialect)
        .resolve_spec(registry.facts(), &name)
        .map_or_default(|spec| {
            spec.subcommands
                .iter()
                .map(|sub| {
                    json!({
                        "name": sub.name,
                        "detail": sub.detail,
                        "synopsis": sub.synopsis,
                        "pure": sub.is_pure_at(
                            spec,
                            registry.profile().map(tcl_dialect::DialectProfile::surface_query).as_ref(),
                        ),
                        "mutator": sub.mutator,
                        // The registry tracks deprecation at command level,
                        // not per subcommand — report the shape with a
                        // conservative default.
                        "deprecated": false,
                    })
                })
                .collect()
        });
    subs.sort_by(|a, b| {
        a.get("name")
            .and_then(Value::as_str)
            .cmp(&b.get("name").and_then(Value::as_str))
    });
    json!({ "command": name, "subcommands": subs })
}

/// Handle `tcl-lsp.listKnownPackages` with the current empty-list response.
#[must_use]
pub fn list_known_packages() -> Value {
    json!({ "packages": Value::Array(vec![]) })
}

/// Handle `tcl-lsp.suggestPackagesForSymbol`.  Echoes the symbol and an
/// (empty, pending the package resolver) suggestion list.
#[must_use]
pub fn suggest_packages_for_symbol(args: &[Value]) -> Value {
    let symbol = args
        .first()
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned();
    json!({ "symbol": symbol, "suggestions": Value::Array(vec![]) })
}
