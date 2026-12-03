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

//! Moved from `tcl-compiler/src/command_binding/source_loop.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;

#[test]
fn finite_original_iterations_preserve_command_values_and_body_order() {
    crate::install_surfaces();
    let source = "proc first {} {set ::seen FIRST}; proc second {} {set ::seen SECOND}; foreach command {first second} {$command}; set result $::seen";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let config = tcl_lexer::LexerConfig::from_grammar(registry.profile().unwrap().grammar);
    let bindings = SourceCommandBindings::analyse(source, config, registry.facts());
    let body = u32::try_from(source.find("$command}").unwrap()).unwrap();
    let repeated = bindings.invocation_at_source("", body);
    for command in ["first", "second"] {
        assert_eq!(
            repeated
                .lookup_command_word(command)
                .selected_slot_presence(),
            tcl_compiler::command_binding::SourceCommandSlotPresence::present()
        );
    }
    let after = u32::try_from(source.find("set result").unwrap()).unwrap();
    let binding = bindings.invocation_at_source("set", after);
    assert_eq!(
        binding
            .variable_context
            .literal_value("::seen", registry.facts()),
        Some("SECOND")
    );
}

#[test]
fn finite_original_iteration_padding_break_and_store_error_keep_native_order() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let config = tcl_lexer::LexerConfig::from_grammar(registry.profile().unwrap().grammar);
    for (source, expected) in [
        (
            "foreach {x y} {a b c} z {1 2 3} {set selected $z}; set result $selected",
            "3",
        ),
        (
            "foreach value {one two} {set selected $value; break}; set result $selected",
            "one",
        ),
    ] {
        let bindings = SourceCommandBindings::analyse(source, config, registry.facts());
        let after = u32::try_from(source.find("set result").unwrap()).unwrap();
        let binding = bindings.invocation_at_source("set", after);
        assert_eq!(
            binding
                .variable_context
                .literal_value("selected", registry.facts()),
            Some(expected),
            "{source}"
        );
    }
    let source =
        "array set value {}; foreach value {one two} {set selected ENTERED}; set result LATE";
    let bindings = SourceCommandBindings::analyse(source, config, registry.facts());
    let after = u32::try_from(source.find("set result").unwrap()).unwrap();
    assert!(
        bindings
            .invocation_at_source("set", after)
            .invocation_site()
            .is_none()
    );
}

fn analyse(source: &str) -> (SourceCommandBindings, tcl_registry::CommandRegistry) {
    analyse_in(source, "tcl8.6")
}

fn analyse_in(
    source: &str,
    dialect: &str,
) -> (SourceCommandBindings, tcl_registry::CommandRegistry) {
    analyse_entered(source, dialect, false)
}

/// Entered by an embedding host that registers its own native commands:
/// its object types may carry conversion hooks that run anything.
fn analyse_hosted(
    source: &str,
    dialect: &str,
) -> (SourceCommandBindings, tcl_registry::CommandRegistry) {
    analyse_entered(source, dialect, true)
}

fn analyse_entered(
    source: &str,
    dialect: &str,
    host_extensible_command_table: bool,
) -> (SourceCommandBindings, tcl_registry::CommandRegistry) {
    let profile = tcl_dialect::DialectProfile::find(dialect).unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            host_extensible_command_table,
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    (bindings, registry)
}

#[test]
fn unknown_iteration_input_keeps_conversion_callback_effects_open() {
    crate::install_surfaces();
    // Unknown outer objects can run updater/free hooks before a zero-trip
    // exit on C8 and Jim too. Native paired controls are retained in
    // tcl-syntax/tests/data/native_list_methods/string-callbacks/README.md.
    for (dialect, expected, residual) in [
        (
            "tcl8.6",
            None,
            tcl_compiler::command_binding::SourceVariableReadResidual::Unknown,
        ),
        (
            "tcl9.0",
            None,
            tcl_compiler::command_binding::SourceVariableReadResidual::Unknown,
        ),
    ] {
        let source = "proc f {items} {foreach i $items {lappend r $i}; puts READY; return $r}";
        let (bindings, registry) = analyse_hosted(source, dialect);
        let site = u32::try_from(source.rfind("return").unwrap()).unwrap();
        let reads = bindings.variable_accesses_for_invocation_args(site);
        let read = reads
            .iter()
            .find(|read| read.original_spelling == "$r")
            .expect("the final original read is retained before its completion");
        let variables = &read.variable_context;
        let place = tcl_compiler::var_resolve::resolve_literal_access(
            "r",
            variables,
            false,
            registry.facts(),
            tcl_registry::TraceOperation::Read,
        );
        assert_eq!(
            variables.closed_contents_presence(&place),
            expected,
            "{dialect}: world={:?}, dynamic={}, residual={:?}, presence={:?}",
            variables.contents_world,
            variables.dynamic_bindings,
            read.context_residual(),
            variables.contents_presence(&place),
        );
        assert_eq!(read.context_residual(), residual, "{dialect}");
        assert!(
            !variables.read_produces_value(&place, registry.facts()),
            "{dialect}"
        );
    }
}

#[test]
fn pooled_empty_iteration_keeps_unproved_root_effects_open() {
    crate::install_surfaces();
    // Inline pooled empty objects have no generic manufacturer receipt.
    // Their bytes alone cannot establish current object-method provenance.
    let source = "if {[expr {rand() > 0.5}]} {set items [list]} else {set items [list ITEM]}; foreach i $items {lappend r $i}; set result $r";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let (bindings, _) = analyse_hosted(source, dialect);
        let site = u32::try_from(source.rfind("set result").unwrap()).unwrap();
        let reads = bindings.variable_accesses_for_invocation_args(site);
        let read = reads
            .iter()
            .find(|read| read.original_spelling == "$r")
            .unwrap();
        assert_eq!(
            read.context_residual(),
            tcl_compiler::command_binding::SourceVariableReadResidual::Unknown,
            "{dialect}"
        );
    }
}

#[test]
fn nonempty_iteration_has_no_initial_skip_successor() {
    crate::install_surfaces();
    for body in [
        "set made YES",
        "set made YES; continue",
        "set made YES; break",
    ] {
        let source = format!("foreach value {{one}} {{{body}}}; puts DONE");
        let (bindings, registry) = analyse(&source);
        let offset = u32::try_from(source.find("puts DONE").unwrap()).unwrap();
        let invocation = bindings.invocation_at_source("puts", offset);
        assert_eq!(
            invocation
                .variable_context
                .literal_value("made", registry.facts()),
            Some("YES"),
            "{source}",
        );
    }
}

#[test]
fn proved_initial_condition_seeds_only_completed_first_iteration() {
    crate::install_surfaces();
    for source in [
        "set ready 1; while {$ready} {set ready 0; set made YES}; puts DONE",
        "for {set ready 1} {$ready} {set ready 0} {set made YES}; puts DONE",
    ] {
        let (bindings, registry) = analyse(source);
        let offset = u32::try_from(source.find("puts DONE").unwrap()).unwrap();
        assert_eq!(
            bindings
                .invocation_at_source("puts", offset)
                .variable_context
                .literal_value("made", registry.facts()),
            Some("YES"),
            "{source}",
        );
    }
    for source in [
        "while {0} {set made YES}; puts DONE",
        "while {$unknown} {set made YES; break}; puts DONE",
    ] {
        let (bindings, registry) = analyse(source);
        let offset = u32::try_from(source.find("puts DONE").unwrap()).unwrap();
        assert_ne!(
            bindings
                .invocation_at_source("puts", offset)
                .variable_context
                .literal_value("made", registry.facts()),
            Some("YES"),
            "{source}",
        );
    }
}

#[test]
fn empty_or_failing_iterator_cannot_enter_its_body() {
    crate::install_surfaces();
    for source in [
        "foreach value {} {set made YES}; puts DONE",
        "foreach {} {one} {set made YES}; puts DONE",
        "foreach value \"{\" {set made YES}; puts DONE",
        "array set value {}; foreach value {one} {set made YES}; puts DONE",
        "foreach value {one} {break; set made YES}; puts DONE",
    ] {
        let (bindings, _) = analyse(source);
        let body = u32::try_from(source.find("set made YES").unwrap()).unwrap();
        assert_ne!(
            bindings
                .invocation_at_source("set", body)
                .runtime_reachability(),
            tcl_compiler::command_binding::SourceRuntimeReachability::Reached,
            "{source}",
        );
    }
}

#[test]
fn possibly_empty_iteration_retains_the_unwritten_successor() {
    crate::install_surfaces();
    // Both paths manufacture ordinary lists in this same physical frame.
    // The native no-argument rand call chooses a path without a foreign
    // input object; the lists genuinely have zero or one element.
    let source = "set constructor list; if {[expr {rand() > 0.5}]} {set items [$constructor]} else {set items [$constructor ITEM]}; foreach i $items {lappend r $i}; set result $r";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let (bindings, registry) = analyse_in(source, dialect);
        let site = u32::try_from(source.rfind("set result").unwrap()).unwrap();
        let reads = bindings.variable_accesses_for_invocation_args(site);
        let read = reads
            .iter()
            .find(|read| read.original_spelling == "$r")
            .expect("the final original read is retained before its completion");
        assert_eq!(
            read.context_residual(),
            tcl_compiler::command_binding::SourceVariableReadResidual::Closed,
            "{dialect}"
        );
        assert!(!read.context_alternatives().is_empty(), "{dialect}");
        for variables in read.context_alternatives() {
            let place = tcl_compiler::var_resolve::resolve_literal_place(
                read.original_spelling.trim_start_matches('$'),
                variables,
                false,
                registry.facts(),
            );
            assert_eq!(
                variables.closed_contents_presence(&place),
                Some(tcl_compiler::var_resolve::ContentsPresence::DefinedOrUndefined),
                "{dialect}: {:?}",
                variables.contents_presence(&place)
            );
            assert!(
                !variables.read_produces_value(&place, registry.facts()),
                "{dialect}"
            );
        }
    }
}
