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

//! Current receiver syntax and navigation through the public providers.

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_ide_names::method_receivers::original_instance_method_at_cursor;
use tcl_lexer::LexerConfig;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::model::ingress::{context_for_profile, profile_for_dialect};

fn analyse(source: &str, config: LexerConfig) -> AnalysisResult {
    crate::install_surfaces();
    let profile = profile_for_dialect("tcl");
    let registry = context_for_profile(profile);
    let input = ResolvedAnalysisInput::new(profile, profile, registry, config);
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}

fn receiver_at(
    source: &str,
    line: u32,
    character: u32,
    config: LexerConfig,
) -> Option<(String, String, bool)> {
    let analysis = analyse(source, config);
    original_instance_method_at_cursor(source, &analysis, line, character)
}

#[test]
fn instance_method_at_cursor_detects_dollar_head() {
    let src = "$d bark\n";
    let got = receiver_at(src, 0, 4, tcl_lexer::LexerConfig::default());
    assert_eq!(got, Some(("d".to_string(), "bark".to_string(), true)));
}

#[test]
fn instance_method_var_decoration_vectors_keep_unclosed_braces() {
    assert_eq!(
        receiver_at("${x} bark\n", 0, 5, tcl_lexer::LexerConfig::default()),
        Some(("x".to_string(), "bark".to_string(), true))
    );
    assert_eq!(
        receiver_at("$x bark\n", 0, 3, tcl_lexer::LexerConfig::default()),
        Some(("x".to_string(), "bark".to_string(), true))
    );
    assert_eq!(
        receiver_at("$arr(idx) bark\n", 0, 10, tcl_lexer::LexerConfig::default()),
        Some(("arr(idx)".to_string(), "bark".to_string(), true))
    );
    assert_eq!(
        receiver_at("$::a:::b bark\n", 0, 9, tcl_lexer::LexerConfig::default()),
        Some(("::a:::b".to_string(), "bark".to_string(), true))
    );
    assert_eq!(
        receiver_at("$foo::: bark\n", 0, 9, tcl_lexer::LexerConfig::default()),
        Some(("foo:::".to_string(), "bark".to_string(), true))
    );
    // The malformed source is tokenised before this feature sees it;
    // assert the shared codec's contract directly, while the following
    // feature-level test proves it cannot resolve the real `x` object.
    assert_eq!(tcl_syntax::naming::var_reference("${x"), "{x");
}

#[test]
fn instance_method_at_cursor_reports_bare_head_as_non_dollar() {
    // `foo bark` — a bare-word receiver (an object command); reported
    // with `is_dollar == false`.  Whether it actually resolves to a
    // class is decided later by `logical_receiver_candidate_at`.
    let src = "foo bark\n";
    assert_eq!(
        receiver_at(src, 0, 5, tcl_lexer::LexerConfig::default()),
        Some(("foo".to_string(), "bark".to_string(), false))
    );
}

#[test]
fn instance_method_at_cursor_extracts_a_substituted_head_verbatim() {
    // `[x] bark` — a command-substitution head is not a bare object
    // command, but this function only extracts the receiver text;
    // whether `[x]` names anything a caller can resolve is a semantic
    // question answered downstream by the original selected descriptor, not here. Rejecting every bracketed head
    // outright would also reject `[self]` / `[self object]`, TclOO's own
    // same-object dispatch spelling.
    let src = "[x] bark\n";
    assert_eq!(
        receiver_at(src, 0, 5, tcl_lexer::LexerConfig::default()),
        Some(("[x]".to_string(), "bark".to_string(), false))
    );
}

#[test]
fn instance_method_at_cursor_extracts_a_self_receiver_head_with_brackets_intact() {
    // `[self] m`. The brackets must survive
    // extraction: `parse_command_substitution` (and so
    // `original_internal_dispatch`) requires them.
    let src = "[self] mrun\n";
    assert_eq!(
        receiver_at(src, 0, 8, tcl_lexer::LexerConfig::default()),
        Some(("[self]".to_string(), "mrun".to_string(), false))
    );
}

#[test]
fn instance_method_at_cursor_still_rejects_a_malformed_bracket_head() {
    let source = "x] bark\n";
    let analysis = analyse(source, LexerConfig::default());
    assert_eq!(
        tcl_ide_nav::definition::definition(source, 0, 4, &analysis),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
}

// Method names with non-identifier characters.
// Oracle (tclsh 8.6.14 + 9.0.4): `method with-dash`, `method a.b`, and
// TIP 558's `<ReadProp-x>` / `<WriteProp-x>` all dispatch for real.

#[test]
fn instance_method_at_cursor_keeps_a_hyphenated_method_name_whole() {
    // TP — `-` is part of the method word, not a boundary.
    let src = "$d with-dash\n";
    assert_eq!(
        receiver_at(src, 0, 8, tcl_lexer::LexerConfig::default()),
        Some(("d".to_string(), "with-dash".to_string(), true))
    );
}

#[test]
fn instance_method_at_cursor_keeps_an_angle_bracketed_method_name_whole() {
    // TP — the TIP 558 property-accessor shape, cursor inside the name.
    let src = "my <ReadProp-colour>\n";
    assert_eq!(
        receiver_at(src, 0, 8, tcl_lexer::LexerConfig::default()),
        Some(("my".to_string(), "<ReadProp-colour>".to_string(), false))
    );
}

#[test]
fn instance_method_at_cursor_keeps_a_dotted_method_name_whole() {
    // TP — `method a.b` dispatches in real Tcl; `.` is not a boundary.
    let src = "$d a.b\n";
    assert_eq!(
        receiver_at(src, 0, 4, tcl_lexer::LexerConfig::default()),
        Some(("d".to_string(), "a.b".to_string(), true))
    );
}

#[test]
fn instance_method_at_cursor_rejects_subtraction_in_an_expression() {
    // TN — `$x-1` is arithmetic. The whole `x-1` run is one word whose
    // head slice is a bare `$`, so nothing dispatches.
    let src = "expr {$x-1}\n";
    assert_eq!(
        receiver_at(src, 0, 8, tcl_lexer::LexerConfig::default()),
        None
    );
    assert_eq!(
        receiver_at(src, 0, 9, tcl_lexer::LexerConfig::default()),
        None
    );
}

#[test]
fn instance_method_at_cursor_rejects_a_bare_comparison_operator() {
    // TN — `expr {$a < $b}` must not read as `$a` dispatching `<`:
    // the word carries no alphanumeric content.
    let src = "expr {$a < $b}\n";
    assert_eq!(
        receiver_at(src, 0, 9, tcl_lexer::LexerConfig::default()),
        None
    );
}

#[test]
fn configured_method_heads_require_the_whole_variable_operand() {
    // naming.core.original-source-instance-completion
    // docs/design/analysis/name-resolution-proofs/core-original-source-instance-completion.md
    let method = |head: &str, config| {
        let source = format!("{head} longMethod\n");
        let character = u32::try_from(
            source[..source.find("longMethod").unwrap()]
                .encode_utf16()
                .count(),
        )
        .unwrap();
        receiver_at(&source, 0, character, config)
    };
    let first = tcl_lexer::LexerConfig {
        braced_var: tcl_dialect::BracedVarStyle::FirstClose,
        ..tcl_lexer::LexerConfig::default()
    };
    let mut nested = first;
    nested.braced_var = tcl_dialect::BracedVarStyle::Tcl9Nesting;
    for config in [first, nested] {
        assert_eq!(
            method("${箱}", config),
            Some(("箱".to_owned(), "longMethod".to_owned(), true))
        );
        assert_eq!(
            method("$arr(k)", config),
            Some(("arr(k)".to_owned(), "longMethod".to_owned(), true))
        );
        for head in ["${x}suffix", "$x-suffix", "${x}[suffix]", "${x", "$箱"] {
            assert!(method(head, config).is_none(), "{head}");
        }
    }
    assert_eq!(
        method("${a{b}c}", nested),
        Some(("a{b}c".to_owned(), "longMethod".to_owned(), true))
    );
    assert!(method("${a{b}c}", first).is_none());
    assert_eq!(
        method("${a{b}", first),
        Some(("a{b".to_owned(), "longMethod".to_owned(), true))
    );
    assert!(method("${a{b}", nested).is_none());
    assert_eq!(
        method(r"${a\}b}", nested),
        Some((r"a\}b".to_owned(), "longMethod".to_owned(), true)),
    );
    assert!(method(r"${a\}b}", first).is_none());
}
