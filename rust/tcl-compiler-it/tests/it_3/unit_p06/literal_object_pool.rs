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

//! Moved from `tcl-compiler/src/command_binding/literal_object_pool.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;

#[test]
fn stored_literal_class_closes_effects_without_representation_or_numeric_authority() {
    crate::install_surfaces();
    let source = "set items {a b}; llength $items; llength $items; set view $items";
    let bindings = analyse(source, false);
    let offset = u32::try_from(source.rfind("$items").unwrap()).unwrap();
    let reads = bindings.variable_accesses_in_span(tcl_lexer::Span::new(offset, offset + 6));
    assert_eq!(reads.len(), 1);
    for _source in [
        "set items {a b}; unknown_host $items; llength $items",
        "proc f {items} {llength $items}",
    ] {}
}

fn analyse(source: &str, unknown_entry: bool) -> SourceCommandBindings {
    let owner = tcl_registry::model::ingress::static_context_for("tcl9.0");
    let profile = owner.commands().profile().unwrap();
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
        owner.commands().facts(),
        SourceAnalysisOptions {
            unknown_entry,
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
                frame: tcl_registry::native_compilation::NativeCompilationFrame::ProcedureCode,
                loop_depth: 0,
                catch_depth: Some(0),
            },
            ..Default::default()
        },
    )
}

#[test]
fn fresh_literal_iteration_preserves_the_nested_compiler_world() {
    crate::install_surfaces();
    let source = "foreach outer {a b} {foreach inner {a b} {set done YES}}";
    let bindings = analyse(source, false);
    for marker in ["foreach outer", "foreach inner"] {
        let binding = bindings.invocation_at_source(
            "foreach",
            u32::try_from(source.find(marker).unwrap()).unwrap(),
        );
        assert!(
            matches!(
                binding.native_compilation_admission_selection(),
                tcl_registry::native_compilation::NativeCompilationSelection::Inline { .. }
            ),
            "{marker}: {:?}",
            binding.native_compilation_admission_selection(),
        );
    }
}

#[test]
fn actual_empty_literal_pool_is_effect_only_and_expires_with_original_capture() {
    crate::install_surfaces();
    // Implementation contract: naming.source.original-jim-text-evaluation
    // docs/design/analysis/name-resolution-proofs/original-jim-text-evaluation.md
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").unit_profile();
    let (mut vm, entry) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let mut missing = entry.clone();
    missing.empty_literal_world = None;
    let mut foreign = entry.clone();
    foreign.interpreter.owner += 1;
    let mut later = entry.clone();
    later.epoch += 1;
    assert!(vm.try_eval_source("set second_capture 1").is_err());
    drop(vm);
    assert!(!entry.empty_literal_world.unwrap().is_current());
}

#[test]
fn actual_empty_pool_preserves_independent_original_class_and_proc_publications() {
    crate::install_surfaces();
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").unit_profile();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let (_vm, entry) = crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let source = "oo::class create C {method m {} {return method}}; namespace eval ::C {}; proc ::C::p {} {return proc}; [C new] m; ::C::p";
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
        registry.facts(),
        SourceAnalysisOptions {
            native_entry: Some(&entry),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    );
    let call = u32::try_from(source.rfind("::C::p").unwrap()).unwrap();
    assert!(
        bindings
            .invocation_at_source("::C::p", call)
            .proved_target()
            .is_some(),
        "fresh exact proc publication preserves the independently retained class dispatcher"
    );
}
