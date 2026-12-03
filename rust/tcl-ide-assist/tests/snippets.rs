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

//! Completion results for snippet authoring contexts.

use tcl_ide_assist::completion::{CompletionItem, CompletionKind};
use tcl_ide_assist::snippets::{SnippetContext, snippet_completions};

fn ctx<'a>(partial: &'a str, vars: &'a [String]) -> SnippetContext<'a> {
    SnippetContext {
        profile: tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        indent_unit: "    ",
        variable_references: vars,
        partial,
        at_top_level: true,
        file_events: &[],
    }
}

/// An `f5-irules` context at the top level with the given declared
/// events.
fn irule_ctx<'a>(partial: &'a str, events: &'a [String]) -> SnippetContext<'a> {
    SnippetContext {
        profile: tcl_dialect::DialectProfile::irules(),
        indent_unit: "    ",
        variable_references: &[],
        partial,
        at_top_level: true,
        file_events: events,
    }
}

#[test]
fn emits_all_tcl_core_templates_with_no_prefix() {
    let items = snippet_completions(&ctx("", &[]));
    // The `tcl8.6` dialect sees every all-dialect template but none
    // of the `f5-irules`-only ones.
    let labels: Vec<_> = items.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Tcl Proc",
            "Namespace Eval",
            "Package Boilerplate",
            "OO Class",
            "If Else",
            "Foreach",
            "For Loop",
            "Switch",
            "Catch with Result",
            "Try Trap",
            "Dict For"
        ],
    );
    assert!(items.iter().all(|i| i.is_snippet));
    assert!(items.iter().all(|i| i.kind == CompletionKind::Snippet));
}

#[test]
fn filters_by_prefix() {
    let items = snippet_completions(&ctx("tcl-fo", &[]));
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(labels, vec!["Foreach", "For Loop"]);
}

#[test]
fn proc_snippet_uses_indent_and_tabstops() {
    let items = snippet_completions(&ctx("tcl-proc", &[]));
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].insert_text,
        "proc ${1:name} {${2:args}} {\n    $0\n}"
    );
    assert_eq!(items[0].filter_text.as_deref(), Some("tcl-proc"));
}

#[test]
fn foreach_offers_scope_var_choices() {
    let vars = vec!["$items".to_string(), "$list".to_string()];
    let items = snippet_completions(&ctx("tcl-foreach", &vars));
    // The list placeholder becomes a choice list of in-scope vars.
    assert!(items[0].insert_text.contains("${2|$items,$list|}"));
}

#[test]
fn irules_templates_hidden_outside_irules_dialect() {
    let items = snippet_completions(&ctx("irule", &[]));
    assert_eq!(items, [] as [CompletionItem; 0]);
}

#[test]
fn irules_templates_offered_in_irules_dialect() {
    let items = snippet_completions(&irule_ctx("irule", &[]));
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels,
        vec![
            "iRule RULE_INIT",
            "iRule HTTP_REQUEST",
            "iRule Redirect HTTPS",
            "iRule Collect/Release",
            "iRule Data Group Lookup",
        ]
    );
    assert_eq!(items[0].insert_text, "when RULE_INIT {\n    $0\n}");
}

#[test]
fn rule_init_declines_when_event_already_declared() {
    let events = vec!["RULE_INIT".to_string()];
    let items = snippet_completions(&irule_ctx("irule-rule-init", &events));
    assert_eq!(items, [] as [CompletionItem; 0]);
}

#[test]
fn http_request_templates_decline_when_event_present() {
    let events = vec!["HTTP_REQUEST".to_string()];
    // Filter to the iRules templates (the `irule-` prefix) so the
    // always-offered Tcl-core ones don't enter the comparison.
    let items = snippet_completions(&irule_ctx("irule", &events));
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    // Every template gated on HTTP_REQUEST drops out; RULE_INIT and
    // the HTTP_REQUEST_DATA half of collect/release remain.
    assert_eq!(labels, vec!["iRule RULE_INIT", "iRule Collect/Release"]);
    let collect = items
        .iter()
        .find(|i| i.label == "iRule Collect/Release")
        .unwrap();
    // Only the HTTP_REQUEST_DATA part survives.
    assert!(!collect.insert_text.contains("when HTTP_REQUEST {"));
    assert!(collect.insert_text.starts_with("when HTTP_REQUEST_DATA {"));
}

#[test]
fn irules_event_templates_require_top_level() {
    let events: Vec<String> = Vec::new();
    let nested = SnippetContext {
        profile: tcl_dialect::DialectProfile::irules(),
        indent_unit: "    ",
        variable_references: &[],
        partial: "irule",
        at_top_level: false,
        file_events: &events,
    };
    // Inside a `when` block none of the event templates are offered.
    assert_eq!(snippet_completions(&nested), [] as [CompletionItem; 0]);
}
