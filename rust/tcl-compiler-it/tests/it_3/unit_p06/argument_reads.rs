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

//! Moved from `tcl-compiler/src/command_binding/argument_reads.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;

#[test]
fn native_container_reads_use_the_evaluated_argument_address() {
    crate::install_surfaces();
    for profile in ["tcl8.6", "tcl9.1"] {
        let environment = tcl_registry::model::ingress::static_context_for(profile);
        let registry = environment.commands();
        for (source, _observed) in [
            (
                "set k old; set a(oldnew) [dict create key value]; llength $a($k[set k new]); set view $a(oldnew)",
                false,
            ),
            (
                "set k old; set a(oldnew) [dict create key value]; proc observe args {}; trace add variable a(oldnew) read observe; llength $a($k[set k new]); set view $a(oldnew)",
                true,
            ),
        ] {
            let bindings = SourceCommandBindings::analyse_with_options(
                source,
                tcl_lexer::LexerConfig::for_profile(registry.profile()),
                registry.facts(),
                tcl_compiler::command_binding::SourceAnalysisOptions {
                    invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                        registry.profile().unwrap(),
                    )),
                    native_compilation:
                        tcl_compiler::environment_ingress::authoring_native_compilation(),
                    ..tcl_compiler::command_binding::SourceAnalysisOptions::default()
                },
            );
            let offset = u32::try_from(source.rfind("$a(oldnew)").unwrap()).unwrap();
            let reads =
                bindings.variable_accesses_in_span(tcl_lexer::Span::new(offset, offset + 10));
            assert_eq!(reads.len(), 1, "{profile}: {source}");
        }
    }
}
