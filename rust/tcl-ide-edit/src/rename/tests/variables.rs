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

//! Variable renames: declarations and reads, global aliases, braced and array references and reference replacement.

use super::build_var_ref_replacement;
use tcl_lexer::word_span_at;
use tcl_syntax::naming::split_element_ref;

// brace-ref escaping

#[test]
fn var_ref_edit_span_extends_the_ordinary_braced_form() {
    let src = "${x}";
    // The lexer's own span for a non-degenerate name stops one byte
    // short of the closing `}` (see `word_span_at`'s contract).
    assert_eq!(
        word_span_at(src, tcl_lexer::Span::new(0, 3)),
        tcl_lexer::Span::new(0, 4)
    );
}

#[test]
fn var_ref_edit_span_leaves_the_degenerate_empty_name_span_untouched() {
    // `${}` immediately followed by a literal (unrelated) `}` — the
    // pathological case that would fool a naive "does the next byte
    // look like `}`" check. The lexer already extends `${}`'s own
    // span to include its closing brace, so `var_ref_edit_span` must
    // recognise the degenerate case and stop, not also swallow the
    // following literal `}` into the edit range.
    let src = "${}}";
    assert_eq!(
        word_span_at(src, tcl_lexer::Span::new(0, 3)),
        tcl_lexer::Span::new(0, 3)
    );
}

#[test]
fn var_ref_edit_span_extends_a_tcl9_nested_brace_name() {
    // `${a{b}}` names `a{b}` (Tcl 9's brace-nesting rule) — the span
    // stops before the *outer* `}`, one byte short, same as the
    // ordinary case.
    let src = "${a{b}}";
    assert_eq!(
        word_span_at(src, tcl_lexer::Span::new(0, 6)),
        tcl_lexer::Span::new(0, 7)
    );
}

#[test]
fn var_ref_edit_span_covers_a_braced_name_word() {
    // A braced *name* word (`set {a b} 1`) follows the same inner-end
    // convention as `${…}`, so an edit range that stops short leaves the
    // `}` orphaned after the replacement.  `word_span_at` covers every
    // delimited shape, so both are widened the same way.
    let src = "set {a b} 1";
    assert_eq!(&src[4..8], "{a b");
    assert_eq!(
        word_span_at(src, tcl_lexer::Span::new(4, 8)),
        tcl_lexer::Span::new(4, 9)
    );
}

#[test]
fn var_ref_edit_span_leaves_an_empty_braced_word_untouched() {
    // The universal discriminator: an empty `{}` whose span already
    // covers its own closer, with the enclosing body's `}` right after.
    let src = "proc p {} {}";
    assert_eq!(
        word_span_at(src, tcl_lexer::Span::new(7, 9)),
        tcl_lexer::Span::new(7, 9)
    );
}

#[test]
fn var_ref_edit_span_leaves_non_braced_forms_untouched() {
    let src = "$x";
    let span = tcl_lexer::Span::new(0, 2);
    assert_eq!(word_span_at(src, span), span);
}

#[test]
fn var_ref_edit_span_leaves_an_unterminated_reference_untouched() {
    // No closing brace anywhere in the source to extend to.
    let src = "${x";
    let span = tcl_lexer::Span::new(0, 3);
    assert_eq!(word_span_at(src, span), span);
}

#[test]
fn build_var_ref_replacement_handles_all_forms() {
    // Pure helper exercise — bare `$x`, braced `${x}`, and
    // qualified forms all produce the right replacement text.
    // Namespace-qualified refs preserve the prefix so e.g.
    // `$ns::z` → `$ns::c` even if the analyser doesn't yet
    // surface namespace-scoped variable lookups (the helper
    // is the building block; the lookup side isn't wired
    // yet).
    let src = "  $x  ${y}  $ns::z  ${ns::w}  ";
    let span_x = tcl_lexer::Span::new(2, 4);
    let span_braced_y = tcl_lexer::Span::new(6, 10);
    let span_qualified_z = tcl_lexer::Span::new(12, 18);
    let span_braced_w = tcl_lexer::Span::new(20, 28);
    assert_eq!(
        build_var_ref_replacement(src, span_x, "a", tcl_lexer::LexerConfig::default()).unwrap(),
        "$a"
    );
    assert_eq!(
        build_var_ref_replacement(src, span_braced_y, "b", tcl_lexer::LexerConfig::default())
            .unwrap(),
        "${b}"
    );
    assert_eq!(
        build_var_ref_replacement(
            src,
            span_qualified_z,
            "c",
            tcl_lexer::LexerConfig::default()
        )
        .unwrap(),
        "$ns::c"
    );
    assert_eq!(
        build_var_ref_replacement(src, span_braced_w, "d", tcl_lexer::LexerConfig::default())
            .unwrap(),
        "${ns::d}"
    );
}

#[test]
fn build_var_ref_replacement_preserves_array_index() {
    // Renaming the base array variable must keep the element
    // index: `$arr(idx)` → `$data(idx)`, not `$data`.
    let src = "$arr(idx)  $arr($i)  $ns::a(k)";
    assert_eq!(
        build_var_ref_replacement(
            src,
            tcl_lexer::Span::new(0, 9),
            "data",
            tcl_lexer::LexerConfig::default()
        )
        .unwrap(),
        "$data(idx)"
    );
    // A substituted index is copied verbatim (the inner `$i`
    // reference is renamed on its own if `i` is renamed).
    assert_eq!(
        build_var_ref_replacement(
            src,
            tcl_lexer::Span::new(11, 19),
            "data",
            tcl_lexer::LexerConfig::default()
        )
        .unwrap(),
        "$data($i)"
    );
    // Namespace prefix + array index together.
    assert_eq!(
        build_var_ref_replacement(
            src,
            tcl_lexer::Span::new(21, 30),
            "b",
            tcl_lexer::LexerConfig::default()
        )
        .unwrap(),
        "$ns::b(k)"
    );
}

#[test]
fn build_var_ref_replacement_preserves_array_index_in_braced_form() {
    // `${arr(idx)}` is recorded against base `arr`, so renaming it
    // must keep the index inside the braces: `${data(idx)}`.
    let src = "${arr(idx)}  ${ns::a(k)}";
    assert_eq!(
        build_var_ref_replacement(
            src,
            tcl_lexer::Span::new(0, 11),
            "data",
            tcl_lexer::LexerConfig::default()
        )
        .unwrap(),
        "${data(idx)}"
    );
    assert_eq!(
        build_var_ref_replacement(
            src,
            tcl_lexer::Span::new(13, 23),
            "b",
            tcl_lexer::LexerConfig::default()
        )
        .unwrap(),
        "${ns::b(k)}"
    );
}

#[test]
fn original_reference_replacement_preserves_closed_elements_and_scalar_parentheses() {
    // Implementation contract: naming.core.selected-variable-cursor-syntax
    // docs/design/analysis/name-resolution-proofs/selected-variable-cursor-syntax.md
    for style in [
        tcl_dialect::BracedVarStyle::FirstClose,
        tcl_dialect::BracedVarStyle::Tcl9Nesting,
    ] {
        let config = tcl_lexer::LexerConfig {
            braced_var: style,
            ..Default::default()
        };
        for (source, expected) in [
            ("${scalar(open}", "${new}"),
            ("${scalar(open)tail}", "${new}"),
            ("${arr(first(second)}", "${new(first(second)}"),
            ("${cash$name}", "${new}"),
            ("${café🙂}", "${new}"),
            ("$arr($idx)", "$new($idx)"),
            ("${ns::arr(k)}", "${ns::new(k)}"),
        ] {
            let span = tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap());
            assert_eq!(
                build_var_ref_replacement(source, span, "new", config).as_deref(),
                Some(expected)
            );
        }
        for source in ["${missing", "$a tail", "${a}(tail)", "not_a_reference"] {
            let span = tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap());
            assert!(build_var_ref_replacement(source, span, "new", config).is_none());
        }
        assert!(
            build_var_ref_replacement("$a", tcl_lexer::Span::new(0, 9), "new", config).is_none()
        );
    }
    assert_eq!(split_element_ref("scalar(open"), None);
    assert_eq!(split_element_ref("scalar(open)tail"), None);
}
