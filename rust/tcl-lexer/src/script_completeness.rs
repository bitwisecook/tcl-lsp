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

//! Configured completeness over an original image, independent of evaluation.
//!
//! Callers supply the complete selected configuration and original channel.
//! The C branch consumes structured issues issued by the lexical/component
//! producers and retained through the ordered cut. Their messages are display
//! data. Missing component kind or original geometry remains unavailable.
//! The Jim branch consumes the existing Script roster's missing marker.
//! Neither branch issues a value, command handler, entered source or edit owner.

use crate::{
    DocumentLineEndingProjection, JimScriptTokensUnavailable, LexError, LexerConfig, ParseCut,
    ParseCutCompleteness, ParseCutUnavailable, SourceChannel, SourceImage, TokenType,
};

/// Missing selected grammar, original geometry or parse-kind correspondence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptCompletenessUnavailable {
    /// The C cut owner could not inspect the original lexical/components stream.
    ParseCut(ParseCutUnavailable),
    /// The existing Jim roster declined the supplied grammar or original input.
    JimScript(JimScriptTokensUnavailable),
    /// Original Document bytes have no checked Unicode newline presentation.
    Document,
}

impl std::fmt::Display for ScriptCompletenessUnavailable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ParseCut(error) => error.fmt(formatter),
            Self::JimScript(error) => {
                write!(formatter, "Jim script completeness unavailable: {error:?}")
            }
            Self::Document => formatter.write_str("original Document completeness unavailable"),
        }
    }
}

impl std::error::Error for ScriptCompletenessUnavailable {}

/// Query the supplied image under its complete original lexer configuration.
///
/// Native values retain counted bytes; Documents retain their independent
/// newline channel. C uses the first ordered cut's incomplete flag, while Jim
/// uses its existing Script missing marker. This creates no native value,
/// command selection, execution entry or source-edit receipt. The legacy
/// `script_is_complete` utility has a separate configless C9.0.3 contract.
///
/// # Errors
/// Returns unavailable selected grammar or original lexical geometry.
pub fn script_image_is_complete(
    image: &SourceImage,
    config: LexerConfig,
) -> Result<bool, ScriptCompletenessUnavailable> {
    // Validate a Document view without replacing the original parse image.
    let document = if image.channel() == SourceChannel::Document {
        Some(
            DocumentLineEndingProjection::new(image.clone())
                .ok_or(ScriptCompletenessUnavailable::Document)?,
        )
    } else {
        None
    };
    if config.var_syntax == tcl_dialect::VarSyntax::Jim {
        return crate::jim_script_tokens::jim_script_is_complete(image, config)
            .map_err(ScriptCompletenessUnavailable::JimScript);
    }
    let cut = match crate::first_parse_cut_image_checked(image, config) {
        Ok(cut) => cut.map(ParseCut::completeness),
        // Strict mode retains the first error from the same selected lexer.
        // Its known owner-issued kinds have the same readonly incomplete flag.
        Err(ParseCutUnavailable::LexicalStream(LexError::SyntaxError { kind, .. })) => {
            Some(if kind.is_incomplete() {
                ParseCutCompleteness::Incomplete
            } else {
                ParseCutCompleteness::Terminal
            })
        }
        Err(error) => return Err(ScriptCompletenessUnavailable::ParseCut(error)),
    };
    match cut {
        Some(ParseCutCompleteness::Incomplete) => Ok(false),
        Some(ParseCutCompleteness::Terminal) => Ok(true),
        None => {
            // Pending EOF continuation is a pure presentation projection.
            // Terminal cuts above take precedence over later incomplete text.
            let bytes = document
                .as_ref()
                .map_or_else(|| image.bytes(), |view| view.text().as_bytes());
            let held = config.array_index == tcl_dialect::ArrayIndexSyntax::Tcl9
                && (bytes.ends_with(b"\\\n\\") || bytes.windows(3).any(|run| run == b"\\\n\n"))
                && comment_holds_script_open(bytes, config);
            Ok(!held && !crate::structural_index::ends_with_line_continuation(bytes))
        }
    }
}

/// Whether a comment leaves `script` incomplete under Tcl 9, whose
/// `ParseComment` sets `Tcl_Parse.incomplete` for each escaped newline and
/// clears it for any other byte of the text. A comment that ends on an escaped
/// newline and a blank line so holds the command after it open: the last
/// command of the script, or of a bracketed one.
fn comment_holds_script_open(script: &[u8], config: LexerConfig) -> bool {
    let image = SourceImage::native(script);
    let map = crate::SourceMap::from_bytes(script);
    let Ok(tokens) = crate::Lexer::with_source_image(&image, config).tokenise_all() else {
        return false;
    };
    let mut held = false;
    let mut in_command = false;
    for token in tokens {
        match token.kind {
            TokenType::Comment => {
                held = comment_ends_escaped(&script[token.span.start() as usize + 1..], held);
            }
            TokenType::Eol => {
                let start = token.span.start() as usize;
                let end = (token.span.end() as usize).min(script.len());
                for at in start..end {
                    if (in_command && script[at] == b'\n') || script[at] == b';' {
                        in_command = false;
                        held &= at + 1 == script.len();
                    }
                }
            }
            TokenType::Sep => {}
            kind => {
                in_command = true;
                if kind == TokenType::Cmd
                    && comment_holds_script_open(map.token_bytes(token), config)
                {
                    return true;
                }
            }
        }
    }
    held
}

/// Tcl 9's incomplete flag after the comment text `text`, given the flag before.
fn comment_ends_escaped(text: &[u8], mut held: bool) -> bool {
    let mut bytes = text.iter();
    while let Some(&byte) = bytes.next() {
        match byte {
            b'\n' => break,
            b'\\' => match bytes.next() {
                Some(&escaped) => held = escaped == b'\n',
                None => break,
            },
            _ => held = false,
        }
    }
    held
}

/// Where each chunk `tclsh` evaluates from its stdin ends: it reads lines
/// until the lines read form complete commands (`Tcl_CommandComplete`) and
/// evaluates them. An incomplete last chunk never runs, so has no end here.
/// Lines whose completeness is unavailable are left for their evaluation to
/// refuse.
#[must_use]
pub fn stdin_chunk_ends(src: &[u8], config: LexerConfig) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut start = 0;
    let mut end = 0;
    for line in src.split_inclusive(|&byte| byte == b'\n') {
        end += line.len();
        if script_image_is_complete(&SourceImage::native(&src[start..end]), config).unwrap_or(true)
        {
            ends.push(end);
            start = end;
        }
    }
    ends
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_dialect::model::{Family, Release, grammar};

    #[test]
    fn stdin_chunks_end_where_the_lines_read_complete_commands() {
        let ends = |src: &[u8]| stdin_chunk_ends(src, LexerConfig::default());
        assert_eq!(ends(b"set a 1\nset b {\n2}\nputs \"\xe9"), [8, 19]);
        assert_eq!(ends(b"a; b\nc"), [5, 6]);
        assert_eq!(ends(b""), Vec::<usize>::new());
        // An expansion prefix's braced word may span lines, also in a bracket.
        assert_eq!(ends(b"a [b {*}{c\nd}]\ne\n"), [15, 17]);
    }

    /// tclsh 9.0.5 and 9.1.0; 8.6.18 calls each of these complete.
    #[test]
    fn a_comment_ending_escaped_holds_tcl_9_commands_open() {
        let tcl9 = LexerConfig::from_grammar(grammar(Family::Tcl, Release::TCL_9_0));
        let tcl8 = LexerConfig::from_grammar(grammar(Family::Tcl, Release::TCL_8_6));
        for (script, complete) in [
            ("# c\\\n\nset a 1\n", false),
            ("# c\\\n\nset a 1\nset b", true),
            ("# c\\\n\n# d\nset a 1", true),
            ("# c\\\n\n#\nset a 1", false),
            ("# c\\\n\nset a 1\n\n", true),
            ("# c\\\n\n;b", true),
            ("x \"[# c\\\n\na]\"", false),
            ("x \"[# c\\\n\na\nb]\"", true),
            ("x; # c\\\n\n", false),
            ("# c\\\n\na;", false),
            ("# c\\\n\na; ", true),
            ("# c\\\n\\", false),
        ] {
            let image = SourceImage::native(script.as_bytes());
            assert_eq!(
                script_image_is_complete(&image, tcl9),
                Ok(complete),
                "{script:?}"
            );
            assert_eq!(
                script_image_is_complete(&image, tcl8),
                Ok(true),
                "{script:?}"
            );
        }
    }

    /// `{*}{*}{a` is the braced word `{*}` with text after it.
    #[test]
    fn text_after_a_second_expansion_prefix_is_malformed() {
        let image = SourceImage::native(b"puts {*}{*}{a".as_slice());
        assert_eq!(
            script_image_is_complete(&image, LexerConfig::default()),
            Ok(true)
        );
    }

    #[test]
    fn original_parse_issue_kinds_keep_nested_order_and_diagnostic_presentations() {
        // naming.source.original-configured-script-completeness
        // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
        // Typed producer/retention software control; this does not add an
        // external provider row or an execution/error publication contract.
        let config = LexerConfig::default();
        let image = SourceImage::native(b"puts $a([set q \"x)".as_slice());
        let cut = crate::first_parse_cut_image_checked(&image, config)
            .unwrap()
            .unwrap();
        assert_eq!(cut.kind, crate::ParseIssueKind::MissingQuote);
        assert_eq!(cut.message, crate::MISSING_QUOTE);
        assert_eq!(cut.completeness(), ParseCutCompleteness::Incomplete);
        assert_eq!(script_image_is_complete(&image, config), Ok(false));

        let image = SourceImage::native(b"set y {a}b {".as_slice());
        let cut = crate::first_parse_cut_image_checked(&image, config)
            .unwrap()
            .unwrap();
        assert_eq!(cut.kind, crate::ParseIssueKind::ExtraAfterBrace);
        assert_eq!(cut.message, crate::EXTRA_AFTER_CLOSE_BRACE);
        assert_eq!(cut.completeness(), ParseCutCompleteness::Terminal);
        assert_eq!(script_image_is_complete(&image, config), Ok(true));

        let image = SourceImage::native(b"set x \"".as_slice());
        let (_, warnings) = crate::Lexer::with_source_image(&image, config)
            .tokenise_all_with_warnings()
            .unwrap();
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].kind, crate::ParseIssueKind::MissingQuote);
        assert_eq!(warnings[0].message, crate::MISSING_QUOTE);
        let strict = LexerConfig {
            strict_quoting: true,
            ..config
        };
        assert_eq!(
            crate::Lexer::with_source_image(&image, strict).tokenise_all(),
            Err(LexError::SyntaxError {
                kind: crate::ParseIssueKind::MissingQuote,
                message: crate::MISSING_QUOTE.to_owned(),
            })
        );
        assert_eq!(script_image_is_complete(&image, strict), Ok(false));
    }

    const ORIGINAL_CASES: [(&str, &str); 41] = [
        ("empty", ""),
        ("ordinary", "set x 1"),
        ("open_brace", "set x {"),
        ("brace_literal_bracket", "set x {[}"),
        ("brace_literal_quote", "set x {\"}"),
        ("open_quote", "set x \""),
        ("quoted_open_substitution", "set x \"[set y"),
        ("closed_quote_tail", "set x \"a\"b {"),
        ("closed_brace_tail", "set x {a}b {"),
        ("open_command", "set x [set y"),
        ("closed_command", "set x [set y]"),
        ("var_open", "set x ${a"),
        ("var_inner_open_first_close", "set x ${a{}"),
        ("var_inner_balanced", "set x ${a{b}c}"),
        ("var_escaped_close", "set x ${a\\}"),
        ("var_unicode_first_close", "set x ${é{}"),
        ("quoted_var_first_close", "set x \"${a{}\""),
        ("array_open", "set x $a("),
        ("array_closed", "set x $a(foo)"),
        ("array_open_command", "set x $a(foo[set y"),
        ("array_quote_literal", "set x $a(\"foo)"),
        ("array_tail_open_command", "set x $a(foo)tail[set y"),
        ("expansion_open_brace", "set x {*}{"),
        ("expansion_open_quote", "set x {*}\""),
        ("expansion_closed", "set x {*}{a b}"),
        ("trailing_backslash", "set x \\"),
        ("pending_continuation", "set x \\\n"),
        ("comment_pending_continuation", "# c\\\n"),
        ("comment_literal_delimiters", "# { [ \""),
        ("comment_crlf_continuation", "# c\\\r\n"),
        ("lone_cr", "set x {a\rb}"),
        ("crlf_brace", "set x {a\r\nb}"),
        ("nul_before_open", "set x 1\u{0000}{"),
        ("nul_inside_brace", "set x {a\u{0000}"),
        ("nul_after_open_command", "set x [\u{0000}"),
        ("nul_literal", "set x a\u{0000}b"),
        ("literal_variable_dollar", "set x $"),
        ("stray_close_brace", "set x }"),
        ("unicode_non_ascii", "set x é"),
        ("jim_sugar_open", "set x $(1+2"),
        ("jim_sugar_closed", "set x $(1+2)"),
    ];

    #[test]
    fn original_string_completeness_rows_keep_selected_c_and_jim_parser_purposes() {
        // naming.source.original-configured-script-completeness
        // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
        // Original public String-value observations only. The Rust bytes below
        // carry the fixed request's scalar text; no native header, raw C source
        // encoding, execution or compilation equivalence is inferred.
        let providers = [
            (
                "8.4.20",
                Family::Tcl,
                Release::TCL_8_4,
                include_str!(
                    "../../tcl-registry/tests/data/native_configured_script_completeness_original/capture/tcl8.4/execute.stdout"
                ),
            ),
            (
                "8.5.19",
                Family::Tcl,
                Release::TCL_8_5,
                include_str!(
                    "../../tcl-registry/tests/data/native_configured_script_completeness_original/capture/tcl8.5/execute.stdout"
                ),
            ),
            (
                "8.6.18",
                Family::Tcl,
                Release::TCL_8_6,
                include_str!(
                    "../../tcl-registry/tests/data/native_configured_script_completeness_original/capture/tcl8.6/execute.stdout"
                ),
            ),
            (
                "9.0.4",
                Family::Tcl,
                Release::TCL_9_0,
                include_str!(
                    "../../tcl-registry/tests/data/native_configured_script_completeness_original/capture/tcl9.0/execute.stdout"
                ),
            ),
            (
                "9.1.0",
                Family::Tcl,
                Release::TCL_9_1,
                include_str!(
                    "../../tcl-registry/tests/data/native_configured_script_completeness_original/capture/tcl9.1/execute.stdout"
                ),
            ),
            (
                "jim",
                Family::Jim,
                Release::JIM_0_84,
                include_str!(
                    "../../tcl-registry/tests/data/native_configured_script_completeness_original/capture/jim/execute.stdout"
                ),
            ),
        ];
        for (provider, family, release, stdout) in providers {
            let rows: Vec<_> = stdout
                .lines()
                .filter(|line| line.starts_with("ROW\t"))
                .collect();
            assert_eq!(rows.len(), ORIGINAL_CASES.len(), "{provider}");
            let config = LexerConfig::from_grammar(grammar(family, release));
            for (row, &(label, source)) in rows.iter().zip(&ORIGINAL_CASES) {
                let columns: Vec<_> = row.split('\t').collect();
                assert_eq!(columns.len(), 4, "{provider}: {row}");
                assert_eq!(columns[1], label, "{provider}: {row}");
                assert_eq!(columns[2], "0", "{provider}: {row}");
                let expected = match columns[3] {
                    "0" => false,
                    "1" => true,
                    _ => panic!("unexpected original result: {provider}: {row}"),
                };
                let image = SourceImage::native(source.as_bytes());
                assert_eq!(
                    script_image_is_complete(&image, config),
                    Ok(expected),
                    "{provider}/{label}"
                );
                if family == Family::Tcl {
                    assert_eq!(
                        script_image_is_complete(
                            &image,
                            LexerConfig {
                                strict_quoting: true,
                                ..config
                            }
                        ),
                        Ok(expected),
                        "strict {provider}/{label}"
                    );
                }
            }
        }
    }

    #[test]
    fn original_document_completeness_keeps_channel_and_complete_configuration() {
        // naming.source.original-configured-script-completeness
        // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
        // Source-channel software contract; these are not public value rows.
        let source = "# c\\\r\n";
        let native = SourceImage::native(source.as_bytes());
        let document = SourceImage::document(source);
        let config = LexerConfig::default();
        assert_eq!(script_image_is_complete(&native, config), Ok(true));
        assert_eq!(script_image_is_complete(&document, config), Ok(false));
        assert_eq!(document.bytes(), source.as_bytes());
        for source in ["# c\\\n", "# c\\\r", "set x $a(", "set x [set y"] {
            assert_eq!(
                script_image_is_complete(&SourceImage::document(source), config),
                Ok(false),
                "{source:?}"
            );
        }
        let source = SourceImage::document("set x ${a{}");
        let first_close = LexerConfig {
            braced_var: crate::BracedVarStyle::FirstClose,
            ..config
        };
        assert_eq!(script_image_is_complete(&source, first_close), Ok(true));
        assert_eq!(script_image_is_complete(&source, config), Ok(false));
        let source = SourceImage::document("set x {*}{");
        assert_eq!(script_image_is_complete(&source, config), Ok(false));
        assert_eq!(
            script_image_is_complete(
                &source,
                LexerConfig {
                    expand_syntax: false,
                    ..config
                }
            ),
            Ok(true)
        );
    }

    #[test]
    fn original_completeness_refuses_foreign_jim_grammar_and_opaque_document_input() {
        // naming.source.original-configured-script-completeness
        // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
        // Missing grammar/Document correspondence cannot fall back to C9.
        let config = LexerConfig::from_grammar(grammar(Family::Jim, Release::JIM_0_84));
        let source = SourceImage::native(b"set x ${a".as_slice());
        assert_eq!(script_image_is_complete(&source, config), Ok(true));
        assert_eq!(
            script_image_is_complete(
                &source,
                LexerConfig {
                    braced_var: crate::BracedVarStyle::Tcl9Nesting,
                    ..config
                }
            ),
            Err(ScriptCompletenessUnavailable::JimScript(
                JimScriptTokensUnavailable::Grammar
            ))
        );
        let opaque = SourceImage::from_bytes(b"\xff".as_slice(), SourceChannel::Document);
        assert_eq!(
            script_image_is_complete(&opaque, LexerConfig::default()),
            Err(ScriptCompletenessUnavailable::Document)
        );
        let opaque = SourceImage::native(b"\xff".as_slice());
        assert_eq!(
            script_image_is_complete(&opaque, LexerConfig::default()),
            Ok(true)
        );
    }

    #[test]
    fn a_lone_cr_ends_a_document_comment_only_where_source_translates_it() {
        // jimsh 0.84 `source` of these bytes prints `reached`. Jim reads the
        // file untranslated, so the comment runs to the LF. tclsh 8.6 and 9.0
        // `source` fail with "missing close-brace": the CR ends the comment,
        // and `{` opens a word that never closes. `info complete` of the same
        // string is 1 on both, which is the native-value answer.
        let source = "#\r{\nputs reached\n";
        let document = SourceImage::document(source);
        let native = SourceImage::native(source.as_bytes());
        let jim = LexerConfig::from_grammar(grammar(Family::Jim, Release::JIM_0_84));
        let tcl = LexerConfig::from_grammar(grammar(Family::Tcl, Release::TCL_8_6));
        assert_eq!(script_image_is_complete(&document, jim), Ok(true));
        assert_eq!(script_image_is_complete(&native, jim), Ok(true));
        assert_eq!(script_image_is_complete(&document, tcl), Ok(false));
        assert_eq!(script_image_is_complete(&native, tcl), Ok(true));
    }
}
