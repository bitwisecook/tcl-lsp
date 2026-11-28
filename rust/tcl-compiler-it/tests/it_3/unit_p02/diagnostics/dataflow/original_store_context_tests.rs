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

//! Moved from `tcl-compiler/src/analyser/diagnostics/dataflow/original_store_context_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_core_types::DiagCode;

#[test]
fn original_store_points_keep_actual_module_function_and_source_owners() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // This authentic original point validates metadata only. A native cell,
    // literal contents, adjacency and callbacks remain separate store gates.
    // Observed as the overwrite finding of two adjacent stores to the same
    // literal name: it is reported on the first store, naming the literal.
    let source = "proc f {} {set {$literal} FIRST; set {$literal} SECOND; return ${$literal}}";
    let result = crate::unit_support::builders::analyse(source, "tcl8.6");
    let overwrites: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == DiagCode::W220)
        .collect();
    let [overwrite] = overwrites.as_slice() else {
        panic!("one overwrite finding: {:?}", result.diagnostics);
    };
    assert!(
        overwrite.message.contains("$literal"),
        "{}",
        overwrite.message
    );
    assert!(
        overwrite.message.contains("overwritten"),
        "{}",
        overwrite.message
    );
    assert_eq!(
        overwrite.span.start() as usize,
        source.find("{$literal} FIRST").unwrap()
    );
    // A procedure that redefines `set` is not the selected setter.
    let replaced = format!("proc set args {{}}\n{source}");
    assert!(
        crate::unit_support::builders::analyse(&replaced, "tcl8.6")
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code != DiagCode::W220)
    );
}
