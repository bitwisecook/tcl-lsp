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

//! Moved from `tcl-compiler/src/command_binding/constructor_execution.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;
//
//
//
//

fn analyse(source: &str, profile: &str) -> SourceCommandBindings {
    let profile = tcl_dialect::DialectProfile::find(profile).unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    )
}

// Native proof: naming.tcloo.inherited-destructor-cleanup
// docs/design/analysis/name-resolution-proofs/inherited-destructor-cleanup.md
#[test]
fn inherited_constructor_failure_uses_inherited_destructor() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let source = "set ::side BEFORE; oo::class create B {constructor {} {error BOOM}; destructor {set ::side CLEAN}}; oo::class create C {superclass B}; catch {C create c1}; puts $::side; c1 absent";
        let bindings = analyse(source, profile);
        let read = u32::try_from(source.find("puts $::side").unwrap()).unwrap();
        assert_eq!(
            bindings
                .invocation_at_source("puts", read)
                .evaluated_argument_values
                .first()
                .and_then(Option::as_deref),
            Some("CLEAN"),
            "{profile}"
        );
        let missing = u32::try_from(source.find("c1 absent").unwrap()).unwrap();
        assert!(
            bindings
                .invocation_at_source("c1", missing)
                .proved_target()
                .is_none()
        );
    }
}

#[test]
fn original_constructor_failure_runs_destructor_and_retires_named_object() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        for body in ["set ::side CHANGED; error BOOM", "return -code 7 CUSTOM"] {
            let source = format!(
                "set ::side BEFORE; oo::class create C {{constructor args {{{body}}}; destructor {{set ::side DESTRUCTOR}}}}; catch {{C create c1}}; puts $::side; c1 absent"
            );
            let bindings = analyse(&source, profile);
            let read = u32::try_from(source.find("puts $::side").unwrap()).unwrap();
            let observed = bindings.invocation_at_source("puts", read);
            assert_eq!(
                observed
                    .evaluated_argument_values
                    .first()
                    .and_then(Option::as_deref),
                Some("DESTRUCTOR"),
                "{profile}: {source}"
            );
            let final_call = u32::try_from(source.find("c1 absent").unwrap()).unwrap();
            let missing = bindings.invocation_at_source("c1", final_call);
            assert!(missing.proved_target().is_none(), "{profile}: {source}");
            assert_eq!(
                missing.selected_slot_presence(),
                tcl_compiler::command_binding::SourceCommandSlotPresence::absent(),
                "{profile}: {source}"
            );
        }
    }
}

#[test]
fn original_constructor_native_formals_control_entry_and_cleanup() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        for (arguments, expected) in [("CHANGED", "CHANGED"), ("", "DESTRUCTOR")] {
            let source = format!(
                "set ::side BEFORE; oo::class create C {{constructor {{x}} {{set ::side $x}}; destructor {{set ::side DESTRUCTOR}}}}; catch {{C create c1 {arguments}}}; puts $::side"
            );
            let bindings = analyse(&source, profile);
            let read = u32::try_from(source.find("puts $::side").unwrap()).unwrap();
            let observed = bindings.invocation_at_source("puts", read);
            assert_eq!(
                observed
                    .evaluated_argument_values
                    .first()
                    .and_then(Option::as_deref),
                Some(expected),
                "{profile}: {source}"
            );
        }
    }
}

#[test]
fn empty_destructor_removes_previous_cleanup_body() {
    crate::install_surfaces();
    let source = "set ::side BEFORE; oo::class create C {constructor args {error BOOM}; destructor {set ::side DESTRUCTOR}; destructor {}}; catch {C create c1}; puts $::side";
    for profile in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let bindings = analyse(source, profile);
        let offset = u32::try_from(source.find("puts $::side").unwrap()).unwrap();
        assert_eq!(
            bindings
                .invocation_at_source("puts", offset)
                .evaluated_argument_values
                .first()
                .and_then(Option::as_deref),
            Some("BEFORE"),
            "{profile}"
        );
    }
}

// Native proof: naming.tcloo.inherited-constructor-provider
// docs/design/analysis/name-resolution-proofs/inherited-constructor-provider.md
#[test]
fn inherited_lifecycle_uses_declaring_provider_and_actual_receiver() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        for relation in ["superclass", "mixin"] {
            let source = format!(
                "set ::side BEFORE; oo::class create B {{constructor {{x}} {{set ::side $x}}; destructor {{set ::side CLEAN}}}}; oo::class create C {{{relation} B}}; set object [C create c1 AFTER]; puts $::side; $object missing"
            );
            let bindings = analyse(&source, profile);
            let factory = u32::try_from(source.find("C create c1").unwrap()).unwrap();
            let invocation = bindings.invocation_at_source("C", factory);
            let (provider, entry, _) = invocation
                .constructor_entry(
                    (&tcl_registry::CommandRegistry::build_default()
                        .project_for_profile(tcl_dialect::DialectProfile::find(profile).unwrap()))
                        .facts(),
                )
                .expect(&source);
            assert_eq!(provider.command, "::B", "{profile}: {source}");
            assert_eq!(
                entry.declaration().offset,
                u32::try_from(source.find("constructor {x}").unwrap()).unwrap()
            );
            let read = u32::try_from(source.find("puts $::side").unwrap()).unwrap();
            assert_eq!(
                bindings
                    .invocation_at_source("puts", read)
                    .evaluated_argument_values
                    .first()
                    .and_then(Option::as_deref),
                Some("AFTER"),
                "{profile}: {source}"
            );
        }
    }
}

#[test]
fn original_constructor_normal_completion_publishes_allocated_identity() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        for body in ["", "return IGNORED", "set ::side CHANGED; return IGNORED"] {
            let source = format!(
                "set ::side BEFORE; oo::class create C {{constructor args {{{body}}}; method ping {{}} {{}}}}; set object [C create c1 a b]; $object ping"
            );
            let bindings = analyse(&source, profile);
            let offset = u32::try_from(source.find("$object ping").unwrap()).unwrap();
            let dispatch = bindings.invocation_at_source("$object", offset);
            assert!(
                dispatch.named_object_instance_at_dispatch().is_some(),
                "{profile}: {source}"
            );
        }
    }
}

#[test]
fn empty_constructor_removes_previous_entry_without_parsing_formals() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        for declarations in [
            "constructor {{a b c}} {}",
            "constructor args {error PREVIOUS}; constructor {{a b c}} {}",
        ] {
            let source = format!(
                "oo::class create C {{{declarations}; method ping {{}} {{}}}}; set object [C create c1 one two]; $object ping"
            );
            let bindings = analyse(&source, profile);
            let offset = u32::try_from(source.find("$object ping").unwrap()).unwrap();
            assert!(
                bindings
                    .invocation_at_source("$object", offset)
                    .named_object_instance_at_dispatch()
                    .is_some(),
                "{profile}: {source}"
            );
        }
    }
}
