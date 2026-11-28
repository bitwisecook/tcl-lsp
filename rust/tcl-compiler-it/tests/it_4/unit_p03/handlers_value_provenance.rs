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

//! Moved from `tcl-compiler/src/analyser/handlers/tests/value_provenance.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::Analyser;
use tcl_compiler::analyser::types::ScopeKind;
fn procs_of(source: &str) -> Vec<String> {
    let mut names: Vec<String> = Analyser::new()
        .analyse(source, "tcl")
        .all_procs
        .keys()
        .cloned()
        .collect();
    names.sort();
    names
}

#[test]
fn logical_dictionary_keys_have_metadata_and_data_geometry_without_variable_declarations() {
    crate::install_surfaces();
    let source = "set d {alpha A beta B}; dict with d {puts $alpha}";
    let result = Analyser::new().analyse(source, "tcl");
    let scope = &result.global_scope;
    assert!(!scope.variables.contains_key("alpha"));
    assert!(!scope.variables.contains_key("beta"));
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
}

#[test]
fn logical_dictionary_metadata_retains_an_empty_variable_name() {
    crate::install_surfaces();
    let source = "set d {{} EMPTY}; dict with d {puts ${}}";
    let result = Analyser::new().analyse(source, "tcl");
    assert!(!result.global_scope.variables.contains_key(""));
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
}

#[test]
fn logical_dictionary_write_invalidates_the_previous_constant_value() {
    crate::install_surfaces();
    let source = "set x OLD; set d {x NEW}; dict with d {puts $x}; proc $x {} {}";
    let result = Analyser::new().analyse(source, "tcl");
    assert!(result.global_scope.variables.contains_key("x"));
    assert!(!procs_of(source).contains(&"::OLD".to_string()));
}

#[test]
fn logical_dictionary_metadata_masks_an_outer_procedure_name() {
    crate::install_surfaces();
    let source = "set x ROOT; proc p {} {set d {x LOCAL}; dict with d {proc $x {} {}}}";
    assert!(!procs_of(source).contains(&"::ROOT".to_string()));
}

#[test]
fn logical_defined_symbol_word_uses_current_value_provenance() {
    crate::install_surfaces();
    assert_eq!(
        procs_of("set name SYMBOL; proc $name {} {}\n"),
        ["::SYMBOL"]
    );
}

#[test]
fn dict_with_value_uses_checked_logical_scope() {
    crate::install_surfaces();
    let source =
        "set d {root ROOT}; namespace eval N {set d {local LOCAL}; dict with d {puts $local}}";
    let result = Analyser::new().analyse(source, "tcl");
    let namespace = result
        .global_scope
        .children
        .iter()
        .find(|scope| scope.kind == ScopeKind::Namespace)
        .unwrap();
    assert!(!namespace.variables.contains_key("local"));
    let source = "set d {root ROOT}; proc p {} {dict with d {puts $root}}";
    let result = Analyser::new().analyse(source, "tcl");
    let local = result
        .global_scope
        .children
        .iter()
        .find(|scope| scope.kind == ScopeKind::Proc)
        .unwrap();
    assert!(!local.variables.contains_key("root"));
}
