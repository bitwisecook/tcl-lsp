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

//! The taint of a word: literal reference names, escape grammar, retained source words, interpolation and deep nesting.

use super::*;

#[test]
fn taint_escape_fragments_use_the_selected_release_escape_grammar() {
    let before = backslash_subst_in(r"\x4142", tcl_dialect::EscapeSyntax::Tcl84);
    let after = backslash_subst_in(r"\x4142", tcl_dialect::EscapeSyntax::Tcl86);
    assert_ne!(before, after);
    assert_eq!(after, "A42");
}

#[test]
fn native_byte_escapes_cannot_become_unicode_text_provenance() {
    use tcl_dialect::EscapeSyntax;
    assert_eq!(decoded_text_fragment(r"\xff", EscapeSyntax::Jim), None);
    assert_eq!(
        decoded_text_fragment(r"\x41", EscapeSyntax::Jim).as_deref(),
        Some("A")
    );
    assert_eq!(
        decoded_text_fragment(r"\xff", EscapeSyntax::Tcl90).as_deref(),
        Some("ÿ")
    );
}
