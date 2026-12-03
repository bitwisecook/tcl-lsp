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

//! Moved from `tcl-compiler/src/command_binding/hosted_procedure_body.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_compiler::command_binding::SourceCommandBindings;
fn fixture(source: &str) -> (SourceCommandBindings, ResolvedAnalysisInput) {
    fixture_with_history(source, false)
}

/// `unknown_history` supplies the explicit unknown-history entry; without
/// it a supplied document is a fresh rule load (user decision
/// 2026-10-21T00:10Z), whose loader `proc` is resolved.
fn fixture_with_history(
    source: &str,
    unknown_history: bool,
) -> (SourceCommandBindings, ResolvedAnalysisInput) {
    let environment = tcl_registry::model::ingress::resolve_environment("f5-irules");
    let profile = environment.unit_profile();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        environment.default_context_registry(),
        config,
    );
    let registry = input.borrowed_context_registry().commands();
    let entry = if unknown_history {
        tcl_compiler::command_binding::SourceAnalysisEntry::for_hosted_source(&input)
            .expect("hosted F5 input")
    } else {
        tcl_compiler::command_binding::SourceAnalysisEntry::for_supplied_source(
            registry.facts(),
            &input,
            config,
            Some(profile),
        )
    };
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        entry.options(),
    );
    (bindings, input)
}
#[test]
fn hosted_body_requires_the_actual_captured_registry_descriptor() {
    crate::install_surfaces();
    let (bindings, input) = fixture("proc ordinary {} {return value}");
    let registry = input.borrowed_context_registry().commands();
    let candidates = bindings
        .deferred_rule_declaration_candidates(0)
        .expect("actual retained declaration alternatives");
    assert!(candidates.iter().any(|candidate| {
        registry
            .get(&candidate.target.command)
            .is_some_and(|spec| spec.descriptor_key().label() == "proc")
    }));
}

#[test]
fn hosted_declaration_body_keeps_real_words_scope_and_unknown_handlers() {
    crate::install_surfaces();
    let source = "proc ordinary {value {fallback DEFAULT}} {set static::counter 1; return $value}\nwhen HTTP_REQUEST {puts request}\n";
    // Unknown declaration alternatives need unknown prior history; a
    // fresh rule load resolves the loader's `proc`.
    let (bindings, _input) = fixture_with_history(source, true);
    assert!(
        bindings
            .invocation_at_source("proc", 0)
            .proved_execution_target()
            .is_none()
    );
}
