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

//! What a spliced body reads: the names its own frame binds, and nothing else.
//!
//! A procedure's body runs in a frame of its own, so a name it reads is a
//! parameter or a local it set before the read, and any other name is unset.
//! Spliced into a caller the body shares the caller's frame. [`super::rename`]
//! gives the names the body binds a slot of its own and leaves every other name as
//! written, so a read of a name the body never binds answers the caller's variable
//! of that spelling, and a name only some paths bind raises, on the others, an error
//! that names the slot and not the variable. [`reads_only_bound_names`] is the gate:
//! a body that may read a name before it is bound stays a call.
//!
//! The walk is over the structure the IR keeps. A name is bound at a point when
//! every path to the point has bound it; the paths of an `if` or a `switch` join
//! by intersection, a path that ends in `return` joins nothing, and a loop body, a
//! `catch` body and a `try` handler bind nothing the code after them may count on.
//! What the walk cannot follow — an `uplevel` body, which runs in another frame —
//! is declined, as is a read it cannot place.
//!
//! The rename reaches a variable the expression tree names and a word's
//! substitutions. It does not reach one inside an operand the tree keeps as text
//! — a command substitution, a quoted string, an unparsed remainder — so a body
//! with a `$name` in one of those is declined too: its read would be the caller's.
//! Nor can it tell, in a braced word of a command a word substitutes, a `$name`
//! the command evaluates (`[expr {$x}]`) from text it hands on
//! (`[string length {$x}]`), and a body with the second would be spliced with the
//! first's rewriting.
//!
//! It reaches no variable a command is handed by name either. `[set y]`,
//! `[incr y]` and `[info exists y]` carry no `$` to rewrite, and spliced they
//! would address the caller's `y` and not the slot the body's own `y` became, so a
//! body that substitutes a command which is not known to work on its values alone
//! — one that takes a variable's name, runs a script, or is a procedure, which can
//! reach the frame it was called from — is declined as well.

use std::collections::HashSet;
use tcl_registry::facts::FactView;

use tcl_lexer::LexerConfig;

use tcl_compiler::command_binding::ModuleInvocationSource;
use tcl_compiler::command_binding::ir::CommandTokens;
use tcl_compiler::command_binding::ir::Module;
use tcl_compiler::command_binding::ir::Procedure;
use tcl_compiler::command_binding::ir::Script;
use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::command_binding::ir_facts::ModuleBinding;
use tcl_compiler::expr_ast::{ExprNode, render_expr};
use tcl_compiler::var_refs::{VarReferenceScanner, VarScanOptions};
use tcl_source::limits::MAX_EXPR_NODE_DEPTH;
use tcl_source::words::WordExpr;
use tcl_source::words::WordPart;

/// Whether every variable `proc`'s body reads is bound when it is read.
pub(super) fn reads_only_bound_names(proc: &Procedure, source: SourceContext<'_>) -> bool {
    if !source.matches_procedure(proc) {
        return false;
    }
    let frame = Frame { source };
    let mut bound: HashSet<String> = proc
        .params
        .iter()
        .map(|name| base(name).to_owned())
        .collect();
    frame.script(&proc.body, &mut bound, 0).is_some()
}

fn falls(exit: Exit) -> bool {
    exit == Exit::Falls
}

/// How control leaves a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Exit {
    /// Off the end, to the command after it.
    Falls,
    /// Out of the procedure.
    Returns,
}

/// Complete source metadata, distinct from runtime frame or splice admission.
#[derive(Clone, Copy)]
pub(super) struct SourceContext<'a> {
    pub(super) registry: FactView<'a>,
    pub(super) metadata: tcl_compiler::registry_invocation::InvocationMetadataContext<'a>,
    pub(super) config: LexerConfig,
    variable_lookup: tcl_dialect::VariableLookupPolicy,
    /// The software source model the module was read under.
    purpose: tcl_compiler::command_binding::OriginalInvocationSourcePurpose,
    image: &'a tcl_lexer::SourceImage,
    retained: &'a tcl_compiler::command_binding::RetainedSourceModuleBindings,
    module: &'a Module,
}

impl<'a> SourceContext<'a> {
    pub(super) fn for_module(module: &'a Module, registry: FactView<'a>) -> Option<Self> {
        if !module
            .facts
            .retained_source_bindings
            .as_ref()?
            .matches_module(module, registry)
        {
            return None;
        }
        let metadata = tcl_compiler::registry_invocation::InvocationMetadataContext::for_module(
            registry, module,
        )?;
        let purpose = module.original_invocation_source_purpose(registry, metadata)?;
        if !matches!(
            purpose,
            tcl_compiler::command_binding::OriginalInvocationSourcePurpose::Logical
                | tcl_compiler::command_binding::OriginalInvocationSourcePurpose::AuthoredSimulation
        ) {
            return None;
        }
        let variable_lookup = module
            .source_entry()
            .invocation_dialect?
            .authored_name_policy()?
            .variable_lookup_policy();
        Some(Self {
            registry,
            purpose,
            metadata,
            config: module.lexer_config,
            variable_lookup,
            image: &module.source,
            retained: module.facts.retained_source_bindings.as_deref()?,
            module,
        })
    }

    pub(super) fn matches_procedure(self, procedure: &Procedure) -> bool {
        let mut owners = self
            .module
            .original_source_procedure_bodies()
            .filter(|(_, current)| std::ptr::eq(*current, procedure));
        let Some((id, _)) = owners.next() else {
            return false;
        };
        owners.next().is_none()
            && self
                .retained
                .matches_original_procedure_summary(*id, procedure)
    }

    pub(super) fn invocation(
        self,
        tokens: &CommandTokens,
    ) -> Option<tcl_compiler::registry_invocation::ResolvedStatementInvocation> {
        self.accepts_tokens(tokens)?;
        tcl_compiler::registry_invocation::original_source_model_operation_invocation_with_metadata_context(
            self.registry,
            self.metadata,
            tokens,
            self.purpose,
        )
        .filter(|invocation| {
            invocation.facts.arg_roles_complete
                && invocation.facts.arity_accepts_frozen_arguments() == Some(true)
        })
    }
    fn accepts_tokens(self, tokens: &CommandTokens) -> Option<()> {
        let binding = tokens.source_binding()?;
        let metadata = binding.original_invocation_metadata_for_input(
            tokens,
            self.metadata.source_analysis_input()?,
            self.registry,
        )?;
        (binding.original_source_advice_purpose(tokens, metadata, self.registry)? == self.purpose
            && binding.invocation_site()?.source.source_image() == self.image
            && binding
                .original_lexer_config_for_tokens(tokens)?
                .normalized()
                == self.config.normalized())
        .then_some(())
    }
}

struct Frame<'a> {
    source: SourceContext<'a>,
}

/// The variable a name addresses: an array element is its array.
fn base(name: &str) -> &str {
    tcl_syntax::naming::split_element_ref(name).map_or(name, |(array, _)| array)
}

fn bind(bound: &mut HashSet<String>, name: &str, policy: tcl_dialect::VariableLookupPolicy) {
    if tcl_syntax::naming::source_variable_name_is_frame_local(base(name).as_bytes(), policy) {
        bound.insert(base(name).to_owned());
    }
}

/// Where the paths of a branching command meet: a path that returned is no
/// path, and a name is bound after the command when every path that reaches it
/// has bound it.
fn join(paths: Vec<HashSet<String>>, bound: &mut HashSet<String>) -> Exit {
    let mut paths = paths.into_iter();
    let Some(mut meet) = paths.next() else {
        return Exit::Returns;
    };
    for path in paths {
        meet.retain(|name| path.contains(name));
    }
    *bound = meet;
    Exit::Falls
}

impl Frame<'_> {
    /// Walk `script` with `bound` the names bound on entry — on exit, when control
    /// falls off its end. `None` when it reads a name that may not be bound, or
    /// when the walk cannot follow it.
    fn script(&self, script: &Script, bound: &mut HashSet<String>, depth: u32) -> Option<Exit> {
        if super::MAX_INLINING_WALK_DEPTH.exceeded(depth) {
            return None;
        }
        for statement in &script.statements {
            let tokens = script.retained_source_tokens_for_statement(statement)?;
            self.source_tokens(tokens, bound)?;
            if self.statement(statement, bound, depth)? == Exit::Returns {
                return Some(Exit::Returns);
            }
        }
        Some(Exit::Falls)
    }

    /// `script` run on a copy of `bound`: a body whose bindings the code after it
    /// may not rely on.
    fn detached(&self, script: &Script, bound: &HashSet<String>, depth: u32) -> Option<Exit> {
        self.script(script, &mut bound.clone(), depth + 1)
    }

    /// `script` run on a copy of `bound`, which joins `paths` when control falls
    /// off its end: one path of a branching command.
    fn path(
        &self,
        script: &Script,
        bound: &HashSet<String>,
        depth: u32,
        paths: &mut Vec<HashSet<String>>,
    ) -> Option<()> {
        let mut path = bound.clone();
        if falls(self.script(script, &mut path, depth + 1)?) {
            paths.push(path);
        }
        Some(())
    }

    fn statement(
        &self,
        statement: &Statement,
        bound: &mut HashSet<String>,
        depth: u32,
    ) -> Option<Exit> {
        match statement {
            Statement::Return {
                value,
                expr,
                braced,
                ..
            } => {
                if let Some(value) = value.as_ref().filter(|_| !braced) {
                    self.word(value, bound)?;
                }
                if let Some(expr) = expr {
                    self.expression(expr, bound)?;
                }
                Some(Exit::Returns)
            }
            Statement::If {
                clauses, else_body, ..
            } => {
                let mut paths = Vec::new();
                for clause in clauses {
                    self.expression(&clause.condition, bound)?;
                    self.path(&clause.body, bound, depth, &mut paths)?;
                }
                match else_body {
                    Some(body) => self.path(body, bound, depth, &mut paths)?,
                    None => paths.push(bound.clone()),
                }
                Some(join(paths, bound))
            }
            Statement::Switch {
                subject,
                subject_braced,
                arms,
                default_body,
                ..
            } => {
                if !subject_braced {
                    self.word(subject, bound)?;
                }
                let mut paths = Vec::new();
                for body in arms.iter().filter_map(|arm| arm.body.as_ref()) {
                    self.path(body, bound, depth, &mut paths)?;
                }
                match default_body {
                    Some(body) => self.path(body, bound, depth, &mut paths)?,
                    None => paths.push(bound.clone()),
                }
                Some(join(paths, bound))
            }
            Statement::Block { body, .. } => self.script(body, bound, depth + 1),
            Statement::For { .. } | Statement::While { .. } | Statement::Foreach { .. } => {
                self.looping(statement, bound, depth)
            }
            Statement::Catch { .. } | Statement::Try { .. } => {
                self.guarded(statement, bound, depth)
            }
            // An `uplevel` body runs in another frame, and a barrier is a command
            // the IR did not read: neither says what it binds.
            Statement::UpFrame { .. }
            | Statement::Barrier { .. }
            | Statement::NativeCall { .. } => None,
            Statement::AssignConst { .. }
            | Statement::AssignValue { .. }
            | Statement::AssignExpr { .. }
            | Statement::Incr { .. }
            | Statement::ExprEval { .. }
            | Statement::Call { .. } => self.command(statement, bound).map(|()| Exit::Falls),
        }
    }

    /// A statement that reads some words and binds some names, and whose control
    /// falls through.
    fn command(&self, statement: &Statement, bound: &mut HashSet<String>) -> Option<()> {
        match statement {
            Statement::AssignConst { name, .. } => bind(bound, name, self.source.variable_lookup),
            Statement::AssignValue { name, value, .. } => {
                self.word(value, bound)?;
                bind(bound, name, self.source.variable_lookup);
            }
            Statement::AssignExpr {
                name,
                expr,
                fallback_value,
                ..
            } => {
                self.expression(expr, bound)?;
                self.word(fallback_value, bound)?;
                bind(bound, name, self.source.variable_lookup);
            }
            Statement::Incr {
                name,
                amount,
                amount_braced,
                ..
            } => {
                read(name, bound, self.source.variable_lookup)?;
                if let Some(amount) = amount.as_ref().filter(|_| !amount_braced) {
                    self.word(amount, bound)?;
                }
            }
            Statement::ExprEval { expr, .. } => self.expression(expr, bound)?,
            Statement::Call {
                args,
                tokens,
                defs,
                reads,
                reads_own_defs,
                safe_on_uninit,
                ..
            } => {
                for (index, arg) in args.iter().enumerate() {
                    let literal = tokens
                        .as_ref()
                        .is_some_and(|tokens| tokens.arg_is_braced_literal(index));
                    if !literal {
                        self.word(arg, bound)?;
                    }
                }
                for name in reads {
                    read(name, bound, self.source.variable_lookup)?;
                }
                if *reads_own_defs && !*safe_on_uninit {
                    for name in defs {
                        read(name, bound, self.source.variable_lookup)?;
                    }
                }
                for name in defs {
                    bind(bound, name, self.source.variable_lookup);
                }
            }
            _ => unreachable!("`statement` sends `command` only the statements it reads"),
        }
        Some(())
    }

    /// A loop: its condition and its list words are read where it starts, and its
    /// body runs on a copy, for it may run no time at all.
    fn looping(
        &self,
        statement: &Statement,
        bound: &mut HashSet<String>,
        depth: u32,
    ) -> Option<Exit> {
        match statement {
            Statement::For {
                init,
                condition,
                next,
                body,
                ..
            } => {
                if self.script(init, bound, depth + 1)? == Exit::Returns {
                    return Some(Exit::Returns);
                }
                self.expression(condition, bound)?;
                let mut paths = Vec::new();
                self.path(body, bound, depth, &mut paths)?;
                if let Some(mut path) = paths.pop() {
                    self.script(next, &mut path, depth + 1)?;
                }
            }
            Statement::While {
                condition, body, ..
            } => {
                self.expression(condition, bound)?;
                self.detached(body, bound, depth)?;
            }
            Statement::Foreach {
                iterators, body, ..
            } => {
                let mut inner = bound.clone();
                for iterator in iterators {
                    if !iterator.list_braced {
                        self.word(&iterator.list_arg, bound)?;
                    }
                    for name in &iterator.vars {
                        bind(&mut inner, name, self.source.variable_lookup);
                    }
                }
                self.script(body, &mut inner, depth + 1)?;
            }
            _ => unreachable!("`statement` sends `looping` only the loops"),
        }
        Some(Exit::Falls)
    }

    /// A body that may stop part of the way: nothing it binds is counted on after
    /// it, and what it names its result and its handlers' variables bind.
    fn guarded(
        &self,
        statement: &Statement,
        bound: &mut HashSet<String>,
        depth: u32,
    ) -> Option<Exit> {
        match statement {
            Statement::Catch {
                body,
                result_var,
                options_var,
                ..
            } => {
                self.detached(body, bound, depth)?;
                for name in result_var.iter().chain(options_var) {
                    bind(bound, name, self.source.variable_lookup);
                }
            }
            Statement::Try {
                body,
                handlers,
                finally_body,
                ..
            } => {
                self.detached(body, bound, depth)?;
                for handler in handlers {
                    let mut inner = bound.clone();
                    for name in handler.var_name.iter().chain(&handler.options_var) {
                        bind(&mut inner, name, self.source.variable_lookup);
                    }
                    self.script(&handler.body, &mut inner, depth + 1)?;
                }
                if let Some(body) = finally_body {
                    self.detached(body, bound, depth)?;
                }
            }
            _ => unreachable!("`statement` sends `guarded` only `catch` and `try`"),
        }
        Some(Exit::Falls)
    }

    /// Original children retain their own point-specific source lookup. The
    /// registry never selects a substitution from its written head here.
    fn source_tokens(&self, tokens: &CommandTokens, bound: &HashSet<String>) -> Option<()> {
        self.source.invocation(tokens)?;
        for word in tokens.words() {
            self.original_word_reads(word, bound)?;
        }
        let calls = tcl_compiler::word_subst::checked_lifted_calls(tokens, self.source.config)?;
        for call in calls {
            let child = call.tokens.as_ref()?;
            let invocation = self.source.invocation(child)?;
            // A pure command may still answer from where it runs: `namespace
            // current` spliced into a caller names the caller's namespace.
            if !invocation.facts.evaluates_purely()
                || invocation
                    .facts
                    .effects
                    .legacy()
                    .side_effects
                    .iter()
                    .any(|effect| {
                        use tcl_registry::side_effects::SideEffectTarget;
                        // A variable, or whatever an expression reads, is the
                        // name walk's; any other state is where the body runs.
                        !matches!(
                            effect.target,
                            SideEffectTarget::Variable | SideEffectTarget::Unknown
                        ) && (effect.reads || effect.writes)
                    })
                || invocation.facts.arg_roles.iter().any(|(_, role)| {
                    role.names_variable()
                        || matches!(
                            role,
                            tcl_registry::ArgRole::Body | tcl_registry::ArgRole::LambdaLiteral
                        )
                })
            {
                return None;
            }
            let roles = invocation.written_argument_roles();
            for (index, word) in child.words().iter().skip(1).enumerate() {
                if let WordExpr::BracedLiteral { text, .. } = word {
                    let expression_role = roles
                        .iter()
                        .any(|(at, role)| *at == index && *role == tcl_registry::ArgRole::Expr);
                    if expression_role {
                        let input = self.source.metadata.source_analysis_input()?;
                        let mut parser = tcl_syntax::expr::parser::ExprParseContext::for_profile(
                            input.unit_profile(),
                        );
                        parser.lexer_grammar =
                            self.source.config.grammar_over(parser.lexer_grammar);
                        let expression = tcl_compiler::expr_parser::parse_expr_with_syntax_context(
                            text, &parser,
                        );
                        self.expression(&expression, bound)?;
                    } else if text.contains('$') {
                        // The recursive substitution rewrite cannot alter literal
                        // data into a reference belonging to the caller's frame.
                        return None;
                    }
                }
            }
        }
        Some(())
    }

    fn original_word_reads(&self, word: &WordExpr, bound: &HashSet<String>) -> Option<()> {
        match word {
            WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. } => Some(()),
            WordExpr::Variable { spelling, .. }
            | WordExpr::CommandSubstitution { spelling, .. } => self.names(spelling, bound),
            WordExpr::Template {
                parts,
                rejected: None,
                ..
            } => parts.iter().try_for_each(|part| match part {
                WordPart::Text { .. } => Some(()),
                WordPart::Variable { spelling, .. }
                | WordPart::CommandSubstitution { spelling, .. } => self.names(spelling, bound),
                WordPart::Opaque { .. } => None,
            }),
            WordExpr::Template {
                rejected: Some(_), ..
            }
            | WordExpr::Expand { .. }
            | WordExpr::Opaque { .. } => None,
        }
    }

    /// Every lexical reference is read under this exact original grammar.
    /// Variable-name command roles are handled by selected child metadata.
    fn word(&self, text: &str, bound: &HashSet<String>) -> Option<()> {
        self.names(text, bound)
    }

    fn names(&self, text: &str, bound: &HashSet<String>) -> Option<()> {
        let parts = tcl_lexer::word_parts::decompose_spanned_checked(
            text.as_bytes(),
            tcl_lexer::word_parts::SubstFlags::default(),
            self.source.config,
        )
        .ok()?;
        if parts
            .iter()
            .any(|part| matches!(part.part, tcl_lexer::word_parts::WordPart::ParseError(_)))
        {
            return None;
        }
        VarReferenceScanner::with_config(VarScanOptions::default(), self.source.config)
            .scan_lexical_word(text, self.source.registry)
            .iter()
            .try_for_each(|name| read(name, bound, self.source.variable_lookup))
    }

    fn expression(&self, expr: &ExprNode, bound: &HashSet<String>) -> Option<()> {
        if text_operand_substitutes(expr, 0) {
            return None;
        }
        self.names(&render_expr(expr), bound)
    }
}

/// `name` read where `bound` is bound: a name the frame does not own is not the
/// frame's to refuse.
fn read(
    name: &str,
    bound: &HashSet<String>,
    policy: tcl_dialect::VariableLookupPolicy,
) -> Option<()> {
    let name = base(name);
    (!tcl_syntax::naming::source_variable_name_is_frame_local(name.as_bytes(), policy)
        || bound.contains(name))
    .then_some(())
}

/// Whether `expr` contains opaque syntax or a substituting text operand the
/// expression rename cannot project onto an original variable extent.
fn text_operand_substitutes(expr: &ExprNode, depth: u32) -> bool {
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return true;
    }
    let next = depth + 1;
    match expr {
        ExprNode::Command { .. } | ExprNode::Raw { .. } => true,
        ExprNode::String { text, .. } => text.starts_with('"') && text.contains('$'),
        ExprNode::Binary { left, right, .. } => {
            text_operand_substitutes(left, next) || text_operand_substitutes(right, next)
        }
        ExprNode::Unary { operand, .. } => text_operand_substitutes(operand, next),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            text_operand_substitutes(condition, next)
                || text_operand_substitutes(true_branch, next)
                || text_operand_substitutes(false_branch, next)
        }
        ExprNode::Call { args, .. } => args.iter().any(|arg| text_operand_substitutes(arg, next)),
        ExprNode::Literal { .. } | ExprNode::Var { .. } | ExprNode::CompiledWord { .. } => false,
    }
}
