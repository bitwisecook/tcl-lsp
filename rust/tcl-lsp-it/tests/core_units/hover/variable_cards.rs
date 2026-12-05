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

//! Variable cards: reads and declarations, inferred type and taint, special variables.

use tcl_ide_assist::hover::hover;

#[test]
fn var_hover_text_appends_intrep_and_taint() {
    super::super::install_surfaces();
    for (source, expected) in [
        ("set x 1; puts $x", "**Inferred intrep**: int"),
        (
            "set x [gets stdin]; puts $x",
            "**Taint**: tainted (from I/O)",
        ),
    ] {
        let analysis = super::analyse(source);
        let (line, character) = super::position_of(source, "$x");
        let text = hover(
            source,
            line,
            character,
            &analysis,
            analysis.resolved_registry(),
        )
        .expect("variable hover")
        .value;
        assert!(text.contains(expected), "{source}: {text}");
    }
}

#[test]
fn var_hover_text_appends_proven_format_info() {
    super::super::install_surfaces();
    let source = "set fmt \"%-20s %d\"\nformat $fmt a 1\n";
    let analysis = super::analyse(source);
    let (line, character) = super::position_of(source, "$fmt");
    let text = hover(
        source,
        line,
        character,
        &analysis,
        analysis.resolved_registry(),
    )
    .expect("variable format hover")
    .value;
    assert!(text.contains("**Variable** `fmt`"), "{text}");
    assert!(text.contains("**Format string**"), "{text}");
}
