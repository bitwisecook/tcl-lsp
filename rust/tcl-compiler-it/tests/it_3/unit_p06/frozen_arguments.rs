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

//! Moved from `tcl-compiler/src/command_binding/frozen_arguments.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;
use tcl_registry::native_compilation::NativeCompilationContext;
use tcl_registry::native_compilation::NativeCompilationMode;
use tcl_registry::native_compilation::NativeCompilationSelection;

fn analyse(source: &str) -> SourceCommandBindings {
    let profile = tcl_dialect::DialectProfile::find("tcl9.1").unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        &registry,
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

#[test]
fn expansion_dispatch_does_not_change_original_compiler_shape() {
    crate::install_surfaces();
    let source = "set words {x VALUE}; set {*}$words; set y $x";
    let bindings = analyse(source);
    let offset = u32::try_from(source.find("set {*}").unwrap()).unwrap();
    let binding = bindings.invocation_at_source("set", offset);
    assert_eq!(
        binding.native_compilation_admission_selection(),
        NativeCompilationSelection::Generic
    );
    assert!(binding.proved_handler_target().is_some());
    let last = u32::try_from(source.rfind("set").unwrap()).unwrap();
    assert_eq!(
        bindings
            .invocation_at_source("set", last)
            .evaluated_written_argument_value(1),
        Some("VALUE")
    );
}
