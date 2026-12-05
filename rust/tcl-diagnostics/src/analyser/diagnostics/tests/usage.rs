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

//! The single-command shape lints: unbraced words, non-ASCII and bidirectional text, literal contents, variable-name arguments and expression rewrites.

use super::*;

#[test]
fn subnet_mask_helpers() {
    assert!(is_valid_subnet_mask(255, 255, 255, 0));
    assert!(is_valid_subnet_mask(0, 0, 0, 0));
    assert!(!is_valid_subnet_mask(255, 255, 255, 1));
    assert!(looks_like_subnet_mask(255, 255, 255, 1));
    assert!(!looks_like_subnet_mask(10, 0, 0, 1)); // ordinary IP
    // 24 leading 1-bits → /24.
    assert_eq!(
        nearest_valid_mask(255, 255, 255, 1).as_deref(),
        Some("255.255.255.0")
    );
}
#[test]
fn dotted_quad_scanner_matches_regex_behaviour() {
    let q = |t, n| {
        super::super::find_dotted_quads(t, n)
            .into_iter()
            .map(|q| (q.start, q.octets))
            .collect::<Vec<_>>()
    };
    // A clean quad is found with its octet substrings and start.
    assert_eq!(q("ip 192.168.1.1!", 3), vec![(3, ["192", "168", "1", "1"])]);
    // A 4-digit octet defeats the 3-digit cap (no leading boundary
    // realignment), exactly like `\b\d{1,3}`.
    assert_eq!(q("1234.1.1.1", 3), [] as [(usize, [&str; 4]); 0]);
    // The 4-digit cap accepts `999` and a 4-digit octet.
    assert_eq!(q("192.168.1.999", 4), vec![(0, ["192", "168", "1", "999"])]);
    // Two quads, non-overlapping; an embedding word char blocks the
    // boundary (`a10.0.0.1` has no leading `\b`).
    assert_eq!(q("a10.0.0.1", 3), [] as [(usize, [&str; 4]); 0]);
}

#[test]
fn is_benign_unicode_matches_reference() {
    for cp in [
        0x00E9, 0x00B0, 0x00B5, 0x2212, 0x4E2D, 0xFFFD, 0x2014, 0x2026,
    ] {
        assert!(
            super::super::is_benign_unicode(char::from_u32(cp).unwrap()),
            "U+{cp:04X}"
        );
    }
    for cp in [0x200B, 0x00A0, 0x0007, 0x202E] {
        assert!(
            !super::super::is_benign_unicode(char::from_u32(cp).unwrap()),
            "U+{cp:04X}"
        );
    }
}

#[test]
fn first_nested_expr_finds_bracketed_expr() {
    assert_eq!(first_nested_expr("{[expr {$x}]}"), Some((1, 11)));
    assert_eq!(first_nested_expr("{$x + 1}"), None);
    assert_eq!(first_nested_expr("[express]"), None); // not `expr` + ws
    // Nested inside another command substitution → not a top-level expr.
    assert_eq!(first_nested_expr("{[myCmd [expr {1+1}]]}"), None);
    // Top-level expr alongside another bracket sub is still found.
    assert_eq!(first_nested_expr("{[a] + [expr {$x}]}"), Some((7, 17)));
}
