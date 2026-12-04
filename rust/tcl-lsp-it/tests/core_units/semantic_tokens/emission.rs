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
fn reg() -> CommandRegistry {
    CommandRegistry::build_default()
}
fn token_kind(name: &str) -> u32 {
    u32::try_from(
        legend_token_types()
            .iter()
            .position(|item| *item == name)
            .unwrap(),
    )
    .unwrap()
}
fn decode_full(
    src: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: &CommandRegistry,
) -> Vec<(u32, u32, u32, u32, u32)> {
    let st = full(src, dialect, registry.facts());
    let mut line = 0u32;
    let mut col = 0u32;
    let mut out = Vec::new();
    for c in st.data.chunks(5) {
        let (dl, dc, len, kind, mods) = (c[0], c[1], c[2], c[3], c[4]);
        if dl > 0 {
            line += dl;
            col = dc;
        } else {
            col += dc;
        }
        out.push((line, col, len, kind, mods));
    }
    out
}

#[test]
fn comment_inside_multiline_string_is_not_a_comment() {
    super::super::install_surfaces();
    // A `#`-first line inside a multi-line `"…"` string is string text,
    // not a command comment — it must not emit a Comment token (which
    // would overlap the `$x` variable substitution).
    let src = "append s \"line1\n# not a comment $x\nline3\"\n";
    let toks = decode_full(src, tcl(), &reg());
    assert!(
        !toks
            .iter()
            .any(|(_, _, _, k, _)| *k == token_kind("comment")),
        "a `#` inside a string must not be a comment; got {toks:?}"
    );
    // A real comment still is one.
    let toks = decode_full("# real\nset x 1\n", tcl(), &reg());
    assert!(
        toks.iter()
            .any(|(_, _, _, k, _)| *k == token_kind("comment")),
        "expected a real comment token; got {toks:?}"
    );
}

#[test]
fn comments_classified_as_comment() {
    super::super::install_surfaces();
    let s = full("# this is a comment\nset x 1\n", tcl(), reg().facts());
    // The first token should be the comment.
    assert_eq!(s.data[3], token_kind("comment"), "{:?}", s.data);
}

#[test]
fn semantic_token_lengths_use_utf16_code_units() {
    super::super::install_surfaces();
    let data = full("# 😀x\n", tcl(), reg().facts()).data;
    assert_eq!(
        &data[..5],
        &[0, 0, 5, token_kind("comment"), 0],
        "comment token length must count the emoji as two UTF-16 code units",
    );
}

#[test]
fn many_comment_lines_do_not_drift_out_of_bounds() {
    // Hand-incrementing a byte cursor to the end of each comment line
    // while the `chars()` iterator advances one char drifts the cursor past
    // the buffer and slices out of bounds (panic) on files with several
    // comment lines.
    use std::fmt::Write as _;
    super::super::install_surfaces();
    let mut src = String::new();
    for i in 0..40 {
        let _ = writeln!(src, "# comment line number {i} with some padding text");
    }
    src.push_str("set x 1\n");
    src.push_str("# trailing comment after code, no final newline");
    let st = full(&src, tcl(), reg().facts()); // must not panic
    let comments = st
        .data
        .chunks(5)
        .filter(|c| c[3] == token_kind("comment"))
        .count();
    assert_eq!(comments, 41, "expected one token per comment line");
}
