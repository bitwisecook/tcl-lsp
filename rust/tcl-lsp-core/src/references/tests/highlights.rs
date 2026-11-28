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

//! Document highlights and their read and write kinds.

use super::*;

// read/write distinction

#[test]
fn document_highlights_var_read_kind_is_correctly_tagged() {
    // Pure report conversion contract: selection and current-source
    // authority belong to the public caller; this helper only maps the
    // supplied declaration/read spans to Write/Read LSP ranges.
    use tcl_lexer::Span;
    let src = "set x 1\nputs $x\n";
    let line_index = LineIndex::new(src);
    let highlights = variable_occurrence_highlights(
        src,
        &line_index,
        [(Span::new(4, 5), true), (Span::new(13, 14), false)],
    );
    // Write at definition.
    assert!(
        highlights
            .iter()
            .any(|(r, k)| r.start_line == 0 && *k == HighlightKind::Write),
        "expected Write at line 0; got {highlights:?}",
    );
    // Read at the supplied reference.
    assert!(
        highlights
            .iter()
            .any(|(r, k)| r.start_line == 1 && *k == HighlightKind::Read),
        "expected Read at line 1; got {highlights:?}",
    );
}
