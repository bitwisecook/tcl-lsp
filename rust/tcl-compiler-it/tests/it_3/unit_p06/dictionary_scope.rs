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

//! Moved from `tcl-compiler/src/command_binding/dictionary_scope.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;

fn bindings(source: &str) -> SourceCommandBindings {
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let registry = context.commands();
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(
                tcl_dialect::TclVersion::V8_6,
            )),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                frame: tcl_registry::native_compilation::NativeCompilationFrame::ScriptCode,
                catch_depth: Some(0),
                loop_depth: 0,
            },
            ..SourceAnalysisOptions::default()
        },
    )
}

#[test]
fn actual_scope_writeback_retains_body_stored_value() {
    crate::install_surfaces();
    let source = "set d {k OLD}; dict update d k v {set v {rename set saved}}; list final";
    let bindings = bindings(source);
    let offset = u32::try_from(source.rfind("list final").unwrap()).unwrap();
    let resolved = bindings.invocation_at_source("list", offset);
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    assert_eq!(
        resolved
            .variable_context
            .literal_value("d", registry.facts()),
        Some("k {rename set saved}"),
        "{resolved:#?}"
    );
}

#[test]
fn invalid_scope_entry_does_not_enter_body() {
    crate::install_surfaces();
    let source = "dict update missing k v {rename set saved}; saved x 1";
    let bindings = bindings(source);
    let offset = u32::try_from(source.rfind("saved x").unwrap()).unwrap();
    assert!(
        bindings
            .invocation_at_source("saved", offset)
            .proved_execution_target()
            .is_none()
    );
}
