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

//! Procedure cards: signatures, namespace-aware resolution, ensemble subcommands, docstrings and command heads.

use super::*;

// namespace-aware proc resolution (C Tcl `Tcl_FindCommand` order)

// docstring formatting

#[test]
fn format_docstring_renders_brief_param_return_tags() {
    let raw = concat!(
        "@brief Greet someone\n",
        "Free-form description\n",
        "spanning two lines.\n",
        "@param name the person's name\n",
        "@param greeting optional greeting prefix\n",
        "@return the formatted greeting\n",
    );
    let rendered = format_docstring(raw);
    assert!(rendered.contains("Greet someone"), "{rendered}");
    assert!(rendered.contains("Free-form description"), "{rendered}");
    assert!(rendered.contains("**Parameters:**"), "{rendered}");
    assert!(
        rendered.contains("- **name** \u{2014} the person's name"),
        "{rendered}",
    );
    assert!(
        rendered.contains("- **greeting** \u{2014} optional greeting prefix"),
        "{rendered}",
    );
    assert!(
        rendered.contains("**Returns:** the formatted greeting"),
        "{rendered}",
    );
}

#[test]
fn format_docstring_drops_decoration_lines() {
    // Pure-decoration lines (`.....`, `-----`) shouldn't
    // pollute the description block.
    let raw = "..........\nA description.\n..........\n";
    let rendered = format_docstring(raw);
    assert_eq!(rendered, "A description.");
}

#[test]
fn format_docstring_passes_through_plain_text() {
    let raw = "Just a free-form description.\nNo tags here.\n";
    let rendered = format_docstring(raw);
    assert!(rendered.contains("Just a free-form description"));
    assert!(rendered.contains("No tags here"));
}

#[test]
fn format_docstring_handles_param_without_description() {
    let raw = "@param naked\n";
    let rendered = format_docstring(raw);
    assert!(
        rendered.contains("- **naked**"),
        "expected bare param entry; got {rendered}",
    );
    // No trailing em-dash since there's no description.
    assert!(!rendered.contains("**naked** \u{2014}"), "{rendered}");
}

// tcl::OptProc — the `opt` package's automatic-option-parsing proc
// definer: hover on either the declaration or a
// call site must show the real `args`-only signature, never
// `optlist`'s own literal text.

// Hover shares `definition()`'s command-resolution seam, so it shares
// both of its gates — the command-position gate and the
// resolved-indirect-head preference.
