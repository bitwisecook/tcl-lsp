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

//! A single-command `[expr …]` body's operand, and the word geometry that
//! maps its expression back to source. Lexical, over the registry's
//! declared lowering hook; no command is bound or lowered here.

use tcl_lexer::{LexerConfig, Span};
use tcl_model::alias::{CommandAliasMap, resolve_alias};
use tcl_registry::facts::FactView;
use tcl_registry::hooks::LoweringHookId;

/// Absolute source offset of a word's *content* first byte, when the word is
/// a single token whose content `text` is a verbatim source slice — the base
/// that maps expression-AST leaf offsets (relative to the parsed text) back
/// to absolute source positions.
///
/// The lexer's inner-end span convention makes the opening-delimiter width
/// recoverable without a `content_offset`: `span_len - text_len` is `0` for a
/// bare word and `1` for a braced / quoted / bracketed one (whose span covers
/// the opener plus the content, ending exclusively at the closer).  Any other
/// difference means the text was reconstructed (`${x}` re-braced by the
/// segmenter, an empty `{}`, a multi-token word) and no verbatim mapping
/// exists, so the result is `None`.
#[must_use]
pub fn word_content_base(span: Span, single: bool, text: &str) -> Option<u32> {
    if !single {
        return None;
    }
    let span_len = span.end().checked_sub(span.start())?;
    let text_len = u32::try_from(text.len()).ok()?;
    let delta = span_len.checked_sub(text_len)?;
    (delta <= 1).then(|| span.start() + delta)
}

#[must_use]
pub fn extract_single_expr_arg_with_config(
    text: &str,
    aliases: &CommandAliasMap,
    resolution_namespace: &str,
    registry: FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
    config: LexerConfig,
) -> Option<(String, String, String, Option<u32>)> {
    extract_single_expr_arg_with_binding(
        text,
        aliases,
        resolution_namespace,
        registry,
        context,
        config,
        None,
    )
}

#[must_use]
pub fn extract_single_expr_arg_with_binding(
    text: &str,
    aliases: &CommandAliasMap,
    resolution_namespace: &str,
    registry: FactView<'_>,
    context: Option<&tcl_registry::model::ResolvedContext>,
    config: LexerConfig,
    proved_command: Option<&str>,
) -> Option<(String, String, String, Option<u32>)> {
    use tcl_lexer::{Lexer, SourceMap, TokenType};

    if !tcl_source::segment::has_exactly_one_command_with_config(text, config) {
        return None;
    }
    let sm = SourceMap::new(text);
    let lexer = Lexer::with_config(text, config);
    let Ok(tokens) = lexer.tokenise_all() else {
        return None;
    };

    let mut words = Vec::new();
    let mut single = Vec::new();
    // Representative (first) token span per word, for content anchoring.
    let mut word_spans: Vec<Span> = Vec::new();
    // Whether each word is built only from *literal* tokens (`Esc`/`Str`). A
    // `Var`/`Cmd` token has its sigil/brackets stripped in `token_text`, so the
    // reconstructed word would lose them (`$e` → `e`); such an arg also needs the
    // second round of evaluation the runtime `expr` performs, so it must not fuse.
    // A backslash sequence is a substitution too: C compiles only a word of one
    // text component as the expression (`TclCompileExprWords`), and evaluates
    // `expr 1\u002b2` by its value `1+2`.
    let mut literal = Vec::new();
    let mut braced = Vec::new();
    let mut prev_is_sep = true;
    for tok in &tokens {
        match tok.kind {
            TokenType::Sep | TokenType::Eol | TokenType::Eof | TokenType::Comment => {
                prev_is_sep = true;
            }
            _ => {
                let t = sm.token_text(*tok);
                let is_lit =
                    tok.kind == TokenType::Str || (tok.kind == TokenType::Esc && !t.contains('\\'));
                if prev_is_sep {
                    words.push(t.to_owned());
                    single.push(true);
                    literal.push(is_lit);
                    braced.push(tok.kind == TokenType::Str);
                    word_spans.push(tok.span);
                } else if let Some(last) = words.last_mut() {
                    last.push_str(t);
                    if let Some(s) = single.last_mut() {
                        *s = false;
                    }
                    if let Some(l) = literal.last_mut() {
                        *l = *l && is_lit;
                    }
                } else {
                    words.push(t.to_owned());
                    single.push(true);
                    literal.push(is_lit);
                    braced.push(tok.kind == TokenType::Str);
                    word_spans.push(tok.span);
                }
                prev_is_sep = false;
            }
        }
    }

    if words.len() != 2 {
        return None;
    }
    // The head itself must be one literal token. `SourceMap::token_text`
    // deliberately returns a substitution's payload (`$expr` -> `expr`,
    // `[pick]` -> `pick`), which is useful while reconstructing ordinary word
    // values but is not proof of a command binding. Fusing such a computed
    // head would turn runtime dispatch into the registry command whose name
    // merely happened to appear inside the substitution.
    if !single[0] || !literal[0] {
        return None;
    }
    let cmd_word = &words[0];
    let resolved_name = if let Some(command) = proved_command {
        command.to_owned()
    } else {
        match resolve_alias(cmd_word, aliases, resolution_namespace) {
            Some((target, prepended)) if prepended.is_empty() => target,
            Some(_) => return None,
            None => cmd_word.clone(),
        }
    };
    let arg_refs = [words[1].as_str()];
    let resolved = tcl_registry::model::resolve_invocation_in_context(
        registry,
        context,
        &resolved_name,
        &arg_refs,
    )?;
    if resolved.semantics.lowering_hook != Some(LoweringHookId::Expr) {
        return None;
    }
    if !single[1] {
        return None;
    }
    // A braced `{$e}` (a `Str` token) keeps its `$` and is a real expression
    // operand, so it fuses; a bare `$e`/`[f]` must defer to the runtime `expr`,
    // as must a bare word whose backslashes are substituted before `expr` sees
    // it (`\"a\"` is `"a"`).
    if !literal[1] || (!braced[1] && words[1].contains('\\')) {
        return None;
    }
    let base = word_content_base(word_spans[1], single[1], &words[1]);
    Some((
        cmd_word.clone(),
        resolved.canonical_command.to_owned(),
        words[1].clone(),
        base,
    ))
}
