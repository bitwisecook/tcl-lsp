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

//! Command substitution parsing and inline emission.
//!
//! Extends [`CodegenCtx`] with methods for parsing `[cmd arg ...]`
//! substitutions and emitting specialised bytecode sequences for
//! common Tcl commands (expr, incr, string, list, dict, etc.).

use std::borrow::Cow;

use tcl_bytecode::EnteredCommandSite;
use tcl_cmd_core::index::IndexCompiler;
use tcl_lexer::{LexerConfig, Span};
use tcl_registry::hooks::InlineCodegenHookId;

use crate::ir::{CommandTokens, WordExpr};
use crate::registry_invocation::compiled_local_name_value;
use crate::word_subst::whole_word_command_site;

use super::emitter::bytecoded::applicable_codegen_binding;
use super::helpers::{SubstPart, parse_subst_template};
use super::values::{is_qualified, parse_simple_var_ref, split_array_ref};
use super::{CodegenCtx, INDEX_END, Op, Operand, bytecode_imm, end_relative_imm, str_class_id};

impl CodegenCtx<'_> {
    /// The `*_IMM` operand for the literal index word `word`, as the target
    /// release reads it whatever the length: compiled with its command, or,
    /// in a command the release evaluates without compiling it, read as the
    /// command runs. `None` leaves the word to the opcode that reads it at
    /// run time: a word whose reading turns on the length, an `end+N` the
    /// release does not settle after the end, and an `end-N` past
    /// [`tcl_bytecode::INDEX_END_BAND`].
    pub(crate) fn literal_index_imm(&self, word: &str) -> Option<i32> {
        use tcl_cmd_core::index::Encoded;
        match tcl_cmd_core::index::encode(word, self.vm_release(), !self.in_direct_command())? {
            Encoded::Index(index) => i32::try_from(index).ok(),
            Encoded::FromEnd(offset) if offset <= 0 => end_relative_imm(offset),
            Encoded::FromEnd(_) => None,
            Encoded::Before => Some(-1),
            Encoded::After => Some(i32::MAX),
        }
    }

    /// Whether the release's compiler leaves this invocation of a builtin to
    /// the command.
    pub(crate) fn release_invokes_builtin(
        &self,
        command: &str,
        subcommand: Option<&str>,
        words: usize,
    ) -> bool {
        tcl_registry::release_compilation::invokes_builtin(
            self.vm_release(),
            command,
            subcommand,
            words,
            self.compiles_locals(),
        )
    }

    /// The instruction for `general` on a literal scalar name that the stack
    /// holds.
    pub(crate) fn named_scalar_op(&self, general: Op) -> Op {
        if !self.vm_release().compiles_scalar_stack_ops() {
            return general;
        }
        match general {
            Op::LOAD_STK => Op::LOAD_SCALAR_STK,
            Op::STORE_STK => Op::STORE_SCALAR_STK,
            Op::INCR_STK => Op::INCR_SCALAR_STK,
            Op::INCR_STK_IMM => Op::INCR_SCALAR_STK_IMM,
            other => other,
        }
    }

    /// The release the VM runs this compile under.
    pub(super) fn vm_release(&self) -> tcl_dialect::TclVersion {
        self.dialect
            .map_or(tcl_dialect::TclVersion::V9_0, |profile| {
                profile.vm_runtime_version
            })
    }

    /// The operand widths the release compiles to.
    pub(super) fn operand_encoding(&self) -> tcl_bytecode::OperandEncoding {
        tcl_bytecode::OperandEncoding::for_release(self.vm_release())
    }

    /// The index words of a command `compiler` compiles, each respelt where
    /// the release compiles it to a reading apart from its command's
    /// ([`tcl_cmd_core::index::compiled_index_words`]), `None` where it is
    /// pushed as written. A command the release evaluates without compiling
    /// it reads every word as written.
    pub(super) fn compiled_index_words(
        &self,
        compiler: IndexCompiler,
        words: &[&str],
    ) -> Vec<Option<&'static str>> {
        if self.in_direct_command() {
            return vec![None; words.len()];
        }
        let words: Vec<Option<&str>> = words.iter().copied().map(Some).collect();
        tcl_cmd_core::index::compiled_index_words(compiler, &words, self.vm_release())
    }

    /// Push the index words of a command whose opcode reads them at run time,
    /// as the release compiles them ([`Self::compiled_index_words`]).
    fn emit_index_words(&mut self, compiler: IndexCompiler, words: &[(String, bool)]) {
        let texts: Vec<&str> = words.iter().map(|(word, _)| word.as_str()).collect();
        let respelt = self.compiled_index_words(compiler, &texts);
        for ((word, braced), respelt) in words.iter().zip(respelt) {
            match respelt {
                Some(spelling) => self.push_lit_exact(spelling),
                None => self.emit_cmd_subst_arg(word, *braced),
            }
        }
    }

    /// Whether any of `words`, the index words of a command `compiler`
    /// compiles, is respelt ([`Self::compiled_index_words`]).
    fn respells_index_words(&self, compiler: IndexCompiler, words: &[(String, bool)]) -> bool {
        let texts: Vec<&str> = words.iter().map(|(word, _)| word.as_str()).collect();
        self.compiled_index_words(compiler, &texts)
            .iter()
            .any(Option::is_some)
    }

    /// Emit `string range`, `string replace`, `lrange`, `linsert` or
    /// `lreplace` through its specialised opcode where one of its literal
    /// indices reads apart compiled and as the command runs, so a command the
    /// release compiles reads it compiled where this compiler would otherwise
    /// keep the generic invoke.
    pub(super) fn try_emit_compiled_index_command(
        &mut self,
        cmd: &str,
        args: &[(String, bool)],
    ) -> bool {
        let apart = |ctx: &Self, words: &[(String, bool)]| {
            !ctx.in_direct_command()
                && words
                    .iter()
                    .any(|(word, _)| tcl_cmd_core::index::encodes_apart(word, ctx.vm_release()))
        };
        let emitted = match (self.inline_cmd_subst_hook_candidate(cmd, args), args) {
            (Some(InlineCodegenHookId::String), [_, _, indices @ ..]) if apart(self, indices) => {
                // The hook's own subcommand dispatch settles which opcode.
                let Some(canonical) = self.canonical_subcommand_args(cmd, args) else {
                    return false;
                };
                let Some((_, binding)) = self.inline_cmd_subst_resolution(cmd, args) else {
                    return false;
                };
                self.emit_inline_string(cmd, &binding, &canonical);
                return true;
            }
            (Some(InlineCodegenHookId::StringReplace), [_, _, indices @ ..])
                if apart(self, indices) =>
            {
                self.try_emit_string_replace(args)
            }
            (Some(InlineCodegenHookId::Lrange), [_, indices @ ..]) if apart(self, indices) => {
                self.try_emit_lrange_imm(args)
            }
            (Some(InlineCodegenHookId::Linsert), [_, index, _, ..])
                if self
                    .respells_index_words(IndexCompiler::Linsert, std::slice::from_ref(index))
                    && (!self.vm_release().splices_linsert()
                        || self.linsert_splice_index(&index.0).is_some()) =>
            {
                self.emit_inline_linsert(args);
                true
            }
            (Some(InlineCodegenHookId::Lreplace), [_, _, _, ..])
                if self.respells_index_words(IndexCompiler::Lreplace, &args[1..3]) =>
            {
                self.emit_inline_lreplace(args);
                true
            }
            _ => false,
        };
        if emitted {
            self.inline_cmd_subst_resolution(cmd, args);
        }
        emitted
    }

    /// `string replace string first last ?newString?` as 8.6's
    /// `TclCompileStringReplaceCmd` compiles it. With both indices literal it
    /// settles a no-op to the string itself, and some ranges to slices of it
    /// joined with the replacement; anything else is `INST_STR_REPLACE` over
    /// the words as written. Emits nothing for another count, or where the
    /// release evaluates the command directly.
    fn try_emit_string_replace(&mut self, args: &[(String, bool)]) -> bool {
        const BEFORE: i32 = -1;
        const AFTER: i32 = i32::MAX;
        let ([_, string, first, last] | [_, string, first, last, _]) = args else {
            return false;
        };
        if self.in_direct_command() {
            return false;
        }
        let replacement = args.get(4);
        self.used_inline_cmd_subst = true;
        self.emit_cmd_subst_arg(&string.0, string.1);
        let settled = self
            .literal_index_imm(&first.0)
            .zip(self.literal_index_imm(&last.0))
            .and_then(|(first, last)| {
                let at_end = |index: i32| index <= INDEX_END;
                let no_op = last == BEFORE
                    || first == AFTER
                    || (at_end(first) && at_end(last) && last < first)
                    || (first >= 0 && last >= 0 && last < first);
                if no_op {
                    if let Some((word, braced)) = replacement {
                        self.emit_cmd_subst_arg(word, *braced);
                        self.emit(Op::POP, vec![]);
                    }
                    return Some(());
                }
                match replacement {
                    Some((word, braced)) if first == BEFORE && last >= 0 => {
                        self.emit_cmd_subst_arg(word, *braced);
                        self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
                        if last == AFTER {
                            self.emit(Op::POP, vec![]);
                        } else {
                            self.emit_str_range_imm(last + 1, INDEX_END);
                            self.emit(Op::STR_CONCAT1, vec![Operand::Imm(2)]);
                        }
                    }
                    Some((word, braced)) if last == AFTER && at_end(first) => {
                        self.emit_str_range_imm(0, first - 1);
                        self.emit_cmd_subst_arg(word, *braced);
                        self.emit(Op::STR_CONCAT1, vec![Operand::Imm(2)]);
                    }
                    Some(_) => return None,
                    None if first == BEFORE || first == 0 => {
                        if last == INDEX_END || last == AFTER {
                            self.emit(Op::POP, vec![]);
                            self.push_lit("");
                        } else {
                            self.emit_str_range_imm(last + 1, INDEX_END);
                        }
                    }
                    None if last == INDEX_END || last == AFTER => {
                        self.emit_str_range_imm(0, first - 1);
                    }
                    None => {
                        self.emit(Op::DUP, vec![]);
                        self.emit_str_range_imm(0, first - 1);
                        self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
                        self.emit_str_range_imm(last + 1, INDEX_END);
                        self.emit(Op::STR_CONCAT1, vec![Operand::Imm(2)]);
                    }
                }
                Some(())
            });
        if settled.is_none() {
            self.emit_cmd_subst_arg(&first.0, first.1);
            self.emit_cmd_subst_arg(&last.0, last.1);
            match replacement {
                Some((word, braced)) => self.emit_cmd_subst_arg(word, *braced),
                None => self.push_lit(""),
            }
            self.emit(Op::STR_REPLACE, vec![]);
        }
        true
    }

    fn emit_str_range_imm(&mut self, first: i32, last: i32) {
        self.emit(
            Op::STR_RANGE_IMM,
            vec![Operand::Imm(first), Operand::Imm(last)],
        );
    }
}

/// Whether a word is a literal the compiler reads as written: braced, or
/// with nothing to substitute (C's `TCL_TOKEN_SIMPLE_WORD`).
fn is_literal_word((word, braced): &(String, bool)) -> bool {
    *braced || !word.contains(['$', '[', '\\'])
}

/// How the `string` dispatcher handled a subcommand
/// ([`CodegenCtx::emit_string_op`]).
enum StringEmission {
    /// It emitted the subcommand's opcode.
    Op,
    /// The command runs it, through its `::tcl::string::` implementation.
    Command,
    /// The command runs `string is`, keeping its subcommand word.
    IsCommand,
}

// Free functions — pure parsing, no emission state needed

/// Unroll `[set y [set z 42]]` into `["y", "z", "42"]`.
///
/// Returns the variable names followed by the innermost value,
/// or `None` if `value` is not a chain of nested `set` commands.
#[must_use]
pub fn unroll_nested_set(value: &str) -> Option<Vec<String>> {
    let mut chain = Vec::new();
    let mut v = value;
    while v.starts_with("[set ") && v.ends_with(']') {
        let inner = &v[1..v.len() - 1]; // strip [ ]
        let mut parts = inner.splitn(3, char::is_whitespace);
        let cmd = parts.next()?;
        if cmd != "set" {
            return None;
        }
        let var = parts.next()?;
        let rest = parts.next()?;
        if rest.is_empty() {
            return None;
        }
        chain.push(var.to_owned());
        v = rest;
    }
    if chain.is_empty() {
        return None;
    }
    chain.push(v.to_owned()); // innermost value
    Some(chain)
}

/// Return `true` if `value` is a single balanced `[cmd ...]`.
#[must_use]
pub fn is_pure_cmd_subst(value: &str) -> bool {
    value.starts_with('[') && tcl_lexer::command_substitution_end(value, 0) == Some(value.len())
}

/// Each of `parts`' source sites, where `tokens` spells those words.
fn word_sites(tokens: Option<&CommandTokens>, parts: &[(String, bool)]) -> Vec<Option<Span>> {
    tokens
        .filter(|tokens| tokens.spells(parts.iter().map(|(word, _)| word.as_str())))
        .map_or_default(|tokens| {
            (0..parts.len())
                .map(|index| tokens.substitution_site(index))
                .collect()
        })
}

/// Return `true` if `text` contains a `;` or newline that ends a command.
///
/// Used to detect multi-command scripts in `[...]` substitutions so
/// they can be deferred to runtime `EVAL_STK` instead of being
/// inlined as a single command call.
#[must_use]
pub fn has_command_separator(text: &str, config: LexerConfig) -> bool {
    let inner = if is_pure_cmd_subst(text) {
        &text[1..text.len() - 1]
    } else {
        text
    };
    // The lexer closes the stream with an empty end-of-command token.
    tcl_lexer::Lexer::with_config(inner, config)
        .map_while(Result::ok)
        .any(|token| token.kind == tcl_lexer::TokenType::Eol && !token.span.is_empty())
}

/// Split `[cmd arg1 ...]` into `(text, was_braced)` tuples.
///
/// `was_braced` is `true` when the original argument was wrapped
/// in `{…}` (braces are stripped from the returned text). This
/// lets the caller decide whether to re-wrap the value in braces.
// Sequential character-walk parser; the brace / quote / bracket / escape
/// Whether `byte` separates two words inside a `[…]` substitution body.
///
/// The one place this private splitter states the rule, delegating to the
/// dialect owner rather than spelling out a byte set. It is pinned to
/// [`WordSeparators::Tcl`] because that is what every caller is: each one is a
/// [`CodegenCtx`] method compiling a document whose grammar the context
/// already carries, and no dialect on the Tcl ladder moves this axis — only
/// `JimTcl` does, by making `\v` a word character.
///
/// That is what makes this *ready* rather than *aware*: threading the
/// document's axis is changing this constant to a parameter and passing
/// `self`'s, not rewriting the scan. Kept a constant until a Jim-dialect
/// caller exists, so the change lands with a test that can tell the
/// difference.
const fn is_word_sep(byte: u8) -> bool {
    tcl_dialect::WordSeparators::Tcl.is_separator(byte)
}

/// Skip past a balanced `[...]` substitution starting at *i*.
/// An unterminated substitution consumes the rest of the word.
fn skip_cmd_subst(text: &str, i: usize) -> usize {
    tcl_lexer::command_substitution_end(text, i).unwrap_or(text.len())
}

/// Skip past the variable reference whose `$` is at *i*, or past that `$`
/// where it starts none. A blank or quote inside `$a(…)` or `${…}` is part of
/// the reference.
fn skip_var_ref(bytes: &[u8], i: usize, config: LexerConfig) -> usize {
    tcl_lexer::var_ref_extent(bytes, i, config)
        .filter(tcl_lexer::VarRefExtent::is_complete)
        .map_or(i + 1, |extent| extent.end)
}

/// Parse one quoted-string `"..."` part starting at *i* (which
/// points at the opening `"`).  Returns `(part_text, new_i)`.
fn parse_quoted_part(text: &str, mut i: usize, config: LexerConfig) -> (String, usize) {
    let bytes = text.as_bytes();
    let n = bytes.len();
    i += 1;
    let start = i;
    while i < n && bytes[i] != b'"' {
        i = match bytes[i] {
            b'\\' => (i + 2).min(n),
            b'[' => skip_cmd_subst(text, i),
            b'$' => skip_var_ref(bytes, i, config),
            _ => i + 1,
        };
    }
    let part = text[start..i].to_owned();
    if i < n {
        i += 1; // skip closing "
    }
    (part, i)
}

/// Parse one braced `{...}` part starting at *i*.
fn parse_braced_part(text: &str, bytes: &[u8], n: usize, mut i: usize) -> (String, usize) {
    let mut depth: i32 = 1;
    i += 1;
    let start = i;
    while i < n && depth > 0 {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'{' {
            depth += 1;
        } else if bytes[i] == b'}' {
            depth -= 1;
        }
        if depth > 0 {
            i += 1;
        }
    }
    let part = text[start..i].to_owned();
    if i < n {
        i += 1; // skip closing }
    }
    (part, i)
}

/// Parse one word that starts with neither a quote nor a brace, starting
/// at *i*.  Bare-word handling reads non-whitespace bytes;
/// `[cmd]` mid-word is consumed as an opaque substitution.
fn parse_bareword_part(text: &str, mut i: usize, config: LexerConfig) -> (String, usize) {
    let bytes = text.as_bytes();
    let n = bytes.len();
    let start = i;
    while i < n && !is_word_sep(bytes[i]) {
        if bytes[i] == b'[' {
            i = skip_cmd_subst(text, i);
        } else if bytes[i] == b'$' {
            i = skip_var_ref(bytes, i, config);
        } else if bytes[i] == b'\\' {
            // A backslash escapes the next character, and an escaped blank is
            // *word content*, not a separator: `a\ b` is one word whose value
            // is `a b`. Splitting on it hands `string length` two arguments,
            // so `[string length a\ b]` raises `wrong # args` where both
            // oracles answer 3.
            //
            // `\<newline>` is the one exception — that really is a word
            // separator ([`skip_word_seps`] owns it) — so the word ends before
            // it and the caller consumes it.
            if matches!(bytes.get(i + 1), Some(b'\n' | b'\r')) {
                break;
            }
            i += 1;
            // Over the whole escaped character, which may be multi-byte.
            i += text[i..].chars().next().map_or(0, char::len_utf8);
        } else {
            i += 1;
        }
    }
    (text[start..i].to_owned(), i)
}

/// Advance past inter-word separators inside a single command: horizontal
/// whitespace (` `/`\t`) and a `\<newline>` line continuation (backslash, then
/// `\n` or `\r\n`/`\r`, then any leading horizontal whitespace of the next
/// line). A continuation is a word separator in Tcl — without skipping it the
/// tokeniser mis-split a multi-line command's words (e.g. `string range $x \`
/// <newline> `$i $j`), dropping an argument and raising a spurious
/// "wrong # args" (tcltest's `SubstArguments` → info / lrepeat / lseq, and
/// every test file using the `{-body … -result …}` dict form).
fn skip_word_seps(bytes: &[u8], n: usize, mut i: usize) -> usize {
    loop {
        if i < n && is_word_sep(bytes[i]) {
            i += 1;
        } else if i + 1 < n && bytes[i] == b'\\' && (bytes[i + 1] == b'\n' || bytes[i + 1] == b'\r')
        {
            i += 2;
            if i < n && bytes[i - 1] == b'\r' && bytes[i] == b'\n' {
                i += 1; // `\r\n`
            }
        } else {
            break;
        }
    }
    i
}

/// Whether `body` is a body the *single-command* inline emitters
/// ([`CodegenCtx::emit_catch_body`], [`CodegenCtx::emit_try_handler_body`])
/// can compile.
///
/// Those emitters split the body into *words* with [`parse_cmd_parts`] and emit
/// one command from them, so the body must be one command and nothing else.
/// Two questions, because neither answers the whole thing:
///
/// * [`has_command_separator`] — is there a `;` or newline the *word splitter*
///   would swallow into a word? A segment count does not catch this: both
///   `{error boom;}` and `{# note<newline>error boom}` hold one command, while
///   the splitter reads `boom;` as an argument and `#` as a command name.
///   This is the same question, and the same owner, that
///   [`CodegenCtx::emit_inline_cmd_subst`] already asks before deferring a
///   multi-command substitution to `EVAL_STK`.
/// * the segmenter — is there exactly one command at all? A body that is only
///   a comment has no separator and no command, and must not reach an emitter
///   that would take its `#` for a command name.
///
/// A `{*}` body is rejected outright: [`parse_cmd_parts`] has no expansion
/// form, so it reads the prefix as a braced word and the emitters pass a
/// literal `*` plus the unexpanded list (`catch {cfg {*}$a}` called
/// `cfg * {-verbose b}`). The value-position dispatcher reaches for
/// [`parse_cmd_parts_expand`] here; these emitters have no such path, so they
/// decline instead.
///
/// An empty body is inlinable: the emitters push the empty result for it.
///
/// The caller must also have established that the body is a **braced** word.
/// This reads the text the compiler can see, and an unbraced body
/// (`catch $script`) merely *names* a script whose commands are not known
/// until run time.
#[must_use]
pub fn is_single_command_body(body: &str, config: tcl_lexer::LexerConfig) -> bool {
    if body.trim().is_empty() {
        return true;
    }
    if has_command_separator(body, config) || body.contains("{*}") {
        return false;
    }
    let segments = crate::segmenter::segment_commands_with_offset_and_config(body, 0, config);
    matches!(segments.as_slice(), [only] if !only.is_partial)
}

/// Whether `args` is one `expr` word that is its own expression text: braced,
/// or free of substitutions. Any other word is substituted first and its value
/// is what `expr` evaluates (C's `TclCompileExprWords`), so `[expr $c]` with
/// `c` set to `1+2` is `3`, not the text of `c`.
pub(super) fn lone_spelled_expression(args: &[(String, bool)]) -> bool {
    matches!(args, [(word, braced)]
        if *braced || !(tcl_syntax::naming::word_is_dynamic(word, false) || word.contains('\\')))
}

/// The script of `text`, a whole `[…]` or the script itself, without the blanks
/// around it.
fn substitution_script(text: &str) -> &str {
    let word = text.trim();
    let script = if is_pure_cmd_subst(word) {
        &word[1..word.len() - 1]
    } else {
        text
    };
    tcl_syntax::backslash::trim_blanks(script)
}

/// Parse a command-substitution body into `(text, braced)` parts.
/// `braced=true` means the text was a `{...}` literal — the caller
/// should not interpolate it.  Strips the outer `[...]` if present.
#[must_use]
pub fn parse_cmd_parts(text: &str, config: LexerConfig) -> Vec<(String, bool)> {
    let text = substitution_script(text);
    let bytes = text.as_bytes();
    let n = bytes.len();
    let mut parts = Vec::new();
    let mut i = 0;

    while i < n {
        i = skip_word_seps(bytes, n, i);
        if i >= n {
            break;
        }
        match bytes[i] {
            b'"' => {
                let (part, new_i) = parse_quoted_part(text, i, config);
                parts.push((part, false));
                i = new_i;
            }
            b'{' => {
                let (part, new_i) = parse_braced_part(text, bytes, n, i);
                parts.push((part, true));
                i = new_i;
            }
            _ => {
                let (part, new_i) = parse_bareword_part(text, i, config);
                parts.push((part, false));
                i = new_i;
            }
        }
    }
    parts
}

/// The words of a command once the parser expands its `{*}` words, as
/// `Tcl_ParseCommand` expands a word of literal text whose list elements are
/// all literal into a word per element (an empty list into none). `None`
/// where a `{*}` word is left to expand at run time, or an element or braced
/// word would read as a substitution where a word is emitted (`$`, `[`,
/// `\`). `words` are `(text, braced, expanded)`.
pub(crate) fn parse_time_expansion<'w>(
    words: impl IntoIterator<Item = (&'w str, bool, bool)>,
) -> Option<Vec<(String, bool)>> {
    let substitutes = |text: &str| text.contains(['$', '[', '\\']);
    let mut out = Vec::new();
    let mut expanded_any = false;
    for (text, braced, expanded) in words {
        if !expanded {
            // A braced word keeps its bracedness only where its text could
            // not read otherwise.
            if braced && substitutes(text) {
                return None;
            }
            out.push((text.to_owned(), braced));
            continue;
        }
        if !braced && substitutes(text) {
            return None;
        }
        expanded_any = true;
        let mut at = 0;
        while let Some(element) = tcl_syntax::list::find_element(text, at).ok()? {
            let value = &text[element.value.clone()];
            if !element.literal || substitutes(value) {
                return None;
            }
            out.push((value.to_owned(), true));
            at = element.next;
        }
    }
    expanded_any.then_some(out)
}

/// Whether the command word `cmd` names the builtin `name`: its own spelling,
/// or the global one, which a release compiles alike.
pub(super) fn names_builtin(cmd: &str, name: &str) -> bool {
    cmd == name || (cmd.strip_prefix("::") == Some(name) && !name.contains("::"))
}

/// Like [`parse_cmd_parts`] but also flags `{*}`-expansion words. Each tuple is
/// `(text, braced, expand)`: `expand` is true when the word carried a leading
/// `{*}` prefix (stripped from `text`). A `{*}` *not* immediately followed by
/// word content (`{*}` then a space / end) is a literal braced `*`, not an
/// expansion — matching Tcl's `{*}` rule.
#[must_use]
pub fn parse_cmd_parts_expand(text: &str, config: LexerConfig) -> Vec<(String, bool, bool)> {
    let text = substitution_script(text);
    let bytes = text.as_bytes();
    let n = bytes.len();
    let mut parts = Vec::new();
    let mut i = 0;

    while i < n {
        i = skip_word_seps(bytes, n, i);
        if i >= n {
            break;
        }
        // `{*}` immediately followed by non-whitespace word content → expansion.
        let mut expand = false;
        if i + 3 < n && &bytes[i..i + 3] == b"{*}" && !is_word_sep(bytes[i + 3]) {
            expand = true;
            i += 3;
        }
        let (part, braced, new_i) = match bytes[i] {
            b'"' => {
                let (p, ni) = parse_quoted_part(text, i, config);
                (p, false, ni)
            }
            b'{' => {
                let (p, ni) = parse_braced_part(text, bytes, n, i);
                (p, true, ni)
            }
            _ => {
                let (p, ni) = parse_bareword_part(text, i, config);
                (p, false, ni)
            }
        };
        parts.push((part, braced, expand));
        i = new_i;
    }
    parts
}

/// Evaluate an argument source word after proving it eligible for a direct
/// local-name opcode. This preserves brace grouping and quoted-word decoding
/// instead of passing a compatibility spelling to the bytecode emitter.
pub(crate) fn source_direct_local_name_value(
    tokens: Option<&CommandTokens>,
    arg_index: usize,
    escapes: tcl_dialect::EscapeSyntax,
    word_rules: tcl_syntax::word_rules::WordValueRules,
) -> Option<String> {
    tokens
        .and_then(|tokens| tokens.words().get(arg_index + 1))
        .and_then(|word| compiled_local_name_value(word, escapes, word_rules))
}

/// Source availability and evaluated value for a nested local-name argument.
enum NestedLocalName {
    /// The caller did not retain a compatible structured source snapshot.
    Unavailable,
    /// An aligned source word is dynamic or requires backslash decoding.
    Stack,
    /// An aligned source word is direct and supplies this evaluated name.
    Direct(String),
}

/// Evaluate a nested invocation's local-name argument when its canonical word
/// snapshot still matches the compatibility parser's argv values. A missing or
/// mismatched snapshot leaves the established value emitter unchanged; an
/// aligned dynamic word selects the generic fallback, while an aligned direct
/// word supplies its evaluated literal name.
fn nested_local_name_value(
    tokens: Option<&CommandTokens>,
    parts: &[(String, bool)],
    arg_index: usize,
    escapes: tcl_dialect::EscapeSyntax,
    word_rules: tcl_syntax::word_rules::WordValueRules,
) -> NestedLocalName {
    let Some(tokens) = tokens else {
        return NestedLocalName::Unavailable;
    };
    if !tokens.words_align_with_argv_text()
        || tokens.argv_texts.len() != parts.len()
        || !tokens
            .argv_texts
            .iter()
            .zip(parts)
            .all(|(word, (text, _))| word == text)
    {
        return NestedLocalName::Unavailable;
    }
    match source_direct_local_name_value(Some(tokens), arg_index, escapes, word_rules) {
        Some(name) => NestedLocalName::Direct(name),
        None => NestedLocalName::Stack,
    }
}

// CodegenCtx methods — emission helpers for command substitutions

impl CodegenCtx<'_> {
    /// Emit a single arg from a parsed command substitution.
    ///
    /// Handles: `$var` loads, `$={name}` braced scalars, `[cmd]`
    /// nested substitutions, braced args with `$`/`[`, interpolated
    /// strings, backslash escapes, and plain literals.
    pub fn emit_cmd_subst_arg(&mut self, arg: &str, braced: bool) {
        self.emit_cmd_subst_arg_at(arg, braced, None);
    }

    /// [`Self::emit_cmd_subst_arg`] of a word written at `site`, so a
    /// substitution it is reports its own line.
    pub(crate) fn emit_cmd_subst_arg_at(&mut self, arg: &str, braced: bool, site: Option<Span>) {
        self.emit_cmd_subst_arg_from_word(arg, braced, site, None);
    }

    fn emit_cmd_subst_arg_from_word(
        &mut self,
        arg: &str,
        braced: bool,
        site: Option<Span>,
        source: Option<&WordExpr>,
    ) {
        let place = self.enter_word(arg, braced);
        self.emit_cmd_subst_arg_there(arg, braced, site, source);
        self.leave_word(place);
    }

    fn emit_cmd_subst_arg_there(
        &mut self,
        arg: &str,
        braced: bool,
        site: Option<Span>,
        source: Option<&WordExpr>,
    ) {
        // `parse_cmd_parts` has already removed a braced word's grouping
        // braces, leaving its exact value here. Keep that value on the
        // compiler-owned verbatim literal path: an ordinary PUSH asks the VM
        // to perform word substitution and would reinterpret a value such as
        // `{}` as fresh grouping syntax (and therefore push the empty string).
        // The verbatim helper also owns Tcl's one permitted transformation in
        // braces, backslash-newline collapse.
        if braced {
            self.push_lit_verbatim(arg);
            return;
        }
        if arg.contains('\\') && !self.has_unescaped_subst(arg) {
            self.push_escaped_word(arg);
            return;
        }
        // A composite unbraced arg with an embedded substitution (`$opt*`,
        // `x$y`, `${a}b`, `pre[cmd]post`) decomposes into more than one part:
        // build the string by concatenating the substituted parts rather than
        // pushing the raw text as a literal (which would leave `$opt*` /
        // `pre[cmd]` un-substituted). A pure `$var` / `${var}` / `$arr(i)` /
        // `[cmd]` is a single part and falls through to the fast paths below.
        if !braced
            && (arg.contains('$') || arg.contains('['))
            && let Some(parts) = parse_subst_template(arg, self.word_config())
            && parts.len() > 1
        {
            for part in &parts {
                match part {
                    // A decoded fragment is finished text, never source — see
                    // `push_word_value`, whose fragment rule this is.
                    SubstPart::Lit(text) => self.push_lit_exact(text),
                    SubstPart::EscapedLit(text) => self.push_escaped_word(text),
                    SubstPart::Cmd(cmd) => self.emit_cmd_subst_arg(cmd, false),
                    SubstPart::Var(name) => self.load_var(name),
                    SubstPart::BracedElement(name) => self.load_braced_var(name),
                }
            }
            self.emit(
                Op::STR_CONCAT1,
                vec![Operand::Imm(bytecode_imm(parts.len()))],
            );
            return;
        }
        if !braced && arg.starts_with('$') {
            // ${var} form
            if let Some(var_name) = parse_simple_var_ref(arg, self.braced_var) {
                self.load_braced_var(var_name);
                return;
            }
            // Bare `$name` / `$name(index)` form (not normalised to `${var}`),
            // including a namespace-qualified name (`$::x`, `$ns::v`): the
            // whole word is one reference by the shared owner, so a lone
            // colon (`$action:` = `$action` then literal `:`) or text after
            // the index's `)` is not swallowed into the name. Loading the
            // qualified form here also fixes `$::x` measuring the literal
            // `$::x` (the runtime `subst_word` only substitutes `${…}`).
            if tcl_lexer::whole_var_ref(arg, self.word_config())
                .is_some_and(|extent| !extent.braced)
            {
                self.load_var(&arg[1..]);
                return;
            }
            // Fallback: push as literal
            self.push_lit(arg);
        } else if !braced && is_pure_cmd_subst(arg) {
            // An earlier word can rebind this nested command before it
            // starts. Releases that revalidate running bytecode need a
            // continuation for the nested word, including an inline expr.
            let inner_parts = parse_cmd_parts(arg, self.word_config());
            let needs_sc = !inner_parts.is_empty()
                && (self.vm_release().revalidates_running_bytecode()
                    || (self.is_proc
                        && (self.inline_cmd_subst_hook(&inner_parts[0].0, &inner_parts[1..])
                            != Some(InlineCodegenHookId::Expr)
                            || (inner_parts.len() == 2
                                && !lone_spelled_expression(&inner_parts[1..])))));
            let tokens = self.nested_command_tokens(source);
            if needs_sc {
                self.emit_nested_command_word(arg, tokens.as_ref(), site);
            } else {
                self.emit_inline_cmd_subst_with_tokens(arg, tokens.as_ref(), site);
            }
        } else if arg.contains('$') || arg.contains('[') {
            // Interpolated string — delegate to emit_value with interpolation
            self.emit_value(arg, true);
        } else {
            // A de-quoted or plain arg is the finished value, so it must not be
            // re-substituted: `[string index "{}" 0]` answered empty because
            // the value `{}` was pushed substituting and `subst_word` stripped
            // the braces a second time (`push_word_value`).
            self.push_word_value(arg);
        }
    }

    /// Literal command whose registry-described bytecode specialisation this
    /// generic value-position surrogate stands in for.
    ///
    /// Ordinary `invokeStk` commands resolve after argument substitution in C
    /// Tcl, so a literal head alone is not enough. The entered-token sidecar is
    /// reserved for the exact, arity-valid typed hook whose statement emitter
    /// would otherwise consume the command. This keeps the
    /// decision name-free and prevents a user proc or wrong-arity builtin from
    /// accidentally acquiring specialised command-token timing.
    fn entered_command_surrogate(
        &mut self,
        command: &str,
        args: &[(String, bool)],
    ) -> Option<tcl_runtime_api::CommandBindingIdentity> {
        if command.contains('$') || command.contains('[') {
            return None;
        }
        let words: Vec<&str> = args.iter().map(|(arg, _)| arg.as_str()).collect();
        let shape = self.invocation_shape(&words, |index| args[index].1);
        let args: Vec<String> = args.iter().map(|(arg, _)| arg.clone()).collect();
        let (site, locals) = applicable_codegen_binding(self, command, &args)?;
        // The command C compiles in its place makes these locals.
        for name in locals.entries() {
            if locals.is_source_local(name) {
                self.intern_compiled_local(name);
            }
        }
        self.require_site_binding(&site, &shape);
        Some(site.binding)
    }

    /// Attach one literal head to its own push and carry it through the
    /// fixed-arity generic invoke just emitted. Capturing at the head push is
    /// important: an earlier substitution in the first argument may mutate the
    /// command table before any nested `START_CMD` is reached. Expanded calls
    /// deliberately resolve after expansion, matching Tcl's distinct
    /// command-token timing.
    fn retain_entered_command(
        &mut self,
        body_start: usize,
        entered_binding: Option<tcl_runtime_api::CommandBindingIdentity>,
    ) {
        // Tcl's DONT_COMPILE_CMDS_INLINE / execution-trace path deliberately
        // resolves the command after substitution. Plain-dispatch bytecode is
        // that path in this compiler, so it must not carry an entered token.
        if self.plain_command_dispatch {
            return;
        }
        let Some(binding) = entered_binding else {
            return;
        };
        let end = self.fresh_label("entered_cmd_end");
        let Some(head) = self.instructions.get_mut(body_start) else {
            return;
        };
        debug_assert!(matches!(head.op, Op::PUSH1 | Op::PUSH4));
        head.entered_command = Some(EnteredCommandSite {
            binding,
            end: end.clone(),
        });
        self.place_label(&end);
    }

    /// Emit a generic command substitution as `push cmd; <args>; invokeStk`.
    pub fn emit_generic_cmd_subst(&mut self, cmd: &str, args: &[(String, bool)]) {
        self.emit_generic_cmd_subst_at((cmd, false), args, &[]);
    }

    /// [`Self::emit_generic_cmd_subst`] of the words as written: a braced
    /// command word is a name, whatever `$` or `[` it holds.
    pub(super) fn emit_generic_cmd_subst_words(&mut self, words: &[(String, bool)]) {
        if let Some(((cmd, braced), args)) = words.split_first() {
            self.emit_generic_cmd_subst_at((cmd, *braced), args, &[]);
        }
    }

    fn emit_generic_cmd_subst_at(
        &mut self,
        (cmd, braced): (&str, bool),
        args: &[(String, bool)],
        sites: &[Option<Span>],
    ) {
        let entered_binding = self.entered_command_surrogate(cmd, args);
        self.emit_generic_cmd_subst_with_binding((cmd, braced), args, entered_binding, sites);
    }

    /// Emit the generic-invoke body with an entered binding already selected
    /// by the registry hook dispatcher.
    ///
    /// This is distinct from [`Self::emit_generic_cmd_subst`]: a specialised
    /// emitter can discover that its precise argument shape needs the generic
    /// path only after registry resolution. Re-resolving here can substitute a
    /// stock command identity for the source command whose hook selected that
    /// emitter.
    fn emit_generic_cmd_subst_with_binding(
        &mut self,
        (cmd, cmd_braced): (&str, bool),
        args: &[(String, bool)],
        entered_binding: Option<tcl_runtime_api::CommandBindingIdentity>,
        sites: &[Option<Span>],
    ) {
        let body_start = self.instructions.len();
        let words: Vec<(&str, bool)> = args
            .iter()
            .map(|(arg, braced)| (arg.as_str(), *braced))
            .collect();
        let release_compiled = self.release_compiled(cmd, &words);
        let release_binding = self.release_invoke_binding(cmd, &words);
        // The command name itself may be a substitution (`$Verify($opt) ...`,
        // `[lookup] ...`), so it is emitted through the same per-word path as
        // the arguments rather than as a bare literal.
        self.emit_cmd_word(cmd, cmd_braced);
        for (arg, braced) in args {
            self.emit_cmd_word(arg, *braced);
        }
        let arg_count = bytecode_imm(1 + args.len());
        let op = if arg_count < 256 {
            Op::INVOKE_STK1
        } else {
            Op::INVOKE_STK4
        };
        let invoke = self.emit(op, vec![Operand::Imm(arg_count)]);
        if release_compiled.is_some()
            && let Some(&Some(site)) = sites.get(1 + self.release_script_index(cmd, &words))
        {
            self.instructions[invoke].nested_script_line = self.source_line(site);
        }
        self.instructions[invoke].release_compiled = release_compiled;
        self.instructions[invoke].release_binding = release_binding;
        // Resolve the literal head when it is pushed, before any argument word
        // can substitute, and keep it until this generic invoke.
        self.retain_entered_command(body_start, entered_binding);
    }

    fn emit_nested_command_word(
        &mut self,
        word: &str,
        tokens: Option<&CommandTokens>,
        site: Option<Span>,
    ) {
        let end = self.begin_nested_compiled_command(word);
        self.emit_inline_cmd_subst_with_tokens(word, tokens, site);
        if let Some(end) = end {
            self.place_label(&end);
        }
    }

    /// Emit one word of a generic command invocation (the command name or an
    /// argument): inline command substitutions, load `$`-variables (scalar,
    /// `${name}`, `$=`-braced scalar, or `$arr(idx)` array element), and
    /// otherwise push the literal (backslash-decoded).
    pub(crate) fn emit_cmd_word(&mut self, word: &str, braced: bool) {
        let place = self.enter_word(word, braced);
        self.emit_cmd_word_there(word, braced);
        self.leave_word(place);
    }

    fn emit_cmd_word_there(&mut self, word: &str, braced: bool) {
        if !braced && word.contains('\\') && !self.has_unescaped_subst(word) {
            // Decoded here, so the result is this word's value: substituted
            // again, a decoded `\{\}` would lose its braces.
            self.push_escaped_word(word);
        } else if !braced && is_pure_cmd_subst(word) {
            self.emit_nested_command_word(word, None, None);
        } else if !braced && word.starts_with('$') {
            if let Some(var_name) = parse_simple_var_ref(word, self.braced_var) {
                self.load_braced_var(var_name);
            } else {
                // Bare `$name` / `$name(idx)` — load the variable rather than
                // pushing the unsubstituted literal, when the whole word is one
                // reference by the shared owner. A namespace-qualified name
                // (`$::x`, `$ns::v`) counts as bare; a lone colon ends the
                // name, so `$action:` is `$action` then a literal `:`, not a
                // variable `action:`. Without the qualified case a `$::x` fell
                // through to `emit_value` → `push_lit("$::x")`, which the
                // runtime leaves unsubstituted (only `${…}` is a subst trigger).
                if tcl_lexer::whole_var_ref(word, self.word_config())
                    .is_some_and(|extent| !extent.braced)
                {
                    self.load_var(&word[1..]);
                } else {
                    // A leading `$` followed by more text (`$i.x`, `$a$b`) is an
                    // interpolated word, not a whole-variable reference: decompose
                    // it into its `$var` / literal parts and concatenate, so the
                    // variable is substituted. Pushing it raw left the inline
                    // command-substitution path (e.g. `set m [concat a "$i.x"]`)
                    // with the literal `$i.x`.
                    self.emit_value(word, true);
                }
            }
        } else if !braced && (word.contains('$') || word.contains('[')) {
            // Interpolated word with an *embedded* (non-leading) substitution
            // — e.g. an array-element reference `be(a:$a)` used as a command
            // argument, or `x$item`. The leading-`$` whole-reference forms are
            // handled above; here `emit_value` decomposes the word into its
            // literal / `$var` / `[cmd]` parts and concatenates them, so the
            // `$a` inside the key is substituted. Without this the word was
            // pushed raw and a nested `[set be(a:$a)]` read the literal element
            // `be(a:$a)` (set-1.26).
            self.emit_value(word, true);
        } else if braced {
            // A braced word is already de-braced here, so its content is the
            // finished value: push it verbatim or the VM's `subst_word` strips
            // a *second* brace layer — `proc p {} { set {{loc}} L ; return [set
            // {{loc}}] }` would read the local `loc` while the store created
            // `{loc}` (tclsh 8.6.14 / 9.0.4 return `L`).
            self.push_lit_verbatim(word);
        } else {
            // Not braced, and every substitution marker was routed above: this
            // word's text is already its value, so it goes out unsubstituted
            // for the same reason the braced arm does — see `push_word_value`.
            self.push_word_value(word);
        }
    }

    /// How many words of the statement being emitted wait on the stack, where
    /// only pushes and loads have built them; none otherwise.
    fn pending_words(&self) -> usize {
        self.instructions
            .get(self.statement_start..)
            .unwrap_or_default()
            .iter()
            .try_fold(0_usize, |depth, instruction| match instruction.op {
                Op::PUSH1 | Op::PUSH4 | Op::LOAD_SCALAR1 | Op::LOAD_SCALAR4 => Some(depth + 1),
                Op::LOAD_STK
                | Op::LOAD_SCALAR_STK
                | Op::LOAD_ARRAY1
                | Op::LOAD_ARRAY4
                | Op::START_CMD => Some(depth),
                Op::LOAD_ARRAY_STK => depth.checked_sub(1),
                _ => None,
            })
            .unwrap_or(0)
    }

    /// Emit the ordered words of one `{*}` invocation.
    ///
    /// The command head and argument tail deliberately share this loop: Tcl's
    /// expansion marker belongs to a *word position*, including position zero,
    /// and every position must finish its substitutions before that value is
    /// split as a list.  Callers supply words as `(text, braced, expanded)`;
    /// [`Self::emit_cmd_word`] remains the single value-emission path for both
    /// statement and command-substitution invocations.
    pub(crate) fn emit_expanded_words<'w>(
        &mut self,
        words: impl IntoIterator<Item = (&'w str, bool, bool)>,
        comment: &str,
    ) {
        let below = self.pending_words();
        self.emit_comment(Op::EXPAND_START, vec![], comment);
        for (index, (word, braced, expanded)) in words.into_iter().enumerate() {
            self.emit_cmd_word(word, braced);
            if expanded {
                self.emit(
                    Op::EXPAND_STKTOP,
                    vec![Operand::Imm(
                        i32::try_from(below + index + 1).expect("word count fits in i32"),
                    )],
                );
            }
        }
        self.emit_comment(Op::INVOKE_EXPANDED, vec![], comment);
    }

    /// Inline compile `[list {*}$a {*}$b]` as `load a; load b; listConcat`.
    ///
    /// Only matches the exact two-argument form — `[list {*}$x]` (one
    /// argument) and three-or-more-argument variants fall back to the
    /// generic path. The matched pattern is: `[list` followed by two
    /// `{*}$name` tokens separated by whitespace, closed by `]`.
    ///
    /// Returns `true` if the pattern matched and the bytecode was
    /// emitted.
    pub fn try_list_expand_concat(&mut self, value: &str) -> bool {
        if self.plain_command_dispatch || !self.vm_release().compiles_expanded_list_concat() {
            return false;
        }
        let Some(inner) = value
            .strip_prefix("[list")
            .and_then(|s| s.strip_suffix(']'))
        else {
            return false;
        };
        let config = self.lexer_config();
        let mut names: Vec<&str> = Vec::new();
        let mut call_args: Vec<&str> = Vec::new();
        for tok in inner.split_whitespace() {
            let Some(reference) = tok.strip_prefix("{*}") else {
                return false;
            };
            let Some(extent) = tcl_lexer::whole_var_ref(reference, config)
                .filter(|extent| !extent.braced && extent.index.is_none())
            else {
                return false;
            };
            let name = extent.name_in(reference);
            if name.is_empty() || name.contains(':') {
                return false;
            }
            names.push(name);
            call_args.push(tok);
        }
        if names.len() != 2 {
            return false;
        }
        let Some(binding) =
            self.trusted_inline_codegen_binding("list", &call_args, InlineCodegenHookId::List)
        else {
            return false;
        };
        self.require_command_binding(&binding);
        let start = self.instructions.len();
        self.load_var(names[0]);
        self.load_var(names[1]);
        self.emit(Op::LIST_CONCAT, vec![]);
        self.stamp_substitution_error_info(start, value, None, None);
        true
    }

    /// Inline compile `[list arg ... [break] ...]` or
    /// `[list arg ... [continue] ...]` when a loop-break/continue
    /// target is in scope.
    ///
    /// tclsh 9.0 compiles `break`/`continue` inside a `list` command
    /// substitution as an inline jump with stack cleanup: values
    /// pushed for earlier list arguments are popped, then a `jump4`
    /// goes to the loop target. The trailing `list N` and any outer
    /// command instructions become dead code that the bytecode layout
    /// still lays out.
    ///
    /// Returns `true` if the pattern matched and was emitted.
    pub fn try_inline_list_with_break_continue(&mut self, value: &str) -> bool {
        if self.plain_command_dispatch || !(value.starts_with("[list ") && value.ends_with(']')) {
            return false;
        }
        let parts = parse_cmd_parts(value, self.word_config());
        if parts.first().map(|(n, _)| n.as_str()) != Some("list") {
            return false;
        }
        let args = &parts[1..];
        let has_bc = args
            .iter()
            .any(|(a, _)| a == "[break]" || a == "[continue]");
        if !has_bc {
            return false;
        }

        let inline_break = self.break_target.is_some() && args.iter().any(|(a, _)| a == "[break]");
        let inline_continue =
            self.continue_target.is_some() && args.iter().any(|(a, _)| a == "[continue]");
        let arg_refs: Vec<&str> = args.iter().map(|(arg, _)| arg.as_str()).collect();
        let Some(list_binding) =
            self.trusted_inline_codegen_binding("list", &arg_refs, InlineCodegenHookId::List)
        else {
            return false;
        };
        let break_binding = if inline_break {
            let Some(binding) =
                self.trusted_inline_codegen_binding("break", &[], InlineCodegenHookId::Break)
            else {
                return false;
            };
            Some(binding)
        } else {
            None
        };
        let continue_binding = if inline_continue {
            let Some(binding) =
                self.trusted_inline_codegen_binding("continue", &[], InlineCodegenHookId::Continue)
            else {
                return false;
            };
            Some(binding)
        } else {
            None
        };
        self.require_command_binding(&list_binding);
        if let Some(binding) = &break_binding {
            self.require_command_binding(binding);
        }
        if let Some(binding) = &continue_binding {
            self.require_command_binding(binding);
        }

        let mut n_pushed: usize = 0;
        for (arg, _braced) in args {
            if arg == "[break]" && self.break_target.is_some() {
                let target = self.break_target.clone().unwrap();
                let end_label = self.fresh_label("cmd_end");
                self.emit(
                    Op::START_CMD,
                    vec![Operand::Label(end_label.clone()), Operand::Imm(1)],
                );
                self.cmd_index += 1;
                for _ in 0..n_pushed {
                    self.emit(Op::POP, vec![]);
                }
                self.emit_comment(Op::JUMP4, vec![Operand::Label(target)], "break");
                self.place_label(&end_label);
                n_pushed += 1; // dead-code placeholder
            } else if arg == "[continue]" && self.continue_target.is_some() {
                let target = self.continue_target.clone().unwrap();
                let end_label = self.fresh_label("cmd_end");
                self.emit(
                    Op::START_CMD,
                    vec![Operand::Label(end_label.clone()), Operand::Imm(1)],
                );
                self.cmd_index += 1;
                for _ in 0..n_pushed {
                    self.emit(Op::POP, vec![]);
                }
                self.emit_comment(Op::JUMP4, vec![Operand::Label(target)], "continue");
                self.place_label(&end_label);
                n_pushed += 1;
            } else {
                self.emit_value(arg, false);
                n_pushed += 1;
            }
        }
        let arg_count = i32::try_from(args.len()).unwrap_or(i32::MAX);
        self.emit(Op::LIST, vec![Operand::Imm(arg_count)]);
        true
    }

    /// Emit a value with full interpolation support.
    ///
    /// Extends the simplified `emit_value_interpolated` with command
    /// substitution inlining and `parse_subst_template` decomposition.
    pub fn emit_value(&mut self, value: &str, interpolate: bool) {
        // Variable reference: ${var} → load
        if let Some(var_name) = parse_simple_var_ref(value, self.braced_var) {
            self.load_braced_var(var_name);
            return;
        }
        // The `[list …]` / `[format …]` / `[dict create …]` folds and the two
        // `list` inlinings — one copy, shared with `emit_value_interpolated`.
        if self.try_emit_constant_fold(value) {
            return;
        }
        // Whole-word variable-index array element `$arr($idx)`: route through
        // `load_var` (base + substituted key). The runtime literal/`subst_word`
        // path cannot resolve a bare `$idx` inside the index, so this must be
        // decomposed at compile time into a `loadArray` (or `loadArrayStk`).
        if interpolate
            && value.starts_with('$')
            && value.ends_with(')')
            && let Some(parts) = parse_subst_template(value, self.word_config())
            && parts.len() == 1
            && let SubstPart::Var(name) = &parts[0]
            && split_array_ref(name).is_some()
        {
            self.load_var(name);
            return;
        }
        // Interpolated string: decompose $var and [cmd] parts
        if interpolate
            && (value.contains('$') || value.contains('['))
            && let Some(parts) = parse_subst_template(value, self.word_config())
            && parts.len() > 1
        {
            for part in &parts {
                match part {
                    // A decoded fragment is finished text, never source — see
                    // `push_word_value`, whose fragment rule this is.
                    SubstPart::Lit(text) => self.push_lit_exact(text),
                    SubstPart::EscapedLit(text) => self.push_escaped_word(text),
                    SubstPart::Cmd(cmd_text) => self.emit_cmd_subst_arg(cmd_text, false),
                    SubstPart::Var(name) => self.load_var(name),
                    SubstPart::BracedElement(name) => self.load_braced_var(name),
                }
            }
            self.emit(
                Op::STR_CONCAT1,
                vec![Operand::Imm(bytecode_imm(parts.len()))],
            );
            return;
        }
        // A whole-word command substitution compiles inline (on the explicit
        // stack) rather than via the runtime `subst_word` fallback, so a
        // `[yield]`/`[cmd]` inside it stays yieldable in a coroutine.
        if interpolate && self.try_emit_whole_cmd_subst(value) {
            return;
        }
        // A word whose markers are *escaped* is still source, not a value: the
        // escapes have to be decoded before anything is pushed, and deferring
        // it to the VM hands over backslashes that its compiled-word
        // convention reads as ordinary characters. The template parser decodes
        // each literal run, so `"\$\{x}"` becomes the four-character value
        // `${x}` rather than its six-character spelling. The twin of the same
        // arm in `emit_value_interpolated`.
        if crate::codegen::statements::has_escaped_subst_marker(value)
            && let Some(parts) = parse_subst_template(value, self.word_config())
        {
            for part in &parts {
                match part {
                    SubstPart::Lit(text) => self.push_lit_exact(text),
                    SubstPart::EscapedLit(text) => self.push_escaped_word(text),
                    SubstPart::Cmd(cmd_text) => self.emit_cmd_subst_arg(cmd_text, false),
                    SubstPart::Var(name) => self.load_var(name),
                    SubstPart::BracedElement(name) => self.load_braced_var(name),
                }
            }
            if parts.len() > 1 {
                self.emit(
                    Op::STR_CONCAT1,
                    vec![Operand::Imm(bytecode_imm(parts.len()))],
                );
            } else if parts.is_empty() {
                self.push_lit_exact("");
            }
            return;
        }
        // Default: the word's own text is its value — unsubstituted unless a
        // `${…}` / `[…]` the runtime still owns survived the arms above. The
        // twin of `emit_value_interpolated`'s default, and missed when that one
        // was fixed: this is the emitter a proc's `return` value goes through,
        // so `proc p {} { return "{abc}" }` answered `abc`.
        self.push_word_value(value);
    }

    /// Resolve the registry-stamped [`InlineCodegenHookId`] for a
    /// command-substitution head word, mirroring how
    /// `emitter::bytecoded::try_bytecoded` resolves statement-position
    /// hooks (`resolve_call`, so a subcommand-keyed hook such as
    /// `dict get` / `info exists` wins over the command level).
    ///
    /// The spec-name equality check keeps qualified spellings
    /// (`[::expr …]`) on the generic-invoke path: `CommandRegistry::get`
    /// resolves a leading `::` to the bare spec, but the dispatch keys on the
    /// raw head word, and the emitted bytecode must not change under the
    /// registry-driven dispatch.
    pub(crate) fn inline_cmd_subst_hook(
        &mut self,
        cmd: &str,
        args: &[(String, bool)],
    ) -> Option<InlineCodegenHookId> {
        self.inline_cmd_subst_resolution(cmd, args)
            .map(|(hook, _binding)| hook)
    }

    /// Read a registry hook without retaining a command-binding dependency.
    ///
    /// This only gates a later source-form decision. The caller that actually
    /// emits a specialised opcode must enter through
    /// [`Self::inline_cmd_subst_resolution`] and retain its binding there.
    pub(crate) fn inline_cmd_subst_hook_candidate(
        &self,
        cmd: &str,
        args: &[(String, bool)],
    ) -> Option<InlineCodegenHookId> {
        let arg_refs: Vec<&str> = args.iter().map(|(arg, _)| arg.as_str()).collect();
        self.inline_codegen_resolution(cmd, &arg_refs)
            .map(|(hook, _)| hook)
    }

    /// `args` with the subcommand word of `cmd`, an ensemble, spelt as the
    /// subcommand it selects in the emulated release: an ensemble compiles a
    /// unique prefix as the subcommand itself (`TclCompileEnsemble`). `None`
    /// where the word is not literal or selects no one subcommand, which
    /// leaves the command to run.
    fn canonical_subcommand_args(
        &self,
        cmd: &str,
        args: &[(String, bool)],
    ) -> Option<Vec<(String, bool)>> {
        let ((word, braced), rest) = args.split_first()?;
        if tcl_syntax::naming::word_is_dynamic(word, *braced) {
            return None;
        }
        let arg_refs: Vec<&str> = args.iter().map(|(a, _)| a.as_str()).collect();
        let resolved =
            self.registry
                .resolve_call(cmd, &arg_refs, self.registry.own_surface_query())?;
        if resolved.spec.subcommands.is_empty() {
            return Some(args.to_vec());
        }
        let sub = resolved.sub.or_else(|| {
            resolved
                .spec
                .resolve_subcommand_for_dialect(word, self.registry.own_surface_query())
        })?;
        Some(
            std::iter::once((sub.name.to_owned(), true))
                .chain(rest.iter().cloned())
                .collect(),
        )
    }

    /// Resolve and retain the hook together with the exact entered command
    /// identity selected for this source invocation.
    fn inline_cmd_subst_resolution(
        &mut self,
        cmd: &str,
        args: &[(String, bool)],
    ) -> Option<(InlineCodegenHookId, tcl_runtime_api::CommandBindingIdentity)> {
        let arg_refs: Vec<&str> = args.iter().map(|(a, _)| a.as_str()).collect();
        let (hook, site) = self.inline_codegen_resolution(cmd, &arg_refs)?;
        let shape = self.invocation_shape(&arg_refs, |index| args[index].1);
        self.require_site_binding(&site, &shape);
        Some((hook, site.binding))
    }

    /// Resolve and retain one registry-described inline specialisation.
    ///
    /// All inline contexts use this owner: ordinary command substitutions,
    /// catch/try bodies, and structured try emitters. A specialised emitter
    /// therefore cannot consume a command head without also retaining the
    /// source spelling and canonical implementation it assumed.
    pub(crate) fn inline_codegen_hook(
        &mut self,
        cmd: &str,
        args: &[&str],
    ) -> Option<InlineCodegenHookId> {
        let (hook, site) = self.inline_codegen_resolution(cmd, args)?;
        self.require_site_binding(&site, &self.invocation_shape(args, |_| false));
        Some(hook)
    }

    /// Resolve the hook and live command identity assumed by an inline
    /// specialisation. Emitters which retain an entered token use the same
    /// registry decision as the ordinary hook dispatcher.
    fn inline_codegen_resolution(
        &self,
        cmd: &str,
        args: &[&str],
    ) -> Option<(InlineCodegenHookId, super::SiteBinding)> {
        if self.plain_command_dispatch {
            return None;
        }
        // Whole-unit mutation discovery is deliberately not an admission
        // decision here: a later proc body may mutate this name only after the
        // current invocation has entered it. Retain the typed binding below;
        // the VM validates it at each actual execution boundary and recompiles
        // stale future invocations through plain dispatch.
        // The registry's own point — see `emitter::bytecoded::try_bytecoded`.
        let resolved = self
            .registry
            .resolve_call(cmd, args, self.registry.own_surface_query())?;
        if !names_builtin(cmd, resolved.spec.name) {
            return None;
        }
        let hook = resolved.inline_codegen_hook?;
        if self.release_invokes_builtin(
            resolved.spec.name,
            resolved.sub.map(|sub| sub.name),
            args.len(),
        ) {
            return None;
        }
        if hook == InlineCodegenHookId::InfoExists && !self.vm_release().compiles_info_exists() {
            return None;
        }
        // As `registry_codegen_hook`: the `alias_of` target's identity, and
        // the claim behind it, where the hook is the target's own; the
        // command's own name otherwise.
        let site = self.stamped_binding(
            cmd,
            args,
            &resolved,
            tcl_registry::codegen_stamp::CodegenStamp::InlineCodegen(hook),
        );
        Some((hook, site))
    }

    /// Preserve source-proven local-name semantics before value-position
    /// specialisation. Returns whether it emitted the conservative fallback.
    fn emit_dynamic_local_introspection(
        &mut self,
        tokens: Option<&CommandTokens>,
        parts: &mut [(String, bool)],
    ) -> bool {
        let source_local_name =
            nested_local_name_value(tokens, parts, 1, self.escapes, self.word_rules);
        let source_hook = self.inline_cmd_subst_hook_candidate(&parts[0].0, &parts[1..]);
        let source_is_local_introspection = match source_hook {
            Some(InlineCodegenHookId::InfoExists) => parts.len() == 3,
            Some(InlineCodegenHookId::Array) => parts.len() == 3 && parts[1].0 == "exists",
            _ => false,
        };
        if !source_is_local_introspection {
            return false;
        }
        match source_local_name {
            NestedLocalName::Direct(name) => {
                parts[2] = (name, true);
                false
            }
            // The specialised emitters place their final name value on the
            // stack verbatim. Without an aligned source word that proves the
            // value is already final, that would suppress a live `$` or
            // command substitution (notably a Return value, whose
            // compatibility path retains no CommandTokens).
            NestedLocalName::Stack | NestedLocalName::Unavailable => {
                self.used_inline_cmd_subst = false;
                self.emit_generic_cmd_subst_words(parts);
                true
            }
        }
    }

    /// Resolve one fully-consuming inline specialisation whose source name
    /// must also remain untouched throughout this compilation unit.
    ///
    /// Unlike entered-token emitters, the list-concat and inline loop-control
    /// paths below have no ordinary invocation left to redispatch. They need
    /// both the whole-unit trust fact and the active registry's typed hook;
    /// the returned binding is the exact dependency their bytecode consumes.
    fn trusted_inline_codegen_binding(
        &self,
        command: &str,
        args: &[&str],
        expected: InlineCodegenHookId,
    ) -> Option<tcl_runtime_api::CommandBindingIdentity> {
        if !self.trusts_builtin(command) {
            return None;
        }
        let (hook, site) = self.inline_codegen_resolution(command, args)?;
        // These callers name shipped commands, whose bindings carry no
        // pack claim; one that did would need it recorded, so it declines.
        (hook == expected && site.claim.is_none()).then_some(site.binding)
    }

    /// Try an inline emitter whose registry hook is also valid for an ordinary
    /// command statement.
    ///
    /// Inline hooks normally produce one stack value for a command
    /// substitution. String's `INVOKE_REPLACE` forms have the same argument
    /// substitution and command-entry semantics in statement position, so
    /// reuse their single applicability guard without the nested-substitution
    /// `START_CMD`, then discard the result just as the generic statement
    /// invoke does. Hook selection and the retained command identity still
    /// come from the active registry/profile; this bridge contains no command
    /// identity lookup.
    pub(crate) fn try_inline_statement_codegen(
        &mut self,
        cmd: &str,
        args: &[String],
        tokens: Option<&CommandTokens>,
    ) -> bool {
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let Some((hook, site)) = self.inline_codegen_resolution(cmd, &arg_refs) else {
            return false;
        };
        let mut inline_args: Vec<(String, bool)> = args
            .iter()
            .enumerate()
            .map(|(i, arg)| {
                (
                    arg.clone(),
                    self.cmd_arg_braced.get(i).copied().unwrap_or(false),
                )
            })
            .collect();

        let local_name = source_direct_local_name_value(tokens, 1, self.escapes, self.word_rules);

        // These hooks are also valid for a complete command statement. The
        // statement dispatch checks the source-word facts, then reuses the
        // value emitter's local opcode sequence instead of recognising command
        // names itself. The result is discarded just as a normal statement
        // invoke would discard it.
        match hook {
            InlineCodegenHookId::List
                if !inline_args.is_empty()
                    && (self.compiles_locals()
                        || self.vm_release().compiles_list_outside_procedure()) =>
            {
                self.emit_inline_list(&inline_args, tokens);
            }
            InlineCodegenHookId::Lindex if inline_args.len() >= 2 => {
                self.emit_inline_lindex(&inline_args, tokens);
            }
            InlineCodegenHookId::InfoExists if inline_args.len() == 2 && local_name.is_some() => {
                inline_args[1] = (local_name.expect("guard proved a source local name"), true);
                self.emit_inline_info_exists(&inline_args);
            }
            InlineCodegenHookId::Array
                if inline_args.len() == 2
                    && inline_args[0].0 == "exists"
                    && local_name.is_some() =>
            {
                inline_args[1] = (local_name.expect("guard proved a source local name"), true);
                self.emit_inline_array(&inline_args);
            }
            InlineCodegenHookId::String => {
                let previous_inline = self.used_inline_cmd_subst;
                let Some(canonical) = self.canonical_subcommand_args(cmd, &inline_args) else {
                    return false;
                };
                if !self.try_emit_inline_string_invoke_replace(
                    previous_inline,
                    cmd,
                    &site.binding,
                    &canonical,
                    false,
                ) && !self.try_emit_compiled_index_command(cmd, &inline_args)
                {
                    return false;
                }
            }
            InlineCodegenHookId::Regexp if self.try_emit_compiled_regexp(&inline_args) => {}
            InlineCodegenHookId::Try => {
                let text = self.command_span_text();
                if !self.emit_try_inline(cmd, &text, &inline_args) {
                    return false;
                }
            }
            hook if self.try_emit_string_subcommand(hook, &inline_args) => {}
            InlineCodegenHookId::Lreplace
                if self.try_emit_compiled_index_command(cmd, &inline_args) => {}
            _ => return false,
        }
        self.emit(Op::POP, vec![]);
        self.seen_generic_invoke = true;
        let shape = self.invocation_shape(args, |index| {
            self.cmd_arg_braced.get(index).copied().unwrap_or(false)
        });
        self.require_site_binding(&site, &shape);
        true
    }

    /// Inline-compile a `[cmd arg ...]` command substitution.
    ///
    /// Handles `[expr {...}]` specially by parsing and inlining the
    /// expression body. Other commands are compiled as
    /// `push cmd; <args>; invokeStk1 N`.
    ///
    /// Multi-command scripts (containing `;` or newlines outside
    /// quotes/braces) fall back to runtime `EVAL_STK`.
    ///
    /// Which commands get a specialised inline emitter is registry
    /// data, not compiler code: the dispatch resolves the head word
    /// via [`Self::inline_cmd_subst_hook`] and matches the returned
    /// [`InlineCodegenHookId`]. The compiler keeps the per-variant
    /// emitters and their applicability guards (arity / shape /
    /// proc-context); a call whose guard fails — or whose hook this
    /// value-position dispatcher does not specialise (e.g.
    /// `Return` / `Break`, which only the catch-body dispatcher in
    /// `control_flow` emits inline) — falls back to the generic
    /// invoke.
    pub fn emit_inline_cmd_subst(&mut self, text: &str) {
        self.emit_inline_cmd_subst_with_tokens(text, None, None);
    }

    /// [`Self::emit_inline_cmd_subst`] of a substitution written at `site`.
    pub(crate) fn emit_inline_cmd_subst_at(&mut self, text: &str, site: Option<Span>) {
        self.emit_inline_cmd_subst_with_tokens(text, None, site);
    }

    /// Emit one command substitution using an aligned canonical word snapshot
    /// when its enclosing value preserved one.
    ///
    /// The compatibility parser continues to own value emission.  The source
    /// snapshot only decides whether `info exists` / `array exists` can claim a
    /// local-name slot; it never reconstructs command arguments from text.
    pub fn emit_inline_cmd_subst_with_tokens(
        &mut self,
        text: &str,
        tokens: Option<&CommandTokens>,
        site: Option<Span>,
    ) {
        let start = self.instructions.len();
        self.emit_inline_cmd_subst_with_tokens_unstamped(text, tokens, site);
        if has_command_separator(text, self.word_config()) {
            self.stamp_substitution_script(start);
        } else {
            self.stamp_substitution_error_info(start, text, tokens, site);
        }
    }

    /// [`Self::emit_inline_cmd_subst`] of a whole-word condition operand. The
    /// operand is a slice of the condition as written, so its own words are
    /// the source words the local-name rules read; they carry no document
    /// offsets, so without a `site` the error-info line is estimated from the
    /// statement.
    pub(crate) fn emit_condition_cmd_subst(&mut self, text: &str, site: Option<Span>) {
        let tokens = crate::word_subst::nested_command_words(
            text,
            &crate::ir::SourceSite::opaque(Span::new(0, 0)),
            self.lexer_config(),
        )
        .ok();
        let start = self.instructions.len();
        self.emit_inline_cmd_subst_with_tokens_unstamped(text, tokens.as_ref(), site);
        self.stamp_substitution_error_info(start, text, None, site);
    }

    /// The words of the substituted script `text`, and whether a `{*}` of a
    /// literal word was expanded as the parser expands it; `None` once a
    /// run-time expansion has been emitted as the expanded generic form.
    fn cmd_subst_parts(&mut self, text: &str) -> Option<(Vec<(String, bool)>, bool)> {
        if self.recognises_expand_syntax() && text.contains("{*}") {
            let expand_parts = parse_cmd_parts_expand(text, self.word_config());
            if expand_parts.iter().any(|(_, _, expand)| *expand) {
                let words = expand_parts
                    .iter()
                    .map(|(word, braced, expand)| (word.as_str(), *braced, *expand));
                if let Some(expanded) = parse_time_expansion(words) {
                    return Some((expanded, true));
                }
                self.emit_expanded_cmd_subst(&expand_parts);
                return None;
            }
        }
        Some((parse_cmd_parts(text, self.word_config()), false))
    }

    /// An inline `[expr word]`. A simple word is the expression and compiles
    /// inline; a word with substitutions is substituted first and its value
    /// parsed at run time (`TclCompileExprWords`): `expr $x` evaluates a
    /// `[cmd]` inside `x`'s value, and `\"` reaches `expr` as `"`.
    fn emit_inline_expr(&mut self, word: &(String, bool)) {
        if !lone_spelled_expression(std::slice::from_ref(word)) {
            self.emit_cmd_subst_arg(&word.0, word.1);
            self.emit(Op::EXPR_STK, vec![]);
            return;
        }
        // Re-parsed under the compile's own dialect, exactly as the lowering
        // pass parses a statement-position `expr` — parsing it dialect-blind
        // here would leave a dialect-only operator (`$x contains "a"`)
        // unrecognised and push it as a raw string.
        let node = self.parse_result_expr(&word.0);
        if !self.emit_compiled_expr(&node) {
            self.emit(Op::TRY_CVT_TO_NUMERIC, vec![]);
        }
    }

    /// Emit a braced expression as `TclCompileExprCmd` compiles it: an
    /// operation that must fail compiles to the error it raises, raised where
    /// the command runs (`TclCompileSyntaxError`: `push message; push
    /// options; syntax`), a fold failure, so `errorInfo` already holds the
    /// message when the command is logged. A release that does not fold
    /// (8.4) and a statement evaluated directly run the operation instead.
    /// True when the value needs no `tryCvtToNumeric`.
    pub(super) fn emit_compiled_expr(&mut self, node: &crate::expr_ast::ExprNode) -> bool {
        if self.vm_release().raises_folded_expr_errors()
            && !self.in_direct_statement()
            && let Some((message, options)) = super::control_flow::detect_const_expr_error(node)
        {
            self.push_lit(&message);
            self.push_lit(&options);
            let syntax = self.emit(Op::SYNTAX, vec![Operand::Imm(1), Operand::Imm(0)]);
            self.instructions[syntax].error_origin = tcl_bytecode::ErrorOrigin::ConstantFold;
            return true;
        }
        self.emit_expr(node)
    }

    /// A substitution of several commands, evaluated as a script of its own
    /// whose lines count from where its `[` is.
    fn emit_cmd_subst_script(&mut self, text: &str, site: Option<Span>) {
        let inner = if is_pure_cmd_subst(text) {
            &text[1..text.len() - 1]
        } else {
            text
        };
        // Not a braced word: a quoted `{` in the script need not balance.
        self.intern_substituted_locals(inner);
        self.push_lit_exact(inner);
        let eval = self.emit(Op::EVAL_STK, vec![]);
        self.instructions[eval].nested_script_line = site.map_or_else(
            || self.statement_line_of(text).unwrap_or(0),
            |site| self.source_line(site),
        );
    }

    /// The one-word `set` as a load (`TclCompileSetCmd`), for a name known at
    /// compile time.
    fn try_inline_set_load(&mut self, args: &[(String, bool)]) -> bool {
        let [(name, braced)] = args else {
            return false;
        };
        if self.in_direct_command()
            || name.contains('\\')
            || tcl_syntax::naming::word_is_dynamic(name, *braced)
        {
            return false;
        }
        if self.has_unescaped_subst(name) {
            let Some(target) = self.local_store_target(name, *braced) else {
                return false;
            };
            self.load_target(&target);
        } else {
            self.load_var(name);
        }
        self.used_inline_cmd_subst = true;
        true
    }

    fn emit_inline_cmd_subst_with_tokens_unstamped(
        &mut self,
        text: &str,
        tokens: Option<&CommandTokens>,
        site: Option<Span>,
    ) {
        // Multi-command scripts (a `;`/newline separator outside quotes/braces)
        // fall back to runtime eval — checked *before* the `{*}` form below so a
        // body that has both (`[set y 1; list {*}$a]`) runs as two commands
        // rather than being mis-parsed as one expanded command.
        if has_command_separator(text, self.word_config()) {
            self.emit_cmd_subst_script(text, site);
            return;
        }
        let Some((mut parts, expanded)) = self.cmd_subst_parts(text) else {
            return;
        };
        let tokens = if expanded { None } else { tokens };
        let sites = word_sites(tokens, &parts);
        if parts.is_empty() {
            self.push_lit("");
            return;
        }

        if self.emit_dynamic_local_introspection(tokens, &mut parts) {
            return;
        }
        let cmd = &parts[0].0;
        let args = &parts[1..];

        // Registry-driven dispatch: the hook ID names the emitter, the
        // guards are each emitter's applicability conditions. A
        // subcommand-keyed hook (`InfoExists`, `DictGet`) only resolves
        // when the subcommand word matched exactly, so those arms need
        // no re-check of the subcommand text.
        match self.inline_cmd_subst_resolution(cmd, args) {
            Some((InlineCodegenHookId::Expr, _)) if args.len() == 1 => {
                self.emit_inline_expr(&args[0]);
            }
            Some((InlineCodegenHookId::Incr, _)) if (1..=2).contains(&args.len()) => {
                self.emit_inline_incr(args, sites.get(1).copied().flatten());
            }
            Some((InlineCodegenHookId::InfoExists, _)) if args.len() == 2 => {
                self.emit_inline_info_exists(args);
            }
            Some((InlineCodegenHookId::Set, _)) if self.try_inline_set_load(args) => {}
            Some((InlineCodegenHookId::String, binding)) if args.len() >= 2 => {
                if let Some(canonical) = self.canonical_subcommand_args(cmd, args) {
                    self.emit_inline_string(cmd, &binding, &canonical);
                } else {
                    self.used_inline_cmd_subst = false;
                    self.emit_generic_cmd_subst(cmd, args);
                }
            }
            Some((InlineCodegenHookId::Lindex, _)) if args.len() >= 2 => {
                self.emit_inline_lindex(args, None);
            }
            Some((InlineCodegenHookId::Lrange, _)) if args.len() == 3 => {
                self.emit_inline_lrange(args);
            }
            Some((InlineCodegenHookId::Lreplace, _)) if args.len() >= 3 => {
                self.emit_inline_lreplace(args);
            }
            Some((InlineCodegenHookId::Linsert, _)) if args.len() >= 2 => {
                self.emit_inline_linsert(args);
            }
            Some((InlineCodegenHookId::Regexp, _)) if args.len() >= 2 => {
                self.emit_inline_regexp(args);
            }
            Some((hook, _)) if self.try_emit_string_subcommand(hook, args) => {}
            Some((InlineCodegenHookId::StringIs, binding)) if args.len() >= 3 => {
                self.emit_string_is_generic(cmd, &binding, &args[1..]);
            }
            Some((InlineCodegenHookId::List, _)) if !args.is_empty() && !text.contains("{*}") => {
                self.emit_inline_list(
                    args,
                    tokens.filter(|tokens| {
                        tokens.spells(parts.iter().map(|(word, _)| word.as_str()))
                    }),
                );
            }
            Some((InlineCodegenHookId::Array, _)) if args.len() >= 2 => {
                self.emit_inline_array(args);
            }
            Some((InlineCodegenHookId::DictGet, _)) if args.len() >= 3 => {
                self.emit_inline_dict_get(args);
            }
            Some((InlineCodegenHookId::Catch, _))
                if self.compiles_locals()
                    && self.release_admits_arity(cmd, args.len())
                    && Self::catch_inline_args_are_static(args) =>
            {
                self.used_inline_cmd_subst = true;
                let body_text = &args[0].0;
                let result_var = args.get(1).map(|(s, _)| s.as_str());
                let options_var = args.get(2).map(|(s, _)| s.as_str());
                self.emit_catch_inline(body_text, result_var, options_var);
            }
            Some((InlineCodegenHookId::Try, _)) if self.emit_try_inline(cmd, text, args) => {
                self.used_inline_cmd_subst = true;
            }
            _ if self.emit_inline_element_unset(cmd, args) => {}
            _ => {
                self.used_inline_cmd_subst = false;
                self.emit_generic_cmd_subst_at((cmd, parts[0].1), args, &sites);
            }
        }
    }

    /// An inline `[unset a(k)]`, compiled from 9.0, whose bytecode names the
    /// array and the key apart to a trace callback.
    fn emit_inline_element_unset(&mut self, cmd: &str, args: &[(String, bool)]) -> bool {
        if self.vm_release() < tcl_dialect::TclVersion::V9_0
            || !args.iter().any(|(word, _)| word.ends_with(')'))
        {
            return false;
        }
        let words: Vec<String> = args.iter().map(|(word, _)| word.clone()).collect();
        let refs: Vec<&str> = words.iter().map(String::as_str).collect();
        let hook = self
            .registry
            .resolve_call(cmd, &refs, self.registry.own_surface_query())
            .and_then(|resolved| resolved.codegen_hook);
        if hook != Some(tcl_registry::hooks::CodegenHookId::Unset) {
            return false;
        }
        let braced = args.iter().map(|&(_, braced)| braced).collect();
        let outer = std::mem::replace(&mut self.cmd_arg_braced, braced);
        let mut used_generic_invoke = false;
        // A name to build whole at run time takes the generic invoke.
        let divided = args.iter().enumerate().all(|(index, (word, braced))| {
            *braced
                || !self.has_unescaped_subst(word)
                || super::emitter::bytecoded::literal_element(self, index, word).is_some()
        });
        let emitted = divided
            && super::emitter::bytecoded::try_bytecoded(
                self,
                cmd,
                &words,
                &mut used_generic_invoke,
            );
        self.cmd_arg_braced = outer;
        if emitted {
            // The statement form discards the result this one yields.
            let discard = self.instructions.pop();
            debug_assert!(discard.is_some_and(|instr| instr.op == Op::POP));
            self.used_inline_cmd_subst = true;
        }
        emitted
    }

    /// Emit a `{*}`-expanded command substitution in value position:
    /// `expandStart`, each word (an expanded word followed by `expandStkTop N`
    /// where N is the running word count), then `invokeExpanded` — leaving the
    /// result on the stack. Mirrors [`Self::emit_expanded_call`] without the
    /// trailing `pop`.
    pub(super) fn emit_expanded_cmd_subst(&mut self, parts: &[(String, bool, bool)]) {
        self.used_inline_cmd_subst = true;
        self.emit_expanded_words(
            parts
                .iter()
                .map(|(word, braced, expanded)| (word.as_str(), *braced, *expanded)),
            "(expanded)",
        );
    }

    // Private inline helpers for emit_inline_cmd_subst.

    fn emit_inline_incr(&mut self, args: &[(String, bool)], name_site: Option<Span>) {
        let (var_name, braced) = &args[0];
        if let Some(target) = self.local_store_target(var_name, *braced) {
            match args.get(1) {
                Some((amount, braced)) if self.parse_int_operand(amount).is_none() => {
                    let (var, op) = match split_array_ref(&target.name) {
                        Some((base, _)) => {
                            self.push_var_ref(&target.name, target.key_is_literal);
                            (base, Op::INCR_ARRAY1)
                        }
                        None => (target.name.as_str(), Op::INCR_SCALAR1),
                    };
                    self.emit_cmd_subst_arg(amount, *braced);
                    let slot = bytecode_imm(self.lvt.intern(var));
                    self.emit_comment(op, vec![Operand::Imm(slot)], &format!("var \"{var}\""));
                }
                amount => self.emit_incr(
                    &target.name,
                    target.key_is_literal,
                    amount.map(|(text, _)| text.as_str()),
                    false,
                ),
            }
        } else {
            // A computed name may select a scalar or an array element. The
            // stack opcode resolves the cell from the evaluated word.
            self.emit_cmd_subst_arg_at(var_name, *braced, name_site);
            if args.len() == 1 {
                self.emit(Op::INCR_STK_IMM, vec![Operand::Imm(1)]);
            } else {
                let amt_str = &args[1].0;
                // `INCR_STK_IMM` carries a 1-byte signed operand, so it
                // must be range-checked exactly like the proc-local
                // `INCR_SCALAR1_IMM` branch above. Without the check,
                // `[incr ::g 200]` overflowed the operand, and an amount
                // outside `i32` (e.g. `3000000000`) fell through to a
                // `load_var` of a variable *named* after the number — a
                // phantom-variable read. Parse as `i64` and fall back to the
                // full `INCR_STK` for anything outside the 1-byte range.
                if let Some(amt) = self.parse_int_operand(amt_str) {
                    if super::values::INCR_IMMEDIATES.contains(&amt) {
                        self.emit(
                            Op::INCR_STK_IMM,
                            vec![Operand::Imm(
                                i32::try_from(amt)
                                    .expect("incr literal fits in i32 after range check"),
                            )],
                        );
                    } else {
                        self.push_lit(amt_str);
                        self.emit(Op::INCR_STK, vec![]);
                    }
                } else {
                    self.emit_cmd_subst_arg(amt_str, args[1].1);
                    self.emit(Op::INCR_STK, vec![]);
                }
            }
        }
    }

    fn emit_inline_info_exists(&mut self, args: &[(String, bool)]) {
        self.used_inline_cmd_subst = true;
        let (word, braced) = &args[1];
        let Some(target) = self.local_store_target(word, *braced) else {
            self.emit_cmd_subst_arg(word, *braced);
            self.emit(Op::EXIST_STK, vec![]);
            return;
        };
        if let Some((base, _)) = split_array_ref(&target.name) {
            // `TclCompileInfoExistsCmd` names the array's compiled local and
            // pushes the key.
            let slot = bytecode_imm(self.lvt.intern(base));
            self.push_var_ref(&target.name, target.key_is_literal);
            self.emit_comment(
                Op::EXIST_ARRAY,
                vec![Operand::Imm(slot)],
                &format!("var \"{base}\""),
            );
        } else {
            let slot = bytecode_imm(self.lvt.intern(&target.name));
            self.emit_comment(
                Op::EXIST_SCALAR,
                vec![Operand::Imm(slot)],
                &format!("var \"{}\"", target.name),
            );
            self.emit(Op::NOP, vec![]);
        }
    }

    /// Emit the `string equal {-nocase}? a b` / `string compare
    /// {-nocase|-length}? ...` forms via `INVOKE_REPLACE` against
    /// the FQN sub-emitter.  `flag_args` is the per-form prefix
    /// pushed before the operand args.  `total_argc` is the total
    /// argument count including the operand args; helper computes
    /// `INVOKE_REPLACE 0 1` operands as `(total_argc, 2)`.
    fn emit_inline_string_invoke_replace(
        &mut self,
        prev_inline: bool,
        entered: (&str, &tcl_runtime_api::CommandBindingIdentity),
        wrap_start_command: bool,
        target_subcmd: &str,
        flag_args: &[&str],
        operand_args: &[(String, bool)],
    ) {
        let (entered_command, entered_binding) = entered;
        self.used_inline_cmd_subst = prev_inline;
        let sc_end = wrap_start_command.then(|| {
            let label = self.fresh_label("subcmd_end");
            self.emit_comment(
                Op::START_CMD,
                vec![Operand::Label(label.clone()), Operand::Imm(1)],
                "",
            );
            label
        });
        let body_start = self.instructions.len();
        self.push_lit(entered_command);
        self.push_lit(target_subcmd);
        for f in flag_args {
            self.push_lit(f);
        }
        for (a, b) in operand_args {
            self.emit_cmd_subst_arg(a, *b);
        }
        self.push_lit(&format!("::tcl::string::{target_subcmd}"));
        let argc = bytecode_imm(2 + flag_args.len() + operand_args.len());
        self.emit(
            Op::INVOKE_REPLACE,
            vec![Operand::Imm(argc), Operand::Imm(2)],
        );
        if let Some(sc_end) = sc_end {
            self.place_label(&sc_end);
        }
        self.retain_entered_command(body_start, Some(entered_binding.clone()));
        self.seen_generic_invoke = true;
    }

    /// Emit `string range` whose indices are both literal words as
    /// `STR_RANGE_IMM`, as C compiles it in value and statement position
    /// alike, so a literal index reads as the release compiles it.
    fn try_emit_string_range_imm(&mut self, sargs: &[(String, bool)]) -> bool {
        let [string, first, last] = sargs else {
            return false;
        };
        let (Some(first), Some(last)) = (
            self.literal_index_imm(&first.0),
            self.literal_index_imm(&last.0),
        ) else {
            return false;
        };
        self.emit_cmd_subst_arg(&string.0, string.1);
        self.emit(
            Op::STR_RANGE_IMM,
            vec![Operand::Imm(first), Operand::Imm(last)],
        );
        true
    }

    /// Emit one of String's option-bearing `INVOKE_REPLACE` shapes.
    ///
    /// Both value and statement position call this one guard. The registry
    /// selects `InlineCodegenHookId::String`; this hook-owned dispatcher then
    /// selects the exact subcommand/option shape the opcode can represent.
    fn try_emit_inline_string_invoke_replace(
        &mut self,
        prev_inline: bool,
        entered_command: &str,
        entered_binding: &tcl_runtime_api::CommandBindingIdentity,
        args: &[(String, bool)],
        wrap_start_command: bool,
    ) -> bool {
        if !self.vm_release().has_invoke_replace() {
            return false;
        }
        let Some(((subcmd, _), sargs)) = args.split_first() else {
            return false;
        };
        match subcmd.as_str() {
            "equal" if sargs.len() == 3 && sargs[0].0 == "-nocase" => {
                self.emit_inline_string_invoke_replace(
                    prev_inline,
                    (entered_command, entered_binding),
                    wrap_start_command,
                    "equal",
                    &["-nocase"],
                    &sargs[1..],
                );
                true
            }
            "compare" if sargs.len() == 3 && sargs[0].0 == "-nocase" => {
                self.emit_inline_string_invoke_replace(
                    prev_inline,
                    (entered_command, entered_binding),
                    wrap_start_command,
                    "compare",
                    &["-nocase"],
                    &sargs[1..],
                );
                true
            }
            "compare" if sargs.len() == 4 && sargs[0].0 == "-length" => {
                self.emit_inline_string_invoke_replace(
                    prev_inline,
                    (entered_command, entered_binding),
                    wrap_start_command,
                    "compare",
                    &["-length"],
                    &sargs[1..],
                );
                true
            }
            _ => false,
        }
    }

    /// Emit a 2-arg `string equal a b` / `string compare a b` —
    /// shares the `is_proc ? no-START_CMD : with-START_CMD-wrap`
    /// scaffold.  `op` is the resulting bytecode opcode.
    fn emit_inline_string_2arg_op(&mut self, prev_inline: bool, sargs: &[(String, bool)], op: Op) {
        let sc_end = if self.is_proc {
            None
        } else {
            self.used_inline_cmd_subst = prev_inline;
            let label = self.fresh_label("subcmd_end");
            self.emit_comment(
                Op::START_CMD,
                vec![Operand::Label(label.clone()), Operand::Imm(1)],
                "",
            );
            Some(label)
        };
        self.emit_cmd_subst_arg(&sargs[0].0, sargs[0].1);
        self.emit_cmd_subst_arg(&sargs[1].0, sargs[1].1);
        self.emit(op, vec![]);
        if let Some(label) = sc_end {
            self.place_label(&label);
        }
    }

    /// Fall-through path: invoke `entered_command` with the subcommand it
    /// resolved to and its words, via `INVOKE_STK1`/`STK4`. The ensemble's
    /// implementation commands (`::tcl::string::<subcmd>`) are not every
    /// release's, so the command itself runs the subcommand.
    fn emit_inline_string_command_invoke(
        &mut self,
        prev_inline: bool,
        entered_command: &str,
        subcmd: &str,
        sargs: &[(String, bool)],
    ) {
        self.used_inline_cmd_subst = prev_inline;
        let sc_end = self.fresh_label("subcmd_end");
        self.emit_comment(
            Op::START_CMD,
            vec![Operand::Label(sc_end.clone()), Operand::Imm(1)],
            "",
        );
        self.push_lit(entered_command);
        self.push_lit(subcmd);
        for (a, b) in sargs {
            self.emit_cmd_subst_arg(a, *b);
        }
        let argc = bytecode_imm(2 + sargs.len());
        let invoke_op = if argc < 256 {
            Op::INVOKE_STK1
        } else {
            Op::INVOKE_STK4
        };
        self.emit(invoke_op, vec![Operand::Imm(argc)]);
        self.place_label(&sc_end);
        self.seen_generic_invoke = true;
    }

    fn emit_inline_string(
        &mut self,
        entered_command: &str,
        entered_binding: &tcl_runtime_api::CommandBindingIdentity,
        args: &[(String, bool)],
    ) {
        let subcmd = &args[0].0;
        let sargs = &args[1..];
        let prev_inline = self.used_inline_cmd_subst;
        self.used_inline_cmd_subst = true;

        if self.try_emit_inline_string_invoke_replace(
            prev_inline,
            entered_command,
            entered_binding,
            args,
            true,
        ) {
            return;
        }

        match self.emit_string_op(args, prev_inline) {
            StringEmission::Op => {}
            StringEmission::Command => {
                self.emit_inline_string_command_invoke(prev_inline, entered_command, subcmd, sargs);
            }
            StringEmission::IsCommand => {
                self.emit_string_is_generic(entered_command, entered_binding, sargs);
            }
        }
    }

    /// Emit the opcode the release compiles `string`'s subcommand in `args`
    /// to, or nothing where the command runs it: a command the release
    /// evaluates directly runs every form whose opcode reads its words apart
    /// from the command (`string is`'s class test and `string replace`).
    fn emit_string_op(&mut self, args: &[(String, bool)], prev_inline: bool) -> StringEmission {
        let Some((subcmd, _)) = args.first() else {
            return StringEmission::Command;
        };
        let sargs = &args[1..];
        match subcmd.as_str() {
            "index" if sargs.len() == 2 => {
                self.emit_cmd_subst_arg(&sargs[0].0, sargs[0].1);
                self.emit_cmd_subst_arg(&sargs[1].0, sargs[1].1);
                self.emit(Op::STR_INDEX, vec![]);
            }
            "range" if sargs.len() == 3 => {
                if !self.try_emit_string_range_imm(sargs) {
                    self.emit_cmd_subst_arg(&sargs[0].0, sargs[0].1);
                    self.emit_index_words(IndexCompiler::StringRange, &sargs[1..]);
                    self.emit(Op::STR_RANGE, vec![]);
                }
            }
            // STR_EQ is also used for expressions and exact patterns. Legacy
            // string equal needs the command's character-unit comparison.
            "equal" if sargs.len() == 2 && self.vm_release() >= tcl_dialect::TclVersion::V9_0 => {
                self.emit_inline_string_2arg_op(prev_inline, sargs, Op::STR_EQ);
            }
            "compare" if sargs.len() == 2 => {
                self.emit_inline_string_2arg_op(prev_inline, sargs, Op::STR_CMP);
            }
            "length" if sargs.len() == 1 => {
                self.emit_cmd_subst_arg(&sargs[0].0, sargs[0].1);
                self.emit(Op::STR_LEN, vec![]);
            }
            "is" => return StringEmission::IsCommand,
            _ => return StringEmission::Command,
        }
        StringEmission::Op
    }

    /// Emit `string is` as the release compiles it, or nothing where the
    /// command runs it.
    fn try_emit_inline_string_is(&mut self, sargs: &[(String, bool)]) -> bool {
        // Only two shapes can be specialised inline: `CLASS value` and
        // `CLASS -strict value`. Anything else carries an option this path does
        // not model — above all `-failindex var`, which has to *write a
        // variable*. The dispatch that reaches here gates on arity alone, so
        // taking `sargs.last()` as the value and ignoring everything before it
        // would make `string is integer -failindex fi 1.5` compute the correct
        // answer and silently never write `fi` (tclsh writes 1). A 2-word form
        // whose second word is `-strict` is a
        // missing-value arity error, which the generic path reports properly.
        let specialisable = match sargs.len() {
            2 => sargs[1].0 != "-strict",
            3 => sargs[1].0 == "-strict",
            _ => false,
        };
        if !specialisable {
            return false;
        }
        let class_name = &sargs[0].0;
        // Detect -strict flag and value
        let (strict, val_arg) = if sargs.len() == 3 && sargs[1].0 == "-strict" {
            (true, &sargs[2])
        } else {
            (false, &sargs[sargs.len() - 1])
        };

        if let Some(class_id) = str_class_id(class_name) {
            // `STR_CLASS` reports the empty string as a member, so it cannot
            // honour `-strict` (under which the empty string is a non-member
            // for character classes), and it reads the value by character,
            // which the command evaluated directly does not.
            if strict || self.in_direct_command() {
                return false;
            }
            self.emit_cmd_subst_arg(&val_arg.0, val_arg.1);
            self.emit(Op::STR_CLASS, vec![Operand::Imm(i32::from(class_id))]);
        } else if class_name == "integer" {
            // 8.6's `INST_NUM_TYPE` gives a C `int` its own code; 9.x's counts
            // every integer up to `TCL_NUMBER_BIG`.
            let (integer_code, integer_test) = if self.vm_release().numeric_type_tells_c_int() {
                ("1", Op::EQ)
            } else {
                ("3", Op::LE)
            };
            self.emit_cmd_subst_arg(&val_arg.0, val_arg.1);
            if strict {
                self.emit(Op::NUMERIC_TYPE, vec![]);
                self.emit(Op::DUP, vec![]);
                let end_lbl = self.fresh_label("si_end");
                self.emit(Op::JUMP_FALSE1, vec![Operand::Label(end_lbl.clone())]);
                self.push_lit(integer_code);
                self.emit(integer_test, vec![]);
                self.place_label(&end_lbl);
            } else {
                self.emit(Op::DUP, vec![]);
                self.emit(Op::NUMERIC_TYPE, vec![]);
                self.emit(Op::DUP, vec![]);
                let has_type = self.fresh_label("si_has_type");
                self.emit(Op::JUMP_TRUE1, vec![Operand::Label(has_type.clone())]);
                self.emit(Op::POP, vec![]);
                self.push_lit("");
                self.emit(Op::STR_EQ, vec![]);
                let end_lbl = self.fresh_label("si_end");
                self.emit(Op::JUMP1, vec![Operand::Label(end_lbl.clone())]);
                self.place_label(&has_type);
                self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
                self.emit(Op::POP, vec![]);
                self.push_lit(integer_code);
                self.emit(integer_test, vec![]);
                self.place_label(&end_lbl);
            }
        } else if class_name == "double" {
            self.emit_cmd_subst_arg(&val_arg.0, val_arg.1);
            if strict {
                self.emit(Op::NUMERIC_TYPE, vec![]);
                let true_lbl = self.fresh_label("si_true");
                self.emit(Op::JUMP_TRUE1, vec![Operand::Label(true_lbl.clone())]);
                self.push_lit("0");
                let end_lbl = self.fresh_label("si_end");
                self.emit(Op::JUMP1, vec![Operand::Label(end_lbl.clone())]);
                self.place_label(&true_lbl);
                self.push_lit("1");
                self.place_label(&end_lbl);
            } else {
                self.emit(Op::DUP, vec![]);
                self.push_lit("");
                self.emit(Op::STR_EQ, vec![]);
                let true_lbl = self.fresh_label("si_true");
                self.emit(Op::JUMP_TRUE1, vec![Operand::Label(true_lbl.clone())]);
                self.emit(Op::NUMERIC_TYPE, vec![]);
                let has_type = self.fresh_label("si_has_type");
                self.emit(Op::JUMP_TRUE1, vec![Operand::Label(has_type.clone())]);
                self.push_lit("0");
                let end_lbl = self.fresh_label("si_end");
                self.emit(Op::JUMP1, vec![Operand::Label(end_lbl.clone())]);
                self.place_label(&true_lbl);
                self.emit(Op::POP, vec![]);
                self.place_label(&has_type);
                self.push_lit("1");
                self.place_label(&end_lbl);
            }
        } else if class_name == "boolean" {
            self.emit_cmd_subst_arg(&val_arg.0, val_arg.1);
            self.emit_is_boolean(strict);
        } else {
            return false;
        }
        true
    }

    /// `string is boolean` of the value on the stack. An empty string is one
    /// unless `strict`.
    fn emit_is_boolean(&mut self, strict: bool) {
        self.emit(Op::TRY_CVT_TO_BOOLEAN, vec![]);
        if strict {
            self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
            self.emit(Op::POP, vec![]);
            return;
        }
        let true_lbl = self.fresh_label("si_true");
        self.emit(Op::JUMP_TRUE1, vec![Operand::Label(true_lbl.clone())]);
        self.push_lit("");
        self.emit(Op::STR_EQ, vec![]);
        let end_lbl = self.fresh_label("si_end");
        self.emit(Op::JUMP1, vec![Operand::Label(end_lbl.clone())]);
        self.place_label(&true_lbl);
        self.emit(Op::POP, vec![]);
        self.push_lit("1");
        self.place_label(&end_lbl);
    }

    /// `string is CLASS ?args…?` via the generic command path, **keeping** the
    /// `is` subcommand word. Used when a `string is` form cannot be specialised
    /// inline (unknown class, `-strict` char class, extra options). The previous
    /// fallback dropped `is` (it prefixed `string` then sliced it back off),
    /// producing the invalid `string CLASS …`.
    fn emit_string_is_generic(
        &mut self,
        entered_command: &str,
        entered_binding: &tcl_runtime_api::CommandBindingIdentity,
        sargs: &[(String, bool)],
    ) {
        self.used_inline_cmd_subst = false;
        let mut all_args = vec![("is".to_owned(), false)];
        all_args.extend_from_slice(sargs);
        self.emit_generic_cmd_subst_with_binding(
            (entered_command, false),
            &all_args,
            Some(entered_binding.clone()),
            &[],
        );
    }

    fn emit_list_arguments(&mut self, args: &[(String, bool)], tokens: Option<&CommandTokens>) {
        for (index, (word, braced)) in args.iter().enumerate() {
            let source = tokens.and_then(|tokens| tokens.words().get(index + 1));
            let site = source.and_then(whole_word_command_site);
            self.emit_cmd_subst_arg_from_word(word, *braced, site, source);
        }
    }

    fn emit_inline_list(&mut self, args: &[(String, bool)], tokens: Option<&CommandTokens>) {
        self.used_inline_cmd_subst = true;
        self.emit_list_arguments(args, tokens);
        self.emit(Op::LIST, vec![Operand::Imm(bytecode_imm(args.len()))]);
    }

    fn emit_inline_lindex(&mut self, args: &[(String, bool)], tokens: Option<&CommandTokens>) {
        self.used_inline_cmd_subst = true;
        let immediate = match args {
            [_, (word, _)] => self
                .literal_index_imm(word)
                .filter(|&index| self.vm_release().compiles_lindex_immediate(index)),
            _ => None,
        };
        let (words, opcode, operands) = match (args.len(), immediate) {
            (2, Some(index)) => (1, Op::LIST_INDEX_IMM, vec![Operand::Imm(index)]),
            (2, None) => (2, Op::LIST_INDEX, vec![]),
            (count, _) => (
                count,
                Op::LINDEX_MULTI,
                vec![Operand::Imm(bytecode_imm(count))],
            ),
        };
        self.emit_list_arguments(&args[..words], tokens);
        self.emit(opcode, operands);
    }

    fn emit_inline_lrange(&mut self, args: &[(String, bool)]) {
        if self.try_emit_lrange_imm(args) {
            self.used_inline_cmd_subst = true;
        } else {
            self.used_inline_cmd_subst = false;
            self.emit_generic_cmd_subst("lrange", args);
        }
    }

    /// Emit `lrange list first last` whose indices are both literal words as
    /// `LIST_RANGE_IMM`, deciding before any argument is pushed so a caller
    /// that falls back pushes the list once.
    pub(super) fn try_emit_lrange_imm(&mut self, args: &[(String, bool)]) -> bool {
        let [value, first, last] = args else {
            return false;
        };
        let (Some(first), Some(last)) = (
            self.literal_index_imm(&first.0),
            self.literal_index_imm(&last.0),
        ) else {
            return false;
        };
        self.emit_cmd_subst_arg(&value.0, value.1);
        self.emit(
            Op::LIST_RANGE_IMM,
            vec![Operand::Imm(first), Operand::Imm(last)],
        );
        true
    }

    fn emit_inline_lreplace(&mut self, args: &[(String, bool)]) {
        self.used_inline_cmd_subst = true;
        self.emit_cmd_subst_arg(&args[0].0, args[0].1);
        let indices = args.len().min(3);
        self.emit_index_words(IndexCompiler::Lreplace, &args[1..indices]);
        for a in &args[indices..] {
            self.emit_cmd_subst_arg(&a.0, a.1);
        }
        self.emit(
            Op::LREPLACE4,
            vec![Operand::Imm(bytecode_imm(args.len())), Operand::Imm(1)],
        );
    }

    /// Where `TclCompileLinsertCmd` splits the list for the index word
    /// `word`: `0`, [`tcl_bytecode::INDEX_END`] or the first element after the
    /// new ones. `None` where it leaves the command to run.
    pub(crate) fn linsert_splice_index(&self, word: &str) -> Option<i32> {
        use tcl_bytecode::INDEX_END;
        match self.literal_index_imm(word)? {
            i32::MAX => Some(INDEX_END),
            -1 => Some(0),
            end_relative if end_relative < INDEX_END => Some(end_relative + 1),
            index => Some(index),
        }
    }

    /// Splice the `count` values above it on the stack into a list at `at`
    /// ([`Self::linsert_splice_index`]).
    pub(crate) fn emit_linsert_splice(&mut self, at: i32, count: usize) {
        use tcl_bytecode::INDEX_END;
        let range = |ctx: &mut Self, first: i32, last: i32| {
            ctx.emit(
                Op::LIST_RANGE_IMM,
                vec![Operand::Imm(first), Operand::Imm(last)],
            );
        };
        if count == 0 {
            range(self, 0, INDEX_END);
            return;
        }
        self.emit(Op::LIST, vec![Operand::Imm(bytecode_imm(count))]);
        if at == 0 {
            self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
        } else if at != INDEX_END {
            self.emit(Op::OVER, vec![Operand::Imm(1)]);
            range(self, 0, at - 1);
            self.emit(Op::REVERSE, vec![Operand::Imm(3)]);
            range(self, at, INDEX_END);
            self.emit(Op::LIST_CONCAT, vec![]);
        }
        self.emit(Op::LIST_CONCAT, vec![]);
    }

    fn emit_inline_linsert(&mut self, args: &[(String, bool)]) {
        if self.vm_release().splices_linsert() {
            let Some(at) = self.linsert_splice_index(&args[1].0) else {
                self.emit_generic_cmd_subst("linsert", args);
                return;
            };
            self.used_inline_cmd_subst = true;
            self.emit_cmd_subst_arg(&args[0].0, args[0].1);
            for a in &args[2..] {
                self.emit_cmd_subst_arg(&a.0, a.1);
            }
            self.emit_linsert_splice(at, args.len() - 2);
            return;
        }
        self.used_inline_cmd_subst = true;
        self.emit_cmd_subst_arg(&args[0].0, args[0].1);
        let indices = args.len().min(2);
        self.emit_index_words(IndexCompiler::Linsert, &args[1..indices]);
        for a in &args[indices..] {
            self.emit_cmd_subst_arg(&a.0, a.1);
        }
        self.emit(
            Op::LREPLACE4,
            vec![Operand::Imm(bytecode_imm(args.len())), Operand::Imm(2)],
        );
    }

    /// `regexp ?switches? pattern string` in a value, compiled where the
    /// release compiles it ([`Self::try_emit_compiled_regexp`]) and the
    /// command's otherwise.
    fn emit_inline_regexp(&mut self, args: &[(String, bool)]) {
        if !self.try_emit_compiled_regexp(args) {
            self.used_inline_cmd_subst = false;
            self.emit_generic_cmd_subst("regexp", args);
        }
    }

    /// `regexp ?switches? pattern string` as `TclCompileRegexpCmd` compiles
    /// it: only `-nocase` (or a prefix of it of two characters or more) and
    /// `--` may precede the two words, each a literal; a literal pattern that
    /// is no switch, unless `--` came first, and that `TclReToGlob` converts
    /// becomes `INST_STR_EQ` (an exact comparison, without `-nocase`) or
    /// `INST_STR_MATCH` over the glob, and any other pattern `INST_REGEXP`.
    /// Emits nothing where the command runs it, as it does every command the
    /// release evaluates directly.
    fn try_emit_compiled_regexp(&mut self, args: &[(String, bool)]) -> bool {
        const TCL_REG_ADVANCED: i32 = 3;
        const TCL_REG_NOCASE: i32 = 0o10;
        if self.in_direct_command() {
            return false;
        }
        let mut nocase = false;
        let mut saw_last = false;
        let mut i = 0;
        while i + 2 < args.len() {
            let word = &args[i];
            if !is_literal_word(word) {
                return false;
            }
            if word.0 == "--" {
                saw_last = true;
                i += 1;
                break;
            }
            if !(word.0.len() > 1 && "-nocase".starts_with(word.0.as_str())) {
                return false;
            }
            nocase = true;
            i += 1;
        }
        let [pattern, subject] = &args[i..] else {
            return false;
        };
        let release = self.vm_release();
        let known = if is_literal_word(pattern) {
            Some(Cow::Borrowed(pattern.0.as_bytes()))
        } else if release.compiled_regexp_checks_switches() && !self.has_unescaped_subst(&pattern.0)
        {
            // Only these releases read a backslash word for its dash.
            Some(
                tcl_syntax::backslash::decode_value_bytes(pattern.0.as_bytes(), self.escapes)
                    .into(),
            )
        } else {
            None
        };
        // 8.4 leaves a dash to the command even after `--`.
        if known.is_some_and(|value| value.starts_with(b"-"))
            && (!saw_last || release == tcl_dialect::TclVersion::V8_4)
        {
            return false;
        }
        let glob = if is_literal_word(pattern) {
            tcl_syntax::glob::compiled_re_glob(pattern.0.as_bytes(), release)
        } else {
            None
        };
        // 8.4 has no `INST_REGEXP`.
        if release == tcl_dialect::TclVersion::V8_4 && glob.is_none() {
            return false;
        }
        self.used_inline_cmd_subst = true;
        if let Some((glob, exact)) = glob {
            self.push_lit_exact(&String::from_utf8_lossy(&glob));
            self.emit_cmd_subst_arg(&subject.0, subject.1);
            if exact && !nocase {
                self.emit(Op::STR_EQ, vec![]);
            } else {
                self.emit(Op::STR_MATCH, vec![Operand::Imm(i32::from(nocase))]);
            }
        } else {
            self.emit_cmd_subst_arg(&pattern.0, pattern.1);
            self.emit_cmd_subst_arg(&subject.0, subject.1);
            let cflags = TCL_REG_ADVANCED | if nocase { TCL_REG_NOCASE } else { 0 };
            // 8.6 and 9.0 check the value they now have for a switch, and hand one to
            // the command.
            let checked = (release.compiled_regexp_checks_switches() && !saw_last)
                .then(|| self.emit_regexp_switch_check(nocase));
            self.emit(Op::REGEXP, vec![Operand::Imm(cflags)]);
            if let Some(done) = checked {
                self.place_label(&done);
            }
        }
        true
    }

    /// The branch 8.6 and 9.0 put before `INST_REGEXP`: with a pattern of `-*` on the
    /// stack, invoke `regexp` and jump to the label returned.
    fn emit_regexp_switch_check(&mut self, nocase: bool) -> String {
        let depth = 2 + i32::from(nocase);
        self.push_lit_exact("-*");
        self.emit(Op::OVER, vec![Operand::Imm(2)]);
        self.emit(Op::STR_MATCH, vec![Operand::Imm(0)]);
        let fast = self.fresh_label("regexp_fast");
        self.emit(Op::JUMP_FALSE4, vec![Operand::Label(fast.clone())]);
        self.push_lit_exact("regexp");
        if nocase {
            self.push_lit_exact("-nocase");
        }
        self.emit(Op::OVER, vec![Operand::Imm(depth)]);
        self.emit(Op::OVER, vec![Operand::Imm(depth)]);
        self.emit(Op::INVOKE_STK4, vec![Operand::Imm(depth + 1)]);
        self.emit(Op::REVERSE, vec![Operand::Imm(3)]);
        self.emit(Op::POP, vec![]);
        self.emit(Op::POP, vec![]);
        let done = self.fresh_label("regexp_done");
        self.emit(Op::JUMP4, vec![Operand::Label(done.clone())]);
        self.place_label(&fast);
        done
    }

    /// Emit a `string` subcommand whose own hook says how the release
    /// compiles it, or nothing where the command runs it.
    fn try_emit_string_subcommand(
        &mut self,
        hook: InlineCodegenHookId,
        args: &[(String, bool)],
    ) -> bool {
        match hook {
            InlineCodegenHookId::StringIs if args.len() >= 3 => {
                self.used_inline_cmd_subst = true;
                self.try_emit_inline_string_is(&args[1..])
            }
            InlineCodegenHookId::StringMatch => self.try_emit_string_match(args),
            InlineCodegenHookId::StringReplace => self.try_emit_string_replace(args),
            InlineCodegenHookId::StringTrim => self.try_emit_string_trim(args, Op::STR_TRIM),
            InlineCodegenHookId::StringTrimLeft => {
                self.try_emit_string_trim(args, Op::STR_TRIM_LEFT)
            }
            InlineCodegenHookId::StringTrimRight => {
                self.try_emit_string_trim(args, Op::STR_TRIM_RIGHT)
            }
            _ => false,
        }
    }

    /// `string match ?-nocase? pattern string` as `TclCompileStringMatchCmd`
    /// compiles it: `INST_STR_EQ` for a literal pattern with no glob
    /// character (without `-nocase`), else `INST_STR_MATCH`. A first word
    /// that is no literal prefix of `-nocase`, or another count, is the
    /// command's, as is every command the release evaluates directly.
    fn try_emit_string_match(&mut self, args: &[(String, bool)]) -> bool {
        if self.in_direct_command() {
            return false;
        }
        let (nocase, pattern, string) = match args {
            [_, pattern, string] => (false, pattern, string),
            [_, option, pattern, string]
                if is_literal_word(option)
                    && option.0.len() > 1
                    && "-nocase".starts_with(option.0.as_str()) =>
            {
                (true, pattern, string)
            }
            _ => return false,
        };
        let exact =
            !nocase && is_literal_word(pattern) && !pattern.0.contains(['*', '?', '[', '\\']);
        self.used_inline_cmd_subst = true;
        self.emit_cmd_subst_arg(&pattern.0, pattern.1);
        self.emit_cmd_subst_arg(&string.0, string.1);
        if exact {
            self.emit(Op::STR_EQ, vec![]);
        } else {
            self.emit(Op::STR_MATCH, vec![Operand::Imm(i32::from(nocase))]);
        }
        true
    }

    /// `string trim|trimleft|trimright string ?chars?` as
    /// `TclCompileStringTrimCmd` and its one-sided siblings compile it, to
    /// `op` over the string and the characters, or the default set where none
    /// are given. Emits nothing for another count, or where the release
    /// evaluates the command directly.
    fn try_emit_string_trim(&mut self, args: &[(String, bool)], op: Op) -> bool {
        if self.in_direct_command() {
            return false;
        }
        let (string, chars) = match args {
            [_, string] => (string, None),
            [_, string, chars] => (string, Some(chars)),
            _ => return false,
        };
        self.used_inline_cmd_subst = true;
        self.emit_cmd_subst_arg(&string.0, string.1);
        match chars {
            Some((chars, braced)) => self.emit_cmd_subst_arg(chars, *braced),
            None => self.push_lit_exact(tcl_cmd_core::string::default_trim_set(self.vm_release())),
        }
        self.emit(op, vec![]);
        true
    }

    fn emit_inline_array(&mut self, args: &[(String, bool)]) {
        if !self.vm_release().has_array_ensemble() {
            self.used_inline_cmd_subst = false;
            self.emit_generic_cmd_subst("array", args);
            return;
        }
        let sub = &args[0].0;
        let rest = &args[1..];
        if sub == "exists" && rest.len() == 1 && self.compiles_locals() && !is_qualified(&rest[0].0)
        {
            self.used_inline_cmd_subst = true;
            let slot = bytecode_imm(self.lvt.intern(&rest[0].0));
            self.emit_comment(
                Op::ARRAY_EXISTS_IMM,
                vec![Operand::Imm(slot)],
                &format!("var \"{}\"", rest[0].0),
            );
        } else if (sub == "names" || sub == "size")
            && u16::try_from(rest.len()).is_ok_and(|count| {
                self.registry
                    .get("array")
                    .and_then(|spec| spec.subcommand(sub))
                    .is_some_and(|sub| sub.arity.accepts(count))
            })
        {
            let sc_end = self.fresh_label("subcmd_end");
            self.emit_comment(
                Op::START_CMD,
                vec![Operand::Label(sc_end.clone()), Operand::Imm(1)],
                "",
            );
            let fqn = format!("::tcl::array::{sub}");
            self.push_lit(&fqn);
            for (a, b) in rest {
                self.emit_cmd_subst_arg(a, *b);
            }
            let arg_count = bytecode_imm(1 + rest.len());
            let invoke_op = if arg_count < 256 {
                Op::INVOKE_STK1
            } else {
                Op::INVOKE_STK4
            };
            self.emit(invoke_op, vec![Operand::Imm(arg_count)]);
            self.place_label(&sc_end);
            self.seen_generic_invoke = true;
        } else {
            self.used_inline_cmd_subst = false;
            self.emit_generic_cmd_subst("array", args);
        }
    }

    fn emit_inline_dict_get(&mut self, args: &[(String, bool)]) {
        self.used_inline_cmd_subst = true;
        let dict_args = &args[1..]; // skip "get"
        self.emit_cmd_subst_arg(&dict_args[0].0, dict_args[0].1); // dict value
        let keys = &dict_args[1..];
        for (k, b) in keys {
            self.emit_cmd_subst_arg(k, *b);
        }
        self.emit(Op::DICT_GET, vec![Operand::Imm(bytecode_imm(keys.len()))]);
    }
}

// Tests

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_registry::CommandRegistry;

    /// A colon run continues a bare name whole (`$a:::b` names `a:::b`, Tcl
    /// 8.4.20 through 9.1.0), so a command-substitution argument spelt that
    /// way loads the variable rather than pushing its source text.
    #[test]
    fn bare_argument_with_a_colon_run_loads_the_variable() {
        let registry = CommandRegistry::build_default();
        for word_path in [false, true] {
            let mut ctx = CodegenCtx::new(false, &[], &registry);
            if word_path {
                ctx.emit_cmd_word("$a:::b", false);
            } else {
                ctx.emit_cmd_subst_arg("$a:::b", false);
            }
            let literals = ctx.literals.entries();
            assert!(literals.iter().any(|lit| lit == "a:::b"), "{literals:?}");
            assert!(!literals.iter().any(|lit| lit == "$a:::b"), "{literals:?}");
        }
    }

    /// A value-position `[expr {…}]` is re-parsed here, and must be re-parsed
    /// under the compile dialect: dialect-blind, an iRules word operator lexes
    /// as a function name, the parse falls back to `ExprNode::Raw`, and codegen
    /// pushes the source text for a second dialect-blind parse in the VM —
    /// which returns the text itself rather than evaluating the operator.
    #[test]
    fn inline_expr_subst_parses_under_the_compile_dialect() {
        let profile = tcl_dialect::DialectProfile::irules();
        let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
        let mut ctx = CodegenCtx::new(true, &["x"], registry);
        ctx.dialect = Some(
            tcl_registry::model::ingress::resolve_environment(profile.name).analyser_profile(),
        );
        ctx.emit_inline_cmd_subst("[expr {$x contains \"a\"}]");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::IRULE_CONTAINS), "{ops:?}");
    }

    /// Public codegen consumers may supply a profile-projected registry
    /// without separately setting the optional module dialect. Nested source
    /// must still follow that registry's grammar rather than ambient Tcl.
    #[test]
    fn inline_cmd_subst_expansion_uses_the_profiled_registry_grammar() {
        let f5_registry = tcl_registry::model::ingress::static_context_for_profile(
            tcl_dialect::DialectProfile::irules(),
        )
        .commands();
        let mut f5 = CodegenCtx::new(true, &["head"], f5_registry);
        assert!(f5.dialect.is_none());
        f5.emit_inline_cmd_subst("[{*}$head ordinary]");
        let f5_ops: Vec<Op> = f5
            .instructions
            .iter()
            .map(|instruction| instruction.op)
            .collect();
        assert!(!f5_ops.contains(&Op::EXPAND_STKTOP), "{f5_ops:?}");
        assert!(!f5_ops.contains(&Op::INVOKE_EXPANDED), "{f5_ops:?}");

        let modern_profile =
            tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile();
        let modern_registry =
            tcl_registry::model::ingress::static_context_for_profile(modern_profile).commands();
        let mut modern = CodegenCtx::new(true, &["head"], modern_registry);
        assert!(modern.dialect.is_none());
        modern.emit_inline_cmd_subst("[{*}$head ordinary]");
        let modern_ops: Vec<Op> = modern
            .instructions
            .iter()
            .map(|instruction| instruction.op)
            .collect();
        assert!(modern_ops.contains(&Op::EXPAND_STKTOP), "{modern_ops:?}");
        assert!(modern_ops.contains(&Op::INVOKE_EXPANDED), "{modern_ops:?}");
    }

    /// The same site's release axis: an operator the target release lacks is
    /// not specialised at all, so the VM raises the interpreter's own
    /// diagnostic instead of executing an opcode 8.4 has no grammar for.
    #[test]
    fn inline_expr_subst_respects_the_target_release() {
        let registry = CommandRegistry::build_default();

        let mut old = CodegenCtx::new(true, &[], &registry);
        old.dialect =
            Some(tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile());
        old.emit_inline_cmd_subst("[expr {2 ** 3}]");
        let ops: Vec<Op> = old.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::EXPR_STK), "{ops:?}");
        assert!(old.literals.entries().iter().any(|l| l == "2 ** 3"));

        let mut modern = CodegenCtx::new(true, &[], &registry);
        modern.dialect =
            Some(tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile());
        modern.emit_inline_cmd_subst("[expr {2 ** 3}]");
        let ops: Vec<Op> = modern.instructions.iter().map(|i| i.op).collect();
        assert!(!ops.contains(&Op::EXPR_STK), "{ops:?}");
        assert!(modern.literals.entries().iter().any(|l| l == "8"));
    }

    // unroll_nested_set.

    #[test]
    fn unroll_simple() {
        let r = unroll_nested_set("[set y [set z 42]]").unwrap();
        assert_eq!(r, vec!["y", "z", "42"]);
    }

    #[test]
    fn unroll_not_nested() {
        assert!(unroll_nested_set("hello").is_none());
    }

    // is_pure_cmd_subst.

    #[test]
    fn pure_cmd_subst_simple() {
        assert!(is_pure_cmd_subst("[expr {1+2}]"));
    }

    #[test]
    fn pure_cmd_subst_nested() {
        assert!(is_pure_cmd_subst("[set x [set y 1]]"));
    }

    #[test]
    fn pure_cmd_subst_not() {
        assert!(!is_pure_cmd_subst("hello"));
        assert!(!is_pure_cmd_subst("[a] [b]"));
        assert!(!is_pure_cmd_subst("[llength $args]:[join $args ,]"));
    }

    // has_command_separator.

    #[test]
    fn separator_semicolon() {
        assert!(has_command_separator(
            "set x 1; set y 2",
            LexerConfig::default()
        ));
    }

    #[test]
    fn separator_newline() {
        assert!(has_command_separator(
            "set x 1\nset y 2",
            LexerConfig::default()
        ));
    }

    #[test]
    fn separator_in_braces_ignored() {
        assert!(!has_command_separator(
            "{set x 1; set y 2}",
            LexerConfig::default()
        ));
    }

    #[test]
    fn separator_in_quotes_ignored() {
        assert!(!has_command_separator(
            "\"set x 1; set y 2\"",
            LexerConfig::default()
        ));
    }

    #[test]
    fn a_quote_or_brace_inside_a_word_groups_nothing() {
        let separates = |text| has_command_separator(text, LexerConfig::default());
        assert!(separates("id x\"a; id z"));
        assert!(separates("id $\"a; id z"));
        assert!(separates("id x{a; id z}"));
        assert!(!separates("id {*}{a;b} ${o;p} $a(x;y) x\\;y"));
    }

    #[test]
    fn no_separator() {
        assert!(!has_command_separator("set x 1", LexerConfig::default()));
    }

    // parse_cmd_parts.

    #[test]
    fn parse_simple_cmd() {
        let parts = parse_cmd_parts("[set x 42]", LexerConfig::default());
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], ("set".into(), false));
        assert_eq!(parts[1], ("x".into(), false));
        assert_eq!(parts[2], ("42".into(), false));
    }

    #[test]
    fn parse_braced_arg() {
        let parts = parse_cmd_parts("[expr {1+2}]", LexerConfig::default());
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0], ("expr".into(), false));
        assert_eq!(parts[1], ("1+2".into(), true));
    }

    #[test]
    fn parse_quoted_arg() {
        let parts = parse_cmd_parts("[puts \"hello world\"]", LexerConfig::default());
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0], ("puts".into(), false));
        assert_eq!(parts[1], ("hello world".into(), false));
    }

    #[test]
    fn parse_nested_cmd() {
        let parts = parse_cmd_parts("[set x [expr {1+2}]]", LexerConfig::default());
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], ("set".into(), false));
        assert_eq!(parts[1], ("x".into(), false));
        assert_eq!(parts[2], ("[expr {1+2}]".into(), false));
    }

    // emit_cmd_subst_arg.

    #[test]
    fn emit_arg_literal() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.emit_cmd_subst_arg("hello", false);
        assert_eq!(ctx.instructions[0].op, Op::PUSH1);
    }

    #[test]
    fn emit_braced_arg_as_exact_verbatim_literal() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_cmd_subst_arg("{}", true);
        assert_eq!(ctx.instructions[0].op, Op::PUSH1);
        assert_eq!(
            ctx.instructions[0].literal_rep,
            tcl_bytecode::LiteralRep::Verbatim
        );
        assert_eq!(ctx.literals.entries(), &["{}".to_owned()]);

        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_cmd_subst_arg("$x", true);
        assert_eq!(ctx.instructions[0].op, Op::PUSH1);
        assert_eq!(
            ctx.instructions[0].literal_rep,
            tcl_bytecode::LiteralRep::Verbatim
        );
        assert_eq!(ctx.literals.entries(), &["$x".to_owned()]);
    }

    #[test]
    fn emit_arg_var_ref() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &["x"], &registry);
        ctx.emit_cmd_subst_arg("${x}", false);
        assert_eq!(ctx.instructions[0].op, Op::LOAD_SCALAR1);
    }

    // emit_generic_cmd_subst.

    #[test]
    fn emit_generic_simple() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.emit_generic_cmd_subst("puts", &[("hello".into(), false)]);
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert_eq!(ops, vec![Op::PUSH1, Op::PUSH1, Op::INVOKE_STK1]);
    }

    // emit_inline_cmd_subst.

    #[test]
    fn inline_expr() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        // A variable operand keeps the ADD opcode; a constant `1+2` would be
        // folded to a single push by the codegen-time expr const-folder.
        ctx.emit_inline_cmd_subst("[expr {$x+2}]");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::ADD));
    }

    /// A non-literal `incr` amount is a word like any other: `${y}` reads `y`
    /// (every release), and `$a:b` is `$a` then text `:b` (8.4.20–9.1.0), so
    /// neither loads a variable spelled with the braces or the colon.
    #[test]
    fn inline_incr_amount_is_substituted_as_a_word() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.emit_inline_cmd_subst("[incr ::g ${y}]");
        ctx.emit_inline_cmd_subst("[incr ::g $a:b]");
        let literals = ctx.literals.entries();
        assert!(literals.iter().any(|lit| lit == "y"));
        assert!(literals.iter().any(|lit| lit == ":b"));
        assert!(!literals.iter().any(|lit| lit == "{y}" || lit == "a:b"));
    }

    #[test]
    fn inline_incr_proc() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &["x"], &registry);
        ctx.emit_inline_cmd_subst("[incr x]");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::INCR_SCALAR1_IMM));
    }

    #[test]
    fn inline_string_length() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_inline_cmd_subst("[string length ${x}]");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::STR_LEN));
    }

    fn registry_with_custom_string_command() -> CommandRegistry {
        let mut registry = CommandRegistry::build_default();
        let mut text = registry.get("string").expect("string spec").clone();
        text.name = "text";
        text.surface = None;
        registry.insert(text);
        registry
    }

    fn assert_single_entered_binding(
        ctx: &CodegenCtx<'_>,
        expected: &tcl_runtime_api::CommandBindingIdentity,
    ) {
        let entered: Vec<_> = ctx
            .instructions
            .iter()
            .filter_map(|instruction| instruction.entered_command.as_ref())
            .collect();
        assert_eq!(entered.len(), 1, "expected one retained command entry");
        assert_eq!(&entered[0].binding, expected);
    }

    #[test]
    fn registry_selected_string_generic_fallback_keeps_entered_identity() {
        // `string is`'s compile procedure is a fact of 8.6 on, so the call is
        // compiled against a registry pinned there.
        let profile = tcl_dialect::DialectProfile::find("tcl9.0").expect("tcl9.0 profile");
        let registry = registry_with_custom_string_command().project_for_profile(profile);

        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_inline_cmd_subst("[text is integer -failindex fi 1.5]");

        assert!(
            ctx.instructions
                .iter()
                .any(|instruction| matches!(instruction.op, Op::INVOKE_STK1 | Op::INVOKE_STK4))
        );
        assert!(
            ctx.literals
                .entries()
                .iter()
                .any(|literal| literal == "text")
        );
        assert!(ctx.literals.entries().iter().any(|literal| literal == "is"));
        assert!(
            !ctx.literals
                .entries()
                .iter()
                .any(|literal| literal == "string"),
            "the fallback must invoke the source command, not stock string",
        );
        let expected = tcl_runtime_api::CommandBindingIdentity::new("text", "text");
        assert_single_entered_binding(&ctx, &expected);
        assert!(ctx.command_binding_requirements.contains(&expected));
        assert!(
            !ctx.command_binding_requirements
                .iter()
                .any(|binding| binding.name == "string"),
            "the fallback must not invent a dependency on the stock command",
        );
    }

    #[test]
    fn registry_selected_string_invoke_replace_value_keeps_entered_identity() {
        let registry = registry_with_custom_string_command();

        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_inline_cmd_subst("[text equal -nocase a A]");

        assert!(
            ctx.instructions
                .iter()
                .any(|instruction| instruction.op == Op::INVOKE_REPLACE),
            "the custom registry hook must exercise the entered-token specialisation",
        );
        assert!(
            ctx.literals
                .entries()
                .iter()
                .any(|literal| literal == "text")
        );
        assert!(
            !ctx.literals
                .entries()
                .iter()
                .any(|literal| literal == "string")
        );
        let expected = tcl_runtime_api::CommandBindingIdentity::new("text", "text");
        assert_single_entered_binding(&ctx, &expected);
        assert!(ctx.command_binding_requirements.contains(&expected));
        assert!(
            !ctx.command_binding_requirements
                .iter()
                .any(|binding| binding.name == "string"),
            "the helper must not invent a dependency on the stock command",
        );
    }

    #[test]
    fn registry_selected_string_invoke_replace_statement_keeps_entered_identity() {
        let registry = registry_with_custom_string_command();
        let args = vec!["equal", "-nocase", "a", "A"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let mut ctx = CodegenCtx::new(true, &[], &registry);

        assert!(ctx.try_inline_statement_codegen("text", &args, None));

        assert!(ctx.seen_generic_invoke);
        assert!(
            ctx.instructions
                .iter()
                .any(|instruction| instruction.op == Op::INVOKE_REPLACE)
        );
        assert_eq!(
            ctx.instructions.last().map(|instruction| instruction.op),
            Some(Op::POP),
        );
        let expected = tcl_runtime_api::CommandBindingIdentity::new("text", "text");
        assert_single_entered_binding(&ctx, &expected);
        assert!(ctx.command_binding_requirements.contains(&expected));
        assert!(
            !ctx.command_binding_requirements
                .iter()
                .any(|binding| binding.name == "string"),
            "the statement bridge must not invent a stock binding",
        );
    }

    #[test]
    fn inline_list() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_inline_cmd_subst("[list a b c]");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::LIST));
    }

    #[test]
    fn inline_multicommand_falls_back() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_inline_cmd_subst("[set x 1; set y 2]");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::EVAL_STK));
    }

    // Regression: label reconstruction in string equal/compare.

    /// `string equal` in non-proc context with a nested command
    /// substitution in one arg. The nested substitution allocates
    /// labels (via `fresh_label`), so if the fast-path reconstructed
    /// the end-label name from `label_counter - 1` it would resolve
    /// to a different label.
    #[test]
    fn inline_string_equal_nested_cmd_label_resolves() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        // Nested `[expr ...]` does not allocate labels, but nested
        // `[array names ...]` wraps in a startCommand, which does.
        ctx.emit_inline_cmd_subst("[string equal [array names a] foo]");
        // Build expected: the startCommand end label should resolve
        // to the `STR_EQ` position (or later), not a dangling index.
        let has_str_eq = ctx.instructions.iter().any(|i| i.op == Op::STR_EQ);
        assert!(has_str_eq, "expected STR_EQ in output");
        // All Label operands must resolve (i.e. exist in label_positions).
        for instr in &ctx.instructions {
            for op in &instr.operands {
                if let Operand::Label(l) = op {
                    assert!(
                        ctx.label_positions.contains_key(l),
                        "unresolved label {l:?} in {:?}",
                        instr.op
                    );
                }
            }
        }
    }

    #[test]
    fn inline_string_compare_nested_cmd_label_resolves() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.emit_inline_cmd_subst("[string compare [array names a] foo]");
        let has_str_cmp = ctx.instructions.iter().any(|i| i.op == Op::STR_CMP);
        assert!(has_str_cmp, "expected STR_CMP in output");
        for instr in &ctx.instructions {
            for op in &instr.operands {
                if let Operand::Label(l) = op {
                    assert!(
                        ctx.label_positions.contains_key(l),
                        "unresolved label {l:?} in {:?}",
                        instr.op
                    );
                }
            }
        }
    }

    // Specialised value-emission paths.

    #[test]
    fn try_list_expand_concat_matches_two_vars() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        assert!(ctx.try_list_expand_concat("[list {*}$a {*}$b]"));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        // push "a"; loadStk; push "b"; loadStk; listConcat
        assert_eq!(
            ops,
            vec![
                Op::PUSH1,
                Op::LOAD_STK,
                Op::PUSH1,
                Op::LOAD_STK,
                Op::LIST_CONCAT,
            ]
        );
    }

    #[test]
    fn try_list_expand_concat_rejects_single_var() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        assert!(!ctx.try_list_expand_concat("[list {*}$a]"));
        assert!(ctx.instructions.is_empty());
    }

    #[test]
    fn try_list_expand_concat_rejects_three_vars() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        assert!(!ctx.try_list_expand_concat("[list {*}$a {*}$b {*}$c]"));
    }

    #[test]
    fn try_list_expand_concat_rejects_non_expanded_arg() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        // Literal first arg without {*} prefix — falls back to generic path.
        assert!(!ctx.try_list_expand_concat("[list a {*}$b]"));
    }

    #[test]
    fn list_expand_concat_requires_the_owned_registry_list_hook() {
        let mut registry = CommandRegistry::build_default();
        let mut list = registry.get("list").expect("list spec").clone();
        list.inline_codegen_hook = Some(InlineCodegenHookId::Expr);
        registry.insert(list);

        let mut ctx = CodegenCtx::new(false, &[], &registry);
        assert!(!ctx.try_list_expand_concat("[list {*}$a {*}$b]"));
        assert!(ctx.instructions.is_empty());
        assert!(ctx.command_binding_requirements.is_empty());
    }

    #[test]
    fn try_inline_list_without_target_emits_break_as_literal() {
        // When `[list ... [break] ...]` appears without
        // a loop target in scope, the pattern still claims the value
        // and emits `[break]` as a literal list element. The generic
        // fallback is never reached.
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        assert!(ctx.try_inline_list_with_break_continue("[list a [break] c]"));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        // No JUMP4 since no break target.
        assert!(!ops.contains(&Op::JUMP4));
        // Still emits LIST N at the end.
        assert!(ops.contains(&Op::LIST));
    }

    #[test]
    fn try_inline_list_with_break_emits_jump_to_target() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.break_target = Some("loop_break_1".into());
        assert!(ctx.try_inline_list_with_break_continue("[list a [break] c]"));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        // push "a"; startCommand; pop; jump4 break_target; push "c"; list 3
        assert!(ops.contains(&Op::JUMP4), "expected JUMP4, got {ops:?}");
        assert!(
            ops.contains(&Op::START_CMD),
            "expected START_CMD, got {ops:?}"
        );
        assert!(ops.contains(&Op::LIST), "expected LIST, got {ops:?}");
        for name in ["list", "break"] {
            assert!(
                ctx.command_binding_requirements
                    .contains(&tcl_runtime_api::CommandBindingIdentity::new(name, name)),
                "missing {name} dependency"
            );
        }
    }

    #[test]
    fn inline_list_control_requires_owned_registry_control_hooks() {
        for (command, source, target_break) in [
            ("break", "[list a [break] c]", true),
            ("continue", "[list a [continue] c]", false),
        ] {
            let mut registry = CommandRegistry::build_default();
            let mut control = registry.get(command).expect("control spec").clone();
            control.inline_codegen_hook = Some(InlineCodegenHookId::Error);
            registry.insert(control);

            let mut ctx = CodegenCtx::new(true, &[], &registry);
            if target_break {
                ctx.break_target = Some("loop_break_1".into());
            } else {
                ctx.continue_target = Some("loop_continue_1".into());
            }
            assert!(
                !ctx.try_inline_list_with_break_continue(source),
                "owned {command} hook must control the jump specialisation"
            );
            assert!(
                ctx.instructions.is_empty(),
                "partial emission for {command}"
            );
            assert!(ctx.command_binding_requirements.is_empty());
        }
    }

    #[test]
    fn try_inline_list_without_break_returns_false() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.break_target = Some("loop_break_1".into());
        // No [break]/[continue] inside — should not match.
        assert!(!ctx.try_inline_list_with_break_continue("[list a b c]"));
    }

    /// `lrange` with non-literal indices must not push the list arg
    /// twice when falling back to the generic invoke path.
    #[test]
    fn inline_lrange_variable_indices_no_double_push() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &["lst", "a", "b"], &registry);
        ctx.emit_inline_cmd_subst("[lrange ${lst} ${a} ${b}]");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        // Should be: push "lrange"; load lst; load a; load b; invokeStk1 4
        // → 1 push, 3 loads, 1 invoke. NOT: load lst; push "lrange"; ...
        let load_count = ops
            .iter()
            .filter(|o| matches!(o, Op::LOAD_SCALAR1 | Op::LOAD_SCALAR4))
            .count();
        assert_eq!(load_count, 3, "expected 3 var loads, got {ops:?}");
        let invoke_count = ops.iter().filter(|o| **o == Op::INVOKE_STK1).count();
        assert_eq!(invoke_count, 1, "expected one invokeStk1, got {ops:?}");
    }

    #[test]
    fn inline_lrange_end_plus_n_falls_back_to_non_imm() {
        // An `end+N` index is left to the opcode that reads it at run time:
        // 8.4 to 8.6 sum it with `end` in an `int`, which a long enough value
        // wraps, so the emitter does not fix it as LIST_RANGE_IMM.
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &["lst"], &registry);
        ctx.emit_inline_cmd_subst("[lrange ${lst} 0 end+1]");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(
            !ops.contains(&Op::LIST_RANGE_IMM),
            "end+1 must not emit LIST_RANGE_IMM, got {ops:?}",
        );
    }

    #[test]
    fn inline_lrange_end_uses_imm() {
        // A plain `end` index is valid and still takes the fast immediate path.
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &["lst"], &registry);
        ctx.emit_inline_cmd_subst("[lrange ${lst} 0 end]");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(
            ops.contains(&Op::LIST_RANGE_IMM),
            "end should use LIST_RANGE_IMM, got {ops:?}",
        );
    }

    #[test]
    fn a_literal_insert_index_past_int_is_read_where_the_release_compiles_it() {
        // tclsh 8.6.18: `linsert $l end+2147483647 X` in a proc appends, as
        // `TclCompileLinsertCmd` encodes the index after the end; read at run
        // time it wraps and prepends.
        let registry = CommandRegistry::build_default();
        for (dialect, direct, pushed) in [
            ("tcl8.6", false, None),
            ("tcl8.6", true, Some("end+2147483647")),
            ("tcl8.5", false, Some("end+2147483647")),
            ("tcl9.0", false, Some("end+2147483647")),
        ] {
            let mut ctx = CodegenCtx::new(true, &["lst"], &registry);
            ctx.dialect = tcl_dialect::DialectProfile::find(dialect);
            if direct {
                let span = tcl_lexer::Span::new(0, 1);
                ctx.direct_commands = std::rc::Rc::new([span].into());
                ctx.set_command_source_span(span);
            }
            ctx.emit_inline_cmd_subst("[linsert ${lst} end+2147483647 X]");
            let mut indices = ctx.literals.entries().iter();
            assert_eq!(
                indices
                    .find(|literal| literal.contains("2147483647"))
                    .map(String::as_str),
                pushed,
                "{dialect}, direct: {direct}"
            );
        }
    }

    /// 8.6 compiles a literal `end` offset past `INT_MAX` after the end, which
    /// tclsh 8.6.18 shows as `lrange {a b c} 0 end+2147483647` in a proc
    /// ranging the whole list; 8.5.19 wraps it before the first element
    /// either way, so its command reads it. Only a command the release
    /// compiles is fixed: one of the script file `tclsh` runs is read as run.
    #[test]
    fn a_literal_end_offset_past_int_is_fixed_where_the_release_compiles_it() {
        let registry = CommandRegistry::build_default();
        for (dialect, direct, last) in [
            ("tcl8.6", false, Some(i32::MAX)),
            ("tcl8.6", true, None),
            ("tcl8.5", false, None),
        ] {
            let mut ctx = CodegenCtx::new(true, &["lst"], &registry);
            ctx.dialect = tcl_dialect::DialectProfile::find(dialect);
            if direct {
                let span = tcl_lexer::Span::new(0, 1);
                ctx.direct_commands = std::rc::Rc::new([span].into());
                ctx.set_command_source_span(span);
            }
            ctx.emit_inline_cmd_subst("[lrange ${lst} 0 end+2147483647]");
            let range = ctx
                .instructions
                .iter()
                .find(|instruction| instruction.op == Op::LIST_RANGE_IMM);
            assert_eq!(
                range.map(|instruction| instruction.operands[1].clone()),
                last.map(Operand::Imm),
                "{dialect}, direct: {direct}"
            );
        }
    }

    // Registry drift: inline codegen hook stamping.

    /// The registry-stamped inline-hook set must equal the command set
    /// the retired hardcoded `match cmd.as_str()` dispatch (plus the
    /// catch-body dispatch in `control_flow`) special-cased — so a
    /// future spec change is a conscious decision, not a silent
    /// bytecode change.
    #[test]
    fn registry_inline_hook_stamping_matches_previous_hardcoded_dispatch() {
        use tcl_registry::hooks::InlineCodegenHookId as H;
        let registry = CommandRegistry::build_default();
        let expected: &[(&str, H)] = &[
            ("expr", H::Expr),
            ("incr", H::Incr),
            ("set", H::Set),
            ("string", H::String),
            ("lindex", H::Lindex),
            ("lrange", H::Lrange),
            ("lreplace", H::Lreplace),
            ("linsert", H::Linsert),
            ("regexp", H::Regexp),
            ("list", H::List),
            ("array", H::Array),
            ("catch", H::Catch),
            ("return", H::Return),
            ("error", H::Error),
            ("break", H::Break),
            ("continue", H::Continue),
            ("try", H::Try),
        ];
        for (name, hook) in expected {
            assert_eq!(
                registry.get(name).and_then(|s| s.inline_codegen_hook),
                Some(*hook),
                "{name} must carry the {hook:?} inline hook"
            );
        }
        // Subcommand-keyed hooks.
        assert_eq!(
            registry
                .get("info")
                .and_then(|s| s.subcommand("exists"))
                .and_then(|s| s.inline_codegen_hook),
            Some(H::InfoExists)
        );
        assert_eq!(
            registry
                .get("dict")
                .and_then(|s| s.subcommand("get"))
                .and_then(|s| s.inline_codegen_hook),
            Some(H::DictGet)
        );
        assert_eq!(
            registry
                .get("string")
                .and_then(|s| s.subcommand("match"))
                .and_then(|s| s.inline_codegen_hook),
            Some(H::StringMatch)
        );
        // The `string` subcommands 8.6 gave compile procedures carry their
        // hooks as windows from that release.
        for (sub, hook) in [
            ("is", H::StringIs),
            ("replace", H::StringReplace),
            ("trim", H::StringTrim),
            ("trimleft", H::StringTrimLeft),
            ("trimright", H::StringTrimRight),
        ] {
            let windows = registry
                .get("string")
                .and_then(|s| s.subcommand(sub))
                .map_or_default(|s| s.inline_codegen_hook_windows);
            assert_eq!(
                windows.iter().map(|w| w.value).collect::<Vec<_>>(),
                [hook],
                "string {sub}"
            );
        }
        // …and nothing else: stamping an inline hook on any further
        // spec or subcommand must fail here first.
        let expected_cmds: std::collections::HashSet<&str> =
            expected.iter().map(|(n, _)| *n).collect();
        let names: Vec<String> = registry.command_names().map(str::to_owned).collect();
        for name in &names {
            let Some(spec) = registry.get(name) else {
                continue;
            };
            if spec.inline_codegen_hook.is_some() {
                assert!(
                    expected_cmds.contains(name.as_str()),
                    "unexpected command-level inline hook on {name}"
                );
            }
            for sub in spec.subcommands {
                if sub.inline_codegen_hook.is_some() {
                    assert!(
                        (name == "info" && sub.name == "exists")
                            || (name == "dict" && sub.name == "get")
                            || (name == "string" && sub.name == "match"),
                        "unexpected subcommand-level inline hook on {name} {}",
                        sub.name
                    );
                }
            }
        }
    }

    /// A `::`-qualified head word naming a global builtin compiles as the
    /// builtin does: C's compiler finds `::expr` and compiles it with
    /// `TclCompileExprCmd`.
    #[test]
    fn qualified_head_word_compiles_as_the_builtin() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_inline_cmd_subst("[::expr {$x+2}]");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(
            ops.contains(&Op::ADD),
            "qualified ::expr inlines, got {ops:?}"
        );
        assert!(
            !ops.contains(&Op::INVOKE_STK1),
            "qualified ::expr compiles, got {ops:?}"
        );
    }

    /// Hooks the value-position dispatcher does not specialise
    /// (`Break` is catch-body-only) fall to the generic invoke, as the
    /// retired dispatch did for `[break]`.
    #[test]
    fn catch_body_only_hooks_stay_generic_in_value_position() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_inline_cmd_subst("[break]");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(
            !ops.contains(&Op::BREAK),
            "no inline break in value position"
        );
        assert!(ops.contains(&Op::INVOKE_STK1), "generic invoke expected");
    }
}
