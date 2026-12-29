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

//! Input stored in a global whose name is computed, as after
//! `upvar #0 $tok state`.
//!
//! SSA gives such a variable no symbol. Procedures that handle the same kind of
//! array give it the same local name, so a tainted `state(code)` in one of them
//! taints `state(code)` in the others.

use super::withdrawn_writes::Write;
use super::word_taint::word_taint;
use super::{TaintCtx, TaintLattice, TaintSourceContext, dialect_to_point};
use crate::compilation_unit::FunctionUnit;
use std::collections::{HashMap, HashSet};
use tcl_binding::command_binding::ir::Statement;
use tcl_binding::word_subst::parse_command_substitution_with_config;
use tcl_lowering::ssa::{SsaSourceView, SsaStatement, ValueKey};
use tcl_registry::facts::FactView;
use tcl_registry::frame_effect::FrameArgLayout;
use tcl_registry::hooks::LoweringHookId;

/// The written names under which `fu` stores input in a global it links by a
/// computed name.
pub(crate) fn linked_global_input(
    fu: &FunctionUnit,
    taints: &HashMap<ValueKey, TaintLattice>,
    ctx: TaintCtx<'_>,
) -> Vec<String> {
    let statements = || {
        fu.ssa
            .blocks
            .iter()
            .filter(|(block, _)| fu.sccp.executable_blocks.contains(block))
            .flat_map(|(_, block)| &block.statements)
    };
    let links: HashSet<String> = statements()
        .flat_map(|statement| linked_names(&statement.statement, ctx.registry))
        .collect();
    if links.is_empty() {
        return Vec::new();
    }
    let mut names: Vec<_> = statements()
        .flat_map(|statement| input_stores(statement, taints, ctx))
        .filter(|name| links.contains(name.split('(').next().unwrap_or(name)))
        .filter(|name| fu.ssa.var_symbol(name).is_none())
        .collect();
    names.sort_unstable();
    names
}

/// Whether the read of `reference` at `point` may see input that some body
/// stored. The reader must link the name to a global in the same way, and must
/// not have just stored another value there.
pub(super) fn reads_linked_input<S: std::hash::BuildHasher>(
    reference: &str,
    point: SsaSourceView<'_>,
    registry: FactView<'_>,
    source: TaintSourceContext<'_>,
    taints: &HashMap<ValueKey, TaintLattice, S>,
) -> bool {
    let name = access_name(reference);
    let root = name.split('(').next().unwrap_or(name);
    let ssa = point.function();
    let is_linked = || {
        ssa.blocks
            .values()
            .flat_map(|block| &block.statements)
            .flat_map(|statement| linked_names(&statement.statement, registry))
            .any(|local| local == root)
    };
    if !source.stores_linked_input(name) || !is_linked() {
        return false;
    }
    let ctx = TaintCtx {
        registry,
        ssa,
        interproc: None,
        known_procs: None,
        dialect: source.dialect(),
        source,
        taint_summaries: source.procedure_summaries(),
        instance_classes: source.instance_classes(),
        source_position: None,
        source_tokens: None,
        word_offset: None,
        source_word: None,
    };
    let before = point.point().and_then(|(block, index)| {
        let statements = &ssa.blocks.get(&block)?.statements;
        statements.get(..index.min(statements.len()))
    });
    for statement in before.into_iter().flatten().rev() {
        let Some((stored, value)) = plain_store(&statement.statement, registry) else {
            break;
        };
        if stored == name {
            return !input_stores(statement, taints, ctx).is_empty();
        }
        if value.contains('[') {
            break;
        }
    }
    true
}

/// The name and value of a `set`. Any other command may let the event loop or
/// another procedure store input.
fn plain_store<'a>(statement: &'a Statement, registry: FactView<'_>) -> Option<(&'a str, &'a str)> {
    match statement {
        Statement::AssignConst { name, value, .. } | Statement::AssignValue { name, value, .. } => {
            Some((name, value))
        }
        Statement::Call { command, args, .. } => {
            let spec = registry.get(tcl_syntax::naming::without_leading_colons(command))?;
            let [name, value] = args.as_slice() else {
                return None;
            };
            (spec.lowering_hook == Some(LoweringHookId::Set)).then_some((name, value))
        }
        _ => None,
    }
}

/// The locals that `statement` links to globals with computed names.
fn linked_names(statement: &Statement, registry: FactView<'_>) -> Vec<String> {
    let Statement::Call { command, args, .. } = statement else {
        return Vec::new();
    };
    let head = tcl_syntax::naming::without_leading_colons(command);
    let Some(effect) = registry
        .frame_effect(head)
        .filter(|effect| effect.layout == FrameArgLayout::AliasPairs)
    else {
        return Vec::new();
    };
    let (level, pairs) = effect.resolve_in(args, registry);
    if !level.is_global_frame() {
        return Vec::new();
    }
    let pairs = pairs.as_chunks::<2>().0.iter();
    pairs
        .filter(|[global, _]| global.contains(['$', '[']))
        .map(|[_, local]| local.clone())
        .collect()
}

/// The names in which `statement` stores a value that must be input.
fn input_stores<S: std::hash::BuildHasher>(
    statement: &SsaStatement,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    ctx: TaintCtx<'_>,
) -> Vec<String> {
    let is_source = |head: &str, args: &[String]| {
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let head = tcl_syntax::naming::without_leading_colons(head);
        !ctx.source.defines_command(head)
            && tcl_registry::taint::is_taint_source(
                ctx.registry,
                head,
                &words,
                dialect_to_point(ctx.dialect),
            )
    };
    let source = &statement.statement;
    let is_input = match source {
        Statement::Call { command, args, .. } => is_source(command, args),
        Statement::AssignValue {
            value,
            tokens: Some(tokens),
            ..
        } => {
            parse_command_substitution_with_config(value, ctx.lexer_config())
                .is_some_and(|(head, args)| is_source(&head, &args))
                || (tokens.facts.variable_accesses.iter().all(|access| {
                    ctx.ssa
                        .var_symbol(access_name(&access.original_spelling))
                        .is_some()
                }) && word_taint(
                    value,
                    &statement.uses,
                    taints,
                    TaintCtx {
                        source_tokens: Some(tokens),
                        word_offset: tokens.argv.last().map(|span| span.start()),
                        source_word: tokens.word_exprs.last(),
                        source_position: tokens.argv.first().map(|span| span.start()),
                        ..ctx
                    },
                )
                .is_tainted())
        }
        _ => false,
    };
    if !is_input {
        return Vec::new();
    }
    Write::statement(source, None, ctx)
        .into_iter()
        .flat_map(|write| write.names)
        .collect()
}

/// The variable in `$name` or `${name}`.
pub(super) fn access_name(reference: &str) -> &str {
    let name = reference.strip_prefix('$').unwrap_or(reference);
    name.strip_prefix('{')
        .and_then(|name| name.strip_suffix('}'))
        .unwrap_or(name)
}
