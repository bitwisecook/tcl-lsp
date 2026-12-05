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

use tcl_diagnostics::analyser::Analyser;
use tcl_ide_assist::hover::hover;

#[test]
fn actual_expansion_child_registry_hover_does_not_require_a_static_parent_word() {
    super::super::install_surfaces();
    // Exact existing Registry expansion-child positive; its genuine child
    // owner is independent of the expanded containing word's label.
    let source = "string {*}{length value}";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let cursor = u32::try_from(source.find("length").unwrap() + 1).unwrap();
    let position = tcl_lexer::LineIndex::new_lsp(source).position_at_utf16(cursor, source);
    let selected = hover(
        source,
        position.line,
        position.character.get(),
        &analysis,
        None,
    )
    .expect("independent Registry branch remains reachable");
    assert!(selected.value.contains("`string length`"));
}
