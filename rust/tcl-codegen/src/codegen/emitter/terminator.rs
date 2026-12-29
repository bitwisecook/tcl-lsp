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

//! CFG terminator emission.
//!
//! Extends [`CodegenCtx`] with methods for emitting the bytecode for
//! each [`Terminator`] variant (goto / branch / return).

#![allow(
    clippy::similar_names,
    clippy::match_same_arms,
    clippy::cast_possible_truncation,
    clippy::doc_markdown
)]

use tcl_binding::command_binding::cfg::{Function as CfgFunction, Terminator};
use tcl_expr::ast::ExprNode;

use super::super::cmd_subst::is_pure_cmd_subst_with_config;
use super::super::{CodegenCtx, Op, Operand};
use super::ordering::fold_const_branch;

impl CodegenCtx<'_> {
    /// Emit the bytecode for a CFG terminator.
    ///
    /// `next_block` is the block name that will be emitted immediately
    /// after this block (for fallthrough elision), or `None` if this is
    /// the last block in layout order.
    pub fn emit_term(&mut self, cfg: &CfgFunction, term: &Terminator, next_block: Option<&str>) {
        // Carry the terminator's source span (jump condition / return
        // value) onto the instructions it lowers to, when one exists.
        let is_command = matches!(term, Terminator::Return { .. });
        if is_command {
            self.set_command_source_span(term.span());
        } else {
            self.set_control_source_span(term.span());
        }
        match term {
            Terminator::Goto { target, .. } => {
                let target = cfg.block_name(*target);
                if Some(target) != next_block {
                    self.emit_comment(
                        Op::JUMP4,
                        vec![Operand::Label(target.to_owned())],
                        &format!("-> {target}"),
                    );
                }
            }
            Terminator::Branch {
                condition,
                true_target,
                false_target,
                span,
                ..
            } => {
                let true_target = cfg.block_name(*true_target);
                let false_target = cfg.block_name(*false_target);
                let begin = self.instructions.len();
                self.emit_branch(condition, true_target, false_target, next_block);
                if let Some(owner) = span.and_then(|span| cfg.condition_owners.get(&span)) {
                    self.name_condition_command(begin, owner.command);
                }
            }
            Terminator::Return {
                value,
                expr,
                braced,
                ..
            } => {
                self.emit_return(value.as_deref(), expr.as_ref(), *braced);
            }
            Terminator::Complete { .. } => {
                unreachable!("analysis completion summary cannot be emitted as bytecode");
            }
        }
    }

    /// Name the command whose condition the instructions from `begin`
    /// evaluate in their `errorInfo`, as C logs the `if`, `while` or `for`
    /// an error evaluating its test leaves; an instruction of a command
    /// substitution in the test keeps naming its own command.
    fn name_condition_command(&mut self, begin: usize, owner: tcl_lexer::Span) {
        // A non-UTF-8 command has no text view to stamp; it names none.
        let Ok(text) = self
            .error_info_source_text(owner)
            .try_text()
            .map(str::to_owned)
        else {
            return;
        };
        let line = self.source_line(owner);
        // Evaluated directly, the command is invoked, and logs its own level
        // after a substitution in its test logs the command inside; it
        // evaluates the test as it runs, with no fold to fail.
        let direct = self.evaluates_directly(owner);
        let enclosing = if direct {
            vec![(text.clone(), line)]
        } else {
            Vec::new()
        };
        for instruction in self.instructions.iter_mut().skip(begin) {
            if direct {
                instruction.error_origin = tcl_bytecode::ErrorOrigin::Execution;
            }
            if instruction.error_info_command.is_none() && instruction.source_cmd_text.is_empty() {
                instruction.error_info_command = Some(tcl_bytecode::ErrorInfoCommand {
                    text: text.clone(),
                    line,
                    nested: false,
                    enclosing: enclosing.clone(),
                    script: false,
                });
            }
        }
    }

    fn emit_branch(
        &mut self,
        cond: &ExprNode,
        true_target: &str,
        false_target: &str,
        next_block: Option<&str>,
    ) {
        // In proc bodies, the branch condition counts as a command
        // for startCommand numbering.
        if self.is_proc {
            self.cmd_index += 1;
        }
        match fold_const_branch(cond, self.numbers) {
            Some(true) => {
                if Some(true_target) != next_block {
                    self.emit_comment(
                        Op::JUMP4,
                        vec![Operand::Label(true_target.to_owned())],
                        &format!("-> {true_target}"),
                    );
                }
            }
            Some(false) => {
                if Some(false_target) != next_block {
                    self.emit_comment(
                        Op::JUMP4,
                        vec![Operand::Label(false_target.to_owned())],
                        &format!("-> {false_target}"),
                    );
                }
            }
            None => {
                let numeric = self.emit_expr(cond);
                if !numeric && cond.needs_numeric_result_conversion() {
                    use tcl_registry::native_expression_program::ScalarResultConversion;
                    // The conversion is the compiling release's, independent
                    // of any command binding the condition reached.
                    let conversion = self
                        .invocation_dialect
                        .or_else(|| self.native_hook_dialect())
                        .and_then(|dialect| {
                            (dialect.family() == Some(tcl_dialect::model::Family::Tcl))
                                .then_some(dialect.tcl_version)
                                .flatten()
                        })
                        .map(ScalarResultConversion::for_c_version);
                    match conversion {
                        Some(ScalarResultConversion::TryNumeric) => {
                            self.emit(Op::TRY_CVT_TO_NUMERIC, vec![]);
                        }
                        Some(ScalarResultConversion::NoOp) => {
                            self.emit(Op::NOP, vec![]);
                        }
                        None => self.refuse_native_dependency(),
                    }
                }
                if Some(false_target) == next_block {
                    self.emit_comment(
                        Op::JUMP_TRUE4,
                        vec![Operand::Label(true_target.to_owned())],
                        &format!("-> {true_target}"),
                    );
                } else if Some(true_target) == next_block {
                    self.emit_comment(
                        Op::JUMP_FALSE4,
                        vec![Operand::Label(false_target.to_owned())],
                        &format!("-> {false_target}"),
                    );
                } else {
                    self.emit_comment(
                        Op::JUMP_FALSE4,
                        vec![Operand::Label(false_target.to_owned())],
                        &format!("!-> {false_target}"),
                    );
                    self.emit_comment(
                        Op::JUMP4,
                        vec![Operand::Label(true_target.to_owned())],
                        &format!("-> {true_target}"),
                    );
                }
            }
        }
    }

    fn emit_return(&mut self, value: Option<&str>, expr: Option<&ExprNode>, braced: bool) {
        // An expression that does not parse compiles as the command it is
        // (see `emit_proc_return`).
        if let Some(e) = expr.filter(|expr| !matches!(expr, ExprNode::Raw { .. })) {
            // Proc with `return [expr {...}]` lowered to an expression
            self.emit_return_expr(e, value, None);
        } else if braced {
            // See `emit_proc_return`: a braced value is literal text.
            self.push_lit_verbatim(value.unwrap_or(""));
        } else {
            let val = value.unwrap_or("");
            self.emit_value(val, true);
        }
        if self.is_proc {
            self.emit(Op::DONE, vec![]);
        } else {
            // Top-level `RETURN_IMM` pops [result, options]; push the empty
            // options dict so the pair is the top of stack even when a prior
            // statement (e.g. `if` with no `else`) left a value behind.
            //
            // A plain `return` outside a proc is `(code 0, level 1)` — C's
            // default `-level` (`TclMergeReturnOptions`), carried on the operands
            // by `CompileReturnInternal`. `(0, 0)` is `TclProcessReturn` at level
            // 0 with code OK, which falls through to the next instruction instead
            // of ending the script.
            self.push_lit("");
            self.emit(Op::RETURN_IMM, vec![Operand::Imm(0), Operand::Imm(1)]);
        }
    }

    /// Emit `return [expr {…}]` lowered to its expression. An error the
    /// expression raises names the `expr` command inside the brackets, as C
    /// logs the innermost command whose range covers the failing pc.
    fn emit_return_expr(
        &mut self,
        expr: &ExprNode,
        value: Option<&str>,
        value_word: Option<&tcl_source::words::WordExpr>,
    ) {
        let start = self.instructions.len();
        let tokens = self.nested_command_tokens(value_word);
        self.with_invocation_tokens(tokens.as_ref(), |ctx| {
            if !ctx.emit_retained_native_expression() {
                ctx.emit_expr_substitution(expr, value.unwrap_or_default());
            }
        });
        let config = self.lexer_config();
        if let Some(spelling) = value.filter(|v| is_pure_cmd_subst_with_config(v, config)) {
            self.stamp_substitution_error_info(start, spelling, tokens.as_ref());
        }
    }

    /// The first `if` join block laid out after `block_idx`. Blocks are emitted
    /// in layout order, so the join found for one arm answers for every later
    /// arm before it, and a long `elseif` chain is walked once.
    fn following_if_join<'b>(
        &mut self,
        block_order: &'b [String],
        block_idx: usize,
    ) -> Option<&'b str> {
        let join = self
            .following_if_join
            .filter(|&(from, join)| from <= block_idx && block_idx < join)
            .map(|(_, join)| join)
            .or_else(|| {
                (block_idx + 1..block_order.len())
                    .find(|&index| block_order[index].starts_with("if_end_"))
            })
            .unwrap_or(block_order.len());
        self.following_if_join = Some((block_idx, join));
        block_order.get(join).map(String::as_str)
    }

    /// Emit a proc-body `return` with `startCommand` wrapping and
    /// dead-code jumps.
    ///
    /// tclsh wraps each compiled command in a proc body with
    /// `startCommand`. When this `return` is inside a then-branch or
    /// switch arm, tclsh also emits a dead-code `jump` past the else
    /// path after the `done`.
    pub fn emit_proc_return(
        &mut self,
        term: &Terminator,
        bname: &str,
        next_block: Option<&str>,
        block_order: &[String],
        block_idx: usize,
        cfg: &CfgFunction,
    ) {
        let Terminator::Return {
            value,
            value_word,
            expr,
            braced,
            ..
        } = term
        else {
            unreachable!("emit_proc_return called with non-Return terminator");
        };
        // Stamp the return's source span onto its instructions.
        self.set_command_source_span(term.span());
        let val = value.as_deref().unwrap_or("");
        // The *whole* value must be one balanced `[…]`: the inline emitter
        // strips the outer brackets and word-splits what is left, so a value
        // that merely begins and ends with a bracket (`[llength $a]:[join $a ,]`
        // — a three-part concatenation) would be mangled into a single bogus
        // command. `is_pure_cmd_subst` matches the bracket, not the ends.
        //
        // A *braced* value is neither: `return {[id 9]}` returns the six
        // characters `[id 9]` and runs nothing. `value` is the word with its
        // braces already stripped, so without `braced` it is indistinguishable
        // from `return [id 9]` — which is exactly how tclvm came to call `id`
        // where tclsh 8.4.20 through 9.1b0 all return the literal (#2228).
        //
        // An expression that does not parse is not lowered: the `expr` inside
        // the brackets compiles as any other command would, raising its syntax
        // error when it runs, as C's `syntax` instruction does.
        let expr = expr
            .as_ref()
            .filter(|expr| !matches!(expr, ExprNode::Raw { .. }));
        let is_cmd_subst =
            !*braced && expr.is_none() && is_pure_cmd_subst_with_config(val, self.lexer_config());
        let is_final = next_block.is_none();

        // startCommand count: 2 when return wraps [expr {...}]
        let count = if is_cmd_subst { 2 } else { 1 };

        // Find join block for dead-code jump after done.
        let mut join_block: Option<String> = None;
        if !is_final && bname.starts_with("if_then_") {
            join_block = self
                .following_if_join(block_order, block_idx)
                .map(str::to_owned);
        } else if !is_final
            && (bname.starts_with("switch_arm_body_") || bname.starts_with("switch_default_"))
        {
            if self.proc_exit_label.is_none() {
                self.proc_exit_label = Some(self.fresh_label("proc_exit"));
            }
            join_block.clone_from(&self.proc_exit_label);
        }

        // Only emit startCommand for non-first commands in the proc body.
        let end_label = if self.cmd_index > 0 {
            let l = self.fresh_label("ret_end");
            self.emit_comment(
                Op::START_CMD,
                vec![Operand::Label(l.clone()), Operand::Imm(count)],
                "",
            );
            Some(l)
        } else {
            None
        };
        self.cmd_index += 1;

        if let Some(e) = expr {
            self.emit_return_expr(e, value.as_deref(), value_word.as_ref());
        } else if self.is_proc && is_cmd_subst {
            // In a proc body, a return value of [cmd ...] inlines.
            let tokens = self.nested_command_tokens(value_word.as_ref());
            self.emit_inline_cmd_subst_with_tokens(val, tokens.as_ref());
        } else if *braced {
            // Literal text, pushed verbatim so the VM's runtime word
            // substitution leaves it alone; `emit_value` would interpolate
            // `a [id 9] b` into `a RAN b`.
            self.push_lit_verbatim(val);
        } else if let Some(tcl_source::words::WordExpr::Variable { spelling, .. }) = value_word
            && value_word
                .as_ref()
                .is_some_and(|word| val == word.legacy_text())
            && self.emit_variable_reference(spelling)
        {
            // The written reference: `$arr(key)` is an element load, where
            // the value's `${arr(key)}` spelling names a whole variable.
        } else {
            self.emit_value(val, true);
        }
        self.emit(Op::DONE, vec![]);

        if let Some(ref l) = end_label {
            self.place_label(l);
        }

        // tclsh 9.0 appends an unreachable `done` as the function exit
        // point when the tail return has a startCommand wrapper.
        if is_final
            && end_label.is_some()
            && !cfg
                .blocks
                .values()
                .any(|b| matches!(b.terminator, Some(Terminator::Branch { .. })))
        {
            self.emit(Op::DONE, vec![]);
        }

        if let Some(jb) = join_block {
            self.emit_comment(Op::JUMP4, vec![Operand::Label(jb)], "dead-skip-else");
        }
    }

    /// Detect a switch dispatch chain and emit a `jumpTable` opcode.
    ///
    /// Returns `true` if a jump table was emitted (caller should skip
    /// normal terminator emission and mark the intermediate dispatch
    /// blocks in `skip_blocks`).
    ///
    /// A switch dispatch chain is a sequence of `Branch` blocks with
    /// condition `STR_EQ(subject, literal)` where `subject` is the
    /// same expression across all blocks. The chain ends with a
    /// `Goto` to the default target.
    pub fn try_emit_jump_table(
        &mut self,
        cfg: &CfgFunction,
        blk: &tcl_binding::command_binding::cfg::Block,
        next_block: Option<&str>,
        skip_blocks: &mut std::collections::HashSet<String>,
    ) -> bool {
        use tcl_expr::ast::{BinOp, ExprNode, render_expr};

        let Some(Terminator::Branch { .. }) = &blk.terminator else {
            return false;
        };

        // Walk the chain of STR_EQ branches sharing the same subject.
        let mut cases: Vec<(String, String)> = Vec::new();
        let mut subject: Option<String> = None;
        let mut subject_expr: Option<ExprNode> = None;
        let mut dispatch_blocks: Vec<String> = Vec::new();
        let mut current_term = blk.terminator.clone();

        while let Some(Terminator::Branch {
            condition,
            true_target,
            false_target,
            ..
        }) = &current_term
        {
            let ExprNode::Binary { op, left, right } = condition else {
                break;
            };
            if *op != BinOp::StrEq {
                break;
            }
            // A jump table keys on *literal* strings, so only a pattern that
            // is one qualifies: a braced arm list's decoded element, or the
            // `Literal` shape. A substituting pattern
            // (the multi-word `switch $s $pat …` form) has no key until run
            // time and keeps the branch chain.
            let (ExprNode::Literal { text: pattern, .. }
            | ExprNode::CompiledWord {
                text: pattern,
                braced: true,
            }) = right.as_ref()
            else {
                break;
            };

            let this_subject = render_expr(left);
            match &subject {
                None => {
                    subject = Some(this_subject.clone());
                    subject_expr = Some((**left).clone());
                }
                Some(s) if *s != this_subject => break,
                _ => {}
            }

            cases.push((pattern.clone(), cfg.block_name(*true_target).to_owned()));

            // Follow false_target to next dispatch block.
            let Some(next_blk) = cfg.blocks.get(false_target) else {
                break;
            };
            dispatch_blocks.push(cfg.block_name(*false_target).to_owned());
            // Dispatch blocks should have no statements.
            if !next_blk.statements.is_empty() {
                break;
            }
            current_term = next_blk.terminator.clone();
        }

        if cases.len() < 2 {
            return false;
        }
        let Some(subject_expr) = subject_expr else {
            return false;
        };

        // The final dispatch block should have a Goto to the default.
        let default_target = match &current_term {
            Some(Terminator::Goto { target, .. }) => cfg.block_name(*target).to_owned(),
            _ => return false,
        };

        // Emit: push subject, jumpTable, jump default.
        self.emit_expr(&subject_expr);

        // Tcl 9.0's jumpTable entries appear in hash-table iteration order.
        let ordered = tcl_native_plan::codegen_helpers::tcl_hash_table_order(&cases);
        let jt: std::collections::HashMap<String, String> = ordered.into_iter().collect();
        let idx = self.emit(Op::JUMP_TABLE, vec![Operand::Imm(0)]);
        self.mark_completion_option_scope(
            idx,
            tcl_runtime_api::completion_options::ControlOptionPolicy::FRESH_FORWARDED,
        );
        self.instructions[idx].jump_table = Some(jt);

        if Some(default_target.as_str()) != next_block {
            self.emit_comment(
                Op::JUMP4,
                vec![Operand::Label(default_target.clone())],
                &format!("-> {default_target}"),
            );
        }

        // Mark intermediate dispatch blocks to skip.
        for db in dispatch_blocks {
            skip_blocks.insert(db);
        }

        true
    }
}
