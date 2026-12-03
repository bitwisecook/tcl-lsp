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

//! Moved from `tcl-compiler/src/command_binding/source_walk/native_definition.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;

use tcl_compiler::command_binding::SourceAnalysisOptions;

fn analyse(source: &str, dialect: &str) -> SourceCommandBindings {
    let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
    let profile = registry.profile().unwrap();
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::for_profile(Some(profile)),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    )
}

fn after(source: &str) -> u32 {
    u32::try_from(source.rfind("puts hi").unwrap()).unwrap()
}

/// tclsh 8.4.20 to 9.1.0: `proc nope::f {} {}` and `proc ::T::D::define
/// {} {}` (with only `::T`) raise `can't create procedure "…": unknown
/// namespace`, so nothing after them runs; `proc ::T::ok {} {}` succeeds.
/// jimsh 0.84 names commands flat: `proc nope::f {} {return ok}` defines
/// it and `nope::f` returns ok.
#[test]
fn a_procedure_into_a_missing_namespace_raises() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for source in [
            "proc nope::f {} {}\nputs hi\n",
            "namespace eval ::T {}\nproc ::T::D::define {} {}\nputs hi\n",
        ] {
            assert!(
                !analyse(source, dialect).entered_site(after(source)),
                "{dialect}: {source:?}"
            );
        }
        let present = "namespace eval ::T {}\nproc ::T::ok {} {}\nputs hi\n";
        let bindings = analyse(present, dialect);
        assert!(bindings.reached_site(after(present)), "{dialect}");
        assert!(
            bindings.original_completed_command_world().is_some(),
            "{dialect}"
        );
    }
    let jim = "proc nope::f {} {return ok}\nputs hi\n";
    assert!(analyse(jim, "jim").reached_site(after(jim)));
}
