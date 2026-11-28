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

//! Moved from `tcl-compiler/src/analyser/scope/tests/namespace_variables.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use super::*;

/// TP — a namespace-qualified occurrence is
/// recorded with the `::`-rooted cell it names, whether it is written
/// absolutely or relative to the enclosing namespace, so the workspace
/// index can match it against a declaration in another document.
#[test]
fn qualified_var_occurrences_are_recorded_with_their_rooted_cell() {
    crate::install_surfaces();
    let src = "namespace eval app::colors {\n    variable palette red\n}\n\
                   puts $app::colors::palette\n\
                   puts $::app::colors::palette\n";
    let mut a = Analyser::new();
    let r = a.analyse(src, "tcl9.0");
    let cells: Vec<&str> = r
        .qualified_var_refs
        .iter()
        .map(|v| v.qualified_name.as_str())
        .collect();
    assert_eq!(
        cells,
        vec!["::app::colors::palette", "::app::colors::palette"],
        "both spellings name one cell",
    );
    for reference in &r.qualified_var_refs {
        assert!(matches!(
            reference.original_name_input,
            Some(
                tcl_compiler::signature_scan::scope::SignatureSourceNameInput::OriginalVariableRoot(
                    _
                )
            ),
        ));
        assert!(reference.original_namespace.is_some());
    }
}

/// TN — an **unqualified** occurrence is never recorded: it names whatever
/// the local scope chain supplies, which no other document can resolve.
#[test]
fn unqualified_var_occurrences_are_not_recorded_as_qualified_refs() {
    crate::install_surfaces();
    let src = "set counter 0\nincr counter\nputs $counter\n";
    let mut a = Analyser::new();
    let r = a.analyse(src, "tcl9.0");
    assert!(
        r.qualified_var_refs.is_empty(),
        "bare names carry no cross-document identity: {:?}",
        r.qualified_var_refs,
    );
}

/// TP — the post-walk attach pass links a *relative*-qualified read to the
/// declaring namespace cell in the same document, including when the read
/// is written **before** the `namespace eval` that declares it.
///
/// Oracle (tclsh 9.0.4 / 8.6.16): `proc p {} { return $::n::v }; namespace
/// eval n { variable v 1 }; puts [p]` prints `1`.
#[test]
fn qualified_reads_attach_to_the_namespace_cell_regardless_of_order() {
    crate::install_surfaces();
    let src = "proc p {} { return $::n::v }\n\
                   namespace eval n {\n    variable v 1\n}\n\
                   puts $n::v\n";
    let mut a = Analyser::new();
    let r = a.analyse(src, "tcl9.0");
    let (_, var) = namespace_variables(&r.global_scope)
        .into_iter()
        .find(|(q, _)| q == "::n::v")
        .expect("::n::v declared");
    assert_eq!(
        var.references.len(),
        2,
        "both the earlier `$::n::v` and the later `$n::v` are references: {:?}",
        var.references,
    );
}

/// TP — `namespace_variables` enumerates exactly the cells
/// `lookup_var_in_namespace` can find, and never a proc local.
#[test]
fn namespace_variables_enumerates_namespace_cells_only() {
    crate::install_surfaces();
    let src = "namespace eval a::b {\n    variable v 1\n}\n\
                   proc a::b::f {} {\n    set localOnly 2\n}\n";
    let mut a = Analyser::new();
    let r = a.analyse(src, "tcl9.0");
    let names: Vec<String> = namespace_variables(&r.global_scope)
        .into_iter()
        .map(|(q, _)| q)
        .collect();
    assert!(names.contains(&"::a::b::v".to_owned()), "{names:?}");
    assert!(
        !names.iter().any(|n| n.ends_with("::localOnly")),
        "a proc local is not a namespace cell: {names:?}",
    );
}
