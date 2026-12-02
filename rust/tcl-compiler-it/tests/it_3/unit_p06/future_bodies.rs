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

//! Moved from `tcl-compiler/src/command_binding/future_bodies.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_names::variable::VariableExecutionFrame;
use tcl_registry::CommandRegistry;

#[test]
fn future_callback_invocations_do_not_become_reached_document_points() {
    crate::install_surfaces();
    let source = "proc helper mode {return $mode}; after 0 {helper $::runtime_mode}; set after YES";
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = CommandRegistry::build_default().project_for_profile(profile);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let offset = u32::try_from(source.find("helper $::").unwrap()).unwrap();
    assert_ne!(
        bindings
            .invocation_at_source("helper", offset)
            .runtime_reachability(),
        tcl_compiler::command_binding::SourceRuntimeReachability::Reached
    );
    let future = bindings.future_body_inventories();
    assert_eq!(future.len(), 1);
    assert_eq!(future[0].frame(), &VariableExecutionFrame::Global);
    assert_eq!(
        future[0].registration().offset,
        u32::try_from(source.find("after 0").unwrap()).unwrap()
    );
    assert!(future[0].invocations().iter().any(|(site, binding)| {
        *site == offset
            && (binding.unknown
                || binding.targets.iter().any(|target| {
                    target.kind == tcl_names::command::BindingKind::Proc
                        && target.command == "::helper"
                }))
    }));
}

#[test]
fn channel_and_tk_event_scripts_are_future_global_bodies() {
    crate::install_surfaces();
    // Item 169: `fileevent`, `chan event` and Tk `bind` scripts run later
    // in the global frame, like `after`. A variable trace callback is not
    // one: tclsh 8.6 runs it at the accessor's level plus one (item 159).
    for (source, expected) in [
        ("fileevent stdin readable {set ::got [gets stdin]}", 1),
        ("chan event stdin readable {set ::got [gets stdin]}", 1),
        ("package require Tk\nbind . <Key> {set ::got %K}", 1),
        ("after 0 {set ::got 1}", 1),
        ("proc cb args {}; trace add variable ::v write cb", 0),
    ] {
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
        let registry = CommandRegistry::build_default().project_for_profile(profile);
        let bindings = SourceCommandBindings::analyse_with_options(
            source,
            tcl_lexer::LexerConfig::from_grammar(profile.grammar),
            registry.facts(),
            tcl_compiler::command_binding::SourceAnalysisOptions {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                    mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        let future = bindings.future_body_inventories();
        assert_eq!(future.len(), expected, "{source:?}");
        assert!(
            future
                .iter()
                .all(|body| body.frame() == &VariableExecutionFrame::Global),
            "{source:?}"
        );
    }
}
