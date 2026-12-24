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

//! What an expression can return, and which operands it reaches first.
//!
//! A check that reports an operand must not report one Tcl never evaluates:
//! a decided `&&`, `||` or `?:` skips it, and an error before it ends the
//! expression.

use tcl_expr::ast::{BinOp, ExprNode, UnaryOp};
use tcl_registry::value_transfer::{
    Budget, CompletionOutcome, EvaluationState, LiteralInputs, NestedPolicy,
};
use tcl_source::limits::MAX_EXPR_NODE_DEPTH;
use tcl_syntax::number::{Number, ParseFlags, parse_whole_with};

use super::{
    Env, ExprAnswer, FoldPolicy, TclValue, eval_tcl_expr_with_policy, evaluate_expression,
};

/// What a successful evaluation can return. An error on one path does not
/// hide what the other paths prove.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpressionSuccess {
    Unknown,
    Truth(bool),
    /// Every path raises an error.
    NoValue,
}

impl ExpressionSuccess {
    fn as_condition(self, node: &ExprNode, policy: FoldPolicy) -> Self {
        match self {
            Self::Unknown => constant_condition(node, policy).map_or(self, Self::Truth),
            _ => self,
        }
    }

    fn either(self, other: Self) -> Self {
        match (self, other) {
            (Self::NoValue, outcome) | (outcome, Self::NoValue) => outcome,
            _ if self == other => self,
            _ => Self::Unknown,
        }
    }

    const fn negate(self) -> Self {
        match self {
            Self::Truth(value) => Self::Truth(!value),
            _ => self,
        }
    }
}

/// The left value that makes a logical operator evaluate its right operand.
const fn reaches_right(op: BinOp) -> Option<bool> {
    match op {
        BinOp::And | BinOp::WordAnd => Some(true),
        BinOp::Or | BinOp::WordOr => Some(false),
        _ => None,
    }
}

/// The truth of an expression that needs no variable, command or function.
#[must_use]
pub fn constant_condition(node: &ExprNode, policy: FoldPolicy) -> Option<bool> {
    constant_condition_at(node, policy, 0)
}

fn constant_condition_at(node: &ExprNode, policy: FoldPolicy, depth: u32) -> Option<bool> {
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return None;
    }
    if node.is_constant() {
        return match eval_tcl_expr_with_policy(node, &Env::new(), policy)? {
            TclValue::Float(value) if value.is_nan() => None,
            value => Some(value.is_truthy()),
        };
    }
    let nested = |operand| constant_condition_at(operand, policy, depth + 1);
    match node {
        ExprNode::Binary {
            op: BinOp::WordAnd | BinOp::WordOr,
            ..
        } if policy.f5_predicates.is_none() => None,
        ExprNode::Binary { op, left, right } => {
            let required = reaches_right(*op)?;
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

fn signed_literal(node: &ExprNode) -> Option<&str> {
    let operand = match node {
        ExprNode::Unary {
            op: UnaryOp::Pos | UnaryOp::Neg,
            operand,
        } => operand,
        _ => node,
    };
    match operand {
        ExprNode::Literal { text, .. } => Some(text),
        _ => None,
    }
}

/// Whether literal operands make this division or remainder an error: an
/// integer zero divisor, or a float under `%`.
#[must_use]
pub fn literal_arithmetic_raises(node: &ExprNode, policy: FoldPolicy) -> bool {
    let ExprNode::Binary {
        op: op @ (BinOp::Div | BinOp::Mod),
        left,
        right,
    } = node
    else {
        return false;
    };
    let (Some(left), Some(right)) = (signed_literal(left), signed_literal(right)) else {
        return false;
    };
    if *op == BinOp::Mod {
        let flags = ParseFlags::for_syntax(policy.numbers_or_inferred());
        let numbers = [left, right].map(|text| parse_whole_with(text, flags));
        let is_finite = |number: &Option<Number>| match number {
            Some(Number::Int(_)) => true,
            Some(Number::Double(value)) => value.is_finite(),
            _ => false,
        };
        if numbers.iter().all(is_finite)
            && numbers
                .iter()
                .any(|number| matches!(number, Some(Number::Double(_))))
        {
            return true;
        }
    }
    let inputs = LiteralInputs::new("", None, &[], policy.dialect);
    let mut state = EvaluationState::new(NestedPolicy::EffectFreeOnly);
    let answer = evaluate_expression(node, &inputs, &mut state, &mut Budget::evaluation(), policy);
    matches!(answer, ExprAnswer::Ended(completion)
        if matches!(*completion, CompletionOutcome::Error { .. }))
}

/// A reader of the nodes an expression evaluates, in order.
pub trait ReachedOperands {
    /// Whether to descend into `node`.
    fn enters(&mut self, _node: &ExprNode) -> bool {
        true
    }

    /// An operand is evaluated, or a binary operator is applied to operands
    /// that both returned. Returns whether it must raise an error.
    fn reached(&mut self, node: &ExprNode) -> bool;

    /// Either arm of a ternary can run. The true arm follows.
    fn fork(&mut self) {}

    /// The false arm follows. `completes` tells whether the true arm can
    /// return.
    fn alternate(&mut self, _completes: bool) {}

    /// Both arms are read. `completes` tells whether the false arm can return.
    fn merge(&mut self, _completes: bool) {}
}

/// Read the nodes `expr` evaluates before any proven error.
pub fn walk_reached_operands(
    expr: &ExprNode,
    policy: FoldPolicy,
    reader: &mut impl ReachedOperands,
) -> ExpressionSuccess {
    walk(expr, policy, reader, 0)
}

fn walk(
    node: &ExprNode,
    policy: FoldPolicy,
    reader: &mut impl ReachedOperands,
    depth: u32,
) -> ExpressionSuccess {
    use ExpressionSuccess::{NoValue, Truth, Unknown};

    if MAX_EXPR_NODE_DEPTH.exceeded(depth) || !reader.enters(node) {
        return Unknown;
    }
    let value_or_error = |raises| if raises { NoValue } else { Unknown };
    if let ExprNode::Ternary {
        condition,
        true_branch,
        false_branch,
    } = node
    {
        let arm = |arm: &ExprNode, reader: &mut _| {
            walk(arm, policy, reader, depth + 1).as_condition(arm, policy)
        };
        return match arm(condition, reader) {
            NoValue => NoValue,
            Truth(true) => arm(true_branch, reader),
            Truth(false) => arm(false_branch, reader),
            Unknown => {
                reader.fork();
                let when_true = arm(true_branch, reader);
                reader.alternate(when_true != NoValue);
                let when_false = arm(false_branch, reader);
                reader.merge(when_false != NoValue);
                when_true.either(when_false)
            }
        };
    }
    let mut descend = |node: &ExprNode| walk(node, policy, reader, depth + 1);
    match node {
        ExprNode::Binary { op, left, right } => {
            let left_outcome = descend(left);
            if left_outcome == NoValue {
                return NoValue;
            }
            if let Some(required) = reaches_right(*op) {
                let left_truth = left_outcome.as_condition(left, policy);
                if left_truth == Truth(!required) {
                    return left_truth;
                }
                let right_truth = descend(right).as_condition(right, policy);
                return if left_truth == Unknown {
                    right_truth.either(Truth(!required))
                } else {
                    right_truth
                };
            }
            value_or_error(
                descend(right) == NoValue
                    || literal_arithmetic_raises(node, policy)
                    || reader.reached(node),
            )
        }
        ExprNode::Unary { op, operand } => {
            let outcome = descend(operand);
            if op.yields_boolean() {
                outcome.as_condition(operand, policy).negate()
            } else {
                value_or_error(outcome == NoValue)
            }
        }
        ExprNode::Call { args, .. } => {
            value_or_error(args.iter().any(|arg| descend(arg) == NoValue))
        }
        _ => value_or_error(reader.reached(node)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_expr::expr::parser::parse_expr;

    fn irules() -> FoldPolicy {
        FoldPolicy::for_profile(Some(true), Some(tcl_dialect::DialectProfile::irules()))
    }

    fn parse(source: &str) -> ExprNode {
        parse_expr(source, Some("f5-irules"))
    }

    struct Names(Vec<String>);

    impl ReachedOperands for Names {
        fn reached(&mut self, node: &ExprNode) -> bool {
            let ExprNode::Var { name, .. } = node else {
                return false;
            };
            self.0.push(name.clone());
            name == "missing"
        }
    }

    fn reached(source: &str) -> (String, ExpressionSuccess) {
        let mut names = Names(Vec::new());
        let outcome = walk_reached_operands(&parse(source), irules(), &mut names);
        (names.0.join(" "), outcome)
    }

    #[test]
    fn constant_conditions_follow_the_reached_operands() {
        for (source, expected) in [
            ("(0 && [opaque]) && [opaque]", Some(false)),
            ("(1 || [opaque]) || [opaque]", Some(true)),
            ("!(1 ? 1 : [opaque]) && [opaque]", Some(false)),
            ("(0 and [opaque]) or 1", Some(true)),
            ("(1 && [opaque]) && 0", None),
            ("0 ? 1 : abs(-1)", None),
        ] {
            assert_eq!(
                constant_condition(&parse(source), irules()),
                expected,
                "{source}"
            );
        }
    }

    // `expr {1 / 0.0}` is Inf on tclsh 8.6 and 9.0, so only the
    // integer case is claimed.
    #[test]
    fn literal_arithmetic_claims_only_certain_errors() {
        for (source, raises) in [
            ("1 / 0", true),
            ("1 % -0", true),
            ("1 % 1.5", true),
            ("1.5 % 1", true),
            ("1 % 0.0", true),
            ("1 / 0.0", false),
            ("1 / 2", false),
            ("5 % 2", false),
            ("1 / $divisor", false),
            ("1 / abs(0)", false),
        ] {
            assert_eq!(
                literal_arithmetic_raises(&parse(source), irules()),
                raises,
                "{source}"
            );
        }
    }

    #[test]
    fn operands_are_read_in_order_up_to_an_error_or_a_decision() {
        use ExpressionSuccess::{NoValue, Truth, Unknown};

        for (source, names, outcome) in [
            ("$a && $missing && $b", "a missing", Truth(false)),
            ("($a ? $missing : 1 / 0) + $b", "a missing", NoValue),
            ("($a && $missing) || $b", "a missing b", Unknown),
            ("$a || 1 || $b", "a", Truth(true)),
            ("0 && $a", "", Truth(false)),
            ("($a || 1 / 0) && $b", "a b", Unknown),
            ("!($a || 1 / 0) && $b", "a", Truth(false)),
            ("$missing + $a", "missing", NoValue),
        ] {
            assert_eq!(reached(source), (names.to_owned(), outcome), "{source}");
        }
    }
}
