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

//! Moved from `tcl-compiler/src/command_binding/command_observers.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceAnalysisOptions;
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_registry::native_compilation::NativeCompilationContext;
use tcl_registry::native_compilation::NativeCompilationMode;

fn analyse(source: &str) -> SourceCommandBindings {
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: NativeCompilationContext {
                mode: NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    )
}

fn original_length_at(bindings: &SourceCommandBindings, offset: usize) -> bool {
    bindings
        .invocation_at_source("llength", u32::try_from(offset).unwrap())
        .proved_handler_target()
        .is_some_and(|target| target.registry_backed && target.command == "::llength")
}

#[test]
fn installing_an_unknown_callback_preserves_unrelated_command_lookup() {
    crate::install_surfaces();
    let source =
        "proc observed args {}; trace add execution observed enter absentCallback; llength {a b}";
    let bindings = analyse(source);
    assert!(original_length_at(
        &bindings,
        source.find("llength").unwrap()
    ));
}

#[test]
fn a_closed_empty_callback_preserves_the_reached_command_world() {
    crate::install_surfaces();
    let source = "proc cb args {}; proc observed args {}; trace add execution observed enter cb; observed; llength {a b}";
    let bindings = analyse(source);
    assert!(original_length_at(
        &bindings,
        source.find("llength").unwrap()
    ));
}

#[test]
fn callback_mutation_occurs_after_original_argument_substitutions() {
    crate::install_surfaces();
    let source = "proc cb args {rename llength savedLength}; proc observed args {}; trace add execution observed enter cb; observed [llength {a b}]; llength {a b}";
    let bindings = analyse(source);
    let before = source.find("[llength").unwrap() + 1;
    let after = source.rfind("llength").unwrap();
    assert!(original_length_at(&bindings, before));
    assert!(!original_length_at(&bindings, after));
}

#[test]
fn removing_the_exact_registration_prevents_callback_effects() {
    crate::install_surfaces();
    let source = "proc observed args {}; trace add execution observed enter absentCallback; trace remove execution observed enter absentCallback; observed; llength {a b}";
    let bindings = analyse(source);
    assert!(original_length_at(
        &bindings,
        source.find("llength").unwrap()
    ));
}

#[test]
fn command_deletion_callback_errors_do_not_discard_the_mutation() {
    crate::install_surfaces();
    let source = "proc observed args {}; proc cb args {rename llength savedLength; error callback}; trace add command observed delete cb; rename observed {}; llength {a b}";
    let bindings = analyse(source);
    assert!(!original_length_at(
        &bindings,
        source.rfind("llength").unwrap()
    ));
}

#[test]
fn identical_trace_registrations_are_distinct_and_remove_retires_one() {
    crate::install_surfaces();
    let source = "set n 0; proc cb args {incr ::n}; proc observed {} {}; trace add execution observed enter cb; trace add execution observed enter cb; observed; trace remove execution observed enter cb; observed; list $n";
    let bindings = analyse(source);
    let result = bindings.invocation_at_source(
        "list",
        u32::try_from(source.rfind("list").unwrap()).unwrap(),
    );
    assert_eq!(
        result.evaluated_argument_values,
        vec![Some("3".to_owned())].into()
    );
}

#[test]
fn absent_traced_target_rejects_installation_before_later_dispatch() {
    crate::install_surfaces();
    let source = "trace add execution absentTarget enter absentCallback; llength {a b}";
    let bindings = analyse(source);
    let binding = bindings.invocation_at_source(
        "llength",
        u32::try_from(source.find("llength").unwrap()).unwrap(),
    );
    assert_eq!(
        binding.runtime_reachability(),
        tcl_compiler::command_binding::SourceRuntimeReachability::NotEntered
    );
}
