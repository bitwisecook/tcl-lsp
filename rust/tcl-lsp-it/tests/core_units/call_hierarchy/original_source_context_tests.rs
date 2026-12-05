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

use std::sync::Arc;
use tcl_diagnostics::analyser::Analyser;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_nav::call_hierarchy::{prepare, unresolved_outgoing_calls};
use tcl_model::input::ResolvedAnalysisInput;

fn analyse(
    source: &str,
    environment: &str,
    store: Arc<tcl_registry::CommandRegistry>,
) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
    let context = Arc::new(
        tcl_registry::model::ingress::static_context_for(environment).with_command_store(store),
    );
    Analyser::new()
        .with_resolved_input(ResolvedAnalysisInput::new(
            profile, profile, context, config,
        ))
        .analyse(source, profile.name)
}

fn store() -> Arc<tcl_registry::CommandRegistry> {
    let mut registry = tcl_registry::CommandRegistry::build_default();
    let surface = Some(tcl_dialect::model::SpecSurface::TCL90_PLUS);
    registry.insert(tcl_registry::CommandSpec {
        name: "source_dispatch",
        traits: tcl_registry::Traits::TCLOO_SELF_DISPATCH,
        surface,
        ..tcl_registry::CommandSpec::DEFAULT
    });
    Arc::new(registry)
}

fn heads(source: &str, analysis: &AnalysisResult) -> Vec<String> {
    let cursor = u32::try_from(source.find("method m").unwrap() + "method ".len()).unwrap();
    let Some(item) = prepare(source, 0, cursor, analysis).into_iter().next() else {
        return Vec::new();
    };
    unresolved_outgoing_calls(
        source,
        analysis.resolved_profile().unwrap(),
        &item,
        analysis,
    )
    .into_iter()
    .map(|call| call.name)
    .collect()
}

#[test]
fn original_method_hierarchy_uses_selected_helpers_and_same_source_frame() {
    super::super::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    let source = "oo::class create C {method m {} {source_dispatch; if 1 {puts x}; proc later {} {hidden}; missing}}";
    let store = store();
    let current = analyse(source, "tcl9.0", store.clone());
    let selected_heads = heads(source, &current);
    assert!(
        selected_heads.iter().any(|head| head == "puts")
            && selected_heads.iter().any(|head| head == "missing"),
        "{selected_heads:?}"
    );
    assert!(
        !selected_heads.iter().any(|head| head == "source_dispatch")
            && !selected_heads.iter().any(|head| head == "hidden"),
        "{selected_heads:?}"
    );
    let old = analyse(source, "tcl8.6", store);
    assert!(
        heads(source, &old)
            .iter()
            .any(|head| head == "source_dispatch")
    );
}

#[test]
fn original_method_hierarchy_keeps_replaced_helpers_unresolved_and_withdraws_stale_source() {
    super::super::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    let source = "proc source_dispatch args {}; oo::class create C {method m {} {source_dispatch}}";
    let current = analyse(source, "tcl9.0", store());
    assert!(
        heads(source, &current)
            .iter()
            .any(|head| head == "source_dispatch")
    );
}
