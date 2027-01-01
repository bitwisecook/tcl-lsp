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
//! Which variables of another interpreter may hold input. A script in braces
//! for one (`interp eval $child {eval $x}`) reads the `x` of that interpreter:
//! clean, unless a call puts input there (`interp eval $child [list set x
//! $x]`) or a script reads some into it (`{set x [gets stdin]}`).

use std::collections::{HashMap, HashSet};

use tcl_registry::CommandRegistry;

use super::{TaintCtx, TaintLattice, ValueKey, arg_var_names, word_taint};
use crate::ir_helpers::{
    CommandWord, evaluated_command_substitutions, statement_command_words,
    text_command_substitutions,
};
use crate::ssa::{SsaFunction, SsaStatement};

/// The words of one call that may run in another interpreter.
struct Call {
    text: String,
    /// Whether it hands over a tainted value, or reads input there.
    brings_input: bool,
    /// The variables that its scripts in braces read there.
    reads: HashSet<String>,
}

/// Whether the variable `name` of another interpreter may hold input, as far
/// as the function's own calls show. Neither their order nor which interpreter
/// each runs in is looked at.
pub(super) fn may_hold_input<S: std::hash::BuildHasher>(
    name: &str,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    ctx: TaintCtx<'_>,
) -> bool {
    let calls = calls_elsewhere(ctx.ssa, taints, ctx);
    let mut seen = HashSet::from([name]);
    let mut wanted = vec![name];
    while let Some(name) = wanted.pop() {
        for call in calls.iter().filter(|call| names_plainly(&call.text, name)) {
            if call.brings_input {
                return true;
            }
            let reads = call.reads.iter().map(String::as_str);
            wanted.extend(reads.filter(|&read| seen.insert(read)));
        }
    }
    false
}

fn calls_elsewhere<S: std::hash::BuildHasher>(
    ssa: &SsaFunction,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    ctx: TaintCtx<'_>,
) -> Vec<Call> {
    let statements = ssa.blocks.values().flat_map(|block| &block.statements);
    let calls = statements.flat_map(|stmt| {
        let own = statement_command_words(&stmt.statement);
        let nested = evaluated_command_substitutions(&stmt.statement, ctx.registry);
        own.into_iter()
            .chain(nested.all_commands().cloned())
            .filter_map(|words| call_elsewhere(&words, stmt, taints, ctx))
            .collect::<Vec<_>>()
    });
    calls.collect()
}

/// `None` for a command that the registry knows to run here. One that it does
/// not know may be an interpreter (`$child eval …`).
fn call_elsewhere<S: std::hash::BuildHasher>(
    words: &[CommandWord],
    stmt: &SsaStatement,
    taints: &HashMap<ValueKey, TaintLattice, S>,
    ctx: TaintCtx<'_>,
) -> Option<Call> {
    let (head, args) = words.split_first()?;
    let spec = ctx.registry.get(&head.text);
    if !head.substituted && spec.is_some_and(|spec| spec.taint_interp_eval_subcommands.is_empty()) {
        return None;
    }
    let lexer = tcl_lexer::LexerConfig::for_profile(ctx.dialect);
    let scripts = || args.iter().filter(|word| word.braced_literal);
    let hands_input = |word: &CommandWord| {
        word.substituted && word_taint(&word.text, &stmt.uses, taints, ctx).is_tainted()
    };
    let texts: Vec<&str> = args.iter().map(|word| word.text.as_str()).collect();
    Some(Call {
        text: texts.join(" "),
        brings_input: args.iter().any(hands_input)
            || scripts().any(|script| reads_input(&script.text, ctx.registry)),
        reads: scripts()
            .flat_map(|script| arg_var_names(&script.text, lexer))
            .collect(),
    })
}

/// Whether a command in `script` is a source of input.
fn reads_input(script: &str, registry: &CommandRegistry) -> bool {
    let found = text_command_substitutions(&format!("[{script}]"), registry);
    found.all_commands().any(|words| {
        words.split_first().is_some_and(|(head, args)| {
            let args: Vec<&str> = args.iter().map(|word| word.text.as_str()).collect();
            let surface = registry.own_surface_query();
            tcl_registry::taint::is_taint_source(registry, &head.text, &args, surface)
        })
    })
}

/// Whether `text` has `name` as a word of its own, as `set x` has and `$x` and
/// `${x}` have not.
fn names_plainly(text: &str, name: &str) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].trim_end_matches("::");
        let is_read = before.ends_with('$') || before.ends_with("${");
        !is_read && !before.ends_with(is_part) && !text[at + name.len()..].starts_with(is_part)
    })
}
