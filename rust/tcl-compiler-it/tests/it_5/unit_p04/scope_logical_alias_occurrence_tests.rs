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

//! Moved from `tcl-compiler/src/analyser/scope/logical_alias_occurrence_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::Analyser;

#[test]
fn logical_alias_reads_preserve_competing_unknown_and_frame_barriers() {
    crate::install_surfaces();
    for source in [
        "proc p {} {global shared; namespace upvar ::other value shared; puts $shared}",
        "proc p {} {global shared; upvar 0 $unknown shared; puts $shared}",
    ] {
        let analysis = Analyser::new().analyse(source, "tcl");
        let image = tcl_lexer::SourceImage::document(source);
        let config = analysis.body_lexer_config.unwrap();
        assert!(
            !analysis.original_variable_alias_source_is_complete(&image, config),
            "{source}"
        );
        if let Some(read) = analysis.original_variable_symbol_at_offset(
            u32::try_from(source.rfind("$shared").unwrap() + 1).unwrap(),
        ) {
            assert!(
                !analysis.original_variable_rename_is_complete(read.symbol()),
                "{source}"
            );
        }
    }
    let source = "proc p {} {global shared; puts $shared}; proc q {} {puts $shared}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let offset = u32::try_from(source.rfind("$shared").unwrap() + 1).unwrap();
    let read = analysis.original_variable_symbol_at_offset(offset).unwrap();
    assert!(read.original_local_alias().is_none());
    assert!(!read.symbol().is_namespace());
    assert!(!analysis.original_variable_rename_is_complete(read.symbol()));
}
