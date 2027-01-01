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
//! Where a test has shown that a variable holds a number: after
//! `if {![string is integer -strict $n]} return`, `$n` carries no input that
//! could be anything else.

use rustc_hash::FxHashMap;
use tcl_registry::value_transfer::{DomainFact, FactView};
use tcl_registry::{CommandRegistry, TclType};

use super::MAX_EXPR_NODE_DEPTH;
use crate::cfg::{BlockId, Function as CfgFunction, Terminator};
use crate::expr_ast::{ExprNode, UnaryOp};
use crate::ssa::{SsaFunction, ValueKey};
use crate::tcl_expr_eval::{
    ConditionReading, FoldPolicy, PlaceFact, changes_no_place, condition_edge_facts,
    short_circuit_rhs,
};

/// The values that are numbers, per block.
pub(super) type CheckedNumbers = FxHashMap<BlockId, Vec<ValueKey>>;

/// Read the tests of `cfg`. `trusted` tells whether a command's name still
/// means the registry's command.
pub(super) fn checked_numbers(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    registry: &CommandRegistry,
    trusted: &dyn Fn(&str) -> bool,
) -> CheckedNumbers {
    let mut checked = CheckedNumbers::default();
    let mut preds = None;
    let reading = ConditionReading {
        registry,
        config: tcl_lexer::LexerConfig::for_profile(registry.profile()),
        policy: FoldPolicy::from_registry(registry),
        trusted,
    };
    for (&id, block) in &cfg.blocks {
        let Some(Terminator::Branch {
            condition,
            true_target,
            false_target,
            ..
        }) = &block.terminator
        else {
            continue;
        };
        if true_target == false_target || condition.command_texts().is_empty() {
            continue;
        }
        for (target, outcome) in [(true_target, true), (false_target, false)] {
            let facts = facts_where(condition, outcome, reading, 0);
            let numbers = facts.into_iter().filter(|fact| {
                let FactView::Domain(DomainFact::Type { intrep, .. }) = &fact.fact else {
                    return false;
                };
                matches!(intrep, Some(TclType::Int | TclType::Numeric))
            });
            for fact in numbers {
                let preds = preds.get_or_insert_with(|| cfg.predecessors_fx());
                let Some(symbol) = ssa.var_symbol(&fact.place) else {
                    continue;
                };
                if preds.get(target).is_none_or(|from| from.len() != 1) {
                    continue;
                }
                let key = (symbol, ssa.exit_version(id, symbol));
                let mut below = vec![*target];
                while let Some(block) = below.pop() {
                    checked.entry(block).or_default().push(key);
                    below.extend(ssa.dominator_tree.get(&block).into_iter().flatten());
                }
            }
        }
    }
    checked
}

/// What `test` giving `outcome` proves. `[string is …] && [string is …]` proves
/// both, as the second test changes nothing that the first one read.
fn facts_where(
    test: &ExprNode,
    outcome: bool,
    reading: ConditionReading<'_>,
    depth: u32,
) -> Vec<PlaceFact> {
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return Vec::new();
    }
    match test {
        ExprNode::Unary {
            op: UnaryOp::Not | UnaryOp::WordNot,
            operand,
        } => facts_where(operand, !outcome, reading, depth + 1),
        ExprNode::Binary { op, left, right } if short_circuit_rhs(*op) == Some(outcome) => {
            let mut facts = facts_where(right, outcome, reading, depth + 1);
            if only_looks(right, reading, depth + 1) {
                facts.extend(facts_where(left, outcome, reading, depth + 1));
            }
            facts
        }
        _ => {
            let facts = condition_edge_facts(test, reading);
            if outcome {
                facts.on_true
            } else {
                facts.on_false
            }
        }
    }
}

/// Whether `test` changes no variable.
fn only_looks(test: &ExprNode, reading: ConditionReading<'_>, depth: u32) -> bool {
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return false;
    }
    match test {
        ExprNode::Command { .. } => {
            !condition_edge_facts(test, reading).on_true.is_empty()
                || changes_no_place(test, reading)
        }
        ExprNode::Unary { operand, .. } => only_looks(operand, reading, depth + 1),
        ExprNode::Binary { left, right, .. } => {
            only_looks(left, reading, depth + 1) && only_looks(right, reading, depth + 1)
        }
        _ => changes_no_place(test, reading),
    }
}
