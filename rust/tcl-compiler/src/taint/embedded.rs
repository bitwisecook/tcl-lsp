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
//! Tainted code in the scripts that a statement holds and the function does
//! not show as statements of its own (#3689): those in the brackets of its
//! words (`return [list [eval $a]]`), those of a loop that is kept whole
//! because its condition is a command (`while {[foo]} {eval $a}`), and one that
//! a variable holds (`set b {eval $a}; catch $b`).
//!
//! Each is solved as the plain statements it holds, entered with the taint its
//! names have where the statement stands.

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap, HashSet};

use tcl_core_types::DiagCode;
use tcl_dialect::DialectProfile;
use tcl_lexer::{LexerConfig, Span, TokenType};
use tcl_registry::frame_effect::FrameArgLayout;
use tcl_registry::prelude::Traits;
use tcl_registry::{ArgRole, CommandRegistry, VarElementsEffect};

use super::child_scripts::{find_child_script_warnings, find_shared_child_warnings};
use super::nested::{EntryFacts, run_in_frame_of, solve_constants};
use super::option_words::OptionWords;
use super::{
    KnownProcs, SinkWarningContext, TaintCtx, TaintIndex, TaintLattice, TaintWarning,
    arg_var_names, classify_sink, find_taint_warnings_impl, for_each_block, returned_variable,
    shared, sink_ctx, sink_message, solve_taints,
};
use crate::cfg::{BlockId, Function as CfgFunction, Terminator};
use crate::compilation_unit::{CompilationUnit, FunctionUnit, FunctionUnitIdentity};
use crate::depth_guard::MAX_BRACKET_TEXT_DEPTH;
use crate::ir::{CommandTokens, Script, Statement, for_each_statement_in};
use crate::ir_helpers::{WordStep, expression_word_steps, script_word_steps, statement_word_steps};
use crate::segmenter::segment_commands_local;
use crate::signature_scan::arity::is_variadic_formal_name;
use crate::ssa::{SsaBlock, SsaFunction, SsaStatement, Symbol, ValueKey, Version};
use crate::taint_interproc::{InterprocTaintResult, global_script, solve_by_stores};
use crate::value_shapes::parse_command_substitution_with_config;

/// A script, with the place in the source of each part of it.
struct Embedded {
    text: String,
    /// Where a part of the text starts, and where that is in the source.
    parts: Vec<(usize, u32)>,
    /// What it is reported at otherwise.
    span: Span,
    /// It is as the source has it: each of its warnings counts, and not only
    /// those on code.
    is_written: bool,
    /// Only a script in braces that it holds counts.
    is_wrapper: bool,
}

/// The statement the scripts are in.
pub(super) struct Place<'a> {
    pub(super) cfg: &'a CfgFunction,
    pub(super) ssa: &'a SsaFunction,
    pub(super) bn: BlockId,
    pub(super) block: &'a SsaBlock,
    /// The statement, or the number of them for the end of the block.
    pub(super) index: usize,
    pub(super) is_tainted: &'a dyn Fn(ValueKey) -> bool,
}

/// The tainted code in the scripts of a function, which `known` does not report.
pub(super) fn warnings_in_scripts<
    S: std::hash::BuildHasher,
    E: std::hash::BuildHasher,
    H: std::hash::BuildHasher,
>(
    (cfg, ssa): (&CfgFunction, &SsaFunction),
    taints: &HashMap<ValueKey, TaintLattice, S>,
    executable_blocks: &HashSet<BlockId, E>,
    context: &SinkWarningContext<'_, H>,
    known: &[TaintWarning],
) -> Vec<TaintWarning> {
    let mut found = Vec::new();
    if MAX_BRACKET_TEXT_DEPTH.exceeded(context.depth) {
        return found;
    }
    for_each_block(
        (cfg, ssa),
        taints,
        executable_blocks,
        context,
        &mut |bn, taints| {
            let Some(block) = ssa.blocks.get(&bn) else {
                return;
            };
            let is_tainted = |key| taints.get(&key).is_some_and(|taint| taint.is_tainted());
            let place = |index| Place {
                cfg,
                ssa,
                bn,
                block,
                index,
                is_tainted: &is_tainted,
            };
            for (index, stmt) in block.statements.iter().enumerate() {
                let stmt = &*ssa.cell_view(bn, index, stmt);
                found.extend(warnings_in(&place(index), stmt, taints, context));
            }
            // The writes of its own commands are marked ahead of it.
            let marks = block.statements.iter().rev();
            let marks = marks.take_while(|stmt| stmt.statement.synthetic_marker().is_some());
            let end = place(block.statements.len() - marks.count());
            found.extend(warnings_at_end(&end, taints, context));
        },
    );
    without_known(found, known)
}

/// The code that the scripts in `stmt` run.
fn warnings_in<S: std::hash::BuildHasher, H: std::hash::BuildHasher>(
    place: &Place<'_>,
    stmt: &SsaStatement,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    context: &SinkWarningContext<'_, H>,
) -> Vec<TaintWarning> {
    let entry = |name: &str| place.taint(name, Some(stmt), taints);
    let mut found = tainted_words(place, stmt, taints, context);
    found.extend(tainted_condition(&stmt.statement, &entry, context));
    let start = place.start_of(&stmt.statement);
    let before = |name: &str| start.taint(name, None, taints);
    let config = LexerConfig::for_profile(context.dialect);
    for script in scripts_of(place, &stmt.statement, context) {
        found.extend(if script.is_one_plain_command(config) {
            script.warnings(&start, &before, context)
        } else {
            script.warnings(place, &entry, context)
        });
    }
    found
}

/// The code that the scripts in the value of a `return`, or in the condition
/// that ends a block, run.
fn warnings_at_end<S: std::hash::BuildHasher, H: std::hash::BuildHasher>(
    place: &Place<'_>,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    context: &SinkWarningContext<'_, H>,
) -> Vec<TaintWarning> {
    let registry = context.registry;
    let block = place.cfg.blocks.get(&place.bn);
    let is_wrapper = matches!(
        block.and_then(|block| block.terminator.as_ref()),
        Some(Terminator::Branch { .. })
    );
    let (steps, span) = match block.and_then(|block| block.terminator.as_ref()) {
        Some(Terminator::Return {
            value,
            expr,
            braced,
            span: Some(span),
            ..
        }) => {
            let steps = match (expr, value) {
                (Some(expr), _) => expression_word_steps(expr, registry),
                (None, Some(value)) if !braced => {
                    script_word_steps(&format!("return {value}"), registry)
                }
                _ => return Vec::new(),
            };
            (steps, span)
        }
        Some(Terminator::Branch {
            condition,
            span: Some(span),
            ..
        }) => (expression_word_steps(condition, registry), span),
        _ => return Vec::new(),
    };
    let entry = |name: &str| place.taint(name, None, taints);
    let mut found = Vec::new();
    for step in steps {
        if let Some(text) = step.script() {
            let script = Embedded {
                is_wrapper,
                ..Embedded::at(text.to_owned(), *span)
            };
            found.extend(script.warnings(place, &entry, context));
        }
    }
    found
}

fn without_known(found: Vec<TaintWarning>, known: &[TaintWarning]) -> Vec<TaintWarning> {
    let mut out: Vec<TaintWarning> = Vec::new();
    for warning in found {
        let is_known = |other: &TaintWarning| {
            other.code == warning.code
                && other.variable == warning.variable
                && other.span.start() < warning.span.end()
                && warning.span.start() < other.span.end()
        };
        if !known.iter().chain(&out).any(is_known) {
            out.push(warning);
        }
    }
    out
}

impl Place<'_> {
    /// Ahead of what `stmt`, which stands here, is marked to write itself.
    fn start_of(&self, stmt: &Statement) -> Self {
        let earlier = self.block.statements[..self.index].iter().rev();
        let marks = earlier.take_while(|mark| {
            mark.statement.synthetic_marker().is_some()
                && mark.statement.span().start() >= stmt.span().start()
        });
        Self {
            index: self.index - marks.count(),
            ..*self
        }
    }

    /// The taint `name` has where the statement starts.
    fn taint<S: std::hash::BuildHasher>(
        &self,
        name: &str,
        stmt: Option<&SsaStatement>,
        taints: &HashMap<ValueKey, TaintLattice, S>,
    ) -> TaintLattice {
        let Some(var) = self.ssa.var_symbol(name) else {
            return TaintLattice::clean();
        };
        let version = stmt.and_then(|stmt| stmt.uses.get(&var)).copied();
        let version = version.unwrap_or_else(|| super::version_before(self.block, self.index, var));
        taints.get(&(var, version)).copied().unwrap_or_default()
    }

    /// The text that the variable in `word` (`$b`) holds, where one assignment
    /// of a literal gives it.
    fn constant(&self, word: &str) -> Option<String> {
        let var = self.ssa.var_symbol(&whole_variable(word)?)?;
        let here = self.block.statements.get(self.index)?;
        let (_, _, stmt) = self.definition(var, *here.uses.get(&var)?)?;
        match &stmt.statement {
            Statement::AssignConst { value, .. } => Some(value.clone()),
            _ => None,
        }
    }

    /// The statement that gives `var` the version, with its place.
    fn definition(&self, var: Symbol, version: Version) -> Option<(BlockId, usize, &SsaStatement)> {
        self.ssa.blocks.iter().find_map(|(&bn, block)| {
            let mut statements = block.statements.iter().enumerate();
            let (index, stmt) =
                statements.find(|(_, stmt)| stmt.defs.get(&var) == Some(&version))?;
            Some((bn, index, stmt))
        })
    }

    /// Whether the variable holds a command whose input is only in elements
    /// after the first (`set c [list foo $name]`, `set c [concat foo $args]`).
    fn holds_only_arguments(
        &self,
        name: &str,
        entry: &dyn Fn(&str) -> TaintLattice,
        registry: &CommandRegistry,
        config: LexerConfig,
    ) -> bool {
        let value = || {
            let var = self.ssa.var_symbol(name)?;
            let version = super::version_before(self.block, self.index, var);
            match &self.definition(var, version)?.2.statement {
                Statement::AssignValue { value, .. } => {
                    parse_command_substitution_with_config(value, config)
                }
                _ => None,
            }
        };
        let Some((builder, words)) = value() else {
            return false;
        };
        let is_clean = |word: &str| {
            let names = arg_var_names(word, config);
            !word.contains('[') && names.iter().all(|name| !entry(name).is_tainted())
        };
        if is_list_with_arguments((&builder, &words), registry, &is_clean) {
            return true;
        }
        // The words that a procedure collects in `args` are a list already.
        let is_collected = |word: &str| {
            whole_variable(word).is_some_and(|name| {
                let var = self.ssa.var_symbol(&name);
                is_variadic_formal_name(&name)
                    && var.is_none_or(|var| super::version_before(self.block, self.index, var) == 0)
            })
        };
        let joins_lists = registry
            .get(&builder)
            .is_some_and(|spec| spec.traits.contains(Traits::PRODUCES_CANONICAL_LIST));
        let mut words = words.iter().enumerate();
        joins_lists
            && words.all(|(index, word)| is_clean(word) || (index > 0 && is_collected(word)))
    }

    /// Whether every command that gave the variable input appended it to a list
    /// that holds a command already (`lappend cmd $data`).
    fn holds_appended_arguments(&self, name: &str, registry: &CommandRegistry) -> bool {
        let appends = || {
            let var = self.ssa.var_symbol(name)?;
            let mut version = super::version_before(self.block, self.index, var);
            // Each step goes back to an earlier version, but round a loop.
            let most = version;
            for _ in 0..=most {
                let (_, _, stmt) = self.definition(var, version)?;
                let Statement::Call { command, args, .. } = &stmt.statement else {
                    return None;
                };
                let effect = registry.get(command)?.var_elements_effect?;
                if !matches!(effect, VarElementsEffect::AppendsListElements { .. })
                    || args.first()? != name
                {
                    return None;
                }
                version = *stmt.uses.get(&var)?;
                if !(self.is_tainted)((var, version)) {
                    let is_empty = match self.definition(var, version) {
                        Some((_, _, stmt)) => matches!(
                            &stmt.statement,
                            Statement::AssignConst { value, .. }
                            | Statement::AssignValue { value, .. } if value.trim().is_empty()
                        ),
                        None => version == 0,
                    };
                    return (!is_empty).then_some(());
                }
            }
            None
        };
        appends().is_some()
    }

    /// Whether the value `one` has here was surely written after that of `other`.
    fn is_written_later(&self, one: &str, other: &str) -> bool {
        let written = |name: &str| {
            let var = self.ssa.var_symbol(name)?;
            let version = super::version_before(self.block, self.index, var);
            let (bn, index, _) = self.definition(var, version)?;
            Some((bn, index))
        };
        match (written(one), written(other)) {
            (Some((here, at)), Some((there, before))) if here == there => at > before,
            (Some((here, _)), Some((there, _))) => {
                let parent = |bn: BlockId| self.ssa.idom.get(&bn).copied().flatten();
                std::iter::successors(Some(here), |&bn| parent(bn)).any(|bn| bn == there)
            }
            (Some(_), None) => true,
            (None, _) => false,
        }
    }

    /// The taint of an element with a computed key (`$d($t,line)`) whose array
    /// was written since, each time in an element with a key that differs.
    fn earlier_element<S: std::hash::BuildHasher>(
        &self,
        word: &str,
        stmt: &SsaStatement,
        taints: &HashMap<ValueKey, TaintLattice, S>,
        registry: &CommandRegistry,
    ) -> Option<(String, TaintLattice)> {
        let element = whole_variable(word).filter(|name| name.ends_with(')'))?;
        let (array, key) = element.split_once('(')?;
        if !key.contains('$') || key.contains(['[', '\\']) {
            return None;
        }
        let var = self.ssa.var_symbol(array)?;
        let mut version = *stmt.uses.get(&var)?;
        let mut left = self
            .ssa
            .blocks
            .values()
            .map(|block| block.statements.len())
            .sum::<usize>();
        loop {
            left = left.checked_sub(1)?;
            let (bn, index, write) = self.definition(var, version)?;
            let written = shared::written_element(&write.statement, array, registry)?;
            if plain_names(written) == element {
                let is_same_key = |(name, used): (&Symbol, &Version)| {
                    *name == var || stmt.uses.get(name).is_none_or(|here| here == used)
                };
                let taint = taints.get(&(var, version)).copied()?;
                return write
                    .uses
                    .iter()
                    .all(is_same_key)
                    .then(|| (array.to_owned(), taint));
            }
            if shared::may_be_one_element(written, &element) {
                return None;
            }
            version = super::version_before(self.ssa.blocks.get(&bn)?, index, var);
        }
    }
}

/// The tainted variables that `stmt` runs as code although its words do not
/// show their value: a command returns it (`eval [append s x]`), or the array
/// was written since (`set d($t,size) 1; eval $d($t,line)`).
fn tainted_words<S: std::hash::BuildHasher, H: std::hash::BuildHasher>(
    place: &Place<'_>,
    ssa_stmt: &SsaStatement,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    context: &SinkWarningContext<'_, H>,
) -> Vec<TaintWarning> {
    let stmt = &ssa_stmt.statement;
    let (Statement::Call { args, .. } | Statement::Barrier { args, .. }) = stmt else {
        return Vec::new();
    };
    let registry = context.registry;
    let command = stmt.canonical_command_or_source();
    let config = LexerConfig::for_profile(context.dialect);
    let Some((DiagCode::T100, sink)) = classify_sink(registry, command, args, context.dialect)
    else {
        // `catch $a`, `time $a`
        let entry = |name: &str| place.taint(name, Some(ssa_stmt), taints);
        let scripts = scripts_run_here(registry, command, args).into_iter();
        return scripts
            .filter_map(|index| whole_variable(args.get(index)?))
            .filter(|name| {
                entry(name).is_tainted()
                    && !place.holds_only_arguments(name, &entry, registry, config)
            })
            .map(|name| code_warning(name, command, stmt.span()))
            .collect();
    };
    let words = args.iter().filter_map(|word| {
        if !word.starts_with('[') {
            return place.earlier_element(word, ssa_stmt, taints, registry);
        }
        let (inner, inner_args) = parse_command_substitution_with_config(word, config)?;
        let inner_args: Vec<&str> = inner_args.iter().map(String::as_str).collect();
        let name = returned_variable(registry, &inner, &inner_args)?;
        Some((name.to_owned(), place.taint(name, Some(ssa_stmt), taints)))
    });
    let tainted = words.filter(|(_, taint)| taint.is_tainted());
    tainted
        .map(|(name, _)| code_warning(name, &sink, stmt.span()))
        .collect()
}

/// The tainted variables in a condition that is not in braces, of a loop that is
/// kept whole for it (`while $s(a) {…}`): what they hold is the expression.
fn tainted_condition<H: std::hash::BuildHasher>(
    stmt: &Statement,
    entry: &dyn Fn(&str) -> TaintLattice,
    context: &SinkWarningContext<'_, H>,
) -> Vec<TaintWarning> {
    let Statement::Barrier {
        args,
        tokens: Some(tokens),
        span,
        ..
    } = stmt
    else {
        return Vec::new();
    };
    let registry = context.registry;
    let command = stmt.canonical_command_or_source();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if registry.plain_body_arg_indices(command, &words).is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for index in registry.arg_indices_for_role(command, &words, ArgRole::Expr) {
        if tokens.arg_is_braced_literal(index) || !words[index].contains('$') {
            continue;
        }
        for step in script_word_steps(&format!("expr {}", words[index]), registry) {
            if let WordStep::Read(name) = step
                && entry(&name).may_be_misread()
            {
                out.push(code_warning(name, "expr", *span));
            }
        }
    }
    out
}

fn code_warning(name: String, sink: &str, span: Span) -> TaintWarning {
    TaintWarning {
        span,
        message: sink_message(DiagCode::T100, &name, sink),
        variable: name,
        sink_command: sink.to_owned(),
        code: DiagCode::T100,
        replacement: None,
        fixes: Vec::new(),
    }
}

/// The variable that a word consists of (`$b`, `${b}`, `$d($t,line)`).
pub(super) fn whole_variable(word: &str) -> Option<String> {
    let name = word.strip_prefix('$')?;
    let braced = name.strip_prefix('{').filter(|name| !name.contains('('));
    let name = match braced {
        Some(name) => name.strip_suffix('}')?,
        None => name,
    };
    let name = plain_names(name);
    let scalar = name.split('(').next().unwrap_or(&name);
    let is_name = |c: char| c.is_alphanumeric() || c == '_' || c == ':';
    let is_whole = name.len() == scalar.len() || name.find(')') == Some(name.len() - 1);
    (!scalar.is_empty() && scalar.chars().all(is_name) && is_whole).then_some(name)
}

/// The text with `$t` for each `${t}`.
fn plain_names(text: &str) -> String {
    let mut parts = text.split("${");
    let mut plain = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        plain.push('$');
        plain.extend(part.splitn(2, '}'));
    }
    plain
}

fn scripts_of<H: std::hash::BuildHasher>(
    place: &Place<'_>,
    stmt: &Statement,
    context: &SinkWarningContext<'_, H>,
) -> Vec<Embedded> {
    let registry = context.registry;
    if let Statement::Barrier {
        command,
        args,
        tokens: Some(tokens),
        span,
        ..
    } = stmt
        && let Some(script) = whole_loop(command, args, tokens, *span, context)
    {
        return vec![script];
    }
    let mut scripts = Vec::new();
    // A command whose name is in braces runs nothing of it (`{[eval $x]}`).
    let name = match stmt {
        Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. } => tokens.as_ref(),
        _ => None,
    };
    let is_braced = name.and_then(|tokens| tokens.argv_kinds.first()) == Some(&TokenType::Str);
    let steps = (!is_braced).then(|| statement_word_steps(stmt, registry));
    for step in steps.into_iter().flatten() {
        if let Some(text) = step.script() {
            scripts.push(Embedded::at(text.to_owned(), stmt.span()));
        }
    }
    // What a body holds is read with the body, and only there: read twice at
    // each level, nested scripts take twice the time for each (#3773).
    let bodies = bodies_of(stmt, registry);
    scripts.retain(|script| !bodies.iter().any(|body| body.text.contains(&script.text)));
    scripts.extend(bodies);
    // `uplevel 0 $b`, where the text of `$b` is known.
    if let Statement::UpFrame {
        frame_shift: 0,
        absolute: false,
        tokens: Some(tokens),
        ..
    } = stmt
    {
        let text = (tokens.argv_texts.last()).and_then(|word| place.constant(word));
        scripts.extend(text.map(|text| Embedded::at(text, stmt.span())));
    }
    if let Statement::Call { args, .. } | Statement::Barrier { args, .. } = stmt {
        let command = stmt.canonical_command_or_source();
        for index in scripts_run_here(registry, command, args) {
            if let Some(text) = args.get(index).and_then(|word| place.constant(word)) {
                scripts.push(Embedded::at(text, stmt.span()));
            }
        }
    }
    scripts
}

/// The scripts in braces that the command of `stmt` runs here.
fn bodies_of(stmt: &Statement, registry: &CommandRegistry) -> Vec<Embedded> {
    let (Statement::Call { args, tokens, .. } | Statement::Barrier { args, tokens, .. }) = stmt
    else {
        return Vec::new();
    };
    let Some(tokens) = tokens.as_ref().filter(|tokens| tokens.synthetic.is_none()) else {
        return Vec::new();
    };
    scripts_run_here(registry, stmt.canonical_command_or_source(), args)
        .into_iter()
        .filter_map(|index| Embedded::written(tokens, index, stmt.span()))
        .collect()
}

/// The arguments that are scripts which the command runs in the frame it is
/// called in, before it returns.
fn scripts_run_here(registry: &CommandRegistry, command: &str, args: &[String]) -> Vec<usize> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let literal = |index: usize| {
        let word = words.get(index).copied();
        word.filter(|word| !word.contains(['$', '[', '\\']))
    };
    let interpreter = registry
        .body_interpreter(command, &words)
        .resolve_with(literal);
    if interpreter != tcl_registry::InterpreterScope::Current {
        return Vec::new();
    }
    let joined = registry
        .frame_effect(command)
        .and_then(|effect| effect.current_frame_script_start(&words, registry));
    let mut scripts = registry.plain_body_arg_indices(command, &words);
    scripts.retain(|&index| {
        registry
            .script_timing(command, &words, index, registry.own_surface_query())
            .is_none_or(|timing| timing == tcl_registry::ScriptTiming::SameInvocation)
    });
    if let Some(start) = joined.filter(|start| start + 1 == words.len()) {
        scripts.push(start);
    }
    scripts.sort_unstable();
    scripts.dedup();
    scripts
}

/// A `while` or `for` that is kept whole, as a loop that goes on for ever.
fn whole_loop<H: std::hash::BuildHasher>(
    command: &str,
    args: &[String],
    tokens: &CommandTokens,
    span: Span,
    context: &SinkWarningContext<'_, H>,
) -> Option<Embedded> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let roles = |role| context.registry.arg_indices_for_role(command, &words, role);
    let &[condition] = &roles(ArgRole::Expr)[..] else {
        return None;
    };
    let bodies = roles(ArgRole::Body);
    let (first, repeated): (Vec<usize>, Vec<usize>) =
        bodies.into_iter().partition(|&body| body < condition);
    let mut script = Embedded {
        text: String::new(),
        parts: Vec::new(),
        span,
        is_written: false,
        is_wrapper: false,
    };
    let mut add = |before: &str, word: usize, after: &str| -> Option<()> {
        if !tokens.arg_is_braced_literal(word) {
            return None;
        }
        script.text.push_str(before);
        let start = tokens.argv.get(word + 1)?.start() + 1;
        script.parts.push((script.text.len(), start));
        script.text.push_str(args.get(word)?);
        script.parts.push((script.text.len(), u32::MAX));
        script.text.push_str(after);
        Some(())
    };
    for word in first {
        add("", word, "\n")?;
    }
    add("while 1 {\nif {", condition, "} {}\n")?;
    // The step of a `for` comes before its body.
    for word in repeated.into_iter().rev() {
        add("", word, "\n")?;
    }
    script.text.push('}');
    Some(script)
}

impl Embedded {
    fn at(text: String, span: Span) -> Self {
        Self {
            text,
            parts: Vec::new(),
            span,
            is_written: false,
            is_wrapper: false,
        }
    }

    /// Argument `index`, in braces, of the command with `tokens`.
    fn written(tokens: &CommandTokens, index: usize, span: Span) -> Option<Self> {
        let text = tokens.argv_texts.get(index + 1)?;
        let start = tokens.argv.get(index + 1)?.start() + 1;
        tokens.arg_is_braced_literal(index).then(|| Self {
            text: text.clone(),
            parts: vec![(0, start)],
            span,
            is_written: true,
            is_wrapper: false,
        })
    }

    /// Whether nothing in it runs ahead of its last command, which so reads what
    /// the variables held before it.
    fn is_one_plain_command(&self, config: LexerConfig) -> bool {
        self.is_written
            && !self.text.contains(['[', '{'])
            && segment_commands_local(&self.text, config).len() == 1
    }

    fn warnings<H: std::hash::BuildHasher>(
        &self,
        place: &Place<'_>,
        entry: &dyn Fn(&str) -> TaintLattice,
        context: &SinkWarningContext<'_, H>,
    ) -> Vec<TaintWarning> {
        let registry = context.registry;
        if !self.may_run_input(place, entry, context) {
            return Vec::new();
        }
        let dialect = registry.profile();
        let config = LexerConfig::for_profile(dialect);
        let module =
            crate::lowering::lower_to_ir_with_dialect(&self.text, registry, config, dialect);
        let holds_script = holds_one_script(&module.top_level, registry);
        if self.is_wrapper && !holds_script {
            return Vec::new();
        }
        let mut cfg = crate::cfg_builder::build_cfg_with_registry_and_config(
            &module, false, registry, config,
        )
        .top_level;
        run_in_frame_of(&mut cfg, place.cfg);
        if crate::ssa::is_complexity_guarded(&cfg) {
            return Vec::new();
        }
        let ssa = crate::ssa::build_ssa_for_entry(&cfg, registry, config, None);
        let mutations = crate::command_binding::scan_module_command_mutations(&module, registry);
        let sccp = solve_constants(
            (&module, &mutations),
            (&cfg, &ssa),
            &EntryFacts::default(),
            registry,
            config,
        );
        let rendered =
            crate::rendered_properties::propagate_rendered_props(&cfg, &ssa, &sccp, registry);
        let entered = ssa.var_names().iter().filter_map(|name| {
            let taint = entry(name);
            (taint.is_tainted()).then_some(((ssa.var_symbol(name)?, 0), taint))
        });
        let mut taints: HashMap<ValueKey, TaintLattice> = entered.collect();
        solve_taints(
            (&cfg, &ssa, &sccp),
            &TaintIndex::new(&cfg, &ssa),
            TaintCtx {
                depth: context.depth + 1,
                taint_summaries: context.procedures.map(|(summaries, _)| summaries),
                known_procs: context
                    .procedures
                    .map(|(summaries, _)| KnownProcs::Summaries(summaries)),
                caller_qname: context.procedures.map(|(_, caller)| caller),
                ..sink_ctx(&ssa, context)
            },
            Some(&rendered),
            &mut taints,
        );
        let inner = SinkWarningContext {
            registry,
            dialect: context.dialect,
            shadowed_builtins: context.shadowed_builtins,
            procedures: context.procedures,
            depth: context.depth + 1,
        };
        let blocks = &sccp.executable_blocks;
        let found = find_taint_warnings_impl(&cfg, &ssa, &taints, blocks, &inner, None);
        let is_written = self.is_written || holds_script;
        let found = found.into_iter().filter(|warning| {
            let is_code = runs_code(warning, registry);
            if !is_code && warning.code != DiagCode::T105 {
                // `catch {expr {wide($n)}}` is how a script checks a number.
                return is_written && !is_coercion(warning);
            }
            let name = &warning.variable;
            let is_argument = || {
                is_an_argument(warning, &cfg, (registry, config), is_written)
                    || place.holds_only_arguments(name, entry, registry, config)
                    || is_written && place.holds_appended_arguments(name, registry)
            };
            let runs_script = warning.code == DiagCode::T105
                || registry.frame_effect(&warning.sink_command).is_some();
            (is_written || is_code) && (is_written && !runs_script || !is_argument())
        });
        found
            .map(|warning| TaintWarning {
                span: self.in_source(warning.span),
                ..warning
            })
            .collect()
    }

    /// Whether it names a tainted variable or reads input itself, and may so be
    /// worth solving.
    fn may_run_input<H>(
        &self,
        place: &Place<'_>,
        entry: &dyn Fn(&str) -> TaintLattice,
        context: &SinkWarningContext<'_, H>,
    ) -> bool {
        let may_name = |name: &String| {
            let array = name.split('(').next().unwrap_or(name);
            self.text.contains(array) && entry(name).is_tainted()
        };
        place.ssa.var_names().iter().any(may_name)
            || super::child_scripts::may_read_input(&self.text, context.registry)
    }

    fn in_source(&self, span: Span) -> Span {
        let start = span.start() as usize;
        let part = self.parts.iter().rev().find(|(at, _)| *at <= start);
        match part {
            Some(&(at, source)) if source != u32::MAX => {
                let start = source + u32::try_from(start - at).unwrap_or(0);
                Span::new(start, start + (span.end() - span.start()))
            }
            _ => self.span,
        }
    }
}

/// Whether `script` is one command that runs a script in braces, as in
/// `if {[catch {exec $a} r]} …`.
fn holds_one_script(script: &Script, registry: &CommandRegistry) -> bool {
    match script.statements.as_slice() {
        [Statement::Catch { .. } | Statement::Try { .. }] => true,
        [
            stmt @ (Statement::Call {
                args,
                tokens: Some(tokens),
                ..
            }
            | Statement::Barrier {
                args,
                tokens: Some(tokens),
                ..
            }),
        ] => {
            let scripts = scripts_run_here(registry, stmt.canonical_command_or_source(), args);
            let mut scripts = scripts.into_iter();
            scripts.any(|index| tokens.arg_is_braced_literal(index))
        }
        _ => false,
    }
}

/// Whether the warning is about code, and not about text that `subst` reads,
/// which scripts often escape before.
fn runs_code(warning: &TaintWarning, registry: &CommandRegistry) -> bool {
    let substitutes = registry
        .get(&warning.sink_command)
        .is_some_and(|spec| spec.traits.contains(Traits::PERFORMS_SUBSTITUTION));
    warning.code == DiagCode::T100 && !substitutes && !is_coercion(warning)
}

fn is_coercion(warning: &TaintWarning) -> bool {
    warning.message.contains("numeric coercion")
}

/// Whether the command gives a list in which only elements after the first are
/// not clean (`list foo $name`, `linsert $options 0 foo $name`).
fn is_list_with_arguments(
    (builder, words): (&str, &[String]),
    registry: &CommandRegistry,
    is_clean: &dyn Fn(&str) -> bool,
) -> bool {
    let quoted = tcl_registry::taint::words_kept_as_elements(registry, builder);
    quoted.is_some_and(|first| {
        let mut words = words.iter().enumerate();
        words.all(|(index, word)| index > first || is_clean(word))
    })
}

/// Whether the variable is only in elements of lists, and never in the first
/// word of the script (`eval $callback [list $name]`): it stays one argument.
/// `is_nonempty` takes a list that words are put in for one that holds a command.
fn is_an_argument(
    warning: &TaintWarning,
    cfg: &CfgFunction,
    (registry, config): (&CommandRegistry, LexerConfig),
    is_nonempty: bool,
) -> bool {
    let stmts = cfg.blocks.values().flat_map(|block| &block.statements);
    let mut calls = stmts.filter_map(|stmt| match stmt {
        Statement::Call { args, span, .. } | Statement::Barrier { args, span, .. }
            if span.start() <= warning.span.start() && warning.span.end() <= span.end() =>
        {
            Some((stmt.canonical_command_or_source(), args))
        }
        _ => None,
    });
    let names_it = |word: &str| arg_var_names(word, config).contains(&warning.variable);
    calls.any(|(command, args)| {
        let effect = registry.frame_effect(command);
        let in_other_frame = || {
            let effect = effect.filter(|effect| {
                is_nonempty && effect.layout == FrameArgLayout::ScriptInSelectedFrame
            })?;
            Some(args.len() - effect.resolve_in(args, registry).1.len())
        };
        let start = effect
            .and_then(|effect| effect.current_frame_script_start(args, registry))
            .or_else(in_other_frame);
        let is_quoted = |index: usize, word: &str| {
            let list = parse_command_substitution_with_config(word, config);
            list.is_some_and(|(builder, words)| {
                let is_clean = |word: &str| !names_it(word);
                let command = (builder.as_str(), &words[..]);
                let head = tcl_registry::taint::word_with_list_head(registry, &builder, &words);
                is_list_with_arguments(command, registry, &is_clean)
                    || (is_nonempty
                        && head
                            .and_then(|head| words.get(head))
                            .is_some_and(|word| is_clean(word)))
                    || (start.is_some_and(|start| index > start)
                        && tcl_registry::taint::words_kept_as_elements(registry, &builder)
                            == Some(0))
            })
        };
        let mut args = args.iter().enumerate();
        start.is_some() && args.all(|(index, word)| !names_it(word) || is_quoted(index, word))
    })
}

/// The tainted code that `fu`, a script for the global frame, runs.
pub(crate) fn code_run_by(
    fu: &FunctionUnit,
    taints: &HashMap<ValueKey, TaintLattice>,
    registry: &CommandRegistry,
    dialect: Option<&'static DialectProfile>,
) -> Vec<TaintWarning> {
    let context = SinkWarningContext {
        registry,
        dialect,
        shadowed_builtins: &HashSet::new(),
        procedures: None,
        depth: 1,
    };
    let blocks = &fu.sccp.executable_blocks;
    let mut found = find_taint_warnings_impl(&fu.cfg, &fu.ssa, taints, blocks, &context, None);
    found.retain(|warning| runs_code(warning, registry));
    found
}

/// The tainted code that the statements of a unit's functions do not show.
pub(crate) struct HiddenCode<'a> {
    pub(crate) cu: &'a CompilationUnit,
    pub(crate) solved: &'a InterprocTaintResult,
    pub(crate) registry: &'a CommandRegistry,
    pub(crate) dialect: Option<&'static DialectProfile>,
    pub(crate) seeds: Option<&'a HashMap<String, TaintLattice>>,
    /// The solve that confirms a report, run for the first one.
    pub(crate) by_stores: OnceCell<InterprocTaintResult>,
    /// The reports of [`find_shared_child_warnings`].
    pub(crate) in_children: OnceCell<HashMap<String, Vec<TaintWarning>>>,
}

impl HiddenCode<'_> {
    /// That in `fu` which `known` does not report.
    pub(crate) fn warnings(
        &self,
        (identity, fu): (FunctionUnitIdentity<'_>, &FunctionUnit),
        shadowed_builtins: &HashSet<String>,
        known: &[TaintWarning],
    ) -> Vec<TaintWarning> {
        let context = (self.registry, self.dialect);
        // No solve of this file changes what these say: they are left out of
        // `confirmed`, which would analyse the scripts twice.
        let mut all = known.to_vec();
        all.extend(find_child_script_warnings(
            fu,
            self.registry,
            self.dialect,
            known,
        ));
        let (added, known) = (known.len(), &all);
        let mut found = self.confirmed(|solved| {
            let taints = solved.taints_for(identity, &fu.taints);
            find_hidden_code_warnings(fu, taints, solved, context, shadowed_builtins, known)
        });
        let in_children = self
            .in_children
            .get_or_init(|| find_shared_child_warnings(self.cu, self.registry, self.dialect));
        let warns_there = |warning: &TaintWarning| {
            let mut known = known.iter();
            known.any(|other| {
                other.code == warning.code
                    && other.span.start() < warning.span.end()
                    && warning.span.start() < other.span.end()
            })
        };
        let in_children = in_children.get(&fu.name).into_iter().flatten();
        found.extend(in_children.filter(|warning| !warns_there(warning)).cloned());
        found.extend_from_slice(&all[added..]);
        found
    }

    /// Drops from `found` the words of `fu` that only the command itself shows
    /// as possible switches.
    pub(crate) fn drop_plain_words(&self, fu: &FunctionUnit, found: &mut Vec<TaintWarning>) {
        let Some(summary) = self.solved.summaries.get(&fu.name) else {
            return;
        };
        let words = OptionWords {
            cu: self.cu,
            registry: self.registry,
            params: &summary.params,
        };
        found.retain(|warning| {
            warning.code != DiagCode::T102 || !words.is_out_of_reach(fu, warning)
        });
    }

    /// What `find` reports. The result of a procedure is no proof that a
    /// global it writes is tainted.
    pub(crate) fn confirmed(
        &self,
        find: impl Fn(&InterprocTaintResult) -> Vec<TaintWarning>,
    ) -> Vec<TaintWarning> {
        let mut found = find(self.solved);
        if !found.is_empty() && !self.cu.procedures.is_empty() {
            let confirmed =
                find(self.by_stores.get_or_init(|| {
                    solve_by_stores(self.cu, self.registry, self.dialect, self.seeds)
                }));
            found.retain(|warning| {
                let is_same = |other: &TaintWarning| {
                    other.span == warning.span && other.variable == warning.variable
                };
                confirmed.iter().any(is_same)
            });
        }
        found
    }
}

/// The tainted code in `fu` that its own statements do not show, and `known`
/// does not report. `taints` are those without the effect of traces.
fn find_hidden_code_warnings(
    fu: &FunctionUnit,
    taints: &HashMap<ValueKey, TaintLattice>,
    solved: &InterprocTaintResult,
    (registry, dialect): (&CommandRegistry, Option<&'static DialectProfile>),
    shadowed_builtins: &HashSet<String>,
    known: &[TaintWarning],
) -> Vec<TaintWarning> {
    let context = SinkWarningContext {
        registry,
        dialect,
        shadowed_builtins,
        procedures: Some((&solved.summaries, &fu.ssa.name)),
        depth: 0,
    };
    let function = (&fu.cfg, &fu.ssa);
    let blocks = &fu.sccp.executable_blocks;
    let mut found = warnings_in_scripts(function, taints, blocks, &context, known);
    found.extend(find_alias_warnings(fu, taints, solved, registry, dialect));
    found.extend(find_global_script_warnings(fu, solved, registry));
    without_known(found, known)
}

/// The code in variables that `fu` wrote through an alias whose target a
/// parameter names (`upvar 0 $n y; set y [gets stdin]; eval $x`), where a call
/// passes that name.
fn find_alias_warnings(
    fu: &FunctionUnit,
    taints: &HashMap<ValueKey, TaintLattice>,
    solved: &InterprocTaintResult,
    registry: &CommandRegistry,
    dialect: Option<&'static DialectProfile>,
) -> Vec<TaintWarning> {
    let Some(literals) = solved.literal_arguments.get(&fu.ssa.name) else {
        return Vec::new();
    };
    let statements = fu.cfg.blocks.values().flat_map(|block| &block.statements);
    let aliases: Vec<(&str, &str)> = statements
        .flat_map(|stmt| named_by_a_parameter(stmt, literals, registry))
        .collect();
    let mut out = Vec::new();
    if aliases.is_empty() {
        return out;
    }
    for (&bn, block) in &fu.ssa.blocks {
        if !fu.sccp.executable_blocks.contains(&bn) {
            continue;
        }
        for (index, stmt) in block.statements.iter().enumerate() {
            let (Statement::Call { args, .. } | Statement::Barrier { args, .. }) = &stmt.statement
            else {
                continue;
            };
            let command = stmt.statement.canonical_command_or_source();
            let Some((DiagCode::T100, sink)) = classify_sink(registry, command, args, dialect)
            else {
                continue;
            };
            let place = Place {
                cfg: &fu.cfg,
                ssa: &fu.ssa,
                bn,
                block,
                index,
                is_tainted: &|key| taints.get(&key).is_some_and(|taint| taint.is_tainted()),
            };
            let read: HashSet<String> = args.iter().filter_map(|arg| whole_variable(arg)).collect();
            for &(target, local) in &aliases {
                if read.contains(target)
                    && place.is_written_later(local, target)
                    && !place.taint(target, Some(stmt), taints).is_tainted()
                    && place.taint(local, None, taints).is_tainted()
                {
                    out.push(code_warning(
                        target.to_owned(),
                        &sink,
                        stmt.statement.span(),
                    ));
                }
            }
        }
    }
    out
}

/// The variables of this frame that `stmt` links to a local name, for each name
/// in `literals` that the parameter it takes the target from may have.
fn named_by_a_parameter<'a>(
    stmt: &'a Statement,
    literals: &'a BTreeSet<(String, String)>,
    registry: &CommandRegistry,
) -> Vec<(&'a str, &'a str)> {
    let Statement::Call { command, args, .. } = stmt else {
        return Vec::new();
    };
    let effect = registry.frame_effect(command);
    let Some(effect) = effect.filter(|effect| effect.layout == FrameArgLayout::AliasPairs) else {
        return Vec::new();
    };
    let (level, pairs) = effect.resolve_in(args, registry);
    if !level.is_current_frame() {
        return Vec::new();
    }
    let pairs = pairs.as_chunks::<2>().0.iter();
    pairs
        .filter_map(|pair| Some((whole_variable(&pair[0])?, pair[1].as_str())))
        .flat_map(|(param, local)| {
            let named = literals.iter().filter(move |(name, _)| *name == param);
            named.map(move |(_, target)| (target.as_str(), local))
        })
        .collect()
}

/// What the scripts that `fu` runs at the global frame do with the values there.
fn find_global_script_warnings(
    fu: &FunctionUnit,
    solved: &InterprocTaintResult,
    registry: &CommandRegistry,
) -> Vec<TaintWarning> {
    let mut out = Vec::new();
    if solved.global_scripts.is_empty() {
        return out;
    }
    for block in fu.cfg.blocks.values() {
        for stmt in &block.statements {
            for_each_statement_in(stmt, &mut |stmt| {
                let Some(text) = global_script(stmt, registry) else {
                    return;
                };
                let (Statement::Call { tokens, .. }
                | Statement::Barrier { tokens, .. }
                | Statement::UpFrame { tokens, .. }) = stmt
                else {
                    return;
                };
                let word = tokens.as_ref().and_then(|tokens| tokens.argv.last());
                let Some(start) = word.map(|word| word.start() + 1) else {
                    return;
                };
                let found = solved.global_scripts.get(&text).into_iter().flatten();
                out.extend(found.map(|warning| TaintWarning {
                    span: Span::new(start + warning.span.start(), start + warning.span.end()),
                    ..warning.clone()
                }));
            });
        }
    }
    out
}
