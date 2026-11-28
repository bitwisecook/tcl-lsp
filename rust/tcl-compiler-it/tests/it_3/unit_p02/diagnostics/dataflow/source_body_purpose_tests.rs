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

//! Moved from `tcl-compiler/src/analyser/diagnostics/dataflow/source_body_purpose_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_registry::{
    ArgRole, Arity, CommandRegistry, CommandSpec, InvocationArguments, ScriptTiming,
};

fn reference_only(_arguments: InvocationArguments<'_>) -> Vec<(u8, ScriptTiming)> {
    vec![(0, ScriptTiming::ReferenceOnly)]
}

#[test]
fn original_reference_only_body_cannot_supply_local_store_suppression() {
    crate::install_surfaces();
    // naming.source.original-script-region-purpose
    // docs/design/analysis/name-resolution-proofs/original-script-region-purpose.md
    // Diagnostic suppression capability; no executed store or child entry.
    // A body that only runs later in a reference-only role cannot be the
    // store that withdraws a read-before-set report; a run-now body can.
    let mut registry = CommandRegistry::build_default();
    for (name, timing) in [
        (
            "reference-script",
            Some(reference_only as tcl_registry::ScriptTimingResolver),
        ),
        ("run-script", None),
    ] {
        registry.insert(CommandSpec {
            name,
            arity: Arity::exact(1),
            arg_roles: &[(0, ArgRole::Body)],
            script_timing_resolver: timing,
            ..CommandSpec::DEFAULT
        });
    }
    let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    let context = Arc::new(
        tcl_registry::model::context_for_profile(profile).with_command_store(Arc::new(registry)),
    );
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input =
        tcl_compiler::analyser::ResolvedAnalysisInput::new(profile, profile, context, config);
    assert!(input.has_logical_source_name_context());
    for (source, expected_report) in [
        ("reference-script {set x 1; puts $x}", true),
        ("run-script {set x 1; puts $x}", false),
    ] {
        let source = format!("proc f {{}} {{{source}}}");
        let result = tcl_compiler::analyser::Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(&source, "tcl");
        assert_eq!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == tcl_core_types::DiagCode::W210),
            expected_report,
            "{source}: {:?}",
            result.diagnostics
        );
    }
}
