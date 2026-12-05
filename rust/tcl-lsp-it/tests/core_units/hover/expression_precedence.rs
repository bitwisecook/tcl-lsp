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

fn hover_at(source: &str, dialect: &str, needle: &str) -> Option<String> {
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, dialect);
    let offset = source.find(needle)?;
    let character = u32::try_from(offset).ok()?;
    tcl_ide_assist::hover::hover(source, 0, character, &analysis, None).map(|hover| hover.value)
}

#[test]
fn operator_hover_draws_the_parse_tree() {
    super::super::install_surfaces();
    let text = hover_at("if {$c & 0xff == 0x81} {puts x}", "tcl8.6", "&").unwrap();
    assert!(text.contains("$c & (0xff == 0x81)"), "{text}");
    assert!(
        text.contains("&  (precedence 5)  ◀\n├─ $c\n└─ ==  (precedence 6)"),
        "{text}"
    );
}

#[test]
fn irules_word_operator_hover() {
    super::super::install_surfaces();
    let source =
        "when HTTP_REQUEST { if {[HTTP::uri] starts_with \"/a\" and $x} { log local0. y } }";
    let text = hover_at(source, "f5-irules", "and").unwrap();
    assert!(text.contains("and  (precedence 2)  ◀"), "{text}");
    assert!(text.contains("starts_with  (precedence 6)"), "{text}");
}

#[test]
fn operands_keep_their_own_hover() {
    super::super::install_surfaces();
    let text = hover_at("if {$c & 0xff == 0x81} {puts x}", "tcl8.6", "0xff");
    assert!(text.is_none_or(|text| !text.contains("Expression precedence")));
}
