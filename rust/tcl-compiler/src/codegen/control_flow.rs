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

//! Catch/try/error handling control flow emission.
//!
//! Extends [`CodegenCtx`] with methods for emitting `beginCatch4`/`endCatch`
//! bytecodes for `catch` and `try` commands.

use std::borrow::Cow;

use tcl_bytecode::ErrorStackContext;
use tcl_registry::completion::CompletionCode;
use tcl_registry::hooks::{CodegenHookId, InlineCodegenHookId, LoweringHookId};
use tcl_registry::private_tcl_namespaces::classify_private_tcl_namespace_call;
use tcl_registry::release_compilation::CompileWord;
use tcl_registry::shipped_ensembles::literal_member_word;
use tcl_registry::value_transfer::completion::{
    ReturnCompletion, ReturnDecoding, ReturnWord, decode_return,
};
use tcl_registry::{CommandRegistry, Traits, TryClauseKind, TryControlInvocation};
use tcl_runtime_api::completion_options::ControlOptionPolicy;

use crate::cfg::Function as CfgFunction;
use crate::expr_ast::{BinOp, ExprNode};
use crate::ir::Statement;

use super::cmd_subst::{is_pure_cmd_subst, parse_cmd_parts, parse_cmd_parts_expand};
use super::values::{is_qualified, needs_stk_var_ref};
use super::{CodegenCtx, InlineLoop, Op, Operand, bytecode_imm};

// Constant expression error detection

/// Detect compile-time expression errors (e.g. divide by zero).
///
/// Returns `(error_message, error_options_string)` when the AST is a
/// fully constant expression that would raise a known error at runtime.
#[must_use]
pub fn detect_const_expr_error(node: &ExprNode) -> Option<(String, String)> {
    // Only an integer dividend divides by zero: `1.0/0` is `Inf` and `1.0%0`
    // a floating-point operand error, so anything but decimal digits is left
    // to run.
    if let ExprNode::Binary { op, left, right } = node
        && matches!(op, BinOp::Div | BinOp::Mod)
        && let (ExprNode::Literal { text: lv, .. }, ExprNode::Literal { text: rv, .. }) =
            (left.as_ref(), right.as_ref())
        && !lv.is_empty()
        && lv.bytes().all(|byte| byte.is_ascii_digit())
        && rv == "0"
    {
        return Some((
            "divide by zero".to_owned(),
            "-code 1 -level 0 -errorcode {ARITH DIVZERO {divide by zero}}".to_owned(),
        ));
    }
    None
}

/// Whether a body script is a straight-line sequence of simple commands the
/// inline `dict for` emitter can compile — no nested control flow (which needs
/// its own blocks), no loop jumps (which need loop-exception routing we
/// don't emit yet), and no nested definitions.
///
/// The loop-jump set is the registry's [`Traits::BREAKS_LOOP`] /
/// [`Traits::CONTINUES_LOOP`] classification, matched against the raw
/// head word (a `::`-qualified spelling never matched the retired
/// hardcoded names, so it stays straight-line).
fn is_straight_line_body(script: &crate::ir::Script, registry: &CommandRegistry) -> bool {
    script.statements.iter().all(|s| {
        // Reject nested control flow (needs its own blocks), opaque body
        // commands, frame shifts, and `break`/`continue` (need loop-exception
        // routing we don't emit). Everything else — assignments, plain calls,
        // `return` — is straight-line and emits inline.
        match s {
            Statement::If { .. }
            | Statement::For { .. }
            | Statement::While { .. }
            | Statement::Foreach { .. }
            | Statement::Catch { .. }
            | Statement::Try { .. }
            | Statement::Switch { .. }
            | Statement::Block { .. }
            | Statement::UpFrame { .. }
            | Statement::Barrier { .. } => false,
            Statement::Call { command, .. } => !registry.get(command).is_some_and(|spec| {
                spec.name == command.as_str()
                    && spec
                        .traits
                        .intersects(Traits::BREAKS_LOOP | Traits::CONTINUES_LOOP)
            }),
            _ => true,
        }
    })
}

#[derive(Clone, Copy)]
enum InlineBodyEmitter {
    Catch,
    TryHandler,
}

struct TryHandlerBindings<'word> {
    body_index: usize,
    handler_body_index: usize,
    result_var: Option<Cow<'word, str>>,
    options_var: Option<Cow<'word, str>>,
}

/// Whether a value already resolved by Tcl's word/list grammar can safely use
/// the procedure-local scalar bytecodes emitted by the narrow catch/try
/// specialisers. Other valid Tcl variable names (qualified names, arrays, and
/// names requiring quoting) stay on the generic runtime path.
pub(super) fn is_inline_local_scalar_name(name: &str) -> bool {
    crate::value_shapes::is_static_var_word(name) && !is_qualified(name)
}

/// Whether the release's compiler binds the variable name `name` to a
/// procedure-local scalar (`TclLocalScalar`): no namespace separator anywhere
/// and no array element.
fn is_release_local_scalar_name(name: &str) -> bool {
    !name.contains("::") && !super::values::is_array_ref(name)
}

/// One word of a command as the release's compiler sees it.
#[derive(Clone, Copy)]
struct ReleaseWord<'a> {
    text: &'a str,
    braced: bool,
}

impl ReleaseWord<'_> {
    /// Known at compile time (`TclWordKnownAtCompileTime`): no variable or
    /// command substitution.
    fn known(self) -> bool {
        !tcl_syntax::naming::word_is_dynamic(self.text, self.braced)
    }

    /// One text token (`TCL_TOKEN_SIMPLE_WORD`): known, and no backslash
    /// substitution either.
    fn simple(self) -> bool {
        self.known() && (self.braced || !self.text.contains('\\'))
    }
}

/// Parse a `dict for`/`dict map` variable-list word by the Tcl list grammar
/// and return the two loop-variable names when it is exactly a two-element
/// list of *plain* names — not qualified (`::`), not an array element (`(`),
/// and not needing list quoting (whitespace/empty/backslash). Returns `None` (inline
/// emitter bails to the runtime invoke) otherwise, so a 1-element list like
/// `{{a b}}` errors at runtime instead of being miscompiled as two vars, and a
/// spaced name like `{{a b} v}` keeps its runtime semantics.
fn is_two_plain_names(vars_text: &str) -> Option<[String; 2]> {
    let elems = super::helpers::split_list_simple(vars_text);
    let [a, b] = <[String; 2]>::try_from(elems).ok()?;
    for v in [&a, &b] {
        if v.is_empty()
            || is_qualified(v)
            || v.contains(['(', '\\'])
            || v.chars().any(char::is_whitespace)
        {
            return None;
        }
    }
    Some([a, b])
}

// CodegenCtx methods

/// Instruction indices in [`CodegenCtx::emit_dict_map`] whose slot operands are
/// emitted with a placeholder and back-patched once the result and iterator
/// temps are interned (they take the highest slots, after the body's locals).
struct DictMapPatch {
    res_store: usize,
    dict_first: usize,
    dict_set: usize,
    dict_next: usize,
    unset_it_err: usize,
    unset_res_err: usize,
    unset_it_exit: usize,
    res_load: usize,
    unset_res_exit: usize,
}

impl CodegenCtx<'_> {
    /// The mask of variable words a `catch` the release compiles binds as
    /// locals; `None` where the release runs the command instead.
    fn release_compiled_catch(&mut self, command: &str, words: &[ReleaseWord<'_>]) -> Option<u8> {
        let admitted = self.release_admits_arity(command, words.len());
        let mask = admitted
            .then(|| self.release_compiles_catch(words))
            .flatten();
        // A procedure body's `catch` makes each variable a local
        // (`LocalScalarFromToken`: an element names its array's, and
        // stops the compile), and compiles a literal script with it.
        if admitted && self.compiles_locals() {
            for var in words.iter().skip(1) {
                if !var.simple() || is_qualified(var.text) {
                    break;
                }
                self.intern_compiled_local(var.text);
                if super::values::is_array_ref(var.text) {
                    break;
                }
            }
        }
        if mask == Some(0)
            && let Some(script) = words.first().filter(|script| script.simple())
        {
            self.intern_script_locals(script.text);
        }
        mask
    }

    /// How the release compiles a generic invocation of `command` it compiles
    /// where the VM leaves the command to run, following C's
    /// `TclCompileCatchCmd`, `TclCompileTryCmd` and `TclCompileForCmd`. Their
    /// script word, when it is not one literal, compiles through
    /// `TclCompileCmdWord`, whose `INST_EVAL_STK` compiles the value whatever
    /// it holds, and a compiled `try` binds the variables of the clause that
    /// matched where the command binds those of the clause whose script runs.
    /// Measured on tclsh 8.6.18, where a canonical list a command evaluates
    /// directly reads a literal index apart: `catch $b r`, `try $b` and
    /// `for $b {0} {} {}` in a procedure compile `$b`, `lmap x {1} $b` or
    /// `catch $b ::r` does not.
    ///
    /// The release compiles none of these in a command it evaluates directly,
    /// and binds a handler or result variable only to a local of a procedure
    /// body; a script `eval` compiles in a procedure frame can bind one of the
    /// procedure's existing locals, which the VM checks as the command runs.
    pub(crate) fn release_compiled(
        &mut self,
        command: &str,
        args: &[(&str, bool)],
    ) -> Option<tcl_bytecode::ReleaseCompiled> {
        if self.plain_command_dispatch || self.in_direct_command() {
            return None;
        }
        let words: Vec<ReleaseWord<'_>> = args
            .iter()
            .map(|&(text, braced)| ReleaseWord { text, braced })
            .collect();
        let arg_refs: Vec<&str> = args.iter().map(|&(text, _)| text).collect();
        if let Some(identity) = self.release_compiles_array_set(command, &words) {
            let binding = self
                .command_binding_identity(command, identity)
                .with_member(literal_member_word(identity, &arg_refs));
            let shape = self.invocation_shape(&arg_refs, |index| args[index].1);
            self.require_invocation_binding(&binding, &shape);
            return Some(tcl_bytecode::ReleaseCompiled {
                script_word: None,
                frame_local_words: 0,
                in_procedure_only: true,
            });
        }
        // As the inline specialisations: the registry's hook for this
        // invocation, its binding retained so a later redefinition recompiles.
        let resolved =
            self.registry
                .resolve_call(command, &arg_refs, self.registry.own_surface_query())?;
        if resolved.spec.name != command
            && (resolved.lowering_hook != Some(LoweringHookId::Switch)
                || command.strip_prefix("::") != Some(resolved.spec.name))
        {
            return None;
        }
        let binding = self
            .command_binding_identity(command, resolved.spec.name)
            .with_member(literal_member_word(resolved.spec.name, &arg_refs));
        if self.release_compiles_variable_command(&resolved, &words) {
            if !self.release_admits_arity(command, args.len()) {
                return None;
            }
            let shape = self.invocation_shape(&arg_refs, |index| args[index].1);
            self.require_invocation_binding(&binding, &shape);
            return Some(tcl_bytecode::ReleaseCompiled {
                script_word: None,
                frame_local_words: 0,
                in_procedure_only: false,
            });
        }
        let mut in_procedure_only = false;
        let frame_local_words = match resolved.lowering_hook {
            Some(LoweringHookId::Catch) => self.release_compiled_catch(command, &words),
            Some(LoweringHookId::Try) => {
                let invocation = self.try_control_invocation_for_codegen(command, &arg_refs)?;
                self.release_compiles_try(&words, &invocation).then(|| {
                    self.intern_try_variables(&invocation, &arg_refs);
                    0
                })
            }
            // `TclCompileSwitchCmd` compiles each body of a form it takes,
            // making its locals, and the command logs no error of its own.
            Some(LoweringHookId::Switch) => {
                let compile_words: Vec<CompileWord<'_>> = words
                    .iter()
                    .map(|word| CompileWord {
                        text: word.text,
                        literal: word.simple(),
                    })
                    .collect();
                let bodies = tcl_registry::release_compilation::compiled_switch_scripts(
                    self.vm_release(),
                    &compile_words,
                )?;
                if self.compiles_locals() {
                    for body in bodies {
                        self.intern_script_locals(body);
                    }
                }
                Some(0)
            }
            Some(LoweringHookId::For) => matches!(words.as_slice(), [_, test, next, body]
                    if test.simple() && next.simple() && body.simple())
            .then_some(0),
            // `TclCompileWhileCmd` compiles a braced test with any body.
            Some(LoweringHookId::While) => {
                matches!(words.as_slice(), [test, _] if test.simple()).then_some(0)
            }
            _ => {
                in_procedure_only = self.release_each_loop_needs_proc(command, &words)?;
                Some(0)
            }
        }?;
        let shape = self.invocation_shape(&arg_refs, |index| args[index].1);
        self.require_invocation_binding(&binding, &shape);
        Some(tcl_bytecode::ReleaseCompiled {
            script_word: words
                .first()
                .is_some_and(|script| !script.simple())
                .then_some(1),
            frame_local_words,
            in_procedure_only,
        })
    }

    /// Whether the release compiles an evaluated `set`, `unset`, `incr` or
    /// `lappend` of `words` to instructions that find a variable of
    /// the procedure by its slot, which the command then does too.
    fn release_compiles_variable_command(
        &self,
        resolved: &tcl_registry::ResolvedCall<'_>,
        words: &[ReleaseWord<'_>],
    ) -> bool {
        let literal = words.iter().all(|word| word.simple());
        let release = self.vm_release();
        match resolved.lowering_hook {
            Some(LoweringHookId::Set) => words.len() == 1 && literal,
            Some(LoweringHookId::Unset) => literal && release >= tcl_dialect::TclVersion::V8_6,
            Some(LoweringHookId::Incr) => true,
            _ => {
                resolved.spec.codegen_hook == Some(CodegenHookId::Lappend)
                    && words.len() == 2
                    && release.evaluated_scripts_compile_lappend()
            }
        }
    }

    /// The command an `array set` runs, by either name of it, where the
    /// release compiles it with a procedure body (`TclCompileArraySetCmd`).
    fn release_compiles_array_set<'c>(
        &self,
        command: &'c str,
        words: &[ReleaseWord<'_>],
    ) -> Option<&'c str> {
        let query = self.registry.own_surface_query();
        let identity = command.strip_prefix("::").unwrap_or(command);
        let private = classify_private_tcl_namespace_call(command, self.registry, query)
            .filter(|call| call.suggestion.is_some());
        let (ensemble, member, operands) = if let Some(call) = &private {
            (call.public_command, call.tail.as_str(), words)
        } else {
            let (member, operands) = words.split_first()?;
            (identity, member.simple().then_some(member.text)?, operands)
        };
        let member = self
            .registry
            .get(ensemble)?
            .resolve_subcommand_for_dialect(member, query)?;
        if member.codegen_hook_selection(query.as_ref()).stamp() != Some(CodegenHookId::ArraySet) {
            return None;
        }
        let operands: Vec<CompileWord<'_>> = operands
            .iter()
            .map(|word| CompileWord {
                text: word.text,
                literal: word.simple(),
            })
            .collect();
        tcl_registry::release_compilation::compiles_array_set(
            self.vm_release(),
            &operands,
            !self.inside_same_frame_eval(),
        )
        .then_some(identity)
    }

    /// Whether this compiled loop still needs a procedure activation. A
    /// folded same-frame script such as an `eval` body is a separate Tcl
    /// compilation unit, so it cannot compile a loop that needs proc locals.
    /// A script deferred from a compiled proc body can still use its locals.
    fn release_each_loop_needs_proc(
        &mut self,
        command: &str,
        words: &[ReleaseWord<'_>],
    ) -> Option<bool> {
        let in_same_frame_eval = self.inside_same_frame_eval();
        let compile_words: Vec<CompileWord<'_>> = words
            .iter()
            .map(|word| CompileWord {
                text: word.text,
                literal: word.simple(),
            })
            .collect();
        let compiled = tcl_registry::release_compilation::compiles_control(
            self.vm_release(),
            command,
            &compile_words,
            !in_same_frame_eval,
        )?;
        if !compiled {
            return None;
        }
        if !self.is_proc || in_same_frame_eval {
            return Some(true);
        }
        for name in tcl_registry::release_compilation::compiled_loop_variables(
            self.vm_release(),
            command,
            &compile_words,
        ) {
            self.intern_compiled_local(&name);
        }
        if let Some(body) = words.last() {
            self.intern_script_locals(body.text);
        }
        Some(false)
    }

    /// Which of `args` is the script whose line a compiled invoke of `command`
    /// records ([`tcl_bytecode::Instruction::nested_script_line`]).
    pub(crate) fn release_script_index(&self, command: &str, args: &[(&str, bool)]) -> usize {
        let words: Vec<&str> = args.iter().map(|&(text, _)| text).collect();
        let hook = self
            .registry
            .resolve_call(command, &words, self.registry.own_surface_query())
            .and_then(|call| call.lowering_hook);
        if hook == Some(LoweringHookId::Catch) {
            0
        } else {
            args.len().saturating_sub(1)
        }
    }

    /// Whether the release's signature of `command` admits `count` arguments.
    pub(crate) fn release_admits_arity(&self, command: &str, count: usize) -> bool {
        self.registry.get(command).is_none_or(|spec| {
            self.registry
                .release_arity(spec)
                .accepts(u16::try_from(count).unwrap_or(u16::MAX))
        })
    }

    /// `TclCompileCatchCmd`: a result or options variable needs a local. A
    /// procedure body creates one; any other script finds only those of the
    /// procedure frame it runs in, so the answer is the words the VM checks
    /// there ([`tcl_bytecode::ReleaseCompiled::frame_local_words`]).
    fn release_compiles_catch(&self, words: &[ReleaseWord<'_>]) -> Option<u8> {
        let (_, vars) = words.split_first()?;
        if !vars
            .iter()
            .all(|var| var.simple() && is_release_local_scalar_name(var.text))
        {
            return None;
        }
        if self.compiles_locals() {
            return Some(0);
        }
        // The variables follow the command word and the script.
        Some((2..2 + vars.len()).fold(0, |mask, word| mask | 1 << word))
    }

    fn try_control_invocation_for_codegen<'word>(
        &self,
        command: &str,
        args: &[&'word str],
    ) -> Option<TryControlInvocation<'word>> {
        let mut invocation = self.registry.try_control_invocation(
            command,
            args,
            self.registry.own_surface_query(),
        )?;
        // The registry validates inherited Tcl clause grammar. A dialect
        // with lenient lists can decode different names from the same words.
        if self.word_rules.list == tcl_dialect::ListParse::Lenient {
            for clause in &mut invocation.clauses {
                if let Some(index) = clause.variable_list_index {
                    clause.variable_names = self.word_rules.split_list(args[index]).ok()?;
                }
            }
        }
        Some(invocation)
    }

    /// `TclCompileTryCmd`: every handler's selector and variable list known,
    /// its variables procedure locals and its script one literal, the
    /// `finally` script one literal, and a handler needs procedure locals of
    /// its own for the result and options.
    fn release_compiles_try(
        &self,
        words: &[ReleaseWord<'_>],
        invocation: &TryControlInvocation<'_>,
    ) -> bool {
        let word = |index: usize| words.get(index).copied();
        invocation.clauses.iter().all(|clause| {
            let body = word(clause.body_index).is_some_and(ReleaseWord::simple);
            if clause.kind == TryClauseKind::Finally {
                return body;
            }
            let selector = clause
                .selector_index
                .and_then(word)
                .is_some_and(ReleaseWord::known);
            let variables = clause
                .variable_list_index
                .and_then(word)
                .is_some_and(ReleaseWord::known)
                && clause.variable_names.len() <= 2
                && clause
                    .variable_names
                    .iter()
                    .all(|name| is_release_local_scalar_name(name));
            self.compiles_locals() && body && selector && !clause.empty_trap_prefix && variables
        })
    }

    /// Make each handler variable of a `try` compiled locals, as
    /// `TclCompileTryCmd` does in a procedure body.
    fn intern_try_variables(&mut self, invocation: &TryControlInvocation<'_>, arg_refs: &[&str]) {
        for clause in &invocation.clauses {
            for name in &clause.variable_names {
                self.intern_compiled_local(name);
            }
        }
        // Then it compiles the body and each handler with it.
        let scripts = std::iter::once(invocation.body_index)
            .chain(invocation.clauses.iter().map(|clause| clause.body_index))
            .filter_map(|index| arg_refs.get(index).copied());
        for script in scripts {
            self.intern_script_locals(script);
        }
    }

    /// Whether the literal-body `catch` specialiser can preserve the exact
    /// source-word semantics of every argument.
    ///
    /// A braced body is already the script value which `catch` will evaluate.
    /// An unbraced/quoted body must first undergo Tcl substitution and escape
    /// decoding, so it belongs to the generic, explicit-stack runtime command.
    /// Result/options variable names may be bare literals, but only the shared
    /// Tcl word classifier and the local-scalar shape acceptor may prove them.
    pub(crate) fn catch_inline_args_are_static(args: &[(String, bool)]) -> bool {
        args.first().is_some_and(|(_, braced)| *braced)
            && args.iter().skip(1).all(|(name, braced)| {
                !tcl_syntax::naming::word_is_dynamic(name, *braced)
                    && !name.contains('\\')
                    && is_inline_local_scalar_name(name)
            })
    }

    /// Resolve the one `try body on error variableList handler` shape this
    /// inline emitter implements.
    ///
    /// The registry owns the typed clause grammar and Tcl's shared list codec
    /// owns `variableList`. This consumer only adds its code-generation proof:
    /// body and handler must be closed braced script values, and bound names
    /// must fit procedure-local scalar bytecodes. Anything else declines to
    /// the generic, yield-aware runtime `try` implementation.
    fn try_on_error_inline_bindings<'word>(
        &self,
        command: &str,
        args: &'word [(String, bool)],
    ) -> Option<TryHandlerBindings<'word>> {
        let arg_refs: Vec<&str> = args.iter().map(|(arg, _)| arg.as_str()).collect();
        let invocation = self.try_control_invocation_for_codegen(command, &arg_refs)?;
        let [clause]: [_; 1] = invocation.clauses.try_into().ok()?;
        if clause.kind != TryClauseKind::On(CompletionCode::Error)
            || clause.fallthrough
            || !args[invocation.body_index].1
            || !args[clause.body_index].1
        {
            return None;
        }
        let variable_list_index = clause.variable_list_index?;
        if tcl_syntax::naming::word_is_dynamic(
            &args[variable_list_index].0,
            args[variable_list_index].1,
        ) || (!args[variable_list_index].1 && args[variable_list_index].0.contains('\\'))
        {
            return None;
        }

        let mut names = clause.variable_names.into_iter();
        let result_var = names.next().filter(|name| !name.is_empty());
        // Tcl suppresses an empty first result name, but a present empty
        // second name is still a real options-variable name.
        let options_var = names.next();
        if result_var
            .iter()
            .chain(options_var.iter().filter(|name| !name.is_empty()))
            .any(|name| !is_inline_local_scalar_name(name))
        {
            return None;
        }

        Some(TryHandlerBindings {
            body_index: invocation.body_index,
            handler_body_index: clause.body_index,
            result_var,
            options_var,
        })
    }

    /// Emit one complete Tcl body without losing its command boundaries.
    ///
    /// Both inline `catch` and its nested `try` phases use this owner. Each
    /// command is delegated to the phase's existing one-command emitter, and
    /// every non-final result is discarded exactly as script evaluation does.
    /// Fatal/incomplete input takes the runtime evaluator path so the live
    /// surrounding exception range receives the parse error.
    fn emit_segmented_inline_body(&mut self, body: &str, emitter: InlineBodyEmitter) {
        let config = self.lexer_config();
        let segmented = crate::lowering::command_at_time_script_with_config(body, config);
        if segmented.commands.is_empty() && segmented.fatal_tail.is_none() {
            self.push_lit("");
            return;
        }

        let last_complete = segmented.commands.len().saturating_sub(1);
        for (index, command) in segmented.commands.iter().enumerate() {
            let execution_span = command.execution_span(body);
            let command_text = body
                .get(execution_span.start() as usize..execution_span.end() as usize)
                .expect("execution spans index their source body");
            let emitted_start = self.instructions.len();
            match emitter {
                InlineBodyEmitter::Catch => self.emit_catch_body(command_text),
                InlineBodyEmitter::TryHandler => {
                    self.emit_try_handler_command(command_text);
                }
            }
            let body_prefix = body
                .get(..command.span.start() as usize)
                .expect("segment start indexes its source body");
            let line = self.span_line().saturating_add(
                u32::try_from(body_prefix.bytes().filter(|byte| *byte == b'\n').count())
                    .unwrap_or(u32::MAX),
            );
            self.restamp_emitted_inline_command_boundaries(emitted_start, command_text, line);
            if segmented.fatal_tail.is_some() || index != last_complete {
                self.emit(Op::POP, vec![]);
            }
        }

        if let Some((tail_start, _, _)) = segmented.fatal_tail {
            // The enclosing body word was braced and is already a resolved Tcl
            // value. Push the malformed command suffix verbatim so none of its
            // substitutions occur before EVAL_STK reports the parse error.
            let tail = body
                .get(tail_start..)
                .expect("fatal command start indexes its source body");
            self.push_lit_verbatim(tail);
            self.emit(Op::EVAL_STK, vec![]);
        }
    }

    /// Emit `dict map`'s catch error epilogue (dead in our VM; present for
    /// C-Tcl byte fidelity). Returns the placeholder `unsetScalar` indices for
    /// the iterator and result temps, to be back-patched by the caller.
    fn emit_dict_map_err_epilogue(&mut self, iter_name: &str, result_name: &str) -> (usize, usize) {
        self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        self.emit(Op::PUSH_RESULT, vec![]);
        self.emit(Op::END_CATCH, vec![]);
        let unset_it = self.emit_comment(
            Op::UNSET_SCALAR,
            vec![Operand::Imm(0), Operand::Imm(0)],
            iter_name,
        );
        let unset_res = self.emit_comment(
            Op::UNSET_SCALAR,
            vec![Operand::Imm(0), Operand::Imm(0)],
            result_name,
        );
        self.emit(Op::RETURN_STK, vec![]);
        (unset_it, unset_res)
    }

    /// Emit `dict map`'s normal-exit tail: drop the leftover key/value, close
    /// the catch, unset the iterator, load the accumulated dict as the result,
    /// and unset the result temp. Returns the placeholder indices (iterator
    /// unset, result load, result unset) for the caller to back-patch.
    fn emit_dict_map_normal_exit(
        &mut self,
        iter_name: &str,
        result_name: &str,
        break_lbl: &str,
    ) -> (usize, usize, usize) {
        self.emit(Op::POP, vec![]);
        self.emit(Op::POP, vec![]);
        self.place_label(break_lbl);
        self.emit(Op::END_CATCH, vec![]);
        let unset_it = self.emit_comment(
            Op::UNSET_SCALAR,
            vec![Operand::Imm(0), Operand::Imm(0)],
            iter_name,
        );
        let res_load = self.emit_comment(Op::LOAD_SCALAR1, vec![Operand::Imm(0)], result_name);
        let unset_res = self.emit_comment(
            Op::UNSET_SCALAR,
            vec![Operand::Imm(0), Operand::Imm(0)],
            result_name,
        );
        (unset_it, res_load, unset_res)
    }

    /// Back-patch the placeholder slot operands recorded in `p` with the now-known
    /// `res_slot` (result accumulator) and `iter_slot` (dict iterator).
    fn backpatch_dict_map(&mut self, p: &DictMapPatch, res_slot: i32, iter_slot: i32) {
        self.instructions[p.res_store].operands = vec![Operand::Imm(res_slot)];
        self.instructions[p.dict_first].operands = vec![Operand::Imm(iter_slot)];
        self.instructions[p.dict_set].operands = vec![Operand::Imm(1), Operand::Imm(res_slot)];
        self.instructions[p.dict_next].operands = vec![Operand::Imm(iter_slot)];
        self.instructions[p.unset_it_err].operands = vec![Operand::Imm(0), Operand::Imm(iter_slot)];
        self.instructions[p.unset_res_err].operands = vec![Operand::Imm(0), Operand::Imm(res_slot)];
        self.instructions[p.unset_it_exit].operands =
            vec![Operand::Imm(0), Operand::Imm(iter_slot)];
        self.instructions[p.res_load].operands = vec![Operand::Imm(res_slot)];
        self.instructions[p.unset_res_exit].operands =
            vec![Operand::Imm(0), Operand::Imm(res_slot)];
    }

    /// Lower the body word that ends the current command for inline emission,
    /// its statements placed where the word holds them in the source so each
    /// reports its own command text and line.
    fn lower_inline_body(&self, body_text: &str) -> crate::ir::Module {
        let mut body_ir =
            crate::lowering::lower_to_ir_with_config(body_text, self.registry, self.lexer_config());
        let offset = self.current_span.and_then(|span| {
            let command = self.source_text(span);
            let command = command.trim_end();
            let braced = format!("{{{body_text}}}");
            let before = if command.ends_with(&braced) {
                command.len() - braced.len() + 1
            } else {
                command.strip_suffix(body_text)?.len()
            };
            u32::try_from(before)
                .ok()
                .map(|before| span.start() + before)
        });
        if let Some(offset) = offset {
            crate::lattice_rebase::rebase_script(&mut body_ir.top_level, i64::from(offset));
        }
        body_ir
    }

    /// Emit the body of a catch range: `break` and `continue` complete in the
    /// range instead of leaving it for an enclosing loop.
    fn in_catch_range<T>(&mut self, emit: impl FnOnce(&mut Self) -> T) -> T {
        let targets = (self.break_target.take(), self.continue_target.take());
        let outer = std::mem::replace(&mut self.in_catch_range, true);
        let emitted = emit(self);
        self.in_catch_range = outer;
        (self.break_target, self.continue_target) = targets;
        emitted
    }

    /// Emit the body of a loop held in the current block, giving `break` and
    /// `continue` its own targets.
    fn in_inline_loop<T>(&mut self, targets: InlineLoop, emit: impl FnOnce(&mut Self) -> T) -> T {
        let outer = (
            self.break_target.replace(targets.exit.clone()),
            self.continue_target.replace(targets.next.clone()),
        );
        let outer_range = std::mem::replace(&mut self.in_catch_range, false);
        self.place_label(&targets.body);
        let emitted = emit(self);
        self.in_catch_range = outer_range;
        (self.break_target, self.continue_target) = outer;
        self.place_label(&targets.next);
        self.inline_loops.push(targets);
        emitted
    }

    /// Emit a compiled `dict for {k v} DICT { body }` inline, matching C Tcl's
    /// low-level bytecode: `beginCatch4` → `dictFirst <iter>` → `jumpTrue`
    /// (skip empty) → store k/v → inline body → `dictNext` → `jumpFalse` (loop)
    /// → `jump` (normal exit) → catch epilogue → `pop pop`. Returns `false`
    /// (caller falls back to the runtime invoke) unless this is a proc context
    /// with exactly two loop vars and a straight-line body.
    ///
    /// `vars_text` is the `{k v}` word, `dict_text` the dict expression, and
    /// `body_text` the braced body. The body is re-lowered and each statement
    /// emitted inline. The `beginCatch`/epilogue give C Tcl's iterator cleanup
    /// on error; our VM frees the iterator with the frame, so the epilogue is
    /// present for byte-fidelity but only reached via C Tcl's exception ranges.
    pub fn emit_dict_for(&mut self, vars_text: &str, dict_text: &str, body_text: &str) -> bool {
        // Exactly two loop variables, both plain (compilable-local) names. The
        // `{k v}` word is a Tcl list, so split by the list grammar (not
        // whitespace) — a 1-element list like `{{a b}}` must error at runtime,
        // not be miscompiled as two vars — and bail to the runtime invoke for
        // any name that is qualified, an array element, or needs list quoting.
        let vnames = is_two_plain_names(vars_text);
        let Some(vnames) = vnames else {
            return false;
        };
        if !self.is_proc {
            return false;
        }
        let Some(body_ir) = self.inline_dict_body(&vnames, body_text) else {
            return false;
        };

        // Slot allocation mirrors C Tcl's `TclCompileDictForCmd`: the two loop
        // variables, then a spare temp, then the body's locals, and finally the
        // iterator temp — so the iterator gets the *highest* slot. Because the
        // body (which interns its own locals) is emitted between `dictFirst` and
        // the iterator's allocation, the `dictFirst`/`dictNext`/`unsetScalar`
        // operands are emitted with a placeholder and back-patched once the
        // iterator slot is known.
        let k_slot = bytecode_imm(self.lvt.intern(&vnames[0]));
        let v_slot = bytecode_imm(self.lvt.intern(&vnames[1]));
        // C Tcl allocates an unused companion temp right after the loop vars.
        let _spare = self
            .lvt
            .intern_synthetic(&format!("#dictfor_spare{}", self.catch_depth));
        let iter_name = format!("#dictfor{}", self.catch_depth);
        let loop_lbl = self.fresh_label("dict_for_loop");
        let end_lbl = self.fresh_label("dict_for_end");

        // Load the dict value, then begin the iterator under a catch range.
        let dict_braced = self.cmd_arg_braced.get(1).copied().unwrap_or(false);
        self.emit_value_word(dict_text, dict_braced);
        let begin_idx = self.emit(
            Op::BEGIN_CATCH4,
            vec![Operand::Imm(
                i32::try_from(self.catch_depth).expect("catch_depth fits in i32"),
            )],
        );
        self.mark_completion_option_scope(begin_idx, ControlOptionPolicy::FRESH_SETTLED);
        self.catch_depth += 1;
        let dict_first_idx = self.emit(Op::DICT_FIRST, vec![Operand::Imm(0)]);
        // Tag the loop-control jumps `dict_for` so the layout pass keeps them
        // 4-byte (matching C Tcl, which never narrows a dict-for's `jumpTrue4`/
        // `jumpFalse4`); the normal-exit `jump` below is left untagged so it
        // narrows to `jump1` as C Tcl's does.
        self.emit_comment(
            Op::JUMP_TRUE4,
            vec![Operand::Label(end_lbl.clone())],
            "dict_for",
        );

        // Loop body: bind key/value, run the body, advance.
        self.place_label(&loop_lbl);
        let iteration_idx =
            self.emit_comment(Op::STORE_SCALAR1, vec![Operand::Imm(k_slot)], &vnames[0]);
        self.mark_completion_option_scope(iteration_idx, ControlOptionPolicy::FRESH_SETTLED);
        self.emit(Op::POP, vec![]);
        self.emit_comment(Op::STORE_SCALAR1, vec![Operand::Imm(v_slot)], &vnames[1]);
        self.emit(Op::POP, vec![]);
        let targets = InlineLoop {
            body: self.fresh_label("dict_for_body"),
            next: self.fresh_label("dict_for_next"),
            exit: self.fresh_label("dict_for_break"),
        };
        let break_lbl = targets.exit.clone();
        self.in_inline_loop(targets, |ctx| {
            let mut ugi = false;
            for stmt in &body_ir.top_level.statements {
                ctx.emit_stmt(stmt, &mut ugi);
            }
        });
        let dict_next_idx = self.emit(Op::DICT_NEXT, vec![Operand::Imm(0)]);
        self.emit_comment(Op::JUMP_FALSE4, vec![Operand::Label(loop_lbl)], "dict_for");
        self.emit_comment(Op::JUMP4, vec![Operand::Label(end_lbl.clone())], "");

        // Catch epilogue (C Tcl reaches this via its iterator-cleanup exception
        // range; our VM frees the iterator with the frame, so it is dead here).
        self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        self.emit(Op::PUSH_RESULT, vec![]);
        self.emit(Op::END_CATCH, vec![]);
        let unset_idx = self.emit_comment(
            Op::UNSET_SCALAR,
            vec![Operand::Imm(0), Operand::Imm(0)],
            &iter_name,
        );
        self.emit(Op::RETURN_STK, vec![]);
        self.catch_depth -= 1;

        // Now the body's locals are interned; the iterator gets the next
        // (highest) slot. Back-patch the placeholders.
        let iter_slot = bytecode_imm(self.lvt.intern_synthetic(&iter_name));
        self.instructions[dict_first_idx].operands = vec![Operand::Imm(iter_slot)];
        self.instructions[dict_next_idx].operands = vec![Operand::Imm(iter_slot)];
        self.instructions[unset_idx].operands = vec![Operand::Imm(0), Operand::Imm(iter_slot)];

        // Normal exit: drop the leftover key/value from the final dictNext.
        self.place_label(&end_lbl);
        let settle_idx = self.emit(Op::POP, vec![]);
        self.mark_completion_option_scope(settle_idx, ControlOptionPolicy::FRESH_SETTLED);
        self.emit(Op::POP, vec![]);
        self.place_label(&break_lbl);
        // `dict for` yields the empty string.
        self.push_lit("");
        self.seen_generic_invoke = true;
        true
    }

    /// The body of a `dict for` or `dict map` as straight-line commands to emit
    /// inline. Any other body is `None`; its loop variables and the variables
    /// it names are compiled locals all the same (`CompileDictEachCmd` compiles
    /// any body).
    fn inline_dict_body(
        &mut self,
        variables: &[String; 2],
        body_text: &str,
    ) -> Option<crate::ir::Module> {
        let body = self.lower_inline_body(body_text);
        if body.procedures.is_empty()
            && body.methods.is_empty()
            && is_straight_line_body(&body.top_level, self.registry)
        {
            return Some(body);
        }
        for name in variables {
            self.intern_compiled_local(name);
        }
        self.intern_script_locals(body_text);
        None
    }

    /// Emit the body of a `dict map` and store its value under the key held by
    /// the local `key`. The last statement's trailing `pop` is taken off so
    /// that its value stays on the stack; `None` when it left no `pop`.
    fn emit_dict_map_body(
        &mut self,
        targets: InlineLoop,
        statements: &[Statement],
        key: (i32, &str),
        result_name: &str,
    ) -> Option<usize> {
        self.in_inline_loop(targets, |ctx| {
            let mut ugi = false;
            for stmt in statements {
                ctx.emit_stmt(stmt, &mut ugi);
            }
            if ctx.instructions.last().map(|i| i.op) != Some(Op::POP) {
                return None;
            }
            ctx.instructions.pop();
            ctx.emit_comment(Op::LOAD_SCALAR1, vec![Operand::Imm(key.0)], key.1);
            ctx.emit(Op::OVER, vec![Operand::Imm(1)]);
            let dict_set_idx = ctx.emit_comment(
                Op::DICT_SET,
                vec![Operand::Imm(1), Operand::Imm(0)],
                result_name,
            );
            ctx.emit(Op::POP, vec![]);
            ctx.emit(Op::POP, vec![]);
            Some(dict_set_idx)
        })
    }

    /// Emit a compiled `dict map {k v} DICT { body }` inline, matching C Tcl:
    /// like `dict for` but accumulating each iteration's body result into a new
    /// dictionary (`dictSet result[k] = body-result`) which becomes the value.
    /// Returns `false` (runtime-invoke fallback) unless proc context, two loop
    /// vars, and a straight-line body whose final statement yields a value.
    pub fn emit_dict_map(&mut self, vars_text: &str, dict_text: &str, body_text: &str) -> bool {
        // Parse the `{k v}` word by the Tcl list grammar and require exactly two
        // plain names (see `emit_dict_for`); anything else bails to the runtime
        // invoke so malformed / non-simple var lists keep C Tcl's semantics.
        let Some(vnames) = is_two_plain_names(vars_text) else {
            return false;
        };
        if !self.is_proc {
            return false;
        }
        let Some(body_ir) = self
            .inline_dict_body(&vnames, body_text)
            .filter(|body| !body.top_level.statements.is_empty())
        else {
            return false;
        };

        // Slots: the result accumulator and iterator temps are allocated after
        // the loop vars and the body's locals (interned during body emission),
        // so both are back-patched once known.
        let k_slot = bytecode_imm(self.lvt.intern(&vnames[0]));
        let v_slot = bytecode_imm(self.lvt.intern(&vnames[1]));
        let result_name = format!("#dictmap_res{}", self.catch_depth);
        let iter_name = format!("#dictmap_it{}", self.catch_depth);
        let loop_lbl = self.fresh_label("dict_map_loop");
        let end_lbl = self.fresh_label("dict_map_end");

        // Snapshot the emit state so a mid-emission bail-out (a body that does
        // not leave a trailing `pop`, e.g. one ending in `return`) rolls back to
        // a pristine context for the caller's runtime-invoke fallback.
        let insns_mark = self.instructions.len();
        let loops_mark = self.inline_loops.len();
        let catch_mark = self.catch_depth;

        // Initialise the accumulator to the empty dict.
        self.push_lit("");
        let res_store_idx =
            self.emit_comment(Op::STORE_SCALAR1, vec![Operand::Imm(0)], &result_name);
        self.emit(Op::POP, vec![]);

        let dict_braced = self.cmd_arg_braced.get(1).copied().unwrap_or(false);
        self.emit_value_word(dict_text, dict_braced);
        let begin_idx = self.emit(
            Op::BEGIN_CATCH4,
            vec![Operand::Imm(
                i32::try_from(self.catch_depth).expect("catch_depth fits in i32"),
            )],
        );
        self.mark_completion_option_scope(begin_idx, ControlOptionPolicy::FRESH_FORWARDED);
        self.catch_depth += 1;
        let dict_first_idx = self.emit(Op::DICT_FIRST, vec![Operand::Imm(0)]);
        self.emit_comment(
            Op::JUMP_TRUE4,
            vec![Operand::Label(end_lbl.clone())],
            "dict_for",
        );

        self.place_label(&loop_lbl);
        let iteration_idx =
            self.emit_comment(Op::STORE_SCALAR1, vec![Operand::Imm(k_slot)], &vnames[0]);
        self.mark_completion_option_scope(iteration_idx, ControlOptionPolicy::FRESH_FORWARDED);
        self.emit(Op::POP, vec![]);
        self.emit_comment(Op::STORE_SCALAR1, vec![Operand::Imm(v_slot)], &vnames[1]);
        self.emit(Op::POP, vec![]);
        let targets = InlineLoop {
            body: self.fresh_label("dict_map_body"),
            next: self.fresh_label("dict_map_next"),
            exit: self.fresh_label("dict_map_break"),
        };
        let break_lbl = targets.exit.clone();
        let dict_set_idx = self.emit_dict_map_body(
            targets,
            &body_ir.top_level.statements,
            (k_slot, &vnames[0]),
            &result_name,
        );
        let Some(dict_set_idx) = dict_set_idx else {
            self.instructions.truncate(insns_mark);
            self.inline_loops.truncate(loops_mark);
            self.catch_depth = catch_mark;
            return false;
        };

        let dict_next_idx = self.emit(Op::DICT_NEXT, vec![Operand::Imm(0)]);
        self.emit_comment(Op::JUMP_FALSE4, vec![Operand::Label(loop_lbl)], "dict_for");
        self.emit_comment(Op::JUMP4, vec![Operand::Label(end_lbl.clone())], "");

        // Error epilogue (dead in our VM; present for C-Tcl fidelity).
        let (unset_it_err_idx, unset_res_err_idx) =
            self.emit_dict_map_err_epilogue(&iter_name, &result_name);
        self.catch_depth -= 1;

        // Normal exit: drop the leftover key/value, close the catch, unset the
        // iterator, load the accumulated dict as the result, unset the temp.
        self.place_label(&end_lbl);
        let (unset_it_exit_idx, res_load_idx, unset_res_exit_idx) =
            self.emit_dict_map_normal_exit(&iter_name, &result_name, &break_lbl);

        // Now intern the result + iterator temps (highest slots) and back-patch.
        let res_slot = bytecode_imm(self.lvt.intern_synthetic(&result_name));
        let iter_slot = bytecode_imm(self.lvt.intern_synthetic(&iter_name));
        self.backpatch_dict_map(
            &DictMapPatch {
                res_store: res_store_idx,
                dict_first: dict_first_idx,
                dict_set: dict_set_idx,
                dict_next: dict_next_idx,
                unset_it_err: unset_it_err_idx,
                unset_res_err: unset_res_err_idx,
                unset_it_exit: unset_it_exit_idx,
                res_load: res_load_idx,
                unset_res_exit: unset_res_exit_idx,
            },
            res_slot,
            iter_slot,
        );

        self.seen_generic_invoke = true;
        true
    }

    /// Emit a compiled `dict update DICTVAR key1 var1 ?key2 var2 …? { body }`
    /// inline, matching C Tcl: bind each keyed value into its target local under
    /// a (VM-dead) catch range, run the straight-line body, then write the
    /// locals back into the dict (`dictUpdateStart`/`dictUpdateEnd`). `rest` is
    /// `[dictvar, k1, v1, …, body]`, the words after `update`. Returns `false` (runtime-invoke fallback)
    /// unless proc context, a plain-local dict var and targets, and a
    /// straight-line body whose final statement yields a value.
    pub fn emit_dict_update(&mut self, rest: &[String]) -> bool {
        if !self.compiles_locals() || rest.len() < 4 || !rest.len().is_multiple_of(2) {
            return false;
        }
        let dict_var = &rest[0];
        if is_qualified(dict_var) || dict_var.contains('(') {
            return false;
        }
        let body_text = rest.last().expect("rest is non-empty");
        let mid = &rest[1..rest.len() - 1]; // (key, targetvar) pairs, even length
        let key_count = mid.len() / 2;
        let vars: Vec<String> = mid.iter().skip(1).step_by(2).cloned().collect();
        if vars.iter().any(|v| is_qualified(v) || v.contains('(')) {
            return false;
        }
        let body_ir = self.lower_inline_body(body_text);
        if !body_ir.procedures.is_empty()
            || !body_ir.methods.is_empty()
            || body_ir.top_level.statements.is_empty()
            || !is_straight_line_body(&body_ir.top_level, self.registry)
        {
            // `TclCompileDictUpdateCmd` compiles any body with the command,
            // and its variables are locals of the procedure all the same.
            self.intern_compiled_local(dict_var);
            for v in &vars {
                self.intern_compiled_local(v);
            }
            self.intern_script_locals(body_text);
            return false;
        }

        let dict_slot = bytecode_imm(self.lvt.intern(dict_var));
        // Pre-intern the target locals so their slots exist; the names travel
        // out-of-band in `dict_vars` (the VM stores/reads them by name).
        for v in &vars {
            self.lvt.intern(v);
        }
        let end_lbl = self.fresh_label("dict_update_end");

        // Snapshot the emit state so a mid-emission bail-out (a body that does
        // not leave a trailing `pop`, e.g. one ending in `return`) rolls back to
        // a pristine context for the caller's runtime-invoke fallback.
        let insns_mark = self.instructions.len();
        let loops_mark = self.inline_loops.len();
        let catch_mark = self.catch_depth;

        // Push the key list.
        for (i, key) in mid.iter().enumerate().step_by(2) {
            self.emit_word_arg(i + 2, key);
        }
        self.emit(Op::LIST, vec![Operand::Imm(bytecode_imm(key_count))]);

        // Prologue: read the dict, bind each keyed value to its target local.
        let start_idx = self.emit_comment(
            Op::DICT_UPDATE_START,
            vec![Operand::Imm(dict_slot), Operand::Imm(0)],
            &format!("var \"{dict_var}\""),
        );
        self.instructions[start_idx].dict_vars = Some(vars.clone());

        let command = self.current_command();
        let begin_idx = self.begin_inline_catch_range();

        // Body; strip the trailing pop so its result stays on the stack (the
        // `dict update` result). Straight-line statements always end in a pop.
        self.in_catch_range(|ctx| {
            let mut ugi = false;
            for stmt in &body_ir.top_level.statements {
                ctx.emit_stmt(stmt, &mut ugi);
            }
        });
        self.set_current_command(command);
        if self.instructions.last().map(|i| i.op) != Some(Op::POP) {
            self.instructions.truncate(insns_mark);
            self.inline_loops.truncate(loops_mark);
            self.catch_depth = catch_mark;
            return false;
        }
        self.instructions.pop();

        // Normal epilogue: swap the key list above the body result and write the
        // locals back into the dict.
        self.emit(Op::END_CATCH, vec![]);
        self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
        let end_idx = self.emit_comment(
            Op::DICT_UPDATE_END,
            vec![Operand::Imm(dict_slot), Operand::Imm(0)],
            &format!("var \"{dict_var}\""),
        );
        self.instructions[end_idx].dict_vars = Some(vars.clone());
        self.emit_comment(Op::JUMP4, vec![Operand::Label(end_lbl.clone())], "");

        // Any other completion writes the dictionary back, then goes on.
        let handler = self.fresh_label("dict_handler");
        self.place_label(&handler);
        self.instructions[begin_idx].catch_target = Some(handler);
        self.emit(Op::PUSH_RESULT, vec![]);
        self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        self.emit(Op::END_CATCH, vec![]);
        self.emit(Op::REVERSE, vec![Operand::Imm(3)]);
        let err_end_idx = self.emit_comment(
            Op::DICT_UPDATE_END,
            vec![Operand::Imm(dict_slot), Operand::Imm(0)],
            &format!("var \"{dict_var}\""),
        );
        self.instructions[err_end_idx].dict_vars = Some(vars);
        self.emit(Op::RETURN_STK, vec![]);
        self.catch_depth -= 1;

        self.place_label(&end_lbl);
        self.seen_generic_invoke = true;
        true
    }

    /// Emit a compiled `dict with DICTVAR { body }` inline, matching C Tcl:
    /// expand every key of the dict into a same-named local (`dictExpand`), run
    /// the straight-line body, then fold the locals back into the dict
    /// (`dictRecombineImm`). Returns `false` (runtime-invoke fallback) unless
    /// proc context, a plain-local dict var, and a straight-line body whose
    /// final statement yields a value. The path form (`dict with d k … {body}`)
    /// is left to the runtime invoke.
    pub fn emit_dict_with(&mut self, dict_var: &str, body_text: &str) -> bool {
        if !self.compiles_locals() || is_qualified(dict_var) || dict_var.contains('(') {
            return false;
        }
        let body_ir = self.lower_inline_body(body_text);
        if !body_ir.procedures.is_empty()
            || !body_ir.methods.is_empty()
            || body_ir.top_level.statements.is_empty()
            || !is_straight_line_body(&body_ir.top_level, self.registry)
        {
            // As `emit_dict_update`: `TclCompileDictWithCmd` compiles any body.
            self.intern_compiled_local(dict_var);
            self.intern_script_locals(body_text);
            return false;
        }

        let dict_slot = bytecode_imm(self.lvt.intern(dict_var));
        let state_name = format!("#dictwith_state{}", self.catch_depth);
        let state_slot = bytecode_imm(self.lvt.intern_synthetic(&state_name));
        let end_lbl = self.fresh_label("dict_with_end");

        // Snapshot the emit state so a mid-emission bail-out (a body that does
        // not leave a trailing `pop`, e.g. one ending in `return`) rolls back to
        // a pristine context for the caller's runtime-invoke fallback.
        let insns_mark = self.instructions.len();
        let loops_mark = self.inline_loops.len();
        let catch_mark = self.catch_depth;

        // Prologue: expand the dict into per-key locals; stash the recombine
        // state in a temp.
        self.emit_comment(
            Op::LOAD_SCALAR1,
            vec![Operand::Imm(dict_slot)],
            &format!("var \"{dict_var}\""),
        );
        self.push_lit("");
        self.emit(Op::DICT_EXPAND, vec![]);
        self.emit_comment(
            Op::STORE_SCALAR1,
            vec![Operand::Imm(state_slot)],
            &state_name,
        );
        self.emit(Op::POP, vec![]);

        let command = self.current_command();
        let begin_idx = self.begin_inline_catch_range();

        self.in_catch_range(|ctx| {
            let mut ugi = false;
            for stmt in &body_ir.top_level.statements {
                ctx.emit_stmt(stmt, &mut ugi);
            }
        });
        self.set_current_command(command);
        if self.instructions.last().map(|i| i.op) != Some(Op::POP) {
            self.instructions.truncate(insns_mark);
            self.inline_loops.truncate(loops_mark);
            self.catch_depth = catch_mark;
            return false;
        }
        self.instructions.pop();

        // Normal epilogue: recombine the per-key locals into the dict.
        self.emit(Op::END_CATCH, vec![]);
        self.push_lit("");
        self.emit_comment(
            Op::LOAD_SCALAR1,
            vec![Operand::Imm(state_slot)],
            &state_name,
        );
        self.emit_comment(
            Op::DICT_RECOMBINE_IMM,
            vec![Operand::Imm(dict_slot)],
            &format!("var \"{dict_var}\""),
        );
        self.emit_comment(Op::JUMP4, vec![Operand::Label(end_lbl.clone())], "");

        // Any other completion writes the dictionary back, then goes on.
        let handler = self.fresh_label("dict_handler");
        self.place_label(&handler);
        self.instructions[begin_idx].catch_target = Some(handler);
        self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        self.emit(Op::PUSH_RESULT, vec![]);
        self.emit(Op::END_CATCH, vec![]);
        self.push_lit("");
        self.emit_comment(
            Op::LOAD_SCALAR1,
            vec![Operand::Imm(state_slot)],
            &state_name,
        );
        self.emit_comment(
            Op::DICT_RECOMBINE_IMM,
            vec![Operand::Imm(dict_slot)],
            &format!("var \"{dict_var}\""),
        );
        self.emit(Op::RETURN_STK, vec![]);
        self.catch_depth -= 1;

        self.place_label(&end_lbl);
        self.seen_generic_invoke = true;
        true
    }

    /// Emit inline `beginCatch4`/`endCatch` bytecodes for `catch`.
    ///
    /// Compiles each complete body command inline, then emits the normal/handler
    /// paths and stores result/options variables.
    /// The catch return code is left on the stack.
    pub fn emit_catch_inline(
        &mut self,
        body_text: &str,
        result_var: Option<&str>,
        options_var: Option<&str>,
    ) {
        // `parse_cmd_parts` has already resolved the outer argument word. The
        // value may legitimately begin and end with braced command words
        // (`catch {{set} x {1}}`), so it must not be stripped a second time.
        let body = body_text;

        // C numbers the result variable, then the options variable, then the
        // body's own locals (`catch {set q $x} m o` gives x, m, o, q). The
        // body below runs the commands this compiler does not specialise, so
        // their locals are reserved here.
        if let Some(rv) = result_var
            && self.is_proc
            && !is_qualified(rv)
        {
            self.lvt.intern(rv);
        }
        if let Some(ov) = options_var
            && self.is_proc
            && !is_qualified(ov)
        {
            self.lvt.intern(ov);
        }
        if self.is_proc {
            self.intern_script_locals(body);
        }

        // beginCatch4 with current nesting depth. The handler label rides
        // out-of-band on the instruction (`Instruction::catch_target`, the
        // analogue of C's `ExceptionRange.catchOffset`) so the VM opens a
        // *live* range; the operand keeps C's range-index meaning and the
        // disassembly its shape. Back-patched once the handler is placed.
        let begin_idx = self.emit(
            Op::BEGIN_CATCH4,
            vec![Operand::Imm(
                i32::try_from(self.catch_depth).expect("catch_depth fits in i32"),
            )],
        );
        self.catch_depth += 1;

        // Keep every complete command in this activation so a yield freezes the
        // live catch range itself. The shared segmenter owns command boundaries;
        // `emit_catch_body` remains the one-command emitter. Discard each
        // non-final result exactly as ordinary script execution does. For a
        // fatal or incomplete tail the compiler-owned command plan keeps the
        // complete prefix executable, then raises the catchable parse error if
        // that prefix finishes normally; substitutions in the bad command do
        // not run.
        self.in_catch_range(|ctx| {
            ctx.emit_segmented_inline_body(body, InlineBodyEmitter::Catch);
        });

        // Normal completion: push code "0".
        self.push_lit("0");

        let handler_label = self.fresh_label("catch_handler");
        if options_var.is_some() {
            // 3-arg catch: normal path jumps to shared pushReturnOpts.
            let opts_label = self.fresh_label("catch_opts");
            self.emit(Op::JUMP1, vec![Operand::Label(opts_label.clone())]);

            // Handler entry: push caught result and return code.
            self.place_label(&handler_label);
            self.emit(Op::PUSH_RESULT, vec![]);
            self.emit(Op::PUSH_RETURN_CODE, vec![]);

            // pushReturnOpts shared by both paths.
            self.place_label(&opts_label);
            self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        } else {
            // 2-arg catch: jump over handler to endCatch.
            let end_label = self.fresh_label("catch_end");
            self.emit(Op::JUMP1, vec![Operand::Label(end_label.clone())]);

            // Handler entry: push caught result and return code.
            self.place_label(&handler_label);
            self.emit(Op::PUSH_RESULT, vec![]);
            self.emit(Op::PUSH_RETURN_CODE, vec![]);

            self.place_label(&end_label);
        }
        self.instructions[begin_idx].catch_target = Some(handler_label);

        // endCatch.
        self.catch_depth -= 1;
        self.emit(Op::END_CATCH, vec![]);

        // Stack: [result, code] (or [result, code, opts] for 3-arg).
        if let Some(ov) = options_var {
            self.store_var(ov);
            self.emit(Op::POP, vec![]);
        }

        self.emit(Op::REVERSE, vec![Operand::Imm(2)]);

        // Store result in result_var.
        if let Some(rv) = result_var {
            self.store_var(rv);
        }
        self.emit(Op::POP, vec![]);
        // Return code stays on the stack as value of catch.
    }

    /// Compile a single-command catch body inline.
    ///
    /// Both classifications here are registry data: the
    /// `startCommand`-wrapping set is [`Traits::NEEDS_START_CMD`] and
    /// the per-command inline emitters dispatch on the spec's
    /// [`InlineCodegenHookId`]. The spec-name equality check keeps
    /// `::`-qualified spellings (`catch {::error x}`) on the generic
    /// path, exactly as the retired raw-word `match` did.
    pub fn emit_catch_body(&mut self, body: &str) {
        // The catch word has already resolved to a script value, but that
        // script still has its own Tcl parse/evaluation phase. Preserve TIP
        // 157 argument expansion in that phase through the same parser and
        // emitter used by ordinary command substitutions. Re-reading it with
        // `parse_cmd_parts` would split adjacent `{*}$args` into the literal
        // `*` and `$args`, changing the callee's argv (notably Tcltest's
        // `catch {Configure {*}$args}`).
        if self.recognises_expand_syntax() && body.contains("{*}") {
            let expanded = parse_cmd_parts_expand(body, self.word_config());
            if expanded.iter().any(|(_, _, expand)| *expand) {
                self.emit_expanded_cmd_subst(&expanded);
                self.seen_generic_invoke = true;
                return;
            }
        }
        let body_parts = parse_cmd_parts(body, self.word_config());
        if body_parts.is_empty() {
            self.push_lit("");
            return;
        }

        let body_cmd = &body_parts[0].0;
        let body_args = &body_parts[1..];

        let spec = self
            .registry
            .get(body_cmd)
            .filter(|s| super::cmd_subst::names_builtin(body_cmd, s.name));

        let hook = self.inline_cmd_subst_hook(body_cmd, body_args);
        let local_set = hook == Some(InlineCodegenHookId::Set)
            && self.compiles_locals()
            && matches!(body_args, [(name, _), _]
                if is_release_local_scalar_name(name)
                    && crate::value_shapes::is_static_var_word(name));
        let needs_start_cmd = spec.is_some_and(|s| s.traits.contains(Traits::NEEDS_START_CMD))
            || (local_set && self.vm_release().revalidates_running_bytecode());

        let sc_label = if needs_start_cmd {
            let label = self.fresh_label("catch_body_end");
            self.emit_comment(
                Op::START_CMD,
                vec![Operand::Label(label.clone()), Operand::Imm(1)],
                "",
            );
            self.cmd_index += 1;
            Some(label)
        } else {
            None
        };

        // Hooks this catch-body dispatcher does not specialise
        // (`Incr`, and `String`, `Lrange`, `Linsert` and `Lreplace` but for a
        // literal index read apart, …, which only the value-position
        // dispatcher in `cmd_subst` emits inline) fall to the generic invoke
        // arm, as do guard failures.
        match hook {
            Some(
                InlineCodegenHookId::String
                | InlineCodegenHookId::Lrange
                | InlineCodegenHookId::Linsert
                | InlineCodegenHookId::Lreplace,
            ) if self.try_emit_compiled_index_command(body_cmd, body_args) => {}
            Some(InlineCodegenHookId::Set) if local_set => {
                self.emit_catch_set_value(&body_args[1], sc_label.is_some());
                self.store_var(&body_args[0].0);
            }
            Some(InlineCodegenHookId::Return)
                if let Some(completion) = self.inline_return(body_args) =>
            {
                self.emit_catch_return(body_args, completion);
            }
            // The inline form throws with empty options, so only the
            // one-word `error msg` takes it; `error msg info code` keeps its
            // `-errorinfo` and `-errorcode` through the generic invoke.
            Some(InlineCodegenHookId::Error) if body_args.len() == 1 => {
                self.emit_catch_error(body_cmd, body, body_args);
            }
            Some(InlineCodegenHookId::Break) if body_args.is_empty() => {
                self.emit(Op::BREAK, vec![]);
            }
            Some(InlineCodegenHookId::Continue) if body_args.is_empty() => {
                self.emit(Op::CONTINUE, vec![]);
            }
            Some(InlineCodegenHookId::Expr)
                if super::cmd_subst::lone_spelled_expression(body_args) =>
            {
                let expr_text = &body_args[0].0;
                // Parsed under the compile's dialect, as lowering parses a
                // statement-position `expr`.
                let node = self.parse_compile_expr(expr_text);
                self.emit_compiled_expr(&node);
            }
            Some(InlineCodegenHookId::Try) if self.is_proc => {
                if let Some(bindings) = self.try_on_error_inline_bindings(body_cmd, body_args) {
                    let try_sc = self.fresh_label("catch_body_end");
                    self.emit_comment(
                        Op::START_CMD,
                        vec![Operand::Label(try_sc.clone()), Operand::Imm(1)],
                        "",
                    );
                    self.cmd_index += 1;
                    self.emit_try_on_error_with_bindings(body_args, &try_sc, &bindings);
                    self.place_label(&try_sc);
                    self.seen_generic_invoke = true;
                } else {
                    self.emit_generic_cmd_subst(body_cmd, body_args);
                    self.seen_generic_invoke = true;
                }
            }
            _ => {
                // One shared fixed-arity generic emitter owns word
                // substitution and specialised entered-command metadata.
                self.emit_generic_cmd_subst(
                    &super::cmd_subst::head_spelling(&body_parts[0]),
                    body_args,
                );
                self.seen_generic_invoke = true;
            }
        }

        if let Some(label) = sc_label {
            self.place_label(&label);
        }
    }

    fn emit_catch_set_value(&mut self, word: &(String, bool), has_set_boundary: bool) {
        let (value, braced) = word;
        if has_set_boundary && !braced && is_pure_cmd_subst(value) {
            // The substitution starts on the set command's marker. Replaying
            // it at that point also performs the pending store exactly once.
            let end = self.begin_nested_compiled_command(value);
            self.emit_inline_cmd_subst_at(value, None);
            if let Some(end) = end {
                self.place_label(&end);
            }
        } else {
            self.emit_cmd_subst_arg(value, *braced);
        }
    }

    /// What a `return` with these words completes with, where
    /// `TclCompileReturnCmd` compiles it to `returnImm`: only literal `-code`
    /// and `-level` pairs before the result. Any other option, or a value the
    /// command rejects, is left to run.
    fn inline_return(&self, args: &[(String, bool)]) -> Option<ReturnCompletion> {
        let release = self.vm_release().dialect_profile_name();
        let profile = tcl_dialect::DialectProfile::find(release);
        let decoding = decode_return(profile, args.len(), |at| {
            let (text, braced) = &args[at];
            if *braced || !(text.contains('\\') || tcl_syntax::naming::is_dynamic_word(text)) {
                ReturnWord::Text(text)
            } else {
                ReturnWord::Unknown
            }
        });
        match decoding {
            ReturnDecoding::Completes(completion) if !completion.other_options => Some(completion),
            _ => None,
        }
    }

    /// Compile the result word and `returnImm` of a `return` in a catch body.
    fn emit_catch_return(&mut self, args: &[(String, bool)], completion: ReturnCompletion) {
        match completion.result.map(|at| &args[at]) {
            Some((value, braced)) => self.emit_cmd_subst_arg(value, *braced),
            None => self.push_lit(""),
        }
        self.push_lit("");
        self.emit(
            Op::RETURN_IMM,
            vec![
                Operand::Imm(i32::try_from(completion.code.as_int()).unwrap_or(i32::MAX)),
                Operand::Imm(i32::try_from(completion.level).unwrap_or(i32::MAX)),
            ],
        );
    }

    /// Compile `error msg ?info? ?code?` inside a catch body.
    pub fn emit_catch_error(
        &mut self,
        command: &str,
        source_command: &str,
        args: &[(String, bool)],
    ) {
        if let Some(first) = args.first() {
            self.emit_cmd_subst_arg(&first.0, first.1);
        } else {
            self.push_lit("");
        }
        self.push_lit(""); // options
        let throw = self.emit(
            Op::RETURN_IMM,
            vec![Operand::Imm(1), Operand::Imm(0)], // code=error, level=0
        );
        self.instructions[throw].error_stack_context = Some(ErrorStackContext::CommandResult {
            head: command.to_owned(),
            error_info_command: source_command.trim_start().to_owned(),
        });
    }

    // Inline try/on error compilation.

    /// Emit the `-during` merge sequence: load saved opts, prepend
    /// the new error opts, dict-set `-during` key, store back to
    /// temps slot.  Extracted from
    /// [`Self::emit_try_on_error_inline`].
    fn emit_try_during_merge(&mut self, temp_opts_slot: i32) {
        self.emit_comment(
            Op::LOAD_SCALAR1,
            vec![Operand::Imm(temp_opts_slot)],
            &format!("temp var {temp_opts_slot}"),
        );
        self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
        self.emit_comment(
            Op::STORE_SCALAR1,
            vec![Operand::Imm(temp_opts_slot)],
            &format!("temp var {temp_opts_slot}"),
        );
        self.emit(Op::POP, vec![]);
        self.push_lit("-during");
        self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
        self.emit_comment(
            Op::DICT_SET,
            vec![Operand::Imm(1), Operand::Imm(temp_opts_slot)],
            &format!("temp var {temp_opts_slot}"),
        );
    }

    /// Emit the no-match (code != 1) re-raise path: pop the
    /// dispatch flag, reload saved opts + result, and `RETURN_STK`.
    fn emit_try_no_match_reraise(&mut self, temp_opts_slot: i32, temp_result_slot: i32) {
        self.emit(Op::POP, vec![]);
        self.emit_comment(
            Op::LOAD_SCALAR1,
            vec![Operand::Imm(temp_opts_slot)],
            &format!("temp var {temp_opts_slot}"),
        );
        self.emit_comment(
            Op::LOAD_SCALAR1,
            vec![Operand::Imm(temp_result_slot)],
            &format!("temp var {temp_result_slot}"),
        );
        self.emit(Op::RETURN_STK, vec![]);
    }

    /// Begin one inline exception range and advance the shared range index.
    fn begin_inline_catch_range(&mut self) -> usize {
        let begin = self.emit(
            Op::BEGIN_CATCH4,
            vec![Operand::Imm(
                i32::try_from(self.catch_depth).expect("catch_depth fits in i32"),
            )],
        );
        self.catch_depth += 1;
        begin
    }

    /// Bind the caught error result/options to the handler's declared local
    /// variables. The typed try-clause parser owns which names are present;
    /// this helper owns their bytecode transfer from the shared temp slots.
    fn emit_try_error_bindings(
        &mut self,
        bindings: &TryHandlerBindings<'_>,
        result_slot: Option<i32>,
        options_slot: Option<i32>,
        temp_result_slot: i32,
        temp_opts_slot: i32,
    ) {
        if let (Some(name), Some(slot)) = (&bindings.result_var, result_slot) {
            self.emit_comment(
                Op::LOAD_SCALAR1,
                vec![Operand::Imm(temp_result_slot)],
                &format!("temp var {temp_result_slot}"),
            );
            self.emit_comment(
                Op::STORE_SCALAR1,
                vec![Operand::Imm(slot)],
                &format!("var \"{name}\""),
            );
            self.emit(Op::POP, vec![]);
        }
        if let (Some(name), Some(slot)) = (&bindings.options_var, options_slot) {
            self.emit_comment(
                Op::LOAD_SCALAR1,
                vec![Operand::Imm(temp_opts_slot)],
                &format!("temp var {temp_opts_slot}"),
            );
            self.emit_comment(
                Op::STORE_SCALAR1,
                vec![Operand::Imm(slot)],
                &format!("var \"{name}\""),
            );
            self.emit(Op::POP, vec![]);
        }
    }

    /// Emit inline `try { body } on error {var} { handler }` bytecodes.
    pub fn emit_try_on_error_inline(
        &mut self,
        command: &str,
        args: &[(String, bool)],
        normal_exit: &str,
    ) {
        let bindings = self
            .try_on_error_inline_bindings(command, args)
            .expect("caller proved the typed literal try/on-error shape");
        self.emit_try_on_error_with_bindings(args, normal_exit, &bindings);
    }

    fn emit_try_on_error_with_bindings(
        &mut self,
        args: &[(String, bool)],
        normal_exit: &str,
        bindings: &TryHandlerBindings<'_>,
    ) {
        let try_body_text = &args[bindings.body_index].0;
        let handler_body_text = &args[bindings.handler_body_index].0;

        // Allocate LVT slots in tclsh order
        let msg_slot = bindings
            .result_var
            .as_ref()
            .map(|name| bytecode_imm(self.lvt.intern(name)));
        let handler_opts_slot = bindings
            .options_var
            .as_ref()
            .map(|name| bytecode_imm(self.lvt.intern(name)));
        let temp_result_name = format!("#temp{}", self.catch_depth);
        let temp_opts_name = format!("#temp{}", self.catch_depth + 1);
        let temp_result_slot = bytecode_imm(self.lvt.intern_synthetic(&temp_result_name));
        let temp_opts_slot = bytecode_imm(self.lvt.intern_synthetic(&temp_opts_name));

        let initial_depth = self.catch_depth;

        // Try body exception range
        let try_begin_idx = self.begin_inline_catch_range();

        // Compile the complete try body in this activation so a yield freezes
        // this phase's live exception range.
        self.in_catch_range(|ctx| {
            ctx.emit_segmented_inline_body(try_body_text, InlineBodyEmitter::Catch);
        });

        // Normal exit from try body
        self.emit(Op::END_CATCH, vec![]);
        self.emit_comment(
            Op::JUMP4,
            vec![Operand::Label(normal_exit.to_owned())],
            "try_on",
        );

        // Exception handler for try body. The out-of-band target is the VM's
        // analogue of C Tcl's exception-range catch offset.
        let try_exception = self.fresh_label("try_on_body_exception");
        self.place_label(&try_exception);
        self.instructions[try_begin_idx].catch_target = Some(try_exception);
        self.emit(Op::PUSH_RETURN_CODE, vec![]);
        self.emit(Op::PUSH_RESULT, vec![]);
        self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        self.emit(Op::END_CATCH, vec![]);

        // Store return opts and result to temps
        self.emit_comment(
            Op::STORE_SCALAR1,
            vec![Operand::Imm(temp_opts_slot)],
            &format!("temp var {temp_opts_slot}"),
        );
        self.emit(Op::POP, vec![]);
        self.emit_comment(
            Op::STORE_SCALAR1,
            vec![Operand::Imm(temp_result_slot)],
            &format!("temp var {temp_result_slot}"),
        );
        self.emit(Op::POP, vec![]);

        // Return code dispatch: check if code == 1 (TCL_ERROR)
        self.emit(Op::DUP, vec![]);
        self.push_lit("1");
        self.emit(Op::EQ, vec![]);
        let no_match = self.fresh_label("try_on_nomatch");
        self.emit_comment(
            Op::JUMP_FALSE4,
            vec![Operand::Label(no_match.clone())],
            "try_on",
        );

        // Matched error handler (code == 1)
        self.emit(Op::POP, vec![]);
        self.emit_try_error_bindings(
            bindings,
            msg_slot,
            handler_opts_slot,
            temp_result_slot,
            temp_opts_slot,
        );

        // Handler body exception range
        let handler_begin_idx = self.begin_inline_catch_range();

        // Compile handler body
        self.in_catch_range(|ctx| ctx.emit_try_handler_body(handler_body_text));

        // Normal exit from handler body
        self.emit(Op::END_CATCH, vec![]);
        self.emit_comment(
            Op::JUMP4,
            vec![Operand::Label(normal_exit.to_owned())],
            "try_on",
        );

        // Exception handler for handler body.
        let handler_exception = self.fresh_label("try_on_handler_exception");
        self.place_label(&handler_exception);
        self.instructions[handler_begin_idx].catch_target = Some(handler_exception);
        self.emit(Op::PUSH_RESULT, vec![]);
        self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        self.emit(Op::PUSH_RETURN_CODE, vec![]);
        self.emit(Op::END_CATCH, vec![]);

        // Check if handler exception code == 1 for -during merge
        self.push_lit("1");
        self.emit(Op::EQ, vec![]);
        let shared_cleanup = self.fresh_label("try_on_cleanup");
        self.emit(
            Op::JUMP_FALSE1,
            vec![Operand::Label(shared_cleanup.clone())],
        );

        // -during merge
        self.emit_try_during_merge(temp_opts_slot);

        // Shared cleanup
        self.place_label(&shared_cleanup);
        self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
        self.emit(Op::RETURN_STK, vec![]);
        self.emit_comment(
            Op::JUMP4,
            vec![Operand::Label(normal_exit.to_owned())],
            "try_on",
        );

        // No match (code != 1): re-raise
        self.place_label(&no_match);
        self.emit_try_no_match_reraise(temp_opts_slot, temp_result_slot);

        // Restore catch depth
        self.catch_depth = initial_depth;
    }

    /// Compile a complete try/on handler body inline with `startCommand` at
    /// each command boundary.
    pub fn emit_try_handler_body(&mut self, body_text: &str) {
        self.emit_segmented_inline_body(body_text, InlineBodyEmitter::TryHandler);
    }

    /// Compile one command of a try/on handler body.
    fn emit_try_handler_command(&mut self, body_text: &str) {
        let parts = parse_cmd_parts(body_text, self.word_config());
        if parts.is_empty() {
            self.push_lit("");
            return;
        }

        let cmd = &parts[0].0;
        let cmd_args = &parts[1..];

        let sc_label = self.fresh_label("handler_body_end");
        self.emit_comment(
            Op::START_CMD,
            vec![Operand::Label(sc_label.clone()), Operand::Imm(1)],
            "",
        );
        self.cmd_index += 1;

        let arg_refs: Vec<&str> = cmd_args.iter().map(|(arg, _)| arg.as_str()).collect();
        let inline_lowering = self.inline_lowering_hook(cmd, &arg_refs);
        match inline_lowering {
            // The registry's typed lowering hook proves that this is the
            // two-argument `set` shape, but its first word is still a Tcl
            // variable-name word. The specialised STORE_SCALAR1 path cannot
            // perform Tcl's dynamic name substitution (e.g. `set $v value`),
            // so decline it unless the shared scalar-name shape proves the
            // target is a procedure-local name.
            Some((LoweringHookId::Set, binding))
                if cmd_args.len() == 2
                    && !tcl_syntax::naming::word_is_dynamic(&cmd_args[0].0, cmd_args[0].1)
                    && is_inline_local_scalar_name(&cmd_args[0].0) =>
            {
                self.require_command_binding(&binding);
                self.emit_cmd_subst_arg(&cmd_args[1].0, cmd_args[1].1);
                self.store_var(&cmd_args[0].0);
            }
            _ => {
                self.emit_generic_cmd_subst(&super::cmd_subst::head_spelling(&parts[0]), cmd_args);
            }
        }

        self.place_label(&sc_label);
    }

    // Inline catch compilation.

    /// Open C's `catch` exception range.
    ///
    /// Pre-interns the result and options variables so the slots land where C
    /// puts them: `catch {set q $x} m o` gives m=1, o=2 and only then q=3.
    ///
    /// Returns the `beginCatch4` index and its handler label, for
    /// [`Self::emit_catch_region_epilogue`] to place and back-patch.
    pub fn emit_catch_region_prologue(
        &mut self,
        result_var: Option<&str>,
        options_var: Option<&str>,
    ) -> (usize, String) {
        for name in [result_var, options_var].into_iter().flatten() {
            if self.is_proc && !is_qualified(name) {
                self.lvt.intern(name);
            }
        }

        let begin_idx = self.emit(
            Op::BEGIN_CATCH4,
            vec![Operand::Imm(
                i32::try_from(self.catch_depth).expect("catch_depth fits in i32"),
            )],
        );
        self.catch_depth += 1;
        (begin_idx, self.fresh_label("catch_handler"))
    }

    /// Close the range opened by [`Self::emit_catch_region_prologue`] and
    /// store `catch`'s results.
    ///
    /// Measured against `tcl::unsupported::disassemble` on 9.0.4. For
    /// `proc p {x} { catch {set q $x} m o }` C emits, after the body:
    ///
    /// ```text
    /// push1 0             # "0"      <- normal completion pushes code 0
    /// jump1 +4
    /// pushResult                     <- handler pushes result and code
    /// pushReturnCode
    /// pushReturnOpts                 <- 3-arg only, reached by both paths
    /// endCatch
    /// storeScalar1 %v2    # var "o"  <- options come off the top first
    /// pop
    /// reverse 2
    /// storeScalar1 %v1    # var "m"
    /// pop
    /// ```
    ///
    /// Both paths arrive the same depth: normal completion leaves the body's
    /// own result below the pushed code, the handler pushes result and code
    /// itself.
    pub fn emit_catch_region_epilogue(
        &mut self,
        begin_idx: usize,
        handler_label: &str,
        result_var: Option<&str>,
        options_var: Option<&str>,
    ) {
        self.push_lit("0");
        let converge = self.fresh_label("catch_converge");
        self.emit(Op::JUMP1, vec![Operand::Label(converge.clone())]);

        self.place_label(handler_label);
        self.emit(Op::PUSH_RESULT, vec![]);
        self.emit(Op::PUSH_RETURN_CODE, vec![]);

        self.place_label(&converge);
        if options_var.is_some() {
            self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        }
        self.instructions[begin_idx].catch_target = Some(handler_label.to_owned());

        self.catch_depth -= 1;
        self.emit(Op::END_CATCH, vec![]);

        if let Some(ov) = options_var {
            self.store_catch_var(ov);
            self.emit(Op::POP, vec![]);
        }
        self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
        if let Some(rv) = result_var {
            self.store_catch_var(rv);
        }
        self.emit(Op::POP, vec![]);

        // `catch` in statement position: its return code is the statement's
        // value, and every statement's value is popped. In final position
        // `remove_trailing_pop` takes this one back off again, which is how C
        // ends `proc p {x} {catch {…}}` with the code still on the stack.
        self.emit(Op::POP, vec![]);
    }

    /// Store the top of the stack in the scalar `name`. A same-frame `eval`
    /// body has no compiled locals, so its store takes the name from below the
    /// value.
    fn store_catch_var(&mut self, name: &str) {
        if needs_stk_var_ref(name, self.compiles_locals()) {
            self.push_lit_exact(name);
            self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
        }
        self.store_var(name);
    }

    /// Emit a whole `catch` region: open the range, compile the body, close it.
    ///
    /// The body is emitted here rather than by the ordinary block walk because
    /// that walk pops every statement's value, and `catch` needs the body's
    /// last result left on the stack for its result variable. The CFG builder
    /// only inlines a body that lowers to this one straight-line block
    /// (`lower_catch_dispatch`), so there is never a later block to miss.
    pub fn emit_catch_region_inline(
        &mut self,
        cfg: &CfgFunction,
        catch_body_name: &str,
        result_var: Option<&str>,
        options_var: Option<&str>,
    ) {
        let body_blk = cfg
            .block_by_name(catch_body_name)
            .expect("catch body block present");

        let (begin_idx, handler_label) = self.emit_catch_region_prologue(result_var, options_var);
        // Only the *last* statement's value is `catch`'s result; every earlier
        // one is discarded exactly as ordinary script execution discards it.
        // `emit_try_body_stmt` strips the trailing pop to keep a value on the
        // stack, so it is right for the final statement and wrong for the
        // others — without this `catch {set x 1; set y 2}` leaves `1` under
        // the result, and a loop around it grows the operand stack without
        // bound. C pops after each non-final command.
        let last = body_blk
            .statements
            .iter()
            .rposition(Statement::is_executable_invocation);
        self.in_catch_range(|ctx| {
            for (index, stmt) in body_blk.statements.iter().enumerate() {
                if !stmt.is_executable_invocation() {
                    continue;
                }
                if Some(index) == last {
                    ctx.emit_try_body_stmt(stmt);
                } else {
                    let mut ugi = false;
                    ctx.emit_stmt(stmt, &mut ugi);
                    ctx.cmd_index += 1;
                }
            }
        });
        if last.is_none() {
            self.push_lit("");
        }
        self.emit_catch_region_epilogue(begin_idx, &handler_label, result_var, options_var);
    }

    // Inline try/finally compilation.

    /// Emit inline `try { body } finally { cleanup }` bytecodes.
    pub fn emit_try_finally_inline(
        &mut self,
        cfg: &CfgFunction,
        try_body_name: &str,
        try_finally_name: &str,
    ) {
        let body_blk = cfg
            .block_by_name(try_body_name)
            .expect("try body block present");
        let finally_blk = cfg
            .block_by_name(try_finally_name)
            .expect("try finally block present");

        // try body
        self.emit(
            Op::BEGIN_CATCH4,
            vec![Operand::Imm(
                i32::try_from(self.catch_depth).expect("catch_depth fits in i32"),
            )],
        );
        self.catch_depth += 1;

        for stmt in &body_blk.statements {
            self.emit_try_body_stmt(stmt);
        }

        // Transition: jump over pushResult, converge at pushReturnOpts + endCatch
        let conv = self.fresh_label("try_conv");
        self.emit(Op::JUMP1, vec![Operand::Label(conv.clone())]);
        self.emit(Op::PUSH_RESULT, vec![]);
        self.place_label(&conv);
        self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        self.emit(Op::END_CATCH, vec![]);

        // finally body
        self.emit(
            Op::BEGIN_CATCH4,
            vec![Operand::Imm(
                i32::try_from(self.catch_depth).expect("catch_depth fits in i32"),
            )],
        );
        self.catch_depth += 1;

        for stmt in &finally_blk.statements {
            self.emit_try_finally_stmt(stmt);
        }

        // Normal exit from finally
        self.emit(Op::END_CATCH, vec![]);
        self.emit(Op::POP, vec![]);
        let normal_exit = self.fresh_label("try_normal");
        self.emit(Op::JUMP1, vec![Operand::Label(normal_exit.clone())]);

        // Exception handler for the finally body
        self.emit(Op::PUSH_RESULT, vec![]);
        self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        self.emit(Op::PUSH_RETURN_CODE, vec![]);
        self.emit(Op::END_CATCH, vec![]);

        // Check return code == 1 for -during merge
        self.push_lit("1");
        self.emit(Op::EQ, vec![]);
        let shared_cleanup = self.fresh_label("try_cleanup");
        self.emit(
            Op::JUMP_FALSE1,
            vec![Operand::Label(shared_cleanup.clone())],
        );

        // -during option merging
        self.push_lit("-during");
        self.emit(Op::OVER, vec![Operand::Imm(3)]);
        self.emit(Op::LIST, vec![Operand::Imm(2)]);
        self.emit(Op::LIST_CONCAT, vec![]);

        // Shared cleanup
        self.place_label(&shared_cleanup);
        self.emit(Op::REVERSE, vec![Operand::Imm(4)]);
        self.emit(Op::POP, vec![]);
        self.emit(Op::POP, vec![]);
        let return_target = self.fresh_label("try_return");
        self.emit(Op::JUMP1, vec![Operand::Label(return_target.clone())]);

        // Normal exit: swap result and return opts
        self.place_label(&normal_exit);
        self.emit(Op::REVERSE, vec![Operand::Imm(2)]);

        // Return / re-raise
        self.place_label(&return_target);
        self.emit(Op::RETURN_STK, vec![]);

        // Restore catch depth
        self.catch_depth -= 2;
    }

    /// Emit a statement in try-body context.
    ///
    /// A call whose spec carries the [`InlineCodegenHookId::Error`]
    /// inline hook (i.e. `error`, whose first argument is the message)
    /// emits the `returnImm 1 0` throw sequence directly; the raw-name
    /// equality on the spec keeps qualified spellings on the generic
    /// statement path, as the retired `command == "error"` check did.
    pub fn emit_try_body_stmt(&mut self, stmt: &Statement) {
        if let Statement::Call {
            command,
            args,
            tokens,
            ..
        } = stmt
            && let [message] = args.as_slice()
            && self.inline_codegen_hook(
                command,
                &args.iter().map(String::as_str).collect::<Vec<_>>(),
            ) == Some(InlineCodegenHookId::Error)
        {
            let error_info_command = self.error_info_source_text(stmt.span());
            let braced = tokens
                .as_ref()
                .is_some_and(|tokens| tokens.arg_is_braced_literal(0));
            self.emit_value_word(message, braced);
            self.push_lit("");
            let throw = self.emit(Op::RETURN_IMM, vec![Operand::Imm(1), Operand::Imm(0)]);
            self.instructions[throw].error_stack_context = Some(ErrorStackContext::CommandResult {
                head: command.clone(),
                error_info_command,
            });
            self.cmd_index += 1;
            return;
        }
        let mut ugi = false;
        self.emit_stmt(stmt, &mut ugi);
        // Remove trailing pop — result stays on stack
        if self.instructions.last().is_some_and(|i| i.op == Op::POP) {
            self.instructions.pop();
        }
        self.cmd_index += 1;
    }

    /// Emit a statement in finally-body context.
    pub fn emit_try_finally_stmt(&mut self, stmt: &Statement) {
        let mut ugi = false;
        self.emit_stmt(stmt, &mut ugi);
        // Remove trailing pop — result stays on stack
        if self.instructions.last().is_some_and(|i| i.op == Op::POP) {
            self.instructions.pop();
        }
        self.cmd_index += 1;
    }
}

// Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfg::Block;
    use tcl_registry::CommandRegistry;

    /// The catch-body `expr` re-parse follows the compile's dialect, and its
    /// operator set follows the target release: `catch {expr {2 ** 3}}`
    /// compiled for 8.4 must not fold to a push of `8` and report success,
    /// since the same source evaluated through `exprStk` is rejected as C Tcl
    /// 8.4 rejects it.
    #[test]
    fn catch_body_expr_follows_the_compile_target_release() {
        let registry = CommandRegistry::build_default();

        let mut old = CodegenCtx::new(true, &[], &registry);
        old.dialect =
            Some(tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile());
        old.emit_catch_body("expr {2 ** 3}");
        let ops: Vec<Op> = old.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::EXPR_STK), "{ops:?}");
        assert!(old.literals.entries().iter().any(|l| l == "2 ** 3"));

        let mut modern = CodegenCtx::new(true, &[], &registry);
        modern.dialect =
            Some(tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile());
        modern.emit_catch_body("expr {2 ** 3}");
        let ops: Vec<Op> = modern.instructions.iter().map(|i| i.op).collect();
        assert!(!ops.contains(&Op::EXPR_STK), "{ops:?}");
        assert!(modern.literals.entries().iter().any(|l| l == "8"));
    }

    /// A catch body is a fresh script parse. Its `{*}` marker must reach the
    /// expansion-aware command emitter instead of becoming a literal `*`
    /// argument beside the value to expand.
    #[test]
    fn catch_body_preserves_argument_expansion() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &["args"], &registry);
        ctx.dialect =
            Some(tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile());

        ctx.emit_catch_body("Configure {*}$args");

        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::EXPAND_START), "{ops:?}");
        assert!(ops.contains(&Op::EXPAND_STKTOP), "{ops:?}");
        assert!(ops.contains(&Op::INVOKE_EXPANDED), "{ops:?}");
        assert!(!ops.contains(&Op::INVOKE_STK1), "{ops:?}");
        assert!(
            ctx.literals.entries().iter().all(|literal| literal != "*"),
            "the expansion marker must not enter argv: {:?}",
            ctx.literals.entries()
        );
    }

    /// C 8.6 compiles a substituted script word of `catch`, `try` and `for`
    /// with the command where its compiler compiles the command, and leaves
    /// it to the command otherwise. Measured on tclsh 8.6.18 with a canonical
    /// list holding a literal index it compiles apart.
    #[test]
    fn the_release_compiles_a_substituted_catch_try_or_for_script_word() {
        let registry = CommandRegistry::build_default();
        let compiled = |is_proc: bool, command: &str, args: &[(&str, bool)]| {
            CodegenCtx::new(is_proc, &[], &registry).release_compiled(command, args)
        };
        let word = |is_proc: bool, command: &str, args: &[(&str, bool)]| {
            compiled(is_proc, command, args).and_then(|compiled| compiled.script_word)
        };
        let b = ("$b", false);
        let handler = [("on", false), ("ok", false), ("r", true), ("set r", true)];
        let with_handler = |body| [&[body][..], &handler[..]].concat();
        assert_eq!(word(true, "catch", &[b, ("r", false)]), Some(1));
        assert_eq!(
            word(true, "catch", &[b, ("r", false), ("o", false)]),
            Some(1)
        );
        assert_eq!(word(false, "catch", &[b]), Some(1));
        // Outside a procedure body the variable must already be a local of
        // the frame the script runs in.
        assert_eq!(
            compiled(false, "catch", &[b, ("r", false)]),
            Some(tcl_bytecode::ReleaseCompiled {
                script_word: Some(1),
                frame_local_words: 0b100,
                in_procedure_only: false,
            })
        );
        assert_eq!(
            compiled(true, "catch", &[b, ("r", false)]).map(|c| c.frame_local_words),
            Some(0)
        );
        assert_eq!(word(true, "catch", &[b, ("::r", false)]), None);
        assert_eq!(word(true, "catch", &[b, ("a(x)", false)]), None);
        assert_eq!(word(true, "catch", &[b, ("$r", false)]), None);
        assert_eq!(
            word(true, "catch", &[("set x 1", true), ("r", false)]),
            None
        );
        assert_eq!(word(false, "try", &[b]), Some(1));
        assert_eq!(
            word(false, "try", &[b, ("finally", false), ("", true)]),
            Some(1)
        );
        assert_eq!(word(true, "try", &with_handler(b)), Some(1));
        assert_eq!(word(false, "try", &with_handler(b)), None);
        assert_eq!(
            word(
                true,
                "try",
                &[b, ("trap", false), ("", true), ("", true), ("", true)]
            ),
            None
        );
        assert_eq!(
            word(
                true,
                "try",
                &[b, ("on", false), ("ok", false), ("r", true), ("$h", false)]
            ),
            None
        );
        assert_eq!(
            word(
                true,
                "try",
                &[b, ("on", false), ("ok", false), ("::r", true), ("", true)]
            ),
            None
        );
        assert_eq!(
            word(true, "try", &[b, ("finally", false), ("$f", false)]),
            None
        );
        assert_eq!(
            word(true, "for", &[b, ("0", true), ("", true), ("", true)]),
            Some(1)
        );
        assert_eq!(word(true, "for", &[b, ("0", true), ("", true), b]), None);
        assert_eq!(word(true, "lmap", &[("x", false), ("1", true), b]), None);
        assert_eq!(word(true, "eval", &[b]), None);

        // A compiled `try` binds its matched clause's variables whatever its
        // body: `try {set x 1} on ok {r} - on error {e} {…}` in a procedure.
        let falls_through = [
            ("set x 1", true),
            ("on", false),
            ("ok", false),
            ("r", true),
            ("-", false),
            ("on", false),
            ("error", false),
            ("e", true),
            ("list $r", true),
        ];
        let literal = Some(tcl_bytecode::ReleaseCompiled {
            script_word: None,
            frame_local_words: 0,
            in_procedure_only: false,
        });
        assert_eq!(compiled(true, "try", &falls_through), literal);
        assert_eq!(compiled(false, "try", &falls_through), None);
        let mut dynamic = falls_through;
        dynamic[8] = ("$h", false);
        assert_eq!(compiled(true, "try", &dynamic), None);
    }

    #[test]
    fn catch_inline_emits_begin_end_catch() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_catch_inline("set x 1", Some("result"), None);
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::BEGIN_CATCH4));
        assert!(ops.contains(&Op::END_CATCH));
    }

    #[test]
    fn inline_catch_ignores_a_trailing_unseen_call_marker() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let mut cfg = CfgFunction::new("::p", "entry_0");
        let body = cfg.intern_block("catch_body_1");
        cfg.blocks.insert(
            body,
            Block {
                name: "catch_body_1".into(),
                statements: vec![
                    Statement::Call {
                        span: tcl_lexer::Span::new(0, 0),
                        command: "puts".into(),
                        canonical_command: None,
                        args: vec!["body".into()],
                        defs: vec![],
                        reads: vec![],
                        reads_own_defs: false,
                        safe_on_uninit: false,
                        tokens: None,
                        foreach_groups: None,
                    },
                    Statement::unseen_call_marker(tcl_lexer::Span::new(0, 0)),
                ],
                terminator: None,
            },
        );

        ctx.emit_catch_region_inline(&cfg, "catch_body_1", None, None);

        assert_eq!(ctx.cmd_index, 1, "the marker is not a catch-body command");
        assert!(
            ctx.instructions
                .iter()
                .any(|instruction| instruction.op == Op::END_CATCH),
            "the real final command still supplies the catch result",
        );
    }

    #[test]
    fn catch_inline_multicommand_body_preserves_each_command_boundary() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.dialect =
            Some(tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile());
        let body = "set x [yield a]; error \"boom-$x\"";

        ctx.emit_catch_inline(body, Some("result"), None);

        let ops: Vec<Op> = ctx
            .instructions
            .iter()
            .map(|instruction| instruction.op)
            .collect();
        assert!(ops.contains(&Op::BEGIN_CATCH4), "{ops:?}");
        assert!(!ops.contains(&Op::EVAL_STK), "{ops:?}");
        assert!(ops.contains(&Op::END_CATCH), "{ops:?}");
        assert!(
            ops.windows(2)
                .any(|pair| pair == [Op::INVOKE_STK1, Op::STORE_SCALAR1]),
            "the nested yield must finish before the local store: {ops:?}"
        );
        let markers: Vec<_> = ctx
            .instructions
            .iter()
            .filter(|instruction| instruction.op == Op::START_CMD)
            .map(|instruction| {
                (
                    instruction.source_cmd_text.as_str(),
                    instruction.operands.get(1),
                )
            })
            .collect();
        assert_eq!(
            markers,
            [
                ("set x [yield a]", Some(&Operand::Imm(2))),
                ("error \"boom-$x\"", Some(&Operand::Imm(1))),
            ]
        );
        assert!(
            ctx.literals.entries().iter().all(|literal| literal != ";"),
            "the command separator must not become an argument: {:?}",
            ctx.literals.entries()
        );
    }

    #[test]
    fn catch_inline_incomplete_body_uses_catchable_script_path() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_catch_inline("set x {", Some("result"), None);

        let ops: Vec<Op> = ctx
            .instructions
            .iter()
            .map(|instruction| instruction.op)
            .collect();
        assert!(ops.contains(&Op::EVAL_STK), "{ops:?}");
    }

    #[test]
    fn catch_inline_runs_complete_prefix_before_fatal_command_tail() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_catch_inline("incr side; set x \"", Some("result"), None);

        let ops: Vec<Op> = ctx
            .instructions
            .iter()
            .map(|instruction| instruction.op)
            .collect();
        let prefix_invoke = ops
            .iter()
            .position(|op| matches!(op, Op::INVOKE_STK1 | Op::INVOKE_STK4))
            .expect("complete prefix command is emitted");
        let tail_eval = ops
            .iter()
            .position(|op| *op == Op::EVAL_STK)
            .expect("malformed tail reaches runtime eval");
        assert!(prefix_invoke < tail_eval, "{ops:?}");
        assert!(
            ctx.literals
                .entries()
                .iter()
                .any(|literal| literal == "set x \""),
            "only the malformed command suffix reaches runtime eval: {:?}",
            ctx.literals.entries()
        );
        assert!(
            ctx.literals
                .entries()
                .iter()
                .all(|literal| literal != "incr side; set x \""),
            "the complete prefix must not be replayed by runtime eval: {:?}",
            ctx.literals.entries()
        );
    }

    #[test]
    fn lenient_try_variable_list_can_exceed_the_compiled_binding_limit() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = [
            ("error x", true),
            ("on", false),
            ("error", false),
            ("a\\\n b c", true),
            ("set done yes", true),
        ];
        assert!(ctx.release_compiled("try", &args).is_some());

        let mut jim = CodegenCtx::new(true, &[], &registry);
        jim.word_rules = tcl_syntax::word_rules::WordValueRules::JIM;
        assert!(jim.release_compiled("try", &args).is_none());
    }

    #[test]
    fn nested_try_multicommand_phases_keep_live_ranges_and_boundaries() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.dialect =
            Some(tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile());
        let normal = ctx.fresh_label("normal");

        ctx.emit_try_on_error_inline(
            "try",
            &[
                ("set x ok; error boom-$x".into(), true),
                ("on".into(), false),
                ("error".into(), false),
                ("message".into(), false),
                (
                    "set suffix handled; set message $message/$suffix".into(),
                    true,
                ),
            ],
            &normal,
        );
        ctx.place_label(&normal);

        let begin_ranges: Vec<_> = ctx
            .instructions
            .iter()
            .filter(|instruction| instruction.op == Op::BEGIN_CATCH4)
            .collect();
        assert_eq!(begin_ranges.len(), 2);
        assert!(
            begin_ranges
                .iter()
                .all(|instruction| instruction.catch_target.is_some()),
            "both try phases need live VM exception targets: {begin_ranges:?}"
        );
        assert!(
            ctx.literals.entries().iter().all(|literal| literal != ";"),
            "phase separators must not become arguments: {:?}",
            ctx.literals.entries()
        );
        assert!(
            ctx.instructions
                .iter()
                .filter(|instruction| instruction.op == Op::POP)
                .count()
                >= 2,
            "each phase must discard its non-final command result"
        );
    }

    #[test]
    fn nested_try_binds_both_typed_handler_variables() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let normal = ctx.fresh_label("normal");

        ctx.emit_try_on_error_inline(
            "try",
            &[
                ("error boom".into(), true),
                ("on".into(), false),
                ("error".into(), false),
                ("message options".into(), true),
                ("list $message [dict get $options -code]".into(), true),
            ],
            &normal,
        );

        let lvt = ctx.lvt.entries();
        assert!(lvt.iter().any(|name| name == "message"), "{lvt:?}");
        assert!(lvt.iter().any(|name| name == "options"), "{lvt:?}");
        assert!(
            ctx.instructions
                .iter()
                .filter(|instruction| instruction.op == Op::STORE_SCALAR1)
                .count()
                >= 4,
            "result/options temps and both handler bindings must be stored"
        );
    }

    #[test]
    fn nested_try_declines_unbraced_dynamic_phase_words() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);

        ctx.emit_catch_inline(
            "try $body on error {message options} $handler",
            Some("result"),
            None,
        );

        let ops: Vec<Op> = ctx
            .instructions
            .iter()
            .map(|instruction| instruction.op)
            .collect();
        assert_eq!(
            ops.iter().filter(|&&op| op == Op::BEGIN_CATCH4).count(),
            1,
            "only the outer catch may specialise a dynamic try: {ops:?}"
        );
        assert!(
            ops.contains(&Op::INVOKE_STK1),
            "generic try invoke: {ops:?}"
        );
        assert!(
            !ctx.lvt.entries().iter().any(|name| name == "message"),
            "a declined handler must not allocate specialised bindings"
        );
    }

    #[test]
    fn catch_inline_stores_result_var() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_catch_inline("set x 1", Some("res"), None);
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::STORE_SCALAR1));
    }

    #[test]
    fn catch_inline_with_options_var() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_catch_inline("set x 1", Some("res"), Some("opts"));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::PUSH_RETURN_OPTS));
        // Two stores: one for opts, one for result
        let store_count = ops.iter().filter(|&&o| o == Op::STORE_SCALAR1).count();
        assert!(store_count >= 2);
    }

    #[test]
    fn catch_return_simple() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_catch_body("return hello");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::RETURN_IMM));
    }

    #[test]
    fn catch_return_with_code() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_catch_body("return -code error oops");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::RETURN_IMM));
    }

    #[test]
    fn catch_return_leaves_computed_and_unknown_options_to_the_command() {
        let registry = CommandRegistry::build_default();
        for body in [
            "return -code $code oops",
            "return -code bad oops",
            "return -level -1 oops",
            "return -errorcode X oops",
            "return -- oops",
            "return a b",
        ] {
            let mut ctx = CodegenCtx::new(true, &[], &registry);
            ctx.emit_catch_body(body);
            assert!(
                ctx.instructions.iter().all(|i| i.op != Op::RETURN_IMM),
                "{body}"
            );
        }
    }

    #[test]
    fn catch_error_emits_return_imm() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_catch_error("error", "error oops", &[("oops".into(), false)]);
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::RETURN_IMM));
    }

    #[test]
    fn detect_div_by_zero() {
        let node = ExprNode::Binary {
            op: BinOp::Div,
            left: Box::new(ExprNode::Literal {
                text: "1".into(),
                start: 0,
                end: 1,
            }),
            right: Box::new(ExprNode::Literal {
                text: "0".into(),
                start: 4,
                end: 5,
            }),
        };
        let result = detect_const_expr_error(&node);
        assert!(result.is_some());
        assert_eq!(result.unwrap().0, "divide by zero");
    }

    #[test]
    fn no_error_for_non_zero() {
        let node = ExprNode::Binary {
            op: BinOp::Div,
            left: Box::new(ExprNode::Literal {
                text: "1".into(),
                start: 0,
                end: 1,
            }),
            right: Box::new(ExprNode::Literal {
                text: "2".into(),
                start: 4,
                end: 5,
            }),
        };
        assert!(detect_const_expr_error(&node).is_none());
    }

    // Registry drift: catch-body classifications.

    /// The registry's `NEEDS_START_CMD` set must equal the set pinned here,
    /// so a stamping change is a conscious decision rather than a silent
    /// bytecode change.
    #[test]
    fn needs_start_cmd_trait_matches_previous_hardcoded_set() {
        let registry = CommandRegistry::build_default();
        let mut got = registry.commands_with_trait(Traits::NEEDS_START_CMD);
        got.sort_unstable();
        assert_eq!(got, ["break", "continue", "error", "expr", "return"]);
    }

    /// `break` in a catch body keeps its inline `break` opcode under a
    /// `startCommand` wrap (hook + trait both registry-resolved).
    #[test]
    fn catch_body_break_emits_break_op() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_catch_body("break");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::BREAK), "expected BREAK, got {ops:?}");
        assert!(
            ops.contains(&Op::START_CMD),
            "break needs a startCommand wrap, got {ops:?}"
        );
    }

    /// `::error` names the global builtin, which C compiles as it compiles
    /// `error` (`TclCompileErrorCmd`).
    #[test]
    fn catch_body_qualified_error_compiles_as_error() {
        let registry = CommandRegistry::build_default();
        let qualified = {
            let mut ctx = CodegenCtx::new(true, &[], &registry);
            ctx.emit_catch_body("::error boom");
            ctx.instructions.iter().map(|i| i.op).collect::<Vec<Op>>()
        };
        let bare = {
            let mut ctx = CodegenCtx::new(true, &[], &registry);
            ctx.emit_catch_body("error boom");
            ctx.instructions.iter().map(|i| i.op).collect::<Vec<Op>>()
        };
        assert_eq!(qualified, bare);
    }

    /// `throw` carries `CATCHABLE_THROW` like `error`, but its first
    /// argument is the error-code *type*, not the message — it has no
    /// `Error` inline hook, so a catch body must keep the generic
    /// invoke for it (guarding the throw ≠ error distinction).
    #[test]
    fn catch_body_throw_stays_generic() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_catch_body("throw {A B} boom");
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(!ops.contains(&Op::RETURN_IMM), "no inline throw: {ops:?}");
        assert!(ops.contains(&Op::INVOKE_STK1), "generic invoke: {ops:?}");
    }
}
