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
//! names alone runs only what the source spells. Where the module defines a math
//! function, text with a parenthesis may call it, and is not inert either.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use tcl_registry::hooks::LoweringHookId;
use tcl_registry::side_effects::SideEffectTarget;
use tcl_registry::types::TclType;
use tcl_registry::{
    ArgRole, CommandRegistry, CommandSpec, ScriptTiming, Traits, VariableAliasTarget,
};
use tcl_syntax::expr::ast::ExprNode;

use super::called_bodies::ProcedureBody;
use super::global_write_info::{
    GlobalWriteInfo, TextEvaluator, settle_evaluated_text, template_running_commands,
};
use super::upvar_info::ComputedCommand;
use super::{CalledProcedures, CfgBuilder};
use crate::ir::{Script, Statement};
use crate::ir_helpers::{CommandWord, statement_command_words};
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
    /// The command an [`Statement::AssignExpr`] stands for may be another.
    expression_redefined: bool,
    /// The command an [`Statement::Incr`] stands for may be another.
    counting_redefined: bool,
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

/// What a procedure's parameters are taken to hold.
#[derive(Clone, Copy)]
pub(super) enum Parameters {
    /// Any text.
    Unknown,
    /// Inert text.
    Inert,
}

impl CfgBuilder<'_> {
    /// Whether the procedure `body` evaluates an expression whose text its own
    /// statements do not show to be inert, given what its `parameters` hold.
    fn evaluates_unread_text_in(
        &mut self,
        body: &ProcedureBody<'_>,
        parameters: Parameters,
    ) -> bool {
        // A script of another frame has other variables under the same names.
        let mut one_frame = matches!(body.body, std::borrow::Cow::Borrowed(_));
        crate::ir::for_each_statement(&body.body, &mut |stmt| {
            one_frame &= !matches!(stmt, Statement::UpFrame { .. });
        });
        self.invocation_namespace =
            crate::ir::ExecutionNamespace::exact(&body.procedure.execution_namespace);
        self.inert_names = if one_frame {
            self.inert_names_of(body.name, &body.procedure.body, parameters)
        } else {
            HashSet::new()
        };
        self.script_evaluates_unread_text(&body.body, 0)
    }

    /// The names of the function `qname` that hold only inert text, or none
    /// where a command of `script` may write a name this cannot tell.
    pub(super) fn inert_names_of(
        &self,
        qname: &str,
        script: &Script,
        parameters: Parameters,
    ) -> HashSet<String> {
        if !self.computes_an_expression(script) {
            return HashSet::new();
        }
        let mut values = Values {
            expression_redefined: self
                .redefines_any(|spec| spec.traits.contains(Traits::EXPR_CONCATENATES_ARGS)),
            counting_redefined: self
                .redefines_any(|spec| spec.lowering_hook == Some(LoweringHookId::Incr)),
            ..Values::default()
        };
        for key in super::qualified_lookup_keys(qname) {
            let names = self.called.proc_params.get(&key).into_iter().flatten();
            match parameters {
                Parameters::Unknown => values.lose(names),
                Parameters::Inert => names.for_each(|name| values.give(name, Value::Number)),
            }
        }
        let mut readable = !self.is_proc_body || self.called.proc_params.contains_key(qname);
        crate::ir::for_each_statement(script, &mut |stmt| {
            readable = readable && self.read_values(stmt, &mut values);
        });
        if !readable {
            return HashSet::new();
        }
        let Values { given, unknown, .. } = values;
        // Any procedure can write a qualified name.
        let candidate = |name: &str| !unknown.contains(name) && !name.contains("::");
        let mut lost: Vec<String> = Vec::new();
        let mut used_by: HashMap<String, Vec<&String>> = HashMap::new();
        for (name, values) in &given {
            let named = RefCell::new(HashSet::new());
            let assume = |used: &str| {
                named
                    .borrow_mut()
                    .insert(normalise_var_name(used).to_owned());
                true
            };
            let holds = candidate(name)
                && values.iter().all(|value| match value {
                    Value::Number => true,
                    Value::Word(text) => self.word_is_inert(text, &assume),
                    Value::Expr(expr) => self.result_is_inert(expr, &assume, 0),
                });
            if !holds {
                lost.push(name.clone());
                continue;
            }
            for used in named.into_inner() {
                if !given.contains_key(&used) {
                    lost.push(name.clone());
                }
                used_by.entry(used).or_default().push(name);
            }
        }
        let mut inert: HashSet<String> = given.keys().cloned().collect();
        while let Some(name) = lost.pop() {
            if inert.remove(&name) {
                lost.extend(used_by.get(&name).into_iter().flatten().copied().cloned());
            }
        }
        inert
    }

    /// Whether `script` holds an expression word Tcl substitutes first.
    fn computes_an_expression(&self, script: &Script) -> bool {
        let mut computes = false;
        crate::ir::for_each_statement(script, &mut |stmt| {
            computes = computes
                || conditions_of(stmt)
                    .any(|condition| condition.substituted_word_source().is_some())
                || statement_command_words(stmt)
                    .is_some_and(|words| self.command_computes_an_expression(&words))
                || self
                    .commands_of(stmt)
                    .iter()
                    .any(|words| self.command_computes_an_expression(words));
        });
        computes
    }

    fn command_computes_an_expression(&self, words: &[CommandWord]) -> bool {
        self.expression_words(words)
            .iter()
            .any(|word| word.substituted || word.expanded)
    }

    /// The words the command `words` evaluates as an expression, under every
    /// command its head may name (`interp alias {} = {} expr`). For a summary,
    /// a template whose commands it runs is one of them; in the frame at hand
    /// the effects of `subst` say what that may do.
    pub(super) fn expression_words(&self, words: &[CommandWord]) -> Vec<CommandWord> {
        let Some((head, args)) = words
            .split_first()
            .and_then(|(head, args)| Some((head.literal()?, args)))
        else {
            return Vec::new();
        };
        let mut found = self.expression_words_of(head, args);
        let Some(namespace) = self.invocation_namespace.for_head(head) else {
            return found;
        };
        let own = tcl_syntax::naming::normalise_qualified_name(head);
        for target in self.command_bindings.targets(head, namespace) {
            if target.registry_backed
                && (!target.prepended.is_empty()
                    || tcl_syntax::naming::normalise_qualified_name(&target.command) != own)
            {
                let args: Vec<CommandWord> = target
                    .prepended
                    .iter()
                    .map(|text| CommandWord {
                        text: text.clone(),
                        raw: text.clone(),
                        substituted: false,
                        expanded: false,
                        braced_literal: true,
                    })
                    .chain(args.iter().cloned())
                    .collect();
                found.extend(self.expression_words_of(&target.command, &args));
            }
        }
        found
    }

    /// Whether the command `words`, in a frame whose variables nothing is known
    /// of, evaluates an expression or a template that a value gives.
    pub(super) fn evaluates_text_in_another_frame(&self, words: &[CommandWord]) -> bool {
        let template = || {
            let (head, args) = words.split_first()?;
            let spellings: Vec<&str> = args
                .iter()
                .map(|word| word.literal().unwrap_or_default())
                .collect();
            args.get(template_running_commands(
                self.registry,
                head.literal()?,
                &spellings,
            )?)
            .cloned()
        };
        self.expression_words(words)
            .into_iter()
            .chain(template())
            .any(|word| {
                word.expanded || word.substituted && !self.word_is_inert(&word.text, &|_| false)
            })
    }

    fn expression_words_of(&self, head: &str, args: &[CommandWord]) -> Vec<CommandWord> {
        if self.concatenates_an_expression(head) {
            return args.to_vec();
        }
        let spellings: Vec<&str> = args
            .iter()
            .map(|word| word.literal().unwrap_or_default())
            .collect();
        let template = || {
            self.settles_summaries
                .then(|| template_running_commands(self.registry, head, &spellings))
                .flatten()
        };
        self.registry
            .arg_indices_for_role(head, &spellings, ArgRole::Expr)
            .into_iter()
            .chain(template())
            .filter_map(|index| args.get(index).cloned())
            .collect()
    }

    fn concatenates_an_expression(&self, head: &str) -> bool {
        self.registry
            .get(head)
            .is_some_and(|spec| spec.traits.contains(Traits::EXPR_CONCATENATES_ARGS))
    }

    /// Whether the module defines a math function of its own.
    fn defines_math_functions(&self) -> bool {
        self.called
            .proc_params
            .keys()
            .any(|name| name.contains("mathfunc::"))
    }

    /// Whether `text` is its own value and holds nothing an expression runs.
    pub(super) fn is_plain(&self, text: &str) -> bool {
        !(text.contains(['$', '[', '\\']) || text.contains('(') && self.defines_math_functions())
    }

    /// The value of the unbraced word `text` where only backslashes are
    /// substituted in it (`"\[f\]"`).
    pub(super) fn escaped_text(&self, text: &str) -> Option<String> {
        let mut chars = text.chars();
        let mut escapes = false;
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    escapes = true;
                    chars.next();
                }
                '$' | '[' => return None,
                _ => {}
            }
        }
        escapes.then(|| tcl_lexer::backslash_subst_in(text, self.config.escapes).into_owned())
    }

    /// Whether the expression `text` runs only commands of the registry that
    /// run no script and neither read nor write a variable.
    pub(super) fn runs_no_variable_command(&self, text: &str) -> bool {
        if text.contains('(') && self.defines_math_functions() {
            return false;
        }
        if !text.contains('[') {
            return true;
        }
        let resolve = self.embedded_head_resolver();
        let embedded = crate::ir_helpers::expression_command_substitutions(
            &crate::parse_expr_for_profile(text, self.registry.profile()),
            self.registry,
            Some(&resolve),
        );
        let commands: Vec<Vec<CommandWord>> = embedded.all_commands().cloned().collect();
        let writes =
            crate::ir_helpers::variable_write_effects_from_commands(&commands, self.registry);
        let reads =
            crate::ir_helpers::variable_read_effects_from_commands(&commands, self.registry);
        !(embedded.opaque || commands.is_empty() || writes.opaque || reads.opaque)
            && writes.names.is_empty()
            && writes.read_names.is_empty()
            && reads.names.is_empty()
            && commands.iter().all(|words| {
                let Some(head) = words.first().and_then(CommandWord::literal) else {
                    return false;
                };
                let spellings: Vec<&str> = words
                    .iter()
                    .skip(1)
                    .map(|word| word.literal().unwrap_or_default())
                    .collect();
                self.registry.get(head).is_some()
                    && !self.is_redefined(head)
                    && [
                        ArgRole::Body,
                        ArgRole::LambdaLiteral,
                        ArgRole::CommandPrefix,
                    ]
                    .into_iter()
                    .all(|role| {
                        self.registry
                            .arg_indices_for_role(head, &spellings, role)
                            .is_empty()
                    })
            })
    }

    /// The commands the words and conditions of `stmt` substitute.
    pub(super) fn commands_of(&self, stmt: &Statement) -> Vec<Vec<CommandWord>> {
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

    /// Whether a script `stmt` runs in another frame (`uplevel #0 {expr $c}`,
    /// `namespace eval x {if $c {…}}`) evaluates an expression whose text it
    /// takes from a value, which can read any global.
    pub(super) fn frame_script_evaluates_unread_text(&self, stmt: &Statement) -> bool {
        match stmt {
            Statement::UpFrame { body, .. } => self.script_evaluates_unread_text(body, 0),
            _ => self.body_words_evaluate_unread_text(stmt, 0),
        }
    }

    /// Whether a statement of `script` evaluates an expression whose text the
    /// module cannot read ([`Self::evaluates_unread_text`]).
    pub(super) fn script_evaluates_unread_text(&self, script: &Script, depth: u32) -> bool {
        // Past the cap the script is not read, so it may evaluate anything.
        if crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return true;
        }
        let is_inert = |name: &str| self.inert_names.contains(normalise_var_name(name));
        let unread = |expr: &ExprNode| {
            expr.substituted_word_source()
                .is_some_and(|word| !self.word_is_inert(&word, &is_inert))
        };
        let mut found = false;
        crate::ir::for_each_statement(script, &mut |stmt| {
            found = found
                || conditions_of(stmt).any(unread)
                || matches!(stmt, Statement::AssignExpr { expr, .. } | Statement::ExprEval { expr, .. } if unread(expr))
                || statement_command_words(stmt)
                    .is_some_and(|words| self.evaluates_unread_text(&words))
                || self
                    .commands_of(stmt)
                    .iter()
                    .any(|words| self.evaluates_unread_text(words))
                || self.body_words_evaluate_unread_text(stmt, depth);
        });
        found
    }

    /// [`Self::script_evaluates_unread_text`] of the scripts the words of `stmt`
    /// spell.
    fn body_words_evaluate_unread_text(&self, stmt: &Statement, depth: u32) -> bool {
        self.body_words(stmt).iter().any(|body| {
            self.reads_a_computed_name(body) || self.script_evaluates_unread_text(body, depth + 1)
        })
    }

    /// Whether `stmt`, a command kept whole, runs a script its words spell
    /// that evaluates an expression the module cannot read
    /// (`time {if $c {…}}`).
    pub(super) fn runs_a_body_with_unread_text(&self, stmt: &Statement) -> bool {
        self.body_words(stmt)
            .iter()
            .any(|body| self.script_evaluates_unread_text(body, 1))
    }

    /// The scripts the words of `stmt` spell, which run before it returns.
    fn body_words(&self, stmt: &Statement) -> Vec<std::rc::Rc<Script>> {
        let Some(words) = statement_command_words(stmt) else {
            return Vec::new();
        };
        let Some((head, args)) = words
            .split_first()
            .and_then(|(head, args)| Some((head.literal()?, args)))
        else {
            return Vec::new();
        };
        let spellings: Vec<&str> = args
            .iter()
            .map(|word| word.literal().unwrap_or_default())
            .collect();
        // The clauses of a `switch` with options the lowering does not read.
        let case =
            self.registry
                .case_invocation(head, &spellings, self.registry.own_surface_query());
        let clauses = case.iter().flat_map(|(spec, call)| {
            call.clause_list_index
                .and_then(|index| args.get(index)?.literal())
                .into_iter()
                .flat_map(|list| crate::ir_helpers::case_list_scripts(list, spec))
        });
        self.registry
            .arg_indices_for_role(head, &spellings, ArgRole::Body)
            .into_iter()
            .filter(|index| {
                // A `proc` body runs when it is called.
                self.registry.script_timing(
                    head,
                    &spellings,
                    *index,
                    self.registry.own_surface_query(),
                ) == Some(ScriptTiming::SameInvocation)
            })
            .filter_map(|index| args.get(index)?.literal())
            .chain(clauses)
            .map(|source| self.lowered_scripts.get(source, self.registry))
            .collect()
    }

    /// Whether a statement of `script` reads a variable a value names
    /// (`subst $t`, `set $n`).
    fn reads_a_computed_name(&self, script: &Script) -> bool {
        let declared = self.command_bindings.declared_frame_effects();
        let mut reads = false;
        crate::ir::for_each_statement(script, &mut |stmt| {
            reads = reads
                || crate::dynamic_names::own_statement_barrier(
                    stmt,
                    self.registry,
                    &declared,
                    self.config,
                )
                .reads;
        });
        reads
    }

    /// Record what `stmt` gives its names; `false` where it may write a name
    /// this cannot tell.
    fn read_values(&self, stmt: &Statement, values: &mut Values) -> bool {
        match stmt {
            Statement::AssignConst { name, value, .. } if self.is_plain(value) => {
                values.give(name, Value::Number);
            }
            Statement::AssignConst { name, .. } => values.lose([name]),
            Statement::AssignExpr { name, .. } if values.expression_redefined => {
                values.lose([name]);
            }
            Statement::Incr { name, .. } if values.counting_redefined => {
                values.lose([name]);
            }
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
                        || (group.list_braced && !self.is_plain(&group.list_arg))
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
                if !self.read_call_values(stmt, values) {
                    return false;
                }
            }
            Statement::Barrier { .. } | Statement::UpFrame { .. } => return false,
            _ => {}
        }
        let commands = self.commands_of(stmt);
        let (counted, others): (Vec<_>, Vec<_>) = commands
            .iter()
            .partition(|words| self.counted_name(words).is_some());
        for name in counted.iter().filter_map(|words| self.counted_name(words)) {
            values.give(name, Value::Number);
        }
        let writes = crate::ir_helpers::variable_write_effects_from_commands(others, self.registry);
        values.lose(&writes.names);
        let called = self.upvar_effects_from_commands(commands.iter());
        values.lose(&called.defs);
        let global = self.global_effects_from_commands(&commands);
        values.lose(&global.names);
        values.lose(&global.observed);
        !(writes.opaque
            || called.opaque_arguments
            || called.frame_barrier.writes
            || global.opaque_global_frame
            || self.may_trace_any_global(&global))
            && commands.iter().all(|words| {
                !self.may_run_events(words)
                    && words
                        .first()
                        .and_then(CommandWord::literal)
                        .is_some_and(|head| self.is_known_head(head))
            })
    }

    /// Record what the call `stmt` gives its names, as [`Self::read_values`].
    fn read_call_values(&self, stmt: &Statement, values: &mut Values) -> bool {
        let Some(mut written) = self.init_written_names(stmt) else {
            return false;
        };
        // What only a substituted `incr` writes is given below.
        if self.direct_rebound_effects(stmt).is_none() {
            let own = self.direct_call_extras(stmt, &self.direct_upvar_effects(stmt));
            let commands = self.commands_of(stmt);
            let counted: HashSet<&str> = commands
                .iter()
                .filter_map(|words| self.counted_name(words))
                .collect();
            written.retain(|name| own.contains(name) || !counted.contains(name.as_str()));
        }
        values.lose(&written);
        let called = self.direct_global_effects(stmt);
        values.lose(called.into_iter().flat_map(|info| &info.observed));
        // The link's own name writes the variable it names.
        for alias in crate::interprocedural::alias_facts(stmt, self.registry) {
            if let VariableAliasTarget::CallerSelectedFrame { variable, .. } = &alias.target {
                values.lose(variable.literal().map(str::to_owned).iter());
            }
        }
        !(self.call_is_unseen(stmt, self.least_unseen())
            || called.is_some_and(|info| self.may_trace_any_global(info))
            || statement_command_words(stmt).is_some_and(|words| self.may_run_events(&words)))
    }

    /// Whether a callee may put a trace on a variable of this global frame it
    /// does not name, whose handler can give it another value.
    fn may_trace_any_global(&self, callee: &GlobalWriteInfo) -> bool {
        !self.is_proc_body && callee.observes_computed
    }

    /// The name the command `words` gives a number (`incr n`).
    fn counted_name<'w>(&self, words: &'w [CommandWord]) -> Option<&'w str> {
        let head = words.first()?.literal()?;
        let counts = self.registry.get(head)?.lowering_hook == Some(LoweringHookId::Incr);
        let name = words.get(1)?;
        (counts && !name.substituted && !name.expanded && !self.is_redefined(head))
            .then_some(name.text.as_str())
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
        self.registry.get(head).is_some() || self.called.proc_params.contains_key(head)
    }

    /// Whether the word `text` substitutes only values `inert` accepts, and
    /// leaves nothing else for an expression to run.
    pub(super) fn word_is_inert(&self, text: &str, inert: &dyn Fn(&str) -> bool) -> bool {
        self.word_is_inert_at(text, inert, 0)
    }

    fn word_is_inert_at(&self, text: &str, inert: &dyn Fn(&str) -> bool, depth: u32) -> bool {
        if text.contains('\\')
            || depth > MAX_DEPTH
            || (text.contains('(') && self.defines_math_functions())
        {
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
        every_dollar_names(&outside)
            && crate::var_refs::scan_var_ref_forms_with_config(&outside, self.config)
                .iter()
                .all(|name| inert(name))
            && commands
                .iter()
                .all(|command| self.command_result_is_inert(command, inert, depth + 1))
    }

    /// Whether the substituted script `text` returns a number.
    fn command_result_is_inert(
        &self,
        text: &str,
        inert: &dyn Fn(&str) -> bool,
        depth: u32,
    ) -> bool {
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
            .map(|word| word.literal().unwrap_or("$"))
            .collect();
        if matches!(
            spec.return_type_for_call(&spellings),
            Some(TclType::Int | TclType::Double | TclType::Numeric | TclType::Boolean)
        ) {
            return true;
        }
        if !self.concatenates_an_expression(name) || args.iter().any(|word| word.expanded) {
            return false;
        }
        let expression = args
            .iter()
            .map(|word| word.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        args.iter()
            .all(|word| !word.substituted || self.word_is_inert_at(&word.text, inert, depth + 1))
            && self.result_is_inert(
                &crate::parse_expr_for_profile(&expression, self.registry.profile()),
                inert,
                depth + 1,
            )
    }

    /// Whether a registry command `is` selects may run another one.
    fn redefines_any(&self, is: impl Fn(&CommandSpec) -> bool) -> bool {
        self.registry
            .command_names()
            .filter(|name| self.registry.get(name).is_some_and(&is))
            .any(|name| self.is_redefined(name))
    }

    /// Whether `head` may run anything but the registry's command of that name.
    fn is_redefined(&self, head: &str) -> bool {
        let own = tcl_syntax::naming::normalise_qualified_name(head);
        self.called.proc_params.contains_key(head)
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
    fn result_is_inert(&self, expr: &ExprNode, inert: &dyn Fn(&str) -> bool, depth: u32) -> bool {
        if depth > MAX_DEPTH {
            return false;
        }
        match expr {
            ExprNode::Literal { text, .. } | ExprNode::String { text, .. } => self.is_plain(text),
            ExprNode::Var { text, .. } => self.word_is_inert_at(text, inert, depth + 1),
            ExprNode::Command { text, .. } => {
                expr.substituted_word_source().is_none()
                    && self.word_is_inert_at(text, inert, depth + 1)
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

/// Decide which procedures of `bodies` evaluate a value that may name an outer
/// variable, and settle the summaries of `context` with it. The value may run
/// any command too (`expr $c` with `[incr ::n]`), so a call of such a procedure
/// runs code nobody has read.
pub(super) fn settle_summaries(
    context: super::CfgContext,
    bodies: &[ProcedureBody<'_>],
    registry: &CommandRegistry,
    command_classes: &super::CfgCommandClasses,
) -> super::CfgContext {
    let (upvar_procs, proc_params, global_write_procs, command_bindings) = context;
    let evaluating: HashSet<TextEvaluator> = global_write_procs
        .values()
        .flat_map(|info| info.evaluated_in.iter().cloned())
        .collect();
    if evaluating.is_empty() {
        return (
            upvar_procs,
            proc_params,
            global_write_procs,
            command_bindings,
        );
    }
    let mut builder = CfgBuilder::new_with_upvars_and_classes(
        true,
        CalledProcedures::new(upvar_procs, proc_params, global_write_procs),
        command_bindings,
        registry,
        command_classes.clone(),
    )
    .with_lexer_config(tcl_lexer::LexerConfig::for_profile(registry.profile()));
    builder.is_proc_body = true;
    builder.settles_summaries = true;
    let mut unread: HashSet<&str> = HashSet::new();
    // Those whose text comes from their arguments alone.
    let mut from_arguments: HashSet<&str> = HashSet::new();
    for body in bodies {
        let name = body.name.as_str();
        if evaluating.contains(&TextEvaluator::Procedure(name.into()))
            && builder.evaluates_unread_text_in(body, Parameters::Unknown)
        {
            unread.insert(name);
            if builder.is_plain(&body.procedure.params_raw)
                && !builder.evaluates_unread_text_in(body, Parameters::Inert)
            {
                from_arguments.insert(name);
            }
        }
    }
    let CfgBuilder {
        called,
        command_bindings,
        ..
    } = builder;
    let CalledProcedures {
        mut upvar_procs,
        proc_params,
        mut global_write_procs,
        ..
    } = Rc::unwrap_or_clone(called);
    let is_unread = |evaluator: &TextEvaluator| match evaluator {
        TextEvaluator::Procedure(name) => unread.contains(&**name),
        TextEvaluator::Lambda => true,
    };
    for (name, info) in &global_write_procs {
        let evaluated = || {
            info.evaluated_in
                .iter()
                .filter(|evaluator| is_unread(evaluator))
        };
        if evaluated().next().is_none() {
            continue;
        }
        // The arguments of a call further in are not the ones of this call.
        let own = |evaluator: &TextEvaluator| match evaluator {
            TextEvaluator::Procedure(evaluating) => {
                from_arguments.contains(&**evaluating) && names_the_procedure(name, evaluating)
            }
            TextEvaluator::Lambda => false,
        };
        let runs = if evaluated().all(own) {
            ComputedCommand::InArguments
        } else {
            ComputedCommand::InText
        };
        upvar_procs
            .entry(name.clone())
            .or_default()
            .note_called_command(runs);
    }
    settle_evaluated_text(&mut global_write_procs, is_unread);
    (
        upvar_procs,
        proc_params,
        global_write_procs,
        command_bindings,
    )
}

/// Whether the lookup key `key` can stand for the procedure `qname`.
fn names_the_procedure(key: &str, qname: &str) -> bool {
    super::qualified_lookup_keys(qname)
        .iter()
        .any(|own| own == key)
}

/// Whether every `$` of `text` starts a variable's name. A lone one stays in
/// the word, and names a variable once the text after it is substituted (`$$x`).
fn every_dollar_names(text: &str) -> bool {
    text.match_indices('$').all(|(at, _)| {
        let after = &text[at + 1..];
        after.starts_with("::")
            || after.starts_with(|c: char| c == '{' || c == '_' || c.is_ascii_alphanumeric())
    })
}

/// The conditions `stmt` tests.
pub(super) fn conditions_of(stmt: &Statement) -> impl Iterator<Item = &ExprNode> {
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
