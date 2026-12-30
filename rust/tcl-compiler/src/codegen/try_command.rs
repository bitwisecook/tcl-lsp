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

//! Inline compilation of `try`, after C's `TclCompileTryCmd`.
//!
//! 8.6 and 9.0 test the completion code against each handler in turn. 9.1
//! dispatches through a numeric jump table where no handler is a `trap`; the
//! choice is a registry fact
//! ([`tcl_registry::release_compilation::try_compilation`]).

use tcl_registry::release_compilation::{TryCompilation, try_compilation};
use tcl_registry::{TryClauseKind, TryControlInvocation};
use tcl_syntax::list::{is_list_space, join_list};

use super::control_flow::{ReleaseWord, is_inline_local_scalar_name};
use super::{CodegenCtx, Op, Operand, bytecode_imm};

/// A script word of a `try`.
struct TryScript {
    text: String,
    /// Lines between the command's first line and the script's.
    line: u32,
}

/// A `trap` prefix as the compiled code compares it.
struct TrapPrefix {
    list: String,
    length: i32,
}

struct TryHandler {
    code: i32,
    trap: Option<TrapPrefix>,
    result_var: Option<String>,
    options_var: Option<String>,
    /// `None` for the `-` that runs the next handler's script.
    script: Option<TryScript>,
}

struct TryPlan {
    body: TryScript,
    handlers: Vec<TryHandler>,
    finally: Option<TryScript>,
    compilation: TryCompilation,
}

impl TryPlan {
    /// Whether a handler takes the body's normal completion.
    fn handles_ok(&self) -> bool {
        self.handlers.iter().any(|handler| handler.code == 0)
    }
}

/// The locals that hold the pending result and its options.
#[derive(Clone, Copy)]
struct Pending {
    result: i32,
    options: i32,
}

/// Lines between the start of `command` and each of `args`, which it spells
/// in order. A word it does not spell verbatim counts from the last one found.
fn word_line_offsets(command: &str, args: &[(String, bool)]) -> Vec<u32> {
    let mut at = 0;
    args.iter()
        .map(|(word, _)| {
            if let Some(found) = command[at..].find(word.as_str()) {
                at += found;
            }
            let line = command[..at].bytes().filter(|byte| *byte == b'\n').count();
            if command[at..].starts_with(word.as_str()) {
                at += word.len();
            }
            u32::try_from(line).unwrap_or(u32::MAX)
        })
        .collect()
}

impl CodegenCtx<'_> {
    /// Emit a `try` the release compiles, leaving its result on the stack.
    /// `false`, with nothing emitted, leaves the command to run.
    pub(super) fn emit_try_inline(
        &mut self,
        command: &str,
        command_text: &str,
        args: &[(String, bool)],
    ) -> bool {
        let Some(plan) = self.try_plan(command, command_text, args) else {
            return false;
        };
        for name in plan
            .handlers
            .iter()
            .flat_map(|handler| [&handler.result_var, &handler.options_var])
            .flatten()
        {
            self.lvt.intern(name);
        }
        let initial_depth = self.catch_depth;
        match (&plan.finally, plan.handlers.is_empty()) {
            (None, true) => self.emit_try_script(&plan.body),
            (Some(finally), true) => self.emit_try_finally(&plan, finally),
            (None, _) => self.emit_try_handlers(&plan),
            (Some(finally), false) => self.emit_try_handlers_finally(&plan, finally),
        }
        self.catch_depth = initial_depth;
        self.seen_generic_invoke = true;
        true
    }

    /// Whether the release compiles this `try` where it stands, and what it
    /// compiles. A dynamic body keeps the command: C evaluates the word's
    /// value in the protected range.
    fn try_plan(
        &self,
        command: &str,
        command_text: &str,
        args: &[(String, bool)],
    ) -> Option<TryPlan> {
        if self.plain_command_dispatch
            || self.in_direct_command()
            || self.word_rules.list == tcl_dialect::ListParse::Lenient
        {
            return None;
        }
        let compilation = try_compilation(self.vm_release())?;
        let arg_refs: Vec<&str> = args.iter().map(|(arg, _)| arg.as_str()).collect();
        let words: Vec<ReleaseWord<'_>> = args
            .iter()
            .map(|(text, braced)| ReleaseWord {
                text,
                braced: *braced,
            })
            .collect();
        let invocation = self.try_control_invocation_for_codegen(command, &arg_refs)?;
        if !words[invocation.body_index].simple() || !self.release_compiles_try(&words, &invocation)
        {
            return None;
        }
        let lines = word_line_offsets(command_text, args);
        let script = |index: usize| TryScript {
            text: args[index].0.clone(),
            line: lines[index],
        };
        let (handlers, finally) = self.try_handlers(&words, &invocation, &script)?;
        let finally = finally.filter(|finally| {
            compilation != TryCompilation::Table || !finally.text.bytes().all(is_list_space)
        });
        if handlers
            .last()
            .is_some_and(|handler| handler.script.is_none())
        {
            return None;
        }
        Some(TryPlan {
            body: script(invocation.body_index),
            handlers,
            finally,
            compilation,
        })
    }

    fn try_handlers(
        &self,
        words: &[ReleaseWord<'_>],
        invocation: &TryControlInvocation<'_>,
        script: &dyn Fn(usize) -> TryScript,
    ) -> Option<(Vec<TryHandler>, Option<TryScript>)> {
        let mut handlers = Vec::new();
        let mut finally = None;
        for clause in &invocation.clauses {
            let (code, trap) = match clause.kind {
                TryClauseKind::Finally => {
                    finally = Some(script(clause.body_index));
                    continue;
                }
                TryClauseKind::On(code) => (i32::try_from(code.as_int()).ok()?, None),
                TryClauseKind::Trap => {
                    let selector = words[clause.selector_index?];
                    if !selector.simple() {
                        return None;
                    }
                    let prefix = self.word_rules.split_list(selector.text).ok()?;
                    let trap = TrapPrefix {
                        list: join_list(&prefix),
                        length: bytecode_imm(prefix.len()),
                    };
                    (1, Some(trap))
                }
            };
            let mut names = clause.variable_names.iter();
            if names.clone().any(|name| !is_inline_local_scalar_name(name)) {
                return None;
            }
            let mut name = || names.next().map(|name| name.clone().into_owned());
            handlers.push(TryHandler {
                code,
                trap,
                result_var: name(),
                options_var: name(),
                script: (!clause.fallthrough).then(|| script(clause.body_index)),
            });
        }
        Some((handlers, finally))
    }

    fn emit_try_script(&mut self, script: &TryScript) {
        self.intern_script_locals(&script.text);
        self.emit_segmented_inline_body(&script.text, script.line);
    }

    /// Emit `script` in the range just opened.
    fn emit_try_script_in_range(&mut self, script: &TryScript) {
        self.in_catch_range(|ctx| ctx.emit_try_script(script));
    }

    fn catch_target_here(&mut self, begins: &[usize]) {
        let target = self.fresh_label("try_caught");
        self.place_label(&target);
        for begin in begins {
            self.instructions[*begin].catch_target = Some(target.clone());
        }
    }

    fn jump(&mut self, op: Op, target: &str) {
        self.emit(op, vec![Operand::Label(target.to_owned())]);
    }

    fn pending_locals(&mut self) -> Pending {
        let mut local = |prefix: &str| {
            let name = self.fresh_label(prefix);
            bytecode_imm(self.lvt.intern_synthetic(&name))
        };
        Pending {
            result: local("#try_result"),
            options: local("#try_options"),
        }
    }

    fn load_temp(&mut self, slot: i32) {
        self.emit_comment(
            Op::LOAD_SCALAR1,
            vec![Operand::Imm(slot)],
            &format!("temp var {slot}"),
        );
    }

    fn store_temp(&mut self, slot: i32) {
        self.emit_comment(
            Op::STORE_SCALAR1,
            vec![Operand::Imm(slot)],
            &format!("temp var {slot}"),
        );
    }

    fn pop_into_temp(&mut self, slot: i32) {
        self.store_temp(slot);
        self.emit(Op::POP, vec![]);
    }

    fn emit_try_swap(&mut self, plan: &TryPlan) {
        if plan.compilation == TryCompilation::Table {
            self.emit(Op::SWAP, vec![]);
        } else {
            self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
        }
    }

    /// Push the completion the innermost range caught: its result, options
    /// and code, and close the range.
    fn push_caught_and_close(&mut self) {
        self.emit(Op::PUSH_RESULT, vec![]);
        self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        self.emit(Op::PUSH_RETURN_CODE, vec![]);
        self.emit(Op::END_CATCH, vec![]);
    }

    /// With new options on the stack under a completion code, jump to the
    /// returned label unless the code is an error.
    fn jump_unless_error(&mut self) -> String {
        self.push_lit("1");
        self.emit(Op::EQ, vec![]);
        let label = self.fresh_label("try_not_error");
        self.jump(Op::JUMP_FALSE1, &label);
        label
    }

    /// 9.1: add the pending options to those on the stack as `-during`, where
    /// the completion code above them is an error.
    fn emit_during_put(&mut self, push_pending: impl FnOnce(&mut Self)) {
        let not_error = self.jump_unless_error();
        self.push_lit("-during");
        push_pending(self);
        self.emit(Op::DICT_PUT, vec![]);
        self.place_label(&not_error);
    }

    /// Run the body in a catch range and leave its completion in `pending`,
    /// its code on the stack. Returns where a body that completed normally
    /// goes when no handler takes that.
    fn emit_try_body(&mut self, plan: &TryPlan, pending: Pending) -> Option<String> {
        let begin = self.begin_inline_catch_range();
        self.emit_try_script_in_range(&plan.body);
        let handles_ok = plan.handles_ok();
        let label = self.fresh_label("try_body_ok");
        if handles_ok {
            self.push_lit("0");
            self.emit_try_swap(plan);
            self.jump(Op::JUMP1, &label);
        } else {
            self.emit(Op::END_CATCH, vec![]);
            if plan.finally.is_some() {
                self.pop_into_temp(pending.result);
                self.push_lit("-level 0 -code 0");
                self.pop_into_temp(pending.options);
            }
            self.jump(Op::JUMP4, &label);
        }
        self.catch_target_here(&[begin]);
        self.emit(Op::PUSH_RETURN_CODE, vec![]);
        self.emit(Op::PUSH_RESULT, vec![]);
        if handles_ok {
            self.place_label(&label);
        }
        self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        self.emit(Op::END_CATCH, vec![]);
        self.pop_into_temp(pending.options);
        self.pop_into_temp(pending.result);
        (!handles_ok).then_some(label)
    }

    /// Test the code on the stack, and a `trap`'s prefix, against `handler`;
    /// a match drops the code. Returns the label of the next handler.
    fn emit_handler_test(
        &mut self,
        plan: &TryPlan,
        handler: &TryHandler,
        pending: Pending,
    ) -> String {
        let next = self.fresh_label("try_next");
        self.emit(Op::DUP, vec![]);
        let code = handler.code.to_string();
        if plan.compilation == TryCompilation::Table {
            self.push_lit_no_dedup(&code);
        } else {
            self.push_lit(&code);
        }
        self.emit(Op::EQ, vec![]);
        self.jump(Op::JUMP_FALSE4, &next);
        if let Some(trap) = &handler.trap {
            self.load_temp(pending.options);
            self.push_lit("-errorcode");
            self.emit(Op::DICT_GET, vec![Operand::Imm(1)]);
            if plan.compilation == TryCompilation::Table {
                self.push_lit_no_dedup_verbatim(&trap.list);
                self.emit(Op::ERROR_PREFIX_EQ, vec![Operand::Imm(trap.length)]);
            } else {
                self.emit(
                    Op::LIST_RANGE_IMM,
                    vec![Operand::Imm(0), Operand::Imm(trap.length - 1)],
                );
                self.push_lit_verbatim(&trap.list);
                self.emit(Op::STR_EQ, vec![]);
            }
            self.jump(Op::JUMP_FALSE4, &next);
        }
        self.emit(Op::POP, vec![]);
        next
    }

    /// Dispatch on the code through a numeric jump table. Returns the label
    /// of each handler, the first of a repeated code taking it, and of the
    /// code past them all.
    fn emit_handler_table(&mut self, plan: &TryPlan) -> (Vec<String>, String) {
        let table = self.emit(Op::JUMP_TABLE_NUM, vec![Operand::Imm(0)]);
        let mut entries = std::collections::HashMap::new();
        let labels: Vec<String> = plan
            .handlers
            .iter()
            .map(|handler| {
                let label = self.fresh_label("try_handler");
                entries
                    .entry(handler.code.to_string())
                    .or_insert_with(|| label.clone());
                label
            })
            .collect();
        self.instructions[table].jump_table = Some(entries);
        let other = self.fresh_label("try_unmatched");
        self.jump(Op::JUMP4, &other);
        (labels, other)
    }

    fn uses_table(plan: &TryPlan) -> bool {
        plan.compilation
            .dispatches_through_table(plan.handlers.iter().any(|handler| handler.trap.is_some()))
    }

    fn emit_handler_bindings(&mut self, handler: &TryHandler, pending: Pending) {
        for (name, slot) in [
            (&handler.result_var, pending.result),
            (&handler.options_var, pending.options),
        ] {
            if let Some(name) = name {
                self.load_temp(slot);
                self.store_var(name);
                self.emit(Op::POP, vec![]);
            }
        }
    }

    /// `IssueTryClausesInstructions`, and 9.1's
    /// `IssueTryTraplessClausesInstructions`.
    fn emit_try_handlers(&mut self, plan: &TryPlan) {
        let pending = self.pending_locals();
        let end = self.fresh_label("try_end");
        let body_ok = self.emit_try_body(plan, pending);
        let table = Self::uses_table(plan).then(|| self.emit_handler_table(plan));
        let mut forwards: Option<String> = None;
        for (index, handler) in plan.handlers.iter().enumerate() {
            let next = if let Some((labels, _)) = &table {
                self.place_label(&labels[index]);
                None
            } else {
                Some(self.emit_handler_test(plan, handler, pending))
            };
            self.emit_handler_bindings(handler, pending);
            if let Some(script) = &handler.script {
                if let Some(label) = forwards.take() {
                    self.place_label(&label);
                }
                self.emit_handler_script(plan, script, pending, &end);
            } else {
                let label = forwards
                    .get_or_insert_with(|| self.fresh_label("try_forward"))
                    .clone();
                self.jump(Op::JUMP4, &label);
                if plan.compilation == TryCompilation::Chain {
                    self.jump(Op::JUMP4, &end);
                }
            }
            if let Some(next) = next {
                self.place_label(&next);
            }
        }
        // No handler took the completion: raise it again.
        if let Some((_, other)) = &table {
            self.place_label(other);
        } else {
            self.emit(Op::POP, vec![]);
        }
        self.load_temp(pending.options);
        self.load_temp(pending.result);
        self.emit(Op::RETURN_STK, vec![]);
        if let Some(label) = body_ok {
            self.place_label(&label);
        }
        self.place_label(&end);
    }

    /// A handler's script where no `finally` follows: its completion is the
    /// `try`'s, an error taking the pending options as `-during`.
    fn emit_handler_script(
        &mut self,
        plan: &TryPlan,
        script: &TryScript,
        pending: Pending,
        end: &str,
    ) {
        let table = plan.compilation == TryCompilation::Table;
        if table && script.text.bytes().all(is_list_space) {
            self.push_lit("");
            self.jump(Op::JUMP4, end);
            return;
        }
        let begin = self.begin_inline_catch_range();
        self.emit_try_script_in_range(script);
        self.emit(Op::END_CATCH, vec![]);
        self.jump(Op::JUMP4, end);
        self.catch_target_here(&[begin]);
        self.push_caught_and_close();
        if table {
            self.emit_during_put(|ctx| ctx.load_temp(pending.options));
        } else {
            let not_error = self.jump_unless_error();
            self.load_temp(pending.options);
            self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
            self.pop_into_temp(pending.options);
            self.push_lit("-during");
            self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
            self.emit_during_set(pending);
            self.place_label(&not_error);
        }
        self.emit_try_swap(plan);
        self.emit(Op::RETURN_STK, vec![]);
        self.jump(Op::JUMP4, end);
    }

    /// 8.6 and 9.0: set `-during` in the options local from the key and value
    /// on the stack.
    fn emit_during_set(&mut self, pending: Pending) {
        self.emit_comment(
            Op::DICT_SET,
            vec![Operand::Imm(1), Operand::Imm(pending.options)],
            &format!("temp var {}", pending.options),
        );
    }

    /// 8.6 and 9.0: with the new options on the stack, keep the pending ones
    /// in them as `-during` and leave the result in the options local.
    fn emit_during_replace(&mut self, pending: Pending) {
        self.load_temp(pending.options);
        self.push_lit("-during");
        self.emit(Op::REVERSE, vec![Operand::Imm(3)]);
        self.pop_into_temp(pending.options);
        self.emit_during_set(pending);
    }

    /// `IssueTryClausesFinallyInstructions`, and 9.1's
    /// `IssueTryTraplessClausesFinallyInstructions`.
    fn emit_try_handlers_finally(&mut self, plan: &TryPlan, finally: &TryScript) {
        let pending = self.pending_locals();
        let body_ok = self.emit_try_body(plan, pending);
        let table = Self::uses_table(plan).then(|| self.emit_handler_table(plan));
        let run_finally = self.fresh_label("try_finally");
        let mut forwards: Option<String> = None;
        for (index, handler) in plan.handlers.iter().enumerate() {
            let last = index + 1 == plan.handlers.len();
            let next = if let Some((labels, _)) = &table {
                self.place_label(&labels[index]);
                None
            } else {
                Some(self.emit_handler_test(plan, handler, pending))
            };
            let binds = handler.result_var.is_some() || handler.options_var.is_some();
            let mut begins = Vec::new();
            if binds || handler.script.is_some() {
                begins.push(self.begin_inline_catch_range());
                self.emit_handler_bindings(handler, pending);
            }
            let mut ok = None;
            if let Some(script) = &handler.script {
                if let Some(label) = forwards.take() {
                    // An earlier `-` handler arrives with its range closed.
                    let start = self.fresh_label("try_script");
                    self.jump(Op::JUMP1, &start);
                    self.place_label(&label);
                    self.catch_depth -= 1;
                    begins.push(self.begin_inline_catch_range());
                    self.place_label(&start);
                }
                self.emit_try_script_in_range(script);
                ok = Some(self.emit_handler_ok(table.is_some()));
            } else {
                if binds {
                    self.emit(Op::END_CATCH, vec![]);
                }
                let label = forwards
                    .get_or_insert_with(|| self.fresh_label("try_forward"))
                    .clone();
                self.jump(Op::JUMP4, &label);
            }
            if !begins.is_empty() {
                self.catch_target_here(&begins);
                if table.is_some() {
                    self.push_caught_and_close();
                    self.emit_during_put(|ctx| ctx.load_temp(pending.options));
                    if let Some(label) = ok {
                        self.place_label(&label);
                    }
                    self.pop_into_temp(pending.options);
                    self.pop_into_temp(pending.result);
                } else {
                    self.emit_handler_outcome(plan, pending, ok);
                    // The last handler's value goes with the unmatched code.
                    if !last {
                        self.emit(Op::POP, vec![]);
                    }
                }
            }
            if !last {
                self.jump(Op::JUMP4, &run_finally);
            }
            if let Some(next) = next {
                self.place_label(&next);
            }
        }
        if let Some((_, other)) = &table {
            self.place_label(other);
        } else {
            self.emit(Op::POP, vec![]);
        }
        self.place_label(&run_finally);
        if let Some(label) = body_ok {
            self.place_label(&label);
        }
        self.emit_finally_script(plan, finally, pending);
    }

    /// A handler's script completed normally: put its result and options
    /// where the caught ones go, and jump there.
    fn emit_handler_ok(&mut self, table: bool) -> String {
        let label = self.fresh_label("try_handler_ok");
        if table {
            self.emit(Op::PUSH_RETURN_OPTS, vec![]);
            self.emit(Op::END_CATCH, vec![]);
        } else {
            self.push_lit("0");
            self.emit(Op::PUSH_RETURN_OPTS, vec![]);
            self.emit(Op::REVERSE, vec![Operand::Imm(3)]);
        }
        self.jump(Op::JUMP1, &label);
        label
    }

    /// Without a jump table: make a handler's completion the pending one,
    /// leaving its options on the stack.
    fn emit_handler_outcome(&mut self, plan: &TryPlan, pending: Pending, ok: Option<String>) {
        self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        self.emit(Op::PUSH_RETURN_CODE, vec![]);
        self.emit(Op::PUSH_RESULT, vec![]);
        if let Some(label) = ok {
            self.place_label(&label);
        }
        self.emit(Op::END_CATCH, vec![]);
        self.pop_into_temp(pending.result);
        if plan.compilation == TryCompilation::Table {
            self.emit_during_put(|ctx| ctx.load_temp(pending.options));
            self.store_temp(pending.options);
            return;
        }
        let not_error = self.jump_unless_error();
        self.emit_during_replace(pending);
        let done = self.fresh_label("try_outcome");
        self.jump(Op::JUMP1, &done);
        self.place_label(&not_error);
        self.store_temp(pending.options);
        self.place_label(&done);
    }

    /// Run the `finally` script of a `try` with handlers, then complete as
    /// the pending completion does, or as the script did if not normally.
    fn emit_finally_script(&mut self, plan: &TryPlan, finally: &TryScript, pending: Pending) {
        let done = self.fresh_label("try_finally_ok");
        let begin = self.begin_inline_catch_range();
        self.emit_try_script_in_range(finally);
        self.emit(Op::END_CATCH, vec![]);
        self.emit(Op::POP, vec![]);
        self.jump(Op::JUMP1, &done);
        self.catch_target_here(&[begin]);
        self.push_caught_and_close();
        if plan.compilation == TryCompilation::Table {
            self.emit_during_put(|ctx| ctx.load_temp(pending.options));
            self.pop_into_temp(pending.options);
        } else {
            let not_error = self.jump_unless_error();
            self.emit_during_replace(pending);
            self.emit(Op::POP, vec![]);
            let stored = self.fresh_label("try_finally_stored");
            self.jump(Op::JUMP1, &stored);
            self.place_label(&not_error);
            self.pop_into_temp(pending.options);
            self.place_label(&stored);
        }
        self.pop_into_temp(pending.result);
        self.place_label(&done);
        self.load_temp(pending.options);
        self.load_temp(pending.result);
        self.emit(Op::RETURN_STK, vec![]);
    }

    /// `IssueTryFinallyInstructions`: `finally` alone needs no locals.
    fn emit_try_finally(&mut self, plan: &TryPlan, finally: &TryScript) {
        let table = plan.compilation == TryCompilation::Table;
        let body_done = self.fresh_label("try_body_done");
        let begin = self.begin_inline_catch_range();
        self.emit_try_script_in_range(&plan.body);
        self.jump(Op::JUMP1, &body_done);
        self.catch_target_here(&[begin]);
        self.emit(Op::PUSH_RESULT, vec![]);
        self.place_label(&body_done);
        self.emit(Op::PUSH_RETURN_OPTS, vec![]);
        self.emit(Op::END_CATCH, vec![]);

        let begin = self.begin_inline_catch_range();
        self.emit_try_script_in_range(finally);
        self.emit(Op::END_CATCH, vec![]);
        self.emit(Op::POP, vec![]);
        if table {
            self.emit(Op::SWAP, vec![]);
        }
        let finally_ok = self.fresh_label("try_finally_ok");
        self.jump(Op::JUMP1, &finally_ok);
        self.catch_target_here(&[begin]);
        self.push_caught_and_close();
        if table {
            self.emit_during_put(|ctx| {
                ctx.emit(Op::OVER, vec![Operand::Imm(3)]);
            });
        } else {
            let not_error = self.jump_unless_error();
            self.push_lit("-during");
            self.emit(Op::OVER, vec![Operand::Imm(3)]);
            self.emit(Op::LIST, vec![Operand::Imm(2)]);
            self.emit(Op::LIST_CONCAT, vec![]);
            self.place_label(&not_error);
        }
        self.emit(Op::REVERSE, vec![Operand::Imm(4)]);
        self.emit(Op::POP, vec![]);
        self.emit(Op::POP, vec![]);
        if table {
            self.place_label(&finally_ok);
        } else {
            let raise = self.fresh_label("try_raise");
            self.jump(Op::JUMP1, &raise);
            self.place_label(&finally_ok);
            self.emit(Op::REVERSE, vec![Operand::Imm(2)]);
            self.place_label(&raise);
        }
        self.emit(Op::RETURN_STK, vec![]);
    }
}
