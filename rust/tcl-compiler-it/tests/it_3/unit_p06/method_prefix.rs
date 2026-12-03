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

//! Moved from `tcl-compiler/src/command_binding/method_prefix.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::*;

fn captured(source: &str) -> Vec<SourceCapturedMethodPrefix> {
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").unit_profile();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    );
    let offset = u32::try_from(source.find("after 0").unwrap()).unwrap();
    let binding = bindings.invocation_at_source("after", offset);
    binding
        .captured_method_prefix_arguments()
        .map(|(argument, prefix)| {
            assert_eq!(argument, 1);
            prefix.clone()
        })
        .collect()
}

#[test]
fn reached_stored_prefix_retains_the_actual_receiver_and_original_selector() {
    crate::install_surfaces();
    let source = "oo::class create C {method tick {} {return OK}; method setup {} {set cb [list [self] tick]; after 0 $cb}}; C create obj; obj setup";
    let prefixes = captured(source);
    assert_eq!(prefixes.len(), 1);
    let prefix = &prefixes[0];
    assert_eq!(prefix.method_entry().name(), "tick");
    assert_eq!(
        prefix.method_entry().body().text.try_text().unwrap(),
        "return OK"
    );
    assert_eq!(
        prefix.selector().source().span.start(),
        u32::try_from(source.find("tick];").unwrap()).unwrap()
    );
    assert_eq!(
        prefix.capture_site().offset,
        u32::try_from(source.find("list [self]").unwrap()).unwrap()
    );
    assert_eq!(
        prefix.receiver().allocation().site.offset,
        u32::try_from(source.find("C create obj").unwrap()).unwrap()
    );
}

#[test]
fn deferred_receiver_or_changed_prefix_dependencies_supply_no_registration_receipt() {
    crate::install_surfaces();
    // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
    for source in [
        "oo::class create C {method tick {} {}; method setup {} {set cb [list [self] tick]; after 0 $cb}}",
        "oo::class create C {method tick {} {}; method setup {} {set cb [list [self] tick]; set cb {other tick}; after 0 $cb}}; C create obj; obj setup",
        "oo::class create C {method tick {} {}; method setup {} {set cb [list [self] tick]; oo::define C method tick {} {return NEW}; after 0 $cb}}; C create obj; obj setup",
        "oo::class create C {method tick {} {}; method setup {} {set cb [list [self] tick]; set ::auto_index(unresolvedOperation) {source lib.tcl}; unresolvedOperation; after 0 $cb}}; C create obj; obj setup",
        "proc list args {return OTHER}; oo::class create C {method tick {} {}; method setup {} {set cb [list [self] tick]; after 0 $cb}}; C create obj; obj setup",
    ] {
        assert!(captured(source).is_empty(), "{source}");
    }
}

#[test]
fn internal_prefix_requires_the_actual_native_namespace_capture() {
    crate::install_surfaces();
    let source = "oo::class create C {method tick {} {return OK}; method setup {} {set cb [namespace code [list my tick]]; after 0 $cb}}; C create obj; obj setup";
    let prefixes = captured(source);
    assert_eq!(prefixes.len(), 1);
    assert_eq!(prefixes[0].method_entry().name(), "tick");
    assert_eq!(
        prefixes[0].selector().source().span.start(),
        u32::try_from(source.find("tick]];").unwrap()).unwrap(),
    );
    for source in [
        "oo::class create C {method tick {} {}; method setup {} {set cb [list my tick]; after 0 $cb}}; C create obj; obj setup",
        "oo::class create C {method tick {} {}; method setup {} {set cb [namespace code [list my tick]]; after 0 $cb}}",
        "oo::class create C {method tick {} {}; method setup {} {proc my args {return OTHER}; set cb [namespace code [list my tick]]; after 0 $cb}}; C create obj; obj setup",
        "oo::class create C {method tick {} {}; method setup {} {set cb [namespace code [list my tick]]; proc my args {return OTHER}; after 0 $cb}}; C create obj; obj setup",
        "rename namespace saved_namespace; proc namespace args {return OTHER}; oo::class create C {method tick {} {}; method setup {} {set cb [namespace code [list my tick]]; after 0 $cb}}; C create obj; obj setup",
    ] {
        assert!(captured(source).is_empty(), "{source}");
    }
}
