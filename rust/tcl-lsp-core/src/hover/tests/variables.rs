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

use super::*;

#[test]
fn var_hover_text_appends_intrep_and_taint() {
    let var_def = VarDef {
        name: "x".to_owned(),
        definition_span: tcl_lexer::Span::new(0, 1),
        references: Vec::new(),
        warn_if_unused: false,
        array_indices: std::collections::BTreeSet::new(),
        link_target: None,
        link_target_span: None,
    };
    let text = var_hover_text(&var_def, Some("int"), Some("tainted (from I/O)"), None);
    assert!(text.contains("**Inferred intrep**: int"), "{text}");
    assert!(text.contains("**Taint**: tainted (from I/O)"), "{text}");
}

#[test]
fn var_hover_text_appends_proven_format_info() {
    let var_def = VarDef {
        name: "fmt".to_owned(),
        definition_span: tcl_lexer::Span::new(0, 1),
        references: Vec::new(),
        warn_if_unused: false,
        array_indices: std::collections::BTreeSet::new(),
        link_target: None,
        link_target_span: None,
    };
    let text = var_hover_text(&var_def, None, None, Some("**Format string**"));
    assert!(text.contains("**Variable** `fmt`"), "{text}");
    assert!(text.contains("**Format string**"), "{text}");
}
