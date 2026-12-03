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

//! Moved from `tcl-compiler/src/command_binding/variable_outputs.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;

use tcl_compiler::var_resolve::ContentsPresence;

use tcl_compiler::var_resolve::RootContentsKind;

use tcl_registry::CommandRegistry;

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;

fn after(source: &str, name: &str) -> (SourceCommandBindings, Arc<CommandRegistry>, u32) {
    let registry =
        Arc::clone(tcl_registry::model::ingress::static_context_for("tcl8.6").commands());
    let options = SourceAnalysisOptions {
        invocation_dialect: registry
            .profile()
            .map(tcl_native_model::InvocationDialect::of_profile),
        native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
            mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
            ..Default::default()
        },
        ..Default::default()
    };
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
        registry.facts(),
        options,
    );
    (
        bindings,
        registry,
        u32::try_from(source.rfind(name).unwrap()).unwrap(),
    )
}

#[test]
fn matched_native_outputs_establish_only_closed_physical_stores() {
    crate::install_surfaces();
    for source in [
        "proc f {} {scan 42 %d n; puts $n}",
        "proc f {} {regexp -nocase x X n; puts $n}",
    ] {
        let (bindings, registry, offset) = after(source, "puts");
        let point = bindings.invocation_at_source("puts", offset);
        let target = tcl_compiler::var_resolve::resolve_literal_access(
            "n",
            &point.variable_context,
            false,
            registry.facts(),
            tcl_registry::TraceOperation::Read,
        );
        assert_eq!(
            point.variable_context.contents_presence(&target),
            ContentsPresence::Defined,
            "{source}"
        );
        assert!(matches!(
            point.variable_context.contents_origin(&target),
            tcl_compiler::var_resolve::ContentsOrigin::WrittenAt(_)
        ));
    }
}

#[test]
fn unknown_input_keeps_a_bounded_output_possibly_missing() {
    crate::install_surfaces();
    let source = "proc f {input} {scan $input %d n; puts $n}";
    let (bindings, registry, offset) = after(source, "puts");
    let point = bindings.invocation_at_source("puts", offset);
    let target = tcl_compiler::var_resolve::resolve_literal_access(
        "n",
        &point.variable_context,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Read,
    );
    assert_eq!(
        point.variable_context.closed_contents_presence(&target),
        Some(ContentsPresence::DefinedOrUndefined),
        "target={target:?}, dynamic={}, world={:?}, presence={:?}, origin={:?}",
        point.variable_context.dynamic_bindings,
        point.variable_context.contents_world,
        point.variable_context.contents_presence(&target),
        point.variable_context.contents_origin(&target),
    );
    assert_eq!(
        point.variable_context.contents_presence(&target),
        ContentsPresence::Unknown
    );
    assert!(
        !point
            .variable_context
            .read_produces_value(&target, registry.facts())
    );
}

#[test]
fn failed_later_output_preserves_earlier_store_and_existing_array() {
    crate::install_surfaces();
    let source = "proc f {} {array set b {old OLD}; catch {scan {42 43} {%d %d} a b}; puts $a; array size b}";
    let (bindings, registry, offset) = after(source, "puts");
    let point = bindings.invocation_at_source("puts", offset);
    let a = tcl_compiler::var_resolve::resolve_literal_access(
        "a",
        &point.variable_context,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Read,
    );
    assert_eq!(
        point.variable_context.contents_presence(&a),
        ContentsPresence::Defined
    );
    let b = tcl_compiler::var_resolve::resolve_literal_place(
        "b",
        &point.variable_context,
        false,
        registry.facts(),
    );
    assert_eq!(
        point.variable_context.root_contents_kind(&b),
        Some(RootContentsKind::Array)
    );
}
