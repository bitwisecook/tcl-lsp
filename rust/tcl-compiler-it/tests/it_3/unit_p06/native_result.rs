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

//! Moved from `tcl-compiler/src/command_binding/native_result.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceAnalysisOptions;
use tcl_compiler::command_binding::SourceCommandBindings;

fn analyse(source: &str) -> SourceCommandBindings {
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::default(),
        &tcl_registry::CommandRegistry::build_default(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(
                tcl_dialect::TclVersion::V8_6,
            )),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..SourceAnalysisOptions::default()
        },
    )
}

#[test]
fn native_store_result_materialises_the_next_eval_script() {
    crate::install_surfaces();
    let source = "eval [set script {rename set saved}]; saved x 1";
    let analysis = analyse(source);
    let offset = u32::try_from(source.rfind("saved").unwrap()).unwrap();
    let target = analysis.invocation_at_source("saved", offset);
    assert!(
        target
            .proved_execution_target()
            .is_some_and(|target| target.registry_backed && target.command == "::set"),
        "{target:#?}"
    );
}

#[test]
fn native_return_result_survives_its_procedure_boundary() {
    crate::install_surfaces();
    let source = "proc script {} {return {rename set saved}}; eval [script]; saved x 1";
    let analysis = analyse(source);
    let offset = u32::try_from(source.rfind("saved").unwrap()).unwrap();
    let target = analysis.invocation_at_source("saved", offset);
    assert!(
        target
            .proved_execution_target()
            .is_some_and(|target| target.registry_backed && target.command == "::set"),
        "{target:#?}"
    );
}

#[test]
fn native_results_are_frozen_before_later_argv_stores() {
    crate::install_surfaces();
    let source = "list [set x OLD] [set x NEW]";
    let analysis = analyse(source);
    let binding = analysis.invocation_at_source("list", 0);
    assert_eq!(
        binding.evaluated_argument_values,
        [Some("OLD".to_owned()), Some("NEW".to_owned())].into()
    );
}
