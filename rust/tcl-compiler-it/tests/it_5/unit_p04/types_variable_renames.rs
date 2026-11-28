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

//! Moved from `tcl-compiler/src/analyser/types/variable_renames.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::types::*;
mod computed_alias_exclusion_tests {
    use tcl_compiler::analyser::types::*;
    /// tclsh 9.0.4: `namespace upvar $ns counter local` with ns `::mypkg`
    /// links `counter`; its local word names only that alias. A written tail
    /// spelling either cell, or a computed tail, keeps the barrier.
    #[cfg(any())] // P04-TODO
    #[test]
    fn an_alias_local_word_is_excluded_only_when_its_written_tail_rules_out_both_cells() {
        crate::install_surfaces();
        let cells = ["::mypkg::version", "::mypkg::release"];
        for (tail, excluded) in [
            ("counter", true),
            ("version", false),
            ("release", false),
            ("$t", false),
            ("{counter}", false),
        ] {
            let source =
                format!("proc show {{ns t}} {{\n    namespace upvar $ns {tail} local\n}}\n");
            let analysis = tcl_compiler::analyser::Analyser::new().analyse(&source, "tcl8.6");
            assert_eq!(
                analysis.original_variable_alias_coverage_excluding(&cells),
                excluded,
                "{tail}"
            );
        }
    }
}
