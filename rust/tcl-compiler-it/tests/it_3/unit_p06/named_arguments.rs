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

//! Moved from `tcl-compiler/src/command_binding/named_arguments.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

#[test]
fn original_named_namespace_helper_retains_counted_operand_input() {
    crate::install_surfaces();
    // Implementation contract: naming.compiler.original-named-operand-projection
    // docs/design/analysis/name-resolution-proofs/original-named-operand-projection.md
    for name in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(name).unwrap();
        let generation = tcl_registry::model::ingress::context_for_profile(profile);
        let registry = generation.commands();
        let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
        let source = r"namespace export p\uD800";
        let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
            source,
            config,
            registry.facts(),
            tcl_compiler::command_binding::SourceAnalysisOptions {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                    mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
                    ..tcl_compiler::environment_ingress::authoring_native_compilation()
                },
                ..Default::default()
            },
        );
        assert!(
            bindings.original_completed_command_world().is_some(),
            "{name}: independently completed selected helper preserves the root table"
        );
    }
}
