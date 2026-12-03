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

//! Moved from `tcl-compiler/src/command_binding/read_store_schedule.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;

fn analyse(source: &str, profile: &str) -> SourceCommandBindings {
    let environment = tcl_registry::model::ingress::static_context_for(profile);
    let registry = environment.commands();
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: registry
                .profile()
                .map(tcl_native_model::InvocationDialect::of_profile),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..tcl_compiler::command_binding::SourceAnalysisOptions::default()
        },
    )
}

#[test]
fn original_rhs_read_and_setter_retain_their_separate_contexts() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "tcl9.1"] {
        let source = "set x 0; set x [expr {$x+1}]";
        let bindings = analyse(source, profile);
        let setter = bindings
            .invocation_at_source("set", u32::try_from(source.rfind("set").unwrap()).unwrap());
        let observations = setter.sole_rhs_read_store_observations().expect(profile);
        assert_eq!(observations.len(), 1, "{profile}");
        let observation = &observations[0];
        assert_eq!(
            observation.read_place(),
            observation.setter_place(),
            "{profile}"
        );
        let environment = tcl_registry::model::ingress::static_context_for(profile);
        assert_ne!(
            observation
                .read_context()
                .contents_native_numeric_category_at(
                    observation.read_place(),
                    environment.commands().facts()
                ),
            Some(tcl_registry::TclType::Int),
            "{profile}"
        );
        assert_eq!(
            observation.operand().span.start(),
            u32::try_from(source.find("$x").unwrap()).unwrap()
        );
    }
}

#[test]
fn callbacks_templates_and_different_destinations_withdraw_pairing() {
    crate::install_surfaces();
    for source in [
        "set x 0; set y [expr {$x+1}]",
        "set x 0; set x \"prefix[expr {$x+1}]\"",
        "set x 0; proc observe args {}; trace add variable x read observe; set x [expr {$x+1}]",
        "set x 0; proc observe args {}; trace add variable x write observe; set x [expr {$x+1}]",
    ] {
        let bindings = analyse(source, "tcl8.6");
        let setter = bindings
            .invocation_at_source("set", u32::try_from(source.rfind("set").unwrap()).unwrap());
        assert!(
            setter.sole_rhs_read_store_observations().is_none(),
            "{source}"
        );
    }
}

#[test]
fn unknown_physical_generation_cannot_construct_a_read_store_receipt() {
    crate::install_surfaces();
    let source = "proc f {flag} {set x 0; if {$flag} {unset x; set x 0}; set x [expr {$x+1}]}";
    let bindings = analyse(source, "tcl8.6");
    let setter =
        bindings.invocation_at_source("set", u32::try_from(source.rfind("set").unwrap()).unwrap());
    assert!(setter.sole_rhs_read_store_observations().is_none());
    let environment = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let start = u32::try_from(source.rfind("$x").unwrap()).unwrap();
    let reads = bindings.variable_accesses_in_span(tcl_lexer::Span::new(start, start + 2));
    assert_eq!(reads.len(), 1);
    assert!(reads[0].context_alternatives().iter().all(|context| {
        tcl_compiler::var_resolve::resolve_literal_place(
            "x",
            context,
            false,
            environment.commands().facts(),
        )
        .cell
        .as_ref()
        .is_none_or(|cell| cell.generation == tcl_names::place::CellGeneration::Unknown)
    }));
}
