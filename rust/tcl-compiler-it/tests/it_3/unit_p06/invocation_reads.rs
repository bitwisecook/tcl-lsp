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

//! Moved from `tcl-compiler/src/command_binding/invocation_reads.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::SourceVariableAccess;
use tcl_compiler::command_binding::*;

fn analyse(source: &str) -> (SourceCommandBindings, tcl_registry::CommandRegistry) {
    let registry = tcl_registry::CommandRegistry::build_default();
    let bindings =
        SourceCommandBindings::analyse(source, tcl_lexer::LexerConfig::default(), registry.facts());
    (bindings, registry)
}

#[test]
fn entered_body_reads_are_distinct_from_original_arguments() {
    crate::install_surfaces();
    let source = "set x VALUE; catch {set x}";
    let (bindings, _) = analyse(source);
    let offset = u32::try_from(source.find("catch").unwrap()).unwrap();
    let invocation = bindings.invocation_at_source("", offset);
    let reads = invocation.invocation_variable_reads.as_ref().unwrap();
    assert_eq!(reads.native_reads.len(), 1);
    assert_eq!(reads.native_reads[0].place.name, "x");
    assert_eq!(reads.residual, SourceVariableReadResidual::Closed);
    assert_eq!(
        bindings.variable_accesses_for_invocation_args(offset),
        [] as [SourceVariableAccess; 0]
    );
}

#[test]
fn callee_reads_keep_each_actual_caller_alias_target() {
    crate::install_surfaces();
    let source = "proc read {name} {upvar 1 $name a; set a}; set x X; set y Y; read x; read y";
    let (bindings, _) = analyse(source);
    for name in ["x", "y"] {
        let offset = u32::try_from(source.rfind(&format!("read {name}")).unwrap()).unwrap();
        let invocation = bindings.invocation_at_source("", offset);
        let reads = invocation.invocation_variable_reads.as_ref().unwrap();
        assert!(
            reads
                .native_reads
                .iter()
                .any(|read| read.place.name == name),
            "{name}: {reads:?}"
        );
        assert!(
            !reads
                .native_reads
                .iter()
                .any(|read| read.place.name == if name == "x" { "y" } else { "x" })
        );
    }
}

#[test]
fn opaque_body_keeps_an_explicit_unknown_read_residual() {
    crate::install_surfaces();
    // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
    let source = "proc p {} {set ::auto_index(missing_dynamic_handler) {source lib.tcl}; missing_dynamic_handler}; p";
    let (bindings, _) = analyse(source);
    let offset = u32::try_from(source.rfind('p').unwrap()).unwrap();
    let invocation = bindings.invocation_at_source("", offset);
    let reads = invocation.invocation_variable_reads.as_ref().unwrap();
    assert_eq!(reads.residual, SourceVariableReadResidual::Unknown);
}
