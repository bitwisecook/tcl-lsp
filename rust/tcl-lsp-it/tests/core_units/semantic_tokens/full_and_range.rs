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
use tcl_lsp_core::semantic_tokens::range;
fn reg() -> CommandRegistry {
    CommandRegistry::build_default()
}

#[test]
fn semantic_tokens_are_dialect_aware_via_expand_syntax() {
    super::super::install_surfaces();
    // The provider re-segments
    // under the document dialect.  In `foo {*}$x`, on 8.5+ the `{*}`
    // is the expansion operator (consumed — not a highlighted word),
    // but on 8.4 it is a literal braced string `{*}`, which adds an
    // extra `string` token.  So the packed token stream is longer on
    // 8.4.
    let src = "foo {*}$x\n";
    let on_90 = full(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile(),
        reg().facts(),
    )
    .data;
    let on_84 = full(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
        reg().facts(),
    )
    .data;
    assert!(
        on_84.len() > on_90.len(),
        "8.4 keeps `{{*}}` as a highlighted string token (longer stream): \
         8.4={} 9.0={}",
        on_84.len(),
        on_90.len(),
    );
}

#[test]
fn full_returns_non_empty_data_for_simple_proc() {
    super::super::install_surfaces();
    let s = full("proc foo {} {}\n", tcl(), reg().facts());
    // Should have at least: `proc` (keyword), `foo`
    // (function), `{}` (string), `{}` (string).
    assert!(!s.data.is_empty(), "{:?}", s.data);
    // 5 ints per token.
    assert_eq!(s.data.len() % 5, 0);
}

#[test]
fn empty_source_returns_empty_data() {
    super::super::install_surfaces();
    assert_eq!(full("", tcl(), reg().facts()).data, [] as [u32; 0]);
}

#[test]
fn range_filters_tokens_outside_window() {
    super::super::install_surfaces();
    // Three commands on three lines.  Range covers only
    // line 1 — the line-0 and line-2 tokens should drop.
    let src = "set a 1\nset b 2\nset c 3\n";
    let full_data = full(src, tcl(), reg().facts());
    let line1_only = range(
        src,
        tcl(),
        tcl_ide_model::positions::LspRange {
            start_line: 1,
            start_character: 0,
            end_line: 1,
            end_character: 10,
        },
        reg().facts(),
    );
    // Each tcl line emits at least one classified token.
    // The range result must be strictly smaller than the
    // full result.
    assert!(line1_only.data.len() < full_data.data.len());
    assert!(line1_only.data.len().is_multiple_of(5));
    assert!(!line1_only.data.is_empty(), "{:?}", line1_only.data);
}

#[test]
fn range_keeps_entire_document_when_range_covers_it() {
    super::super::install_surfaces();
    let src = "proc foo {} { puts hi }\n";
    let full_data = full(src, tcl(), reg().facts());
    let wide = range(
        src,
        tcl(),
        tcl_ide_model::positions::LspRange {
            start_line: 0,
            start_character: 0,
            end_line: 99,
            end_character: 0,
        },
        reg().facts(),
    );
    assert_eq!(wide.data, full_data.data);
}

#[test]
fn range_excludes_token_at_exact_end_position() {
    super::super::install_surfaces();
    // LSP ranges are
    // half-open [start, end), so a token starting exactly
    // at `end` is OUTSIDE the range.
    let src = "set a 1\nset b 2\n";
    // Range whose end exactly coincides with line 1, col 0
    // (the `set` of the second command).  That token should
    // not appear in the range result.
    let r = range(
        src,
        tcl(),
        tcl_ide_model::positions::LspRange {
            start_line: 0,
            start_character: 0,
            end_line: 1,
            end_character: 0,
        },
        reg().facts(),
    );
    // The full document has at least one line-1 token at col
    // 0 (the `set` of `set b 2`).  The half-open range must
    // exclude it; the range data must therefore be strictly
    // shorter than the full data.
    let full_data = full(src, tcl(), reg().facts());
    assert!(
        r.data.len() < full_data.data.len(),
        "range data {} should drop the line-1 token; full data {}",
        r.data.len(),
        full_data.data.len(),
    );
}
