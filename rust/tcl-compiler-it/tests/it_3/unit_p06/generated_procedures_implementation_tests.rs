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

//! Moved from `tcl-compiler/src/command_binding/generated_procedures.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;

#[test]
fn historical_procedure_bodies_require_the_full_selected_implementation() {
    crate::install_surfaces();
    let source = "proc f {} {return FIRST}; f; proc f {} {return SECOND}; f";
    let owner = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let profile = owner.commands().profile().expect("actual Tcl 8.6 fixture");
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        owner.commands().facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    );
    let bodies = source
        .match_indices("; f")
        .zip(["return FIRST", "return SECOND"])
        .map(|((offset, _), expected)| {
            let binding = bindings.invocation_at_source("f", u32::try_from(offset + 2).unwrap());
            let target = binding
                .proved_handler_target()
                .expect("actual procedure target");
            let body = bindings
                .procedure_implementation_body(target)
                .expect("original body");
            assert_eq!(body.source.text.try_text().unwrap(), expected);
            assert_eq!(
                Some(body.allocation),
                target.implementation_allocation.as_ref()
            );
            body.allocation.clone()
        })
        .collect::<Vec<_>>();
    assert_eq!(bodies.len(), 2);
    assert_ne!(bodies[0], bodies[1]);
    let inventory = bindings
        .procedure_implementation_bodies()
        .map(|body| body.allocation.clone())
        .collect::<Vec<_>>();
    assert!(
        bodies
            .iter()
            .all(|allocation| inventory.contains(allocation))
    );
}
