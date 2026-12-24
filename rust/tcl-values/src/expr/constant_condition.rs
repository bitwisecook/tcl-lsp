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

//! The truth of a condition that reads nothing it depends on.

use tcl_expr::ast::{BinOp, ExprNode, UnaryOp};

use super::{Env, FoldPolicy, TclValue, eval_tcl_expr_with_policy};

/// Whether `node` is certain to be true or false whatever its variables hold.
#[must_use]
pub fn constant_condition(node: &ExprNode, policy: FoldPolicy) -> Option<bool> {
    constant_condition_at(node, policy, 0)
}

fn constant_condition_at(node: &ExprNode, policy: FoldPolicy, depth: u32) -> Option<bool> {
    if tcl_source::limits::MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return None;
    }
    if node.is_constant() {
        return match eval_tcl_expr_with_policy(node, &Env::new(), policy)? {
            TclValue::Float(f) if f.is_nan() => None,
            value => Some(value.is_truthy()),
        };
    }
    // A known operand can decide the result without the unreached one.
    let nested = |operand| constant_condition_at(operand, policy, depth + 1);
    match node {
        ExprNode::Binary { op, left, right } => {
            let required = match op {
                BinOp::And => true,
                BinOp::Or => false,
                _ => return None,
            };
            let left = nested(left)?;
            if left == required {
                nested(right)
            } else {
                Some(left)
            }
        }
        ExprNode::Unary {
            op: UnaryOp::Not,
            operand,
        } => nested(operand).map(|value| !value),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => nested(if nested(condition)? {
            true_branch
        } else {
            false_branch
        }),
        _ => None,
    }
}
