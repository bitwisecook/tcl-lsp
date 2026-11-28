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

mod builtin_commands;
mod embedded_operands;
mod format_specifiers;
mod pattern_syntax;
mod procedures;
mod variables;

use super::*;

#[test]
fn standalone_reference_cursor_uses_explicit_selected_grammar_and_utf16_geometry() {
    // Implementation contract: naming.core.selected-variable-cursor-syntax
    // docs/design/analysis/name-resolution-proofs/selected-variable-cursor-syntax.md
    let source = "puts café🙂 ${a{b}c} ${cash$name} ${scalar(open)tail}";
    let prefix = "puts café🙂 ";
    let character = u32::try_from(prefix.encode_utf16().count() + 2).unwrap();
    for style in [
        tcl_dialect::BracedVarStyle::FirstClose,
        tcl_dialect::BracedVarStyle::Tcl9Nesting,
    ] {
        let config = tcl_lexer::LexerConfig {
            braced_var: style,
            ..Default::default()
        };
        assert_eq!(
            find_var_at_position_with_config(source, 0, character, config).as_deref(),
            Some(if style.nests() { "a{b}c" } else { "a{b" }),
        );
        let dollar = u32::try_from(
            source[..source.find("$name").unwrap()]
                .encode_utf16()
                .count(),
        )
        .unwrap();
        assert_eq!(
            find_var_at_position_with_config(source, 0, dollar, config).as_deref(),
            Some("cash$name")
        );
        let tail = u32::try_from(
            source[..source.find("scalar(open)").unwrap()]
                .encode_utf16()
                .count(),
        )
        .unwrap();
        assert_eq!(
            find_var_at_position_with_config(source, 0, tail, config).as_deref(),
            Some("scalar(open)tail")
        );
    }
}

fn position_of(source: &str, needle: &str) -> (u32, u32) {
    let offset = source.find(needle).expect("test cursor text");
    let before = &source[..offset];
    let line = u32::try_from(before.bytes().filter(|b| *b == b'\n').count()).unwrap();
    let column = u32::try_from(
        before
            .rsplit_once('\n')
            .map_or(before, |(_, tail)| tail)
            .len(),
    )
    .unwrap();
    (line, column)
}

#[test]
fn find_word_span_returns_none_at_eol() {
    // Position one past the line's last char yields None.
    let src = "proc foo {} {}\n";
    let line = src.split('\n').next().unwrap();
    let len = u32::try_from(line.chars().count()).expect("len fits u32");
    assert!(find_word_span_at_position(src, 0, len).is_none());
}

#[test]
fn smoke_find_word_span_extracts_word_under_cursor() {
    // Cursor on the 'r' of `proc`.
    let src = "proc greet {} {}\n";
    let (word, start, end) = find_word_span_at_position(src, 0, 1).unwrap();
    assert_eq!(word, "proc");
    assert_eq!(start, 0);
    assert_eq!(end, 4);
}

#[test]
fn find_word_span_stops_at_dollar_sign() {
    // `$var` — `$` is in `_WORD_DELIMS`, so a cursor inside
    // `var` should yield just `var`.
    let src = "set x $var\n";
    let (word, start, end) = find_word_span_at_position(src, 0, 8).unwrap();
    assert_eq!(word, "var");
    assert_eq!(start, 7);
    assert_eq!(end, 10);
}

#[test]
fn smoke_find_var_at_position_recognises_dollar_ref() {
    // Cursor inside `$var`.
    let src = "set x $var\n";
    assert_eq!(find_var_at_position(src, 0, 8), Some("var".to_owned()));
}

#[test]
fn find_var_at_position_returns_none_for_bare_word() {
    let src = "set x 1\n";
    assert!(find_var_at_position(src, 0, 4).is_none());
}

#[test]
fn find_var_at_position_resolves_second_var_of_concatenation() {
    // `set z $x$y` — a cursor on `y` must resolve `y`, not
    // walk left across the `$` to the first variable `x`.
    let src = "set z $x$y\n";
    // Columns: s(0)e(1)t(2) (3)z(4) (5)$(6)x(7)$(8)y(9)
    assert_eq!(find_var_at_position(src, 0, 9), Some("y".to_owned())); // on `y`
    assert_eq!(find_var_at_position(src, 0, 7), Some("x".to_owned())); // on `x`
    // Three-way concatenation resolves the middle var too.
    let src3 = "set w $a$b$c\n";
    assert_eq!(find_var_at_position(src3, 0, 9), Some("b".to_owned()));
}

#[test]
fn find_var_at_position_stops_at_lone_colon() {
    // `$host:$port` — a lone `:` is not part of the variable name (Tcl
    // substitutes only `$host`); it must not be pulled in as `host:`
    // (issue 183).
    let src = "puts $host:$port\n";
    // Columns: p0 u1 t2 s3 (4) $5 h6 o7 s8 t9 :10 $11 ...
    assert_eq!(find_var_at_position(src, 0, 7), Some("host".to_owned()));
    // The `::` qualifier IS part of the name, and a full colon run stays.
    let src2 = "puts $a::b:$c\n";
    assert_eq!(find_var_at_position(src2, 0, 7), Some("a::b".to_owned()));
    let src3 = "puts $a:::b\n";
    assert_eq!(find_var_at_position(src3, 0, 7), Some("a:::b".to_owned()));
}

#[test]
fn find_var_at_position_recognises_braced_form() {
    // Cursor on the `r` inside `${var}`.  The braced form
    // should still resolve to `"var"` so rename and hover
    // can find the symbol.
    let src = "set x ${var}\n";
    assert_eq!(find_var_at_position(src, 0, 9), Some("var".to_owned()));
    // Cursor immediately after the opening `${` (start of name).
    assert_eq!(find_var_at_position(src, 0, 8), Some("var".to_owned()));
    // Cursor on the closing `}` itself — the inner name is
    // still resolvable as long as the cursor sits inside the
    // braces inclusive of the close brace.
    assert_eq!(find_var_at_position(src, 0, 11), Some("var".to_owned()));
}

/// `pos_of` — (line, character) of the `occurrence`-th `needle`.
fn pos_of(src: &str, needle: &str, occurrence: usize) -> (u32, u32) {
    let mut start = 0;
    for _ in 0..occurrence {
        let idx = src[start..].find(needle).expect("needle not found") + start;
        start = idx + 1;
    }
    let idx = start - 1;
    let prefix = &src[..idx];
    let line = u32::try_from(prefix.matches('\n').count()).unwrap();
    let col = u32::try_from(idx - prefix.rfind('\n').map_or(0, |n| n + 1)).unwrap();
    (line, col)
}

// IP address hover

#[test]
fn ip_hover_classifies_private_ipv4() {
    let t = ip_address_hover_text("10.0.0.1").expect("hover");
    assert!(t.contains("IPv4 address"), "{t}");
    assert!(t.contains("Private (RFC 1918)"), "{t}");
}

#[test]
fn ip_hover_classifies_loopback() {
    let t = ip_address_hover_text("127.0.0.1").expect("hover");
    assert!(t.contains("Loopback"), "{t}");
}

#[test]
fn ip_hover_classifies_public_ipv4() {
    let t = ip_address_hover_text("8.8.8.8").expect("hover");
    assert!(t.contains("Public"), "{t}");
}

#[test]
fn ip_hover_renders_cidr_prefix() {
    let t = ip_address_hover_text("10.0.0.0/8").expect("hover");
    assert!(t.contains("CIDR network: `10.0.0.0/8`"), "{t}");
}

#[test]
fn ip_hover_classifies_ipv6_loopback() {
    let t = ip_address_hover_text("::1").expect("hover");
    assert!(t.contains("IPv6 address"), "{t}");
    assert!(t.contains("Loopback"), "{t}");
}

#[test]
fn ip_hover_detects_ipv4_mapped_ipv6() {
    let t = ip_address_hover_text("::ffff:192.0.2.1").expect("hover");
    assert!(t.contains("IPv4-mapped"), "{t}");
}

#[test]
fn ip_hover_rejects_non_ip_strings() {
    assert!(ip_address_hover_text("hello").is_none());
    assert!(ip_address_hover_text("256.256.256.256").is_none());
    assert!(ip_address_hover_text("not.an.ip.address").is_none());
}
