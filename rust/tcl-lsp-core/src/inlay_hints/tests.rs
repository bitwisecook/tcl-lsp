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

fn whole_document_range(source: &str) -> LspRange {
    let line_count = source.lines().count().max(1);
    LspRange {
        start_line: 0,
        start_character: 0,
        end_line: u32::try_from(line_count - 1).unwrap_or(0),
        end_character: u32::MAX,
    }
}

#[test]
fn empty_hints_when_analysis_is_none() {
    let hints = inlay_hints(
        "set x 1\n",
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        whole_document_range("set x 1\n"),
        None,
        None,
        false,
        true,
    );
    assert_eq!(hints, [] as [crate::inlay_hints::InlayHint; 0]);
}
