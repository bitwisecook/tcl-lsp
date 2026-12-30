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

//! What a variable may hold around code the analysis did not follow.
//!
//! That code withdraws the command world, so `set y [subst $x]` or a loop's
//! `[gets $c line]` is no proved store and SSA gives the variable no version.
//! Reading every call as the registry command its head names still says what
//! may have been written, whatever the order.

use super::substitution_taint::expr_yields_boolean;
use super::withdrawn_scripts::WithdrawnScript;
use super::word_taint::word_taint;
use super::{TaintCtx, TaintLattice, TaintSourceContext, dialect_to_point};
use std::collections::HashMap;
use tcl_binding::command_binding::cfg::{Function as CfgFunction, Terminator};
use tcl_binding::command_binding::ir::{CommandTokens, Statement, for_each_statement};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::ir_helpers::{
    CommandWord, evaluated_command_substitutions, expression_command_substitutions,
};
use tcl_lowering::ssa::{SsaFunction, Symbol, ValueKey, Version};
use tcl_registry::ArgRole;

/// The version under which a name's joined value stands in a word that has no
/// proved version of its own.
pub(super) const ANY_VERSION: Version = Version::MAX;

/// How many scripts deep a script nested in opaque statements is read. Each
/// level reads the text of every level inside it again.
pub(super) const MAX_SCRIPT_DEPTH: u32 = 6;

/// One call that writes variables.
pub(super) struct Write<'a> {
    pub(super) names: Vec<String>,
    /// The call reads outside input or runs a script.
    anything: bool,
    /// Each other argument, by its index.
    values: Vec<(usize, String)>,
    /// The versions and words of a call that is a statement of its own.
    source: Option<(&'a HashMap<Symbol, Version>, &'a CommandTokens)>,
}

/// Which arguments of a call to `head` name the variables it writes.
pub(super) fn write_targets(head: &str, args: &[&str], ctx: TaintCtx<'_>) -> Option<Vec<usize>> {
    let spec = ctx.registry.get(head)?;
    Some(spec.assigns_variable_at.map_or_else(
        || {
            ctx.registry
                .arg_indices_for_role(head, args, ArgRole::VarWrite)
        },
        |target| vec![usize::from(target)],
    ))
}

/// Whether the call stores only numbers, as `scan $line %d n` does.
fn scans_numbers(head: &str, args: &[&str], targets: usize, ctx: TaintCtx<'_>) -> bool {
    let at = ctx
        .registry
        .arg_indices_for_role(head, args, ArgRole::ScanFormat);
    let format = at.first().and_then(|&at| args.get(at));
    let (Some(format), Some(profile)) = (format, ctx.registry.profile()) else {
        return false;
    };
    let fields = tcl_syntax::scan::conversion_spans(format, profile);
    !format.contains(['$', '[', '\\'])
        && fields.iter().filter(|field| field.spec.assigns()).count() == targets
        && fields
            .iter()
            .all(|field| !matches!(field.spec.verb, 's' | '['))
}

impl<'a> Write<'a> {
    fn of(
        head: &str,
        args: Vec<String>,
        name_at: impl Fn(usize) -> Option<String>,
        source: Option<(&'a HashMap<Symbol, Version>, &'a CommandTokens)>,
        ctx: TaintCtx<'_>,
    ) -> Option<Self> {
        let head = tcl_syntax::naming::without_leading_colons(head);
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let targets = write_targets(head, &words, ctx)?;
        let names: Vec<_> = targets.iter().filter_map(|&at| name_at(at)).collect();
        if names.is_empty() {
            return None;
        }
        let anything = tcl_registry::taint::is_taint_source(
            ctx.registry,
            head,
            &words,
            dialect_to_point(ctx.dialect),
        ) || !ctx
            .registry
            .arg_indices_for_role(head, &words, ArgRole::Body)
            .is_empty();
        let values = if scans_numbers(head, &words, targets.len(), ctx) {
            Vec::new()
        } else {
            args.into_iter()
                .enumerate()
                .filter_map(|(at, word)| (!targets.contains(&at)).then_some((at, word)))
                .collect()
        };
        Some(Self {
            names,
            anything,
            values,
            source,
        })
    }

    fn nested(words: &[CommandWord], ctx: TaintCtx<'_>) -> Option<Self> {
        let (head, args) = words.split_first()?;
        if head.substituted {
            return None;
        }
        Self::of(
            &head.text,
            args.iter().map(|word| word.text.clone()).collect(),
            |at| {
                args.get(at)
                    .filter(|word| !word.substituted)
                    .map(|word| word.text.clone())
            },
            None,
            ctx,
        )
    }

    fn call(
        statement: &'a Statement,
        uses: Option<&'a HashMap<Symbol, Version>>,
        ctx: TaintCtx<'_>,
    ) -> Option<Self> {
        let (Statement::Call {
            args,
            tokens: Some(tokens),
            ..
        }
        | Statement::Barrier {
            args,
            tokens: Some(tokens),
            ..
        }) = statement
        else {
            return None;
        };
        let head = tokens
            .source_binding()
            .and_then(|binding| binding.withdrawn_world_head.as_deref())
            .or_else(|| tokens.argv_texts.first().map(String::as_str))?;
        let config = ctx.lexer_config();
        let rules = tcl_syntax::word_rules::WordValueRules::from_config(&config);
        Self::of(
            head,
            args.clone(),
            |at| {
                let word = tokens.word_exprs.get(at + 1)?;
                super::sink_warnings::static_word_expr_value(word, config.escapes, rules)
            },
            uses.map(|uses| (uses, tokens)),
            ctx,
        )
        .map(|mut write| {
            write
                .values
                .retain(|(at, _)| !tokens.arg_is_braced_literal(*at));
            write
        })
    }

    /// The writes a statement makes itself, apart from its substitutions.
    pub(super) fn statement(
        statement: &'a Statement,
        uses: Option<&'a HashMap<Symbol, Version>>,
        ctx: TaintCtx<'_>,
    ) -> Vec<Self> {
        let stores = |names: Vec<String>, anything, values| Self {
            names,
            anything,
            values,
            source: None,
        };
        match statement {
            Statement::AssignValue {
                name,
                value,
                tokens,
                ..
            } => {
                let tokens = tokens.as_ref();
                let at = tokens.map_or(0, |tokens| tokens.argv.len().saturating_sub(2));
                vec![Self {
                    source: uses.zip(tokens),
                    ..stores(vec![name.clone()], false, vec![(at, value.clone())])
                }]
            }
            Statement::AssignExpr { name, expr, .. } if !expr_yields_boolean(expr) => {
                let reads = expr.vars_with_config(ctx.lexer_config());
                let values = reads.iter().map(|read| (0, format!("${{{read}}}")));
                vec![stores(vec![name.clone()], false, values.collect())]
            }
            Statement::Foreach { iterators, .. } => iterators
                .iter()
                .map(|group| {
                    let list = (!group.list_braced).then(|| (0, group.list_arg.clone()));
                    stores(group.vars.clone(), false, list.into_iter().collect())
                })
                .collect(),
            Statement::Catch {
                result_var,
                options_var,
                ..
            } => {
                let names = result_var.iter().chain(options_var).cloned().collect();
                vec![stores(names, true, Vec::new())]
            }
            _ => Self::call(statement, uses, ctx).into_iter().collect(),
        }
    }
}

impl Write<'_> {
    fn without_source<'b>(self) -> Write<'b> {
        Write {
            names: self.names,
            anything: self.anything,
            values: self.values,
            source: None,
        }
    }

    pub(super) fn value_taint(
        &self,
        any_version: &HashMap<Symbol, Version>,
        held: &HashMap<ValueKey, TaintLattice>,
        stored: &HashMap<String, TaintLattice>,
        ctx: TaintCtx<'_>,
    ) -> TaintLattice {
        if self.anything {
            return TaintLattice::tainted();
        }
        let mut uses = any_version.clone();
        uses.extend(self.source.into_iter().flat_map(|(uses, _)| uses));
        self.values
            .iter()
            .map(|(at, word)| {
                let unversioned = word
                    .strip_prefix('$')
                    .map(|name| name.trim_matches(['{', '}']))
                    .filter(|name| ctx.ssa.var_symbol(name).is_none())
                    .and_then(|name| stored.get(name));
                if let Some(taint) = unversioned {
                    return *taint;
                }
                let ctx = match self.source {
                    Some((_, tokens)) => TaintCtx {
                        source_tokens: Some(tokens),
                        word_offset: tokens.argv.get(at + 1).map(|span| span.start()),
                        source_word: tokens.word_exprs.get(at + 1),
                        source_position: tokens.argv.first().map(|span| span.start()),
                        ..ctx
                    },
                    None => TaintCtx {
                        source: TaintSourceContext::standalone(ctx.registry, ctx.dialect),
                        ..ctx
                    },
                };
                word_taint(word, &uses, held, ctx)
            })
            .fold(TaintLattice::clean(), TaintLattice::join)
    }
}

/// The writes of `statement`, of the commands nested in its words and of the
/// scripts it holds.
fn statement_writes<'a>(
    statement: &'a Statement,
    uses: Option<&'a HashMap<Symbol, Version>>,
    ctx: TaintCtx<'_>,
    writes: &mut Vec<Write<'a>>,
    depth: u32,
) {
    let script = statement
        .tokens()
        .filter(|_| depth < MAX_SCRIPT_DEPTH)
        .and_then(|tokens| WithdrawnScript::of(tokens, ctx.registry));
    // Lowering a script states what its own command writes.
    if script.is_none() {
        writes.extend(Write::statement(statement, uses, ctx));
    }
    let nested = evaluated_command_substitutions(statement, ctx.registry);
    writes.extend(
        nested
            .all_commands()
            .filter_map(|words| Write::nested(words, ctx)),
    );
    let Some(script) = script else {
        return;
    };
    let module = tcl_lowering::lowering::lower_to_ir_with_dialect(
        &script.text,
        ctx.registry,
        ctx.lexer_config(),
        ctx.dialect,
    );
    let mut held = Vec::new();
    for_each_statement(&module.top_level, &mut |inner| {
        let mut inner_writes = Vec::new();
        statement_writes(inner, None, ctx, &mut inner_writes, depth + 1);
        held.extend(inner_writes.into_iter().map(Write::without_source));
    });
    writes.extend(held);
}

fn collect<'a>(cfg: &CfgFunction, ssa: &'a SsaFunction, ctx: TaintCtx<'_>) -> Vec<Write<'a>> {
    let mut writes = Vec::new();
    for statement in ssa.blocks.values().flat_map(|block| &block.statements) {
        statement_writes(
            &statement.statement,
            Some(&statement.uses),
            ctx,
            &mut writes,
            ctx.source.script_depth(),
        );
    }
    for block in cfg.blocks.values() {
        if let Some(Terminator::Branch { condition, .. }) = &block.terminator {
            let nested = expression_command_substitutions(condition, ctx.registry, None);
            writes.extend(
                nested
                    .all_commands()
                    .filter_map(|words| Write::nested(words, ctx)),
            );
        }
    }
    writes
}

/// The join of what `cfg` may store in each variable, by name, when code the
/// analysis did not follow withdrew the head of some statement.
pub(super) fn withdrawn_world_writes<S: std::hash::BuildHasher>(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    ctx: TaintCtx<'_>,
) -> Option<HashMap<String, TaintLattice>> {
    ssa.blocks
        .values()
        .flat_map(|block| &block.statements)
        .filter_map(|statement| statement.statement.tokens()?.source_binding())
        .find(|binding| binding.unknown && binding.withdrawn_world_head.is_some())?;
    let writes = collect(cfg, ssa, ctx);
    let mut held: HashMap<ValueKey, TaintLattice> =
        taints.iter().map(|(key, taint)| (*key, *taint)).collect();
    let mut any_version: HashMap<Symbol, Version> = HashMap::new();
    for (&(symbol, _), taint) in taints {
        any_version.insert(symbol, ANY_VERSION);
        held.entry((symbol, ANY_VERSION))
            .and_modify(|value| *value = value.join(*taint))
            .or_insert(*taint);
    }
    // Every written name starts clean. A read of a name with no entry counts as
    // unknown, so the answer would otherwise depend on the order of the writes.
    let mut stored: HashMap<String, TaintLattice> = HashMap::new();
    for name in writes.iter().flat_map(|write| &write.names) {
        stored.insert(name.clone(), TaintLattice::clean());
        if let Some(symbol) = ssa.var_symbol(name) {
            any_version.insert(symbol, ANY_VERSION);
            held.entry((symbol, ANY_VERSION))
                .or_insert(TaintLattice::clean());
        }
    }
    loop {
        let mut changed = false;
        for write in &writes {
            let taint = write.value_taint(&any_version, &held, &stored, ctx);
            for name in &write.names {
                let known = stored.get(name).copied();
                let joined = known.map_or(taint, |known| known.join(taint));
                if known == Some(joined) {
                    continue;
                }
                stored.insert(name.clone(), joined);
                if let Some(symbol) = ssa.var_symbol(name) {
                    any_version.insert(symbol, ANY_VERSION);
                    held.entry((symbol, ANY_VERSION))
                        .and_modify(|value| *value = value.join(joined))
                        .or_insert(joined);
                }
                changed = true;
            }
        }
        if !changed {
            return Some(stored);
        }
    }
}
