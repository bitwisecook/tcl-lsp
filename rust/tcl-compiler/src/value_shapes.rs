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

//! Shared Tcl value-shape helpers used across compiler passes.

use tcl_lexer::{Lexer, Span, TokenType};

/// Return `true` when `text` is exactly one variable reference (`$x` /
/// `${x}` / `$ns::x` / `$arr(idx)`) with no surrounding or concatenated
/// syntax.
///
/// The check gates the uplevel/safe-eval idioms: `uplevel 1 $body` is
/// single-substitution-safe only when `$body` is one pure reference;
/// anything else double-substitutes the composed value.
///
/// The reference is [`tcl_lexer::whole_var_ref`]'s, read under the caller's
/// dialect `config`.
#[must_use]
pub fn is_pure_var_ref(text: &str, config: tcl_lexer::LexerConfig) -> bool {
    tcl_lexer::whole_var_ref(text, config).is_some()
}

/// Grammar of a static variable-name word (identifier-only, plus the
/// namespace separator): `[A-Za-z_][A-Za-z0-9_:]*`.
///
/// The one definition of that grammar. It is the *conservative* spelling a
/// consumer needs when it is about to write a name back into source (the
/// optimiser's propagation and pattern-recognition passes) or to index a
/// name-keyed table, and is deliberately stricter than the `Tcl_ParseVar`
/// grammar [`tcl_lexer::whole_var_ref`] reads — Tcl itself accepts `$1abc`,
/// which this rejects.
///
/// ```
/// use tcl_compiler::value_shapes::is_static_var_word;
/// assert!(is_static_var_word("ns::var"));
/// assert!(!is_static_var_word("1abc"));
/// assert!(!is_static_var_word("has space"));
/// ```
#[must_use]
pub fn is_static_var_word(text: &str) -> bool {
    let mut iter = text.bytes();
    let Some(first) = iter.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return false;
    }
    iter.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':'))
}

/// The **scalar** variable name a word denotes when the whole word is one
/// plain reference — `$name` or `${name}` — and nothing else.
///
/// Stricter than [`is_pure_var_ref`] in exactly one way: an array element
/// (`$a(k)` / `${a(k)}`) is rejected, because its value depends on an index
/// this shape check cannot resolve, so a consumer tracking "which values can
/// this word take" has no single variable to attribute the word to.
/// Everything else `is_pure_var_ref` accepts — including a namespace-qualified
/// name (`$::ns::v`), which the caller must still decide how to scope — is
/// returned verbatim.
///
/// The one place that answers "is this whole word just a variable, and which
/// one" for value-set style analyses; a consumer re-deriving it would drift on
/// the array/brace/concatenation edges [`tcl_lexer::whole_var_ref`] owns.
///
/// The reference is read under the caller's dialect `config`.
///
/// ```
/// use tcl_compiler::value_shapes::whole_word_scalar_var_name_with_config;
/// let config = tcl_lexer::LexerConfig::default();
/// assert_eq!(whole_word_scalar_var_name_with_config("$cmd", config), Some("cmd"));
/// assert_eq!(whole_word_scalar_var_name_with_config("${cmd}", config), Some("cmd"));
/// assert_eq!(whole_word_scalar_var_name_with_config("$ns::cmd", config), Some("ns::cmd"));
/// assert_eq!(whole_word_scalar_var_name_with_config("$a(k)", config), None);
/// assert_eq!(whole_word_scalar_var_name_with_config("pre$cmd", config), None);
/// assert_eq!(whole_word_scalar_var_name_with_config("cmd", config), None);
/// ```
#[must_use]
pub fn whole_word_scalar_var_name_with_config(
    text: &str,
    config: tcl_lexer::LexerConfig,
) -> Option<&str> {
    let extent = tcl_lexer::whole_var_ref(text, config)?;
    let name = extent.name_in(text);
    (extent.index.is_none() && !name.is_empty() && !name.contains('(')).then_some(name)
}

/// [`whole_word_scalar_var_name_with_config`] under the default grammar.
// S17: optimiser caller pending (native_integer_proof.rs holds no dialect).
#[must_use]
pub fn whole_word_scalar_var_name(text: &str) -> Option<&str> {
    whole_word_scalar_var_name_with_config(text, tcl_lexer::LexerConfig::default())
}

/// Return `true` when `text` is a braced array-shaped var ref `${a(1)}`.
///
/// tclsh 9 loads such a reference by its whole literal name (`a(1)`
/// resolved at runtime as array element `a(1)`), so the value is a
/// *variable reference*, never a constant — analyses must treat it as
/// conservatively unknown (overdefined), the same as `${ns::y}`. A plain
/// braced scalar `${foo}` (no parens) is *not* matched. The `${…}` extent is
/// [`tcl_lexer::whole_var_ref`]'s under `config`.
#[must_use]
pub fn is_braced_whole_name_array_ref(text: &str, config: tcl_lexer::LexerConfig) -> bool {
    tcl_lexer::whole_var_ref(text, config).is_some_and(|extent| {
        let name = extent.name_in(text);
        extent.braced && name.contains('(') && name.ends_with(')')
    })
}

/// Extract command name and args from `[cmd arg1 arg2 …]`.
///
/// Returns `None` when `text` is not bracket-wrapped, or when the
/// inside is empty. Arguments are split on whitespace at the *top* nesting
/// level only: `[...]`, `{...}` and `"..."` groups keep their inner
/// whitespace, so a nested command substitution like `[list [read $fd]]`
/// yields the single arg `[read $fd]` rather than the two broken halves
/// `[read` and `$fd]` (which would hide a taint source nested in an
/// argument). Callers that need full Tcl list quoting handle it upstream.
#[must_use]
pub fn parse_command_substitution_with_config(
    text: &str,
    config: tcl_lexer::LexerConfig,
) -> Option<(String, Vec<String>)> {
    let (command, args) = parse_command_substitution_with_spans_and_config(text, config)?;
    Some((command, args.into_iter().map(|(text, _)| text).collect()))
}

/// Like [`parse_command_substitution_with_config`], but additionally returns each
/// argument's byte span *within `text`* (the caller adds its own base
/// offset to get an absolute source position) — for diagnostics that need
/// to anchor on the specific offending argument rather than the whole
/// substitution.
///
/// Uses the real [`Lexer`] rather than a hand-rolled bracket/brace
/// counter, so word boundaries follow Tcl's actual quoting rules (this
/// also makes it correct on inputs a naive counter gets wrong, e.g. a
/// `#` comment or an escaped delimiter at the top level). Returns `None`
/// for the same shapes as
/// [`parse_command_substitution_with_config`], plus when the bracket body doesn't lex
/// as a single command (an embedded `;`/newline followed by more words).
#[must_use]
pub fn parse_command_substitution_with_spans_and_config(
    text: &str,
    config: tcl_lexer::LexerConfig,
) -> Option<(String, Vec<(String, Span)>)> {
    let leading_ws = u32::try_from(text.len() - text.trim_start().len()).unwrap_or(u32::MAX);
    let stripped = text.trim();
    let inner = stripped.strip_prefix('[')?.strip_suffix(']')?;
    // Offset of `inner`'s first byte within `text`: leading whitespace + `[`.
    let base = leading_ws + 1;

    let tokens = Lexer::with_config(inner, config).tokenise_all().ok()?;
    // One `SourceMap` for the whole scan — `widened_token_text` needs the
    // lexer's content geometry to widen a word over its closing delimiter,
    // and building a map per token would re-index `inner`'s lines each time.
    let sm = tcl_lexer::SourceMap::new(inner);
    let mut words: Vec<(String, Span)> = Vec::new();
    let mut prev_kind = TokenType::Eol;
    let mut saw_terminator = false;

    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            TokenType::Comment | TokenType::Sep => {
                prev_kind = tok.kind;
                continue;
            }
            TokenType::Eol => {
                if !words.is_empty() {
                    saw_terminator = true;
                }
                prev_kind = tok.kind;
                continue;
            }
            TokenType::Eof => break,
            _ => {}
        }
        if saw_terminator {
            return None;
        }
        let (word_text, tok_end) = widened_token_text(inner, &sm, tok)?;
        // Two closing delimiters the raw token stream can leave
        // unclaimed by any token's span, needing manual recovery here:
        //
        // - The `in_quote` closing `"` — unlike `Str`/`Cmd`, there is no
        //   dedicated token kind for a double-quoted word to attach
        //   `group_closer()` to, so a trailing `"` immediately after the
        //   last fragment of a quoted word (e.g. `"/api/*"`, or `"a[foo]"`
        //   right after the nested command substitution's own widened
        //   `]`) is silently dropped.
        // - A non-degenerate braced-var's closing `}` (`${p}`) — `Var`
        //   also covers the unbraced `$name` form, which has no closer at
        //   all, so `group_closer()` can't unconditionally claim `}` for
        //   the whole kind the way it does for `Str`/`Cmd`.
        //
        // Only claim the byte when the *next* token doesn't already start
        // there (e.g. `"a$b"` emits the closing `"` as its own adjacent
        // token — nothing orphaned to recover in that shape, and claiming
        // it here too would double it).
        let next_start = tokens.get(idx + 1).map(|t| t.span.start());
        let orphaned_closer = match inner.as_bytes().get(tok_end as usize) {
            Some(b'"') => true,
            Some(b'}') if tok.kind == TokenType::Var => true,
            _ => false,
        } && next_start != Some(tok_end);
        let (word_text, tok_end) = if orphaned_closer {
            let start = usize::try_from(tok.span.start()).ok()?;
            let widened_end = tok_end as usize + 1;
            (
                inner.get(start..widened_end)?.to_owned(),
                u32::try_from(widened_end).unwrap_or(u32::MAX),
            )
        } else {
            (word_text, tok_end)
        };
        let abs_span = Span::new(base + tok.span.start(), base + tok_end);
        // segmentation-drift-ok: a private word grouper over the `[...]`
        // interior, kept because it also recovers the two orphaned closers
        // documented above, which `WordSpan` does not carry.  See the tcl-lexer
        // owner section of shared-utility-contracts-rust.md.
        if matches!(prev_kind, TokenType::Sep | TokenType::Eol) || words.is_empty() {
            words.push((word_text, abs_span));
        } else {
            // Adjacent tokens with no separator concatenate onto the
            // previous word (e.g. `$a$b` or `foo$x`).
            //
            // Extend by slicing `inner` from where the word so far ends,
            // never by appending this token's own raw text: raw token spans
            // *overlap* when a quoted word opens directly on a substitution.
            // `parse_quoted`'s documented empty-content clamp extends a
            // zero-content `Esc` one byte over the `$`/`[` that stopped the
            // scan — so `"[lindex $x 0]"` lexes `Esc 5..7` (`"[`) followed by
            // `Cmd 6..18`, and both claim the `[`. The clamp is the lexer's
            // convention, resolved there by `SourceMap::token_text`; a
            // consumer that wants the raw source spelling has to reconcile
            // it. Appending raw text emitted the shared byte twice
            // (`"[[lindex $x 0]"`), leaving the text disagreeing with its own
            // (correct) span. Slicing the gap keeps the two in lockstep by
            // construction: the word's text is always exactly the source
            // covered by the word's span.
            let (last_text, last_span) =
                words.last_mut().expect("words is non-empty in this branch");
            let joined_end = abs_span.end().max(last_span.end());
            if joined_end > last_span.end() {
                let from = usize::try_from(last_span.end() - base).ok()?;
                let to = usize::try_from(joined_end - base).ok()?;
                last_text.push_str(inner.get(from..to)?);
            }
            *last_span = Span::new(last_span.start(), joined_end);
        }
        prev_kind = tok.kind;
    }

    let mut it = words.into_iter();
    let (cmd, _cmd_span) = it.next()?;
    Some((cmd, it.collect()))
}

/// Return `tok`'s text and exclusive end offset (both relative to `inner`),
/// widened to include a `{…}` / `[…]` word's closing delimiter when the raw
/// token span omits it.
///
/// The widening itself — and the inner-end convention it compensates for —
/// is [`tcl_lexer::word_span`]'s single authoritative answer; this only
/// slices `inner` with it.  A local copy of the arithmetic, discriminating on
/// "does the extracted text already end with the closer?", silently drops the
/// real closer of a word whose last *inner* byte is one (`{a\}}`).  `sm` must map `inner`, the same frame `tok` is in.
///
/// The braced/bracketed type gate is kept: a quoted `"…"` word's closing
/// quote is recovered by the caller's `orphaned_closer` step instead, which
/// also handles the closer of a braced *variable* (`${p}`) — neither is
/// derivable from the token *kind*, so neither belongs to this arm.
fn widened_token_text(
    inner: &str,
    sm: &tcl_lexer::SourceMap<'_>,
    tok: &tcl_lexer::Token,
) -> Option<(String, u32)> {
    let span = if tok.kind.group_closer().is_some() {
        tcl_lexer::word_span(sm, *tok)
    } else {
        tok.span
    };
    let text = inner.get(span.start() as usize..span.end() as usize)?;
    Some((text.to_owned(), span.end()))
}

/// Whether a channel-open `fileName` word is proven not to begin with `|`,
/// the only spelling `open` runs as a command pipeline.
///
/// `file normalize` returns an absolute path or the empty string, and
/// `file join` keeps such a base first when every later component is a
/// literal relative name. Tcl 8.4 expands `~` from `HOME` verbatim while
/// normalising, so nothing is proven there. `transform` reads a `[cmd …]`
/// word at a source offset as the registry path transform its command
/// applies and its argument words, spanned within that word;
/// `normalised_var` says whether a `$name` word at an offset holds a
/// normalised path.
#[must_use]
pub fn pipe_free_channel_path(
    word: &str,
    offset: u32,
    runtime: Option<tcl_dialect::TclVersion>,
    transform: impl Fn(&str, u32) -> Option<(tcl_registry::TaintColour, Vec<(String, Span)>)>,
    normalised_var: impl Fn(&str, u32) -> bool,
) -> bool {
    use tcl_registry::TaintColour;
    if runtime == Some(tcl_dialect::TclVersion::V8_4) {
        return false;
    }
    let normalised = |word: &str, offset: u32| {
        transform(word, offset)
            .is_some_and(|(colour, _)| colour.contains(TaintColour::PATH_NORMALISED))
            || normalised_var(word, offset)
    };
    if normalised(word, offset) {
        return true;
    }
    let Some((colour, args)) = transform(word, offset) else {
        return false;
    };
    let [_, (base, base_span), relative @ ..] = args.as_slice() else {
        return false;
    };
    // An empty normalised base leaves the next component first.
    colour.contains(TaintColour::PATH_JOINED)
        && relative.iter().all(|(word, _)| {
            word.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        })
        && offset
            .checked_add(base_span.start())
            .is_some_and(|at| normalised(base, at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_lexer::LexerConfig;

    #[test]
    fn pure_var_bare_and_braced() {
        assert!(is_pure_var_ref("$x", LexerConfig::default()));
        assert!(is_pure_var_ref("${x}", LexerConfig::default()));
        assert!(is_pure_var_ref("$foo::bar", LexerConfig::default()));
    }

    #[test]
    fn pure_var_rejects_extras() {
        assert!(!is_pure_var_ref("$x extra", LexerConfig::default()));
        assert!(!is_pure_var_ref("hello$x", LexerConfig::default()));
        assert!(!is_pure_var_ref("$x[nested]", LexerConfig::default()));
        assert!(!is_pure_var_ref("\"$x\"", LexerConfig::default()));
        assert!(!is_pure_var_ref("x", LexerConfig::default()));
    }

    #[test]
    fn pure_var_rejects_unbalanced_braces() {
        assert!(!is_pure_var_ref("${x}y", LexerConfig::default()));
    }

    #[test]
    fn pure_var_accepts_array_index() {
        assert!(is_pure_var_ref("$arr(idx)", LexerConfig::default()));
        assert!(is_pure_var_ref("$arr(key)", LexerConfig::default()));
        assert!(is_pure_var_ref("${a(1)}", LexerConfig::default()));
        // Backslash-escaped close paren stays inside the one index.
        assert!(is_pure_var_ref("$a(x\\)y)", LexerConfig::default()));
    }

    #[test]
    fn fp_nab_12_escaped_paren_array_index_companions() {
        // FP-NAB-12: the hand-rolled parser consumes a backslash-escaped close
        // paren inside an
        // array index so the reference does not terminate at the first `)`.
        assert!(is_pure_var_ref(r"$a(x\)y)", LexerConfig::default()));
        // Companion controls locking in overall parser correctness.
        assert!(is_pure_var_ref("$x", LexerConfig::default()));
        assert!(is_pure_var_ref("${some name}", LexerConfig::default()));
        assert!(is_pure_var_ref("$ns::x", LexerConfig::default()));
        assert!(is_pure_var_ref("$arr(plain)", LexerConfig::default()));
        // Inverse: an *unescaped* `)` terminates the index, leaving trailing
        // `y` as concatenated literal — NOT one pure var ref.
        assert!(!is_pure_var_ref("$a(x)y", LexerConfig::default()));
    }

    #[test]
    fn pure_var_rejects_concatenation_and_trailing_text() {
        // Over-permissive cases a byte-set heuristic would accept.
        assert!(!is_pure_var_ref("$x$y", LexerConfig::default()));
        assert!(!is_pure_var_ref("$x.foo", LexerConfig::default()));
        assert!(!is_pure_var_ref("$x_$y", LexerConfig::default()));
        // Unterminated array index is not a pure reference.
        assert!(!is_pure_var_ref("$arr(idx", LexerConfig::default()));
    }

    /// A lone `:` ends a bare name (`$a:b` reads `a`, then text) while a run
    /// of two or more colons continues it (`$a:::b` names `a:::b`), Tcl 8.4.20
    /// through 9.1.0; `$(k)` is the empty-named array's element.
    #[test]
    fn pure_var_follows_the_separator_rule() {
        assert!(!is_pure_var_ref("$a:b", LexerConfig::default()));
        assert!(is_pure_var_ref("$a:::b", LexerConfig::default()));
        assert!(is_pure_var_ref("$a::", LexerConfig::default()));
        assert!(is_pure_var_ref("$(k)", LexerConfig::default()));
        assert!(is_pure_var_ref("$a([list p)])", LexerConfig::default()));
        assert_eq!(
            whole_word_scalar_var_name_with_config("$a:::b", LexerConfig::default()),
            Some("a:::b")
        );
        assert_eq!(
            whole_word_scalar_var_name_with_config("$a:b", LexerConfig::default()),
            None
        );
        assert_eq!(
            whole_word_scalar_var_name_with_config("$(k)", LexerConfig::default()),
            None
        );
    }

    #[test]
    fn braced_whole_name_array_ref_detection() {
        assert!(is_braced_whole_name_array_ref(
            "${a(1)}",
            LexerConfig::default()
        ));
        assert!(is_braced_whole_name_array_ref(
            "${arr(key)}",
            LexerConfig::default()
        ));
        // Plain braced scalar is not an array-shaped ref.
        assert!(!is_braced_whole_name_array_ref(
            "${foo}",
            LexerConfig::default()
        ));
        assert!(!is_braced_whole_name_array_ref(
            "$arr(1)",
            LexerConfig::default()
        ));
        assert!(!is_braced_whole_name_array_ref(
            "${a(1)}x",
            LexerConfig::default()
        ));
    }

    /// `${a{b}(1)}` names `a{b` then text `(1)}` in 8.4.20–8.6 and the
    /// nested `a{b}(1)` in 9.0–9.1, so only the 9.x grammar reads it as one
    /// braced array-shaped reference.
    #[test]
    fn braced_whole_name_array_ref_follows_the_release_brace_rule() {
        let tcl8 = LexerConfig {
            braced_var: tcl_dialect::BracedVarStyle::FirstClose,
            ..LexerConfig::default()
        };
        let tcl9 = LexerConfig {
            braced_var: tcl_dialect::BracedVarStyle::Tcl9Nesting,
            ..LexerConfig::default()
        };
        assert!(!is_braced_whole_name_array_ref("${a{b}(1)}", tcl8));
        assert!(is_braced_whole_name_array_ref("${a{b}(1)}", tcl9));
    }

    /// `$aŁ` reads the name `aŁ` in 8.4.20 and `a` then text in 8.5–9.1, so
    /// the word is one reference only under the 8.4 name grammar.
    #[test]
    fn pure_var_follows_the_dialect_name_grammar() {
        let tcl84 = LexerConfig {
            var_syntax: tcl_dialect::VarSyntax::Tcl84,
            ..LexerConfig::default()
        };
        assert!(is_pure_var_ref("$aŁ", tcl84));
        assert!(!is_pure_var_ref("$aŁ", LexerConfig::default()));
        assert_eq!(
            whole_word_scalar_var_name_with_config("$aŁ", tcl84),
            Some("aŁ")
        );
    }

    #[test]
    fn parse_command_substitution_basic() {
        let (cmd, args) = parse_command_substitution_with_config(
            "[llength $x]",
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert_eq!(cmd, "llength");
        assert_eq!(args, vec!["$x".to_string()]);
    }

    #[test]
    fn parse_command_substitution_with_whitespace() {
        let (cmd, args) = parse_command_substitution_with_config(
            "  [ set x 42 ]  ",
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert_eq!(cmd, "set");
        assert_eq!(args, vec!["x".to_string(), "42".into()]);
    }

    #[test]
    fn parse_command_substitution_rejects_non_bracketed() {
        assert!(
            parse_command_substitution_with_config("llength $x", tcl_lexer::LexerConfig::default())
                .is_none()
        );
        assert!(
            parse_command_substitution_with_config("[empty ", tcl_lexer::LexerConfig::default())
                .is_none()
        );
        assert!(
            parse_command_substitution_with_config("[]", tcl_lexer::LexerConfig::default())
                .is_none()
        );
    }

    #[test]
    fn parse_command_substitution_no_args() {
        let (cmd, args) =
            parse_command_substitution_with_config("[pwd]", tcl_lexer::LexerConfig::default())
                .unwrap();
        assert_eq!(cmd, "pwd");
        assert!(args.is_empty());
    }

    #[test]
    fn spans_basic_arg_offsets_are_exact() {
        let text = "[lindex $x 0]";
        let (cmd, args) = parse_command_substitution_with_spans_and_config(
            text,
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert_eq!(cmd, "lindex");
        assert_eq!(args.len(), 2);
        let (x_text, x_span) = &args[0];
        assert_eq!(x_text, "$x");
        assert_eq!(&text[x_span.start() as usize..x_span.end() as usize], "$x");
        let (zero_text, zero_span) = &args[1];
        assert_eq!(zero_text, "0");
        assert_eq!(
            &text[zero_span.start() as usize..zero_span.end() as usize],
            "0"
        );
    }

    #[test]
    fn spans_account_for_leading_whitespace_and_inner_padding() {
        let text = "  [ set x 42 ]  ";
        let (cmd, args) = parse_command_substitution_with_spans_and_config(
            text,
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert_eq!(cmd, "set");
        let (x_text, x_span) = &args[0];
        assert_eq!(x_text, "x");
        assert_eq!(&text[x_span.start() as usize..x_span.end() as usize], "x");
        let (v_text, v_span) = &args[1];
        assert_eq!(v_text, "42");
        assert_eq!(&text[v_span.start() as usize..v_span.end() as usize], "42");
    }

    #[test]
    fn spans_none_for_non_bracketed_or_empty() {
        assert!(
            parse_command_substitution_with_spans_and_config(
                "llength $x",
                tcl_lexer::LexerConfig::default()
            )
            .is_none()
        );
        assert!(
            parse_command_substitution_with_spans_and_config(
                "[]",
                tcl_lexer::LexerConfig::default()
            )
            .is_none()
        );
    }

    #[test]
    fn spans_none_for_multiple_top_level_commands() {
        // A second command after a newline/`;` inside the substitution body
        // is not a single-command shape this helper models.
        assert!(
            parse_command_substitution_with_spans_and_config(
                "[set x 1; set y 2]",
                tcl_lexer::LexerConfig::default()
            )
            .is_none()
        );
    }

    #[test]
    fn spans_nested_command_substitution_keeps_full_bracket_text() {
        let text = "[list [read $fd]]";
        let (cmd, args) = parse_command_substitution_with_spans_and_config(
            text,
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert_eq!(cmd, "list");
        assert_eq!(args.len(), 1);
        let (nested_text, nested_span) = &args[0];
        assert_eq!(nested_text, "[read $fd]");
        assert_eq!(
            &text[nested_span.start() as usize..nested_span.end() as usize],
            "[read $fd]"
        );
    }

    #[test]
    fn spans_braced_arg_keeps_full_brace_text() {
        let text = "[list {a b c}]";
        let (cmd, args) = parse_command_substitution_with_spans_and_config(
            text,
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert_eq!(cmd, "list");
        let (braced_text, braced_span) = &args[0];
        assert_eq!(braced_text, "{a b c}");
        assert_eq!(
            &text[braced_span.start() as usize..braced_span.end() as usize],
            "{a b c}"
        );
    }

    #[test]
    fn spans_empty_group_arg_not_overwidened() {
        let text = "[list {} x]";
        let (cmd, args) = parse_command_substitution_with_spans_and_config(
            text,
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert_eq!(cmd, "list");
        assert_eq!(args.len(), 2);
        let (empty_text, empty_span) = &args[0];
        assert_eq!(empty_text, "{}");
        assert_eq!(
            &text[empty_span.start() as usize..empty_span.end() as usize],
            "{}"
        );
        let (x_text, x_span) = &args[1];
        assert_eq!(x_text, "x");
        assert_eq!(&text[x_span.start() as usize..x_span.end() as usize], "x");
    }

    /// A non-degenerate braced variable reference (`${p}`, real name
    /// inside the braces) keeps its closing `}` — the raw `Var` token's
    /// span excludes it (same inner-end convention as `Str`/`Cmd`), and
    /// `Var` has no `group_closer()` entry since the *unbraced* `$name`
    /// form has no closer at all to unconditionally claim.
    #[test]
    fn spans_braced_var_keeps_closing_brace() {
        let text = "[file normalize ${p}]";
        let (cmd, args) = parse_command_substitution_with_spans_and_config(
            text,
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert_eq!(cmd, "file");
        assert_eq!(args[1].0, "${p}");
        assert_eq!(
            &text[args[1].1.start() as usize..args[1].1.end() as usize],
            "${p}"
        );
    }

    /// Control: an unbraced `$name` reference must not gain a spurious
    /// trailing `}` from the fix above.
    #[test]
    fn spans_unbraced_var_unaffected() {
        let text = "[file normalize $p]";
        let (cmd, args) = parse_command_substitution_with_spans_and_config(
            text,
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert_eq!(cmd, "file");
        assert_eq!(args[1].0, "$p");
    }

    /// A double-quoted word with no embedded substitution keeps its
    /// closing `"` in the returned text — the lexer's raw token span for
    /// the final content fragment excludes it (there is no dedicated
    /// token kind for a quoted word to attach `group_closer()` to, unlike
    /// `Str`/`Cmd`), so it must be recovered from the one-byte gap that
    /// widening otherwise leaves unclaimed.
    #[test]
    fn spans_quoted_word_keeps_closing_quote() {
        let text = r#"[string match "/api/*" $uri]"#;
        let (cmd, args) = parse_command_substitution_with_spans_and_config(
            text,
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert_eq!(cmd, "string");
        assert_eq!(args[1].0, "\"/api/*\"");
        assert_eq!(
            &text[args[1].1.start() as usize..args[1].1.end() as usize],
            "\"/api/*\""
        );
    }

    /// Same recovery applies when the quoted word's last fragment follows
    /// an embedded command substitution rather than being the whole word.
    #[test]
    fn spans_quoted_word_with_nested_command_sub_keeps_closing_quote() {
        let text = r#"[string match "a[foo]b" $c]"#;
        let (cmd, args) = parse_command_substitution_with_spans_and_config(
            text,
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert_eq!(cmd, "string");
        assert_eq!(args[1].0, "\"a[foo]b\"");
        assert_eq!(
            &text[args[1].1.start() as usize..args[1].1.end() as usize],
            "\"a[foo]b\""
        );
    }

    /// Control: when the closing quote directly follows an embedded
    /// `$var` substitution, the lexer already emits it as its own
    /// adjacent token (no gap) — confirms the fix above doesn't
    /// double-append in that shape.
    #[test]
    fn spans_quoted_word_after_var_substitution_keeps_closing_quote() {
        let text = r#"[string match "a$b" $c]"#;
        let (cmd, args) = parse_command_substitution_with_spans_and_config(
            text,
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert_eq!(cmd, "string");
        assert_eq!(args[1].0, "\"a$b\"");
        assert_eq!(
            &text[args[1].1.start() as usize..args[1].1.end() as usize],
            "\"a$b\""
        );
    }

    /// A quoted word that opens *directly* on a command substitution must not
    /// come back with a doubled `[` and no closing `]` (`"[[lindex $x 0]"`).
    /// The raw token spans overlap in this shape — `parse_quoted`'s
    /// empty-content clamp extends the opening `Esc` one byte over the `[`
    /// that stopped its scan, and the `Cmd` token starts on that same `[` —
    /// so concatenating raw token text emits the shared byte twice.
    #[test]
    fn spans_quoted_word_opening_on_command_sub_is_not_doubled() {
        let text = r#"[list "[lindex $x 0]"]"#;
        let (cmd, args) = parse_command_substitution_with_spans_and_config(
            text,
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert_eq!(cmd, "list");
        assert_eq!(args.len(), 1);
        assert_eq!(args[0].0, "\"[lindex $x 0]\"");
        assert_eq!(
            &text[args[0].1.start() as usize..args[0].1.end() as usize],
            "\"[lindex $x 0]\""
        );
    }

    /// The same clamp extends the opening `Esc` over a `$` introducer, so a
    /// quoted word opening directly on a variable substitution is the other
    /// half of the overlap family.
    #[test]
    fn spans_quoted_word_opening_on_var_sub_is_not_doubled() {
        let text = r#"[list "$x"]"#;
        let (cmd, args) = parse_command_substitution_with_spans_and_config(
            text,
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert_eq!(cmd, "list");
        assert_eq!(args[0].0, "\"$x\"");
        assert_eq!(
            &text[args[0].1.start() as usize..args[0].1.end() as usize],
            "\"$x\""
        );
    }

    /// The overlap-family table: the shape that overlaps plus its three
    /// neighbours, each pinned on the invariant at stake — a returned
    /// argument's text is exactly the source its own span covers, so the two
    /// cannot disagree.
    #[test]
    fn spans_argument_text_always_matches_its_own_span() {
        for text in [
            r#"[list "[lindex $x 0]"]"#,
            r#"[list "a[foo]"]"#,
            r"[list a[lindex $x 0]b]",
            r"[list ${p}]",
            r#"[list "$x"]"#,
            r#"[list "a$b" {c d} [e]]"#,
        ] {
            let (_cmd, args) = parse_command_substitution_with_spans_and_config(
                text,
                tcl_lexer::LexerConfig::default(),
            )
            .unwrap_or_else(|| panic!("{text} should parse as one command substitution"));
            for (arg_text, span) in &args {
                assert_eq!(
                    arg_text.as_str(),
                    &text[span.start() as usize..span.end() as usize],
                    "argument text and span disagree for {text}"
                );
            }
        }
    }
}
