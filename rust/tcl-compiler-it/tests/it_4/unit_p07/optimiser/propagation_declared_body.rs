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

//! Moved from `tcl-compiler/src/optimiser/propagation/declared_body.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
use tcl_core_types::DiagCode; // p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use
// p07-parent-use

#[test]
fn raw_pipeline_folds_only_the_owned_closed_original_substitution() {
    crate::install_surfaces();
    let current = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let source = "proc p {} {set known [string length abcde]; return $known}\n";
    let optimisations = tcl_compiler::optimiser::manager::optimise_raw(
        source,
        current.commands().facts(),
        Some("tcl8.6"),
    );
    let folds = optimisations
        .iter()
        .filter(|optimisation| {
            optimisation.code == DiagCode::O129 && optimisation.replacement == "5"
        })
        .collect::<Vec<_>>();
    assert_eq!(folds.len(), 1, "{optimisations:?}");
    assert_eq!(
        source.get(folds[0].span.as_range()),
        Some("[string length abcde]")
    );
    assert!(!folds[0].hint_only);
    for source in [
        "proc p {} {set known [missing-command abcde]}\n",
        "proc p {value} {set known [string length $value]}\n",
    ] {
        let optimisations = tcl_compiler::optimiser::manager::optimise_raw(
            source,
            current.commands().facts(),
            Some("tcl8.6"),
        );
        assert!(
            !optimisations
                .iter()
                .any(|optimisation| optimisation.code == DiagCode::O129),
            "{optimisations:?}"
        );
    }
}
