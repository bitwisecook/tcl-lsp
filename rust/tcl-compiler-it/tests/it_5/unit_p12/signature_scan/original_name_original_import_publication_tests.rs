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

//! Moved from `tcl-compiler/src/signature_scan/original_name.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::signature_scan::original_name::SourceNamespacePattern;
use tcl_diagnostics::analyser::state::Analyser;

#[test]
fn actual_import_publications_keep_selected_search_and_original_tail() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        for (name, pattern) in [
            ("p*", r"p\*"),
            ("p?", r"p\?"),
            ("p[", r"p\["),
            (r"p\x", r"p\\x"),
        ] {
            let source = format!(
                "namespace eval ::Source {{proc {{{name}}} {{}} {{}}}}; namespace eval ::Target {{namespace import {{::Source::{pattern}}}}}"
            );
            let analysis = Analyser::new().analyse(&source, dialect);
            let import = analysis.original_namespace_patterns().next().unwrap();
            let publication = analysis.original_procedure_declarations().next().unwrap();
            assert_eq!(
                SourceNamespacePattern::matched_imported_command_tail(import, publication.name()),
                Some(name.as_bytes()),
                "{dialect}/{pattern}"
            );
            let foreign = if dialect == "jimtcl" {
                tcl_syntax::naming::NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V8_6)
            } else {
                tcl_syntax::naming::NamePolicyProtocol::authored_jim084()
            };
            assert_eq!(
                import.matches_imported_command(publication.name().slot(), foreign),
                None
            );
        }
    }
    let analysis = Analyser::new().analyse(
        "namespace eval ::Self {proc p {} {}; namespace import ::Self::*}",
        "jimtcl",
    );
    let import = analysis.original_namespace_patterns().next().unwrap();
    let publication = analysis.original_procedure_declarations().next().unwrap();
    assert_eq!(
        import.matches_imported_command(publication.name().slot(), publication.name().policy()),
        Some(false)
    );
    assert_eq!(
        SourceNamespacePattern::matched_imported_command_tail(import, publication.name()),
        None
    );
}
