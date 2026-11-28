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

//! Moved from `tcl-compiler/src/command_binding/original_callback_lookup.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;
use tcl_registry::ScriptLookupScope;
use tcl_registry::native_compilation::NativeCompilationContext;
use tcl_registry::native_compilation::NativeCompilationMode;

fn bindings(
    source: &str,
    dialect: tcl_native_model::InvocationDialect,
    registry: &tcl_registry::CommandRegistry,
) -> SourceCommandBindings {
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        registry,
        SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    )
}

#[test]
fn original_callback_invocation_rows_retain_readonly_scope_lookup() {
    crate::install_surfaces();
    // Implementation contract: naming.callback.lookup-scope-owner (docs/design/analysis/name-resolution-proofs/callback-lookup-scope-owner.md).
    let result = tcl_compiler::analyser::Analyser::new()
        .analyse("lsort -command {::cmp fixed} {b a}", "tcl8.6");
    let callback = result
        .command_invocations
        .iter()
        .find(|invocation| invocation.callback_arity.is_some())
        .unwrap();
    assert_eq!(
        callback.original_name_input.as_ref().unwrap().bytes(),
        b"::cmp"
    );
    assert_eq!(callback.callback_baked_args, 1);
    assert_eq!(
        callback
            .original_lookup
            .as_ref()
            .unwrap()
            .callback_lookup_scope(),
        Some(ScriptLookupScope::InvokingFrame)
    );
    assert!(!callback.rename_safe);
}
