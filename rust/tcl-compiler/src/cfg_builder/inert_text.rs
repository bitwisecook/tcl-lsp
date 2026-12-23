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

//! Which variables of a function hold only text that an expression can
//! substitute without running anything.
//!
//! `expr $c` and `if $c {…}` substitute `c` and then evaluate its value as an
//! expression, so a `c` that holds `[incr n]` writes `n`, and one that holds
//! `$n` reads it. A name is *inert* where every value the function gives it is
//! a number, or text with no `$`, `[` or backslash; an expression made of inert
//! names alone runs only what the source spells.

use std::collections::{HashMap, HashSet};

use tcl_registry::ArgRole;
use tcl_registry::side_effects::SideEffectTarget;
use tcl_registry::types::TclType;
use tcl_syntax::expr::ast::ExprNode;

use super::CfgBuilder;
use crate::ir::{Script, Statement};
use crate::ir_helpers::CommandWord;
use crate::naming::normalise_var_name;

/// How deep a value's nested commands and operands are read.
const MAX_DEPTH: u32 = 32;

/// A value a statement gives a name.
enum Value {
    /// A number, whatever it is computed from.
    Number,
    /// A word Tcl substitutes.
    Word(String),
    /// An expression's result.
    Expr(ExprNode),
}

/// The values a function's statements give its names.
#[derive(Default)]
struct Values {
    given: HashMap<String, Vec<Value>>,
    /// Names something gives a value that is not read here.
    unknown: HashSet<String>,
}

impl Values {
    fn give(&mut self, name: &str, value: Value) {
        self.given
            .entry(normalise_var_name(name).to_owned())
            .or_default()
            .push(value);
    }

    fn lose<'a>(&mut self, names: impl IntoIterator<Item = &'a String>) {
        self.unknown.extend(
            names
                .into_iter()
                .map(|name| normalise_var_name(name).to_owned()),
        );
    }
}

/// Whether `text` is its own value and holds nothing an expression runs.
fn is_plain(text: &str) -> bool {
    !text.contains(['$', '[', '\\'])
}

impl CfgBuilder<'_> {
    /// The names of the function `qname` that hold only inert text, or none
    /// where a command of `script` may write a name this cannot tell.
    pub(super) fn inert_names_of(&self, qname: &str, script: &Script) -> HashSet<String> {
        if !self.computes_an_expression(script) {
            return HashSet::new();
        }
        let mut values = Values::default();
        for key in super::qualified_lookup_keys(qname) {
            values.lose(self.proc_params.get(&key).into_iter().flatten());
        }
        let mut readable = !self.is_proc_body || self.proc_params.contains_key(qname);
        crate::ir::for_each_statement(script, &mut |stmt| {
            readable = readable && self.read_values(stmt, &mut values);
        });
        if !readable {
            return HashSet::new();
        }
        let Values { given, unknown } = values;
        let mut inert: HashSet<String> = given
            .keys()
            // Any procedure can write a qualified name.
            .filter(|name| !unknown.contains(*name) && !name.contains("::"))
            .cloned()
            .collect();
        loop {
            let lost: Vec<String> = inert
                .iter()
                .filter(|name| {
                    !given[*name].iter().all(|value| match value {
                        Value::Number => true,
                        Value::Word(text) => self.word_is_inert(text, &inert, 0),
                        Value::Expr(expr) => self.result_is_inert(expr, &inert, 0),
                    })
                })
                .cloned()
                .collect();
            if lost.is_empty() {
                return inert;
            }
            for name in &lost {
                inert.remove(name);
            }
        }
    }

    /// Whether `script` holds an expression word Tcl substitutes first.
    fn computes_an_expression(&self, script: &Script) -> bool {
        let mut computes = false;
        crate::ir::for_each_statement(script, &mut |stmt| {
            computes = computes
                || conditions_of(stmt)
                    .any(|condition| condition.substituted_word_source().is_some())
                || self
                    .statement_words(stmt)
                    .is_some_and(|words| self.command_computes_an_expression(&words))
                || self
                    .commands_of(stmt)
                    .iter()
                    .any(|words| self.command_computes_an_expression(words));
        });
        computes
    }

    fn command_computes_an_expression(&self, words: &[CommandWord]) -> bool {
        self.expression_words(words).any(|word| word.substituted)
    }

    /// The words of the command `words` it evaluates as an expression.
    pub(super) fn expression_words<'w>(
        &self,
        words: &'w [CommandWord],
    ) -> impl Iterator<Item = &'w CommandWord> + use<'w> {
        let indices = words
            .split_first()
            .and_then(|(head, args)| Some((head.literal()?, args)))
            .map_or_default(|(head, args)| {
                let args: Vec<&str> = args
                    .iter()
                    .map(|word| word.literal().unwrap_or_default())
                    .collect();
                if self.registry.get(head).is_some_and(|spec| {
                    spec.traits
                        .contains(tcl_registry::Traits::EXPR_CONCATENATES_ARGS)
                }) {
                    (0..args.len()).collect()
                } else {
                    self.registry
                        .arg_indices_for_role(head, &args, ArgRole::Expr)
                }
            });
        indices
            .into_iter()
            .filter_map(move |index| words.get(index + 1))
    }

    /// The words of a call statement, its head first.
    pub(super) fn statement_words(&self, stmt: &Statement) -> Option<Vec<CommandWord>> {
        let (Statement::Call {
            tokens: Some(tokens),
            ..
        }
        | Statement::Barrier {
            tokens: Some(tokens),
            ..
        }) = stmt
        else {
            return None;
        };
        tokens
            .synthetic
            .is_none()
            .then(|| crate::ir_helpers::command_words_of_tokens(tokens))
    }

    /// The commands the words and conditions of `stmt` substitute.
    fn commands_of(&self, stmt: &Statement) -> Vec<Vec<CommandWord>> {
        let resolve = self.embedded_head_resolver();
        let mut commands: Vec<Vec<CommandWord>> = self
            .substitutions_of(stmt)
            .all_commands()
            .cloned()
            .collect();
        for condition in conditions_of(stmt) {
            commands.extend(
                crate::ir_helpers::expression_command_substitutions(
                    condition,
                    self.registry,
                    Some(&resolve),
                )
                .all_commands()
                .cloned(),
            );
        }
        commands
    }

    /// Record what `stmt` gives its names; `false` where it may write a name
    /// this cannot tell.
    fn read_values(&self, stmt: &Statement, values: &mut Values) -> bool {
        match stmt {
            Statement::AssignConst { name, value, .. } if is_plain(value) => {
                values.give(name, Value::Number);
            }
            Statement::AssignConst { name, .. } => values.lose([name]),
            Statement::AssignExpr { name, expr, .. } => {
                values.give(name, Value::Expr(expr.clone()));
            }
            Statement::AssignValue { name, value, .. } => {
                values.give(name, Value::Word(value.clone()));
            }
            Statement::Incr { name, .. } => values.give(name, Value::Number),
            Statement::Foreach {
                iterators,
                is_dict_iteration,
                is_array_iteration,
                ..
            } => {
                for group in iterators {
                    if *is_dict_iteration
                        || *is_array_iteration
                        || (group.list_braced && !is_plain(&group.list_arg))
                    {
                        values.lose(&group.vars);
                        continue;
                    }
                    for var in &group.vars {
                        values.give(var, Value::Word(group.list_arg.clone()));
                    }
                }
            }
            Statement::Catch {
                result_var,
                options_var,
                ..
            } => values.lose(result_var.iter().chain(options_var)),
            Statement::Try { handlers, .. } => {
                for handler in handlers {
                    values.lose(handler.var_name.iter().chain(&handler.options_var));
                }
            }
            Statement::Call { .. } => {
                let Some(written) = self.init_written_names(stmt) else {
                    return false;
                };
                values.lose(&written);
                if self.call_is_unseen(stmt)
                    || self
                        .statement_words(stmt)
                        .is_some_and(|words| self.may_run_events(&words))
                {
                    return false;
                }
            }
            Statement::Barrier { .. } | Statement::UpFrame { .. } => return false,
            _ => {}
        }
        let commands = self.commands_of(stmt);
        let writes =
            crate::ir_helpers::variable_write_effects_from_commands(commands.iter(), self.registry);
        values.lose(&writes.names);
        let called = self.upvar_effects_from_commands(commands.iter());
        values.lose(&called.defs);
        let global = self.global_effects_from_commands(&commands);
        values.lose(&global.names);
        !(writes.opaque
            || called.opaque_arguments
            || called.frame_barrier.writes
            || global.opaque_global_frame)
            && commands.iter().all(|words| {
                !self.may_run_events(words)
                    && words
                        .first()
                        .and_then(CommandWord::literal)
                        .is_some_and(|head| self.is_known_head(head))
            })
    }

    /// Whether the command `words` may run an event handler (`vwait`,
    /// `update`), which can write any name of the global level.
    fn may_run_events(&self, words: &[CommandWord]) -> bool {
        !self.is_proc_body
            && words
                .first()
                .and_then(CommandWord::literal)
                .and_then(|head| self.registry.get(head))
                .is_some_and(|spec| {
                    spec.side_effects.iter().any(|effect| {
                        effect.writes && effect.target == SideEffectTarget::InterpState
                    })
                })
    }

    /// Whether `head` is a command of the registry or a procedure of the
    /// module.
    fn is_known_head(&self, head: &str) -> bool {
        self.registry.get(head).is_some() || self.proc_params.contains_key(head)
    }

    /// Whether the word `text` substitutes only inert values.
    pub(super) fn word_is_inert(&self, text: &str, inert: &HashSet<String>, depth: u32) -> bool {
        if text.contains('\\') || depth > MAX_DEPTH {
            return false;
        }
        let commands = crate::var_refs::command_subst_texts_with_config(text, self.config);
        if text.contains('[') && commands.is_empty() {
            return false;
        }
        let mut outside = text.to_owned();
        for command in &commands {
            outside = outside.replacen(command.as_str(), "", 1);
        }
        crate::var_refs::scan_var_ref_forms_with_config(&outside, self.config)
            .iter()
            .all(|name| inert.contains(name))
            && commands
                .iter()
                .all(|command| self.command_result_is_inert(command, inert, depth + 1))
    }

    /// Whether the substituted script `text` returns a number.
    fn command_result_is_inert(&self, text: &str, inert: &HashSet<String>, depth: u32) -> bool {
        let commands = crate::ir_helpers::tokenise_command_words(text, self.config);
        let Some((head, args)) = commands.last().and_then(|words| words.split_first()) else {
            return false;
        };
        let Some(name) = head.literal().filter(|name| !self.is_redefined(name)) else {
            return false;
        };
        let Some(spec) = self.registry.get(name) else {
            return false;
        };
        let spellings: Vec<&str> = args
            .iter()
            .map(|word| word.literal().unwrap_or_default())
            .collect();
        if matches!(
            spec.return_type_for_call(&spellings),
            Some(TclType::Int | TclType::Double | TclType::Numeric | TclType::Boolean)
        ) {
            return true;
        }
        if !spec
            .traits
            .contains(tcl_registry::Traits::EXPR_CONCATENATES_ARGS)
        {
            return false;
        }
        let expression = args
            .iter()
            .map(|word| word.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        args.iter()
            .all(|word| !word.substituted || self.word_is_inert(&word.text, inert, depth + 1))
            && self.result_is_inert(
                &crate::parse_expr_for_profile(&expression, self.registry.profile()),
                inert,
                depth + 1,
            )
    }

    /// Whether `head` may run anything but the registry's command of that name.
    fn is_redefined(&self, head: &str) -> bool {
        let own = tcl_syntax::naming::normalise_qualified_name(head);
        self.proc_params.contains_key(head)
            || self
                .invocation_namespace
                .for_head(head)
                .is_none_or(|namespace| {
                    self.command_bindings
                        .targets(head, namespace)
                        .iter()
                        .any(|target| {
                            !target.registry_backed
                                || tcl_syntax::naming::normalise_qualified_name(&target.command)
                                    != own
                        })
                })
    }

    /// Whether the result of `expr` is a number or an inert operand.
    fn result_is_inert(&self, expr: &ExprNode, inert: &HashSet<String>, depth: u32) -> bool {
        if depth > MAX_DEPTH {
            return false;
        }
        match expr {
            ExprNode::Literal { text, .. } | ExprNode::String { text, .. } => is_plain(text),
            ExprNode::Var { text, .. } => self.word_is_inert(text, inert, depth + 1),
            ExprNode::Command { text, .. } => {
                expr.substituted_word_source().is_none()
                    && self.word_is_inert(text, inert, depth + 1)
            }
            // Every operator of Tcl's own answers a number.
            ExprNode::Binary { .. } | ExprNode::Unary { .. } => true,
            ExprNode::Ternary {
                true_branch,
                false_branch,
                ..
            } => {
                self.result_is_inert(true_branch, inert, depth + 1)
                    && self.result_is_inert(false_branch, inert, depth + 1)
            }
            ExprNode::Call { function, .. } => {
                !self.is_redefined(&format!("tcl::mathfunc::{function}"))
            }
            ExprNode::CompiledWord { .. } | ExprNode::Raw { .. } => false,
        }
    }
}

/// The conditions `stmt` tests.
fn conditions_of(stmt: &Statement) -> impl Iterator<Item = &ExprNode> {
    let (own, clauses) = match stmt {
        Statement::While { condition, .. } | Statement::For { condition, .. } => {
            (Some(condition), &[][..])
        }
        Statement::If { clauses, .. } => (None, clauses.as_slice()),
        _ => (None, &[][..]),
    };
    own.into_iter()
        .chain(clauses.iter().map(|clause| &clause.condition))
}
