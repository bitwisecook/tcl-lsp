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

//! Runtime word substitution for literal `PUSH` operands.
//!
//! This compiler defers some substitution to the runtime: a word it cannot
//! fully inline is emitted as a literal, with variable substitutions normalised
//! to `${name}` and command substitutions left as `[script]` (a bare `$` — e.g.
//! from a braced word — stays literal). The VM resolves those at `PUSH` time,
//! mirroring the reference VM's `subst_command`. Whole-word simple variables are
//! already inlined to `loadStk`, so only `${…}` and `[…]` trigger here.
//!
//! Scope: `${name}` variable substitution and `[script]` command
//! substitution (via the injected `CompileService`), plus backslash decoding
//! of the literal runs between them.
//!
//! The word decomposition itself is **not** implemented here: this module is a
//! consumer of `tcl_lexer::word_parts`, the one owner shared with
//! `runtime/rust` and the compiler. The compiled-word
//! convention — a bare `$` is data, `${…}` and `[…]` substitute — is the
//! owner's `SubstFlags::compiled_word()` rather than a private scanner.

use tcl_syntax::text::TclText;

use tcl_runtime_api::{Code, CommandEvaluation, Completion};
// A braced literal suppresses *all* substitution, so the codegen marks such
// words by keeping their outer `{...}` braces (see `emit_one_proc_def` /
// `emit_cmd_subst_arg`); `subst_word` strips them and returns the content
// verbatim, mirroring the reference VM's `PUSH` handling. The balance walk is
// shared with the codegen side, which has to answer the same question about
// the same word — a second copy is how `{}${z}` came to be stripped to `}${z}`
// there while the VM read it correctly.
use tcl_syntax::word_rules::whole_braced_word as whole_braced;

use crate::cmd_control::ControlStep;
use crate::cmd_frames::ScriptFrame;
use crate::error::TclError;
use crate::interp::Vm;
use crate::value::Value;

/// Index of the `]` closing the command substitution opening at `b[start]`,
/// or `None`.
///
/// The search is the shared owner's
/// ([`word_parts::command_subst_close`](tcl_lexer::word_parts::command_subst_close),
/// over `tcl_lexer::command_substitution_end`), which is brace-, quote- **and**
/// comment-aware because the substituted text is a script: a `]` written
/// inside `{…}`, inside a `"…"` word, or after a `#` at command position does
/// not close the substitution. This VM's private copy handled only braces, so
/// `subst {[list "a]b"]}` stopped at the quoted `]` — `tclsh` 8.6.16 and 9.0.4
/// both give `a\]b`.
///
/// The owner reports one byte *past* the `]`; the callers here index the `]`
/// itself, so this adapter steps back.
///
/// `config` is the VM's own grammar ([`Vm::lexer_config`]): the substituted
/// text is a script, so where a `]` stops is a release/dialect question
/// (`docs/design/registry/dialect-profile-model.md` §2.5), not the default grammar's.
///
/// The error is the owner's, not a flat `missing close-bracket`. A substituted
/// `[…]` is a *script*, so C recurses into it at the bracket and reports what
/// it meets inside: `subst {[set y ${a{b]}` is `missing close-brace for
/// variable name` on tclsh 8.6.16 and 9.0.4 alike. Discarding the owner's
/// message with `.ok()` and substituting the outer one at every call site is
/// exactly the error the owner's own contract warns against.
fn command_end(
    b: &[u8],
    start: usize,
    config: tcl_lexer::LexerConfig,
) -> Result<usize, &'static str> {
    tcl_lexer::word_parts::command_subst_close(
        b,
        start,
        tcl_lexer::word_parts::SubstFlags::default(),
        config,
    )
    .map(|end| end - 1)
}

fn read_var(vm: &mut Vm, name: &str) -> Result<Value, TclError> {
    match vm.read_var_traced(name) {
        Err(c) => Err(TclError::from_completion(&c)),
        Ok(Some(value)) => Ok(value),
        Ok(None) => Err(vm.read_miss_error(name).into()),
    }
}

/// Compile + run a command-substitution body, surfacing a non-`OK` completion
/// as an error rather than silently using the error message as the value.
/// The script starts on `first_line` of the code around it, where an error's
/// line is that code's.
/// A compiled command substitutes its words inline: the error's command is
/// logged, and the command around it is not logged again. Evaluated
/// directly, the substitution is a script of its own (C's nested
/// `TclEvalEx`), whose caller logs its command too.
pub(crate) fn settle_substitution(vm: &mut Vm, c: &Completion<Value>, first_line: Option<u32>) {
    if c.code == tcl_runtime_api::Code::Error {
        vm.clear_error_logged();
        vm.mark_error_logged();
        if let Some(first_line) = first_line {
            vm.set_error_line(first_line + vm.error_line().saturating_sub(1));
        }
    }
}

/// The script of a word that is one command substitution.
pub(crate) fn lone_command<'w>(word: &'w str, vm: &Vm) -> Option<&'w str> {
    if !word.starts_with('[') {
        return None;
    }
    let end = command_end(word.as_bytes(), 0, vm.lexer_config()).ok()?;
    (end == word.len() - 1).then(|| &word[1..end])
}

fn eval_subst(
    vm: &mut Vm,
    inner: &str,
    evaluation: CommandEvaluation,
    first_line: Option<u32>,
    procedure_body: bool,
) -> Result<Value, TclError> {
    let display_file = if evaluation == CommandEvaluation::Direct && vm.direct_source_frame_active()
    {
        vm.normalised_script_filename()
    } else {
        None
    };
    let outer = std::mem::replace(&mut vm.pending.procedure_body.dispatch, procedure_body);
    let c = vm.eval_command_substitution(inner, evaluation, first_line, display_file);
    vm.pending.procedure_body.dispatch = outer;
    let c = c?;
    if evaluation == CommandEvaluation::Compiled {
        settle_substitution(vm, &c, first_line);
    }
    match c.code {
        tcl_runtime_api::Code::Ok => Ok(c.result),
        // A `break`/`continue`/`return` escaping the substitution carries its
        // own completion out, so an enclosing loop or procedure handles it.
        _ => Err(TclError::from_completion(&c)),
    }
}

/// Substitute the text of a quoted `expr` operand: variables, commands and
/// backslashes, each switchable. As in a command's word, any completion of a
/// `[…]` but `Ok` leaves the operand; the `subst` command, which gives them
/// meanings of its own, runs on [`subst_scan_step`].
#[allow(clippy::many_single_char_names)] // b/s/i/n name the byte buffer and scan cursor, mirroring the C subst loop.
pub fn subst_command(
    vm: &mut Vm,
    s: &str,
    backslashes: bool,
    commands: bool,
    variables: bool,
) -> Result<TclText, TclError> {
    let b = s.as_bytes();
    let n = b.len();
    let mut out = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        match b[i] {
            b'\\' if backslashes => {
                // Decode exactly one backslash escape and advance past it. The
                // extent is the canonical `TclParseBackslash` rule *of the
                // emulated release* (8.6+ caps `\x` at two hex digits, 8.4/8.5
                // take every trailing one; the `\<newline>` continuation — LF,
                // CR, or CRLF — absorbs the following spaces/tabs), so the
                // decode always sees one whole escape and reads it the way the
                // pinned release would.
                let escapes = vm.escape_syntax();
                let end = tcl_syntax::backslash::escape_end_in(s, i, escapes);
                out.extend(tcl_syntax::backslash::decode_value_bytes(
                    &b[i..end],
                    escapes,
                ));
                i = end;
            }
            b'[' if commands => {
                // An unclosed `[` is a parse error reported before the bracket
                // body would run (subst-5.5/5.6/5.7).
                let end = command_end(b, i, vm.lexer_config()).map_err(TclError::new)?;
                let c = vm.eval_source(&s[i + 1..end])?;
                if c.code != Code::Ok {
                    return Err(TclError::from_completion(&c));
                }
                out.extend_from_slice(c.result.to_text().as_bytes());
                i = end + 1;
            }
            b'$' if variables && i + 1 < n => match subst_var(vm, s, i)? {
                VarFlow::Append(text, next) => {
                    out.extend_from_slice(text.as_bytes());
                    i = next;
                }
                VarFlow::Leaves(c, _) => return Err(TclError::from_completion(&c)),
                VarFlow::Literal => {
                    out.push(b'$');
                    i += 1;
                }
            },
            _ => {
                // Copy one UTF-8 char.
                out.push(b[i]);
                i += 1;
            }
        }
    }
    Ok(TclText::from_bytes(out))
}

/// Resumable state for a **yieldable** `subst` command activation:
/// the template, the scan cursor, the output accumulated so
/// far, and the three substitution switches. It lives on the `subst` frame (see
/// `crate::exec`), so it freezes with a suspended coroutine and resumes after
/// each `[…]` completes. Backslash / `$…` runs never yield, so they are scanned
/// natively; only a top-level `[…]` pauses the scan.
pub(crate) struct SubstState {
    pub(crate) template: TclText,
    pub(crate) cursor: usize,
    pub(crate) out: Vec<u8>,
    pub(crate) backslashes: bool,
    pub(crate) commands: bool,
    pub(crate) variables: bool,
    /// [`crate::exec::SubstReq::first_line`].
    first_line: Option<u32>,
    /// The line of the template the last `[…]` is on, from zero.
    bracket_line: u32,
    /// Where that `[` is.
    bracket_at: usize,
    /// How much of `out` precedes the last `[…]`.
    bracket_out: usize,
    /// The fault of the `[…]` whose first commands run, raised after them.
    fault: Option<BracketFault>,
}

/// Why a `[…]` of the template does not parse.
struct BracketFault {
    message: &'static str,
    /// The failing command's own error, if it has one.
    own: Option<&'static str>,
    /// Where the failing command is in the template.
    at: usize,
}

/// A template that does not parse, as `subst` raises it.
pub(crate) struct TemplateFault {
    pub(crate) message: String,
    /// The command 8.4 evaluated and logged, and the message its trace starts
    /// with.
    pub(crate) evaluated: Option<(String, String)>,
}

impl SubstState {
    /// The commands of the `[…]` in `inner` that run before its parse fault
    /// `message` is raised.
    pub(crate) fn fail_after<'s>(
        &mut self,
        inner: &'s str,
        message: &'static str,
        vm: &Vm,
    ) -> &'s str {
        let split = tcl_lexer::split_at_fault(inner, vm.lexer_config());
        self.fault = Some(BracketFault {
            message: tcl_cmd_core::subst::bracket_fault(vm.runtime_version(), message),
            own: split.fault,
            at: self.bracket_at + 1 + split.runs.len(),
        });
        split.runs
    }

    /// The fault the scan has reached. 8.4 evaluates the rest of the template
    /// as a script: its trace starts with that script's result so far, or the
    /// error of the command that failed.
    fn template_fault(&self, version: tcl_dialect::TclVersion) -> Option<TemplateFault> {
        let fault = self.fault.as_ref()?;
        let evaluated = (version < tcl_dialect::TclVersion::V8_5).then(|| {
            let source = self.template.to_unicode();
            let message = fault.own.map_or_else(
                || String::from_utf8_lossy(&self.out[self.bracket_out..]).into_owned(),
                ToOwned::to_owned,
            );
            (source[fault.at..].trim_start().to_owned(), message)
        });
        Some(TemplateFault {
            message: fault.message.to_owned(),
            evaluated,
        })
    }

    pub(crate) fn new(
        template: TclText,
        backslashes: bool,
        commands: bool,
        variables: bool,
        first_line: Option<u32>,
    ) -> Self {
        Self {
            template,
            cursor: 0,
            out: Vec::new(),
            backslashes,
            commands,
            variables,
            first_line,
            bracket_line: 0,
            bracket_at: 0,
            bracket_out: 0,
            fault: None,
        }
    }

    /// Where `info frame` places the commands of the `[…]` that runs: in the
    /// command, or as code of its own, each `[…]` of which is a script counting
    /// its own lines before 8.6.
    pub(crate) fn bracket_location(
        &self,
        version: tcl_dialect::TclVersion,
        config: tcl_lexer::LexerConfig,
        command: Option<&crate::cmd_frames::CommandFrame>,
    ) -> ScriptFrame {
        match self.first_line {
            Some(line) => ScriptFrame::Substitution {
                place: command.map(|frame| {
                    let script = self.bracket_at + 1..self.cursor - 1;
                    frame
                        .place_in_last_word(config, self.bracket_line, script)
                        .unwrap_or_else(|| {
                            frame.nested_place(line.saturating_add(self.bracket_line), "")
                        })
                }),
                display_file: None,
            },
            None if version < tcl_dialect::TclVersion::V8_6 => ScriptFrame::Eval,
            None => ScriptFrame::Expression(self.bracket_line + 1),
        }
    }
}

/// One step of the resumable `subst` scan.
pub(crate) enum SubstStep {
    /// The scan finished (end of template, or a `break` from a `$…` array index):
    /// the accumulated output is the `subst` result.
    Done(TclText),
    /// A top-level `[inner]` command substitution: compile + run `inner` on the
    /// explicit stack (yieldably). The cursor is left just past the `]`, so
    /// re-entry resumes after the bracket; the bracket's completion is folded back
    /// into `out` by the subst rules in `crate::exec`'s `unwind`.
    Bracket(String),
    /// The template does not parse from here on.
    Fault(TemplateFault),
    /// A variable read or index error.
    Error(TclError),
}

/// Advance the resumable scan from `st.cursor`, appending literal / backslash /
/// `$…` runs (which never yield) into `st.out`, until it reaches a top-level `[`
/// (→ `Bracket`, cursor past the `]`), the end / a `break` (→ `Done`), or an
/// error. This is the resumable analogue of [`subst_command`]'s loop: the
/// `[…]` arm pauses instead of calling `eval_source`, and a completion that
/// leaves an index is read as `subst` reads it, not as a word does.
pub(crate) fn subst_scan_step(vm: &mut Vm, st: &mut SubstState) -> SubstStep {
    if let Some(fault) = st.template_fault(vm.runtime_version()) {
        return SubstStep::Fault(fault);
    }
    // Clone the (immutable) template so the scan can borrow it while `st.out`
    // is mutated; restored to `st` before any pause/return.
    let template = st.template.clone();
    let b = template.as_bytes();
    // The parser uses Rust text. Its replacement for a surrogate occupies the
    // same three bytes, so parser spans also index the lossless input.
    let source = template.to_unicode();
    let n = b.len();
    let mut i = st.cursor;
    let mut out = std::mem::take(&mut st.out);
    while i < n {
        match b[i] {
            b'\\' if st.backslashes => {
                let escapes = vm.escape_syntax();
                let end = tcl_syntax::backslash::escape_end_in(&source, i, escapes);
                out.extend(tcl_syntax::backslash::decode_value_bytes(
                    &b[i..end],
                    escapes,
                ));
                i = end;
            }
            b'[' if st.commands => {
                let lines = source[st.bracket_at..i].matches('\n').count();
                st.bracket_line += u32::try_from(lines).unwrap_or(0);
                st.bracket_at = i;
                st.bracket_out = out.len();
                let (inner, next) = match command_end(b, i, vm.lexer_config()) {
                    Ok(end) => (&source[i + 1..end], end + 1),
                    Err(message) => (st.fail_after(&source[i + 1..], message, vm), n),
                };
                let inner = inner.to_owned();
                st.out = out;
                st.cursor = next;
                return SubstStep::Bracket(inner);
            }
            b'$' if st.variables
                && i + 1 < n
                && let Err(error) = parse_var_ref_parts(&source, i, vm.lexer_config()) =>
            {
                return SubstStep::Fault(TemplateFault {
                    message: error.message,
                    evaluated: None,
                });
            }
            b'$' if st.variables && i + 1 < n => match subst_var(vm, &source, i) {
                Ok(VarFlow::Append(text, next)) => {
                    out.extend_from_slice(text.as_bytes());
                    i = next;
                }
                // A `break` in the index stops the substitution, a `continue`
                // drops the reference and any other code replaces it with the
                // result (subst-8.9).
                Ok(VarFlow::Leaves(c, next)) => match c.code {
                    Code::Break => return SubstStep::Done(TclText::from_bytes(out)),
                    Code::Continue => i = next,
                    _ => {
                        out.extend_from_slice(c.result.to_text().as_bytes());
                        i = next;
                    }
                },
                Ok(VarFlow::Literal) => {
                    out.push(b'$');
                    i += 1;
                }
                Err(e) => {
                    st.out = out;
                    st.cursor = i;
                    return SubstStep::Error(e);
                }
            },
            _ => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    SubstStep::Done(TclText::from_bytes(out))
}

/// The outcome of substituting a top-level `$`-reference.
enum VarFlow {
    /// Append this text and resume at the byte offset.
    Append(TclText, usize),
    /// A command in the array index completed with a code that is neither
    /// `Ok` nor an error; the reference ends at the byte offset.
    Leaves(Completion<Value>, usize),
    /// `$` not followed by a parseable name: emit it literally.
    Literal,
}

/// Substitute one `$name` / `${name}` / `$name(index)` reference at `s[at]`.
fn subst_var(vm: &mut Vm, s: &str, at: usize) -> Result<VarFlow, TclError> {
    let Some(vr) = parse_var_ref_parts(s, at, vm.lexer_config())? else {
        return Ok(VarFlow::Literal);
    };
    let Some(raw_index) = vr.index else {
        let v = read_var(vm, vr.base)?;
        return Ok(VarFlow::Append(v.to_text(), vr.next));
    };
    // `$name(index)`: the index is itself substituted (subst-4.3).
    match subst_index(vm, raw_index)? {
        IndexFlow::Index(idx) => {
            let full = format!("{}({idx})", vr.base);
            let v = read_elem(vm, &full)?;
            Ok(VarFlow::Append(v.to_text(), vr.next))
        }
        IndexFlow::Leaves(c) => Ok(VarFlow::Leaves(c, vr.next)),
    }
}

/// The value of the element an `expr` operand `$name(index)` reads, its index
/// substituted; `None` for any other operand.
pub(crate) fn element_reference(vm: &mut Vm, written: &str) -> Result<Option<Value>, TclError> {
    let Some(vr) = parse_var_ref_parts(written, 0, vm.lexer_config())? else {
        return Ok(None);
    };
    let Some(raw_index) = vr.index.filter(|_| vr.next == written.len()) else {
        return Ok(None);
    };
    match subst_index(vm, raw_index)? {
        IndexFlow::Index(index) => read_elem(vm, &format!("{}({index})", vr.base)).map(Some),
        IndexFlow::Leaves(c) => Err(TclError::from_completion(&c)),
    }
}

/// The outcome of substituting an array index.
enum IndexFlow {
    /// The fully-substituted index string.
    Index(String),
    /// A command in the index completed with a code that is neither `Ok` nor
    /// an error.
    Leaves(Completion<Value>),
}

/// Substitute an array index. Unlike the top level this is single-pass: the
/// first control-flow code from an embedded command stops the index and decides
/// the reference's fate.
fn subst_index(vm: &mut Vm, idx: &str) -> Result<IndexFlow, TclError> {
    let b = idx.as_bytes();
    let n = b.len();
    let mut out = String::new();
    let mut i = 0;
    while i < n {
        match b[i] {
            b'\\' => {
                let escapes = vm.escape_syntax();
                let end = tcl_syntax::backslash::escape_end_in(idx, i, escapes);
                out.push_str(&tcl_syntax::backslash::decode_in(&idx[i..end], escapes));
                i = end;
            }
            b'[' => {
                let end = command_end(b, i, vm.lexer_config()).map_err(TclError::new)?;
                let c = vm.eval_source(&idx[i + 1..end])?;
                match c.code {
                    Code::Ok => {
                        out.push_str(&c.result.to_str());
                        i = end + 1;
                    }
                    Code::Error => {
                        settle_substitution(vm, &c, None);
                        return Err(TclError::from_completion(&c));
                    }
                    _ => return Ok(IndexFlow::Leaves(c)),
                }
            }
            b'$' if i + 1 < n => {
                if let Some(vr) = parse_var_ref_parts(idx, i, vm.lexer_config())? {
                    let v = match vr.index {
                        None => read_var(vm, vr.base)?,
                        // A nested array index recurses; control flow from it
                        // propagates to decide the outer reference's fate.
                        Some(inner) => match subst_index(vm, inner)? {
                            IndexFlow::Index(k) => read_elem(vm, &format!("{}({k})", vr.base))?,
                            leaves @ IndexFlow::Leaves(_) => return Ok(leaves),
                        },
                    };
                    out.push_str(&v.to_str());
                    i = vr.next;
                } else {
                    out.push('$');
                    i += 1;
                }
            }
            _ => {
                let ch = idx[i..].chars().next().unwrap_or('\u{fffd}');
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    Ok(IndexFlow::Index(out))
}

/// Read an array element `base(key)` (firing read traces) with the standard
/// read-miss error. `var_get` resolves the `base(key)` form.
fn read_elem(vm: &mut Vm, full: &str) -> Result<Value, TclError> {
    match vm.read_var_traced(full) {
        Err(c) => Err(TclError::from_completion(&c)),
        Ok(Some(value)) => Ok(value),
        Ok(None) => Err(vm.read_miss_error(full).into()),
    }
}

/// A parsed `$`-reference split into its base name and optional raw array index.
struct VarRef<'a> {
    /// The `$name` / `${name}` base variable (or array) name.
    base: &'a str,
    /// The raw (unsubstituted) array index span, for `$name(index)`.
    index: Option<&'a str>,
    /// Byte offset just past the whole reference.
    next: usize,
}

/// Parse a `$`-variable reference starting at `s[at]` (`$name`, `${name}`,
/// `$name(idx)`) — a `&str` adapter over the shared owner
/// [`word_parts::scan_var_ref`](tcl_lexer::word_parts::scan_var_ref).
///
/// Both release axes ride on the owner: the `${…}` close rule (8.x ends the
/// name at the first literal `}`, 9.x counts nesting and skips `\X`, so
/// `subst {${a{b}c}}` reads `a{b` on 8.6 and `a{b}c` on 9.0)
/// and the array-index source mask.
///
/// `Ok(None)` means "not a variable reference" — the `$` is literal text. An
/// unterminated form is different: it is one of C's parse errors (`missing
/// close-brace for variable name`, `missing )`, `invalid character in array
/// index`), so it returns `Err`. Raising it here rather than at the top of
/// `subst` reproduces C's left-to-right substitution, where earlier command
/// substitutions in the same template have already run and kept their side
/// effects — verified against both oracles.
fn parse_var_ref_parts(
    s: &str,
    at: usize,
    config: tcl_lexer::LexerConfig,
) -> Result<Option<VarRef<'_>>, TclError> {
    match tcl_lexer::word_parts::scan_var_ref(s.as_bytes(), at, config) {
        Ok(None) => Ok(None),
        // The owner returns byte sub-slices of the same buffer; `s` is a
        // `&str` and every boundary the scan reports is a delimiter or an
        // ASCII name byte, so the ranges are always char boundaries.
        Ok(Some(raw)) => {
            let span = |sub: &[u8]| -> &str {
                let start = sub.as_ptr() as usize - s.as_bytes().as_ptr() as usize;
                &s[start..start + sub.len()]
            };
            Ok(Some(VarRef {
                base: span(raw.name),
                index: raw.index.map(span),
                next: raw.next,
            }))
        }
        Err(message) => Err(TclError::new(message)),
    }
}

/// Substitute a literal word, returning its value. Pure single `${…}` / `[…]`
/// words return the underlying value (type-preserving); mixed words build a
/// string. `evaluation` is how the emulated release evaluates the command the
/// word belongs to, and so its command substitutions.
/// The value a pushed word is without substituting anything: a verbatim
/// word's text, a whole braced word's content, or a word with no `${…}` or
/// `[…]` left in it ([`subst_word`]'s own rules); `None` where it substitutes.
pub(crate) fn literal_word_value(word: &str, verbatim: bool) -> Option<&str> {
    if verbatim {
        return Some(word);
    }
    whole_braced(word).or_else(|| (!word.contains("${") && !word.contains('[')).then_some(word))
}

/// Substitute a compiled word. `procedure_body` is for one compiled into a
/// procedure body, whose command substitutions the release compiles with it.
pub fn subst_word(
    word: &str,
    vm: &mut Vm,
    evaluation: CommandEvaluation,
    word_line: Option<u32>,
    procedure_body: bool,
) -> Result<Value, TclError> {
    let b = word.as_bytes();
    let n = b.len();
    // The line a substitution at `offset` in the word starts on, from the
    // line the word starts on.
    let line_at = |offset: usize| {
        word_line
            .map(|line| line + u32::try_from(word[..offset].matches('\n').count()).unwrap_or(0))
    };

    // A whole-word braced literal suppresses all substitution: strip the outer
    // braces and return the content verbatim.
    if let Some(inner) = whole_braced(word) {
        return Ok(Value::string(inner));
    }

    // Fast path: the whole word is one command substitution.
    if b.first() == Some(&b'[')
        && let Ok(end) = command_end(b, 0, vm.lexer_config())
        && end == n - 1
    {
        return eval_subst(vm, &word[1..end], evaluation, line_at(1), procedure_body);
    }
    // Fast path: the whole word is one `${name}`.
    //
    // The close rule is the release's, resolved through the one shared owner.
    // A naive `find('}')` — the 8.x first-close rule applied at *every*
    // release — would read a compiled word `${a{b}c}` as the variable `a{b`
    // even when emulating 9.x. `subst`'s own engine resolves this through
    // `parse_var_ref_parts`; this is the compiled-word path, with its own
    // copy of the same rule.
    //
    // Do not go hunting for a test that pins the *style* here: there is none,
    // and that was measured, not assumed. Pinning this call to `FirstClose`
    // leaves every vector in a ~130-program search unchanged, because the arm is
    // only ever *reached* when both rules agree. A whole-word `${name}` whose
    // rules agree is resolved at compile time (`parse_simple_var_ref` →
    // `load_var`) and never reaches `subst_word` at all; one whose rules
    // disagree fails this arm's `close == n - 1` test under either style and
    // falls through to the general scan below, which is the arm the release
    // rule is observable through (and which is pinned by
    // `compiled_interpolated_and_switch_paths_follow_the_emulated_release`).
    // It is written release-aware anyway so the two arms cannot drift apart —
    // that drift is exactly the risk two independent copies of the same rule
    // carry.
    let braced_var = vm.braced_var_style();
    if n >= 3
        && b[0] == b'$'
        && b[1] == b'{'
        && let tcl_lexer::BracedVarEnd::Closed(close) =
            tcl_lexer::braced_var_name_end(b, 2, braced_var)
        && close == n - 1
    {
        return read_var(vm, &word[2..close]);
    }
    // No substitution triggers: a `PUSH` literal with no `${…}` and no `[…]`
    // left in it *is* its value, escapes included. The codegen has already
    // decoded this word's source escapes once, so decoding again would eat the
    // backslashes it produced — `set body "list e\\n} f\\$} "` is 15
    // characters on both oracles, and a second decode makes it 13.
    //
    // This is not the site of a related divergence. `set n [string length "x\$y"]`
    // answers 4 where both oracles say 3, but the divergence is upstream: the
    // compiler emits the literal `x\$y` for that word where the value is
    // `x$y`, and the identical `set body …` word above proves the VM's rule is
    // the right one — a blanket decode here fixes the first vector by breaking
    // the second. The fix belongs in the compiler's literal emission for a
    // word nested in a bracket word (`rust/tcl-compiler`), not in the word
    // decomposer; see `docs/design/contracts/shared-utility-contracts-rust.md`
    // § `tcl-compiler` — nested command-substitution words.
    if !word.contains("${") && !word.contains('[') {
        return Ok(Value::string(word));
    }

    // General scan, through the shared owner: literal runs (backslash-decoded)
    // interleaved with `${…}` and `[…]` substitutions.
    //
    // `SubstFlags::compiled_word()` is the codegen's convention — a surviving
    // bare `$` is data, because every real variable reference was either
    // inlined to `loadStk` or normalised to `${name}` — and the release axes
    // (the `${…}` close rule; the escape grammar) ride on the
    // `LexerConfig`. The scan replaces a hand-rolled loop that carried its own
    // second copy of the `${…}` close rule and its own bracket search.
    let config = vm.lexer_config();
    let flags = tcl_lexer::word_parts::SubstFlags::compiled_word();
    let parts = match tcl_lexer::word_parts::decompose(b, flags, config) {
        tcl_lexer::word_parts::WordBody::Literal(bytes) => {
            return Ok(Value::string(String::from_utf8_lossy(bytes)));
        }
        tcl_lexer::word_parts::WordBody::Parts(parts) => parts,
    };
    let mut out = Vec::with_capacity(n);
    for part in parts {
        match part {
            tcl_lexer::word_parts::WordPart::Text(bytes) => {
                out.extend_from_slice(&bytes);
            }
            tcl_lexer::word_parts::WordPart::Variable(var) => {
                // `bare_var_refs` is off, so the only spelling that reaches
                // here is `${name}`, which carries no array index.
                let name = String::from_utf8_lossy(var.name).into_owned();
                out.extend_from_slice(read_var(vm, &name)?.to_text().as_bytes());
            }
            tcl_lexer::word_parts::WordPart::Command(script) => {
                let inner = String::from_utf8_lossy(script).into_owned();
                let offset = (script.as_ptr() as usize).saturating_sub(b.as_ptr() as usize);
                let first_line = line_at(offset.min(n));
                out.extend_from_slice(
                    eval_subst(vm, &inner, evaluation, first_line, procedure_body)?
                        .to_text()
                        .as_bytes(),
                );
            }
            // C reports a parse error before the command runs at all: it
            // parses every word of a command before evaluating any of them, so
            // no earlier `[…]` in this word has run when this fires —
            // `puts "[side]pre${abc"` never calls `side` on 8.6.16 or 9.0.4,
            // and does not here either. (Pinned by
            // `unterminated_braced_var_in_a_compiled_word_is_a_parse_error`,
            // which also records why no vector reaches this arm today: the
            // compiler rejects such source before the VM sees it.)
            tcl_lexer::word_parts::WordPart::ParseError(message) => {
                return Err(TclError::new(message));
            }
        }
    }
    Ok(Value::text(TclText::from_bytes(out)))
}

/// A compiled word that mixes text with command substitutions, substituted a
/// part at a time so that each substitution can suspend.
pub(crate) struct Word {
    parts: std::vec::IntoIter<WordPiece>,
    out: Vec<u8>,
}

enum WordPiece {
    Text(Vec<u8>),
    Variable(String),
    /// A script and the line it starts on.
    Command(String, Option<u32>),
}

impl Word {
    /// `None` for a word with no command substitution or one that does not
    /// parse, which are [`subst_word`]'s.
    pub(crate) fn new(word: &str, vm: &Vm, word_line: Option<u32>) -> Option<Self> {
        use tcl_lexer::word_parts::{SubstFlags, WordBody, WordPart, decompose};
        if !word.contains('[') || whole_braced(word).is_some() {
            return None;
        }
        let bytes = word.as_bytes();
        let WordBody::Parts(parts) =
            decompose(bytes, SubstFlags::compiled_word(), vm.lexer_config())
        else {
            return None;
        };
        let mut has_command = false;
        let mut pieces = Vec::with_capacity(parts.len());
        for part in parts {
            pieces.push(match part {
                WordPart::Text(text) => WordPiece::Text(text.to_vec()),
                WordPart::Variable(var) => {
                    WordPiece::Variable(String::from_utf8_lossy(var.name).into_owned())
                }
                WordPart::Command(script) => {
                    has_command = true;
                    let offset = script.as_ptr() as usize - bytes.as_ptr() as usize;
                    let lines = word[..offset].matches('\n').count();
                    let line = word_line.map(|line| line + u32::try_from(lines).unwrap_or(0));
                    WordPiece::Command(String::from_utf8_lossy(script).into_owned(), line)
                }
                WordPart::ParseError(_) => return None,
            });
        }
        has_command.then(|| Self {
            parts: pieces.into_iter(),
            out: Vec::with_capacity(word.len()),
        })
    }

    pub(crate) fn step(&mut self, vm: &mut Vm) -> ControlStep {
        for piece in self.parts.by_ref() {
            match piece {
                WordPiece::Text(text) => self.out.extend_from_slice(&text),
                WordPiece::Variable(name) => match read_var(vm, &name) {
                    Ok(value) => self.out.extend_from_slice(value.to_text().as_bytes()),
                    Err(error) => {
                        return ControlStep::Done(crate::command::completion_from_tcl_error(error));
                    }
                },
                WordPiece::Command(script, line) => return ControlStep::Substitute(script, line),
            }
        }
        let out = std::mem::take(&mut self.out);
        ControlStep::Done(crate::interp::ok(Value::text(TclText::from_bytes(out))))
    }

    pub(crate) fn resume(&mut self, vm: &mut Vm, c: Completion<Value>) -> ControlStep {
        if c.code != Code::Ok {
            return ControlStep::Done(c);
        }
        self.out.extend_from_slice(c.result.to_text().as_bytes());
        self.step(vm)
    }
}

#[cfg(test)]
mod tests {
    use super::{command_end, parse_var_ref_parts, subst_command, whole_braced};
    use crate::interp::Vm;
    use tcl_dialect::{ArrayIndexSyntax, BracedVarStyle};

    /// A config pinning just the two axes a var-reference scan turns on,
    /// over the default grammar — these tests exercise the release axes
    /// themselves, not a document's resolved grammar.
    /// [`command_end`] under the default grammar — these rows pin the
    /// bracket search itself (brace/quote/comment awareness), which no
    /// modelled grammar varies.
    fn command_end_default(b: &[u8], start: usize) -> Option<usize> {
        command_end(b, start, tcl_lexer::LexerConfig::default()).ok() // dialect-drift-ok: grammar-invariant rule under test
    }

    fn var_config(
        braced_var: BracedVarStyle,
        array_index: ArrayIndexSyntax,
    ) -> tcl_lexer::LexerConfig {
        tcl_lexer::LexerConfig {
            braced_var,
            array_index,
            ..tcl_lexer::LexerConfig::default() // dialect-drift-ok: axis-under-test, not document text
        }
    }

    /// `subst_command` with only backslash substitution enabled.
    fn subst_backslashes(template: &str) -> String {
        let mut vm = Vm::new();
        subst_command(&mut vm, template, true, false, false)
            .expect("subst")
            .to_unicode()
            .to_string()
    }

    #[test]
    fn subst_hex_escape_consumes_exactly_two_digits() {
        // Tcl 9 caps `\x` at two hex digits (`TclParseBackslash`): `\x41BC`
        // is `A` + literal `BC`, never a wider code point or the 8.x
        // last-two-digits reading.
        assert_eq!(subst_backslashes(r"\x41BC"), "ABC");
        assert_eq!(subst_backslashes(r"\x4142"), "A42");
    }

    #[test]
    fn subst_backslash_continuation_accepts_only_raw_lf() {
        // TclParseBackslash recognises raw LF. A channel may translate CRLF
        // before this parser seam, but raw CR and CRLF remain data.
        assert_eq!(subst_backslashes("a\\\n   b"), "a b");
        assert_eq!(subst_backslashes("a\\\r\n\t b"), "a\r\n\t b");
        assert_eq!(subst_backslashes("a\\\rb"), "a\rb");
        // FP guard: `\\` is an escaped backslash, so the newline after it is
        // real content, not a continuation.
        assert_eq!(subst_backslashes("x\\\\\r\ny"), "x\\\r\ny");
    }

    #[test]
    fn variable_reference_scanner_consumes_colon_runs() {
        for (source, base, next) in [
            ("$a:::b", "a:::b", 6),
            ("$::a:::b", "::a:::b", 8),
            ("$foo:::", "foo:::", 7),
        ] {
            let parsed = parse_var_ref_parts(
                source,
                0,
                var_config(BracedVarStyle::Tcl9Nesting, ArrayIndexSyntax::Tcl9),
            )
            .expect("parses")
            .expect("variable reference");
            assert_eq!(parsed.base, base);
            assert_eq!(parsed.next, next);
        }
        let parsed = parse_var_ref_parts(
            "$a:::b(k)",
            0,
            var_config(BracedVarStyle::Tcl9Nesting, ArrayIndexSyntax::Tcl9),
        )
        .expect("parses")
        .expect("array reference");
        assert_eq!(parsed.base, "a:::b");
        assert_eq!(parsed.index, Some("k"));
    }

    #[test]
    fn array_index_source_mask_follows_the_release() {
        let legacy = parse_var_ref_parts(
            "$a({key})",
            0,
            var_config(BracedVarStyle::FirstClose, ArrayIndexSyntax::Tcl8),
        )
        .expect("Tcl 8 accepts raw braces")
        .expect("array reference");
        assert_eq!(legacy.index, Some("{key}"));
        let modern = parse_var_ref_parts(
            "$a({key})",
            0,
            var_config(BracedVarStyle::Tcl9Nesting, ArrayIndexSyntax::Tcl9),
        );
        let Err(modern) = modern else {
            panic!("Tcl 9 rejects raw braces");
        };
        assert_eq!(modern.message, tcl_lexer::INVALID_CHARACTER_IN_ARRAY_INDEX);
    }

    #[test]
    fn command_end_finds_matching_bracket() {
        // Flat: the lone `]` closes the substitution.
        assert_eq!(command_end_default(b"[set x]", 0), Some(6));
        // Nested `[...]` raises/lowers depth; the outer `]` matches.
        assert_eq!(command_end_default(b"[a [b] c]", 0), Some(8));
    }

    #[test]
    fn command_end_ignores_brackets_inside_braces() {
        // A `]` inside a brace group is literal and must not close the subst.
        // `[set x {]}]`: the `]` at index 8 is brace-protected; index 10 closes.
        assert_eq!(command_end_default(b"[set x {]}]", 0), Some(10));
    }

    #[test]
    fn command_end_skips_backslash_escapes_and_reports_unbalanced() {
        // `\]` is an escaped bracket, not the closer; the real `]` is at 5.
        assert_eq!(command_end_default(br"[a\]b]", 0), Some(5));
        // No closing bracket at all.
        assert_eq!(command_end_default(b"[a b", 0), None);
    }

    #[test]
    fn whole_braced_strips_a_balanced_whole_word_group() {
        assert_eq!(whole_braced("{abc}"), Some("abc"));
        assert_eq!(whole_braced("{}"), Some("")); // empty group
        // Nested balanced braces stay inside the returned content.
        assert_eq!(whole_braced("{a {b} c}"), Some("a {b} c"));
    }

    #[test]
    fn whole_braced_rejects_non_whole_or_unbalanced_words() {
        // The first `}` closes the leading `{` before the word ends.
        assert_eq!(whole_braced("{a} {b}"), None);
        // Not brace-wrapped / no closer / too short.
        assert_eq!(whole_braced("abc"), None);
        assert_eq!(whole_braced("{abc"), None);
        assert_eq!(whole_braced(""), None);
        // An escaped brace does not count toward depth, so the group is whole.
        assert_eq!(whole_braced(r"{a\}b}"), Some(r"a\}b"));
    }
}
