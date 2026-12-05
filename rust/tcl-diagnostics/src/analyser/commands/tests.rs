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

#[test]
fn document_image_reuse_preserves_full_bytes_channel_and_line_positions() {
    for source in ["", "set x 1\r\nputs $x\r", "café\nλ", "a\0b"] {
        let expected = tcl_lexer::SourceImage::document(source);
        let native = tcl_lexer::SourceImage::native(source.as_bytes());
        let changed = tcl_lexer::SourceImage::document(&format!("{source}different"));
        let reused = original_document_source_image(source, Some(&expected));
        assert!(Arc::ptr_eq(
            &reused.shared_bytes(),
            &expected.shared_bytes()
        ));
        for retained in [None, Some(&expected), Some(&native), Some(&changed)] {
            let actual = original_document_source_image(source, retained);
            assert_eq!(actual, expected);
            assert_eq!(actual.channel(), tcl_lexer::SourceChannel::Document);
            let actual_map = actual.source_map();
            let expected_map = expected.source_map();
            for offset in 0..=source.len() {
                let offset = u32::try_from(offset).unwrap();
                assert_eq!(
                    actual_map.position_at(offset),
                    expected_map.position_at(offset)
                );
            }
        }
    }
}

#[test]
fn scan_nested_command_heads_simple() {
    let out = scan_nested_command_heads("[helper $x]");
    assert_eq!(out, vec![("helper".to_string(), 1)]);
}

#[test]
fn scan_nested_command_heads_nested() {
    // [outer [inner $x]]
    let out = scan_nested_command_heads("[outer [inner $x]]");
    assert_eq!(
        out,
        vec![("outer".to_string(), 1), ("inner".to_string(), 8)]
    );
}

/// Depth coverage: `scan_nested_command_heads` self-recurses once per
/// nested `[…]` substitution inside a single word's raw text, and
/// `collect_segment_recursive` / `collect_substitution_segments` mutually
/// recurse the same way. Both axes are unbounded without their own caps,
/// independent of the statement-tree `MAX_BODY_DEPTH` cap, and overflow the
/// native stack (SIGABRT) in the low thousands of levels on a 2 MiB
/// thread. 3000 is past that crash range and past `MAX_BRACKET_TEXT_DEPTH`
/// (256); the assertion is that each returns.
#[test]
fn deeply_nested_command_head_scans_survive() {
    // `[a [a [a … [a x] … ]]]` nested bracket substitutions drive the
    // direct Tier 1B text scanner.
    let mut brackets = "x".to_owned();
    for _ in 0..3000 {
        brackets = format!("[a {brackets}]");
    }
    let _ = scan_nested_command_heads(&brackets);

    // `a [a [a … [x] … ]]` — each level is a literal-headed command whose
    // argument holds the next `[…]` substitution — drives the
    // `collect_segment_recursive` / `collect_substitution_segments` mutual
    // recursion directly (isolated from the full analyser pipeline).
    let mut nested = "x".to_owned();
    for _ in 0..3000 {
        nested = format!("a [{nested}]");
    }
    let config = LexerConfig::for_dialect("tcl8.6");
    let sm = SourceMap::new(&nested);
    let analysis = crate::analyser::types::AnalysisResult::default();
    let mut out = Vec::new();
    for seg in tcl_source::segment::segment_commands_with_offset_and_config(&nested, 0, config) {
        collect_segment_recursive(&sm, &analysis, seg, config, &mut out, 0);
    }
}

#[test]
fn scan_nested_command_heads_inside_quoted_string() {
    // "got [count $items]" — quotes don't interfere with [
    // ``count`` starts at byte 6 (after ``"got [``).
    let out = scan_nested_command_heads("\"got [count $items]\"");
    assert_eq!(out, vec![("count".to_string(), 6)]);
}

#[test]
fn scan_nested_command_heads_skips_braced_regions() {
    // Braced regions are opaque — `[` inside `{...}` doesn't count.
    // ``real`` starts at byte 15 (after ``{[not_a_cmd]} [``).
    let out = scan_nested_command_heads("{[not_a_cmd]} [real]");
    assert_eq!(out, vec![("real".to_string(), 15)]);
}

#[test]
fn scan_nested_command_heads_skips_backslash_escape() {
    // \[foo\] is a literal pair, not a substitution.
    // ``bar`` starts at byte 9 (after ``\\[foo\\] [``).
    let out = scan_nested_command_heads("\\[foo\\] [bar]");
    assert_eq!(out, vec![("bar".to_string(), 9)]);
}

#[test]
fn scan_nested_command_heads_no_match_for_pure_var_head() {
    // [$cmd args] — head is a variable substitution, not a name
    let out = scan_nested_command_heads("[$cmd args]");
    assert_eq!(out, [] as [(std::string::String, u32); 0]);
}

#[test]
fn scan_nested_command_heads_no_match_for_unclosed() {
    // Unclosed [ — returns nothing (recovery is segmenter's job)
    let out = scan_nested_command_heads("[lindex $x 0");
    assert_eq!(out, [] as [(std::string::String, u32); 0]);
}

#[test]
fn scan_nested_command_heads_two_independent_substs() {
    // [a $x] [b $y]
    let out = scan_nested_command_heads("[a $x] [b $y]");
    assert_eq!(out, vec![("a".to_string(), 1), ("b".to_string(), 8)]);
}

#[test]
fn process_empty_argv_is_no_op() {
    let mut a = Analyser::new();
    a.process_command(&[], &[], &[], &[], &[]);
    // No panic, no state mutation.
}
