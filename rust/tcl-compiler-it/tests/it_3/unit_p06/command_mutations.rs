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

//! Moved from `tcl-compiler/src/command_binding/command_mutations.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceAnalysisOptions;
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::SourceInvocationBinding;
use tcl_registry::native_compilation::NativeCompilationContext;
use tcl_registry::native_compilation::NativeCompilationMode;
//
//
//
//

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

fn last_call(
    bindings: &SourceCommandBindings,
    source: &str,
    head: &str,
) -> SourceInvocationBinding {
    bindings.invocation_at_source(head, u32::try_from(source.rfind(head).unwrap()).unwrap())
}

#[test]
fn deletion_retires_the_captured_object_and_preserves_callback_replacement() {
    crate::install_surfaces();
    let source = "proc victim {} {return OLD}; victim; proc cb args {proc victim {} {return NEW}}; trace add command victim delete cb; rename victim {}; victim";
    let bindings = analyse(source);
    let before = bindings.invocation_at_source(
        "victim",
        u32::try_from(source.find("; victim;").unwrap() + 2).unwrap(),
    );
    let after = last_call(&bindings, source, "victim");
    let original = before.proved_handler_target().unwrap();
    let replacement = after.proved_handler_target().unwrap();
    assert_ne!(original.identity, replacement.identity);
    assert_ne!(
        original.implementation_allocation,
        replacement.implementation_allocation
    );
}

#[test]
fn replacement_has_an_independent_delete_registration() {
    crate::install_surfaces();
    let source = "proc victim {} {return OLD}; proc later args {rename llength savedLength}; proc cb args {proc victim {} {return NEW}; trace add command victim delete later}; trace add command victim delete cb; rename victim {}; llength {a}; rename victim {}; llength {a}";
    let bindings = analyse(source);
    let before = bindings.invocation_at_source(
        "llength",
        u32::try_from(source.find("; llength {a}").unwrap() + 2).unwrap(),
    );
    assert!(before.proved_handler_target().is_some());
    assert!(
        last_call(&bindings, source, "llength")
            .proved_handler_target()
            .is_none_or(|target| target.command != "::llength")
    );
}

#[test]
fn rename_publishes_the_captured_destination_before_callbacks() {
    crate::install_surfaces();
    let source = "proc victim {} {return OLD}; proc cb args {moved}; trace add command victim rename cb; rename victim moved; moved";
    let bindings = analyse(source);
    let callback = bindings.invocation_at_source(
        "moved",
        u32::try_from(source.find("{moved}").unwrap() + 1).unwrap(),
    );
    assert!(callback.proved_handler_target().is_some());
    assert!(
        last_call(&bindings, source, "moved")
            .proved_handler_target()
            .is_some()
    );
}

#[test]
fn rename_source_replacement_retires_both_captured_lookup_entries() {
    crate::install_surfaces();
    let source = "proc victim {} {return OLD}; proc cb args {proc victim {} {return NEW}}; trace add command victim rename cb; rename victim moved; moved";
    let bindings = analyse(source);
    assert!(
        last_call(&bindings, source, "moved")
            .proved_handler_target()
            .is_none()
    );
}

#[test]
fn existing_destination_rejects_rename_before_its_callback() {
    crate::install_surfaces();
    let source = "proc victim {} {}; proc moved {} {}; proc cb args {rename llength savedLength}; trace add command victim rename cb; catch {rename victim moved}; llength {a}";
    let bindings = analyse(source);
    assert!(
        last_call(&bindings, source, "llength")
            .proved_handler_target()
            .is_some()
    );
}

#[test]
fn repeated_factory_replacement_is_not_strongly_retired() {
    crate::install_surfaces();
    for source in [
        "proc install {} {proc victim {} {return NEW}}; install; install; install; proc cb args {install}; trace add command victim delete cb; rename victim {}; victim",
        "proc install {} {proc victim {} {return NEW}}; install; rename victim {}; install; rename victim {}; install; proc cb args {install}; trace add command victim delete cb; rename victim {}; victim",
    ] {
        let bindings = analyse(source);
        let replacement = last_call(&bindings, source, "victim");
        assert!(
            replacement.unknown || !replacement.targets.is_empty(),
            "{replacement:#?}"
        );
    }
}

#[test]
fn deletion_does_not_retire_a_replacement_moved_by_the_callback() {
    crate::install_surfaces();
    let source = "proc victim {} {return OLD}; proc cb args {proc victim {} {return NEW}; rename victim kept}; trace add command victim delete cb; rename victim {}; kept";
    let bindings = analyse(source);
    let binding = last_call(&bindings, source, "kept");
    assert!(
        binding.proved_handler_target().is_some(),
        "lookup_unknown={} absent={} targets={:?}",
        binding.unknown,
        binding.may_be_absent,
        binding.targets
    );
}
