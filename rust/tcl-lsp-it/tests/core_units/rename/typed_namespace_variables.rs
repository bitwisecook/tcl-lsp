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

use super::*;

// Source test: rename::typed_namespace_variable_rename_tests::namespace_variable_source_edits_ignore_alias_reports_and_require_current_symbols
#[test]
fn rename_119_namespace_variable_rename_requires_current_source_symbols() {
    crate::install_surfaces();
    let source = "namespace eval ::N {set value 1; puts $value}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let edits = namespace_variable_rename_edits(
        source,
        crate::rename_host::rename_analysis(&analysis),
        "::N::value",
        "changed",
    );
    assert_eq!(edits.len(), 2);
    assert_eq!(
        apply_edits(source, &edits),
        "namespace eval ::N {set changed 1; puts $changed}"
    );
    let changed_source = "namespace eval ::N {set other 1; puts $other}";
    assert_eq!(
        namespace_variable_rename_edits(
            changed_source,
            crate::rename_host::rename_analysis(&analysis),
            "::N::value",
            "changed"
        ),
        [] as [tcl_ide_edit::rename::TextEdit; 0]
    );
}
