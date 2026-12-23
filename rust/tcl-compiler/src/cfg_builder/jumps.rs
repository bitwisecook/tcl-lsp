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

//! The loop jumps a statement may make besides a plain `break` or `continue`.
//!
//! A command that completes with `TCL_BREAK` or `TCL_CONTINUE` ends the pass
//! of the loop around it wherever it runs: in a substitution (`set r
//! [break]`), in a condition, in a script a substitution runs (`[if $c
//! {break}]`), under another name, or in a procedure that does `return -code
//! break`. An analysis build gives such a statement an edge to the loop's
//! target from the state before it and from the state after it.

use std::collections::BTreeSet;

use tcl_registry::completion::CompletionCode;
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::value_transfer::completion::ReturnDecoding;
use tcl_registry::{InvocationArguments, Traits};

use super::global_write_info::BodySubstitutions;
use super::{CfgBuilder, CfgCommandClasses, ModuleCommandBindings, Script, Span, Statement};
use crate::ir_helpers::CommandWord;

/// Which jumps of the loop around it a command may make.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct LoopJumps {
    /// It may complete with `TCL_BREAK`.
    pub breaks: bool,
    /// It may complete with `TCL_CONTINUE`.
    pub continues: bool,
}

impl LoopJumps {
    /// Both jumps.
    pub const EITHER: Self = Self {
        breaks: true,
        continues: true,
    };

    /// Whether the command may jump at all.
    #[must_use]
    pub const fn any(self) -> bool {
        self.breaks || self.continues
    }

    /// Add the jumps of `other`.
    pub fn add(&mut self, other: Self) {
        self.breaks |= other.breaks;
        self.continues |= other.continues;
    }

    fn of_code(code: CompletionCode) -> Self {
        Self {
            breaks: code == CompletionCode::Break,
            continues: code == CompletionCode::Continue,
        }
    }
}

/// What a procedure's own body says of the jumps a call to it may make.
#[derive(Debug, Clone, Default)]
pub(super) struct ProcedureJumps {
    pub(super) own: LoopJumps,
    /// The procedures it leaves for by `tailcall`, whose completion is its own.
    pub(super) tail_calls: BTreeSet<String>,
}

impl CfgCommandClasses {
    /// The jumps the registry command `command` makes when it completes, from
    /// a `return` counting `level` frames out: 0 where it stands, 1 for the
    /// call of the procedure that runs it.
    fn completion_jumps(
        &self,
        command: &str,
        args: InvocationArguments<'_>,
        level: u32,
    ) -> LoopJumps {
        let Some(facts) = self.semantics.command(command.trim_start_matches(':')) else {
            return LoopJumps::default();
        };
        if facts.lowering_hook() == Some(LoweringHookId::Return) {
            return match self.decode_return(args) {
                ReturnDecoding::Completes(completion) if level == completion.level => {
                    LoopJumps::of_code(completion.code)
                }
                ReturnDecoding::Completes(_) | ReturnDecoding::Rejects => LoopJumps::default(),
                ReturnDecoding::Unknown(_) => LoopJumps::EITHER,
            };
        }
        // `break` in a procedure's own body, outside a loop, is an error.
        LoopJumps {
            breaks: level == 0 && facts.has_traits(Traits::BREAKS_LOOP),
            continues: level == 0 && facts.has_traits(Traits::CONTINUES_LOOP),
        }
    }
}

/// The jumps a call to `procedure` may make.
pub(super) fn procedure_jumps(
    procedure: &crate::ir::Procedure,
    classes: &CfgCommandClasses,
    bindings: &ModuleCommandBindings,
    substitutions: &mut BodySubstitutions<'_>,
) -> ProcedureJumps {
    let namespace = procedure.execution_namespace.as_str();
    let mut jumps = ProcedureJumps::default();
    crate::ir::for_each_statement(&procedure.body, &mut |stmt| {
        let mut run = |target: &crate::command_binding::ResolvedCommandTarget,
                       args: InvocationArguments<'_>| {
            if !target.registry_backed {
                return;
            }
            jumps
                .own
                .add(classes.completion_jumps(&target.command, args, 1));
            if classes.is_tailcall_command(&target.command)
                && let Some(tcl_registry::InvocationWord::Literal(callee)) = args.get(0)
            {
                for callee in bindings.targets(callee, namespace) {
                    if callee.registry_backed {
                        let none = InvocationArguments::structured(&[]);
                        jumps
                            .own
                            .add(classes.completion_jumps(&callee.command, none, 0));
                    } else {
                        jumps.tail_calls.insert(callee.command);
                    }
                }
            }
        };
        bindings.for_each_resolved_invocation(stmt, namespace, |target, words| {
            run(target, words.arguments());
        });
        for words in substitutions.get(stmt).all_commands() {
            bindings.for_each_resolved_command_words(words, namespace, |target, words| {
                run(target, words.arguments());
            });
        }
    });
    jumps
}

impl CfgBuilder<'_> {
    /// The jumps of the command `target` run with `args` in this frame.
    fn target_jumps(
        &self,
        target: &crate::command_binding::ResolvedCommandTarget,
        args: InvocationArguments<'_>,
    ) -> LoopJumps {
        if target.registry_backed {
            if self.runs_computed_script(&target.command, args) {
                return LoopJumps::EITHER;
            }
            self.command_classes
                .completion_jumps(&target.command, args, 0)
        } else {
            self.upvar_procs
                .get(&target.command)
                .map_or_default(|info| info.loop_jumps)
        }
    }

    /// Whether `command` runs, as part of this call, a script that is not
    /// known text and whose jumps leave it: `eval $script`, but no loop body,
    /// and not the script of a `catch`.
    fn runs_computed_script(&self, command: &str, args: InvocationArguments<'_>) -> bool {
        let takes_jumps = self
            .command_classes
            .semantics
            .command(command.trim_start_matches(':'))
            .is_none_or(|facts| {
                facts.has_traits(Traits::HAS_LOOP_BODY)
                    || facts.lowering_hook() == Some(LoweringHookId::Catch)
            });
        if takes_jumps || args.are_all_literals() {
            return false;
        }
        let texts: Vec<&str> = (0..args.len())
            .map(|index| args.literal_at(index).unwrap_or_default())
            .collect();
        let surface = self.registry.own_surface_query();
        self.registry
            .plain_body_arg_indices(command, &texts)
            .into_iter()
            .any(|index| {
                args.literal_at(index).is_none()
                    && self
                        .registry
                        .script_timing(command, &texts, index, surface)
                        .is_none_or(|timing| timing == tcl_registry::ScriptTiming::SameInvocation)
            })
    }

    /// Whether `words` runs code the module cannot see, which is taken to
    /// leave a loop only where nothing else in the loop does.
    fn may_end_an_endless_loop(&self, words: &[CommandWord]) -> bool {
        self.loop_stack
            .last()
            .is_some_and(|(end, _)| self.endless_loops.contains(end))
            && self.command_bindings.holds_a_command_table()
            && self.command_reaches_unseen(&self.command_bindings, words, 0)
    }

    /// Note that the loop left at `end` shows no way out: its condition always
    /// holds and nothing in its body breaks. A command in it that the module
    /// cannot see may still do so.
    pub(super) fn record_endless_loop(
        &mut self,
        condition: &crate::expr_ast::ExprNode,
        body: &Script,
        end: &str,
    ) {
        if self.faithful_exceptions
            && super::holds(condition, &crate::tcl_expr_eval::Env::default())
            && !self.script_jumps(body, 0).breaks
        {
            self.endless_loops.insert(end.to_owned());
        }
    }

    /// The jumps the commands a substitution runs may make.
    pub(super) fn command_jumps<'w>(
        &self,
        commands: impl IntoIterator<Item = &'w Vec<CommandWord>>,
    ) -> LoopJumps {
        let mut jumps = LoopJumps::default();
        for words in commands {
            jumps.breaks |= self.may_end_an_endless_loop(words);
            let Some(head) = words.first().and_then(CommandWord::literal) else {
                continue;
            };
            let Some(namespace) = self.invocation_namespace.for_head(head) else {
                continue;
            };
            self.command_bindings.for_each_resolved_command_words(
                words,
                namespace,
                |target, words| jumps.add(self.target_jumps(target, words.arguments())),
            );
        }
        jumps
    }

    /// The jumps the command `stmt` calls, and those its words run, may make.
    fn statement_jumps(&self, stmt: &Statement) -> LoopJumps {
        let mut jumps = self.command_jumps(self.substitutions_of(stmt).all_commands());
        if let Statement::Call { command, .. } | Statement::Barrier { command, .. } = stmt
            && !stmt.is_return_barrier()
            && let Some(namespace) = self.invocation_namespace.for_head(command)
        {
            jumps.breaks |= crate::ir_helpers::statement_command_words(stmt)
                .is_some_and(|words| self.may_end_an_endless_loop(&words));
            self.command_bindings
                .for_each_resolved_invocation(stmt, namespace, |target, words| {
                    jumps.add(self.target_jumps(target, words.arguments()));
                });
        }
        jumps
    }

    /// The jumps out of `script`, which the graph keeps inside one statement.
    /// A loop takes those of its own body, and a `catch` every one.
    pub(super) fn script_jumps(&self, script: &Script, depth: u32) -> LoopJumps {
        if super::MAX_LOWER_DEPTH.exceeded(depth) {
            return LoopJumps::EITHER;
        }
        let mut jumps = LoopJumps::default();
        for stmt in &script.statements {
            jumps.add(self.statement_jumps(stmt));
            jumps.add(self.nested_script_jumps(stmt, depth));
        }
        jumps
    }

    /// [`Self::script_jumps`] of the scripts `stmt` holds, with those of the
    /// conditions it evaluates.
    pub(super) fn nested_script_jumps(&self, stmt: &Statement, depth: u32) -> LoopJumps {
        let mut jumps = LoopJumps::default();
        match stmt {
            Statement::For { condition, .. } | Statement::While { condition, .. } => {
                jumps.add(self.condition_jumps(condition));
            }
            Statement::If { clauses, .. } => {
                for clause in clauses {
                    jumps.add(self.condition_jumps(&clause.condition));
                }
            }
            _ => {}
        }
        if let Statement::For { init, .. } = stmt {
            jumps.add(self.script_jumps(init, depth + 1));
        } else if !matches!(
            stmt,
            Statement::While { .. } | Statement::Foreach { .. } | Statement::Catch { .. }
        ) {
            for body in crate::ir_helpers::nested_bodies(stmt) {
                jumps.add(self.script_jumps(body, depth + 1));
            }
        }
        jumps
    }

    /// The jumps the substitutions of `condition` may make.
    pub(super) fn condition_jumps(&self, condition: &crate::expr_ast::ExprNode) -> LoopJumps {
        if !crate::ir_helpers::expr_has_command(condition) {
            return LoopJumps::default();
        }
        self.command_jumps(self.condition_commands(condition).all_commands())
    }

    /// The commands the substitutions of `condition` run.
    pub(super) fn condition_commands(
        &self,
        condition: &crate::expr_ast::ExprNode,
    ) -> crate::ir_helpers::EvaluatedCommandSubstitutions {
        let resolve = self.embedded_head_resolver();
        crate::ir_helpers::expression_command_substitutions(
            condition,
            self.registry,
            Some(&resolve),
        )
    }

    /// Whether `command` is only ever the builtin the registry has under that
    /// name here, or is no name the module binds.
    pub(super) fn is_its_builtin(&self, command: &str) -> bool {
        let Some(namespace) = self.invocation_namespace.for_head(command) else {
            return true;
        };
        let own = tcl_syntax::naming::normalise_qualified_name(command);
        self.command_bindings
            .targets(command, namespace)
            .iter()
            .all(|target| {
                target.registry_backed
                    && target.prepended.is_empty()
                    && tcl_syntax::naming::normalise_qualified_name(&target.command) == own
            })
    }

    /// Whether a jump the statements of this build make besides a plain one
    /// has a loop to leave.
    pub(super) fn tracks_jumps(&self) -> bool {
        self.faithful_exceptions && !self.plain_command_dispatch && !self.loop_stack.is_empty()
    }

    /// Let control leave `block` for the targets of the loop around it that
    /// `jumps` names, and return the block it goes on in.
    pub(super) fn fork_jumps(&mut self, block: String, jumps: LoopJumps, span: Span) -> String {
        if !jumps.any() || !self.tracks_jumps() || self.block_mut(&block).terminator.is_some() {
            return block;
        }
        let Some((break_target, continue_target)) = self.loop_stack.last().cloned() else {
            return block;
        };
        let next = self.new_block("jump_next");
        self.copy_command_boundary(&block, &next);
        let mut targets = vec![next.clone()];
        targets.extend(jumps.breaks.then_some(break_target));
        targets.extend(jumps.continues.then_some(continue_target));
        self.branch_to_any(&block, &targets, Some(span));
        next
    }

    /// Lower a statement that is no control structure, with an edge for each
    /// jump it may make.
    pub(super) fn push_jumping_statement(&mut self, stmt: &Statement, current: &str) -> String {
        let jumps = if self.tracks_jumps() {
            self.statement_jumps(stmt)
        } else {
            LoopJumps::default()
        };
        let before = self.fork_jumps(current.to_owned(), jumps, stmt.span());
        self.push_plain_statement(&before, stmt);
        self.fork_jumps(before, jumps, stmt.span())
    }
}
