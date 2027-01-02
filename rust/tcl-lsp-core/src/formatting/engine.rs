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

//! Core formatting engine.
//!
//! Parses Tcl source into commands, identifies body / expr /
//! param-list arguments via the registry, recursively formats
//! bodies, and reconstructs the output (K&R braces, blank-line
//! policy, comment normalisation, switch bodies, long-line
//! backslash splitting, and `&&`/`||` expression wrapping).
//!
//! The entry point is [`format_tcl`]; everything else is the
//! private machinery [`format_tcl`] drives.

use tcl_compiler::lambda_literal::split_lambda_literal_decoded;
use tcl_lexer::{ExprTokenType, SourceMap, Span, Token, TokenType};
use tcl_registry::{ArgRole, CaseListSpec, CommandRegistry, Traits};

use super::alignment::{Sheet, align_braced, keep_continuations};
use super::config::{Alignment, FormatterConfig};
use super::directives::{Blocks, file_config, is_directive};
use super::script_layout::{
    closed_tokens, join_continued_lines, opens_quoted, separator_spaces, separators,
    trim_end_blanks, trim_line_ends,
};
use tcl_syntax::expr::ExprNode;
use tcl_syntax::word_rules::WordValueRules;

/// Depth cap for [`format_body`]'s (and [`format_case_list_body`]'s) recursion
/// over nested control-flow bodies. Reuses their existing
/// `indent_level` parameter as the depth signal rather than threading a
/// separate one: `indent_level` already increments by exactly one per
/// nested body, the same shape the depth cap needs.
///
/// This crate is consumed both by binaries that run formatting on a
/// generously-sized dedicated thread (`tcl-lsp-server`, the `tcl` CLI,
/// `f5q-cli`) and, via `bigip-query-wasm`, from a WASM host whose stack
/// budget is outside this crate's control — so, like
/// `tcl_runtime::interp::NATIVE_EVAL_DEPTH_LIMIT`, this must be safe on a
/// small ambient stack, not just a generously-sized one.
///
/// Empirically measured on this crate's native build, run on a plain 2 MiB
/// thread stack (`cargo test`'s per-test default): unguarded nested `if`
/// bodies overflow the stack (SIGABRT) between depth 800 and 1200 — a much
/// larger margin than the analyser's or the optimiser passes' (this
/// recursion's per-level frame cost is lighter), but 128 is kept
/// consistent with the same conservative reasoning used for the WASM
/// runtime: comfortably safe even against a meaningfully smaller WASM
/// stack, while still far more headroom than realistic (even
/// generated/templated) Tcl needs to format.
pub(super) const MAX_FORMAT_DEPTH: tcl_core_types::RecursionLimit =
    tcl_core_types::RecursionLimit(128);

/// What kind of argument this is for formatting purposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArgKind {
    /// Plain argument — reconstruct from tokens.
    Word,
    /// Script body — recursively format, wrap in `{}`.
    Body,
    /// Structural keyword (`else`, `elseif`, `then`, `finally`,
    /// `on`, `trap`).
    Keyword,
    /// Parameter list — normalise internal whitespace.
    ParamList,
    /// `ArgRole::LambdaLiteral` argument (`apply`'s `{argList body ?ns?}`
    /// shape) — the parameter-list element is normalised and the body
    /// element recursively formatted, then reassembled; never fed to
    /// `format_body` as a whole (that would misread the parameter word as a
    /// command name).
    LambdaLiteral,
}

/// A single argument to a command.
pub(super) struct CommandArg {
    pub(super) kind: ArgKind,
    pub(super) tokens: Vec<Token>,
    /// Concatenated token text (delimiters stripped by the lexer).
    pub(super) text: String,
    /// First token was a braced `{…}` literal.
    pub(super) is_braced: bool,
    /// The argument was `"`-quoted, after a `{*}` or not.
    is_quoted: bool,
    /// The recursively reformatted script content of a `Body` argument, or
    /// (for `LambdaLiteral`) of just its body *element* — the parameter-list
    /// element is never fed here, only normalised at reconstruction time
    /// (`render_lambda_literal_arg`).
    formatted_body: Option<String>,
    /// [`Body::trimmed`] of `formatted_body`.
    body_trimmed: bool,
}

/// A comment line captured during parsing, with its original source
/// indentation so the formatter can either re-indent it to the code column
/// (`align_comments_to_code`, the default) or preserve where the author put it.
#[derive(Clone)]
pub(super) struct CommentLine {
    /// Leading whitespace on the comment's original line, when the comment
    /// stood alone at the start of its line. `None` for one behind a `;` that
    /// no command precedes, which has no standalone column to preserve.
    orig_indent: Option<String>,
    /// The comment text, starting at `#`.
    pub(super) text: String,
    /// Its bytes in the formatter slice.
    pub(super) span: Span,
}

/// A single Tcl command with its arguments, ready for reformatting.
pub(super) struct ParsedCommand {
    name: String,
    /// Byte offset of the written command head in this formatter slice.
    head_start: u32,
    /// The registry name [`Self::name`] effectively resolves to — the command
    /// this call really *is* once the document's `namespace import` / `interp
    /// alias` / `rename` / built-in-shadowing `proc` statements are folded
    /// in.  Equal to [`Self::name`] until [`identify_body_args`]
    /// resolves it, and empty for a head whose binding was provably taken over,
    /// which every registry query then answers "unknown" for.
    resolved_name: String,
    pub(super) args: Vec<CommandArg>,
    preceding_comments: Vec<CommentLine>,
    preceding_blank_lines: usize,
    /// The separator that terminated this command was a bare `;` on the same
    /// line (no newline). Lets the emitter keep `a; b` on one line when
    /// `replace_semicolons_with_newlines` is disabled.
    terminated_by_semicolon: bool,
    /// The comment behind this command, on its last line: `cmd ;# text`.
    trailing_comment: Option<CommentLine>,
}

impl ParsedCommand {
    /// The comments before the command that stand on lines of their own.
    pub(super) fn standalone_comments(&self) -> impl Iterator<Item = &CommentLine> {
        self.preceding_comments
            .iter()
            .filter(|comment| comment.orig_indent.is_some())
    }

    /// Every comment before or behind the command.
    pub(super) fn comments(&self) -> impl Iterator<Item = &CommentLine> {
        self.preceding_comments.iter().chain(&self.trailing_comment)
    }

    /// The bytes of its words in the formatter slice.
    pub(super) fn span(&self) -> Option<Span> {
        let mut words = self.args.iter().flat_map(|arg| &arg.tokens);
        let first = words.next()?;
        let last = words.next_back().unwrap_or(first);
        Some(Span::new(first.span.start(), last.span.end()))
    }
}

// Token → raw source reconstruction

/// A fragment of a word with each backslash-newline as the one space Tcl
/// reads. In a `"…"` word the blanks before it are data and stay; around a
/// bare word they separate, and go with it.
fn join_fragment(text: &str, in_quotes: bool) -> String {
    if in_quotes {
        // dialect-drift-ok: a quoted fragment, never a braced word, so the
        // dialect's `brace_backslash_newline` axis does not apply: every
        // modelled runtime folds a continuation here.
        tcl_syntax::backslash::collapse_brace_continuations_str(text).into_owned()
    } else {
        tcl_syntax::backslash::collapse_separator_continuations_str(text).into_owned()
    }
}

/// Rebuild source text from a single token, re-adding delimiters.
///
/// Quote fragments and literal dollar tokens keep their source spelling.
fn reconstruct_raw(
    sm: &SourceMap,
    tok: Token,
    in_quotes: bool,
    config: tcl_lexer::LexerConfig,
) -> String {
    match tok.kind {
        TokenType::Str if in_quotes || tok.content_offset == 0 => sm.text(tok.span).to_owned(),
        TokenType::Str => format!("{{{}}}", sm.token_text(tok)),
        TokenType::Cmd => format!("[{}]", join_continued_lines(sm.token_text(tok), config)),
        TokenType::Var => {
            let raw = sm.text(tok.span);
            if raw.starts_with("${") {
                format!("${{{}}}", sm.token_text(tok))
            } else {
                format!("${}", sm.token_text(tok))
            }
        }
        TokenType::Expand => "{*}".to_owned(),
        // `JimTcl`'s `$(…)`: reconstruct the sugar around the expression
        // body, or formatting a Jim file rewrites `$($a*2)` to `$a*2`.
        TokenType::ExprSugar => format!("$({})", sm.token_text(tok)),
        _ => join_fragment(sm.token_text(tok), in_quotes),
    }
}

/// Whether `tok` is a `$name(index)` whose index substitutes. Braces would
/// make the index text: `${a($i)}` is the element named `$i`.
fn index_substitutes(sm: &SourceMap, tok: Token) -> bool {
    tok.content_offset == 1
        && tcl_syntax::naming::split_array_name(sm.token_text(tok))
            .1
            .is_some_and(|index| index.contains(['$', '[', '\\']))
}

/// Rebuild an argument's source text from its tokens, optionally
/// rewriting `$var` → `${var}`.
fn reconstruct_arg(sm: &SourceMap, arg: &CommandArg, config: &FormatterConfig) -> String {
    use std::fmt::Write as _;
    if let (ArgKind::Word, Some(list)) = (arg.kind, &arg.formatted_body) {
        return format!("{{{list}}}");
    }
    let mut raw = String::new();
    // The quotation marks of `{*}"…"` open after the `{*}`.
    let (expand, tokens) = match arg.tokens.split_first() {
        Some((first, rest)) if first.kind == TokenType::Expand => ("{*}", rest),
        _ => ("", arg.tokens.as_slice()),
    };
    let close = tokens
        .iter()
        .position(|tok| !tok.in_quote)
        .filter(|&idx| arg.is_quoted && idx + 1 < tokens.len());
    for (idx, &tok) in tokens.iter().enumerate() {
        if config.enforce_braced_variables
            && close.is_none()
            && tok.kind == TokenType::Var
            && !index_substitutes(sm, tok)
        {
            let _ = write!(raw, "${{{}}}", sm.token_text(tok));
        } else {
            raw.push_str(&reconstruct_raw(
                sm,
                tok,
                arg.is_quoted && close.is_none_or(|c| idx <= c),
                config.lexer_config(),
            ));
        }
        if close == Some(idx) {
            raw.push('"');
        }
    }
    if arg.is_quoted {
        format!("{expand}\"{raw}{}", if close.is_some() { "" } else { "\"" })
    } else {
        format!("{expand}{raw}")
    }
}

/// Re-render a parameter list's interior text with single-space separators,
/// wrapped back in `{…}`.
///
/// A parameter list **is** a Tcl list, so it is parsed and re-rendered through
/// the shared `tcl_syntax::list` implementation (`Tcl_SplitList` +
/// `Tcl_Merge`) rather than scanned by hand. The hand-rolled scan this
/// replaced split on whitespace and balanced braces only, so it silently
/// changed a proc's **arity**: `proc f {a\<newline> b}` has two required
/// parameters in C Tcl 9 (the backslash-newline is collapsed to a space by
/// the script pre-pass *before* the word is list-parsed), but re-emitting the
/// pieces joined by a space produced `{a\ b}` — one *optional* parameter `a`
/// defaulting to `b`.
///
/// Two shared pieces do the work, in the order C Tcl applies them, and both
/// under the **document's** dialect rather than a re-derived default:
///
/// 1. [`WordValueRules::collapse_braced_word`] — the script-level
///    `\<newline>` pre-pass, which applies even inside braces on a dialect
///    that folds it (`JimTcl` keeps the bytes).
/// 2. [`tcl_syntax::list::normalise_spacing`] — the list split/merge.
///
/// A list that does not parse (an unmatched brace or quote — routine while a
/// signature is being typed) has no canonical rendering, so the original text
/// is preserved verbatim.
fn normalise_param_list(text: &str, rules: WordValueRules) -> String {
    let collapsed = rules.collapse_braced_word(text);
    match tcl_syntax::list::normalise_spacing(&collapsed) {
        Ok(rendered) => format!("{{{rendered}}}"),
        Err(_) => format!("{{{text}}}"),
    }
}

// Command parsing

/// Count blank lines represented by an EOL token's text (each
/// newline beyond the first is a blank line).
fn count_newlines(text: &str) -> usize {
    text.matches('\n').count().saturating_sub(1)
}

/// The leading whitespace on the source line containing `offset`, but only when
/// everything before `offset` on that line is whitespace — i.e. the comment
/// stands alone at line start. Returns `None` for a mid-line (inline `;#`)
/// comment, which has no standalone column to preserve.
fn comment_orig_indent(source: &str, offset: usize) -> Option<String> {
    let line_start = source.get(..offset)?.rfind('\n').map_or(0, |p| p + 1);
    let prefix = source.get(line_start..offset)?;
    if prefix.bytes().all(|b| b == b' ' || b == b'\t') {
        Some(prefix.to_owned())
    } else {
        None
    }
}

/// Add `tok` to the last of `argv`, or to a word of its own. `starts_word` is
/// whether it follows a separator, `previous` the kind of token before it.
fn add_word_token(
    source: &str,
    sm: &SourceMap,
    tok: Token,
    (starts_word, previous): (bool, TokenType),
    argv: &mut Vec<CommandArg>,
) {
    let is_quoted = opens_quoted(source, tok);
    let text = sm.token_text(tok);
    match argv.last_mut() {
        Some(last) if !starts_word => {
            last.is_quoted |= previous == TokenType::Expand && is_quoted;
            last.tokens.push(tok);
            last.text.push_str(text);
        }
        _ => argv.push(CommandArg {
            kind: ArgKind::Word,
            tokens: vec![tok],
            text: text.to_owned(),
            is_braced: tok.kind == TokenType::Str,
            is_quoted,
            formatted_body: None,
            body_trimmed: false,
        }),
    }
}

/// Parse Tcl source into structured commands plus any trailing
/// comments.
pub(super) fn parse_commands(
    source: &str,
    sm: &SourceMap,
    tokens: &[Token],
) -> (Vec<ParsedCommand>, Vec<CommentLine>) {
    let mut commands: Vec<ParsedCommand> = Vec::new();
    let mut pending_comments: Vec<CommentLine> = Vec::new();
    let mut pending_blank_lines = 0usize;

    let mut argv: Vec<CommandArg> = Vec::new();
    let mut prev_type = TokenType::Eol;
    // The last command ended with a `;`, and its line goes on.
    let mut on_command_line = false;

    let flush = |argv: &mut Vec<CommandArg>,
                 pending_comments: &mut Vec<CommentLine>,
                 pending_blank_lines: usize,
                 terminated_by_semicolon: bool,
                 commands: &mut Vec<ParsedCommand>| {
        if argv.is_empty() {
            return;
        }
        let taken_args = std::mem::take(argv);
        let name = taken_args.first().map_or_default(|a| a.text.clone());
        let head_start = taken_args
            .first()
            .and_then(|arg| arg.tokens.first())
            .map_or(0, |token| token.span.start());
        commands.push(ParsedCommand {
            resolved_name: name.clone(),
            name,
            head_start,
            args: taken_args,
            preceding_comments: std::mem::take(pending_comments),
            preceding_blank_lines: pending_blank_lines,
            terminated_by_semicolon,
            trailing_comment: None,
        });
    };

    for &tok in tokens {
        match tok.kind {
            TokenType::Eof => break,
            TokenType::Comment => {
                let comment = CommentLine {
                    orig_indent: comment_orig_indent(source, tok.span.start() as usize),
                    text: sm.text(tok.span).to_owned(),
                    span: tok.span,
                };
                if on_command_line && let Some(command) = commands.last_mut() {
                    command.trailing_comment = Some(comment);
                } else {
                    pending_comments.push(comment);
                }
                continue;
            }
            TokenType::Sep => {
                prev_type = TokenType::Sep;
                continue;
            }
            TokenType::Eol => {
                let separator = sm.text(tok.span);
                let newlines = count_newlines(separator);
                let same_line = !separator.contains('\n');
                on_command_line = same_line && (on_command_line || !argv.is_empty());
                if argv.is_empty() {
                    pending_blank_lines += newlines;
                } else {
                    flush(
                        &mut argv,
                        &mut pending_comments,
                        pending_blank_lines,
                        same_line,
                        &mut commands,
                    );
                    pending_blank_lines = newlines;
                }
                prev_type = TokenType::Eol;
                continue;
            }
            _ => {}
        }

        // segmentation-drift-ok: the formatter's own
        // `parse_commands` is a word grouper that must also keep the trivia
        // (comments, blank-line runs) `WordSpan` deliberately does not carry.
        let starts_word = matches!(prev_type, TokenType::Sep | TokenType::Eol);
        add_word_token(source, sm, tok, (starts_word, prev_type), &mut argv);
        prev_type = tok.kind;
    }

    flush(
        &mut argv,
        &mut pending_comments,
        pending_blank_lines,
        false,
        &mut commands,
    );
    (commands, pending_comments)
}

// Body / expr / param-list argument identification

/// Mark body / keyword / param-list arguments in place, entirely from
/// registry data.
///
/// Every classification here comes from the command's spec, so no command
/// name appears:
///
/// * **Bodies** are the [`ArgRole::Body`] positions the spec (or its dynamic
///   resolver) reports — for `if` and `try` that is the C-Tcl-shaped clause
///   walk, which knows where a body may legally sit and is the same walk that
///   drives the E004 shape diagnostic.
/// * **Block vs inline** comes from [`tcl_registry::ArgPresentation`]: a body
///   argument is expanded onto its own lines unless the spec declares it
///   `InlineScript`, which is how `for`'s `start` and
///   `next` scripts stay on the header line.
/// * **Structural keywords** are the [`ArgRole::Keyword`] positions the same
///   resolvers report. That is *structural*, not textual: a data word that
///   merely spells `else` is not a keyword unless the grammar puts a keyword
///   there, and `if {1} {a} else then` correctly treats the trailing `then`
///   as the else-branch body, not a keyword.
/// * **Parameter lists** and **lambda literals** are their own roles.
///
/// Because the lookup goes through the registry, the explicitly-global
/// spellings (`::if`, `::for`, `::try`) resolve to the same grammar as their
/// bare forms — a false negative the old literal name comparisons had.
pub(super) fn identify_body_args(
    cmd: &mut ParsedCommand,
    registry: &CommandRegistry,
    identities: &tcl_compiler::realm::CommandBindingRealm,
    source_offset: u32,
) {
    // {*}-expanded command word: dynamic identity, skip.
    if cmd
        .args
        .first()
        .and_then(|a| a.tokens.first())
        .is_some_and(|t| t.kind == TokenType::Expand)
    {
        return;
    }

    // Resolve the head's *effective command identity* once, and let every
    // registry-driven decision below — body / keyword / param-list / lambda
    // roles, presentation, expression bracing, keyword rewrites, the traits —
    // key off it.  Without this a document doing `rename format
    // origfmt` or `interp alias {} myfmt {} format` is laid out under
    // the grammar of the command it no longer is.
    //
    cmd.resolved_name = identities
        .head_words(&cmd.name, source_offset.saturating_add(cmd.head_start))
        .resolved
        .to_owned();
    let name = cmd.resolved_name.clone();
    // Post-name argument texts, owned so the immutable borrow of
    // `cmd.args` is released before the role-driven mutation below.
    let arg_texts: Vec<String> = cmd.args.iter().skip(1).map(|a| a.text.clone()).collect();

    let refs: Vec<&str> = arg_texts.iter().map(String::as_str).collect();
    let body_indices = registry.arg_indices_for_role(&name, &refs, ArgRole::Body);
    let keyword_indices = registry.arg_indices_for_role(&name, &refs, ArgRole::Keyword);
    let param_indices = registry.arg_indices_for_role(&name, &refs, ArgRole::ParamList);
    let lambda_indices = registry.arg_indices_for_role(&name, &refs, ArgRole::LambdaLiteral);
    for idx in body_indices {
        let actual = idx + 1; // +1 for the command-name slot.
        if actual < cmd.args.len()
            && cmd.args[actual].is_braced
            && registry.arg_presentation(&name, &refs, idx).is_block()
        {
            cmd.args[actual].kind = ArgKind::Body;
        }
    }
    for idx in lambda_indices {
        let actual = idx + 1; // +1 for the command-name slot.
        if actual < cmd.args.len() && cmd.args[actual].is_braced {
            cmd.args[actual].kind = ArgKind::LambdaLiteral;
        }
    }

    // Structural keywords (`then` / `elseif` / `else`, `on` / `trap` /
    // `finally`, `control::do`'s `while`/`until`) — by grammar position, not
    // by word value.
    for idx in keyword_indices {
        let actual = idx + 1;
        if actual < cmd.args.len() {
            cmd.args[actual].kind = ArgKind::Keyword;
        }
    }

    // Parameter lists.
    for idx in param_indices {
        let actual = idx + 1;
        if actual < cmd.args.len() && cmd.args[actual].is_braced {
            cmd.args[actual].kind = ArgKind::ParamList;
        }
    }
}

/// Indices into `cmd.args` of braced expression arguments.
fn identify_expr_args(cmd: &ParsedCommand, registry: &CommandRegistry) -> Vec<usize> {
    let arg_texts: Vec<&str> = cmd.args.iter().skip(1).map(|a| a.text.as_str()).collect();
    registry
        .arg_indices_for_role(&cmd.resolved_name, &arg_texts, ArgRole::Expr)
        .into_iter()
        .map(|idx| idx + 1)
        .collect()
}

// Comment formatting

/// Format a comment per config.
fn format_comment(comment_text: &str, config: &FormatterConfig) -> String {
    if comment_text.is_empty() || comment_text == "#" {
        return "#".to_owned();
    }
    let after_hashes = comment_text.trim_start_matches('#');
    let num_hashes = comment_text.len() - after_hashes.len();
    if after_hashes.is_empty() {
        return "#".repeat(num_hashes);
    }
    let is_commented_code = !after_hashes.chars().next().is_some_and(char::is_whitespace);
    let hashes = "#".repeat(num_hashes);
    if is_commented_code {
        // Commented-out code is not string data; collapse continuations fully.
        format!("{hashes}{}", join_fragment(after_hashes, false))
    } else if config.space_after_comment_hash {
        format!("{hashes}{}", trim_end_blanks(after_hashes))
    } else {
        format!("{hashes}{}", trim_end_blanks(after_hashes.trim_start()))
    }
}

// Blank-line computation

/// How many blank lines to insert before `commands[index]`.
fn compute_blank_lines(
    commands: &[ParsedCommand],
    index: usize,
    config: &FormatterConfig,
) -> usize {
    if index == 0 {
        return 0;
    }
    let current = &commands[index];
    let prev = &commands[index - 1];
    // registry-axis-ok: irreducible — `blank_lines_between_procs` is a style
    // policy about literally `proc` (its own doc comment: "Blank lines
    // between proc definitions"), not about every `DefinesProcedure`-trait
    // command (TclOO class/object definers, iRules' own `proc`, …);
    // widening it to the trait would change formatter output for those
    // other definers, which nothing asked for; until never
    if prev.name == "proc" && current.name == "proc" {
        return config.blank_lines_between_procs;
    }
    // registry-axis-ok: irreducible — same reason; until never
    if prev.name == "proc" || current.name == "proc" {
        return config.blank_lines_between_blocks;
    }
    current
        .preceding_blank_lines
        .min(config.max_consecutive_blank_lines)
}

// Case-list body formatting

/// Format a registry-declared case list, recursing only into elements the
/// shared descriptor parser proved are action bodies.
fn format_case_list_body(
    body_text: &str,
    body_source_offset: u32,
    case_list: &CaseListSpec,
    config: &FormatterConfig,
    registry: &CommandRegistry,
    identities: &tcl_compiler::realm::CommandBindingRealm,
    indent_level: usize,
) -> Body {
    let shape = tcl_syntax::case_list::CaseListShape {
        clause_flags: case_list.clause_flags,
        clause_value_flags: case_list.clause_value_flags,
    };
    let clauses = tcl_syntax::case_list::split_case_list(body_text, &shape);
    let mut elements = clauses
        .iter()
        .flat_map(|clause| {
            clause
                .flags
                .iter()
                .copied()
                .chain(clause.pattern)
                .chain(clause.body)
        })
        .collect::<Vec<_>>();
    elements.sort_unstable_by_key(|element| element.start);
    elements.dedup_by_key(|element| element.start);
    if elements.is_empty() {
        return Body::from(body_text.to_owned());
    }
    let action_starts = clauses
        .iter()
        .filter(|clause| clause.valid)
        .filter_map(|clause| clause.body.map(|body| body.start))
        .collect::<std::collections::BTreeSet<_>>();

    let indent = config.make_indent(indent_level);
    let inner_level = indent_level + 1;
    let mut lines: Vec<Body> = Vec::new();
    let mut prefix = Vec::new();
    for element in elements {
        // `case_list::Element` includes braces in `start`, but (like Tcl's
        // list parser) reports the interior range for a quoted element.  A
        // formatter must reconstruct the original list *word*, not merely
        // its value: dropping quotes can split one pattern into several
        // elements and change the clause pairing.
        let quoted = !element.braced
            && element.start > 0
            && body_text.as_bytes().get(element.start - 1) == Some(&b'"')
            && body_text.as_bytes().get(element.end) == Some(&b'"');
        let raw_start = element.start - usize::from(quoted);
        let raw_end = element.end + usize::from(element.braced || quoted);
        let Some(raw) = body_text.get(raw_start..raw_end) else {
            return Body::from(body_text.to_owned());
        };
        if action_starts.contains(&element.start) {
            if element.braced {
                let content_range = element.content_range();
                let Some(content) = body_text.get(content_range.clone()) else {
                    return Body::from(body_text.to_owned());
                };
                if content == case_list.fallthrough_body.unwrap_or("\0")
                    || closed_tokens(content, config.lexer_config()).is_none()
                {
                    prefix.push(raw.to_owned());
                    lines.push(format!("{indent}{}", prefix.join(" ")).into());
                } else {
                    let action_source_offset = body_source_offset
                        .saturating_add(u32::try_from(content_range.start).unwrap_or(u32::MAX));
                    let formatted = format_body(
                        content,
                        action_source_offset,
                        config,
                        registry,
                        identities,
                        inner_level,
                    );
                    let head = prefix.join(" ");
                    if formatted.text.trim().is_empty() {
                        lines.push(format!("{indent}{head} {{}}").into());
                    } else {
                        lines.push(format!("{indent}{head} {{").into());
                        lines.push(formatted);
                        lines.push(format!("{indent}}}").into());
                    }
                }
            } else {
                prefix.push(raw.to_owned());
                lines.push(format!("{indent}{}", prefix.join(" ")).into());
            }
            prefix.clear();
        } else {
            prefix.push(raw.to_owned());
        }
    }
    if !prefix.is_empty() {
        lines.push(format!("{indent}{}", prefix.join(" ")).into());
    }
    let trimmed = lines.iter().any(|line| line.trimmed);
    let lines: Vec<String> = lines
        .into_iter()
        .map(|line| {
            if trimmed {
                line.trim(config)
            } else {
                line.text
            }
        })
        .collect();
    Body {
        text: lines.join("\n"),
        trimmed,
    }
}

// Long-line expression wrapping

/// Wrap a braced expression at its outermost `&&` and `||`: the new text
/// between the braces, or `None` where there is no such operator or a line
/// must end where it does. Each operand keeps its text, since a blank in a
/// string, a braced word or a command can be data.
fn wrap_braced_expr(text: &str, config: &FormatterConfig, indent_level: usize) -> Option<String> {
    let (tokens, faulty) = tcl_lexer::tokenise_expr_checked_for_profile(text, config.profile);
    if faulty {
        return None;
    }
    let mut chunks = vec![String::new()];
    let mut parens = 0usize;
    let mut at = 0;
    let mut blank = false;
    for token in &tokens {
        let start = token.start as usize;
        match token.kind {
            ExprTokenType::Eof => break,
            // A comment runs to the end of its line.
            ExprTokenType::Comment => return None,
            _ if start != at => return None,
            ExprTokenType::ParenOpen => parens += 1,
            ExprTokenType::ParenClose => parens = parens.saturating_sub(1),
            _ => {}
        }
        at = start + token.text.len();
        if token.kind == ExprTokenType::Whitespace {
            blank = true;
            continue;
        }
        let breaks = parens == 0
            && token.kind == ExprTokenType::Operator
            && matches!(token.text.as_str(), "&&" | "||");
        let chunk = chunks.last_mut()?;
        if breaks {
            chunks.push(token.text.clone());
        } else {
            if blank && !chunk.is_empty() {
                chunk.push(' ');
            }
            chunk.push_str(&token.text);
        }
        blank = false;
    }
    if chunks.len() == 1 || at != text.len() {
        return None;
    }

    let expr_indent = config.make_indent(indent_level + 1);
    let cmd_indent = config.make_indent(indent_level);
    let inner = chunks
        .iter()
        .map(|c| format!("{expr_indent}{c}"))
        .collect::<Vec<_>>()
        .join("\n");
    Some(format!("\n{inner}\n{cmd_indent}"))
}

/// Estimate the content length after `args[start]` on the first
/// line.
fn estimate_trailing_len(args: &[CommandArg], start: usize) -> usize {
    let mut length = 0;
    for arg in &args[start..] {
        match arg.kind {
            ArgKind::Body => {
                length += 2; // " {"
                break;
            }
            ArgKind::Keyword => length += 1 + arg.text.len(),
            _ => length += 1 + arg.text.len() + if arg.is_braced { 2 } else { 0 },
        }
    }
    length
}

/// Current column from accumulated parts.
fn current_col(parts: &[String], indent_len: usize) -> usize {
    let text: String = parts.concat();
    match text.rfind('\n') {
        None => indent_len + text.len(),
        Some(nl) => text.len() - nl - 1,
    }
}

// Backslash-continuation line splitting

/// Greedy line splitting at the given space positions. Callers pass only
/// positions that are safe word separators (outside double-quoted strings); a
/// space *inside* a `"…"` is string data, not a separator, and breaking there
/// would alter the string's value, so such positions are never offered here.
fn greedy_split(
    line: &str,
    spaces: &[usize],
    max_len: usize,
    cont_indent: &str,
) -> Option<Vec<String>> {
    if spaces.is_empty() {
        return None;
    }
    let indent_len = line.len() - line.trim_start().len();
    let mut segments: Vec<String> = Vec::new();
    let mut seg_start = 0usize;
    let mut last_good: Option<usize> = None;

    let commit_break = |segments: &mut Vec<String>,
                        seg_start: &mut usize,
                        last_good: &mut Option<usize>,
                        break_pos: usize| {
        let mut text = line[*seg_start..break_pos].to_owned();
        if *seg_start > 0 && *seg_start > indent_len {
            text = format!("{cont_indent}{text}");
        }
        segments.push(format!("{text} \\"));
        *seg_start = break_pos + 1;
        *last_good = None;
    };

    for &sp in spaces {
        let seg_len = if seg_start == 0 {
            sp + 2
        } else {
            cont_indent.len() + (sp - seg_start) + 2
        };
        if seg_len <= max_len {
            last_good = Some(sp);
        } else if let Some(lg) = last_good {
            commit_break(&mut segments, &mut seg_start, &mut last_good, lg);
            let new_len = cont_indent.len() + (sp - seg_start) + 2;
            last_good = if new_len <= max_len { Some(sp) } else { None };
        } else {
            commit_break(&mut segments, &mut seg_start, &mut last_good, sp);
        }
    }

    if segments.is_empty() {
        {
            let lg = last_good?;
            commit_break(&mut segments, &mut seg_start, &mut last_good, lg);
        }
    }

    let mut remainder = line[seg_start..].to_owned();
    if seg_start > 0 && seg_start > indent_len {
        remainder = format!("{cont_indent}{remainder}");
    }
    segments.push(remainder);
    Some(segments)
}

/// Split a long line using `\` continuation, preferring shallow
/// breaks. `line` may be the first line of a longer `command`.
fn split_long_line(
    command: &str,
    line: &str,
    config: &FormatterConfig,
    cont_indent: &str,
) -> Option<String> {
    let indent_len = line.len() - line.trim_start().len();
    let spaces: Vec<_> = separator_spaces(command, config.lexer_config())
        .into_iter()
        .filter(|(at, _)| (indent_len..line.len()).contains(at))
        .collect();
    split_at_spaces(line, 0, &spaces, config.max_line_length, cont_indent)
}

/// [`split_long_line`] at `spaces`, each with the number of `[…]` around it.
/// `depth` is that number at the start of `line`.
fn split_at_spaces(
    line: &str,
    depth: u32,
    spaces: &[(usize, u32)],
    max_len: usize,
    cont_indent: &str,
) -> Option<String> {
    if line.len() <= max_len {
        return None;
    }
    // A rest that starts inside `[…]` is laid out from there.
    let mut outermost = depth;
    let spaces: Vec<(usize, u32)> = spaces
        .iter()
        .map(|&(at, depth)| {
            outermost = outermost.min(depth);
            (at, depth - outermost)
        })
        .collect();
    let deepest = spaces.iter().map(|&(_, depth)| depth).max()?;
    // Where no separator splits it, the line stays too long. A blank inside
    // a string is never used instead: a break there changes the string.
    let mut segments = (0..=deepest).find_map(|depth| {
        let spaces: Vec<usize> = spaces
            .iter()
            .filter(|space| space.1 <= depth)
            .map(|space| space.0)
            .collect();
        greedy_split(line, &spaces, max_len, cont_indent).filter(|segments| segments.len() > 1)
    })?;
    let last = segments.pop()?;
    let rest = line.len() + cont_indent.len() - last.len();
    let depth = spaces.iter().find(|space| space.0 + 1 == rest)?.1;
    let in_rest: Vec<(usize, u32)> = spaces
        .iter()
        .filter(|space| space.0 >= rest)
        .map(|&(at, depth)| (at - rest + cont_indent.len(), depth))
        .collect();
    segments.push(split_at_spaces(&last, depth, &in_rest, max_len, cont_indent).unwrap_or(last));
    Some(segments.join("\n"))
}

/// Try to split a long commented-out command using `\`
/// continuation.
fn split_commented_code(
    comment_text: &str,
    config: &FormatterConfig,
    indent: &str,
    indent_level: usize,
) -> Option<String> {
    if comment_text.len() < 2 {
        return None;
    }
    let after_hash = &comment_text[1..];
    if after_hash.is_empty() || after_hash.chars().next().is_some_and(char::is_whitespace) {
        return None;
    }
    let full_line = format!("{indent}{comment_text}");
    if full_line.len() <= config.max_line_length {
        return None;
    }
    let cmd_line = format!("{indent}{after_hash}");
    let cont_indent = config.make_indent(indent_level + 1);
    let cmd_line = without_padding(&cmd_line, cmd_line.len(), config);
    let split = if cmd_line.len() < config.max_line_length {
        cmd_line
    } else {
        split_long_line(&cmd_line, &cmd_line, config, &cont_indent)?
    };
    let mut split_lines: Vec<String> = split.split('\n').map(str::to_owned).collect();
    let first = split_lines[0]
        .strip_prefix(indent)
        .unwrap_or(&split_lines[0]);
    split_lines[0] = format!("{indent}#{first}");
    Some(split_lines.join("\n"))
}

// Inline body detection

/// Count the commands in a raw body — statements separated by a newline or a
/// top-level `;` (both are Tcl command terminators). Brace / bracket nesting is
/// tracked so separators inside a nested `{…}` or `[…]` do not inflate the
/// count. Used to gate `expand_single_line_bodies` on
/// `min_body_commands_for_expansion`.
fn count_body_commands(body_text: &str) -> usize {
    let mut count = 0;
    let mut depth = 0i32;
    let mut in_statement = false;
    let mut escaped = false;
    for c in body_text.chars() {
        if escaped {
            escaped = false;
            in_statement = true;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '{' | '[' => {
                depth += 1;
                in_statement = true;
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                in_statement = true;
            }
            // segmentation-drift-ok: `count_body_commands` is a private
            // top-level command counter over a body it only needs a count
            // for, with its own brace/bracket depth and escape tracking.
            '\n' | ';' if depth == 0 => {
                if in_statement {
                    count += 1;
                    in_statement = false;
                }
            }
            c if c.is_whitespace() => {}
            _ => in_statement = true,
        }
    }
    if in_statement {
        count += 1;
    }
    count
}

/// When a body may stand on its command's own line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InlineBody {
    Never,
    /// The scripts of a test: a short one that was written over several lines
    /// keeps them.
    AsWritten,
    WhenShort,
}

impl InlineBody {
    fn of(spec: Option<&tcl_registry::CommandSpec>) -> Self {
        match spec {
            Some(spec) if spec.traits.contains(Traits::NEVER_INLINE_BODY) => Self::Never,
            Some(spec) if spec.test_call.is_some() => Self::AsWritten,
            _ => Self::WhenShort,
        }
    }

    /// The rule for one body, whose source is `written`.
    fn for_body(self, written: &str) -> Self {
        if self == Self::AsWritten && written.contains('\n') {
            Self::Never
        } else {
            self
        }
    }
}

/// Whether a body is short enough to keep on one line.
fn body_can_be_inline(
    body_text: &str,
    config: &FormatterConfig,
    current_line_len: usize,
    inline: InlineBody,
) -> bool {
    if config.expand_single_line_bodies
        && count_body_commands(body_text) >= config.min_body_commands_for_expansion
    {
        // Only force expansion once the body carries at least
        // `min_body_commands_for_expansion` commands; a trivial one-command
        // body stays inline.
        return false;
    }
    let stripped = body_text.trim();
    if stripped.is_empty() {
        return true;
    }
    if inline == InlineBody::Never {
        return false;
    }
    if stripped.contains('\n') || stripped.contains('{') || stripped.contains('}') {
        return false;
    }
    let inline_len = current_line_len + "{ ".len() + stripped.len() + " }".len();
    inline_len <= config.goal_line_length
}

/// Whether a comment stands behind a command of `body`: it needs the rest of
/// its line, which the closing brace would share.
fn has_trailing_comment(body: &str, config: &FormatterConfig) -> bool {
    body.contains(";#")
        && closed_tokens(body, config.lexer_config()).is_some_and(|tokens| {
            parse_commands(body, &SourceMap::new(body), &tokens)
                .0
                .iter()
                .any(|command| command.trailing_comment.is_some())
        })
}

// Command reconstruction

/// Push a leading separator space before the next part, unless
/// we're continuing a `}{` brace chain with
/// `space_between_braces == false`.
fn maybe_space(parts: &mut Vec<String>, in_brace_chain: bool, space_between_braces: bool) {
    let suppress = in_brace_chain && !space_between_braces;
    if !suppress && !parts.is_empty() {
        parts.push(" ".to_owned());
    }
}

/// Render a formatted body argument (inline `{ … }` or expanded
/// K&R block) into `parts`.  The caller has already emitted any
/// required leading separator space.
fn append_body_no_space(
    parts: &mut Vec<String>,
    body: &str,
    config: &FormatterConfig,
    indent: &str,
    current_line_len: usize,
    inline: InlineBody,
) {
    let on_one_line = body_can_be_inline(body, config, current_line_len, inline)
        && !has_trailing_comment(body, config);
    let stripped = body.trim();
    if stripped.is_empty() {
        parts.push("{}".to_owned());
    } else if on_one_line {
        parts.push(format!("{{ {stripped} }}"));
    } else {
        parts.push("{\n".to_owned());
        parts.push(body.to_owned());
        parts.push(format!("\n{indent}}}"));
    }
}

/// Reassemble an `ArgKind::LambdaLiteral` argument: its parameter-list
/// element (normalised, not code) and its body element (`arg.formatted_body`
/// — already recursively formatted by the caller from just the *decoded*
/// body span, never the whole lambda literal, so the parameter word is
/// never misread as a command name), plus an optional namespace element,
/// wrapped back in the outer `{}`. Falls back to the original literal
/// verbatim if the source can no longer be split (should not happen once
/// `identify_body_args` and this function agree, but a stale token must not
/// panic).
///
/// The parameter-list and namespace elements are decoded (backslash escapes
/// collapsed for a bare/quoted element — [`split_lambda_literal_decoded`])
/// before use, not pasted through as raw source spelling: a non-literal
/// element's escapes would otherwise survive reformatting and change what it
/// means. The namespace is re-quoted with
/// [`tcl_syntax::list::list_element`] on reassembly rather than always left
/// bare, so an element that needs quoting (e.g. an escaped space) still
/// round-trips safely; `normalise_param_list` already unconditionally
/// brace-wraps the parameter list, so no further quoting is needed there.
fn render_lambda_literal_arg(
    sm: &SourceMap,
    arg: &CommandArg,
    config: &FormatterConfig,
    indent: &str,
    current_line_len: usize,
    inline: InlineBody,
) -> String {
    let source = sm.source();
    let fallback = || format!("{{{}}}", arg.text);
    let Some(&tok) = arg.tokens.first() else {
        return fallback();
    };
    let Some(elems) = split_lambda_literal_decoded(source, tok) else {
        return fallback();
    };
    let Some(formatted_body) = arg.formatted_body.as_deref() else {
        return fallback();
    };
    let mut body_parts: Vec<String> = Vec::new();
    append_body_no_space(
        &mut body_parts,
        formatted_body,
        config,
        indent,
        current_line_len,
        inline,
    );
    let params_rendered = normalise_param_list(&elems.params, config.word_rules());
    let body_rendered = body_parts.concat();
    match elems.namespace.as_deref() {
        Some(ns) => {
            let ns_rendered = tcl_syntax::list::list_element(ns);
            format!("{{{params_rendered} {body_rendered} {ns_rendered}}}")
        }
        None => format!("{{{params_rendered} {body_rendered}}}"),
    }
}

/// Everything `append_word_arg` needs about the argument it is emitting,
/// beyond the mutable output buffer.
struct WordArgContext<'a> {
    sm: &'a SourceMap<'a>,
    args: &'a [CommandArg],
    /// Index of the argument being emitted.
    index: usize,
    /// Argument indices the registry marked `ArgRole::Expr`.
    expr_args: &'a [usize],
    config: &'a FormatterConfig,
    indent_level: usize,
    /// Canonical replacement text for this word, if any.
    keyword_rewrite: Option<&'a str>,
}

/// Append a plain word argument (with optional expression wrapping).
/// Returns `false` when nothing was emitted (an all-continuation artifact),
/// so the caller leaves the brace chain untouched.
fn append_word_arg(ctx: &WordArgContext<'_>, parts: &mut Vec<String>) -> bool {
    let WordArgContext {
        sm,
        args,
        index: i,
        expr_args,
        config,
        indent_level,
        keyword_rewrite,
    } = *ctx;
    let arg = &args[i];
    // A keyword rewrite
    // replaces the whole word. It is only ever computed for a plain, static,
    // unbraced, unquoted keyword word, so there are no delimiters to preserve
    // and no expression/body handling to run.
    if let Some(text) = keyword_rewrite {
        if !parts.is_empty() {
            parts.push(" ".to_owned());
        }
        parts.push(text.to_owned());
        return true;
    }
    let raw = reconstruct_arg(sm, arg, config);
    // Nothing but a continuation between two words.
    if raw.trim().is_empty() {
        return false;
    }
    // `enforceBracedExpr`, bounded form: a single unbraced expression argument
    // (an `if` / `while` / `for` condition, `control::assert`'s first arg) is
    // wrapped in braces (`if $x …` → `if {$x} …`).
    if config.enforce_braced_expr
        && can_brace_expression(sm, arg)
        && expr_args.contains(&i)
        && is_expression_text(&raw, config)
    {
        maybe_space(parts, false, config.space_between_braces);
        parts.push(format!("{{{raw}}}"));
        return true;
    }
    if arg.is_braced && expr_args.contains(&i) {
        let indent_len = config.make_indent(indent_level).len();
        let mut col = current_col(parts, indent_len);
        if !parts.is_empty() {
            col += 1;
        }
        let trailing = estimate_trailing_len(args, i + 1);
        if col + raw.len() + trailing > config.max_line_length
            && let Some(wrapped) = wrap_braced_expr(&arg.text, config, indent_level)
        {
            maybe_space(parts, false, config.space_between_braces);
            parts.push(format!("{{{wrapped}}}"));
            return true;
        }
    }
    if !parts.is_empty() {
        parts.push(" ".to_owned());
    }
    parts.push(raw);
    true
}

/// The keyword rewrites
/// that apply to this command, keyed by argument index.
///
/// Only plain `Word` arguments that are neither braced nor quoted are
/// eligible: a braced or quoted word's bytes are data the author chose to
/// delimit, and a `Body`/`ParamList`/`Keyword`/`LambdaLiteral` argument is
/// not a keyword-table position at all. Everything else — the dialect gate,
/// the strictness flag, ambiguity, dynamic words — is decided by
/// [`super::keywords::rewrites_for_command`].
fn keyword_rewrites_for(
    cmd: &ParsedCommand,
    registry: &CommandRegistry,
    config: &FormatterConfig,
) -> std::collections::HashMap<usize, String> {
    if !config.expand_abbreviations && config.boolean_form == super::config::BooleanForm::Preserve {
        return std::collections::HashMap::new();
    }
    // `cmd.args[0]` is the command *name*; the keyword machinery indexes
    // arguments from the first word after it.
    let words: Vec<String> = cmd.args.iter().skip(1).map(|a| a.text.clone()).collect();
    let dynamic: Vec<bool> = cmd
        .args
        .iter()
        .skip(1)
        .map(|a| {
            a.kind != ArgKind::Word
                || a.is_braced
                || a.is_quoted
                || a.tokens
                    .iter()
                    .any(|t| matches!(t.kind, TokenType::Var | TokenType::Cmd | TokenType::Expand))
        })
        .collect();
    // The document's own release filters the candidate table, so a keyword a
    // later Tcl adds is not counted against a prefix the target resolves
    // uniquely.  The forward-compatibility half — "and it must still mean the
    // same thing in every later release of the target range" — is enforced
    // inside `rewrites_for_command` from `config.target_range()`.  With no
    // dialect declared this falls back to `None`, the conservative direction:
    // every declared keyword stays a candidate, which can only make a prefix
    // *less* unique.
    super::keywords::rewrites_for_command(
        registry,
        config.dialect_query(),
        config,
        &cmd.resolved_name,
        &words,
        &dynamic,
    )
    .into_iter()
    .map(|r| (r.index + 1, r.text))
    .collect()
}

/// Reconstruct a single command as formatted text.
pub(super) fn case_list_body_index(
    cmd: &ParsedCommand,
    config: &FormatterConfig,
    registry: &CommandRegistry,
) -> Option<(usize, CaseListSpec)> {
    let case_list = registry
        .get(&cmd.resolved_name)
        .and_then(|spec| spec.case_list)?;
    let args: Vec<&str> = cmd
        .args
        .iter()
        .skip(1)
        .map(|arg| arg.text.as_str())
        .collect();
    let dialect = registry.profile().map_or_else(
        || config.dialect_query(),
        |profile| Some(crate::document_context_for_profile(profile).authoring_query()),
    );
    if let Some(index) = registry
        .case_invocation(&cmd.resolved_name, &args, dialect)
        .and_then(|(_, invocation)| invocation.clause_list_index)
    {
        return Some((index + 1, *case_list));
    }

    // Formatting may present an incomplete flag-free (switch-shaped) case
    // list even when semantic consumers correctly abstain. A flagged
    // descriptor cannot recover safely: after an unknown, ambiguous, or
    // truncated flag, later words have no proven pattern/body roles and the
    // shared splitter deliberately resynchronises only for diagnostics. Keep
    // that whole value opaque instead of formatting an apparent later body.
    if !case_list.clause_flags.is_empty() || !case_list.clause_value_flags.is_empty() {
        return None;
    }

    // Prove that the original value is a complete Tcl list with precisely the
    // odd pattern/body prefix shape formatter recovery supports. Empty and
    // otherwise malformed values remain byte-semantically opaque.
    let last = args.len().checked_sub(1)?;
    let elements = config.word_rules().split_list(args[last]).ok()?;
    if elements.is_empty() || elements.len().is_multiple_of(2) {
        return None;
    }

    // Probe the registry-owned *outer* grammar with a known-valid list in the
    // final word. This proves that the original word occupies the clause-list
    // slot without blessing its dangling pattern as executable. Inline
    // pattern/body forms remain inline because replacing their final body does
    // not change their arity.
    let mut recovery_args = args;
    recovery_args[last] = "default {}";
    registry
        .case_invocation(&cmd.resolved_name, &recovery_args, dialect)
        .and_then(|(_, invocation)| {
            (invocation.clause_list_index == Some(last)).then_some((last + 1, *case_list))
        })
}

fn reconstruct_command(
    sm: &SourceMap,
    cmd: &ParsedCommand,
    config: &FormatterConfig,
    registry: &CommandRegistry,
    indent: &str,
    indent_level: usize,
) -> Built {
    if case_list_body_index(cmd, config, registry).is_some() {
        return Built {
            text: reconstruct_case_list(sm, cmd, config, indent),
            may_split: false,
        };
    }

    let expr_args = identify_expr_args(cmd, registry);
    let keyword_rewrites = keyword_rewrites_for(cmd, registry, config);
    let spec = registry.get(&cmd.resolved_name);
    let spec_traits = spec.map(|s| s.traits);
    let inline = InlineBody::of(spec);

    let mut parts: Vec<String> = Vec::new();
    let mut in_brace_chain = false;

    // `enforceBracedExpr`, concatenating form: a command whose entire argument
    // tail is one expression (`expr $a + $b`) — brace the joined tail
    // (`expr {$a + $b}`) rather than the single marked argument, which would
    // corrupt it. Bounded-expression commands fall through to
    // the per-argument bracing in `append_word_arg`.
    if config.enforce_braced_expr
        && spec_traits.is_some_and(|t| t.contains(Traits::EXPR_CONCATENATES_ARGS))
        && let Some(braced) = concat_expr_parts(sm, cmd, config)
    {
        return Built::new(indent, &braced);
    }

    for (i, arg) in cmd.args.iter().enumerate() {
        match arg.kind {
            ArgKind::Body if arg.formatted_body.is_some() => {
                let body = arg.formatted_body.as_deref().unwrap();
                let current_line_len = indent.len() + parts.concat().len();
                // The body's leading space depends on the running
                // brace chain; apply it here, then delegate the
                // body rendering.
                maybe_space(&mut parts, in_brace_chain, config.space_between_braces);
                append_body_no_space(
                    &mut parts,
                    body,
                    config,
                    indent,
                    current_line_len,
                    inline.for_body(&arg.text),
                );
                in_brace_chain = true;
            }
            ArgKind::LambdaLiteral if arg.formatted_body.is_some() => {
                let current_line_len = indent.len() + parts.concat().len();
                maybe_space(&mut parts, in_brace_chain, config.space_between_braces);
                parts.push(render_lambda_literal_arg(
                    sm,
                    arg,
                    config,
                    indent,
                    current_line_len,
                    inline,
                ));
                in_brace_chain = true;
            }
            ArgKind::ParamList => {
                maybe_space(&mut parts, false, config.space_between_braces);
                parts.push(normalise_param_list(&arg.text, config.word_rules()));
                in_brace_chain = false;
            }
            ArgKind::Keyword => {
                maybe_space(&mut parts, false, config.space_between_braces);
                parts.push(arg.text.clone());
                in_brace_chain = false;
            }
            _ => {
                if append_word_arg(
                    &WordArgContext {
                        sm,
                        args: &cmd.args,
                        index: i,
                        expr_args: &expr_args,
                        config,
                        indent_level,
                        keyword_rewrite: keyword_rewrites.get(&i).map(String::as_str),
                    },
                    &mut parts,
                ) {
                    in_brace_chain = false;
                }
            }
        }
    }

    Built::new(indent, &parts)
}

/// A command on one line, but for the lines of the bodies and strings in it.
struct Built {
    text: String,
    /// Whether it may be split where it is too long.
    may_split: bool,
}

impl Built {
    fn new(indent: &str, parts: &[String]) -> Self {
        Self {
            text: format!("{indent}{}", parts.concat()),
            may_split: true,
        }
    }
}

/// The lines of `built`, a command that stands at `words` in `source`. It
/// keeps the lines it was written on where they are a table.
fn lay_out_command(
    source: &str,
    words: Option<Span>,
    built: Built,
    config: &FormatterConfig,
    registry: &CommandRegistry,
    (indent, indent_level): (&str, usize),
) -> String {
    let keeps = config.alignment != Alignment::Collapse && config.alignment_continuations;
    let keep = |source: &str, words: std::ops::Range<usize>, line: &str| {
        keep_continuations(source, words, line, indent, config, registry)
    };
    if let Some(words) = words.filter(|_| keeps)
        && let Some(kept) = keep(
            source,
            words.start() as usize..words.end() as usize,
            &built.text,
        )
    {
        return kept;
    }
    if !built.may_split {
        return built.text;
    }
    let Some(split) = split_command_line(&built.text, config, indent_level) else {
        return built.text;
    };
    if !keeps {
        return split;
    }
    // Formatted again, the split lines are what the source says.
    let bare = without_padding(&built.text, built.text.len(), config);
    keep(&split, indent.len()..split.len(), &bare).unwrap_or(split)
}

/// `line` split where its first line is longer than the limit. That line loses
/// its padding first, or the places where it is split depend on it, and it
/// would be split elsewhere the next time.
fn split_command_line(line: &str, config: &FormatterConfig, indent_level: usize) -> Option<String> {
    let first_line = |line: &str| line.find('\n').unwrap_or(line.len());
    if first_line(line) <= config.max_line_length {
        return None;
    }
    let bare = without_padding(line, first_line(line), config);
    let (first, rest) = bare.split_at(first_line(&bare));
    let indent = config.make_indent(indent_level + 1);
    let split = split_long_line(&bare, first, config, &indent);
    Some(split.map_or_else(|| bare.clone(), |split| format!("{split}{rest}")))
}

/// `command` with one blank between the words of its first line, which ends
/// at `end`.
fn without_padding(command: &str, end: usize, config: &FormatterConfig) -> String {
    let start = end - command[..end].trim_start().len();
    let mut out = String::new();
    let mut from = 0;
    for separator in separators(command, config.lexer_config()).unwrap_or_default() {
        let span = separator.span;
        if span.start >= start && span.end < end && &command[span.clone()] != " " {
            out.push_str(&command[from..span.start]);
            out.push(' ');
            from = span.end;
        }
    }
    out.push_str(&command[from..]);
    out
}

/// Whether the expression text of `arg` reads the same between braces: the
/// parser takes nothing off it first. Braces would make a `{*}` text, make
/// a `"…"` or `{…}` word a string operand, and leave a backslash escape to
/// the expression parser, which has none.
fn can_brace_expression(sm: &SourceMap, arg: &CommandArg) -> bool {
    !arg.is_braced
        && !arg.is_quoted
        && arg.tokens.iter().all(|&token| match token.kind {
            TokenType::Expand => false,
            TokenType::Esc => !sm.token_text(token).contains('\\'),
            _ => true,
        })
}

/// Whether `text` is an expression of its own. `$a $op 2` only becomes one
/// when `op` is substituted first, and a lone `$e` or `[…]` may hold a whole
/// expression, which `{$e}` returns or reads as its text.
fn is_expression_text(text: &str, config: &FormatterConfig) -> bool {
    !matches!(
        tcl_compiler::parse_expr_for_profile(text, Some(config.profile)),
        ExprNode::Raw { .. } | ExprNode::Var { .. } | ExprNode::Command { .. }
    )
}

/// Build the `parts` for an `enforceBracedExpr` command whose entire argument
/// tail is one expression (`EXPR_CONCATENATES_ARGS`). Returns `None` when there
/// is nothing to brace — no arguments, or the tail is already a single braced
/// `{ … }` word (which the normal path renders, keeping its long-line wrap).
fn concat_expr_parts(
    sm: &SourceMap,
    cmd: &ParsedCommand,
    config: &FormatterConfig,
) -> Option<Vec<String>> {
    let args = &cmd.args;
    if args.len() < 2 {
        return None; // bare `expr` with no operands
    }
    if args.len() == 2 && args[1].is_braced {
        return None; // already `expr {…}`
    }
    if !args[1..].iter().all(|arg| can_brace_expression(sm, arg)) {
        return None;
    }
    let joined = args[1..]
        .iter()
        .map(|a| reconstruct_arg(sm, a, config))
        .collect::<Vec<_>>()
        .join(" ");
    if !is_expression_text(&joined, config) {
        return None;
    }
    Some(vec![
        args[0].text.clone(),
        " ".to_owned(),
        format!("{{{joined}}}"),
    ])
}

/// Reconstruct a `switch` command, handling the braced body form.
fn reconstruct_case_list(
    sm: &SourceMap,
    cmd: &ParsedCommand,
    config: &FormatterConfig,
    indent: &str,
) -> String {
    // The case-list body is the last braced arg; recompute its
    // formatting through `format_case_list_body` (parsed below by
    // re-deriving from the registry-marked Body arg or the last
    // braced arg).
    let mut parts: Vec<String> = Vec::new();
    for arg in &cmd.args {
        if arg.kind == ArgKind::Body && arg.is_braced {
            let formatted = arg.formatted_body.clone().unwrap_or_default();
            if !parts.is_empty() {
                parts.push(" ".to_owned());
            }
            if formatted.trim().is_empty() {
                parts.push("{}".to_owned());
            } else {
                parts.push("{\n".to_owned());
                parts.push(formatted);
                parts.push(format!("\n{indent}}}"));
            }
        } else {
            let raw = reconstruct_arg(sm, arg, config);
            if !parts.is_empty() {
                parts.push(" ".to_owned());
            }
            parts.push(raw);
        }
    }
    format!("{indent}{}", parts.concat())
}

fn token_content_source_offset(source_offset: u32, token: Token) -> u32 {
    source_offset
        .saturating_add(token.span.start())
        .saturating_add(u32::from(token.content_offset))
}

fn lambda_body_source_offset(source: &str, source_offset: u32, token: Token) -> u32 {
    // For a braced lambda body this is its exact source position. A decoded
    // bare/quoted element can contract escapes, but the element's source start
    // still keeps outer binding facts on the correct side of the containing
    // command.
    tcl_compiler::lambda_literal::split_lambda_literal(source, token)
        .and_then(|elements| elements.body)
        .map_or_else(
            || token_content_source_offset(source_offset, token),
            |body| source_offset.saturating_add(body.start()),
        )
}

// Main entry points

/// The text of a script inside a command.
struct Body {
    text: String,
    /// A block in it has an option of its own for the blanks at line ends,
    /// and `text` is done with them. Otherwise the whole document is trimmed
    /// at once.
    trimmed: bool,
}

impl From<String> for Body {
    fn from(text: String) -> Self {
        Self {
            text,
            trimmed: false,
        }
    }
}

impl Body {
    /// The text with the blanks at line ends trimmed where `config`, which
    /// holds around the script, says so.
    fn trim(self, config: &FormatterConfig) -> String {
        if self.trimmed || !config.trim_trailing_whitespace {
            self.text
        } else {
            trim_line_ends(&self.text, config.lexer_config())
        }
    }
}

/// The lines of a formatted script.
#[derive(Default)]
pub(super) struct Layout {
    /// Each entry is a whole command or comment, or an empty line.
    lines: Vec<String>,
    /// Which entries get the blanks at the ends of their lines trimmed.
    trim: Vec<bool>,
}

impl Layout {
    /// The text of a script that stays as it is.
    fn unchanged(source: &str, config: &FormatterConfig) -> Self {
        Self {
            lines: vec![source.to_owned()],
            trim: vec![config.trim_trailing_whitespace],
        }
    }

    /// Whether the entries added since the last call are trimmed.
    fn mark(&mut self, config: &FormatterConfig) {
        self.trim
            .resize(self.lines.len(), config.trim_trailing_whitespace);
    }

    /// [`Self::mark`] for the entry of `command`.
    fn mark_command(&mut self, command: &ParsedCommand, config: &FormatterConfig) {
        let trimmed = command.args.iter().any(|arg| arg.body_trimmed);
        self.trim.resize(
            self.lines.len(),
            config.trim_trailing_whitespace && !trimmed,
        );
    }

    /// The text, with the blanks at the ends of lines trimmed where the
    /// options say so.
    pub(super) fn finished(&self, config: &FormatterConfig) -> String {
        let mut entries = self.lines.as_slice();
        self.trim
            .chunk_by(|left, right| left == right)
            .map(|run| {
                let (these, rest) = entries.split_at(run.len());
                entries = rest;
                let text = these.join("\n");
                if run[0] {
                    trim_line_ends(&text, config.lexer_config())
                } else {
                    text
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Format a Tcl script body at the given indent level: the core recursive
/// function, [`layout_script`] as one text.
fn format_body(
    source: &str,
    source_offset: u32,
    config: &FormatterConfig,
    registry: &CommandRegistry,
    identities: &tcl_compiler::realm::CommandBindingRealm,
    indent_level: usize,
) -> Body {
    let blocks = Blocks::new(config.clone());
    let layout = layout_script(
        source,
        source_offset,
        blocks,
        registry,
        identities,
        indent_level,
    );
    let trimmed = layout
        .trim
        .iter()
        .any(|trim| *trim != config.trim_trailing_whitespace);
    Body {
        text: if trimmed {
            layout.finished(config)
        } else {
            layout.lines.join("\n")
        },
        trimmed,
    }
}

/// Classify the words of `command` and lay out the scripts among them, at
/// `level`. The command stands in `source`, which starts at `source_offset`.
fn format_bodies(
    command: &mut ParsedCommand,
    (source, source_offset): (&str, u32),
    config: &FormatterConfig,
    registry: &CommandRegistry,
    identities: &tcl_compiler::realm::CommandBindingRealm,
    level: usize,
) {
    identify_body_args(command, registry, identities, source_offset);

    let expr_args = if config.alignment_braced {
        identify_expr_args(command, registry)
    } else {
        Vec::new()
    };

    // A registry-declared case-list body is formatted from arg.text via
    // the pattern/body splitter; other bodies recurse normally.
    let case_list_body = case_list_body_index(command, config, registry);
    if let Some((index, _)) = case_list_body {
        // This is formatter-local presentation recovery. Semantic
        // consumers continue to require a valid `case_invocation`.
        command.args[index].kind = ArgKind::Body;
    }
    for (a, arg) in command.args.iter_mut().enumerate() {
        // Text directly after the closing brace is an error in Tcl. The word
        // stays as written, or it would become a part of the body.
        if arg.kind == ArgKind::Body
            && arg.is_braced
            && (arg.tokens.len() > 1 || closed_tokens(&arg.text, config.lexer_config()).is_none())
        {
            arg.kind = ArgKind::Word;
        } else if arg.kind == ArgKind::Body && arg.is_braced {
            let body_text = arg.text.clone();
            let body_source_offset = arg.tokens.first().map_or(source_offset, |&token| {
                token_content_source_offset(source_offset, token)
            });
            let formatted =
                if let Some((_, case_list)) = case_list_body.filter(|(index, _)| *index == a) {
                    format_case_list_body(
                        &body_text,
                        body_source_offset,
                        &case_list,
                        config,
                        registry,
                        identities,
                        level,
                    )
                } else {
                    format_body(
                        &body_text,
                        body_source_offset,
                        config,
                        registry,
                        identities,
                        level,
                    )
                };
            arg.body_trimmed = formatted.trimmed;
            arg.formatted_body = Some(formatted.text);
        } else if arg.kind == ArgKind::LambdaLiteral
            && arg.is_braced
            && let Some(&tok) = arg.tokens.first()
            && let Some(elems) = split_lambda_literal_decoded(source, tok)
            && let Some(body_text) = elems.body
            && closed_tokens(&body_text, config.lexer_config()).is_some()
        {
            // Format only the real, *decoded* body element —
            // `render_lambda_literal_arg` re-derives the parameter list /
            // namespace elements from the original source at
            // reconstruction time and reassembles them. Decoding first
            // (rather than reformatting the raw source spelling) matters
            // for a non-literal (bare/quoted) body: its backslash escapes
            // must be collapsed before the result is parsed as a script,
            // exactly as Tcl's own list-then-script evaluation would.
            let lambda_body_offset = lambda_body_source_offset(source, source_offset, tok);
            let formatted = format_body(
                &body_text,
                lambda_body_offset,
                config,
                registry,
                identities,
                level,
            );
            arg.body_trimmed = formatted.trimmed;
            arg.formatted_body = Some(formatted.text);
        } else if arg.kind == ArgKind::Word
            && arg.is_braced
            && arg.tokens.len() == 1
            && config.alignment_braced
            && !expr_args.contains(&a)
        {
            arg.formatted_body = align_braced(&arg.text, config);
        }
    }
    // One body that is done with its line ends speaks for the whole command.
    if command.args.iter().any(|arg| arg.body_trimmed) {
        for arg in &mut command.args {
            if let Some(text) = arg.formatted_body.take() {
                let trimmed = std::mem::replace(&mut arg.body_trimmed, true);
                arg.formatted_body = Some(Body { text, trimmed }.trim(config));
            }
        }
    }
}

/// Format a script body at `indent_level`, applying every engine
/// rule (comments, switch bodies, recursion, long-line wrapping, …).
/// [`format_tcl`] calls this at level 0 for a whole document; range
/// formatting calls it for a line slice at the slice's brace depth so
/// both paths share identical layout rules. `blocks` holds the options in
/// force where `source` begins.
pub(super) fn layout_script(
    source: &str,
    source_offset: u32,
    mut blocks: Blocks,
    registry: &CommandRegistry,
    identities: &tcl_compiler::realm::CommandBindingRealm,
    indent_level: usize,
) -> Layout {
    // Native-stack safety net — see `MAX_FORMAT_DEPTH`'s doc comment.
    // Past the cap, leave this (deeply nested) body unformatted rather than
    // recursing further, matching the give-up-gracefully fallback just below
    // for an unparseable body.
    if MAX_FORMAT_DEPTH.exceeded(u32::try_from(indent_level).unwrap_or(u32::MAX)) {
        return Layout::unchanged(source, blocks.current());
    }
    let sm = SourceMap::new(source);
    let Some(tokens) = closed_tokens(source, blocks.current().lexer_config()) else {
        return Layout::unchanged(source, blocks.current());
    };
    let (mut commands, trailing_comments) = parse_commands(source, &sm, &tokens);

    // A block keeps the indentation of the script it stands in.
    let indent = blocks.current().make_indent(indent_level);
    let inner_level = indent_level + 1;
    let mut layout = Layout::default();
    let mut sheet = Sheet::new(source, &indent, registry);

    for i in 0..commands.len() {
        let blank_count = compute_blank_lines(&commands, i, blocks.current());
        if blank_count > 0 {
            sheet.flush(&mut layout.lines, blocks.current());
        }
        for _ in 0..blank_count {
            layout.lines.push(String::new());
        }

        for comment in &commands[i].preceding_comments {
            lay_out_comment(comment, &mut blocks, &mut layout, &mut sheet, indent_level);
        }
        let config = blocks.current();

        format_bodies(
            &mut commands[i],
            (source, source_offset),
            config,
            registry,
            identities,
            inner_level,
        );

        let built = reconstruct_command(&sm, &commands[i], config, registry, &indent, indent_level);
        let words = commands[i].span();
        let line = lay_out_command(
            source,
            words,
            built,
            config,
            registry,
            (&indent, indent_level),
        );

        let end = line.len();
        let joined = append_command(&mut layout.lines, line, &commands[..=i], config);
        layout.mark_command(&commands[i], config);
        if joined {
            sheet.joined(&mut layout.lines, config);
        } else if let Some(words) = words {
            let comment = commands[i].trailing_comment.as_ref();
            sheet.command(
                &mut layout.lines,
                end,
                (
                    words.start() as usize..words.end() as usize,
                    comment.map(|comment| comment.span.start() as usize),
                ),
                config,
            );
        }
    }

    for comment in &trailing_comments {
        lay_out_comment(comment, &mut blocks, &mut layout, &mut sheet, indent_level);
    }
    sheet.flush(&mut layout.lines, blocks.current());

    layout
}

/// Add `comment`, and put in force what it says to the formatter.
fn lay_out_comment(
    comment: &CommentLine,
    blocks: &mut Blocks,
    layout: &mut Layout,
    sheet: &mut Sheet<'_>,
    indent_level: usize,
) {
    let config = blocks.current();
    emit_comment_lines(
        comment,
        config,
        sheet.indent(),
        indent_level,
        &mut layout.lines,
    );
    layout.mark(config);
    if is_directive(&comment.text) {
        sheet.flush(&mut layout.lines, config);
    } else {
        let bytes = comment.span.start() as usize..comment.span.end() as usize;
        sheet.comment(&mut layout.lines, bytes, config);
    }
    if comment.orig_indent.is_some() {
        blocks.pass(&comment.text, indent_level);
    }
}

/// Add `line`, the text of the last of `commands`, and the comment behind it.
///
/// `a; b` stays on one line when the user disabled
/// `replace_semicolons_with_newlines`, but only in the simple case: the
/// previous command ended with a bare `;`, neither this command nor the
/// previous rendered line spans multiple lines, and no comment or blank stands
/// between them. Any other shape falls back to the default
/// one-command-per-line layout. Returns whether it joined the line before.
fn append_command(
    lines: &mut Vec<String>,
    line: String,
    commands: &[ParsedCommand],
    config: &FormatterConfig,
) -> bool {
    let [before @ .., command] = commands else {
        return false;
    };
    let joinable = !config.replace_semicolons_with_newlines
        && before.last().is_some_and(|previous| {
            previous.terminated_by_semicolon && previous.trailing_comment.is_none()
        })
        && command.preceding_comments.is_empty()
        && !line.contains('\n');
    let previous =
        lines.pop_if(|previous| joinable && !previous.is_empty() && !previous.contains('\n'));
    let joined = previous.is_some();
    let mut text = match previous {
        Some(previous) => format!("{previous}; {}", line.trim_start()),
        None => line,
    };
    if let Some(comment) = &command.trailing_comment {
        text.push_str(" ;");
        text.push_str(&format_comment(&comment.text, config));
    }
    lines.push(text);
    joined
}

/// Emit a comment into `out`, either re-indented to the code column
/// (`align_comments_to_code`, the default) or at its original source column.
/// The commented-code long-line split only applies when
/// aligning — preserving the author's column means leaving the line as-is.
fn emit_comment_lines(
    comment: &CommentLine,
    config: &FormatterConfig,
    indent: &str,
    indent_level: usize,
    out: &mut Vec<String>,
) {
    let formatted = format_comment(&comment.text, config);
    if config.align_comments_to_code {
        match split_commented_code(&formatted, config, indent, indent_level) {
            Some(split) => out.push(split),
            None => out.push(format!("{indent}{formatted}")),
        }
    } else {
        let prefix = comment.orig_indent.as_deref().unwrap_or(indent);
        out.push(format!("{prefix}{formatted}"));
    }
}

/// Format a Tcl source string.  Pure function: source in,
/// formatted source out.
#[must_use]
pub fn format_tcl(source: &str, config: &FormatterConfig, registry: &CommandRegistry) -> String {
    let config = &*file_config(source, config);
    // Resolve this from the original document, before canonicalising its input
    // for Tcl parsing; output still honours the document's established EOL.
    let line_ending = config.resolved_line_ending(source).to_owned();
    // Formatting operates on document text, so match Tcl's source-channel
    // newline translation before handing it to lexer-owned parsing. This is
    // deliberately outside the shared raw escape decoder: run-time strings
    // with raw CR/CRLF retain their Tcl value semantics.
    let source = super::normalise_document_line_endings(source);
    // The document's command-identity facts, computed once for the whole
    // file.  Empty — and lookup-free — unless the document binds something.
    let identities = tcl_compiler::realm::document_realm_bindings_with_config(
        &source,
        config.lexer_config(),
        registry,
    );
    let blocks = Blocks::new(config.clone());
    let mut result = layout_script(&source, 0, blocks, registry, &identities, 0).finished(config);

    if config.ensure_final_newline && !result.ends_with('\n') {
        result.push('\n');
    }
    if line_ending != "\n" {
        result = result.replace('\n', &line_ending);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The seam's analyser ingress — the profile every test names a
    /// dialect through (the exact twin of the retired name resolver).
    fn profile_of(name: &str) -> &'static tcl_dialect::DialectProfile {
        tcl_registry::model::ingress::resolve_environment(name).analyser_profile()
    }

    fn fmt(src: &str) -> String {
        let registry = CommandRegistry::build_default();
        format_tcl(src, &FormatterConfig::default(), &registry)
    }

    fn fmt_with(src: &str, config: &FormatterConfig) -> String {
        let registry = CommandRegistry::build_default();
        format_tcl(src, config, &registry)
    }

    fn fmt_dialect(src: &str, dialect: &'static tcl_dialect::DialectProfile) -> String {
        let registry = crate::registry_for_dialect_profile(dialect);
        format_tcl(src, &FormatterConfig::for_profile(dialect), registry)
    }

    #[test]
    fn a_line_too_long_loses_its_padding_before_it_is_split() {
        let registry = tcl_registry::CommandRegistry::build_default();
        let config = FormatterConfig {
            max_line_length: 40,
            ..FormatterConfig::default()
        };
        for (source, expected) in [
            (
                "set d [dict create port     23000 ttl      600 beat     1]\n",
                "set d \\\n    [dict create port 23000 ttl 600 \\\n    beat 1]\n",
            ),
            (
                "set d [dict create port         23000 a 1]\n",
                "set d [dict create port 23000 a 1]\n",
            ),
            (
                "#set d [dict create port     23000 ttl      600 beat     1]\n",
                "#set d \\\n    [dict create port 23000 ttl 600 \\\n    beat 1]\n",
            ),
            (
                "set d [dict create port     23000]\n",
                "set d [dict create port     23000]\n",
            ),
        ] {
            let once = format_tcl(source, &config, &registry);
            assert_eq!(once, expected);
            assert_eq!(format_tcl(&once, &config, &registry), once);
        }
    }

    /// `format_body` recurses once per
    /// nested control-flow body. Empirically, unguarded nested `if` bodies
    /// overflowed the native stack (SIGABRT) between depth 800 and 1200 on
    /// a 2 MiB thread (`cargo test`'s per-test default). 2000 is
    /// comfortably past both that crash range and `MAX_FORMAT_DEPTH` (128);
    /// the assertion is that formatting returns at all, not what it
    /// returns — past the cap, `format_body` leaves the excess nesting
    /// unformatted rather than crashing.
    #[test]
    fn deeply_nested_if_survives_formatting() {
        const DEPTH: usize = 2000;
        let mut src = String::new();
        for _ in 0..DEPTH {
            src.push_str("if {1} {\n");
        }
        src.push_str("set done 1\n");
        for _ in 0..DEPTH {
            src.push_str("}\n");
        }
        let _ = fmt(&src);
    }

    /// A moderately nested body (well under `MAX_FORMAT_DEPTH`) still
    /// formats normally — the safety net must not fire on realistic
    /// nesting depths.
    #[test]
    fn moderately_nested_if_still_formats() {
        let src = "if {1} {\nif {2} {\nset x 1\n}\n}\n";
        let out = fmt(src);
        assert!(out.contains("set x 1"), "{out:?}");
    }

    #[test]
    fn count_body_commands_counts_top_level_statements() {
        assert_eq!(count_body_commands(""), 0);
        assert_eq!(count_body_commands("  \n "), 0);
        assert_eq!(count_body_commands("puts hi"), 1);
        assert_eq!(count_body_commands("puts a\nputs b"), 2);
        assert_eq!(count_body_commands("puts a; puts b"), 2);
        // A `;` inside a nested brace/bracket is not a separator.
        assert_eq!(count_body_commands("set x {a; b}"), 1);
        assert_eq!(count_body_commands("set x [expr {1; 2}]"), 1);
    }

    #[test]
    fn min_body_commands_keeps_single_command_body_inline() {
        // With expansion on but the threshold at 2, a
        // one-command body stays inline while a two-command body expands.
        // `catch` has an inline-able body (not NEVER_INLINE_BODY), so it
        // exercises the `expand_single_line_bodies` path.
        let config = FormatterConfig {
            expand_single_line_bodies: true,
            min_body_commands_for_expansion: 2,
            ..FormatterConfig::default()
        };
        let one = fmt_with("catch { puts hi }\n", &config);
        assert!(
            one.contains("{ puts hi }") && !one.contains("puts hi\n"),
            "single-command body should stay inline: {one:?}"
        );
        let two = fmt_with("catch { puts a; puts b }\n", &config);
        assert!(
            two.contains("puts a\n") && two.contains("puts b\n"),
            "two-command body should expand: {two:?}"
        );
    }

    #[test]
    fn enforce_braced_expr_braces_expr_and_conditions() {
        // `enforceBracedExpr` braces bare expressions.
        let config = FormatterConfig {
            enforce_braced_expr: true,
            ..FormatterConfig::default()
        };
        // `expr` concatenates its whole argument tail into one expression, so
        // the entire tail is braced (not just arg 0, which would corrupt it).
        assert_eq!(
            fmt_with("expr $a + $b\n", &config),
            "expr {$a + $b}\n",
            "expr tail must be braced as one group"
        );
        // A single-argument condition (bounded expr) is braced in place.
        assert_eq!(
            fmt_with("if $x>1 {\n    incr y\n}\n", &config),
            "if {$x>1} {\n    incr y\n}\n"
        );
        // Already-braced expressions are left unchanged (idempotent).
        assert_eq!(fmt_with("expr {$a + $b}\n", &config), "expr {$a + $b}\n");
        assert_eq!(
            fmt_with("if {$x} {\n    puts hi\n}\n", &config),
            "if {$x} {\n    puts hi\n}\n"
        );
    }

    /// Oracle, tclsh 8.4 to 9.1: with `+` in `op` and `1 + 1` in `s`, the
    /// first is 3 and a syntax error in braces, the second 2 and `1 + 1`.
    /// `if $c` with `1 > 0` in `c` runs, and `if {$c}` wants a boolean.
    #[test]
    fn enforce_braced_expr_leaves_a_word_that_may_hold_an_expression() {
        let config = FormatterConfig {
            enforce_braced_expr: true,
            ..FormatterConfig::default()
        };
        for src in [
            "expr $a $op 2\n",
            "expr $s\n",
            "expr [make]\n",
            "if $c {\n    puts hi\n}\n",
            "while [more] {\n    incr y\n}\n",
        ] {
            assert_eq!(fmt_with(src, &config), src);
        }
        for (src, want) in [
            ("expr $a * 2\n", "expr {$a * 2}\n"),
            ("expr !$a\n", "expr {!$a}\n"),
            ("if [f]==1 {\n    g\n}\n", "if {[f]==1} {\n    g\n}\n"),
        ] {
            assert_eq!(fmt_with(src, &config), want);
        }
    }

    #[test]
    fn align_comments_to_code_toggles_reindentation() {
        // Default (true): a mis-indented standalone comment is re-indented to
        // the code column.
        let src = "proc f {} {\n        # over-indented\n    set x 1\n}\n";
        let aligned = fmt(src);
        assert!(
            aligned.contains("\n    # over-indented\n"),
            "default should re-indent comment to code column: {aligned:?}"
        );
        // Disabled: the comment keeps its original column.
        let config = FormatterConfig {
            align_comments_to_code: false,
            ..FormatterConfig::default()
        };
        let preserved = fmt_with(src, &config);
        assert!(
            preserved.contains("\n        # over-indented\n"),
            "disabled should preserve the original comment column: {preserved:?}"
        );
    }

    #[test]
    fn enforce_braced_expr_off_by_default() {
        // FP-guard: with the default config (off) bare exprs are untouched.
        assert_eq!(fmt("expr $a + $b\n"), "expr $a + $b\n");
    }

    #[test]
    fn enforce_braced_expr_preserves_expansion_tail() {
        // `expr {*}$pieces` expands the list before evaluating;
        // bracing it (`expr {{*}$pieces}`) would demote `{*}` to literal text
        // and break the expression. The rewrite must leave it alone.
        let config = FormatterConfig {
            enforce_braced_expr: true,
            ..FormatterConfig::default()
        };
        assert_eq!(
            fmt_with("expr {*}$pieces\n", &config),
            "expr {*}$pieces\n",
            "an expansion tail must not be braced"
        );
    }

    #[test]
    fn replace_semicolons_disabled_keeps_commands_inline() {
        // Default splits `a; b` onto two lines; disabling the
        // setting keeps them on one line joined by `; `.
        let split = fmt("puts a; puts b\n");
        assert!(
            split.contains("puts a\nputs b"),
            "default should split on `;`: {split:?}"
        );
        let config = FormatterConfig {
            replace_semicolons_with_newlines: false,
            ..FormatterConfig::default()
        };
        let joined = fmt_with("puts a; puts b\n", &config);
        assert!(
            joined.contains("puts a; puts b"),
            "disabled should keep `;`-joined commands inline: {joined:?}"
        );
    }

    #[test]
    fn bare_dollar_in_quoted_string_is_not_brace_wrapped() {
        // A lone `$` inside a double-quoted string is literal
        // data; formatting must not turn `"cost: $"` into `"cost: {$}"`.
        let out = fmt("puts \"cost: $\"\n");
        assert!(out.contains("\"cost: $\""), "{out:?}");
        assert!(!out.contains("{$}"), "bare $ was brace-wrapped: {out:?}");
    }

    #[test]
    fn backslash_newline_keeps_preceding_spaces_in_quoted_string() {
        // Tcl replaces `\<nl><following-ws>` with a single
        // space but keeps whitespace *before* the backslash. `"a \<nl> b"` is
        // the value `a  b` (two spaces) — the pre-backslash space must survive.
        let out = fmt("puts \"a \\\n b\"\n");
        assert!(
            out.contains("\"a  b\""),
            "expected two spaces preserved: {out:?}"
        );
    }

    #[test]
    fn backslash_newline_collapse_handles_crlf() {
        // A `\<CR><LF>` continuation collapses exactly like `\<LF>` (the old
        // LF-only normalisation left the `\` and CRLF in place). In a quoted
        // string the pre-backslash space is data and survives (`a  b`)…
        let out = fmt("puts \"a \\\r\n b\"\n");
        assert!(
            out.contains("\"a  b\""),
            "expected CRLF continuation collapsed with data space kept: {out:?}"
        );
        // …while in a command substitution the whole run is one separator.
        let out = fmt("set y [string cat a \\\r\n  b]\n");
        assert!(
            out.contains("[string cat a b]"),
            "expected CRLF continuation collapsed to one separator: {out:?}"
        );
    }

    #[test]
    fn trim_preserves_multiline_braced_string_interior() {
        // Trailing spaces *inside* a multi-line braced word are
        // string data and must survive the trailing-whitespace pass.
        let input = "set x {line1   \nline2}\n";
        let out = fmt(input);
        assert!(
            out.contains("line1   \n"),
            "trailing spaces inside the braced string were stripped:\n{out:?}"
        );
    }

    #[test]
    fn trailing_trim_preserves_spaces_inside_multiline_braces() {
        // The spaces before the newline live inside the braced word, so they
        // are part of the Tcl string value — trimming them would change the
        // runtime string, not just presentation (default trim is enabled).
        let out = fmt("set x {foo   \n   bar}\n");
        assert!(
            out.contains("foo   \n"),
            "significant whitespace inside braces preserved: {out:?}",
        );
    }

    #[test]
    fn trim_preserves_multiline_quoted_string_interior() {
        let input = "set x \"line1   \nline2\"\n";
        let out = fmt(input);
        assert!(
            out.contains("line1   \n"),
            "trailing spaces inside the quoted string were stripped:\n{out:?}"
        );
    }

    #[test]
    fn trim_still_strips_structural_trailing_whitespace() {
        // Ordinary code lines (outside any literal) are still trimmed.
        let out = trim_line_ends(
            "set a 1   \nset b 2   ",
            FormatterConfig::default().lexer_config(),
        );
        assert_eq!(out, "set a 1\nset b 2");
    }

    #[test]
    fn trailing_trim_still_trims_ordinary_code_lines() {
        // A trailing run of spaces on a real code line (not inside a literal)
        // is still trimmed.
        let out = fmt("set a 1   \nset b 2\n");
        assert_eq!(out, "set a 1\nset b 2\n");
    }

    #[test]
    fn irule_brace_chain_gets_a_space() {
        // TMM accepts `}{` (e.g. `if {expr}{body}`); with the f5-irules lexer
        // preset the formatter parses it as two words and re-emits `} {`.
        let registry = CommandRegistry::build_default();
        let config = FormatterConfig::for_profile(tcl_dialect::DialectProfile::irules());
        let out = format_tcl("if { 1 }{\n    pool p\n}\n", &config, &registry);
        assert!(!out.contains("}{"), "left `}}{{` unfixed:\n{out}");
        assert!(out.contains("} {"), "no `}} {{`:\n{out}");

        // Plain-Tcl default preset does not synthesise the separator, so it
        // leaves the (invalid-in-stock-Tcl) input alone rather than inventing a
        // parse — no accidental change to non-iRule formatting.
        let plain = format_tcl(
            "if { 1 }{\n    pool p\n}\n",
            &FormatterConfig::default(),
            &registry,
        );
        assert!(
            plain.contains("}{"),
            "default preset should not rewrite `}}{{`"
        );
    }

    #[test]
    fn the_irules_profile_alone_decides_the_ghost_separator() {
        // The dialect reaches the formatter as one resolved
        // profile, so a caller that names iRules — under either spelling —
        // gets the iRules lexer, and one that names a Tcl release does not.
        // `}{` is the discriminator: TMM parses it as two words, stock Tcl
        // does not.
        let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
        let source = "when HTTP_REQUEST {\n    if { 1 }{\n        pool p\n    }\n}\n";
        for spelling in ["f5-irules", "irules", "tcl-irule"] {
            let out = format_tcl(
                source,
                &FormatterConfig::for_profile(profile_of(spelling)),
                registry,
            );
            assert!(out.contains("} {"), "{spelling} emitted no `}} {{`:\n{out}");
            assert!(
                !out.contains("}{"),
                "{spelling} left `}}{{` unfixed:\n{out}"
            );
        }
        // The mismatched modern-Tcl profile — what a caller that forgets the
        // dialect gets — leaves the same bytes alone.
        let tcl9 = format_tcl(
            source,
            &FormatterConfig::for_profile(profile_of("tcl9.0")),
            registry,
        );
        assert!(
            tcl9.contains("}{"),
            "the Tcl 9 profile must not synthesise the separator:\n{tcl9}"
        );
    }

    /// Each `(input, expected)` pair is the expected formatted output
    /// for the same input.
    fn check(input: &str, expected: &str) {
        let got = fmt(input);
        assert_eq!(
            got, expected,
            "\ninput:    {input:?}\ngot:      {got:?}\nexpected: {expected:?}"
        );
    }

    #[test]
    fn simple_command() {
        check("puts hi\n", "puts hi\n");
    }

    #[test]
    fn proc_body_indents() {
        check("proc f {} {\nset x 1\n}\n", "proc f {} {\n    set x 1\n}\n");
    }

    #[test]
    fn if_else() {
        check(
            "if {$x} {\nputs a\n} else {\nputs b\n}\n",
            "if {$x} {\n    puts a\n} else {\n    puts b\n}\n",
        );
    }

    #[test]
    fn nested_indentation() {
        check(
            "proc f {} {\nif {1} {\nset x 1\n}\n}\n",
            "proc f {} {\n    if {1} {\n        set x 1\n    }\n}\n",
        );
    }

    #[test]
    fn comments_preserved() {
        check("#hello\n# spaced\nputs hi\n", "#hello\n# spaced\nputs hi\n");
    }

    #[test]
    fn collapses_blank_lines_to_max() {
        check("set x 1\n\n\n\nset y 2\n", "set x 1\n\n\nset y 2\n");
    }

    #[test]
    fn switch_body() {
        check(
            "switch $x {\na {\nputs 1\n}\nb {\nputs 2\n}\n}\n",
            "switch $x {\n    a {\n        puts 1\n    }\n    b {\n        puts 2\n    }\n}\n",
        );
    }

    #[test]
    fn switch_body_preserves_comments() {
        // A comment line inside a case-list body must survive
        // formatting rather than being silently deleted.
        let out = fmt("switch $x {\n# note\na { puts 1 }\n}\n");
        assert!(
            out.contains("# note"),
            "switch-body comment was deleted:\n{out}"
        );
        assert!(out.contains("puts 1"), "arm body lost:\n{out}");
    }

    #[test]
    fn switch_case_list_formatter_follows_release_matrix() {
        let valid = "switch subject {\ndefault {\nputs hit\n}\n}\n";
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0"] {
            let out = fmt_dialect(valid, profile_of(dialect));
            assert!(
                out.contains("    default {\n        puts hit\n    }"),
                "{dialect} must format a normal case-list body:\n{out}"
            );
        }
        for subject in ["-regexp", "--"] {
            let ambiguous = format!("switch {subject} {{\ndefault {{\nputs hit\n}}\n}}\n");
            let old = fmt_dialect(&ambiguous, profile_of("tcl8.4"));
            assert!(
                !old.contains("        puts hit"),
                "Tcl 8.4 must not descend the invalid option-like two-word form {subject:?}:\n{old}"
            );
            for dialect in ["tcl8.5", "tcl8.6", "tcl9.0"] {
                let out = fmt_dialect(&ambiguous, profile_of(dialect));
                assert!(
                    out.contains("    default {\n        puts hit\n    }"),
                    "{dialect} must format the optionless two-word case list with subject {subject:?}:\n{out}"
                );
            }
        }
    }

    #[test]
    fn incomplete_case_list_recovery_is_presentation_only_and_idempotent() {
        fn assert_fixed_point(
            source: &str,
            dialect: &'static tcl_dialect::DialectProfile,
            nested: &str,
        ) -> String {
            let once = fmt_dialect(source, dialect);
            assert!(
                once.contains(nested),
                "{} did not present the incomplete case list:\n{once}",
                dialect.name
            );
            assert_eq!(
                fmt_dialect(&once, dialect),
                once,
                "{} formatter recovery is not idempotent",
                dialect.name
            );
            once
        }

        let ordinary = "switch subject {\na {\nputs hit\n}\norphan\n}\n";
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0"] {
            assert_fixed_point(
                ordinary,
                profile_of(dialect),
                "a {\n        puts hit\n    }",
            );
        }

        // An empty list is not a semantic case invocation, but remains a
        // formatter-local recoverable body position. Rendering it must stay
        // safe and must not change Tcl's erroneous source into a made-up
        // clause.
        let empty = "switch subject {}\n";
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0"] {
            assert_eq!(fmt_dialect(empty, profile_of(dialect)), empty, "{dialect}");
        }

        let option_like = "switch -regexp {\na {\nputs hit\n}\norphan\n}\n";
        let old = fmt_dialect(option_like, profile_of("tcl8.4"));
        assert!(
            !old.contains("        puts hit"),
            "Tcl 8.4 must not recover the invalid two-word option form:\n{old}"
        );
        for dialect in ["tcl8.5", "tcl8.6", "tcl9.0"] {
            assert_fixed_point(
                option_like,
                profile_of(dialect),
                "a {\n        puts hit\n    }",
            );
        }

        let aliased =
            fmt("interp alias {} pick {} switch\npick subject {\na {\nputs hit\n}\norphan\n}\n");
        assert!(
            aliased.contains("a {\n        puts hit\n    }"),
            "resolved alias did not inherit formatter recovery:\n{aliased}"
        );
        assert_eq!(fmt(&aliased), aliased);
    }

    #[test]
    fn expect_case_list_formatter_preserves_descriptor_fields_and_formats_only_actions() {
        let source = "expect {\n-regexp {a; b} {puts canonical}\n-re {c; d} {puts abbreviated}\n-glob \"hello world\" {puts quoted}\n-exact \"escaped\\ pattern\" {puts escaped}\n-timeout 5 timeout {puts timed}\n-i $spawn_id eof {puts eof}\n-- {-literal} {puts literal}\nfull_buffer\n}\n";
        let once = fmt_dialect(source, profile_of("expect"));
        assert_eq!(fmt_dialect(&once, profile_of("expect")), once, "{once}");

        for literal in [
            "-regexp {a; b} {",
            "-re {c; d} {",
            "-glob \"hello world\" {",
            "-exact \"escaped\\ pattern\" {",
            "-timeout 5 timeout {",
            "-i $spawn_id eof {",
            "-- {-literal} {",
        ] {
            assert!(
                once.contains(literal),
                "descriptor field changed: {literal:?}\n{once}"
            );
        }
        for action in [
            "puts canonical",
            "puts abbreviated",
            "puts quoted",
            "puts escaped",
            "puts timed",
            "puts eof",
            "puts literal",
        ] {
            assert!(
                once.contains(&format!("        {action}")),
                "action was not formatted: {action:?}\n{once}"
            );
        }
        assert!(
            once.contains("    full_buffer\n"),
            "omitted final action was invented or lost:\n{once}"
        );
        assert!(
            !once.contains("        a\n"),
            "regex data was formatted as a script:\n{once}"
        );
        assert!(
            !once.contains("        c\n"),
            "abbreviated regex data was formatted as a script:\n{once}"
        );

        for source in [
            "expect {\n-bogus {a; b} {puts opaque}\n}\n",
            "expect {\n-timeout\n}\n",
        ] {
            let formatted = fmt_dialect(source, profile_of("expect"));
            assert_eq!(
                fmt_dialect(&formatted, profile_of("expect")),
                formatted,
                "{formatted}"
            );
            assert!(
                !formatted.contains("        a\n"),
                "malformed data was treated as an action:\n{formatted}"
            );
        }

        // Once a descriptor flag cannot be resolved, no later apparent
        // pattern/action pairing is proven. The formatter must keep the
        // entire case-list value opaque rather than resynchronising at `q`
        // or `x` and interpreting data as Tcl scripts.
        for malformed in [
            "expect {\n-bogus p q {puts falsely_formatted}\nx {puts also_formatted}\n}\n",
            "expect {\n-n p {puts ambiguous}\nx {puts also_ambiguous}\n}\n",
            "expect {\n-timeout\n}\n",
        ] {
            let formatted = fmt_dialect(malformed, profile_of("expect"));
            assert_eq!(formatted, malformed, "malformed list was rewritten");
            assert_eq!(fmt_dialect(&formatted, profile_of("expect")), formatted);
        }
        let dynamic = fmt_dialect(
            "expect {\n-re $pattern {puts dynamic}\n}\n",
            profile_of("expect"),
        );
        assert!(
            dynamic.contains("-re $pattern {"),
            "dynamic pattern changed:\n{dynamic}"
        );
        assert!(
            dynamic.contains("        puts dynamic"),
            "proven action was not formatted:\n{dynamic}"
        );
    }

    #[test]
    fn control_flow_always_expands() {
        check("if {$x} { return }\n", "if {$x} {\n    return\n}\n");
    }

    #[test]
    fn while_body() {
        check("while {$x} {\nincr x\n}\n", "while {$x} {\n    incr x\n}\n");
    }

    #[test]
    fn foreach_body() {
        check(
            "foreach i {1 2 3} {\nputs $i\n}\n",
            "foreach i {1 2 3} {\n    puts $i\n}\n",
        );
    }

    // The formatting engine holds no `if` / `try` / `for` name checks; every
    // layout decision comes from the registry.

    /// TP / FN — C Tcl resolves the absolute global spelling to the same
    /// command (`namespace which -command ::if` → `::if`), so `::if`,
    /// `::for`, and `::try` must format exactly like their bare forms. The
    /// old `name == "if"` comparisons simply did not fire for them.
    #[test]
    fn qualified_control_flow_formats_like_the_bare_form() {
        for (bare, qualified) in [
            ("if {$x} then {\nputs yes\n} else {\nputs no\n}\n", "::if"),
            ("for {set i 0} {$i < 3} {incr i} {\nputs $i\n}\n", "::for"),
            (
                "try {\nrisky\n} on error {msg opts} {\nputs $msg\n}\n",
                "::try",
            ),
            ("while {$x} {\nincr x\n}\n", "::while"),
        ] {
            let head = bare.split_whitespace().next().expect("a head word");
            let qualified_src = bare.replacen(head, qualified, 1);
            let want = fmt(bare).replacen(head, qualified, 1);
            assert_eq!(
                fmt(&qualified_src),
                want,
                "{qualified} formatted differently from {head}"
            );
        }
    }

    /// TP — `for`'s `start` and `next` scripts stay inline while only `body`
    /// expands. That preference is now registry data
    /// (`arg_presentation: InlineScript`), not a formatter branch.
    #[test]
    fn for_keeps_start_and_next_inline() {
        check(
            "for {set i 0} {$i < 3} {incr i} {\nputs $i\n}\n",
            "for {set i 0} {$i < 3} {incr i} {\n    puts $i\n}\n",
        );
    }

    /// TP — every `if` clause shape: implicit and explicit `then`, repeated
    /// `elseif`, and the bare implicit-else body.
    #[test]
    fn every_if_clause_shape_formats() {
        check(
            "if {$a} {\nx\n} elseif {$b} then {\ny\n} elseif {$c} {\nz\n} else {\nw\n}\n",
            "if {$a} {\n    x\n} elseif {$b} then {\n    y\n} elseif {$c} {\n    z\n} else {\n    w\n}\n",
        );
        // Implicit else — the trailing bare body is still a body.
        check(
            "if {$a} {\nx\n} {\ny\n}\n",
            "if {$a} {\n    x\n} {\n    y\n}\n",
        );
    }

    /// TP — every `try` handler shape.
    #[test]
    fn every_try_handler_shape_formats() {
        let out =
            fmt("try {\na\n} on error {m o} {\nb\n} trap {POSIX} {m o} {\nc\n} finally {\nd\n}\n");
        assert!(out.contains("} on error {m o} {"), "{out}");
        assert!(out.contains("} trap {POSIX} {m o} {"), "{out}");
        assert!(out.contains("} finally {"), "{out}");
    }

    /// FP guard — a *data* word that merely spells a keyword is not one. The
    /// old scan matched by word value across every argument, so `puts else`
    /// and `lappend l on trap` had their words retyped as keywords. The
    /// registry answers by grammar position instead, so nothing fires for a
    /// command whose spec declares no keyword there.
    #[test]
    fn keyword_lookalike_data_words_are_not_keywords() {
        check("puts else\n", "puts else\n");
        check("lappend l on trap finally\n", "lappend l on trap finally\n");
        // A user proc named `if` in a *namespace* is a different command
        // entirely — `ns::if` does not resolve to the built-in (only the
        // absolute global `::if` does), so its braced argument is left as a
        // plain word rather than reformatted as a control-flow body.
        check("ns::if {$a} {\nx\n}\n", "ns::if {$a} {\nx\n}\n");
    }

    /// FP guard — `if {1} {a} else then`: the trailing `then` sits in the
    /// else-branch **body** slot, so the grammar walk gives it the body role,
    /// not `Keyword` (verified against tclsh 8.6 / 9.0.4, which run `a` and
    /// treat `then` as the else-branch script). The old value-matching scan
    /// retyped it as a keyword wherever it appeared.
    #[test]
    fn then_in_the_else_body_slot_is_not_a_keyword() {
        let registry = CommandRegistry::build_default();
        let keywords =
            registry.arg_indices_for_role("if", &["1", "a", "else", "then"], ArgRole::Keyword);
        assert_eq!(
            keywords,
            vec![2],
            "only the real `else` at index 2 is a keyword"
        );
        // And formatting stays a fixed point over the shape.
        let once = fmt("if {1} {a} else then\n");
        assert_eq!(fmt(&once), once, "{once}");
    }

    /// TN — a dynamic command head (`{*}$cmd`) has no resolvable identity, so
    /// the engine leaves it alone entirely.
    #[test]
    fn dynamic_head_is_left_alone() {
        check(
            "{*}$cmd {$x} {\nputs hi\n}\n",
            "{*}$cmd {$x} {\nputs hi\n}\n",
        );
    }

    /// TN — an incomplete/malformed clause must stay semantics-preserving and
    /// idempotent rather than being reshaped into a guess.
    #[test]
    fn malformed_clauses_stay_stable_and_idempotent() {
        for src in [
            "if {$a}\n",
            "if {$a} {\nx\n} elseif\n",
            "try\n",
            "for {set i 0} {$i < 3}\n",
        ] {
            let once = fmt(src);
            let twice = fmt(&once);
            assert_eq!(once, twice, "not idempotent for {src:?}:\n{once}\n{twice}");
        }
    }

    #[test]
    fn param_list_normalised() {
        check(
            "proc f {a    b   c} {\nreturn\n}\n",
            "proc f {a b c} {\n    return\n}\n",
        );
    }

    /// C Tcl 9 collapses the
    /// backslash-newline in a pre-pass *before* the parameter word is
    /// list-parsed (even inside braces), so `proc f {a\<newline> b}` has the
    /// two required parameters `a` and `b`:
    ///
    /// ```text
    /// % proc f {a\
    ///  b} {return}
    /// % list [llength [info args f]] [info args f]
    /// 2 {a b}
    /// ```
    ///
    /// The old hand-rolled scanner emitted `{a\ b}` — one *optional*
    /// parameter `a` defaulting to `b`, a silent arity change.
    #[test]
    fn param_list_backslash_newline_preserves_arity() {
        let out = fmt("proc f {a\\\n b} {return}\n");
        assert!(
            out.starts_with("proc f {a b} {"),
            "backslash-newline changed the parameter list:\n{out}"
        );
        assert!(
            !out.contains(r"a\ b"),
            "two parameters were fused into one defaulted parameter:\n{out}"
        );
        // The parsed signature agrees: two params, neither defaulted.
        let params =
            tcl_compiler::signature_scan::params::parse_param_list("a b", WordValueRules::TCL);
        assert_eq!(params.len(), 2);
        assert!(params.iter().all(|p| !p.has_default));
    }

    /// FP guard — an *escaped space* really is one element (parameter `a`
    /// defaulting to `b`), and must stay one element. The renderer re-quotes
    /// it canonically as `{a b}`, which C Tcl reads identically.
    #[test]
    fn param_list_escaped_space_stays_one_parameter() {
        let out = fmt("proc f {a\\ b c} {return}\n");
        assert!(
            out.starts_with("proc f {{a b} c} {"),
            "escaped-space spec lost its element identity:\n{out}"
        );
        let params =
            tcl_compiler::signature_scan::params::parse_param_list("{a b} c", WordValueRules::TCL);
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].name, "a");
        assert_eq!(params[0].default_value.as_deref(), Some("b"));
    }

    /// TN — a parameter list that is not a well-formed Tcl list (mid-edit
    /// unmatched brace) has no canonical rendering, so the source is
    /// preserved verbatim rather than rewritten into something else.
    #[test]
    fn param_list_malformed_preserved_verbatim() {
        // `a "b` is a brace-balanced word, so the formatter sees it as the
        // parameter list — but it is not a well-formed *list* (unmatched
        // quote), so there is nothing safe to re-render.
        let out = fmt("proc f {a \"b} {return}\n");
        assert!(
            out.contains("{a \"b}"),
            "malformed parameter list was rewritten:\n{out}"
        );
    }

    /// Structure-preserving cases: defaults, nested braces, `args`, empty
    /// defaults, and Unicode all survive a format round-trip, and formatting
    /// is idempotent.
    #[test]
    fn param_list_shapes_round_trip_and_are_idempotent() {
        for src in [
            "proc f {a {b 1} c} {return}\n",
            "proc f {args} {return}\n",
            "proc f {{a {}} args} {return}\n",
            "proc f {{opts {-x 1 -y 2}}} {return}\n",
            "proc f {naïve {héllo wörld}} {return}\n",
            "proc f {a\\\r\n b} {return}\n",
        ] {
            let once = fmt(src);
            let twice = fmt(&once);
            assert_eq!(once, twice, "not idempotent for {src:?}:\n{once}\n{twice}");
        }
        // Defaults keep their element boundaries.
        assert!(fmt("proc f {a   {b 1}   c} {return}\n").starts_with("proc f {a {b 1} c} {"));
        // A nested-brace default is one element, braces intact.
        assert!(fmt("proc f {{opts {-x 1}}} {return}\n").starts_with("proc f {{opts {-x 1}}} {"));
        // CRLF continuations behave exactly like LF ones.
        assert!(fmt("proc f {a\\\r\n b} {return}\n").starts_with("proc f {a b} {"));
    }

    #[test]
    fn quoted_string_preserved() {
        check("puts \"hello $name\"\n", "puts \"hello $name\"\n");
    }

    /// `apply`'s lambda-literal argument (`ArgRole::LambdaLiteral`,
    /// not `Body`) must have its real body element reformatted — not the
    /// whole `{argList} {body}` blob re-segmented as one script (which
    /// misreads the parameter word as a command name and never reaches the
    /// real body). The parameter list is normalised the same way a `proc`'s
    /// is (bare `dir` → braced `{dir}`), matching `param_list_normalised`.
    #[test]
    fn apply_lambda_body_indents_and_params_normalise() {
        check(
            "apply {dir {\nputs    $dir\nset x 1\n}} /tmp\n",
            "apply {{dir} {\n    puts $dir\n    set x 1\n}} /tmp\n",
        );
    }

    /// The optional namespace element (lambda literal position 2) survives
    /// reassembly untouched. A short single-command body inlines (matching
    /// ordinary body formatting), so this also confirms the inline path
    /// reassembles the namespace element correctly.
    #[test]
    fn apply_lambda_namespace_element_preserved() {
        check(
            "apply {dir {\nputs    $dir\n} ::foo} /tmp\n",
            "apply {{dir} { puts $dir } ::foo} /tmp\n",
        );
    }

    /// A bare body element's backslash
    /// escape must be decoded before reformatting, not reformatted from its
    /// raw source spelling — `puts\ hi`'s real runtime body is the two-word
    /// command `puts hi`, not one word containing a literal backslash.
    #[test]
    fn apply_lambda_body_with_backslash_escape_decodes() {
        check(r"apply {{} puts\ hi}", "apply {{} { puts hi }}\n");
    }

    #[test]
    fn force_split_long_line() {
        check(
            "mycommand argumentone argumenttwo argumentthree argumentfour argumentfive argumentsix argumentseven argumenteight argumentnine\n",
            "mycommand argumentone argumenttwo argumentthree argumentfour argumentfive argumentsix argumentseven argumenteight \\\n    argumentnine\n",
        );
    }

    #[test]
    fn force_expr_wrap() {
        check(
            "if {$variableaaaa == 1 && $variablebbbb == 2 && $variablecccc == 3 && $variabledddd == 4 && $variableeeee == 5 && $variableffff == 6} {\nputs hi\n}\n",
            "if {\n    $variableaaaa == 1\n    && $variablebbbb == 2\n    && $variablecccc == 3\n    && $variabledddd == 4\n    && $variableeeee == 5\n    && $variableffff == 6\n} {\n    puts hi\n}\n",
        );
    }

    #[test]
    fn semicolon_splits_commands() {
        check("set x 1; set y 2\n", "set x 1\nset y 2\n");
    }

    #[test]
    fn empty_proc_body() {
        check("proc f {} {}\n", "proc f {} {}\n");
    }

    #[test]
    fn try_finally() {
        check(
            "try {\nfoo\n} finally {\nbar\n}\n",
            "try {\n    foo\n} finally {\n    bar\n}\n",
        );
    }

    #[test]
    fn command_substitution_preserved() {
        check("set y [expr {1+2}]\n", "set y [expr {1+2}]\n");
    }

    #[test]
    fn expand_prefix_preserved() {
        check("puts {*}$args\n", "puts {*}$args\n");
    }

    #[test]
    fn multi_hash_comment() {
        check("## section\nputs hi\n", "## section\nputs hi\n");
    }

    #[test]
    fn trailing_comment() {
        check("puts hi\n# trailing\n", "puts hi\n# trailing\n");
    }

    #[test]
    fn a_comment_behind_a_command_stays_on_its_line_3741() {
        check(
            "set slit 2 ;# must be even\nset fall_ms 520\n\nproc wait {ms} {\n  after $ms;  # milliseconds\n  return $ms\n} ;# end\nset b 1\n",
            "set slit 2 ;# must be even\nset fall_ms 520\n\nproc wait {ms} {\n    after $ms ;# milliseconds\n    return $ms\n} ;# end\n\nset b 1\n",
        );
        // The line of the last command, a comment of two lines, a blank line.
        check(
            "set a 1; set b 2 ;# b\nputs \\\n  $a ;# x \\\n  y\n\nputs $b ;#puts $c\n",
            "set a 1\nset b 2 ;# b\nputs $a ;# x \\\n  y\n\nputs $b ;#puts $c\n",
        );
        // A brace doesn't join the comment's line, and a comment on a line of
        // its own belongs to what follows.
        check(
            "if {1} {puts a ;# x\n}\nswitch $x { a { b ;# c } }\nputs a\n;# next\nputs b\n",
            "if {1} {\n    puts a ;# x\n}\nswitch $x {\n    a {\n        b ;# c\n    }\n}\nputs a\n# next\nputs b\n",
        );
    }

    #[test]
    fn a_comment_behind_a_command_ends_a_joined_line_3741() {
        let config = FormatterConfig {
            replace_semicolons_with_newlines: false,
            ..FormatterConfig::default()
        };
        let source = "set a 1; set b 2 ;# both\nputs $a\nputs $b\n";
        assert_eq!(fmt_with(source, &config), source);
    }

    #[test]
    fn deeply_nested_bodies() {
        check(
            "proc f {} {\nforeach x $list {\nif {$x} {\nputs $x\n}\n}\n}\n",
            "proc f {} {\n    foreach x $list {\n        if {$x} {\n            puts $x\n        }\n    }\n}\n",
        );
    }

    #[test]
    fn enforce_braced_variables_rewrites_dollar_refs() {
        let registry = CommandRegistry::build_default();
        let cfg = FormatterConfig {
            enforce_braced_variables: true,
            ..FormatterConfig::default()
        };
        assert_eq!(format_tcl("puts $x\n", &cfg, &registry), "puts ${x}\n");
    }

    #[test]
    fn blank_lines_between_procs() {
        check(
            "proc a {} {\nreturn\n}\nproc b {} {\nreturn\n}\n",
            "proc a {} {\n    return\n}\n\nproc b {} {\n    return\n}\n",
        );
    }
    /// The formatter must lay a command out under the grammar
    /// of the command it *is*, not the one it is spelled as.
    ///
    /// An `ArgRole::Body` argument is expanded onto its own lines, so a
    /// rebound body-bearing command resolved by spelling would be formatted
    /// under a grammar it no longer has.
    ///
    /// tclsh oracle (8.6.16 and 9.0.4, byte-identical): `interp alias {} maybe
    /// {} if` makes `maybe` run `if`; `rename if maybe` moves it and leaves
    /// `if` gone; a top-level `proc if …` takes the name over.
    fn body_was_expanded(src: &str) -> bool {
        fmt(src).contains("{\n    puts a\n}")
    }

    #[test]
    fn formatting_follows_an_aliased_body_command() {
        assert!(body_was_expanded(
            "interp alias {} maybe {} if\nmaybe {$x} {puts a}\n"
        ));
        // The `::`-qualified spelling of the alias classifies alike.
        assert!(body_was_expanded(
            "interp alias {} maybe {} if\n::maybe {$x} {puts a}\n"
        ));
        // Guard: an unbound `maybe` has no body argument, so its braced word
        // is left exactly as written.
        assert!(!body_was_expanded("set y 1\nmaybe {$x} {puts a}\n"));
    }

    #[test]
    fn formatting_follows_a_renamed_body_command() {
        assert!(body_was_expanded("rename if maybe\nmaybe {$x} {puts a}\n"));
        // The old spelling is gone from the rename onwards.
        assert!(
            !body_was_expanded("rename if maybe\nif {$x} {puts a}\n"),
            "a renamed-away `if` must not keep the built-in's layout"
        );
    }

    #[test]
    fn formatting_abstains_for_a_builtin_shadowed_by_a_user_proc() {
        assert!(
            !body_was_expanded("proc if {c b} { return 1 }\nif {$x} {puts a}\n"),
            "a user `proc if` takes the name over; no registry layout applies"
        );
        // Guard: the unshadowed built-in still expands.
        assert!(body_was_expanded("set y 1\nif {$x} {puts a}\n"));
    }

    #[test]
    fn formatting_abstains_for_a_dynamic_binding() {
        assert!(
            !body_was_expanded("rename $old maybe\nmaybe {$x} {puts a}\n"),
            "a dynamic rename must not give `maybe` a body layout"
        );
        assert!(
            body_was_expanded("rename $old maybe\nif {$x} {puts a}\n"),
            "a dynamic rename must not take `if`'s layout away either"
        );
    }

    /// The clause-list layout is head-driven too: `switch`'s pattern/body
    /// pairs are laid out by [`format_case_list_body`], which the reconstruction
    /// picks by the *resolved* head.
    #[test]
    fn formatting_follows_an_aliased_clause_list_command() {
        let formatted = fmt("interp alias {} pick {} switch\npick $v {a {puts 1} b {puts 2}}\n");
        assert!(
            formatted.contains("a {\n        puts 1\n    }"),
            "an alias of `switch` must get the clause-list layout; got:\n{formatted}"
        );
        // Guard: an unbound `pick` keeps its braced word verbatim.
        let formatted = fmt("set y 1\npick $v {a {puts 1} b {puts 2}}\n");
        assert!(!formatted.contains("a {\n        puts 1\n    }"));
    }

    fn case_list_action_was_expanded(formatted: &str, marker: &str) -> bool {
        formatted.contains(&format!("{{\n        puts {marker}\n    }}"))
    }

    #[test]
    fn case_list_alias_formatting_uses_the_binding_at_each_call_position() {
        let source = concat!(
            "pick subject {default {puts before_alias}}\n",
            "interp alias {} pick {} switch\n",
            "pick subject {default {puts through_alias}}\n",
            "interp alias {} pick {}\n",
            "pick subject {default {puts deleted_alias}}\n",
            "interp alias {} pick {} puts\n",
            "pick subject {default {puts rebound_other}}\n",
            "interp alias {} pick {} switch\n",
            "pick subject {default {puts rebound_switch}}\n",
        );
        let formatted = fmt(source);

        for opaque in ["before_alias", "deleted_alias", "rebound_other"] {
            assert!(
                formatted.contains(&format!("default {{puts {opaque}}}")),
                "binding state at {opaque} was applied retroactively:\n{formatted}"
            );
            assert!(!case_list_action_was_expanded(&formatted, opaque));
        }
        for active in ["through_alias", "rebound_switch"] {
            assert!(
                case_list_action_was_expanded(&formatted, active),
                "live switch alias did not format {active}:\n{formatted}"
            );
        }
        assert_eq!(fmt(&formatted), formatted);
    }

    #[test]
    fn case_list_rename_formatting_uses_the_binding_at_each_call_position() {
        let source = concat!(
            "pick subject {default {puts before_rename}}\n",
            "rename switch pick\n",
            "pick subject {default {puts after_rename}}\n",
            "rename pick {}\n",
            "pick subject {default {puts after_delete}}\n",
        );
        let formatted = fmt(source);
        for opaque in ["before_rename", "after_delete"] {
            assert!(formatted.contains(&format!("default {{puts {opaque}}}")));
            assert!(!case_list_action_was_expanded(&formatted, opaque));
        }
        assert!(case_list_action_was_expanded(&formatted, "after_rename"));
        assert_eq!(fmt(&formatted), formatted);
    }

    #[test]
    fn rooted_and_namespaced_case_list_aliases_format_at_their_positions() {
        let source = concat!(
            "::root_pick subject {default {puts before_root}}\n",
            "::case_alias::pick subject {default {puts before_namespace}}\n",
            "namespace eval ::case_alias {}\n",
            "interp alias {} ::root_pick {} ::switch\n",
            "interp alias {} ::case_alias::pick {} switch\n",
            "::root_pick subject {default {puts rooted_alias}}\n",
            "::case_alias::pick subject {default {puts namespaced_alias}}\n",
        );
        let formatted = fmt(source);
        for opaque in ["before_root", "before_namespace"] {
            assert!(formatted.contains(&format!("default {{puts {opaque}}}")));
            assert!(!case_list_action_was_expanded(&formatted, opaque));
        }
        for active in ["rooted_alias", "namespaced_alias"] {
            assert!(
                case_list_action_was_expanded(&formatted, active),
                "qualified switch alias did not format {active}:\n{formatted}"
            );
        }
        assert_eq!(fmt(&formatted), formatted);
    }
}
