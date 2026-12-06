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

use super::*;
fn irule_snippet_labels(
    source: &str,
    line: u32,
    character: u32,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Vec<String> {
    let analysis = tcl_irules::analyser().analyse(source, dialect.name);
    let registry = irules_registry();
    completions(
        source,
        line,
        character,
        &analysis,
        Some(registry.facts()),
        None,
        dialect,
    )
    .into_iter()
    .filter(|item| item.label.starts_with("iRule"))
    .map(|item| item.label)
    .collect()
}
mod argument_values;
mod commands;
mod methods;
mod variables;

#[test]
fn irules_event_snippets_suppressed_inside_when_body() {
    crate::install_surfaces();
    // Cursor inside a `when HTTP_REQUEST { }` body → the top-level
    // guard suppresses every event template.
    let src = "when HTTP_REQUEST {\n    irule\n}\n";
    let labels = irule_snippet_labels(src, 1, 9, tcl_dialect::DialectProfile::irules());
    assert!(
        labels.is_empty(),
        "event templates must not offer inside a when block; got {labels:?}",
    );
}
#[test]
fn irules_event_snippets_surface_at_top_level() {
    crate::install_surfaces();
    // `irule` partial at a top-level command position in the iRules
    // dialect, including canonicalised legacy aliases, offers every
    // event template.
    for dialect in ["f5-irules", "irules", "tcl-irule"] {
        let labels = irule_snippet_labels(
            "irule",
            0,
            5,
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        );
        assert!(
            labels.iter().any(|l| l == "iRule RULE_INIT"),
            "{dialect}: expected RULE_INIT; got {labels:?}",
        );
        assert!(
            labels.iter().any(|l| l == "iRule HTTP_REQUEST"),
            "{dialect}: expected HTTP_REQUEST; got {labels:?}",
        );
    }
}
#[test]
fn irules_snippets_decline_for_already_declared_event() {
    crate::install_surfaces();
    // `when RULE_INIT { }` already declared → the RULE_INIT template
    // drops out, but other event templates remain.
    let src = "when RULE_INIT {\n}\nirule";
    let labels = irule_snippet_labels(src, 2, 5, tcl_dialect::DialectProfile::irules());
    assert!(
        !labels.iter().any(|l| l == "iRule RULE_INIT"),
        "RULE_INIT already declared, should decline; got {labels:?}",
    );
    assert!(
        labels.iter().any(|l| l == "iRule HTTP_REQUEST"),
        "HTTP_REQUEST not declared, should remain; got {labels:?}",
    );
}
#[test]
fn irules_snippets_hidden_in_plain_tcl_dialect() {
    crate::install_surfaces();
    // Same source, but the `tcl8.6` dialect carries no iRule
    // templates at all.
    let labels = irule_snippet_labels(
        "irule",
        0,
        5,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    assert!(labels.is_empty(), "got {labels:?}");
}
