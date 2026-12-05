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

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_edit::original_command_rename::original_command_prepare_span;
use tcl_ide_nav::linked_editing_range::LinkedEditingRanges;

pub(super) fn linked_editing_ranges(
    source: &str,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
) -> Option<LinkedEditingRanges> {
    tcl_ide_nav::linked_editing_range::linked_editing_ranges(
        source,
        line,
        character,
        analysis,
        |document, identity, cursor| {
            original_command_prepare_span(document, identity, cursor).is_ok()
        },
    )
}
