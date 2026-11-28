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
use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_compiler::command_binding::compiler_inventory::SourceRuntimeReachability;
use tcl_compiler::command_binding::*;

#[test]
fn original_native_and_explicit_standalone_dispatch_keep_their_reached_purpose() {
    crate::install_surfaces();
    // naming.source.logical-original-operation-transfer
    // docs/design/analysis/name-resolution-proofs/logical-original-operation-transfer.md
    // Live VM capture checks the software owner; no external provider row is inferred.
    let environment = tcl_registry::model::ingress::resolve_known_environment("tcl8.6")
        .expect("known Native fixture provider");
    let profile = environment.analyser_profile();
    let context = environment.default_context_registry();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let (owner, entry) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let dialect = tcl_native_model::InvocationDialect::of_point(entry.execution_point.unwrap());
    let source = "list VALUE";
    let native = SourceCommandBindings::analyse_with_options(
        source,
        config,
        context.commands(),
        SourceAnalysisOptions {
            native_entry: Some(&entry),
            invocation_dialect: Some(dialect),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    )
    .invocation_at_source("", 0);
    assert_eq!(
        native.runtime_reachability(),
        SourceRuntimeReachability::Reached
    );
    assert!(native.logical_source_name_advice_input().is_none());
    assert!(native.original_recorded_head_name_input().is_some());
    assert!(native.proved_execution_target().is_some());
    assert!(native.proved_handler_target().is_some());
    let standalone = SourceCommandBindings::analyse(source, config, context.commands())
        .invocation_at_source("", 0);
    assert_eq!(
        standalone.runtime_reachability(),
        SourceRuntimeReachability::Reached
    );
    assert!(standalone.logical_source_name_advice_input().is_none());
    assert!(standalone.proved_execution_target().is_some());
    drop(owner);
}
