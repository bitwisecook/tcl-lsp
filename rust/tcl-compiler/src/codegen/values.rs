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

//! Variable loading/storing and value emission.
//!
//! Extends [`CodegenCtx`] with methods for pushing literals, loading
//! and storing variables, emitting increments, and parsing variable
//! reference markers.

use super::format::esc;
use super::{CodegenCtx, Op, Operand, bytecode_imm};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// [`CodegenCtx::intern_script_locals`]'s memo: the source locals of a script
/// compiled under a lexer configuration and dialect.
pub(crate) type ScriptLocals =
    Rc<RefCell<HashMap<(String, tcl_lexer::LexerConfig, Option<&'static str>), Rc<[String]>>>>;

// Literal emission.

impl CodegenCtx<'_> {
    /// Registry-owned constant command-substitution folds and the two `list`
    /// inlinings that sit beside them — one copy, shared by both value
    /// emitters.
    ///
    /// **A folded result is a value, so it is always pushed verbatim.** Folding
    /// runs the command at compile time; its result has no word rule left to
    /// apply, and handing it back to the VM's `subst_word` would substitute it
    /// a second time.
    ///
    /// Every fold is gated on its own builtin still *being* the builtin
    /// anywhere in this unit: a fold **is** that command's
    /// semantics, so after `rename list mylist` or a shadowing `proc format …`
    /// it would answer for a command that is no longer there. The active
    /// registry selects the exact command/subcommand callback and release
    /// surface, so an owned registry can replace a fold and an
    /// unavailable command cannot be manufactured by codegen.
    ///
    /// Returns `true` when it emitted the value and the caller must stop.
    pub(crate) fn try_emit_constant_fold(&mut self, value: &str) -> bool {
        if self.plain_command_dispatch {
            return false;
        }
        let fold = value
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
            .and_then(|inner| {
                let trusts = |name: &str| self.trusts_builtin(name);
                let lookup = |_name: &str| None;
                crate::const_subst::ConstSubstCtx {
                    registry: self.registry,
                    resolution_namespace: self.resolution_namespace(),
                    version: self
                        .dialect
                        .and_then(tcl_dialect::DialectProfile::const_fold_version),
                    defining_class: None,
                    trusts: &trusts,
                    lookup_var: &lookup,
                    availability: None,
                }
                .fold_cmd_subst_resolved(inner)
            })
            .filter(|fold| {
                !fold.invocations.iter().any(|call| {
                    self.release_invokes_builtin(call.builtin.0, call.builtin.1, call.builtin.2)
                })
            })
            .filter(|fold| {
                // Only a list literal keeps a list result's reading as a
                // script; any other literal leaves such a result to its
                // command.
                fold.inline_codegen_hook == Some(tcl_registry::hooks::InlineCodegenHookId::List)
                    || !crate::const_subst::folded_literal_reads_apart(
                        &fold.value,
                        self.vm_release(),
                    )
            });
        if let Some(fold) = fold {
            for invocation in &fold.invocations {
                self.require_invocation_binding(&invocation.binding, &invocation.shape);
            }
            for claim in &fold.site_claims {
                self.require_site_claim(claim);
            }
            // The fold consumes a real command invocation. Retain its own
            // replay boundary so a command-table mutation in an earlier
            // argument of the enclosing active command cannot make these
            // literal pushes execute stale builtin semantics.
            let end = self.begin_consumed_inline_command(
                value
                    .strip_prefix('[')
                    .and_then(|inner| inner.strip_suffix(']'))
                    .expect("successful command fold has brackets"),
            );
            if fold.return_type == Some(tcl_registry::TclType::Dict) {
                self.push_lit_no_dedup_verbatim(&fold.value);
                self.emit(Op::DUP, vec![]);
                self.emit(Op::VERIFY_DICT, vec![]);
            } else if fold.inline_codegen_hook
                == Some(tcl_registry::hooks::InlineCodegenHookId::List)
                && !fold.value.is_empty()
            {
                // `TclCompileListCmd` pushes the list it builds from literal
                // words as its list object (and `[list]` as an empty string):
                // a canonical list, which a script evaluation reads without
                // compiling.
                self.push_lit_no_dedup_verbatim(&fold.value);
                if let Some(push) = self.instructions.last_mut() {
                    push.literal_rep = tcl_bytecode::LiteralRep::List;
                }
            } else {
                // A command result is already a final Tcl value. It must not
                // be parsed as another word: `$`, `[…]`, braces, and backslash
                // bytes in the result are data, not a second substitution.
                self.push_lit_no_dedup_verbatim(&fold.value);
            }
            self.place_label(&end);
            return true;
        }
        // Tcl 8.6 and later can compile [list {*}$a {*}$b] to listConcat.
        if self.try_list_expand_concat(value) {
            return true;
        }
        // Inline [list arg ... [break] ...] / [list arg ... [continue] ...].
        // tclsh 9.0 compiles break/continue inside `list` command
        // substitutions as inline jumps with stack cleanup.
        if self.try_inline_list_with_break_continue(value) {
            return true;
        }
        false
    }
    /// Push a literal onto the stack with deduplication.
    pub fn push_lit(&mut self, value: &str) {
        // The command substitutions of a word substituted at run time are
        // scripts C compiles with the command, their locals the procedure's.
        if self.compiles_locals()
            && value.contains('[')
            && let Some(parts) = super::helpers::parse_subst_template(value, self.word_config())
        {
            for part in parts {
                if let super::helpers::SubstPart::Cmd(script) = part {
                    // `Cmd` keeps its brackets; the script is what they hold.
                    let script = script
                        .strip_prefix('[')
                        .and_then(|inner| inner.strip_suffix(']'))
                        .unwrap_or(&script);
                    self.intern_script_locals(script);
                }
            }
        }
        let idx = self.literals.intern(value);
        let op = if idx < 256 { Op::PUSH1 } else { Op::PUSH4 };
        let push = self.emit_comment(
            op,
            vec![Operand::Imm(bytecode_imm(idx))],
            &format!("\"{}\"", esc(value, 40)),
        );
        // Where a word substituted at run time starts, until a caller holding
        // its source site says exactly.
        if value.contains('[') && !self.command_span_text().is_empty() {
            self.instructions[push].nested_script_line = self
                .statement_line_of(value)
                .unwrap_or_else(|| self.span_line());
        }
    }

    /// Push a *verbatim* literal — a braced / constant word that the VM must
    /// push exactly as-is, suppressing runtime word substitution. Apart from the
    /// brace-word `\<newline>` continuation collapse below, the literal bytes
    /// match [`push_lit`]; only the out-of-band `literal_rep` differs, so
    /// disassembly stays byte-stable.
    pub fn push_lit_verbatim(&mut self, value: &str) {
        // A braced word's value collapses `\<newline>` continuations even inside
        // braces (the one substitution braces permit) *in every build of the
        // Tcl core*; `JimTcl` keeps the bytes, so the dialect answers rather
        // than this call site. Every other backslash stays verbatim. Only a braced word — or a bare constant, for which
        // this is a borrow-only no-op — reaches this verbatim path (a bare word
        // separates on the continuation; a quoted word is `backslash_subst`-
        // decoded through `push_lit`), so collapsing here is safe.
        let value = self.word_rules.collapse_braced_word(value);
        let idx = self.literals.intern(&value);
        let op = if idx < 256 { Op::PUSH1 } else { Op::PUSH4 };
        let pos = self.emit_comment(
            op,
            vec![Operand::Imm(bytecode_imm(idx))],
            &format!("\"{}\"", esc(&value, 40)),
        );
        self.instructions[pos].literal_rep = tcl_bytecode::LiteralRep::Verbatim;
    }

    /// Push a *verbatim* literal **byte for byte** — a value that is already
    /// final, with no word-level rule left to apply.
    ///
    /// [`push_lit_verbatim`](Self::push_lit_verbatim) collapses `\<newline>`
    /// continuations because its input is a *braced word*, where Tcl really
    /// does collapse them (tclsh 8.6.16 / 9.0.4: `set {z1\`<newline>`y} B`
    /// creates the 4-byte name `z1 y`). A resolved **variable name** is not a
    /// word: a backslash inside `${…}` is an ordinary name byte, so the
    /// collapse would load a different variable. Verified identical on tclsh
    /// 8.4.20, 8.5.19, 8.6.16, 9.0.4 and 9.1:
    ///
    /// ```text
    /// set n [format a%c%cb 92 10]   ;# the 4-byte name a\<newline>b
    /// set $n VALUE
    /// set {a b} COLLAPSED
    /// set out ${a\`<newline>`b}
    /// -> VALUE      (the collapse would have read `a b` and given COLLAPSED)
    /// ```
    pub fn push_lit_exact(&mut self, value: &str) {
        let idx = self.literals.intern(value);
        let op = if idx < 256 { Op::PUSH1 } else { Op::PUSH4 };
        let pos = self.emit_comment(
            op,
            vec![Operand::Imm(bytecode_imm(idx))],
            &format!("\"{}\"", esc(value, 40)),
        );
        self.instructions[pos].literal_rep = tcl_bytecode::LiteralRep::Verbatim;
    }

    /// Decode a literal word's escapes. Preserve the source spelling for the
    /// VM if the decoded Tcl text cannot be stored in the Rust literal table.
    ///
    /// The decoded text is the word's value, so a `$` or `[` an escape
    /// produced is data and is never substituted again.
    pub(super) fn push_escaped_word(&mut self, source: &str) {
        let bytes = tcl_syntax::backslash::decode_value_bytes(source.as_bytes(), self.escapes);
        if let Ok(value) = std::str::from_utf8(&bytes) {
            self.push_lit_exact(value);
        } else {
            self.push_lit_exact(source);
            self.instructions
                .last_mut()
                .expect("literal push was emitted")
                .literal_rep = tcl_bytecode::LiteralRep::BackslashWord;
        }
    }

    /// Push a word's **finished value** — text every word-level rule has
    /// already been applied to, so the VM must not run `subst_word` over it a
    /// second time.
    ///
    /// A de-quoted or plain word is a value, not source: `"{}"` *is* the
    /// two-byte string `{}`. Handed to the substituting [`push_lit`], the VM's
    /// `subst_word` reads it back as a whole-word braced literal and strips the
    /// braces a second time — `string index "{}" 0` would answer empty where
    /// both oracles say `{`, and `set v "{}"` would store the empty string.
    /// The braced and quoted halves are the same hole.
    ///
    /// The marker test is the VM's own, byte for byte: `subst_word` returns a
    /// word carrying no `${` and no `[` unchanged *apart from* that brace
    /// strip, so suppressing substitution on one is behaviour-preserving in
    /// every other respect. A value that does still carry a marker is one the
    /// codegen deliberately defers to the runtime scan, so it keeps
    /// [`push_lit`].
    ///
    /// The same rule, unconditionally, covers a *fragment* — the `Lit` part a
    /// composite word decomposes to. `parse_subst_template` has already carved
    /// the real substitutions out of it and decoded its escapes, so a marker
    /// left in one is data by construction and the three decomposition loops
    /// push a `Lit` through [`push_lit_exact`](Self::push_lit_exact) directly.
    /// A fragment that looked braced was being stripped too: `"{}$z"`
    /// concatenated to `x` rather than `{}x`.
    ///
    /// This is [`push_lit_exact`](Self::push_lit_exact), not
    /// [`push_lit_verbatim`](Self::push_lit_verbatim): the value is not a
    /// braced word, so the brace-word `\<newline>` collapse is not its rule —
    /// a quoted word's continuations were folded when its escapes were decoded.
    /// The literal bytes are unchanged either way, so disassembly stays stable
    /// and only the out-of-band `literal_rep` differs.
    pub fn push_word_value(&mut self, value: &str) {
        if value.contains("${") || value.contains('[') {
            self.push_lit(value);
        } else {
            self.push_lit_exact(value);
        }
    }

    /// Push a literal using a fresh slot (no deduplication).
    pub fn push_lit_no_dedup(&mut self, value: &str) {
        let idx = self.literals.register(value);
        let op = if idx < 256 { Op::PUSH1 } else { Op::PUSH4 };
        self.emit_comment(
            op,
            vec![Operand::Imm(bytecode_imm(idx))],
            &format!("\"{}\" #nodedup", esc(value, 40)),
        );
    }

    /// Push a *verbatim* no-dedup literal — a constant-folded result (e.g.
    /// `[list …]` / `[format …]`) that is already its own final value and must
    /// be pushed exactly, suppressing runtime word substitution. Without the
    /// `literal_rep` a single-element fold like `[list "a b"]` → `{a b}`
    /// is mistaken for a braced literal and the braces are stripped at runtime.
    /// The literal bytes and disassembly comment match [`push_lit_no_dedup`], so
    /// the only difference is the out-of-band flag.
    pub fn push_lit_no_dedup_verbatim(&mut self, value: &str) {
        let idx = self.literals.register(value);
        let op = if idx < 256 { Op::PUSH1 } else { Op::PUSH4 };
        let pos = self.emit_comment(
            op,
            vec![Operand::Imm(bytecode_imm(idx))],
            &format!("\"{}\" #nodedup", esc(value, 40)),
        );
        self.instructions[pos].literal_rep = tcl_bytecode::LiteralRep::Verbatim;
    }

    /// Emit `startCommand` for non-first specialised commands.
    ///
    /// Must be paired with [`end_command`](Self::end_command) after the
    /// command's instructions are emitted.
    pub fn begin_command(&mut self, count: u32) {
        if self.past_entry() {
            let label = self.fresh_label("cmd_end");
            self.emit_comment(
                Op::START_CMD,
                vec![
                    Operand::Label(label.clone()),
                    Operand::Imm(i32::try_from(count).expect("count fits in i32")),
                ],
                "",
            );
            self.start_cmd_end_label = Some(label);
        } else {
            self.start_cmd_end_label = None;
        }
        self.cmd_index += 1;
    }

    /// Place the end label for the current `startCommand`.
    pub fn end_command(&mut self) {
        if let Some(label) = self.start_cmd_end_label.take() {
            self.place_label(&label);
        }
    }
}

// Array reference helpers.

/// Split `arr(key)` into `("arr", "key")`, or `None` for scalars.
///
/// The codegen-side facade over the one element-split owner,
/// [`split_element_ref`](tcl_syntax::naming::split_element_ref) —
/// `TclObjLookupVarEx`'s rule (`tclVar.c(9.0.4):683-686`). Both halves may be
/// empty, so `(x)` is element `x` of the array named `""`.
#[must_use]
pub fn split_array_ref(name: &str) -> Option<(&str, &str)> {
    tcl_syntax::naming::split_element_ref(name)
}

/// Return `true` if `name` is an array reference like `arr(key)` — the
/// predicate half of [`split_array_ref`], from the same owner.
#[must_use]
pub fn is_array_ref(name: &str) -> bool {
    split_array_ref(name).is_some()
}

/// Return `true` for namespace-qualified variable names (`::foo`).
#[must_use]
pub fn is_qualified(name: &str) -> bool {
    name.starts_with("::")
}

/// True when a store/load needs the name/key pushed onto the stack
/// first (i.e. uses `*Stk` instructions).
///
/// `compiles_locals` is [`CodegenCtx::compiles_locals`], not
/// [`CodegenCtx::is_proc`]: a name inside a folded same-frame `eval` body is
/// not a compiled local even though the enclosing function is a proc.
#[must_use]
pub fn needs_stk_var_ref(name: &str, compiles_locals: bool) -> bool {
    if !compiles_locals {
        return true;
    }
    if is_qualified(name) {
        return true;
    }
    is_array_ref(name)
}

// Variable load/store.

impl CodegenCtx<'_> {
    /// The target release's word grammar: the compile's lexer view with the
    /// escape and `${…}` rules this context was set to, which every `$`
    /// reference and backslash in a compiled word is read under.
    pub(super) fn word_config(&self) -> tcl_lexer::LexerConfig {
        tcl_lexer::LexerConfig {
            escapes: self.escapes,
            braced_var: self.braced_var,
            ..self.lexer_config()
        }
    }

    /// Push an array element key onto the stack.
    ///
    /// A key that is *exactly* a whole variable reference (`${var}` or `$var`)
    /// takes the [`load_var`](Self::load_var) fast path (matching tclsh's
    /// `LOAD_SCALAR`-based key in proc context). A *composite* key that embeds
    /// a substitution (`-$opt`, `x$item`, `${item}suf`, `$a([f])`) is built by
    /// the full interpolation emitter so the substitution actually runs;
    /// pushing such a key as a raw literal leaves the variable in the index
    /// unexpanded and the element lookup fails. A pure literal key is pushed
    /// verbatim.
    pub fn push_array_key(&mut self, elem: &str) {
        if let Some(inner) = parse_simple_var_ref(elem, self.braced_var) {
            // Whole braced variable reference: `${var}`.
            //
            // Resolved through the same release-aware decoder as every other
            // `${…}` consumer. Hand-rolling the scan here —
            // `strip_suffix('}')` plus a
            // `.filter(|inner| !inner.contains(['{', '}']))` guard — would be
            // another copy of the close rule, and it gets two shapes wrong:
            //
            //   set {a\}b} K; set arr(K) V; puts $arr(${a\}b})
            //   set {a\{b} K; set arr(K) V; puts $arr(${a\{b})
            //
            // A whole `${…}` key containing a backslash falls past such a
            // guard (which rejects any brace in the name), past the bare-`$`
            // arm, and past the composite arm (one part, not >1), landing in
            // the trailing `elem.contains('\\')` literal arm — which runs
            // `backslash_subst_in` over the *whole* `${…}` spelling. Inside
            // `${}` the name is literal in C, so that decodes escapes that
            // must stay verbatim: the first vector fails at 9.x and the
            // second at **every** release. Composite keys (`x${a\}b}`) are
            // unaffected.
            self.load_braced_var(inner);
        } else if let Some(var) = tcl_lexer::whole_var_ref(elem, self.lexer_config())
            .filter(|extent| !extent.braced && extent.index.is_none())
            .map(|extent| extent.name_in(elem))
        {
            // Whole bare variable reference: `$var` (the name runs to the end).
            self.load_var(var);
        } else if self.has_unescaped_subst(elem)
            && let Some(parts) = super::helpers::parse_subst_template(elem, self.word_config())
            && (parts.len() > 1
                || matches!(
                    parts.as_slice(),
                    [super::helpers::SubstPart::Lit(_)
                        | super::helpers::SubstPart::EscapedLit(_)
                        | super::helpers::SubstPart::Var(_)
                        | super::helpers::SubstPart::BracedElement(_)]
                ))
        {
            // Composite key with an embedded substitution (`-$opt`, `x$item`,
            // `${item}suf`) or one element (`$x(k)`): build the index string at compile time
            // by concatenating the decoded parts. The runtime `subst_word`
            // fallback only resolves a *normalised* `${name}`, so a bare `$item`
            // inside the index would otherwise never expand.
            for part in &parts {
                match part {
                    // Already decoded by the template parser, so byte-exact —
                    // see the finished-key arms below.
                    super::helpers::SubstPart::Lit(text) => self.push_lit_exact(text),
                    super::helpers::SubstPart::EscapedLit(text) => {
                        self.push_escaped_word(text);
                    }
                    super::helpers::SubstPart::Cmd(cmd) => self.emit_inline_cmd_subst(cmd),
                    super::helpers::SubstPart::Var(name) => self.load_var(name),
                    super::helpers::SubstPart::BracedElement(name) => self.load_braced_var(name),
                }
            }
            if parts.len() > 1 {
                self.emit(
                    Op::STR_CONCAT1,
                    vec![Operand::Imm(
                        i32::try_from(parts.len()).expect("array-key part count fits in i32"),
                    )],
                );
            }
        } else if self.has_unescaped_subst(elem) {
            // A live `$` / `[` the template parser left whole (`a([f])`): only
            // the VM’s runtime word substitution can resolve it, so this is the
            // one key shape that still goes out through the substituting push.
            self.push_lit(elem);
        } else if elem.contains('\\') {
            // Pure literal key carrying backslash escapes (`be(\w\w)`,
            // `be(a\ a)`): a non-braced array index is an ordinary Tcl word, so
            // its escapes are decoded (`\w` → `w`, `\ ` → space) before the
            // element lookup — matching C Tcl. (Braced keys like `set {a($x)} 1`
            // never reach here; `push_var_ref` pushes those literally.)
            self.push_lit_exact(&tcl_lexer::backslash_subst_in(elem, self.escapes));
        } else {
            // Pure literal key: finished here, so it is pushed byte-exactly for
            // the same reason a resolved *name* is (see `push_var_ref`) — the
            // VM must not substitute it a second time. An index is not a word:
            // a brace in it is an ordinary key byte, so `subst_word` would strip
            // it and read the wrong element. tclsh 8.4.20 / 8.5.19 / 8.6.16 all
            // agree, and the store side already resolves the key this way:
            //
            // ```text
            // set a({a}) BRACED ; set b(\{a\}) ESCBRACE
            // array names a -> {a} ; array names b -> {a}
            // set v $b(\{a\}) -> ESCBRACE   (a substituting push read `b(a)`)
            // ```
            self.push_lit_exact(elem);
        }
    }

    /// Make the variable `name` a compiled local of the procedure, as a C
    /// compile procedure does for each variable word it compiles
    /// (`TclFindCompiledLocal`) even where it emits no access to it: the
    /// array an element names, nothing for a qualified name.
    pub(crate) fn intern_compiled_local(&mut self, name: &str) {
        if !self.compiles_locals() || is_qualified(name) || name.contains(['$', '[', '\\']) {
            return;
        }
        let base = split_array_ref(name).map_or(name, |(base, _)| base);
        self.lvt.intern(base);
    }

    /// Make the compiled locals of `script` locals of this procedure: the
    /// literal script of a command C compiles with its command, which this
    /// compiler leaves the command to run.
    pub(crate) fn intern_script_locals(&mut self, script: &str) {
        if !self.compiles_locals() {
            return;
        }
        let config = self.lexer_config();
        let memo = Rc::clone(self.script_locals.get_or_insert_with(Rc::default));
        let key = (script.to_owned(), config, self.dialect.map(|d| d.name));
        let cached = memo.borrow().get(&key).cloned();
        let names = cached.unwrap_or_else(|| {
            let ir = crate::lowering::lower_proc_body_module_for_bytecode(
                script,
                "",
                self.registry,
                config,
                self.dialect,
                false,
            );
            let cfg = crate::cfg_builder::build_cfg_codegen_with_registry_and_config(
                &ir,
                false,
                self.registry,
                config,
            );
            let mut ctx = CodegenCtx::new(true, &[], self.registry);
            ctx.script_locals = Some(Rc::clone(&memo));
            let asm = super::emitter::generate::generate(&mut ctx, &cfg.top_level, &[]);
            let names: Rc<[String]> = asm
                .lvt
                .entries()
                .iter()
                .filter(|name| asm.lvt.is_source_local(name))
                .cloned()
                .collect();
            memo.borrow_mut().insert(key, Rc::clone(&names));
            names
        });
        for name in names.iter() {
            self.intern_compiled_local(name);
        }
    }

    /// Emit load instructions for a variable reference.
    ///
    /// Proc context uses LVT-based opcodes; top-level uses stack-based.
    /// Array references are decomposed into base + element.
    pub fn load_var(&mut self, name: &str) {
        self.load_var_with_key(name, Self::push_array_key);
    }

    /// Emit load instructions for the variable `${name}`: nothing in a braced
    /// name substitutes, an array index included.
    pub(super) fn load_braced_var(&mut self, name: &str) {
        self.load_var_with_key(name, Self::push_lit_exact);
    }

    fn load_var_with_key(&mut self, name: &str, push_key: fn(&mut Self, &str)) {
        if self.compiles_locals() && !is_qualified(name) {
            if let Some((base, elem)) = split_array_ref(name) {
                let slot = self.lvt.intern(base);
                push_key(self, elem);
                self.emit_comment(
                    Op::LOAD_ARRAY1,
                    vec![Operand::Imm(bytecode_imm(slot))],
                    &format!("var \"{base}\""),
                );
            } else {
                let slot = self.lvt.intern(name);
                let op = if slot < 256 {
                    Op::LOAD_SCALAR1
                } else {
                    Op::LOAD_SCALAR4
                };
                self.emit_comment(
                    op,
                    vec![Operand::Imm(bytecode_imm(slot))],
                    &format!("var \"{name}\""),
                );
            }
        } else {
            // The name is already *resolved* (`parse_simple_var_ref` /
            // `SubstPart::Var` hand this method a variable name, never a word),
            // so it goes out verbatim for the same reason a store name does:
            // the VM must not word-substitute a name a second time and strip
            // its outer braces — `set {{}} Z; puts ${{}}` reads the variable
            // `{}` on tclsh 9.0.4 / 9.1, and substituting again reports
            // `can't read ""`. Only the element key still substitutes.
            //
            // Byte-exact, not `push_lit_verbatim`: a resolved name is not a
            // braced *word*, so its `\<newline>` bytes are name content and
            // must not collapse — see `push_lit_exact`.
            if let Some((base, elem)) = split_array_ref(name) {
                self.push_lit_exact(base);
                push_key(self, elem);
                self.emit(Op::LOAD_ARRAY_STK, vec![]);
            } else {
                self.push_lit_exact(name);
                self.emit(self.named_scalar_op(Op::LOAD_STK), vec![]);
            }
        }
    }

    /// Claim the local slot [`Self::store_var`] stores `name` into, where it
    /// stores into one.
    pub(crate) fn intern_store_slot(&mut self, name: &str) {
        if self.compiles_locals() && !is_qualified(name) {
            let base = split_array_ref(name).map_or(name, |(base, _)| base);
            self.lvt.intern(base);
        }
    }

    /// Emit store instructions for a variable reference.
    ///
    /// Caller must have pushed the value on TOS.  For proc bodies, uses
    /// `storeScalar1`/`storeArray1`.  For top-level, caller must have
    /// pushed name (and key for arrays) before the value.
    pub fn store_var(&mut self, name: &str) {
        if self.compiles_locals() && !is_qualified(name) {
            if let Some((base, _elem)) = split_array_ref(name) {
                let slot = self.lvt.intern(base);
                self.emit_comment(
                    Op::STORE_ARRAY1,
                    vec![Operand::Imm(bytecode_imm(slot))],
                    &format!("var \"{base}\""),
                );
            } else {
                let slot = self.lvt.intern(name);
                let op = if slot < 256 {
                    Op::STORE_SCALAR1
                } else {
                    Op::STORE_SCALAR4
                };
                self.emit_comment(
                    op,
                    vec![Operand::Imm(bytecode_imm(slot))],
                    &format!("var \"{name}\""),
                );
            }
        } else if is_array_ref(name) {
            self.emit(Op::STORE_ARRAY_STK, vec![]);
        } else {
            self.emit(self.named_scalar_op(Op::STORE_STK), vec![]);
        }
    }

    /// Whether a compiled `foreach` here uses `foreach_start4`.
    pub(crate) fn keeps_foreach_state_in_locals(&self) -> bool {
        self.compiles_locals() && self.vm_release().keeps_foreach_state_in_locals()
    }

    /// Emit incr bytecode, leaving the new value on TOS.
    ///
    /// Handles literal amounts (immediate or pushed), and variable
    /// amounts (load + incr).  For non-proc contexts, falls back to
    /// `invokeStk` when the amount is large or complex.
    ///
    /// `name` is a [resolved store name](CodegenCtx::store_target) and
    /// `key_is_literal` its element-key half — the same contract
    /// [`push_var_ref`](CodegenCtx::push_var_ref) documents, so a name the
    /// compiler already resolved is never word-substituted again by the VM.
    ///
    /// `amount_braced` says the amount word was braced: its text is then its
    /// value (`incr x {$n}` raises `expected integer but got "$n"`).
    pub fn emit_incr(
        &mut self,
        name: &str,
        key_is_literal: bool,
        amount: Option<&str>,
        amount_braced: bool,
    ) {
        if self.compiles_locals() && !is_qualified(name) {
            self.emit_incr_local(name, key_is_literal, amount, amount_braced);
        } else {
            self.emit_incr_global_or_array(name, key_is_literal, amount, amount_braced);
        }
    }

    /// `incr` against a local proc slot (LVT). An array element increments
    /// through the array's slot with its key on the stack (`incrArray1`), as
    /// C compiles it: naming a slot `a($k)` would increment an element whose
    /// key is the unsubstituted text.
    fn emit_incr_local(
        &mut self,
        name: &str,
        key_is_literal: bool,
        amount: Option<&str>,
        amount_braced: bool,
    ) {
        let (var, slot, imm_op, stk_op) = match split_array_ref(name) {
            Some((base, _)) => {
                let slot = self.lvt.intern(base);
                self.push_var_ref(name, key_is_literal);
                (base, slot, Op::INCR_ARRAY1_IMM, Op::INCR_ARRAY1)
            }
            None => (
                name,
                self.lvt.intern(name),
                Op::INCR_SCALAR1_IMM,
                Op::INCR_SCALAR1,
            ),
        };
        let comment = format!("var \"{var}\"");
        let immediate = match amount {
            None => Some(1),
            Some(amt) if is_integer_literal(amt) => self
                .parse_int_operand(amt)
                .filter(|imm| (-128..=127).contains(imm))
                .map(|imm| i32::try_from(imm).expect("incr literal fits in i32 after range check")),
            Some(_) => None,
        };
        if let Some(imm) = immediate {
            self.emit_comment(
                imm_op,
                vec![Operand::Imm(bytecode_imm(slot)), Operand::Imm(imm)],
                &comment,
            );
            return;
        }
        let amt = amount.expect("a missing amount is the immediate 1");
        if is_integer_literal(amt) {
            self.push_lit(amt);
        } else {
            // Any other amount is an ordinary word: a variable, a command
            // substitution, a compound or braced word, a non-decimal number.
            self.emit_word(amt, amount_braced);
        }
        self.emit_comment(stk_op, vec![Operand::Imm(bytecode_imm(slot))], &comment);
    }

    /// Push the `incr` target's name halves. A resolved name / array base is a
    /// finished literal and goes out verbatim (see
    /// [`push_var_ref`](CodegenCtx::push_var_ref)); an element key is built by
    /// [`push_array_key`](CodegenCtx::push_array_key) unless `key_is_literal`
    /// says it is finished too.
    fn push_incr_target(&mut self, name: &str, key_is_literal: bool) {
        match split_array_ref(name) {
            Some((base, elem)) => {
                self.push_lit_exact(base);
                if key_is_literal {
                    self.push_lit_exact(elem);
                } else {
                    self.push_array_key(elem);
                }
            }
            None => self.push_lit_exact(name),
        }
    }

    /// `incr` against a global / qualified / array element.
    fn emit_incr_global_or_array(
        &mut self,
        name: &str,
        key_is_literal: bool,
        amount: Option<&str>,
        amount_braced: bool,
    ) {
        let is_array = split_array_ref(name).is_some();
        let step = |ctx: &mut Self, imm: i32| {
            let op = if is_array {
                Op::INCR_ARRAY_STK_IMM
            } else {
                ctx.named_scalar_op(Op::INCR_STK_IMM)
            };
            ctx.emit(op, vec![Operand::Imm(imm)]);
        };
        match amount {
            None => {
                self.push_incr_target(name, key_is_literal);
                step(self, 1);
            }
            Some(amt) if is_integer_literal(amt) => {
                match self.parse_int_operand(amt) {
                    Some(imm) if (-128..=127).contains(&imm) => {
                        self.push_incr_target(name, key_is_literal);
                        step(
                            self,
                            i32::try_from(imm).expect("incr literal fits in i32 after range check"),
                        );
                    }
                    // Out of the immediate range (or unparseable) — the generic
                    // `incr` invoke.
                    _ => self.invoke_incr_fallback(name, key_is_literal, amt, amount_braced),
                }
            }
            Some(amt) => {
                let var_ref = parse_simple_var_ref(amt, self.braced_var);
                if let (false, false, Some(vr)) = (is_array, amount_braced, var_ref) {
                    self.push_incr_target(name, key_is_literal);
                    self.load_braced_var(vr);
                    self.emit(self.named_scalar_op(Op::INCR_STK), vec![]);
                } else {
                    self.invoke_incr_fallback(name, key_is_literal, amt, amount_braced);
                }
            }
        }
    }

    /// Fallback: emit `incr name amt` as a generic invokeStk1 — the shape an
    /// out-of-immediate-range or non-literal amount takes.
    ///
    /// The name word must reach the command *already resolved*. Pushing a
    /// [resolved store name](CodegenCtx::store_target) through the plain
    /// `push_lit` path sends it back through the VM's `subst_word`, which
    /// re-substitutes a base whose escapes the compiler has already decoded:
    /// `incr a\133b\135($i) 999` names the array `a[b]`, and re-substituting
    /// `a[b]($i)` executed the command `b` and incremented the array `a7`.
    /// tclsh 8.4.20 / 8.5.19 / 8.6.16 / 9.0.4 / 9.1 all agree:
    ///
    /// ```text
    /// proc b {} { puts "BOOM-b-ran" ; return 7 }
    /// set i K ; set a\133b\135(K) 5 ; incr a\133b\135($i) 999
    /// -> array `a[b]` (4 bytes) is `K 1004`, and `b` never runs
    /// ```
    ///
    /// So the halves are pushed separately — the resolved base verbatim, the
    /// live key as [`push_array_key`](Self::push_array_key) builds it — and joined into the one word
    /// the command takes. A fully resolved name (the scalar case, and any
    /// braced or escape-only target) is a single verbatim push as before.
    fn invoke_incr_fallback(
        &mut self,
        name: &str,
        key_is_literal: bool,
        amt: &str,
        amount_braced: bool,
    ) {
        self.push_lit("incr");
        match split_array_ref(name) {
            Some((base, elem)) if !key_is_literal => {
                self.push_lit_exact(base);
                self.push_lit_exact("(");
                self.push_array_key(elem);
                self.push_lit_exact(")");
                self.emit(Op::STR_CONCAT1, vec![Operand::Imm(4)]);
            }
            _ => self.push_lit_exact(name),
        }
        self.emit_word(amt, amount_braced);
        self.emit_comment(Op::INVOKE_STK1, vec![Operand::Imm(3)], "incr");
    }
}

// Reference parsing.

/// Extract variable name from a normalised `${var}` reference, under the
/// target release's `${…}` close rule.
///
/// The lowering pass normalises actual variable substitutions to
/// `${varname}`; bare `$varname` (from braced literals like `{$x}`)
/// is left as-is.  Only the `${...}` form is treated as a resolvable
/// reference.
///
/// `style` is the release-aware `Tcl_ParseVarName` brace rule, resolved
/// through the shared owner [`tcl_lexer::braced_var_name_end`] rather than
/// re-scanned here. Walking brace *depth* and requiring the first balanced
/// close to be the final byte is the **9.x** rule; `helpers::parse_subst_template`
/// would then be reading the same encoding under the **8.x** first-`}` rule.
/// Two decoders reading one encoding under two different releases' rules
/// invert the outcome rather than merely getting it wrong.
///
/// The whole value must be the reference: a trailing byte after the name's
/// closer means this word is `${…}` followed by literal text, which is not a
/// simple variable load. Under 9.x that still admits nested references like
/// `${::a(${::a(1)})}`, because the nesting rule consumes the inner pairs.
///
/// An unterminated name yields `None`: there is no reference to load, and the
/// caller's fallback path re-reads the word. The shared owner reports
/// [`tcl_lexer::BracedVarEnd::Unterminated`] so no consumer has to invent its
/// own recovery.
///
/// Both wrong values of `style` are real defects — do not "simplify" this
/// parameter away in either direction.
///
/// Pinning it to `Tcl9Nesting` lets an 8.x compile accept `${a{b}c}` as one
/// reference to `a{b}c`; five tests fail.
///
/// Pinning it to `FirstClose` is **not** merely pessimal, which an earlier
/// revision of this comment claimed. Declining here forfeits the direct load
/// and hands the word to the runtime fallback, and that fallback is only
/// equivalent when the *name* survives ordinary word substitution unchanged.
/// It does not always:
///
/// ```tcl
/// set {{}} V
/// puts ${{}}          ;# 9.0: V   — with FirstClose: can't read "{}"
/// set {a\}b} K
/// set arr(K) V
/// puts $arr(${a\}b})  ;# 9.0: V   — with FirstClose: can't read "a"
/// ```
///
/// A leading `{` and an embedded `\}` both fail to round-trip through the
/// fallback, so declining loses the name rather than merely costing a fast
/// path. Declining is safe *only* where the fallback is equivalent, and these
/// are the counterexamples.
#[must_use]
pub fn parse_simple_var_ref(value: &str, style: tcl_dialect::BracedVarStyle) -> Option<&str> {
    let rest = value.strip_prefix("${")?;
    // `2` is the byte just past the `${`, i.e. where the name starts.
    match tcl_lexer::braced_var_name_end(value.as_bytes(), 2, style) {
        // The closer must be the final byte; anything after it makes the word
        // a concatenation rather than one whole reference.
        tcl_lexer::BracedVarEnd::Closed(end) if end == value.len() - 1 => Some(&rest[..end - 2]),
        _ => None,
    }
}

// There is deliberately no `$={name}` "braced scalar" marker decoded here.
//
// Nothing in this workspace produces that spelling — the segmenter re-spells a
// braced variable word verbatim from source (`${…}`, see
// `segmenter::word_piece`), and nothing writes a `$=` prefix — so every word
// reaching such a decoder would be the user's own text, in which `$={y}` is
// literal in every supported release:
//
// ```tcl
// set y hi
// puts $={y}     ;# 8.4-9.0: $={y}
// ```
//
// (`$` is only a substitution trigger before a name character, and `=` is not
// one; `Tcl_ParseVarName`, tmp/tcl9.0.4/generic/tclParse.c.) Decoding it would
// be wrong code: a whole-word `$={name}` would load the variable `name`
// instead of pushing the literal, and no real program could tell the two
// readings apart, so no corpus test would catch it.
//
// The form such a marker would spell, `${a(1)}`, reaches
// `parse_simple_var_ref` and `load_var`, which agree with both tclsh oracles
// (`set {a(1)} S; array set a {1 A}; puts ${a(1)}` → `A`, because
// `TclObjLookupVar` parses the parens out of the *name* at lookup time).
//
// Do not introduce a marker in the `$…` space: any spelling a user can type
// collides with real source. An internal marker needs an out-of-band channel
// (an IR node or a word flag), not a string prefix.

/// Check if a string is an integer literal (optionally negative).
fn is_integer_literal(s: &str) -> bool {
    let s = s.strip_prefix('-').unwrap_or(s);
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen::{CodegenCtx, Op};
    use tcl_registry::CommandRegistry;

    #[allow(clippy::unnecessary_wraps)] // test callback follows ConstFoldFn
    fn owned_list_fold(args: &[&str]) -> Option<String> {
        Some(format!("owned:{}", args.join(",")))
    }

    /// Tcl 8.4.20 through 9.1.0 read the key `$a:b` as `$a` then text `:b`,
    /// so the key is built from `a`'s value and `:b`, not loaded from `a:b`.
    #[test]
    fn array_key_bare_name_ends_at_a_lone_colon() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.push_array_key("$a:b");
        let literals = ctx.literals.entries();
        assert!(literals.iter().any(|lit| lit == "a"));
        assert!(literals.iter().any(|lit| lit == ":b"));
        assert!(!literals.iter().any(|lit| lit == "a:b"));
    }

    /// The owned registry decides the fold: the route a command declares,
    /// whatever callback sits beside it, and with the route declined, the
    /// callback.
    #[test]
    fn value_fold_runs_the_owned_registry_route_or_its_callback() {
        let mut registry = CommandRegistry::build_default();
        let mut list = registry.get("list").expect("list spec").clone();
        list.const_fold = Some(owned_list_fold);
        registry.insert(list.clone());

        let mut ctx = CodegenCtx::new(false, &[], &registry);
        assert!(ctx.try_emit_constant_fold("[list a b]"));
        assert!(ctx.literals.entries().iter().any(|lit| lit == "a b"));

        list.semantics = tcl_registry::value_transfer::SemanticsDeclaration::Declined;
        registry.insert(list);
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        assert!(ctx.try_emit_constant_fold("[list a b]"));
        assert!(ctx.literals.entries().iter().any(|lit| lit == "owned:a,b"));
        assert_eq!(
            ctx.command_binding_requirements,
            [tcl_runtime_api::CommandBindingIdentity::new("list", "list")]
                .into_iter()
                .collect()
        );
    }

    /// A command whose owned registry declines its route and drops its
    /// callback has nothing to fold through.
    #[test]
    fn value_fold_obeys_owned_registry_removal_for_every_old_fast_path() {
        let mut registry = CommandRegistry::build_default();
        let declined = tcl_registry::value_transfer::SemanticsDeclaration::Declined;

        let mut list = registry.get("list").expect("list spec").clone();
        list.const_fold = None;
        list.semantics = declined;
        registry.insert(list);

        let mut format = registry.get("format").expect("format spec").clone();
        format.const_fold_versioned = None;
        format.semantics = declined;
        registry.insert(format);

        let mut dict = registry.get("dict").expect("dict spec").clone();
        let mut subcommands = dict.subcommands.to_vec();
        subcommands
            .iter_mut()
            .find(|sub| sub.name == "create")
            .expect("dict create spec")
            .const_fold = None;
        dict.subcommands = Box::leak(subcommands.into_boxed_slice());
        registry.insert(dict);

        for value in [
            "[list a b]",
            "[format {%s} value]",
            "[dict create key value]",
        ] {
            let mut ctx = CodegenCtx::new(false, &[], &registry);
            assert!(
                !ctx.try_emit_constant_fold(value),
                "owned registry disabled the fold for {value}"
            );
            assert!(ctx.instructions.is_empty(), "partial emission for {value}");
        }
    }

    /// `[list …]` of literal words is the list object C's `TclCompileListCmd`
    /// pushes (and `[list]` its empty string), while another fold whose
    /// literal a release would compile apart from its list result is left to
    /// the command: on 8.6 `end-2147483649` is such a word.
    #[test]
    fn a_folded_list_pushes_a_list_and_a_word_read_apart_stays_unfolded() {
        let registry = CommandRegistry::build_default();
        let pushed = |value: &str| {
            let mut ctx = CodegenCtx::new(false, &[], &registry);
            assert!(ctx.try_emit_constant_fold(value), "{value}");
            ctx.instructions
                .iter()
                .find(|i| matches!(i.op, Op::PUSH1 | Op::PUSH4))
                .map(|i| i.literal_rep == tcl_bytecode::LiteralRep::List)
        };
        assert_eq!(pushed("[list a {b c}]"), Some(true));
        assert_eq!(pushed("[list]"), Some(false));
        assert_eq!(pushed("[llength [list a b]]"), Some(false));

        let profile = |name: &str| {
            Some(tcl_registry::model::ingress::resolve_environment(name).analyser_profile())
        };
        let lrange = "[lrange {string range abc 0 end-2147483649} 0 end]";
        let mut v86 = CodegenCtx::new(false, &[], &registry);
        v86.dialect = profile("tcl8.6");
        assert!(!v86.try_emit_constant_fold(lrange));
        assert!(v86.try_emit_constant_fold("[list string range abc 0 end-2147483649]"));
        let mut v90 = CodegenCtx::new(false, &[], &registry);
        v90.dialect = profile("tcl9.0");
        assert!(v90.try_emit_constant_fold(lrange));
    }

    #[test]
    fn nested_value_fold_retains_every_resolved_command_binding() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        assert!(ctx.try_emit_constant_fold("[llength [list a b]]"));
        for name in ["list", "llength"] {
            assert!(
                ctx.command_binding_requirements
                    .contains(&tcl_runtime_api::CommandBindingIdentity::new(name, name)),
                "missing {name} dependency: {:?}",
                ctx.command_binding_requirements
            );
        }
    }

    #[test]
    fn consumed_value_fold_retains_an_executable_replay_boundary() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        assert!(ctx.try_emit_constant_fold("[list a b]"));

        let start = &ctx.instructions[0];
        assert_eq!(start.op, Op::START_CMD);
        assert_eq!(start.source_cmd_text, "list a b");
        assert_eq!(
            start.source_command_boundary,
            super::super::SourceCommandBoundary::InlineReplay,
            "an inline replay point is not a new outer source-command owner",
        );
        let end = match start.operands.first() {
            Some(Operand::Label(label)) => label,
            other => panic!("fold boundary has no continuation: {other:?}"),
        };
        assert_eq!(ctx.label_positions.get(end), Some(&ctx.instructions.len()));
        assert!(
            ctx.instructions
                .iter()
                .find(|instruction| matches!(instruction.op, Op::PUSH1 | Op::PUSH4))
                .expect("folded literal push")
                .literal_rep
                != tcl_bytecode::LiteralRep::Word,
            "a folded command result is already a final Tcl value",
        );
    }

    #[test]
    fn folded_dict_payload_is_verbatim_before_verification() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        assert!(ctx.try_emit_constant_fold("[dict create {[missing]} {${value}}]"));

        let push = ctx
            .instructions
            .iter()
            .find(|instruction| matches!(instruction.op, Op::PUSH1 | Op::PUSH4))
            .expect("dict payload push");
        assert_eq!(push.literal_rep, tcl_bytecode::LiteralRep::Verbatim);
        assert!(
            ctx.instructions
                .iter()
                .any(|instruction| instruction.op == Op::VERIFY_DICT)
        );
    }

    // split_array_ref.

    #[test]
    fn split_array_ref_basic() {
        assert_eq!(split_array_ref("arr(key)"), Some(("arr", "key")));
    }

    #[test]
    fn split_array_ref_no_parens() {
        assert_eq!(split_array_ref("scalar"), None);
    }

    #[test]
    fn split_array_ref_nested() {
        assert_eq!(split_array_ref("arr(${inner})"), Some(("arr", "${inner}")));
    }

    /// The owner's edge cases hold through this facade:
    /// both halves may be empty, and a `(` with nothing closing it is not a
    /// reference. A local re-spelling that adds a "base must be non-empty"
    /// test would silently demote `set (x) 5` to a scalar.
    #[test]
    fn split_array_ref_matches_the_owners_edges() {
        assert_eq!(split_array_ref("(x)"), Some(("", "x")));
        assert_eq!(split_array_ref("arr()"), Some(("arr", "")));
        assert_eq!(split_array_ref("()"), Some(("", "")));
        assert_eq!(split_array_ref(")"), None);
        assert_eq!(split_array_ref("a(b"), None);
        assert!(is_array_ref("(x)"));
    }

    // is_array_ref, is_qualified.

    #[test]
    fn is_array_ref_yes() {
        assert!(is_array_ref("a(1)"));
    }

    #[test]
    fn is_array_ref_no() {
        assert!(!is_array_ref("x"));
    }

    #[test]
    fn is_qualified_yes() {
        assert!(is_qualified("::foo"));
    }

    #[test]
    fn is_qualified_no() {
        assert!(!is_qualified("foo"));
    }

    // parse_simple_var_ref.

    #[test]
    fn parse_simple_var_ref_basic() {
        assert_eq!(
            parse_simple_var_ref("${x}", tcl_dialect::BracedVarStyle::default()),
            Some("x")
        );
    }

    #[test]
    fn parse_simple_var_ref_qualified() {
        assert_eq!(
            parse_simple_var_ref("${::foo}", tcl_dialect::BracedVarStyle::default()),
            Some("::foo")
        );
    }

    #[test]
    fn parse_simple_var_ref_nested() {
        assert_eq!(
            parse_simple_var_ref("${::a(${::a(1)})}", tcl_dialect::BracedVarStyle::default()),
            Some("::a(${::a(1)})")
        );
    }

    #[test]
    fn parse_simple_var_ref_bare_dollar() {
        assert_eq!(
            parse_simple_var_ref("$x", tcl_dialect::BracedVarStyle::default()),
            None
        );
    }

    #[test]
    fn parse_simple_var_ref_no_close() {
        assert_eq!(
            parse_simple_var_ref("${x", tcl_dialect::BracedVarStyle::default()),
            None
        );
    }

    // The `$={name}` spelling is not a marker.

    /// A whole word spelt `$={name}` is the *user's* literal text — `=` is not
    /// a name character, so `Tcl_ParseVarName` never starts a substitution
    /// there and both tclsh oracles print `$={y}` for `puts $={y}`. Treating
    /// it as a "braced scalar" marker would compile it to
    /// `push "y"; loadStk`, silently reading a variable.
    #[test]
    fn dollar_equals_word_is_a_literal_not_a_variable_load() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &["y"], &registry);
        ctx.emit_value("$={y}", true);
        assert_eq!(
            ctx.instructions.iter().map(|i| i.op).collect::<Vec<_>>(),
            vec![Op::PUSH1],
            "`$={{y}}` must be pushed whole, not decoded as a variable load"
        );
        assert!(ctx.literals.entries().iter().any(|l| l == "$={y}"));
        // The real braced form still loads.
        let mut ctx = CodegenCtx::new(true, &["y"], &registry);
        ctx.emit_value("${y}", true);
        assert_eq!(
            ctx.instructions.iter().map(|i| i.op).collect::<Vec<_>>(),
            vec![Op::LOAD_SCALAR1],
        );
    }

    // is_integer_literal.

    #[test]
    fn integer_literal_positive() {
        assert!(is_integer_literal("42"));
    }

    #[test]
    fn integer_literal_negative() {
        assert!(is_integer_literal("-7"));
    }

    #[test]
    fn integer_literal_non_integer() {
        assert!(!is_integer_literal("abc"));
        assert!(!is_integer_literal(""));
    }

    // CodegenCtx value emission.

    #[test]
    fn push_lit_dedup() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.push_lit("hello");
        ctx.push_lit("hello"); // dedup
        assert_eq!(ctx.literals.len(), 1);
        assert_eq!(ctx.instructions.len(), 2);
        // Both should reference index 0
        assert_eq!(
            ctx.instructions[0].operands[0],
            super::super::Operand::Imm(0)
        );
        assert_eq!(
            ctx.instructions[1].operands[0],
            super::super::Operand::Imm(0)
        );
    }

    #[test]
    fn push_lit_no_dedup_creates_fresh_slot() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.push_lit_no_dedup("x");
        ctx.push_lit_no_dedup("x");
        assert_eq!(ctx.literals.len(), 2); // two distinct slots
    }

    #[test]
    fn load_var_scalar_proc() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &["x"], &registry);
        ctx.load_var("x");
        assert_eq!(ctx.instructions.len(), 1);
        assert_eq!(ctx.instructions[0].op, Op::LOAD_SCALAR1);
        assert_eq!(
            ctx.instructions[0].operands[0],
            super::super::Operand::Imm(0)
        );
    }

    #[test]
    fn load_var_scalar_toplevel() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.load_var("x");
        assert_eq!(ctx.instructions.len(), 2); // push name + loadStk
        assert_eq!(ctx.instructions[0].op, Op::PUSH1); // push "x"
        assert_eq!(ctx.instructions[1].op, Op::LOAD_STK);
    }

    #[test]
    fn load_var_array_proc() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.load_var("arr(key)");
        // Should intern "arr", push_lit "key", then LOAD_ARRAY1
        assert_eq!(ctx.instructions.last().unwrap().op, Op::LOAD_ARRAY1);
    }

    #[test]
    fn load_var_array_toplevel() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.load_var("arr(key)");
        // push "arr", push "key", LOAD_ARRAY_STK
        assert_eq!(ctx.instructions.last().unwrap().op, Op::LOAD_ARRAY_STK);
    }

    #[test]
    fn load_var_qualified_in_proc() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.load_var("::global_var");
        // Qualified vars always use stack-based ops
        assert_eq!(ctx.instructions.last().unwrap().op, Op::LOAD_STK);
    }

    #[test]
    fn store_var_proc() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &["x"], &registry);
        ctx.store_var("x");
        assert_eq!(ctx.instructions[0].op, Op::STORE_SCALAR1);
    }

    #[test]
    fn store_var_toplevel() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.store_var("x");
        assert_eq!(ctx.instructions[0].op, Op::STORE_STK);
    }

    #[test]
    fn emit_incr_default_proc() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &["x"], &registry);
        ctx.emit_incr("x", true, None, false);
        assert_eq!(ctx.instructions[0].op, Op::INCR_SCALAR1_IMM);
        // operands: slot 0, imm 1
        assert_eq!(
            ctx.instructions[0].operands[1],
            super::super::Operand::Imm(1)
        );
    }

    #[test]
    fn emit_incr_literal_amount_proc() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &["x"], &registry);
        ctx.emit_incr("x", true, Some("5"), false);
        assert_eq!(ctx.instructions[0].op, Op::INCR_SCALAR1_IMM);
        assert_eq!(
            ctx.instructions[0].operands[1],
            super::super::Operand::Imm(5)
        );
    }

    #[test]
    fn emit_incr_large_amount_proc() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &["x"], &registry);
        ctx.emit_incr("x", true, Some("999"), false);
        // Large amount → push_lit + INCR_SCALAR1
        assert_eq!(ctx.instructions[0].op, Op::PUSH1); // push "999"
        assert_eq!(ctx.instructions[1].op, Op::INCR_SCALAR1);
    }

    #[test]
    fn emit_incr_default_toplevel() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.emit_incr("x", true, None, false);
        // push "x" then INCR_STK_IMM
        assert_eq!(ctx.instructions[0].op, Op::PUSH1);
        assert_eq!(ctx.instructions[1].op, Op::INCR_STK_IMM);
    }

    #[test]
    fn emit_incr_large_amount_toplevel() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.emit_incr("x", true, Some("999"), false);
        // Large → invokeStk fallback
        assert!(ctx.instructions.iter().any(|i| i.op == Op::INVOKE_STK1));
    }

    #[test]
    fn begin_end_command() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        // First command — no startCommand emitted
        ctx.begin_command(1);
        assert!(ctx.start_cmd_end_label.is_none());
        assert_eq!(ctx.cmd_index, 1);
        ctx.push_lit("1");
        ctx.end_command();

        // Second command — startCommand emitted
        ctx.begin_command(1);
        assert!(ctx.start_cmd_end_label.is_some());
        assert_eq!(ctx.cmd_index, 2);
        assert_eq!(ctx.instructions[1].op, Op::START_CMD);
        ctx.end_command();
    }

    #[test]
    fn needs_stk_var_ref_cases() {
        // Top-level always needs stack
        assert!(needs_stk_var_ref("x", false));
        // Proc scalar doesn't
        assert!(!needs_stk_var_ref("x", true));
        // Proc qualified does
        assert!(needs_stk_var_ref("::x", true));
        // Proc array does (for key)
        assert!(needs_stk_var_ref("a(1)", true));
    }
}
